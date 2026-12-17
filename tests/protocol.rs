use ssdp_device_search::ssdp::{
    build_msearch, derive_home_url, fallback_home_url, parse_ssdp_response, scan, DiscoveryEvent,
    SsdpResponse,
};
use std::sync::atomic::AtomicU64;
use std::time::{Duration, Instant};

#[test]
fn parses_normal_response_and_trims_values() {
    let packet = b"HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: http://192.168.2.135:80/device_description.xml\r\nSERVER: Linux/5.10 UPnP/1.0 Camera/1.0\r\nST: urn:schemas-upnp-org:device:Basic:1\r\nUSN: uuid:ABCD-1234::urn:schemas-upnp-org:device:Basic:1\r\n\r\n";
    let r = parse_ssdp_response(packet).unwrap();
    assert_eq!(
        r.location.as_deref(),
        Some("http://192.168.2.135:80/device_description.xml")
    );
    assert_eq!(r.cache_control.as_deref(), Some("max-age=1800"));
    assert_eq!(r.server.as_deref(), Some("Linux/5.10 UPnP/1.0 Camera/1.0"));
    assert_eq!(r.st.as_deref(), Some("urn:schemas-upnp-org:device:Basic:1"));
    assert_eq!(
        r.usn.as_deref(),
        Some("uuid:ABCD-1234::urn:schemas-upnp-org:device:Basic:1")
    );
}

#[test]
fn header_names_are_case_insensitive() {
    let packet = b"http/1.1 200 ok\r\nlocation: http://10.0.0.5/desc.xml\r\nUsN: uuid:abc\r\nsT: upnp:rootdevice\r\nServer: Test/1.0\r\ncache-control: max-age=60\r\n\r\n";
    let r = parse_ssdp_response(packet).unwrap();
    assert_eq!(r.location.as_deref(), Some("http://10.0.0.5/desc.xml"));
    assert_eq!(r.usn.as_deref(), Some("uuid:abc"));
    assert_eq!(r.st.as_deref(), Some("upnp:rootdevice"));
    assert_eq!(r.server.as_deref(), Some("Test/1.0"));
    assert_eq!(r.cache_control.as_deref(), Some("max-age=60"));
}

#[test]
fn duplicate_headers_use_first_non_empty_value() {
    let packet = b"HTTP/1.1 200 OK\r\nLOCATION:\r\nLOCATION: http://10.0.0.7:8080/a.xml\r\nLOCATION: http://10.0.0.99/b.xml\r\nUSN: uuid:first\r\nUSN: uuid:second\r\n\r\n";
    let r = parse_ssdp_response(packet).unwrap();
    assert_eq!(r.location.as_deref(), Some("http://10.0.0.7:8080/a.xml"));
    assert_eq!(r.usn.as_deref(), Some("uuid:first"));
}

#[test]
fn supports_lf_cr_and_folded_headers() {
    let lf = b"HTTP/1.1 200 OK\nLOCATION: http://10.0.0.8/desc.xml\nSERVER: Foo/1.0\n Bar/2.0\nST: ssdp:all\n\n";
    let r = parse_ssdp_response(lf).unwrap();
    assert_eq!(r.location.as_deref(), Some("http://10.0.0.8/desc.xml"));
    assert_eq!(r.server.as_deref(), Some("Foo/1.0 Bar/2.0"));
    assert_eq!(r.st.as_deref(), Some("ssdp:all"));

    let cr = b"HTTP/1.1 200 OK\rLOCATION: http://10.0.0.9/x.xml\rST: ssdp:all\r\r";
    let r = parse_ssdp_response(cr).unwrap();
    assert_eq!(r.location.as_deref(), Some("http://10.0.0.9/x.xml"));
    assert_eq!(r.st.as_deref(), Some("ssdp:all"));
}

#[test]
fn rejects_non_response_and_malformed_packets() {
    assert!(parse_ssdp_response(b"").is_none());
    assert!(parse_ssdp_response(b"NOTIFY * HTTP/1.1\r\nLOCATION: http://10.0.0.1/x\r\n\r\n").is_none());
    assert!(parse_ssdp_response(b"M-SEARCH * HTTP/1.1\r\nST: ssdp:all\r\n\r\n").is_none());
    assert!(parse_ssdp_response(b"HTTP/1.1 404 Not Found\r\nLOCATION: http://10.0.0.1/x\r\n\r\n").is_none());
    assert!(parse_ssdp_response(&[0xff, 0xfe, 0x00, 0x01]).is_none());
}

