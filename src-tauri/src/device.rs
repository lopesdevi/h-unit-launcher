//! Hardware-bound device ID used to allow a single AI analysis per PC.
//!
//! Built from the SMBIOS system UUID and the baseboard identity, which survive app
//! reinstalls and Windows reinstalls. Only a salted SHA-256 leaves the machine; the
//! raw identifiers are never sent. A GPU swap keeps the same ID on purpose: the limit
//! is per computer.

use sha2::{Digest, Sha256};

const salt: &str = "h-unit-launcher/device/v1";

#[derive(Debug, Default, PartialEq)]
pub struct Smbios {
    pub system_uuid: Option<[u8; 16]>,
    pub board_manufacturer: Option<String>,
    pub board_product: Option<String>,
    pub board_serial: Option<String>,
}

fn placeholder(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower
            .chars()
            .all(|c| c == '0' || c == ' ' || c == '.' || c == '-')
        || [
            "default string",
            "to be filled by o.e.m.",
            "to be filled by oem",
            "system serial number",
            "not applicable",
            "none",
            "n/a",
            "base board serial number",
            "123456789",
        ]
        .contains(&lower.as_str())
}

/// Parses the raw SMBIOS table returned by GetSystemFirmwareTable('RSMB').
pub fn parse(raw: &[u8]) -> Smbios {
    let mut out = Smbios::default();
    if raw.len() < 8 {
        return out;
    }
    let length = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;
    let table = &raw[8..raw.len().min(8 + length)];
    let mut offset = 0;
    while offset + 4 <= table.len() {
        let kind = table[offset];
        let formatted = table[offset + 1] as usize;
        if formatted < 4 || offset + formatted > table.len() {
            break;
        }
        let area = &table[offset..offset + formatted];
        // Strings follow the formatted area and end with a double NUL.
        let mut strings = Vec::new();
        let mut cursor = offset + formatted;
        loop {
            let end = match table[cursor.min(table.len())..]
                .iter()
                .position(|b| *b == 0)
            {
                Some(position) => cursor + position,
                None => table.len(),
            };
            if end == cursor {
                cursor += 1;
                break;
            }
            strings.push(
                String::from_utf8_lossy(&table[cursor..end])
                    .trim()
                    .to_string(),
            );
            cursor = end + 1;
            if cursor >= table.len() {
                break;
            }
        }
        if strings.is_empty() {
            cursor += 1;
        }
        let string = |index: usize| -> Option<String> {
            let number = *area.get(index)? as usize;
            let value = strings.get(number.checked_sub(1)?)?.clone();
            (!placeholder(&value)).then_some(value)
        };
        match kind {
            1 if formatted >= 0x18 => {
                let mut uuid = [0u8; 16];
                uuid.copy_from_slice(&area[8..24]);
                if !uuid.iter().all(|b| *b == 0) && !uuid.iter().all(|b| *b == 0xFF) {
                    out.system_uuid = Some(uuid);
                }
            }
            2 if formatted >= 8 => {
                out.board_manufacturer = string(4);
                out.board_product = string(5);
                out.board_serial = string(7);
            }
            127 => break,
            _ => {}
        }
        offset = cursor;
    }
    out
}

fn read_smbios() -> Option<Vec<u8>> {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) } as usize;
    if size == 0 || size > 1 << 20 {
        return None;
    }
    let mut buffer = vec![0u8; size];
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(&mut buffer)) } as usize;
    (written == size).then_some(buffer)
}

fn machine_guid() -> Option<String> {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Cryptography")
        .ok()?
        .get_value::<String, _>("MachineGuid")
        .ok()
}

