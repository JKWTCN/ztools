use semver::Version;
use serde::Serialize;
use std::{
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tempfile::NamedTempFile;

pub const MODULE_FILES: [&str; 4] = ["Z72MAIN.BIN", "Z72SMAIN.BIN", "Z72SLV.BIN", "Z72APP.BIN"];
pub const MODULE_LIMIT: u64 = 32 * 1024 * 1024;
pub const HOST_FILE: &str = "Z7_2_0170.bin";
pub static CARD_WRITE: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: String,
    pub root: String,
    pub label: String,
    pub file_system: String,
    pub size: u64,
    pub free: u64,
    pub files: Vec<String>,
    pub host_file: bool,
}

impl Card {
    pub fn path(&self) -> &Path {
        Path::new(&self.root)
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn read_volume(
        id: String,
        root: String,
        label: String,
        file_system: String,
        size: u64,
        free: u64,
    ) -> Self {
        let path = Path::new(&root);
        let present = |name: &str| {
            safe_metadata(&path.join(name))
                .is_ok_and(|metadata| metadata.is_some_and(|file| file.is_file()))
        };
        let files = MODULE_FILES
            .into_iter()
            .filter(|name| present(name))
            .map(str::to_owned)
            .collect();
        let host_file = present(HOST_FILE);
        Self {
            id,
            root,
            label,
            file_system,
            size,
            free,
            files,
            host_file,
        }
    }
}

#[cfg(target_os = "macos")]
#[path = "module_card_macos.rs"]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::mounted_cards;

#[cfg(windows)]
pub fn mounted_cards() -> Vec<Card> {
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
        },
        System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE},
    };

    fn wide_text(buffer: &[u16]) -> String {
        let end = buffer
            .iter()
            .position(|&value| value == 0)
            .unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    let drive_mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|index| drive_mask & (1 << index) != 0)
        .filter_map(|index| {
            let letter = b'A' + index;
            let root = format!("{}:\\", char::from(letter));
            let wide = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
            if !matches!(
                unsafe { GetDriveTypeW(wide.as_ptr()) },
                DRIVE_FIXED | DRIVE_REMOVABLE
            ) {
                return None;
            }

            let mut label = [0; 261];
            let mut file_system = [0; 32];
            let mut serial = 0;
            let ready = unsafe {
                GetVolumeInformationW(
                    wide.as_ptr(),
                    label.as_mut_ptr(),
                    label.len() as u32,
                    &mut serial,
                    null_mut(),
                    null_mut(),
                    file_system.as_mut_ptr(),
                    file_system.len() as u32,
                )
            };
            if ready == 0 {
                return None;
            }
            let file_system = wide_text(&file_system).to_ascii_uppercase();
            if !matches!(file_system.as_str(), "FAT32" | "EXFAT") {
                return None;
            }

            let (mut size, mut free) = (0, 0);
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut size, null_mut()) };
            Some(Card::read_volume(
                format!("{}:{serial:08X}", char::from(letter)),
                root,
                wide_text(&label),
                file_system,
                size,
                free,
            ))
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn mounted_cards() -> Vec<Card> {
    Vec::new()
}

pub fn current_card(id: &str) -> Result<Card, String> {
    mounted_cards()
        .into_iter()
        .find(|card| card.id == id)
        .ok_or_else(|| "存储卡已断开或已更换。".into())
}

pub fn safe_metadata(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
                if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "不支持链接或重解析点",
                    ));
                }
            }
            if metadata.is_symlink() {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "不支持符号链接"));
            }
            Ok(Some(metadata))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn read_file(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let Some(metadata) = safe_metadata(path)? else {
        return Ok(None);
    };
    if !metadata.is_file() || metadata.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "文件类型或大小不符合要求",
        ));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "文件超过大小限制",
        ));
    }
    Ok(Some(bytes))
}

pub fn version_from_module(data: &[u8]) -> Option<Version> {
    if !data.starts_with(b"Z72M") {
        return None;
    }

    // The version page uses a NUL-terminated UTF-16LE module version.
    let mut found = None;
    for (offset, prefix) in data.windows(4).enumerate() {
        if prefix[0] != b'v' || prefix[1] != 0 || !prefix[2].is_ascii_digit() || prefix[3] != 0 {
            continue;
        }
        let mut text = Vec::new();
        for word in data[offset + 2..].chunks_exact(2).take(65) {
            if word == [0, 0] {
                if let Some(version) = std::str::from_utf8(&text)
                    .ok()
                    .and_then(|s| Version::parse(s).ok())
                {
                    if found.as_ref().is_some_and(|existing| existing != &version) {
                        return None;
                    }
                    found = Some(version);
                }
                break;
            }
            if word[1] != 0 || !word[0].is_ascii_graphic() {
                break;
            }
            text.push(word[0]);
        }
    }
    found
}

pub fn installed_version(root: &Path) -> Result<Option<Version>, String> {
    // The combined module predates the split main image on some cards.
    for name in ["Z72MAIN.BIN", "Z72APP.BIN"] {
        if let Some(data) = read_file(&root.join(name), MODULE_LIMIT)
            .map_err(|error| format!("无法读取 {name}：{error}"))?
            && let Some(version) = version_from_module(&data)
        {
            return Ok(Some(version));
        }
    }
    Ok(None)
}

