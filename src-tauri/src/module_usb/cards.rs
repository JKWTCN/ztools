use super::{
    UsbCard, UsbFile, UsbModuleStatus, UsbOverview,
    files::{NOT_FOUND, Reader},
    modules::{BLOCK, LEGACY, MAX_IMAGE, readable_status, word},
    wpd::{Camera, UNSUPPORTED},
};
use crate::module_card::{MODULE_FILES, version_from_module};
use anyhow::{Result, ensure};

pub fn overview() -> Result<UsbOverview> {
    let mut camera = Camera::open()?;
    let status = readable_status(&mut camera)?;
    let mut reader = Reader::new(camera);
    let writable = reader.as_ref().is_ok_and(|r| r.writable);
    let mut cards = Vec::new();
    for card in ['A', 'B'] {
        let mut info = UsbCard {
            card,
            access: "unavailable".into(),
            configured: (card == status.card).then_some(status.configured),
            ..Default::default()
        };
        match &mut reader {
            Ok(reader) => {
                if let Err(e) = populate(reader, &status, &mut info) {
                    let error = e.to_string();
                    if error != NOT_FOUND {
                        info.access = if error == UNSUPPORTED {
                            "unsupported"
                        } else {
                            "error"
                        }
                        .into();
                        info.error = Some(error);
                    }
                }
            }
            Err(e) => {
                info.access = "error".into();
                info.error = Some(e.to_string());
            }
        }
        cards.push(info);
    }
    Ok(UsbOverview {
        status,
        cards,
        writable,
    })
}

fn folder(entries: &[UsbFile], name: &str) -> bool {
    entries
        .iter()
        .any(|f| f.directory && f.name.eq_ignore_ascii_case(name))
}

fn selected_pair(reader: &mut Reader, root: &str, entries: &[UsbFile]) -> Result<u32> {
    for name in ["EXTENSIONS", "Z72EXT"] {
        if !folder(entries, name) {
            continue;
        }
        for suffix in ["CFG", "BAK"] {
            let path = format!("{root}{name}\\USBREL.{suffix}");
            let (size, data) = match reader.select(&path).and_then(|_| reader.block(0, 20)) {
                Err(e) if e.to_string() == NOT_FOUND => continue,
                result => result?,
            };
            if size == 20 && data.starts_with(b"Z72R") {
                let selected = word(&data, 4);
                let previous = word(&data, 12);
                if selected != LEGACY
                    && selected != previous
                    && !selected == word(&data, 8)
                    && !previous == word(&data, 16)
                {
                    return Ok(selected);
                }
            }
        }
    }
    Ok(LEGACY)
}

fn version(reader: &mut Reader, path: &str, paired: bool) -> Result<Option<String>> {
    reader.select(path)?;
    let (size, head) = reader.block(0, 16)?;
    let (start, length) = if paired {
        ensure!(
            head.len() == 16 && head.starts_with(b"Z72P") && word(&head, 4) == 1,
            "Invalid camera module pair header."
        );
        let main = word(&head, 8) as u64;
        let slave = word(&head, 12) as u64;
        ensure!(
            (128..=MAX_IMAGE as u64).contains(&slave) && size == 16 + main + slave,
            "Invalid camera module pair size."
        );
        (16, main)
    } else {
        (0, size)
    };
    if !(128..=MAX_IMAGE as u64).contains(&length) {
        return Ok(None);
    }
    let mut image = Vec::with_capacity(length as usize);
    for offset in (0..length).step_by(BLOCK) {
        let (current, chunk) =
            reader.block(start + offset, BLOCK.min((length - offset) as usize))?;
        ensure!(
            size == current,
            "Module file changed while reading its version."
        );
        image.extend(chunk);
    }
    if u64::from(word(&image, 12)) != length {
        return Ok(None);
    }
    Ok(version_from_module(&image).map(|v| format!("v{v}")))
}

fn module_path(card: &UsbCard, selected: u32) -> Option<String> {
    match selected {
        0 => None,
        LEGACY => ["Z72MAIN.BIN", "ASPEC\\COREM.APM", "Z72APP.BIN"]
            .into_iter()
            .find(|name| card.files.contains_key(*name))
            .map(String::from),
        id => Some(format!("Z72DEV\\{id:08X}.PAK")),
    }
}

fn populate(reader: &mut Reader, status: &UsbModuleStatus, card: &mut UsbCard) -> Result<()> {
    let startup = card.card == status.card;
    let mask = if card.card == 'A' { 1 } else { 2 };
    if reader.slots.is_some_and(|slots| slots & mask == 0) {
        return Ok(());
    }
    let root = format!("{}:\\", card.card);
    let entries = reader.directory(&root)?;
    card.access = if entries.is_empty() && reader.slots.is_none() {
        "emptyOrUnavailable"
    } else {
        "ready"
    }
    .into();
    for file in &entries {
        let name = file.name.to_ascii_uppercase();
        if !file.directory && MODULE_FILES.contains(&name.as_str()) {
            card.files.insert(name, file.bytes);
        }
    }
    let selected = if startup && status.management_available {
        status.configured
    } else {
        selected_pair(reader, &root, &entries)?
    };
    card.configured = Some(selected);
    if selected == LEGACY
        && !card.files.contains_key("Z72MAIN.BIN")
        && !card.files.contains_key("Z72SMAIN.BIN")
        && folder(&entries, "ASPEC")
    {
        let aspec = match reader.directory(&format!("{root}ASPEC")) {
            Err(e) if e.to_string() == NOT_FOUND => Vec::new(),
            entries => entries?,
        };
        for file in aspec {
            let name = file.name.to_ascii_uppercase();
            if !file.directory && matches!(name.as_str(), "COREM.APM" | "CORES.APM") {
                card.files.insert(format!("ASPEC\\{name}"), file.bytes);
            }
        }
    }
    card.module_path = module_path(card, selected);
    if let Some(path) = &card.module_path {
        match version(reader, &format!("{root}{path}"), selected != LEGACY) {
            Ok(v) => card.version = v,
            Err(e) => card.version_error = Some(e.to_string()),
        }
    }
    if startup && status.main_ready && (status.active_trial != 0 || status.booted != selected) {
        let running = if status.active_trial != 0 {
            status.active_trial
        } else {
            status.booted
        };
        if let Some(path) = module_path(card, running) {
            card.running_version = if Some(&path) == card.module_path.as_ref() {
                card.version.clone()
            } else {
                version(reader, &format!("{root}{path}"), running != LEGACY)
                    .ok()
                    .flatten()
            };
        }
    }
    Ok(())
}
