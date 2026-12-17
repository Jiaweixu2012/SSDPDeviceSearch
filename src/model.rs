use crate::ssdp::{derive_home_url, fallback_home_url, SsdpResponse};
use std::collections::HashMap;
use std::net::IpAddr;
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: u64,
    pub ip: IpAddr,
    pub home_url: String,
    pub location: Option<String>,
    pub usn: Option<String>,
    pub st: Option<String>,
    pub server: Option<String>,
    pub cache_control: Option<String>,
    pub friendly_name: Option<String>,
    pub model_name: Option<String>,
    pub serial_number: Option<String>,
    uuid: Option<String>,
    home_from_location: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upsert {
    pub id: u64,
    pub added: bool,
    pub details_location: Option<String>,
}

#[derive(Default)]
pub struct DeviceStore {
    devices: Vec<Device>,
    index: HashMap<String, usize>,
}

impl DeviceStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.devices.clear();
        self.index.clear();
    }

    pub fn devices(&self) -> &[Device] {
        &self.devices
    }

    pub fn len(&self) -> usize {
        self.devices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.devices.is_empty()
    }

    /// Insert a response or merge it into an existing device.
    ///
    /// Identity is the source IP plus the UUID from USN (case-insensitive). Responses without a
    /// usable USN fall back to the IP, and are merged with the sole UUID device on that IP when
    /// there is exactly one.
    pub fn upsert(&mut self, ip: IpAddr, response: SsdpResponse) -> Upsert {
        let uuid = response.usn.as_deref().and_then(usn_uuid);
        let ip_key = ip.to_string();
        let bare_key = format!("{ip_key}|-");
        let key_for = |uuid: &Option<String>| match uuid {
            Some(uuid) => format!("{ip_key}|{uuid}"),
            None => bare_key.clone(),
        };

        let existing_index = match &uuid {
            Some(uuid) => {
                let key = format!("{ip_key}|{uuid}");
                match self.index.get(&key).copied() {
                    Some(index) => Some(index),
                    None => match self.index.get(&bare_key).copied() {
                        Some(fallback_index) => {
                            self.index.remove(&bare_key);
                            self.devices[fallback_index].uuid = Some(uuid.clone());
                            self.index.insert(key, fallback_index);
                            Some(fallback_index)
                        }
                        None => None,
                    },
                }
            }
            None => match self.index.get(&bare_key).copied() {
                Some(index) => Some(index),
                None => {
                    let mut on_ip = self
                        .devices
                        .iter()
                        .enumerate()
                        .filter(|(_, device)| device.ip == ip)
                        .map(|(index, _)| index);
                    match (on_ip.next(), on_ip.next()) {
                        (Some(only), None) => Some(only),
                        _ => None,
                    }
                }
            },
        };

        if let Some(index) = existing_index {
            let details_location = merge_into(&mut self.devices[index], response);
            return Upsert {
                id: self.devices[index].id,
                added: false,
                details_location,
            };
        }

        let (home_url, home_from_location, details_location) =
            match response.location.as_deref().and_then(derive_home_url) {
                Some(home_url) => {
                    let details = response.location.as_deref().and_then(http_details_url);
                    (home_url, true, details)
                }
                None => (fallback_home_url(ip), false, None),
            };

        let id = self.devices.len() as u64 + 1;
        let device = Device {
            id,
            ip,
            home_url,
            home_from_location,
            uuid: uuid.clone(),
            location: response.location,
            usn: response.usn,
            st: response.st,
            server: response.server,
            cache_control: response.cache_control,
            friendly_name: None,
            model_name: None,
            serial_number: None,
        };
        let key = key_for(&uuid);
        self.index.insert(key, self.devices.len());
        self.devices.push(device);

        Upsert {
            id,
            added: true,
            details_location,
        }
    }

    pub fn set_names(
        &mut self,
        id: u64,
        friendly_name: Option<String>,
        model_name: Option<String>,
        serial_number: Option<String>,
    ) -> bool {
        let Some(index) = id.checked_sub(1).map(|index| index as usize) else {
            return false;
        };
        let Some(device) = self.devices.get_mut(index) else {
            return false;
        };
        if device.id != id {
            return false;
        }
        if friendly_name.is_some() {
            device.friendly_name = friendly_name;
        }
        if model_name.is_some() {
            device.model_name = model_name;
        }
        if serial_number.is_some() {
            device.serial_number = serial_number;
        }
        true
    }
}

fn merge_into(device: &mut Device, response: SsdpResponse) -> Option<String> {
    let mut details_location = None;
    let names_missing = device.friendly_name.is_none() && device.model_name.is_none();

    if let Some(location) = response.location {
        if device.location.is_none() || !device.home_from_location {
            match derive_home_url(&location) {
                Some(home_url) => {
                    device.home_url = home_url;
                    device.home_from_location = true;
                    device.location = Some(location.clone());
                    if names_missing {
                        details_location = http_details_url(&location);
                    }
                }
                None => {
                    if device.location.is_none() {
                        device.location = Some(location);
                    }
                }
            }
        }
    }
    if device.usn.is_none() {
        device.usn = response.usn;
    }
    if device.st.is_none() {
        device.st = response.st;
    }
    if device.server.is_none() {
        device.server = response.server;
    }
    if device.cache_control.is_none() {
        device.cache_control = response.cache_control;
    }
    details_location
}

fn http_details_url(location: &str) -> Option<String> {
    let parsed = Url::parse(location.trim()).ok()?;
    if parsed.scheme() == "http" && parsed.host().is_some() {
        Some(location.trim().to_string())
    } else {
        None
    }
}

/// Extract the lower-cased UUID from a USN such as `uuid:abc::urn:...`.
pub fn usn_uuid(usn: &str) -> Option<String> {
    let (scheme, rest) = usn.trim().split_once(':')?;
    if !scheme.eq_ignore_ascii_case("uuid") {
        return None;
    }
    let value = rest.split("::").next()?.trim();
    if value.is_empty() || value.starts_with(':') {
        return None;
    }
    Some(value.to_ascii_lowercase())
}

/// Collapse whitespace/control characters for display and truncate to `max_chars` characters.
pub fn sanitize_text(input: &str, max_chars: usize) -> String {
    let mut output = String::new();
    let mut count = 0usize;
    let mut pending_space = false;

    for ch in input.chars() {
        if ch.is_whitespace() || ch.is_control() {
            if !output.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            if count + 2 > max_chars {
                break;
            }
            output.push(' ');
            count += 1;
            pending_space = false;
        }
        if count >= max_chars {
            break;
        }
        output.push(ch);
        count += 1;
    }
    output
}