pub fn stage_file(directory: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(directory)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

pub fn install_modules(
    root: &Path,
    backup_parent: &Path,
    files: &[Vec<u8>; MODULE_FILES.len()],
    verify_card: impl Fn() -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    let changes = std::array::from_fn::<_, { MODULE_FILES.len() }, _>(|i| {
        (MODULE_FILES[i], Some(files[i].as_slice()))
    });
    change_card_files(root, backup_parent, &changes, MODULE_LIMIT, verify_card)
}

pub fn uninstall_modules(
    root: &Path,
    backup_parent: &Path,
    verify_card: impl Fn() -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    let changes = MODULE_FILES.map(|name| (name, None));
    change_card_files(root, backup_parent, &changes, MODULE_LIMIT, verify_card)
}

pub fn change_card_files(
    root: &Path,
    backup_parent: &Path,
    changes: &[(&str, Option<&[u8]>)],
    size_limit: u64,
    verify_card: impl Fn() -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    verify_card()?;
    let original = changes
        .iter()
        .map(|(name, new)| {
            read_file(&root.join(name), size_limit)
                .map(|old| (*name, old, *new))
                .map_err(|error| format!("读取 {name} 失败：{error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let pending = original
        .iter()
        .filter(|(_, old, new)| old.as_deref() != *new)
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return Ok(None);
    }

    let backup = if original.iter().any(|(_, old, _)| old.is_some()) {
        fs::create_dir_all(backup_parent).map_err(|error| format!("无法创建备份目录：{error}"))?;
        let backup = tempfile::Builder::new()
            .prefix("z72-")
            .tempdir_in(backup_parent)
            .map_err(|error| format!("无法创建备份：{error}"))?;
        for (name, old, _) in &original {
            if let Some(old) = old {
                let mut file = File::create(backup.path().join(name))
                    .map_err(|error| format!("备份 {name} 失败：{error}"))?;
                file.write_all(old)
                    .and_then(|()| file.sync_all())
                    .map_err(|error| format!("备份 {name} 失败：{error}"))?;
            }
        }
        Some(backup)
    } else {
        None
    };

    let staged = pending
        .iter()
        .map(|(_, _, data)| data.map(|bytes| stage_file(root, bytes)).transpose())
        .collect::<io::Result<Vec<_>>>()
        .map_err(|error| format!("写入卡上临时文件失败：{error}"))?;
    let backup = backup.map(tempfile::TempDir::keep);
    for (index, file) in staged.into_iter().enumerate() {
        let name = pending[index].0;
        let destination = root.join(name);
        let result = verify_card().and_then(|()| match file {
            Some(file) => file
                .persist(&destination)
                .map(|_| ())
                .map_err(|error| error.error.to_string()),
            None => fs::remove_file(&destination).map_err(|error| error.to_string()),
        });
        if let Err(error) = result {
            let mut unrestored = Vec::new();
            for (name, old, _) in pending[..index].iter().rev().copied() {
                let destination = root.join(name);
                let restored = verify_card().is_ok()
                    && match old {
                        Some(bytes) => stage_file(root, bytes)
                            .and_then(|temporary| {
                                temporary
                                    .persist(&destination)
                                    .map(|_| ())
                                    .map_err(|e| e.error)
                            })
                            .is_ok(),
                        None => fs::remove_file(&destination).is_ok(),
                    };
                if !restored {
                    unrestored.push(*name);
                }
            }
            let status = if unrestored.is_empty() {
                "已撤回卡上的改动。".into()
            } else {
                format!("以下文件未能恢复：{}。", unrestored.join("、"))
            };
            let location = backup
                .as_ref()
                .map(|path| format!("备份：{}", path.display()))
                .unwrap_or_default();
            return Err(format!("更新 {name} 失败：{error}。{status}{location}"));
        }
    }
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_backs_up_present_modules_and_preserves_other_files() {
        let card = tempfile::tempdir().unwrap();
        let backups = tempfile::tempdir().unwrap();
        let modules = [("Z72APP.BIN", b"app"), ("Z72SLV.BIN", b"slv")];
        let other_files = [(HOST_FILE, "host"), ("Z72APP.CFG", "settings")];
        for (name, bytes) in modules {
            fs::write(card.path().join(name), bytes).unwrap();
        }
        for (name, bytes) in other_files {
            fs::write(card.path().join(name), bytes).unwrap();
        }

        let backup = uninstall_modules(card.path(), backups.path(), || Ok(()))
            .unwrap()
            .unwrap();

        for (name, bytes) in modules {
            assert!(!card.path().join(name).exists());
            assert_eq!(fs::read(backup.join(name)).unwrap(), bytes);
        }
        for (name, bytes) in other_files {
            assert_eq!(fs::read_to_string(card.path().join(name)).unwrap(), bytes);
        }
        assert!(
            uninstall_modules(card.path(), backups.path(), || Ok(()))
                .unwrap()
                .is_none()
        );
    }
}
