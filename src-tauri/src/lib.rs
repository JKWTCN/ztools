mod card_media;
mod card_presets;
#[path = "photo_engine/cube_fit.rs"]
mod cube_fit;
// Keep the upstream modules intact. Desktop frontends use different parts of their public API.
#[allow(dead_code)]
#[path = "zrv_engine/dng.rs"]
mod dng;
mod github;
mod module_card;
mod nlc;
mod module_release;
mod module_usb;
#[path = "zrv_engine/mov.rs"]
mod mov;
#[path = "photo_engine/nefx_repair.rs"]
mod nefx_repair;
mod photo_tools;
mod pixelshift;
mod workbench;
#[allow(dead_code)]
#[path = "zrv_engine/zrv.rs"]
mod zrv;

use card_media::{
    LutEntry, ShutterSlot, change_shutter, import_lut, list_luts, list_shutter_slots, remove_lut,
    shutter_audio, write_lut_pair, write_shutter,
};
use card_presets::{
    Np3Assets, ReferenceSlot, change_calibration, change_reference, import_np3, list_np3,
    list_references, read_reference, remove_np3, write_reference,
};
use module_card::{
    CARD_WRITE, Card, current_card, install_modules, installed_version, mounted_cards,
    uninstall_modules,
};
use module_release::{
    ModulePackage, ReleaseInfo, latest_release, local_module_payload, module_payload,
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{Manager, ipc::Response};

async fn card_task<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| format!("存储卡任务中断：{error}"))?
}

#[tauri::command]
async fn list_cards() -> Result<Vec<Card>, String> {
    card_task(|| Ok(mounted_cards())).await
}

#[tauri::command]
async fn read_module_version(card_id: String) -> Result<Option<String>, String> {
    card_task(move || {
        let card = current_card(&card_id)?;
        Ok(installed_version(card.path())?.map(|version| format!("v{version}")))
    })
    .await
}

#[tauri::command]
async fn read_card_shutter_slots(card_id: String) -> Result<Vec<ShutterSlot>, String> {
    card_task(move || Ok(list_shutter_slots(&current_card(&card_id)?))).await
}

#[tauri::command]
async fn preview_card_shutter(card_id: String, slot: u32) -> Result<Response, String> {
    card_task(move || {
        Ok(Response::new(shutter_audio(
            &current_card(&card_id)?,
            slot,
        )?))
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum SlotChange {
    Import { source: PathBuf },
    Remove,
}

impl SlotChange {
    fn source(&self) -> Option<&std::path::Path> {
        match self {
            Self::Import { source } => Some(source),
            Self::Remove => None,
        }
    }
}

fn media_backups(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|directory| directory.join("card-media-backups"))
        .map_err(|error| format!("找不到应用数据目录：{error}"))
}

#[tauri::command]
async fn change_card_shutter(
    app: tauri::AppHandle,
    card_id: String,
    slot: u32,
    change: SlotChange,
) -> Result<Option<PathBuf>, String> {
    let backup = media_backups(&app)?;
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        change_shutter(&card, &backup, slot, change.source())
    })
    .await
}

#[tauri::command]
async fn write_shutter_to_card(
    app: tauri::AppHandle,
    card_id: String,
    slot: u32,
    data: Vec<u8>,
) -> Result<Option<PathBuf>, String> {
    let backup = media_backups(&app)?;
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        write_shutter(&current_card(&card_id)?, &backup, slot, Some(&data))
    })
    .await
}

#[tauri::command]
async fn read_card_references(card_id: String) -> Result<Vec<ReferenceSlot>, String> {
    card_task(move || Ok(list_references(&current_card(&card_id)?))).await
}

#[tauri::command]
async fn read_card_reference(card_id: String, slot: u32) -> Result<Response, String> {
    card_task(move || Ok(Response::new(read_reference(&current_card(&card_id)?, slot)?))).await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum ReferenceChange {
    Import { source: PathBuf },
    ImportData { data: Vec<u8> },
    Remove,
}

#[tauri::command]
async fn change_card_reference(
    app: tauri::AppHandle,
    card_id: String,
    slot: u32,
    change: ReferenceChange,
) -> Result<Option<PathBuf>, String> {
    let backup = media_backups(&app)?;
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        match change {
            ReferenceChange::Import { source } => {
                change_reference(&card, &backup, slot, Some(&source))
            }
            ReferenceChange::ImportData { data } => {
                write_reference(&card, &backup, slot, Some(&data))
            }
            ReferenceChange::Remove => write_reference(&card, &backup, slot, None),
        }
    })
    .await
}

