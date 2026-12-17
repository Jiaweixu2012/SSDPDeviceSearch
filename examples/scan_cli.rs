use ssdp_device_search::ssdp::{scan, DiscoveryEvent, SEARCH_WINDOW};
use std::sync::atomic::AtomicU64;

fn main() {
    let scan_id = 1;
    let cancel = AtomicU64::new(scan_id);
    let mut responses = 0usize;

    println!(
        "正在搜索 SSDP 设备（约 {:.1} 秒）...",
        SEARCH_WINDOW.as_secs_f32()
    );
    let result = scan(scan_id, &cancel, |event| match event {
        DiscoveryEvent::Started {
            interface_count,
            fallback,
        } => {
            if fallback {
                println!("未绑定到具体网卡，使用默认路由（共 {interface_count} 个套接字）");
            } else {
                println!("使用 {interface_count} 个 IPv4 网络接口发送 M-SEARCH");
            }
        }
        DiscoveryEvent::Response { ip, response } => {
            responses += 1;
            println!(
                "应答: {ip}  ST={}  USN={}  LOCATION={}",
                response.st.as_deref().unwrap_or("-"),
                response.usn.as_deref().unwrap_or("-"),
                response.location.as_deref().unwrap_or("-")
            );
        }
    });

    match result {
        Ok(()) => println!("搜索完成，共收到 {responses} 条有效应答"),
        Err(err) => {
            eprintln!("搜索失败：{err}");
            std::process::exit(1);
        }
    }
}
