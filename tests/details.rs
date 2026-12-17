use ssdp_device_search::details::{fetch_device_names, parse_description, DeviceNames};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

#[test]
fn parses_names_entities_and_skips_embedded_devices() {
    let xml = r#"<?xml version="1.0"?><root xmlns="urn:schemas-upnp-org:device-1-0"><device><deviceType>urn:schemas-upnp-org:device:WANDevice:1</deviceType><friendlyName>Living Room &amp; Kitchen &lt;Router&gt;</friendlyName><modelName>  Model&#32;X  </modelName><serialNumber>SN-ABC-123</serialNumber><device><friendlyName>Embedded</friendlyName><modelName>Embedded Model</modelName><serialNumber>EMBEDDED-SN</serialNumber></device></device></root>"#;
    let names = parse_description(xml);
    assert_eq!(
        names.friendly_name.as_deref(),
        Some("Living Room & Kitchen <Router>")
    );
    assert_eq!(names.model_name.as_deref(), Some("Model X"));
    assert_eq!(names.serial_number.as_deref(), Some("SN-ABC-123"));
}

#[test]
fn cleans_control_chars_and_truncates_long_names() {
    let xml = format!(
        "<friendlyName>{}</friendlyName><modelName>{}</modelName><serialNumber>{}</serialNumber>",
        "A\n\t B\u{0}".repeat(30),
        "M".repeat(100),
        "S".repeat(100)
    );
    let names = parse_description(&xml);
    let friendly = names.friendly_name.unwrap();
    assert!(!friendly.contains('\n') && !friendly.contains('\0'));
    assert!(friendly.chars().count() <= 80);
    assert_eq!(names.model_name.unwrap().chars().count(), 60);
    assert_eq!(names.serial_number.unwrap().chars().count(), 64);
}

#[test]
fn missing_or_malformed_names_are_safe() {
    assert_eq!(parse_description(""), DeviceNames::default());
    assert_eq!(
        parse_description("<friendlyName>unterminated"),
        DeviceNames::default()
    );
    assert_eq!(
        parse_description("<friendlyName></friendlyName><modelName>  </modelName>"),
        DeviceNames::default()
    );
    assert_eq!(
        parse_description("<friendlyNameX>x</friendlyNameX><friendlyName>ok</friendlyName>")
            .friendly_name
            .as_deref(),
        Some("ok")
    );
    assert_eq!(
        parse_description("<friendlyName>A &unknown; B &amp C</friendlyName>")
            .friendly_name
            .as_deref(),
        Some("A &unknown; B &amp C")
    );
    assert_eq!(
        parse_description("<friendlyName>&#x4E2D;&#25991;</friendlyName>")
            .friendly_name
            .as_deref(),
        Some("中文")
    );
    assert_eq!(
        parse_description("<serialNumber>SN-1 &amp; 2</serialNumber>")
            .serial_number
            .as_deref(),
        Some("SN-1 & 2")
    );
    assert_eq!(
        parse_description("<serialNumber></serialNumber>").serial_number,
        None
    );
    assert_eq!(
        parse_description("<serialNumber>unterminated").serial_number,
        None
    );
}

#[test]
fn fetch_reads_names_from_http_description() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut req = [0u8; 1024];
        let n = stream.read(&mut req).unwrap();
        let req = String::from_utf8_lossy(&req[..n]).to_string();
        assert!(req.starts_with("GET /device_description.xml?x=1 HTTP/1.0\r\n"));
        assert!(req
            .to_ascii_lowercase()
            .contains(&format!("host: 127.0.0.1:{}", addr.port())));
        let body = "<root><device><friendlyName>测试设备</friendlyName><modelName>IPC-100</modelName><serialNumber>SN-TEST-0001</serialNumber></device></root>";
        write!(
            stream,
            "HTTP/1.0 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
    });
    let names = fetch_device_names(&format!(
        "http://127.0.0.1:{}/device_description.xml?x=1",
        addr.port()
    ))
    .unwrap();
    handle.join().unwrap();
    assert_eq!(names.friendly_name.as_deref(), Some("测试设备"));
    assert_eq!(names.model_name.as_deref(), Some("IPC-100"));
    assert_eq!(names.serial_number.as_deref(), Some("SN-TEST-0001"));
}

#[test]
fn fetch_rejects_non_http_and_bad_targets() {
    assert!(fetch_device_names("https://127.0.0.1:1/desc.xml").is_none());
    assert!(fetch_device_names("ftp://127.0.0.1/desc.xml").is_none());
    assert!(fetch_device_names("not a url").is_none());
    assert!(fetch_device_names("http://127.0.0.1:1/desc.xml").is_none());
}
