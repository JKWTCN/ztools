use crate::{
    card_media::{hash, le32, media_dir, read_media, safe_media_name},
    module_card::{Card, MODULE_LIMIT, change_card_files, current_card, read_file, safe_metadata},
};
use serde::Serialize;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

const REFERENCE_WIDTH: u32 = 360;
const REFERENCE_HEIGHT: u32 = 240;
const REFERENCE_STRIDE: u32 = 368;
const REFERENCE_BYTES: u64 = 128 + 4 * REFERENCE_STRIDE as u64 * REFERENCE_HEIGHT as u64;
const NP3_LIMIT: u64 = 4095;
const CALIBRATION: &str = "Z72NPCAL.BIN";

#[derive(Serialize)]
pub struct ReferenceSlot {
    slot: u32,
    present: bool,
    valid: bool,
}

fn reference_header(header: &[u8], bytes: u64) -> bool {
    bytes == REFERENCE_BYTES
        && header.len() >= 16
        && &header[..4] == b"ZRF1"
        && le32(&header[4..]) == REFERENCE_WIDTH
        && le32(&header[8..]) == REFERENCE_HEIGHT
        && le32(&header[12..]) == REFERENCE_STRIDE
}

fn reference_name(slot: u32) -> String {
    format!("Z72REF{slot}.RFG")
}

pub fn list_references(card: &Card) -> Vec<ReferenceSlot> {
    (1..=6)
        .map(|slot| {
            let path = card.path().join(reference_name(slot));
            let file = safe_metadata(&path)
                .ok()
                .flatten()
                .filter(|file| file.is_file());
            let valid = file.as_ref().is_some_and(|file| {
                let mut header = [0; 16];
                file.len() == REFERENCE_BYTES
                    && File::open(&path)
                        .and_then(|mut file| file.read_exact(&mut header))
                        .is_ok()
                    && reference_header(&header, file.len())
            });
            ReferenceSlot {
                slot,
                present: file.is_some(),
                valid,
            }
        })
        .collect()
}

pub fn read_reference(card: &Card, slot: u32) -> Result<Vec<u8>, String> {
    if !(1..=6).contains(&slot) {
        return Err("构图参考图槽位必须是 1 至 6。".into());
    }
    let data = read_media(&card.path().join(reference_name(slot)), REFERENCE_BYTES)?;
    if !reference_header(&data, data.len() as u64) {
        return Err("文件不是 Z7II Extensions 支持的 360×240 RFG 参考图。".into());
    }
    Ok(data)
}

pub fn change_reference(
    card: &Card,
    backup: &Path,
    slot: u32,
    source: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let data = source
        .map(|path| read_media(path, REFERENCE_BYTES))
        .transpose()?;
    write_reference(card, backup, slot, data.as_deref())
}

pub fn write_reference(
    card: &Card,
    backup: &Path,
    slot: u32,
    data: Option<&[u8]>,
) -> Result<Option<PathBuf>, String> {
    if !(1..=6).contains(&slot) {
        return Err("构图参考图槽位必须是 1 至 6。".into());
    }
    if data.is_some_and(|bytes| !reference_header(bytes, bytes.len() as u64)) {
        return Err("文件不是 Z7II Extensions 支持的 360×240 RFG 参考图。".into());
    }
    change_card_files(
        card.path(),
        backup,
        &[(&reference_name(slot), data)],
        MODULE_LIMIT,
        || current_card(&card.id).map(|_| ()),
    )
}

#[derive(Serialize)]
struct Np3Entry {
    filename: String,
    version: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Np3Assets {
    presets: Vec<Np3Entry>,
    calibration: bool,
}

fn np3_filename(path: &Path) -> Option<&str> {
    let name = path.file_stem()?.to_str()?;
    let extension = path.extension()?.to_str()?;
    (safe_media_name(name) && extension.eq_ignore_ascii_case("np3"))
        .then(|| path.file_name()?.to_str())
        .flatten()
}

fn np3_version(bytes: &[u8]) -> Option<&'static str> {
    let mut fields = bytes.strip_prefix(b"NCP\0")?;
    let (mut version, mut base, mut name, mut curve) = (None, None, false, false);
    loop {
        let (tag, rest) = fields.split_first_chunk::<4>()?;
        let tag = u32::from_be_bytes(*tag);
        if tag == 0 {
            return match (version, base) {
                (Some("0300"), Some(_)) if rest.is_empty() && name => version,
                (Some("0310"), Some(0x0020)) if rest.is_empty() && name => version,
                (Some("0310"), Some(0x080f)) if rest.is_empty() && name && !curve => version,
                _ => None,
            };
        }
        let (size, rest) = rest.split_first_chunk::<4>()?;
        let (payload, next) = rest.split_at_checked(u32::from_be_bytes(*size) as usize)?;
        match tag {
            0x100 if version.is_none() => {
                version = Some(match payload {
                    b"0300" => "0300",
                    b"0310" => "0310",
                    _ => return None,
                });
            }
            0x200 if !name && payload.len() == 20 => {
                let text = payload.split(|&byte| byte == 0).next()?;
                name = text.iter().any(|&byte| byte != b' ')
                    && text.iter().all(|byte| (b' '..=b'~').contains(byte));
                if !name {
                    return None;
                }
            }
            0x300 if base.is_none() && payload.len() == 2 => {
                base = Some(u16::from_be_bytes([payload[0], payload[1]]));
            }
            2 if !curve => curve = true,
            0x100 | 0x200 | 0x300 | 2 => return None,
            _ => {}
        }
        fields = next;
    }
}

