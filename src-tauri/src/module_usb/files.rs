use super::{
    UsbFile, UsbFileChange,
    modules::{BLOCK, readable_status, word},
    wpd::{self, Camera, UNSUPPORTED},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use windows::{Win32::Storage::FileSystem::MoveFileW, core::HSTRING};

const LOADER: u32 = 0x94e7;
const MODULE: u32 = 0x94e6;
const PATH_PART: u32 = 5;
const FILE_RANGE: u32 = 6;
const DIRECTORY: u32 = 7;
const SLOTS: u32 = 8;
const MKDIR: u32 = 9;
const DELETE: u32 = 10;
const RENAME_FROM: u32 = 11;
const RENAME_TO: u32 = 12;
const BEGIN: u32 = 13;
const VERIFY: u32 = 14;
const COMMIT: u32 = 15;
const CANCEL: u32 = 16;
pub const NOT_FOUND: &str = "Card or path not found.";
const BACKUP: &str = "The replacement failed and the original file was left as a backup.";

pub struct Reader {
    camera: Camera,
    opcode: u32,
    pub slots: Option<u32>,
    pub writable: bool,
}

struct Reply {
    size: u64,
    offset: u64,
    more: bool,
    data: Vec<u8>,
}

pub fn with_reader<T>(
    device: &str,
    operation: impl FnOnce(&mut Reader) -> Result<T>,
) -> Result<T, String> {
    wpd::run(|| {
        let mut camera = Camera::open()?;
        ensure!(
            camera.id == device,
            "The connected camera changed. Refresh camera status."
        );
        readable_status(&mut camera)?;
        operation(&mut Reader::new(camera)?)
    })
}

fn valid_path(path: &str) -> Result<()> {
    let tail = path
        .strip_prefix("A:\\")
        .or_else(|| path.strip_prefix("B:\\"))
        .context("Select a path on card A or B.")?;
    ensure!(
        path.len() <= 255,
        "Camera paths are limited to 255 encoded bytes."
    );
    if !tail.is_empty() {
        for part in tail.strip_suffix('\\').unwrap_or(tail).split('\\') {
            ensure!(
                !matches!(part, "" | "." | "..")
                    && !part.chars().any(|c| c < ' ' || ":/*?".contains(c)),
                "Invalid card path."
            );
        }
    }
    Ok(())
}

fn valid_name(name: &str) -> Result<()> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n));
    ensure!(
        !name.is_empty()
            && !reserved
            && !name.ends_with([' ', '.'])
            && !name.chars().any(|c| c < ' ' || "/\\:<>\"|?*".contains(c)),
        "Invalid card file or folder name: {name:?}"
    );
    Ok(())
}

fn child(folder: &str, name: &str) -> Result<String> {
    valid_name(name)?;
    Ok(format!("{}\\{name}", folder.trim_end_matches('\\')))
}

fn words(value: u64) -> [u32; 2] {
    [value as u32, (value >> 32) as u32]
}

impl Reader {
    pub fn new(camera: Camera) -> Result<Self> {
        let mut reader = Self {
            camera,
            opcode: LOADER,
            slots: None,
            writable: false,
        };
        match reader.request(&[SLOTS]) {
            Ok(reply) => {
                ensure!(reply.size <= 3, "Invalid camera card slots.");
                reader.slots = Some(reply.size as u32);
                reader.writable = reply.offset & 1 != 0;
            }
            Err(e) if e.to_string() == UNSUPPORTED => reader.opcode = MODULE,
            Err(e) => return Err(e),
        }
        Ok(reader)
    }

    fn request(&mut self, args: &[u32]) -> Result<Reply> {
        let mut raw = self.camera.read(self.opcode, args)?;
        ensure!(
            raw.len() >= 64
                && raw.starts_with(b"Z7DL")
                && word(&raw, 4) == 1
                && word(&raw, 12) == args[0]
                && word(&raw, 16) == args.get(1).copied().unwrap_or(0),
            "Unexpected USB file reply."
        );
        match word(&raw, 8) {
            0 => (),
            1 => bail!(NOT_FOUND),
            4 => bail!("The camera or selected card is busy."),
            5 => bail!("A file or folder with this name already exists."),
            6 => bail!("This path belongs to module management or is not an ordinary file."),
            7 => bail!(
                "The selected file changed or the transfer failed verification. Refresh the card."
            ),
            8 => bail!(BACKUP),
            code => bail!("Card I/O failed (status {code})."),
        }
        let count = word(&raw, 40) as usize;
        let more = word(&raw, 44);
        ensure!(
            raw.len() == 64 + count && count <= BLOCK && more <= 1,
            "Invalid USB file payload length."
        );
        Ok(Reply {
            size: word(&raw, 24) as u64 | ((word(&raw, 32) as u64) << 32),
            offset: word(&raw, 28) as u64 | ((word(&raw, 36) as u64) << 32),
            more: more != 0,
            data: raw.split_off(64),
        })
    }

