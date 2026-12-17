use crate::model::sanitize_text;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};
use url::{Host, Url};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(700);
const IO_TIMEOUT: Duration = Duration::from_millis(700);
const TOTAL_TIMEOUT: Duration = Duration::from_millis(1400);
const MAX_RESPONSE_BYTES: usize = 128 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceNames {
    pub friendly_name: Option<String>,
    pub model_name: Option<String>,
    pub serial_number: Option<String>,
}

/// Extract the root device's friendlyName/modelName from a UPnP device description.
pub fn parse_description(xml: &str) -> DeviceNames {
    DeviceNames {
        friendly_name: xml_tag_value(xml, "friendlyName", 80),
        model_name: xml_tag_value(xml, "modelName", 60),
        serial_number: xml_tag_value(xml, "serialNumber", 64),
    }
}

/// Fetch a plain-HTTP `LOCATION` with short timeouts. HTTPS is skipped; failures return None.
pub fn fetch_device_names(location: &str) -> Option<DeviceNames> {
    let url = Url::parse(location.trim()).ok()?;
    if url.scheme() != "http" {
        return None;
    }
    let host = match url.host()? {
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => ip.to_string(),
        Host::Domain(domain) => domain.to_string(),
    };
    let port = url.port().unwrap_or(80);
    let addresses: Vec<SocketAddr> = (host.as_str(), port).to_socket_addrs().ok()?.collect();

    let started = Instant::now();
    let mut stream = None;
    for address in addresses {
        let Some(remaining) = TOTAL_TIMEOUT.checked_sub(started.elapsed()) else {
            break;
        };
        if remaining.is_zero() {
            break;
        }
        if let Ok(connected) =
            TcpStream::connect_timeout(&address, CONNECT_TIMEOUT.min(remaining))
        {
            stream = Some(connected);
            break;
        }
    }
    let mut stream = stream?;

    let host_header = match url.port() {
        Some(port) => format!("{}:{port}", url.host_str()?),
        None => url.host_str()?.to_string(),
    };
    let mut target = url.path().to_string();
    if target.is_empty() {
        target.push('/');
    }
    if let Some(query) = url.query() {
        target.push('?');
        target.push_str(query);
    }
    let request = format!(
        "GET {target} HTTP/1.0\r\nHost: {host_header}\r\nUser-Agent: SSDP-Device-Search/{}\r\nAccept: text/xml, application/xml, */*\r\nConnection: close\r\n\r\n",
        env!("CARGO_PKG_VERSION")
    );
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    stream.write_all(request.as_bytes()).ok()?;

    let mut response = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    while let Some(remaining) = TOTAL_TIMEOUT.checked_sub(started.elapsed()) {
        if remaining.is_zero() || response.len() >= MAX_RESPONSE_BYTES {
            break;
        }
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT.min(remaining)));
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let room = MAX_RESPONSE_BYTES - response.len();
                response.extend_from_slice(&chunk[..n.min(room)]);
                if n >= room {
                    break;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }

    let text = String::from_utf8_lossy(&response);
    let names = parse_description(http_body(&text)?);
    if names.friendly_name.is_none() && names.model_name.is_none() && names.serial_number.is_none()
    {
        None
    } else {
        Some(names)
    }
}

fn http_body(response: &str) -> Option<&str> {
    let (head, body) = if let Some(pos) = response.find("\r\n\r\n") {
        (&response[..pos], &response[pos + 4..])
    } else if let Some(pos) = response.find("\n\n") {
        (&response[..pos], &response[pos + 2..])
    } else {
        return None;
    };
    let status_line = head.lines().next()?.trim();
    let mut parts = status_line.split_whitespace();
    let version = parts.next()?;
    if !version.get(..5).is_some_and(|v| v.eq_ignore_ascii_case("HTTP/")) {
        return None;
    }
    if parts.next()? != "200" {
        return None;
    }
    Some(body)
}

fn xml_tag_value(xml: &str, tag: &str, max_chars: usize) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let open_prefix = format!("<{}", tag.to_ascii_lowercase());
    let close_tag = format!("</{}>", tag.to_ascii_lowercase());
    let mut cursor = 0usize;

    while let Some(relative) = lower[cursor..].find(&open_prefix) {
        let after_name = cursor + relative + open_prefix.len();
        let next = lower.get(after_name..)?.chars().next()?;
        if !(next == '>' || next.is_whitespace()) {
            cursor = after_name;
            continue;
        }
        let open_end = after_name + lower.get(after_name..)?.find('>')?;
        let content_start = open_end + 1;
        let content_end = content_start + lower.get(content_start..)?.find(&close_tag)?;
        let decoded = decode_xml_entities(&xml[content_start..content_end]);
        let cleaned = sanitize_text(&decoded, max_chars);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
        cursor = content_end + close_tag.len();
    }
    None
}

fn decode_xml_entities(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(position) = rest.find('&') {
        output.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        let Some(end) = after.find(';').filter(|&end| end > 0 && end <= 10) else {
            output.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|decimal| decimal.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        rest = &after[end + 1..];
        match decoded {
            Some(ch) if !ch.is_control() => output.push(ch),
            Some(_) => {}
            None => {
                output.push('&');
                output.push_str(entity);
                output.push(';');
            }
        }
    }
    output.push_str(rest);
    output
}
