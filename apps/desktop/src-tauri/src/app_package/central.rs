//! The zip's own end-of-central-directory and central directory, read
//! directly. The `zip` crate keys its index by name, so two entries with one
//! name would collapse into one; the contract's `duplicate_entry` needs every
//! entry as written, in order, and the entry count before the index is read.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const EOCD_SIG: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];
const ZIP64_LOCATOR_SIG: [u8; 4] = [0x50, 0x4B, 0x06, 0x07];
const ZIP64_EOCD_SIG: [u8; 4] = [0x50, 0x4B, 0x06, 0x06];
const CENTRAL_SIG: [u8; 4] = [0x50, 0x4B, 0x01, 0x02];

/// One central-directory entry, as written.
#[derive(Debug, Clone)]
pub struct CentralEntry {
    pub raw_name: Vec<u8>,
    pub name: String,
    pub flags: u16,
    pub external_attr: u32,
}

impl CentralEntry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
    pub fn is_symlink(&self) -> bool {
        (self.external_attr >> 16) & 0o170_000 == 0o120_000
    }
    pub fn is_encrypted(&self) -> bool {
        self.flags & 0x1 != 0
    }
}

pub struct CentralDirectory {
    /// The count the end record declares (Zip64 when the classic one is full).
    pub declared_count: u64,
    pub entries: Vec<CentralEntry>,
}

fn u16_at(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}
fn u32_at(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}
fn u64_at(buf: &[u8], at: usize) -> u64 {
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&buf[at..at + 8]);
    u64::from_le_bytes(bytes)
}

fn read_at(file: &mut File, offset: u64, len: usize) -> Result<Vec<u8>, String> {
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| error.to_string())?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf)
        .map_err(|error| error.to_string())?;
    Ok(buf)
}

/// The declared entry count only, read from the end of the file. `None`
/// when there is no end record. Reading stops here when the count is over
/// `cap`, before the directory itself is touched.
pub fn read(path: &Path, cap: u64) -> Result<CentralDirectory, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let size = file
        .seek(SeekFrom::End(0))
        .map_err(|error| error.to_string())?;
    let tail_len = size.min(65_535 + 22);
    let tail = read_at(&mut file, size - tail_len, tail_len as usize)?;
    let eocd = tail
        .windows(4)
        .rposition(|window| window == EOCD_SIG)
        .filter(|&at| tail.len() - at >= 22)
        .ok_or_else(|| "not a zip file".to_string())?;
    let eocd_offset = size - tail_len + eocd as u64;
    let mut count = u64::from(u16_at(&tail, eocd + 10));
    let mut cd_size = u64::from(u32_at(&tail, eocd + 12));
    let mut cd_offset = u64::from(u32_at(&tail, eocd + 16));
    let mut cd_end = eocd_offset;
    if count == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
        if eocd_offset < 20 {
            return Err("missing Zip64 locator".into());
        }
        let locator = read_at(&mut file, eocd_offset - 20, 20)?;
        if locator[..4] != ZIP64_LOCATOR_SIG {
            return Err("missing Zip64 locator".into());
        }
        let record_offset = u64_at(&locator, 8);
        let record = read_at(&mut file, record_offset, 56)?;
        if record[..4] != ZIP64_EOCD_SIG {
            return Err("missing Zip64 end record".into());
        }
        count = u64_at(&record, 32);
        cd_size = u64_at(&record, 40);
        cd_offset = u64_at(&record, 48);
        cd_end = record_offset;
    }
    if count > cap {
        return Ok(CentralDirectory {
            declared_count: count,
            entries: Vec::new(),
        });
    }
    // Data prepended to the archive shifts every offset by the same amount;
    // the directory sits right before its end record.
    let cd_start = cd_end.checked_sub(cd_size).unwrap_or(cd_offset);
    if cd_size > size {
        return Err("central directory larger than the file".into());
    }
    let cd = read_at(&mut file, cd_start, cd_size as usize)?;
    let mut entries = Vec::new();
    let mut at = 0usize;
    while at + 46 <= cd.len() && cd[at..at + 4] == CENTRAL_SIG {
        let flags = u16_at(&cd, at + 8);
        let name_len = usize::from(u16_at(&cd, at + 28));
        let extra_len = usize::from(u16_at(&cd, at + 30));
        let comment_len = usize::from(u16_at(&cd, at + 32));
        let external_attr = u32_at(&cd, at + 38);
        let name_start = at + 46;
        let next = name_start + name_len + extra_len + comment_len;
        if next > cd.len() {
            return Err("central directory entry cut short".into());
        }
        let raw_name = cd[name_start..name_start + name_len].to_vec();
        let name = String::from_utf8_lossy(&raw_name).into_owned();
        entries.push(CentralEntry {
            raw_name,
            name,
            flags,
            external_attr,
        });
        at = next;
    }
    Ok(CentralDirectory {
        declared_count: count,
        entries,
    })
}
