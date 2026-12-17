use ssdp_device_search::model::{sanitize_text, usn_uuid, DeviceStore};
use ssdp_device_search::ssdp::SsdpResponse;
use std::net::IpAddr;

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

fn resp(usn: Option<&str>, st: Option<&str>, location: Option<&str>) -> SsdpResponse {
    SsdpResponse {
        location: location.map(str::to_owned),
        usn: usn.map(str::to_owned),
        st: st.map(str::to_owned),
        ..Default::default()
    }
}

#[test]
fn extracts_uuid_from_usn_case_insensitively() {
    assert_eq!(
        usn_uuid("uuid:ABCD-1234::urn:schemas-upnp-org:device:Basic:1").as_deref(),
        Some("abcd-1234")
    );
    assert_eq!(usn_uuid(" UUID:AbC ").as_deref(), Some("abc"));
    assert_eq!(usn_uuid("urn:schemas-upnp-org:device:Basic:1"), None);
    assert_eq!(usn_uuid("uuid:"), None);
    assert_eq!(usn_uuid("uuid::urn:x"), None);
    assert_eq!(usn_uuid(""), None);
}

#[test]
fn duplicates_with_same_uuid_merge_and_fill_missing_fields() {
    let mut store = DeviceStore::new();
    let first = store.upsert(
        ip("192.168.1.50"),
        resp(
            Some("uuid:ABC-123::upnp:rootdevice"),
            Some("upnp:rootdevice"),
            None,
        ),
    );
    assert!(first.added);
    assert_eq!(first.id, 1);
    assert_eq!(first.details_location, None);
    assert_eq!(store.devices()[0].home_url, "http://192.168.1.50/");

    let second = store.upsert(
        ip("192.168.1.50"),
        SsdpResponse {
            usn: Some("uuid:abc-123::urn:schemas-upnp-org:device:InternetGatewayDevice:1".into()),
            st: Some("urn:schemas-upnp-org:device:InternetGatewayDevice:1".into()),
            location: Some("http://192.168.1.50:80/desc.xml".into()),
            server: Some("Router/1.0".into()),
            cache_control: Some("max-age=1800".into()),
        },
    );
    assert!(!second.added);
    assert_eq!(second.id, first.id);
    assert_eq!(
        second.details_location.as_deref(),
        Some("http://192.168.1.50:80/desc.xml")
    );
    assert_eq!(store.len(), 1);
    let d = &store.devices()[0];
    assert_eq!(d.home_url, "http://192.168.1.50/");
    assert_eq!(d.st.as_deref(), Some("upnp:rootdevice"));
    assert_eq!(d.usn.as_deref(), Some("uuid:ABC-123::upnp:rootdevice"));
    assert_eq!(d.server.as_deref(), Some("Router/1.0"));
    assert_eq!(d.cache_control.as_deref(), Some("max-age=1800"));
    assert_eq!(d.location.as_deref(), Some("http://192.168.1.50:80/desc.xml"));
}

#[test]
fn fallback_device_without_usn_is_upgraded_when_uuid_arrives() {
    let mut store = DeviceStore::new();
    let first = store.upsert(ip("10.0.0.2"), resp(None, Some("ssdp:all"), None));
    assert!(first.added);
    let second = store.upsert(
        ip("10.0.0.2"),
        resp(
            Some("uuid:xyz"),
            Some("upnp:rootdevice"),
            Some("http://10.0.0.2/desc.xml"),
        ),
    );
    assert!(!second.added);
    assert_eq!(second.id, first.id);
    assert_eq!(second.details_location.as_deref(), Some("http://10.0.0.2/desc.xml"));
    assert_eq!(store.len(), 1);
    assert_eq!(store.devices()[0].home_url, "http://10.0.0.2/");
    assert_eq!(store.devices()[0].st.as_deref(), Some("ssdp:all"));
}

#[test]
fn response_without_usn_attaches_to_sole_device_on_ip() {
    let mut store = DeviceStore::new();
    let first = store.upsert(
        ip("10.0.0.3"),
        resp(
            Some("uuid:a"),
            Some("upnp:rootdevice"),
            Some("http://10.0.0.3/desc.xml"),
        ),
    );
    let second = store.upsert(
        ip("10.0.0.3"),
        SsdpResponse {
            server: Some("Box/2.0".into()),
            ..Default::default()
        },
    );
    assert!(!second.added);
    assert_eq!(second.id, first.id);
    assert_eq!(store.len(), 1);
    assert_eq!(store.devices()[0].server.as_deref(), Some("Box/2.0"));
}

