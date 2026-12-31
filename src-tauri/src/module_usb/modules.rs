use super::{
    Update, UsbModuleStatus,
    wpd::{Camera, NO_CAMERA, UNSUPPORTED},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    thread,
    time::{Duration, Instant},
};

pub const LEGACY: u32 = u32::MAX;
pub const BLOCK: usize = 65536;
pub const MAX_IMAGE: usize = 4 << 20;
const CONTROL: u32 = 0x94e4;
const STATUS: u32 = 9;
const INSTALL: u32 = 10;
const REMOVE: u32 = 11;
const RESTART: u32 = 12;
const CLEAN: u32 = 13;
const ENABLE: &str = "Enable Developer mode and install the USB module management loader.";

pub fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn reply(camera: &mut Camera, args: &[u32], magic: &[u8; 4]) -> Result<[u32; 6]> {
    let raw = camera.read(CONTROL, args)?;
    ensure!(
        raw.len() == 32 && raw.starts_with(magic) && word(&raw, 4) == 1,
        "Unexpected USB module response."
    );
    Ok(std::array::from_fn(|i| word(&raw, 8 + i * 4)))
}

fn drive(value: u32) -> Result<char> {
    ensure!(matches!(value, 65 | 66), "Invalid camera startup card.");
    Ok(value as u8 as char)
}

fn control(camera: &mut Camera, args: &[u32]) -> Result<UsbModuleStatus> {
    let [card, configured, booted, queued, trial, flags] = match reply(camera, args, b"Z72R") {
        Err(e) if args == [STATUS] && e.to_string() == UNSUPPORTED => bail!(ENABLE),
        result => result?,
    };
    ensure!(queued <= 1 && flags & !15 == 0, "Invalid module flags.");
    Ok(UsbModuleStatus {
        device: camera.id.clone(),
        card: drive(card)?,
        configured,
        booted,
        trial_busy: queued != 0 || trial != 0,
        main_ready: flags & 1 != 0,
        slave_ready: flags & 2 != 0,
        cleanup_pending: flags & 4 != 0,
        installed: configured != 0 && (configured != LEGACY || flags & 8 != 0),
        management_available: true,
        active_trial: trial,
    })
}

pub fn readable_status(camera: &mut Camera) -> Result<UsbModuleStatus> {
    match control(camera, &[STATUS]) {
        Err(error) if error.to_string() == ENABLE => (),
        status => return status,
    }
    let [card, queued, _, running, main, slave] = match reply(camera, &[4], b"Z72D") {
        Err(e) if e.to_string() == UNSUPPORTED => bail!(ENABLE),
        result => result?,
    };
    ensure!(slave <= 1, "Unexpected developer boot status.");
    Ok(UsbModuleStatus {
        device: camera.id.clone(),
        card: drive(card)?,
        configured: LEGACY,
        booted: LEGACY,
        trial_busy: queued != 0 || running != 0,
        main_ready: main == 11,
        slave_ready: slave == 1,
        cleanup_pending: false,
        installed: main == 11,
        management_available: false,
        active_trial: running,
    })
}

