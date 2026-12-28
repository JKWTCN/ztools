use crate::module_card::{
    Card, MODULE_LIMIT, change_card_files, current_card, read_file, safe_metadata,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

const SAMPLE_RATE: usize = 48_000;
const WAV_LIMIT: u64 = (SAMPLE_RATE * 4 + 4096) as u64;
const LUT_CURVES_BYTES: usize = 3 * 129 * 2;
const LUT_BYTES: usize = 16 + LUT_CURVES_BYTES + 6 * 32 * 2;
const Y3D2_BYTES: usize = 5_373_952;
const Y3D3_LIMIT: usize = 8 * 1024 * 1024 + 640 * 1024;
const Y3D4_BYTES: usize = 3 * 256 * 256 * 256;
const TABLE_LIMIT: u64 = (16 + Y3D4_BYTES) as u64;
const LUT_SLOTS: usize = 16;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WavInfo {
    channels: usize,
    duration_ms: usize,
}

#[derive(Serialize)]
pub struct ShutterSlot {
    slot: u32,
    present: bool,
    audio: Option<WavInfo>,
}

fn le16(data: &[u8]) -> u16 {
    u16::from_le_bytes([data[0], data[1]])
}

pub fn le32(data: &[u8]) -> u32 {
    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
}

pub fn wav_info(bytes: &[u8]) -> Option<WavInfo> {
    // Match the camera's RIFF parser, including chunk padding and the one-second limit.
    if bytes.len() < 44
        || bytes.len() as u64 > WAV_LIMIT
        || &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"WAVE"
        || le32(&bytes[4..]) as usize != bytes.len() - 8
    {
        return None;
    }
    let mut chunks = &bytes[12..];
    let mut channels = None;
    let mut sample_bytes = None;
    while !chunks.is_empty() {
        let header = chunks.get(..8)?;
        let len = le32(&header[4..]) as usize;
        let payload = chunks.get(8..)?.get(..len)?;
        match &header[..4] {
            b"fmt " => {
                if channels.is_some() || payload.len() < 16 {
                    return None;
                }
                let count = le16(&payload[2..]) as usize;
                if le16(payload) != 1
                    || !matches!(count, 1 | 2)
                    || le32(&payload[4..]) as usize != SAMPLE_RATE
                    || le32(&payload[8..]) as usize != SAMPLE_RATE * count * 2
                    || le16(&payload[12..]) as usize != count * 2
                    || le16(&payload[14..]) != 16
                {
                    return None;
                }
                channels = Some(count);
            }
            b"data" => {
                if sample_bytes.replace(len).is_some() {
                    return None;
                }
            }
            _ => {}
        }
        chunks = chunks.get(8 + len + (len & 1)..)?;
    }
    let channels = channels?;
    let bytes = sample_bytes?;
    let alignment = channels * 2;
    if bytes == 0 || bytes > SAMPLE_RATE * alignment || bytes % alignment != 0 {
        return None;
    }
    let frames = bytes / alignment;
    Some(WavInfo {
        channels,
        duration_ms: (frames * 1000).div_ceil(SAMPLE_RATE),
    })
}

fn shutter_name(slot: u32) -> Result<String, String> {
    if !(1..=5).contains(&slot) {
        return Err("快门声槽位必须是 1 至 5。".into());
    }
    Ok(format!("SHUTTER{slot}.WAV"))
}

pub fn read_media(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    read_file(path, limit)
        .map_err(|error| format!("无法读取 {}：{error}", path.display()))?
        .ok_or_else(|| format!("找不到 {}。", path.display()))
}

pub fn list_shutter_slots(card: &Card) -> Vec<ShutterSlot> {
    (1..=5)
        .map(|slot| {
            let path = card.path().join(format!("SHUTTER{slot}.WAV"));
            let present = safe_metadata(&path)
                .is_ok_and(|metadata| metadata.is_some_and(|file| file.is_file()));
            let audio = read_file(&path, WAV_LIMIT)
                .ok()
                .flatten()
                .and_then(|bytes| wav_info(&bytes));
            ShutterSlot {
                slot,
                present,
                audio,
            }
        })
        .collect()
}

pub fn shutter_audio(card: &Card, slot: u32) -> Result<Vec<u8>, String> {
    read_shutter_wav(&card.path().join(shutter_name(slot)?))
}

fn read_shutter_wav(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = read_media(path, WAV_LIMIT)?;
    if wav_info(&bytes).is_none() {
        return Err("相机需要最长 1 秒的 48 kHz、16 位 PCM 单声道或双声道 WAV。".into());
    }
    Ok(bytes)
}

pub fn change_shutter(
    card: &Card,
    backup_parent: &Path,
    slot: u32,
    source: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let data = source.map(|path| read_media(path, WAV_LIMIT)).transpose()?;
    write_shutter(card, backup_parent, slot, data.as_deref())
}

pub fn write_shutter(
    card: &Card,
    backup_parent: &Path,
    slot: u32,
    data: Option<&[u8]>,
) -> Result<Option<PathBuf>, String> {
    let name = shutter_name(slot)?;
    if data.is_some_and(|bytes| wav_info(bytes).is_none()) {
        return Err("相机需要最长 1 秒的 48 kHz、16 位 PCM 单声道或双声道 WAV。".into());
    }
    change_card_files(
        card.path(),
        backup_parent,
        &[(&name, data)],
        MODULE_LIMIT,
        || current_card(&card.id).map(|_| ()),
    )
}

#[derive(Clone, Copy, Serialize)]
enum LutFormat {
    Y3D2,
    Y3D3,
    Y3D4,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LutEntry {
    name: String,
    has_preview: bool,
    has_table: bool,
    preview_valid: bool,
    format: Option<LutFormat>,
    slot: Option<usize>,
}

pub fn media_dir(card: &Card, name: &str) -> Result<PathBuf, String> {
    let directory = card.path().join(name);
    if safe_metadata(&directory)
        .map_err(|error| format!("无法访问 {name} 目录：{error}"))?
        .is_some_and(|metadata| !metadata.is_dir())
    {
        return Err(format!("卡上的 {name} 路径已被文件占用。"));
    }
    Ok(directory)
}

pub fn hash(bytes: impl IntoIterator<Item = u8>) -> u32 {
    bytes.into_iter().fold(2_166_136_261, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

fn valid_preview(bytes: &[u8]) -> bool {
    if bytes.len() != LUT_BYTES
        || &bytes[..4] != b"ISP1"
        || bytes[8..16] != [0; 8]
        || hash(bytes[16..].iter().copied()) != le32(&bytes[4..])
    {
        return false;
    }
    let (curves, chroma) = bytes[16..].split_at(LUT_CURVES_BYTES);
    curves.chunks_exact(129 * 2).all(|curve| {
        let mut minimum = 0;
        for knot in curve.chunks_exact(2).map(le16) {
            if !(minimum..=4095).contains(&knot) {
                return false;
            }
            minimum = knot;
        }
        true
    }) && chroma
        .chunks_exact(2)
        .all(|word| (-128..=128).contains(&(le16(word) as i16)))
}

fn table_format(header: &[u8], size: usize) -> Option<LutFormat> {
    let header = header.get(..16)?;
    let length = le32(&header[12..]) as usize;
    if le32(&header[8..]) != 256 || size != length + 16 {
        return None;
    }
    match &header[..4] {
        b"Y3D2" if length == Y3D2_BYTES => Some(LutFormat::Y3D2),
        b"Y3D3" if length > Y3D2_BYTES && length <= Y3D3_LIMIT && length % 64 == 0 => {
            Some(LutFormat::Y3D3)
        }
        b"Y3D4" if length == Y3D4_BYTES => Some(LutFormat::Y3D4),
        _ => None,
    }
}

fn check_pair(preview: &[u8], table: &[u8]) -> Result<(), String> {
    if !valid_preview(preview) {
        return Err("LUT 取景文件的格式或校验值无效。".into());
    }
    if table_format(table, table.len()).is_none() {
        return Err("Y3D 文件的格式或长度无效。".into());
    }
    // The camera seeds the Y3D payload checksum with the complete preview file.
    if hash(preview.iter().chain(&table[16..]).copied()) != le32(&table[4..]) {
        return Err("LUT 和 Y3D 校验值不匹配，请选择由同一次转换生成的文件对。".into());
    }
    Ok(())
}

pub fn safe_media_name(name: &str) -> bool {
    let dos_name = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(dos_name.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (dos_name.len() == 4
            && (dos_name.starts_with("COM") || dos_name.starts_with("LPT"))
            && dos_name.as_bytes()[3].is_ascii_digit());
    !name.trim().is_empty()
        && name.len() <= 105
        && !reserved
        && name
            .bytes()
            .all(|byte| (b' '..=b'~').contains(&byte) && !b"\\/:*?\"<>|".contains(&byte))
}

pub fn list_luts(card: &Card) -> Result<Vec<LutEntry>, String> {
    let directory = media_dir(card, "LUT")?;
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("读取 LUT 目录失败：{error}")),
    };
    let mut groups = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let Some(name) = path
            .file_stem()
            .and_then(|name| name.to_str())
            .filter(|name| safe_media_name(name))
        else {
            continue;
        };
        let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
            continue;
        };
        let preview = ext.eq_ignore_ascii_case("LUT");
        if !preview && !ext.eq_ignore_ascii_case("Y3D") {
            continue;
        }
        let Some(file) = safe_metadata(&path)
            .ok()
            .flatten()
            .filter(|file| file.is_file())
        else {
            continue;
        };
        let group = groups
            .entry(name.to_ascii_lowercase())
            .or_insert_with(|| LutEntry {
                name: name.to_owned(),
                has_preview: false,
                has_table: false,
                preview_valid: false,
                format: None,
                slot: None,
            });
        if preview {
            group.name = name.to_owned();
            group.has_preview = true;
            group.preview_valid = read_file(&path, LUT_BYTES as u64)
                .ok()
                .flatten()
                .is_some_and(|bytes| valid_preview(&bytes));
        } else {
            group.has_table = true;
            let mut header = [0; 16];
            if File::open(path)
                .and_then(|mut input| input.read_exact(&mut header))
                .is_ok()
            {
                group.format = table_format(&header, file.len() as usize);
            }
        }
    }
    let mut slot = 0;
    Ok(groups
        .into_values()
        .map(|mut entry| {
            if entry.preview_valid && entry.format.is_some() && slot < LUT_SLOTS {
                slot += 1;
                entry.slot = Some(slot);
            }
            entry
        })
        .collect())
}

pub fn lut_name_valid(name: &str) -> bool {
    safe_media_name(name)
        && name.len() <= 19
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b" -_".contains(&byte))
}

