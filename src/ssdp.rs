use if_addrs::get_if_addrs;
use socket2::{Domain, Protocol, Socket, Type};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use url::{Host, Url};

pub const SSDP_MULTICAST_ADDR: &str = "239.255.255.250:1900";
pub const SEARCH_WINDOW: Duration = Duration::from_millis(4500);
const RESEND_AT: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(600),
    Duration::from_millis(1200),
];
const DRAIN_LIMIT: usize = 256;
const RECV_BUF_SIZE: usize = 65_535;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SsdpResponse {
    pub location: Option<String>,
    pub usn: Option<String>,
    pub st: Option<String>,
    pub server: Option<String>,
    pub cache_control: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryEvent {
    Started {
        interface_count: usize,
        fallback: bool,
    },
    Response {
        ip: IpAddr,
        response: SsdpResponse,
    },
}

/// Parse an SSDP M-SEARCH response. Returns `None` for non-200 or non-response datagrams.
pub fn parse_ssdp_response(packet: &[u8]) -> Option<SsdpResponse> {
    let lossy = String::from_utf8_lossy(packet);
    let normalized = lossy.replace("\r\n", "\n").replace('\r', "\n");
    let normalized = normalized.trim_start_matches('\u{feff}');
    let mut lines = normalized.split('\n');

    let status_line = loop {
        let line = lines.next()?;
        if !line.trim().is_empty() {
            break line.trim();
        }
    };
    let mut status_parts = status_line.split_whitespace();
    let version = status_parts.next()?;
    let code = status_parts.next()?;
    if !version.get(..5).is_some_and(|v| v.eq_ignore_ascii_case("HTTP/")) || code != "200" {
        return None;
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for raw_line in lines {
        if raw_line.trim().is_empty() {
            break;
        }
        if matches!(raw_line.chars().next(), Some(' ' | '\t')) {
            if let Some((_, value)) = headers.last_mut() {
                let continuation = clean_header_value(raw_line);
                if !continuation.is_empty() {
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    value.push_str(&continuation);
                }
            }
            continue;
        }
        let Some((name, value)) = raw_line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
            continue;
        }
        headers.push((name, clean_header_value(value)));
    }

    let get = |key: &str| {
        headers
            .iter()
            .find(|(name, value)| name == key && !value.is_empty())
            .map(|(_, value)| value.clone())
    };

    Some(SsdpResponse {
        location: get("location"),
        usn: get("usn"),
        st: get("st"),
        server: get("server"),
        cache_control: get("cache-control"),
    })
}

fn clean_header_value(value: &str) -> String {
    value
        .trim_matches(|c: char| c.is_whitespace() || c == '\0')
        .to_string()
}

/// Turn a LOCATION URL into `scheme://host[:port]/`, dropping path, query, fragment and credentials.
pub fn derive_home_url(location: &str) -> Option<String> {
    let parsed = Url::parse(location.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = match parsed.host()? {
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => format!("[{ip}]"),
        Host::Domain(domain) => domain.to_string(),
    };
    let port = parsed
        .port()
        .map(|p| format!(":{p}"))
        .unwrap_or_default();
    Some(format!("{}://{host}{port}/", parsed.scheme()))
}

/// Home URL used when LOCATION is missing or unusable: the device's own HTTP root.
pub fn fallback_home_url(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(ip) => format!("http://{ip}/"),
        IpAddr::V6(ip) => format!("http://[{ip}]/"),
    }
}

pub fn build_msearch(mx: u8, st: &str) -> Vec<u8> {
    format!(
        "M-SEARCH * HTTP/1.1\r\nHOST: {SSDP_MULTICAST_ADDR}\r\nMAN: \"ssdp:discover\"\r\nMX: {mx}\r\nST: {st}\r\n\r\n"
    )
    .into_bytes()
}

/// Send M-SEARCH from every usable IPv4 interface and collect responses until SEARCH_WINDOW elapses.
///
/// `cancel` holds the active scan id; when it no longer equals `scan_id` the scan returns quietly.
pub fn scan<F>(scan_id: u64, cancel: &AtomicU64, mut on_event: F) -> Result<(), String>
where
    F: FnMut(DiscoveryEvent),
{
    let interfaces = local_ipv4_interfaces();
    let mut sockets = Vec::new();
    for ip in &interfaces {
        if let Ok(socket) = bind_discovery_socket(Some(*ip)) {
            sockets.push(socket);
        }
    }
    let mut fallback = false;
    if sockets.is_empty() {
        let socket = bind_discovery_socket(None)
            .map_err(|err| format!("无法创建 UDP 搜索套接字：{err}"))?;
        sockets.push(socket);
        fallback = true;
    }

    on_event(DiscoveryEvent::Started {
        interface_count: sockets.len(),
        fallback,
    });
    if cancel.load(Ordering::Relaxed) != scan_id {
        return Ok(());
    }

    let packet = build_msearch(3, "ssdp:all");
    let destination = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900));
    let started = Instant::now();
    let mut next_send = 0usize;
    let mut buf = vec![0u8; RECV_BUF_SIZE];

    loop {
        if cancel.load(Ordering::Relaxed) != scan_id {
            return Ok(());
        }

        let elapsed = started.elapsed();
        while next_send < RESEND_AT.len() && elapsed >= RESEND_AT[next_send] {
            let mut sent = false;
            let mut last_error = None;
            for socket in &sockets {
                match socket.send_to(&packet, destination) {
                    Ok(_) => sent = true,
                    Err(err) => last_error = Some(err),
                }
            }
            if next_send == 0 && !sent {
                let detail = last_error
                    .map(|err| err.to_string())
                    .unwrap_or_else(|| "未知错误".to_string());
                return Err(format!("发送 SSDP 搜索请求失败：{detail}"));
            }
            next_send += 1;
        }

        for socket in &sockets {
            for _ in 0..DRAIN_LIMIT {
                match socket.recv_from(&mut buf) {
                    Ok((len, SocketAddr::V4(source))) => {
                        if let Some(response) = parse_ssdp_response(&buf[..len]) {
                            on_event(DiscoveryEvent::Response {
                                ip: IpAddr::V4(*source.ip()),
                                response,
                            });
                        }
                    }
                    Ok((_, SocketAddr::V6(_))) => {}
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        }

        let remaining = SEARCH_WINDOW.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining.min(Duration::from_millis(20)));
    }
    Ok(())
}

fn local_ipv4_interfaces() -> Vec<Ipv4Addr> {
    let mut ips: Vec<Ipv4Addr> = get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|iface| match iface.ip() {
            IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
            _ => None,
        })
        .collect();
    ips.sort_unstable();
    ips.dedup();
    ips
}

fn bind_discovery_socket(local_ip: Option<Ipv4Addr>) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    let bind_ip = local_ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
    socket.bind(&SocketAddrV4::new(bind_ip, 0).into())?;
    socket.set_nonblocking(true)?;
    socket.set_multicast_ttl_v4(4)?;
    if let Some(ip) = local_ip {
        socket.set_multicast_if_v4(&ip)?;
    }
    Ok(socket.into())
}
