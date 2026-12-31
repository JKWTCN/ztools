use crate::card_task;
use crate::module_release::{
    ModulePackage, ReleaseInfo, client, latest_release, local_module_payload, module_payload,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbModuleStatus {
    device: String,
    card: char,
    configured: u32,
    booted: u32,
    trial_busy: bool,
    main_ready: bool,
    slave_ready: bool,
    cleanup_pending: bool,
    installed: bool,
    management_available: bool,
    active_trial: u32,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct UsbCard {
    card: char,
    access: String,
    files: BTreeMap<String, u64>,
    configured: Option<u32>,
    module_path: Option<String>,
    error: Option<String>,
    version_error: Option<String>,
    version: Option<String>,
    running_version: Option<String>,
}

#[derive(Serialize)]
pub struct UsbOverview {
    status: UsbModuleStatus,
    cards: Vec<UsbCard>,
    writable: bool,
}

#[derive(Serialize)]
pub struct UsbFile {
    name: String,
    alias: Option<String>,
    directory: bool,
    bytes: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UsbFileChange {
    Mkdir { name: String },
    Delete { bytes: u64 },
    Rename { name: String, bytes: u64 },
    Upload { source: PathBuf },
    Replace { source: PathBuf, bytes: u64 },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    Github {
        version: String,
    },
    Local {
        source: PathBuf,
        fingerprint: String,
    },
    Uninstall,
    Finish,
}

#[cfg(windows)]
mod cards;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod modules;
#[cfg(windows)]
mod wpd;

enum Update {
    Install(ModulePackage),
    Uninstall,
    Finish,
}

#[cfg(windows)]
fn manage(target: UsbModuleStatus, update: Update) -> Result<UsbModuleStatus, String> {
    wpd::run(|| modules::manage(target, update))
}

#[cfg(not(windows))]
const UNSUPPORTED: &str = "相机 USB 模块管理目前支持 Windows。";

#[cfg(not(windows))]
fn manage(_: UsbModuleStatus, _: Update) -> Result<UsbModuleStatus, String> {
    Err(UNSUPPORTED.into())
}

#[tauri::command]
pub async fn usb_module_status() -> Result<UsbOverview, String> {
    #[cfg(windows)]
    return card_task(|| wpd::run(cards::overview)).await;
    #[cfg(not(windows))]
    Err(UNSUPPORTED.into())
}

#[tauri::command]
pub async fn usb_list_directory(device: String, path: String) -> Result<Vec<UsbFile>, String> {
    #[cfg(windows)]
    return card_task(move || files::with_reader(&device, |reader| reader.directory(&path))).await;
    #[cfg(not(windows))]
    Err(UNSUPPORTED.into())
}

#[tauri::command]
pub async fn usb_download_entry(
    device: String,
    path: String,
    destination: PathBuf,
    directory: bool,
) -> Result<(), String> {
    #[cfg(windows)]
    return card_task(move || {
        files::with_reader(&device, |reader| {
            reader.download(&path, &destination, directory)
        })
    })
    .await;
    #[cfg(not(windows))]
    Err(UNSUPPORTED.into())
}

#[tauri::command]
pub async fn usb_edit_entry(
    device: String,
    path: String,
    change: UsbFileChange,
) -> Result<Option<String>, String> {
    #[cfg(windows)]
    return card_task(move || files::with_reader(&device, |reader| reader.edit(&path, change)))
        .await;
    #[cfg(not(windows))]
    Err(UNSUPPORTED.into())
}

#[tauri::command]
pub async fn usb_module_latest() -> Result<ReleaseInfo, String> {
    Ok(latest_release(&client()?).await?.info())
}

#[tauri::command]
pub async fn change_usb_modules(
    target: UsbModuleStatus,
    change: Change,
) -> Result<UsbModuleStatus, String> {
    match change {
        Change::Github { version } => {
            let client = client()?;
            let release = latest_release(&client).await?;
            if version != format!("v{}", release.version) {
                return Err("GitHub 最新版本已变化，请重新检查更新。".into());
            }
            let bytes = release.download(&client).await?;
            card_task(move || {
                manage(
                    target,
                    Update::Install(module_payload(bytes, &release.version)?),
                )
            })
            .await
        }
        Change::Local {
            source,
            fingerprint,
        } => {
            card_task(move || {
                let package = local_module_payload(&source)?;
                if package.fingerprint() != fingerprint {
                    return Err("模块包在确认后发生了变化，请重新选择。".into());
                }
                manage(target, Update::Install(package))
            })
            .await
        }
        Change::Uninstall => card_task(move || manage(target, Update::Uninstall)).await,
        Change::Finish => card_task(move || manage(target, Update::Finish)).await,
    }
}