#[test]
fn different_uuids_on_same_ip_are_distinct_devices() {
    let mut store = DeviceStore::new();
    let a = store.upsert(
        ip("10.0.0.4"),
        resp(Some("uuid:a"), Some("st-a"), Some("http://10.0.0.4:8000/a.xml")),
    );
    let b = store.upsert(
        ip("10.0.0.4"),
        resp(Some("uuid:b"), Some("st-b"), Some("http://10.0.0.4:8001/b.xml")),
    );
    assert!(a.added && b.added);
    assert_ne!(a.id, b.id);
    assert_eq!(store.len(), 2);
    let again = store.upsert(ip("10.0.0.4"), resp(Some("uuid:a::urn:x"), Some("st-a2"), None));
    assert!(!again.added);
    assert_eq!(again.id, a.id);
    assert_eq!(store.len(), 2);
}

#[test]
fn same_uuid_on_different_ips_does_not_hide_a_device() {
    let mut store = DeviceStore::new();
    let a = store.upsert(ip("10.0.0.5"), resp(Some("uuid:same"), Some("st"), None));
    let b = store.upsert(ip("10.0.0.6"), resp(Some("uuid:same"), Some("st"), None));
    assert!(a.added && b.added);
    assert_eq!(store.len(), 2);
}

#[test]
fn duplicates_without_usn_are_deduped_and_can_add_location() {
    let mut store = DeviceStore::new();
    let first = store.upsert(ip("10.0.0.7"), resp(None, Some("st"), None));
    let second = store.upsert(
        ip("10.0.0.7"),
        resp(None, None, Some("http://10.0.0.7:81/desc.xml")),
    );
    assert!(first.added);
    assert!(!second.added);
    assert_eq!(
        second.details_location.as_deref(),
        Some("http://10.0.0.7:81/desc.xml")
    );
    assert_eq!(store.len(), 1);
    assert_eq!(store.devices()[0].home_url, "http://10.0.0.7:81/");
    let third = store.upsert(
        ip("10.0.0.7"),
        resp(None, None, Some("http://10.0.0.7:81/desc.xml")),
    );
    assert_eq!(third.details_location, None);
}

#[test]
fn non_http_and_https_locations_are_handled() {
    let mut store = DeviceStore::new();
    let ftp = store.upsert(
        ip("10.0.0.8"),
        resp(Some("uuid:ftp"), None, Some("ftp://10.0.0.8/desc.xml")),
    );
    assert_eq!(ftp.details_location, None);
    let d = &store.devices()[0];
    assert_eq!(d.home_url, "http://10.0.0.8/");
    assert_eq!(d.location.as_deref(), Some("ftp://10.0.0.8/desc.xml"));

    let https = store.upsert(
        ip("10.0.0.9"),
        resp(
            Some("uuid:https"),
            None,
            Some("https://10.0.0.9:443/desc.xml"),
        ),
    );
    assert_eq!(https.details_location, None);
    assert_eq!(store.devices()[1].home_url, "https://10.0.0.9/");
}

#[test]
fn reset_clears_devices_and_restarts_ids() {
    let mut store = DeviceStore::new();
    store.upsert(ip("10.0.0.10"), resp(Some("uuid:a"), None, None));
    assert_eq!(store.len(), 1);
    store.clear();
    assert!(store.is_empty());
    let next = store.upsert(ip("10.0.0.11"), resp(Some("uuid:b"), None, None));
    assert_eq!(next.id, 1);
    assert_eq!(store.len(), 1);
}

#[test]
fn set_names_updates_only_the_target_device() {
    let mut store = DeviceStore::new();
    let a = store.upsert(ip("10.0.0.12"), resp(Some("uuid:a"), None, None));
    let b = store.upsert(ip("10.0.0.13"), resp(Some("uuid:b"), None, None));
    assert!(store.set_names(
        a.id,
        Some("Camera A".into()),
        Some("IPC-1".into()),
        Some("SN-A-001".into())
    ));
    assert!(!store.set_names(999, Some("Nobody".into()), None, None));
    assert_eq!(store.devices()[0].friendly_name.as_deref(), Some("Camera A"));
    assert_eq!(store.devices()[0].model_name.as_deref(), Some("IPC-1"));
    assert_eq!(store.devices()[0].serial_number.as_deref(), Some("SN-A-001"));
    assert_eq!(store.devices()[1].friendly_name, None);
    assert_eq!(store.devices()[1].serial_number, None);
    assert_eq!(store.devices()[1].id, b.id);
}

#[test]
fn sanitize_collapses_whitespace_control_and_truncates_by_chars() {
    assert_eq!(
        sanitize_text("  Living\n\tRoom\u{0}  &amp;  Kitchen  ", 80),
        "Living Room &amp; Kitchen"
    );
    assert_eq!(sanitize_text("中文名称\n型号", 4), "中文名称");
    assert_eq!(sanitize_text("abc def", 4), "abc");
    assert_eq!(sanitize_text("abc def", 5), "abc d");
    assert_eq!(sanitize_text("   \n\t", 10), "");
}