#[tauri::command]
async fn read_card_np3(card_id: String) -> Result<Np3Assets, String> {
    card_task(move || list_np3(&current_card(&card_id)?)).await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Np3Change {
    Import { sources: Vec<PathBuf> },
    Remove { filename: String },
    ImportCalibration { source: PathBuf },
    RemoveCalibration,
}

#[tauri::command]
async fn change_card_np3(
    app: tauri::AppHandle,
    card_id: String,
    change: Np3Change,
) -> Result<Option<PathBuf>, String> {
    let backup = media_backups(&app)?;
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        match change {
            Np3Change::Import { sources } => import_np3(&card, &backup, &sources),
            Np3Change::Remove { filename } => remove_np3(&card, &backup, &filename),
            Np3Change::ImportCalibration { source } => {
                change_calibration(&card, &backup, Some(&source))
            }
            Np3Change::RemoveCalibration => change_calibration(&card, &backup, None),
        }
    })
    .await
}

#[tauri::command]
async fn read_card_luts(card_id: String) -> Result<Vec<LutEntry>, String> {
    card_task(move || list_luts(&current_card(&card_id)?)).await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum LutChange {
    Import { preview: PathBuf, table: PathBuf },
    ImportCube { source: PathBuf, name: String },
    Remove { name: String },
}

#[tauri::command]
async fn change_card_lut(
    app: tauri::AppHandle,
    card_id: String,
    change: LutChange,
) -> Result<Option<PathBuf>, String> {
    let backup = media_backups(&app)?;
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        match change {
            LutChange::Import { preview, table } => import_lut(&card, &backup, &preview, &table),
            LutChange::ImportCube { source, name } => {
                let (preview, table) = photo_tools::cube_pair(&source)?;
                write_lut_pair(&card, &backup, &name, &preview, &table)
            }
            LutChange::Remove { name } => remove_lut(&card, &backup, &name),
        }
    })
    .await
}

#[derive(Serialize)]
struct AppUpdateCheck {
    version: String,
    comparison: &'static str,
}

#[tauri::command]
async fn check_app_update(app: tauri::AppHandle) -> Result<AppUpdateCheck, String> {
    let release = github::latest(&github::client(20)?, "ztools").await?;
    let version = release.version()?;
    let comparison = match app.package_info().version.cmp_precedence(&version) {
        std::cmp::Ordering::Less => "older",
        std::cmp::Ordering::Equal => "same",
        std::cmp::Ordering::Greater => "newer",
    };
    Ok(AppUpdateCheck {
        version: release.tag_name,
        comparison,
    })
}

#[tauri::command]
async fn check_module_update(card_id: String) -> Result<ModuleUpdateCheck, String> {
    let client = module_release::client()?;
    let release = latest_release(&client).await?;
    card_task(move || {
        let card = current_card(&card_id)?;
        let installed = installed_version(card.path())?;
        let comparison = match installed
            .as_ref()
            .map(|version| version.cmp(&release.version))
        {
            Some(std::cmp::Ordering::Less) => "older",
            Some(std::cmp::Ordering::Equal) => "same",
            Some(std::cmp::Ordering::Greater) => "newer",
            None => "unknown",
        };
        Ok(ModuleUpdateCheck {
            release: release.info(),
            installed: installed.map(|version| format!("v{version}")),
            comparison,
        })
    })
    .await
}

#[derive(Serialize)]
struct ModuleUpdateCheck {
    release: ReleaseInfo,
    installed: Option<String>,
    comparison: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModuleUpdate {
    version: String,
    backup_path: Option<String>,
}

fn module_backup_parent(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|path| path.join("module-backups"))
        .map_err(|error| format!("找不到应用数据目录：{error}"))
}

fn install_module_package(
    app: &tauri::AppHandle,
    card_id: &str,
    package: ModulePackage,
    from_github: bool,
) -> Result<ModuleUpdate, String> {
    let backup_parent = module_backup_parent(app)?;
    let _guard = CARD_WRITE
        .lock()
        .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
    let card = current_card(card_id)?;
    if from_github
        && installed_version(card.path())?.is_some_and(|installed| installed > package.version)
    {
        return Err("这张卡上的模块版本高于当前 GitHub 正式版。".into());
    }
    let backup = install_modules(card.path(), &backup_parent, &package.files, || {
        current_card(card_id).map(|_| ())
    })?;
    Ok(ModuleUpdate {
        version: format!("v{}", package.version),
        backup_path: backup.map(|path| path.to_string_lossy().into_owned()),
    })
}