fn stage(camera: &mut Camera, card: char, main: &[u8], slave: &[u8]) -> Result<u32> {
    ensure!(
        [main, slave]
            .iter()
            .all(|image| (128..=MAX_IMAGE).contains(&image.len())),
        "主副模块分别不得超过 4 MiB。"
    );
    let mut bundle = b"Z72P".to_vec();
    for value in [1, main.len() as u32, slave.len() as u32] {
        bundle.extend(value.to_le_bytes());
    }
    bundle.extend_from_slice(main);
    bundle.extend_from_slice(slave);
    let size = bundle.len() as u32;
    let crc = crc32fast::hash(&bundle);
    let id = getrandom::u32().map_err(|e| anyhow::anyhow!("{e}"))? % (u32::MAX - 1) + 1;
    let [phase, _, _, _, _, _] = reply(camera, &[0], b"Z72P")?;
    ensure!(
        matches!(phase, 0 | 3),
        "A module transfer is already in progress."
    );
    let opened = reply(camera, &[1, u32::from(card == 'B'), id, size, crc], b"Z72P")?;
    let result = (|| -> Result<()> {
        ensure!(
            opened == [1, id, size, 0, 0, card as u32],
            "Unexpected module staging file."
        );
        for (index, part) in bundle.chunks(BLOCK).enumerate() {
            camera.put(&[(index * BLOCK) as u32, part.len() as u32], part)?;
        }
        for offset in (0..bundle.len()).step_by(BLOCK) {
            let [phase, received, length, checked, checksum, slot] = reply(camera, &[2], b"Z72P")?;
            let end = (offset + BLOCK).min(bundle.len()) as u32;
            let done = end == size;
            ensure!(
                (received, length, checked, slot) == (id, size, end, card as u32)
                    && phase == if done { 3 } else { 2 },
                "Unexpected module verification progress."
            );
            ensure!(
                !done || checksum == crc,
                "Module read-back verification failed."
            );
        }
        Ok(())
    })();
    if result.is_err() && camera.synchronized {
        let _ = reply(camera, &[3], b"Z72P");
    }
    result
        .with_context(|| format!("USB module staging failed for {card}:\\Z72DEV\\{id:08X}.PAK"))?;
    Ok(id)
}

impl UsbModuleStatus {
    fn check(&self, target: &Self, expected: u32) -> Result<()> {
        ensure!(
            self.device == target.device && self.card == target.card && self.configured == expected,
            "The camera, startup card or installed package changed. Refresh module status."
        );
        ensure!(
            !self.trial_busy,
            "A development trial is queued or running. Return to the stable modules first."
        );
        Ok(())
    }

    fn ready(&self) -> bool {
        self.booted == self.configured
            && if self.configured == 0 {
                !self.main_ready && !self.slave_ready
            } else {
                self.main_ready && self.slave_ready
            }
    }
}

fn current_status(
    camera: &mut Camera,
    target: &UsbModuleStatus,
    expected: u32,
) -> Result<UsbModuleStatus> {
    let mut current = control(camera, &[STATUS])?;
    current.check(target, expected)?;
    if current.cleanup_pending && current.ready() {
        current = control(camera, &[CLEAN, expected])?;
        current.check(target, expected)?;
        ensure!(
            !current.cleanup_pending && current.ready(),
            "The camera did not confirm cleanup and startup."
        );
    }
    Ok(current)
}

pub fn manage(target: UsbModuleStatus, update: Update) -> Result<UsbModuleStatus> {
    let mut camera = Camera::open()?;
    let mut expected = target.configured;
    let mut current = current_status(&mut camera, &target, expected)?;
    ensure!(
        matches!(update, Update::Finish) || current.booted == expected,
        "A saved module change is waiting for restart. Finish it first."
    );
    match update {
        Update::Install(package) => {
            ensure!(
                !current.cleanup_pending,
                "Finish the pending module change first."
            );
            let [main, slave, ..] = package.files;
            let id = stage(&mut camera, current.card, &main, &slave)?;
            current = control(&mut camera, &[INSTALL, expected, id])?;
            expected = id;
        }
        Update::Uninstall if current.installed => {
            current = control(&mut camera, &[REMOVE, expected])?;
            expected = 0;
        }
        Update::Uninstall => return Ok(current),
        Update::Finish => (),
    }
    current.check(&target, expected)?;
    if current.booted == expected {
        ensure!(
            current.ready(),
            "The selected module pair did not start on both E6 processors."
        );
        return Ok(current);
    }
    control(&mut camera, &[RESTART, expected])?.check(&target, expected)?;
    drop(camera);
    let deadline = Instant::now() + Duration::from_secs(90);
    while Instant::now() < deadline {
        match Camera::open().and_then(|mut cam| current_status(&mut cam, &target, expected)) {
            Ok(status) if status.ready() => return Ok(status),
            Ok(_) => (),
            Err(e) if e.to_string() == NO_CAMERA || e.is::<windows::core::Error>() => (),
            Err(e) => return Err(e),
        }
        thread::sleep(Duration::from_millis(750));
    }
    bail!("Timed out verifying the camera after restart.")
}