#[test]
fn tolerates_junk_lines_invalid_utf8_and_nul_bytes() {
    let packet = b"HTTP/1.1 200 OK\r\nnot a header\r\n: empty-name\r\nbad name: x\r\nLOCATION: http://10.0.0.6/desc\xff.xml\r\nST: ssdp:all\x00\r\n\r\n";
    let r = parse_ssdp_response(packet).unwrap();
    assert_eq!(r.st.as_deref(), Some("ssdp:all"));
    assert!(r.location.unwrap().contains("desc"));
    assert!(r.cache_control.is_none());

    let bare = parse_ssdp_response(b"HTTP/1.1 200 OK\r\ngarbage\r\n\r\n").unwrap();
    assert_eq!(bare, SsdpResponse::default());
}

#[test]
fn derives_home_from_location_root() {
    assert_eq!(
        derive_home_url("http://192.168.2.135:80/device_description.xml").as_deref(),
        Some("http://192.168.2.135/")
    );
    assert_eq!(
        derive_home_url("  http://192.168.2.135:8080/desc.xml?x=1#frag ").as_deref(),
        Some("http://192.168.2.135:8080/")
    );
    assert_eq!(
        derive_home_url("https://10.0.0.4:443/upnp/desc.xml").as_deref(),
        Some("https://10.0.0.4/")
    );
    assert_eq!(
        derive_home_url("http://10.0.0.4:443/desc.xml").as_deref(),
        Some("http://10.0.0.4:443/")
    );
    assert_eq!(
        derive_home_url("HTTP://Example.COM:80/a/b").as_deref(),
        Some("http://example.com/")
    );
    assert_eq!(
        derive_home_url("http://[fe80::1]:8080/desc.xml").as_deref(),
        Some("http://[fe80::1]:8080/")
    );
    assert_eq!(
        derive_home_url("http://user:pass@10.0.0.4:80/desc.xml").as_deref(),
        Some("http://10.0.0.4/")
    );
    assert_eq!(
        derive_home_url("http://10.0.0.4").as_deref(),
        Some("http://10.0.0.4/")
    );
}

#[test]
fn rejects_unusable_locations() {
    for bad in [
        "",
        "   ",
        "not a url",
        "ftp://10.0.0.1/desc.xml",
        "file:///etc/passwd",
        "//10.0.0.1/desc.xml",
        "http://",
        "javascript:alert(1)",
    ] {
        assert_eq!(derive_home_url(bad), None, "{bad}");
    }
}

#[test]
fn fallback_home_uses_source_ip() {
    assert_eq!(
        fallback_home_url("192.168.2.135".parse().unwrap()),
        "http://192.168.2.135/"
    );
    assert_eq!(
        fallback_home_url("fe80::1".parse().unwrap()),
        "http://[fe80::1]/"
    );
}

#[test]
fn a_superseded_scan_stops_before_sending() {
    let cancel = AtomicU64::new(2);
    let mut events = Vec::new();
    let started = Instant::now();
    let result = scan(1, &cancel, |event| events.push(event));
    assert!(result.is_ok(), "{result:?}");
    assert!(started.elapsed() < Duration::from_millis(500));
    assert!(matches!(
        events.as_slice(),
        [DiscoveryEvent::Started { .. }]
    ));
}

#[test]
fn an_active_scan_does_not_return_immediately_after_starting() {
    let cancel = AtomicU64::new(1);
    let mut events = Vec::new();
    let started = Instant::now();
    let result = scan(1, &cancel, |event| events.push(event));
    let stopped_instantly_with_only_started = result.is_ok()
        && events.len() == 1
        && started.elapsed() < Duration::from_millis(500)
        && matches!(events[0], DiscoveryEvent::Started { .. });
    assert!(
        !stopped_instantly_with_only_started,
        "an active scan must send and wait, not stop right after Started"
    );
}

#[test]
fn builds_msearch_packet() {
    let s = String::from_utf8(build_msearch(3, "ssdp:all")).unwrap();
    assert_eq!(
        s,
        "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 3\r\nST: ssdp:all\r\n\r\n"
    );
}