#[tauri::command]
async fn update_card_modules(
    app: tauri::AppHandle,
    card_id: String,
    version: String,
) -> Result<ModuleUpdate, String> {
    let client = module_release::client()?;
    let release = latest_release(&client).await?;
    if version != format!("v{}", release.version) {
        return Err("GitHub 最新版本已变化，请重新检查更新。".into());
    }
    let downloaded = release.download(&client).await?;
    card_task(move || {
        let package = module_payload(downloaded, &release.version)?;
        install_module_package(&app, &card_id, package, true)
    })
    .await
}

#[derive(Serialize)]
struct LocalModuleInfo {
    version: String,
    fingerprint: String,
}

#[tauri::command]
async fn inspect_local_modules(source: PathBuf) -> Result<LocalModuleInfo, String> {
    card_task(move || {
        let package = local_module_payload(&source)?;
        Ok(LocalModuleInfo {
            version: format!("v{}", package.version),
            fingerprint: package.fingerprint(),
        })
    })
    .await
}

#[tauri::command]
async fn import_card_modules(
    app: tauri::AppHandle,
    card_id: String,
    source: PathBuf,
    fingerprint: String,
) -> Result<ModuleUpdate, String> {
    card_task(move || {
        let package = local_module_payload(&source)?;
        if package.fingerprint() != fingerprint {
            return Err("模块包在确认后发生了变化，请重新选择。".into());
        }
        install_module_package(&app, &card_id, package, false)
    })
    .await
}

#[tauri::command]
async fn uninstall_card_modules(
    app: tauri::AppHandle,
    card_id: String,
) -> Result<Option<String>, String> {
    card_task(move || {
        let backup_parent = module_backup_parent(&app)?;
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        let backup = uninstall_modules(card.path(), &backup_parent, || {
            current_card(&card_id).map(|_| ())
        })?;
        Ok(backup.map(|path| path.to_string_lossy().into_owned()))
    })
    .await
}

#[tauri::command]
fn set_caption_color(window: tauri::WebviewWindow, color: &str) -> Result<(), String> {
    #[cfg(not(windows))]
    let _ = (window, color);
    #[cfg(windows)]
    {
        use windows_sys::Win32::{
            Foundation::{E_INVALIDARG, E_NOTIMPL},
            Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute},
        };
        let rgb = color
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .ok_or("Invalid caption color")?;
        let color_ref = rgb.swap_bytes() >> 8;
        let hwnd = window.hwnd().map_err(|error| error.to_string())?;
        let result = unsafe {
            DwmSetWindowAttribute(
                hwnd.0,
                DWMWA_CAPTION_COLOR as u32,
                std::ptr::from_ref(&color_ref).cast(),
                size_of::<u32>() as u32,
            )
        };
        if result < 0 && !matches!(result, E_INVALIDARG | E_NOTIMPL) {
            return Err(format!("DwmSetWindowAttribute failed: {result:#010x}"));
        }
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(workbench::ZrvExportState::default())
        .manage(pixelshift::PixelshiftState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            set_caption_color,
            list_cards,
            read_module_version,
            read_card_references,
            read_card_reference,
            change_card_reference,
            read_card_np3,
            change_card_np3,
            read_card_shutter_slots,
            preview_card_shutter,
            change_card_shutter,
            write_shutter_to_card,
            read_card_luts,
            change_card_lut,
            check_app_update,
            check_module_update,
            update_card_modules,
            inspect_local_modules,
            import_card_modules,
            uninstall_card_modules,
            module_usb::usb_module_status,
            module_usb::usb_list_directory,
            module_usb::usb_download_entry,
            module_usb::usb_edit_entry,
            module_usb::usb_module_latest,
            module_usb::change_usb_modules,
            workbench::build_host_firmware,
            workbench::write_host_to_card,
            workbench::save_shutter_wav,
            nlc::inspect_nlc,
            nlc::export_nlc,
            workbench::inspect_zrv,
            workbench::inspect_zrv_movie,
            workbench::export_zrv,
            workbench::export_zrv_report,
            workbench::cancel_zrv_export,
            photo_tools::convert_photo_lut,
            photo_tools::run_parsek,
            photo_tools::repair_nefx,
            pixelshift::run_pixelshift,
            pixelshift::cancel_pixelshift,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