pub fn import_lut(
    card: &Card,
    backup_parent: &Path,
    preview: &Path,
    table: &Path,
) -> Result<Option<PathBuf>, String> {
    let Some(name) = preview
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| lut_name_valid(name))
    else {
        return Err("LUT 文件名请使用 1–19 个英文字母、数字、空格、短横线或下划线。".into());
    };
    if !preview
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("LUT"))
        || !table
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("Y3D"))
        || !table
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| stem.eq_ignore_ascii_case(name))
    {
        return Err("请选择同名的 .LUT 和 .Y3D 文件。".into());
    }
    let preview = read_media(preview, LUT_BYTES as u64)?;
    let table = read_media(table, TABLE_LIMIT)?;
    write_lut_pair(card, backup_parent, name, &preview, &table)
}

pub fn write_lut_pair(
    card: &Card,
    backup_parent: &Path,
    name: &str,
    preview: &[u8],
    table: &[u8],
) -> Result<Option<PathBuf>, String> {
    if !lut_name_valid(name) {
        return Err("LUT 文件名请使用 1–19 个英文字母、数字、空格、短横线或下划线。".into());
    }
    check_pair(preview, table)?;

    let directory = media_dir(card, "LUT")?;
    current_card(&card.id)?;
    fs::create_dir_all(&directory).map_err(|error| format!("无法创建 LUT 目录：{error}"))?;
    let preview_name = format!("{name}.LUT");
    let table_name = format!("{name}.Y3D");
    change_card_files(
        &directory,
        backup_parent,
        &[(&table_name, Some(table)), (&preview_name, Some(preview))],
        TABLE_LIMIT,
        || current_card(&card.id).map(|_| ()),
    )
}

pub fn remove_lut(
    card: &Card,
    backup_parent: &Path,
    name: &str,
) -> Result<Option<PathBuf>, String> {
    if !safe_media_name(name) {
        return Err("LUT 名称无效。".into());
    }
    let directory = media_dir(card, "LUT")?;
    change_card_files(
        &directory,
        backup_parent,
        &[
            (&format!("{name}.LUT"), None),
            (&format!("{name}.Y3D"), None),
        ],
        TABLE_LIMIT,
        || current_card(&card.id).map(|_| ()),
    )
}