    pub fn select(&mut self, path: &str) -> Result<()> {
        valid_path(path)?;
        let mut bytes = path.as_bytes().to_vec();
        bytes.push(0);
        for (index, part) in bytes.chunks(12).enumerate() {
            let mut data = [0; 12];
            data[..part.len()].copy_from_slice(part);
            self.request(&[
                PATH_PART,
                (index * 12) as u32,
                word(&data, 0),
                word(&data, 4),
                word(&data, 8),
            ])?;
        }
        Ok(())
    }

    pub fn block(&mut self, position: u64, length: usize) -> Result<(u64, Vec<u8>)> {
        let [low, high] = words(position);
        let reply = self.request(&[FILE_RANGE, low, high, length as u32])?;
        ensure!(
            reply.offset == position
                && reply.data.len() as u64
                    == reply.size.saturating_sub(position).min(length as u64),
            "File offset or byte count mismatch."
        );
        Ok((reply.size, reply.data))
    }

    pub fn directory(&mut self, path: &str) -> Result<Vec<UsbFile>> {
        self.select(&format!("{}\\", path.trim_end_matches('\\')))?;
        let mut files = Vec::new();
        let mut names = HashSet::new();
        let mut start = 0u32;
        loop {
            let reply = self.request(&[DIRECTORY, start, 0, 0])?;
            let mut data = reply.data.as_slice();
            for _ in 0..reply.size {
                ensure!(data.len() >= 24, "Incomplete USB directory entry.");
                let directory = data[0] & 16 != 0;
                let length = data[1] as usize * 2;
                let bytes = u64::from_le_bytes(data[2..10].try_into().unwrap());
                let alias = data[10..24].split(|&c| c == 0).next().unwrap();
                let short = String::from_utf8_lossy(alias).into_owned();
                let text = data
                    .get(24..24 + length)
                    .context("Incomplete card file name.")?;
                let name = if text.is_empty() {
                    short.clone()
                } else {
                    let units = text
                        .chunks_exact(2)
                        .map(|p| u16::from_le_bytes([p[0], p[1]]))
                        .collect::<Vec<_>>();
                    String::from_utf16(&units)?
                };
                data = &data[24 + length..];
                if matches!(name.as_str(), "." | "..") {
                    continue;
                }
                ensure!(
                    !name.is_empty()
                        && !name.contains(['/', '\\', ':', '\0'])
                        && names.insert(name.clone()),
                    "Invalid or changing USB card directory."
                );
                let alias = (!short.is_empty()
                    && short != name
                    && !short.contains(['/', '\\', ':', '\0', '?', '*']))
                .then_some(short);
                files.push(UsbFile {
                    name,
                    alias,
                    directory,
                    bytes,
                });
            }
            ensure!(
                data.is_empty() && (!reply.more || reply.size != 0),
                "Invalid USB directory page."
            );
            if !reply.more {
                return Ok(files);
            }
            start = start
                .checked_add(reply.size as u32)
                .context("Directory too large.")?;
        }
    }

    pub fn download(&mut self, path: &str, dest: &Path, folder: bool) -> Result<()> {
        ensure!(
            !dest.try_exists()? && !dest.is_symlink(),
            "Choose a new file or folder name on the computer."
        );
        let temp = tempfile::tempdir_in(dest.parent().context("Invalid destination.")?)?;
        let staged = temp.path().join("payload");
        self.copy_entry(path, &staged, folder)?;
        // MoveFileW refuses to replace a destination created during the download.
        unsafe {
            MoveFileW(&HSTRING::from(staged.as_path()), &HSTRING::from(dest))?;
        }
        Ok(())
    }