pub fn list_np3(card: &Card) -> Result<Np3Assets, String> {
    let directory = media_dir(card, "CUSTOMPC")?;
    let mut presets = Vec::new();
    match fs::read_dir(&directory) {
        Ok(entries) => {
            for entry in entries {
                let path = entry
                    .map_err(|error| format!("读取 CUSTOMPC 目录失败：{error}"))?
                    .path();
                if let Some(filename) = np3_filename(&path)
                    && safe_metadata(&path)
                        .is_ok_and(|file| file.is_some_and(|file| file.is_file()))
                {
                    presets.push(Np3Entry {
                        filename: filename.to_owned(),
                        version: read_file(&path, NP3_LIMIT)
                            .ok()
                            .flatten()
                            .and_then(|bytes| np3_version(&bytes)),
                    });
                }
            }
            presets.sort_by_key(|entry| entry.filename.to_ascii_lowercase());
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("读取 CUSTOMPC 目录失败：{error}")),
    }
    let calibration = safe_metadata(&card.path().join(CALIBRATION))
        .is_ok_and(|file| file.is_some_and(|file| file.is_file()));
    Ok(Np3Assets {
        presets,
        calibration,
    })
}

fn np3_imports(sources: &[PathBuf]) -> Result<Vec<(&str, Vec<u8>)>, String> {
    let mut names = HashSet::new();
    sources
        .iter()
        .map(|source| {
            let name = np3_filename(source)
                .ok_or_else(|| format!("NP3 文件名无效：{}", source.display()))?;
            if !names.insert(name.to_ascii_lowercase()) {
                return Err(format!("选择中有多个同名文件：{name}。"));
            }
            let data = read_media(source, NP3_LIMIT)?;
            if np3_version(&data).is_none() {
                return Err(format!("{name} 的 NP3 版本、文件头或预设名称不受支持。"));
            }
            Ok((name, data))
        })
        .collect()
}

pub fn import_np3(
    card: &Card,
    backup: &Path,
    sources: &[PathBuf],
) -> Result<Option<PathBuf>, String> {
    let files = np3_imports(sources)?;
    if files.is_empty() {
        return Err("请选择至少一个 NP3 文件。".into());
    }
    let changes: Vec<_> = files
        .iter()
        .map(|(name, data)| (*name, Some(data.as_slice())))
        .collect();
    let directory = media_dir(card, "CUSTOMPC")?;
    current_card(&card.id)?;
    fs::create_dir_all(&directory).map_err(|error| format!("无法创建 CUSTOMPC 目录：{error}"))?;
    change_card_files(&directory, backup, &changes, MODULE_LIMIT, || {
        current_card(&card.id).map(|_| ())
    })
}

pub fn remove_np3(card: &Card, backup: &Path, filename: &str) -> Result<Option<PathBuf>, String> {
    if np3_filename(Path::new(filename)) != Some(filename) {
        return Err("NP3 文件名无效。".into());
    }
    change_card_files(
        &media_dir(card, "CUSTOMPC")?,
        backup,
        &[(filename, None)],
        MODULE_LIMIT,
        || current_card(&card.id).map(|_| ()),
    )
}

fn valid_calibration(data: &[u8]) -> bool {
    if data.len() < 12 || &data[..4] != b"NPC1" || (data.len() - 12) % 112 != 0 {
        return false;
    }
    let count = (data.len() - 12) / 112;
    let checksum = data.len() - 4;
    count > 0
        && count == le32(&data[4..]) as usize
        && hash(data[..checksum].iter().copied()) == le32(&data[checksum..])
}

pub fn change_calibration(
    card: &Card,
    backup: &Path,
    source: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let data = source
        .map(|path| -> Result<Vec<u8>, String> {
            let bytes = read_media(path, MODULE_LIMIT)?;
            if !valid_calibration(&bytes) {
                return Err("NP3 校准文件的格式或校验值无效。".into());
            }
            Ok(bytes)
        })
        .transpose()?;
    change_card_files(
        card.path(),
        backup,
        &[(CALIBRATION, data.as_deref())],
        MODULE_LIMIT,
        || current_card(&card.id).map(|_| ()),
    )
}