/// Identity parts in a fixed order. MachineGuid is only a fallback, because it changes
/// when Windows is reinstalled.
pub fn identity(smbios: &Smbios, fallback: Option<String>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(uuid) = smbios.system_uuid {
        parts.push(format!(
            "uuid:{}",
            uuid.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
    }
    if let Some(serial) = &smbios.board_serial {
        parts.push(format!(
            "board:{}|{}|{serial}",
            smbios.board_manufacturer.as_deref().unwrap_or(""),
            smbios.board_product.as_deref().unwrap_or("")
        ));
    }
    if parts.is_empty() {
        parts.push(format!("machine:{}", fallback?));
    }
    Some(parts.join(";"))
}

pub fn hash(identity: &str) -> String {
    Sha256::digest(format!("{salt}\n{identity}").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Salted SHA-256 device ID, or None when the PC exposes no stable identifier.
pub fn device_id() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(value) = std::env::var("HUNIT_QA_DEVICE") {
        return Some(hash(&format!("qa:{value}")));
    }
    let smbios = read_smbios().map(|raw| parse(&raw)).unwrap_or_default();
    identity(&smbios, machine_guid()).map(|identity| hash(&identity))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn structure(kind: u8, area: &[u8], strings: &[&str]) -> Vec<u8> {
        let mut out = vec![kind, (area.len() + 4) as u8, 0, 0];
        out.extend_from_slice(area);
        if strings.is_empty() {
            out.extend_from_slice(&[0, 0]);
        } else {
            for s in strings {
                out.extend_from_slice(s.as_bytes());
                out.push(0);
            }
            out.push(0);
        }
        out
    }

    #[test]
    fn parses_system_and_board_identity() {
        let mut system = vec![0u8; 0x18 - 4];
        system[4..20].copy_from_slice(&[7u8; 16]);
        let mut board = vec![0u8; 8 - 4];
        board[0] = 1;
        board[1] = 2;
        board[3] = 3;
        let mut table = structure(1, &system, &[]);
        table.extend(structure(2, &board, &["MSI", "A520M-HVS", "SERIAL-42"]));
        table.extend(structure(127, &[], &[]));
        let mut raw = vec![0, 3, 4, 0];
        raw.extend_from_slice(&(table.len() as u32).to_le_bytes());
        raw.extend(table);
        let parsed = parse(&raw);
        assert_eq!(parsed.system_uuid, Some([7u8; 16]));
        assert_eq!(parsed.board_serial.as_deref(), Some("SERIAL-42"));
        assert_eq!(parsed.board_product.as_deref(), Some("A520M-HVS"));
        let id = identity(&parsed, Some("guid".into())).unwrap();
        assert!(id.starts_with("uuid:0707") && id.contains("board:MSI|A520M-HVS|SERIAL-42"));
        assert_eq!(hash(&id).len(), 64);
    }

    #[test]
    fn ignores_placeholders_and_falls_back() {
        let mut board = vec![0u8; 4];
        board[3] = 1;
        let mut table = structure(2, &board, &["Default string"]);
        table.extend(structure(127, &[], &[]));
        let mut raw = vec![0, 3, 4, 0];
        raw.extend_from_slice(&(table.len() as u32).to_le_bytes());
        raw.extend(table);
        let parsed = parse(&raw);
        assert_eq!(parsed.board_serial, None);
        assert_eq!(
            identity(&parsed, Some("abc".into())).unwrap(),
            "machine:abc"
        );
        assert_eq!(identity(&parsed, None), None);
        assert_eq!(parse(&[1, 2]), Smbios::default());
    }

    /// Shows which identifiers this PC exposes, without printing them.
    #[test]
    #[ignore = "prints identity sources of this machine"]
    fn print_identity_sources() {
        let smbios = read_smbios().map(|raw| parse(&raw)).unwrap_or_default();
        let identity = identity(&smbios, machine_guid()).unwrap_or_default();
        let kinds: Vec<&str> = identity
            .split(';')
            .filter_map(|p| p.split(':').next())
            .collect();
        println!("sources: {kinds:?}");
    }

    #[test]
    fn local_device_id_is_stable() {
        let first = device_id().expect("this PC exposes SMBIOS or MachineGuid");
        assert_eq!(first, device_id().unwrap());
        assert_eq!(first.len(), 64);
    }
}