    fn copy_entry(&mut self, path: &str, dest: &Path, folder: bool) -> Result<()> {
        if folder {
            let entries = self.directory(path)?;
            fs::create_dir(dest)?;
            for entry in entries {
                valid_name(&entry.name)?;
                let next = child(path, entry.alias.as_ref().unwrap_or(&entry.name))?;
                self.copy_entry(&next, &dest.join(&entry.name), entry.directory)?;
            }
            return Ok(());
        }
        self.select(path)?;
        let (size, first) = self.block(0, BLOCK)?;
        let mut stream = File::create_new(dest)?;
        stream.write_all(&first)?;
        let mut offset = first.len() as u64;
        while offset < size {
            let (current, data) = self.block(offset, BLOCK)?;
            ensure!(current == size, "File changed during download.");
            stream.write_all(&data)?;
            offset += data.len() as u64;
        }
        Ok(())
    }

    pub fn edit(&mut self, path: &str, change: UsbFileChange) -> Result<Option<String>> {
        ensure!(
            self.writable,
            "Install the card file management loader to edit files over USB."
        );
        valid_path(path)?;
        match change {
            UsbFileChange::Mkdir { name } => {
                self.select(&child(path, &name)?)?;
                self.request(&[MKDIR])?;
            }
            UsbFileChange::Delete { bytes } => {
                let [low, high] = words(bytes);
                self.select(path)?;
                self.request(&[DELETE, low, high])?;
            }
            UsbFileChange::Rename { name, bytes } => {
                let [low, high] = words(bytes);
                let target = child(path.rsplit_once('\\').unwrap().0, &name)?;
                valid_path(&target)?;
                self.select(path)?;
                self.request(&[RENAME_FROM, low, high])?;
                self.select(&target)?;
                self.request(&[RENAME_TO])?;
            }
            UsbFileChange::Upload { source } => {
                let name = source
                    .file_name()
                    .and_then(|n| n.to_str())
                    .context("Invalid upload file name.")?;
                return self.upload(&child(path, name)?, &source, false);
            }
            UsbFileChange::Replace { source, bytes } => {
                self.select(path)?;
                ensure!(
                    self.block(0, 0)?.0 == bytes,
                    "The selected file changed. Refresh the card."
                );
                return self.upload(path, &source, true);
            }
        }
        Ok(None)
    }

    fn upload(&mut self, path: &str, source: &Path, replace: bool) -> Result<Option<String>> {
        let transfer = getrandom::u32().map_err(|e| anyhow::anyhow!("{e}"))? % 0xffffff + 1;
        let mut stream = File::open(source)?;
        let stat = stream.metadata()?;
        ensure!(
            stat.is_file() && stat.len() <= i64::MAX as u64,
            "Invalid file size."
        );
        let size = stat.len();
        let [low, high] = words(size);
        self.select(path)?;
        let backup = format!(
            "{}\\ZT{transfer:06X}.BAK",
            path.rsplit_once('\\').unwrap().0
        );
        self.request(&[BEGIN, low, high, transfer, u32::from(replace)])?;
        let result = (|| -> Result<Option<String>> {
            let mut checksum = crc32fast::Hasher::new();
            let mut buf = vec![0; BLOCK];
            for offset in (0..size).step_by(BLOCK) {
                let length = (size - offset).min(BLOCK as u64) as usize;
                let part = &mut buf[..length];
                stream.read_exact(part)?;
                let [low, high] = words(offset);
                self.camera.put(&[low, high, length as u32], part)?;
                checksum.update(part);
            }
            let after = stream.metadata()?;
            ensure!(
                after.len() == size && after.modified()? == stat.modified()?,
                "The computer file changed during upload."
            );
            let crc = checksum.finalize();
            let mut checked = 0;
            loop {
                let reply = self.request(&[VERIFY])?;
                checked = size.min(checked + BLOCK as u64);
                ensure!(
                    reply.size == checked && reply.more == (checked < size),
                    "Unexpected read-back progress."
                );
                if !reply.more {
                    ensure!(
                        reply.offset == u64::from(crc),
                        "The uploaded file did not pass camera read-back verification."
                    );
                    break;
                }
            }
            Ok(self.request(&[COMMIT, crc])?.more.then(|| backup.clone()))
        })();
        if result.is_err() && self.camera.synchronized {
            let _ = self.request(&[CANCEL]);
        }
        match result {
            Err(e) if e.to_string() == BACKUP => bail!("{BACKUP} {backup}"),
            other => other,
        }
    }
}
