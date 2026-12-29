//! Writes the data log of WPILib, version 1.0, which AdvantageScope reads:
//! https://github.com/wpilibsuite/allwpilib/blob/v2026.2.1/wpiutil/doc/datalog.adoc and struct.adoc in the same directory.

use std::collections::HashMap;

/// Structures of WPILib that we use, with the ones that they contain first
const SCHEMAS: [(&str, &str); 8] = [
    ("Translation2d", "double x;double y"),
    ("Rotation2d", "double value"),
    ("Pose2d", "Translation2d translation;Rotation2d rotation"),
    ("Translation3d", "double x;double y;double z"),
    ("Quaternion", "double w;double x;double y;double z"),
    ("Rotation3d", "Quaternion q"),
    ("Pose3d", "Translation3d translation;Rotation3d rotation"),
    ("SwerveModuleState", "double speed;Rotation2d angle"),
];

pub struct Log {
    pub bytes: Vec<u8>,
    /// Number of each entry and its last value; a value that stays equal is not written again
    entries: HashMap<String, (u32, Vec<u8>)>,
}

fn short(v: u64) -> Vec<u8> {
    let used = (8 - v.leading_zeros() as usize / 8).max(1);
    v.to_le_bytes()[..used].to_vec()
}

fn text(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u32).to_le_bytes());
    out.extend(s.as_bytes());
}

impl Log {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Log {
        let mut bytes = b"WPILOG".to_vec();
        bytes.extend(0x0100u16.to_le_bytes());
        text(&mut bytes, "");
        let mut log = Log { bytes, entries: HashMap::new() };
        for (name, schema) in SCHEMAS {
            log.put(&format!("/.schema/struct:{name}"), "structschema", 0, schema.as_bytes().to_vec());
        }
        log
    }

    fn record(&mut self, id: u32, us: u64, data: &[u8]) {
        let (id, size, time) = (short(id as u64), short(data.len() as u64), short(us));
        self.bytes.push(((id.len() - 1) | ((size.len() - 1) << 2) | ((time.len() - 1) << 4)) as u8);
        for part in [&id[..], &size, &time, data] {
            self.bytes.extend(part);
        }
    }

    fn put(&mut self, name: &str, kind: &str, us: u64, data: Vec<u8>) {
        let next = self.entries.len() as u32 + 1;
        let id = match self.entries.get_mut(name) {
            Some((_, last)) if *last == data => return,
            Some((id, last)) => {
                last.clone_from(&data);
                *id
            }
            None => {
                let mut start = vec![0];
                start.extend(next.to_le_bytes());
                text(&mut start, name);
                text(&mut start, kind);
                text(&mut start, "");
                self.record(0, us, &start);
                self.entries.insert(name.into(), (next, data.clone()));
                next
            }
        };
        self.record(id, us, &data);
    }

    pub fn double(&mut self, name: &str, us: u64, v: f64) {
        self.put(name, "double", us, v.to_le_bytes().into());
    }

    pub fn boolean(&mut self, name: &str, us: u64, v: bool) {
        self.put(name, "boolean", us, vec![v as u8]);
    }

    pub fn string(&mut self, name: &str, us: u64, v: &str) {
        self.put(name, "string", us, v.as_bytes().into());
    }

    /// All our structures contain only numbers of 8 bytes
    pub fn structure(&mut self, name: &str, kind: &str, many: bool, us: u64, values: &[f64]) {
        let kind = format!("struct:{kind}{}", if many { "[]" } else { "" });
        self.put(name, &kind, us, values.iter().flat_map(|v| v.to_le_bytes()).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_are_those_of_the_examples_in_the_specification() {
        let mut log = Log { bytes: vec![], entries: HashMap::new() };
        log.put("test", "int64", 1_000_000, 3i64.to_le_bytes().into());
        let start = [0x20, 0, 0x1a, 0x40, 0x42, 0x0f, 0, 1, 0, 0, 0, 4, 0, 0, 0, b't', b'e', b's', b't', 5, 0, 0, 0, b'i', b'n', b't', b'6', b'4', 0, 0, 0, 0];
        let value = [0x20, 1, 8, 0x40, 0x42, 0x0f, 3, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(log.bytes, [&start[..], &value].concat());
        log.put("test", "int64", 2_000_000, 3i64.to_le_bytes().into());
        assert_eq!(log.bytes.len(), 46, "an equal value is not written again");
        assert_eq!(&Log::new().bytes[..12], [0x57, 0x50, 0x49, 0x4c, 0x4f, 0x47, 0, 1, 0, 0, 0, 0]);
    }
}
