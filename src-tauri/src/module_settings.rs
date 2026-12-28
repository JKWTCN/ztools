use crate::{
    card_media::{shutter_audio, usable_shutter_slots},
    module_card::{Card, read_file, safe_metadata, stage_file},
};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::PathBuf};

#[derive(Copy, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Setting {
    Iso,
    Bitrate,
    Shutter,
    LutPreview,
    LutBase,
    LutStrength,
}

impl Setting {
    fn record(self) -> (&'static str, [u8; 4], u32) {
        match self {
            Self::Iso => ("ISO", *b"ISO1", 0),
            Self::Bitrate => ("BITRATE", *b"VBA1", 0),
            Self::Shutter => ("SOUNDDEV", *b"SND1", 0x520),
            Self::LutPreview => ("LUTVIEW", *b"LPV1", 1),
            Self::LutBase => ("LUTBASE", *b"PLB1", 1),
            Self::LutStrength => ("LUTSTR", *b"LTS1", 10),
        }
    }

    fn valid(self, value: u32) -> bool {
        match self {
            Self::Iso | Self::Bitrate | Self::LutPreview => value <= 1,
            Self::LutBase => value <= 28,
            Self::LutStrength => value <= 10,
            Self::Shutter => {
                value & 15 <= 5 && (value >> 4) & 15 <= 2 && (1..=5).contains(&(value >> 8))
            }
        }
    }

    fn decode(self, bytes: &[u8]) -> Option<u32> {
        let [header, word, inverse] = bytes.as_chunks::<4>().0 else {
            return None;
        };
        let value = u32::from_le_bytes(*word);
        (bytes.len() == 12
            && *header == self.record().1
            && u32::from_le_bytes(*inverse) == !value
            && self.valid(value))
        .then_some(value)
    }

    fn read(self, directory: &std::path::Path) -> Result<Option<u32>, String> {
        let (name, _, default) = self.record();
        let mut present = false;
        for extension in ["CFG", "BAK"] {
            let path = directory.join(format!("{name}.{extension}"));
            match read_file(&path, 4096) {
                Ok(Some(bytes)) => {
                    present = true;
                    if let Some(value) = self.decode(&bytes) {
                        return Ok(Some(value));
                    }
                }
                Ok(None) => {}
                Err(error) if error.kind() == io::ErrorKind::InvalidData => present = true,
                Err(error) => return Err(format!("读取 {name}.{extension} 失败：{error}")),
            }
        }
        Ok((!present).then_some(default))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSettings {
    directory: String,
    files: Vec<String>,
    iso: Option<u32>,
    bitrate: Option<u32>,
    shutter: Option<u32>,
    shutter_slots: Vec<u32>,
    lut_preview: Option<u32>,
    lut_base: Option<u32>,
    lut_strength: Option<u32>,
}

fn settings_path(card: &Card) -> Result<PathBuf, String> {
    let directory = card.path().join(card.settings_dir());
    let info = safe_metadata(&directory).map_err(|error| format!("无法访问配置目录：{error}"))?;
    if info.is_some_and(|metadata| !metadata.is_dir()) {
        return Err("卡上的配置目录路径已被文件占用。".into());
    }
    Ok(directory)
}

pub fn load_settings(card: &Card) -> Result<ModuleSettings, String> {
    let directory = settings_path(card)?;
    let mut files = Vec::new();
    match fs::read_dir(&directory) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|error| format!("读取配置文件列表失败：{error}"))?;
                if let Some(extension) = entry.path().extension().and_then(|suffix| suffix.to_str())
                    && extension.eq_ignore_ascii_case("cfg")
                    && entry.file_type().is_ok_and(|kind| kind.is_file())
                {
                    files.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("读取配置文件列表失败：{error}")),
    }
    files.sort();
    Ok(ModuleSettings {
        directory: card.settings_dir().into(),
        files,
        iso: Setting::Iso.read(&directory)?,
        bitrate: Setting::Bitrate.read(&directory)?,
        shutter: Setting::Shutter.read(&directory)?,
        shutter_slots: usable_shutter_slots(card),
        lut_preview: Setting::LutPreview.read(&directory)?,
        lut_base: Setting::LutBase.read(&directory)?,
        lut_strength: Setting::LutStrength.read(&directory)?,
    })
}

pub fn save_setting(
    card: &Card,
    setting: Setting,
    expected: u32,
    value: u32,
) -> Result<(), String> {
    if !setting.valid(value) {
        return Err("设置值超出范围。".into());
    }
    let directory = settings_path(card)?;
    if setting.read(&directory)? != Some(expected) {
        return Err("卡上设置已变化或格式无法识别，请重新读取。".into());
    }
    if value == expected {
        return Ok(());
    }
    if matches!(setting, Setting::Shutter) {
        let slot = value & 15;
        let old_slot = expected & 15;
        if slot != 0 && slot != old_slot {
            shutter_audio(card, slot)?;
        }
    }

    fs::create_dir_all(&directory).map_err(|error| format!("无法创建配置目录：{error}"))?;
    let (name, magic, _) = setting.record();
    let path = directory.join(format!("{name}.CFG"));
    let mut bytes = [0; 12];
    bytes[..4].copy_from_slice(&magic);
    bytes[4..8].copy_from_slice(&value.to_le_bytes());
    bytes[8..].copy_from_slice(&(!value).to_le_bytes());
    let staged =
        stage_file(&directory, &bytes).map_err(|error| format!("写入临时配置失败：{error}"))?;
    // Recheck the destination before replacing it, including rejecting links.
    safe_metadata(&path).map_err(|error| format!("无法保存 {name}.CFG：{error}"))?;
    staged
        .persist(&path)
        .map_err(|error| format!("无法保存 {name}.CFG：{error}"))?;
    Ok(())
}
