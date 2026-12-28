mod card_media;
mod module_card;
mod module_release;
mod module_settings;

use card_media::{
    LutEntry, ShutterSlot, change_shutter, import_lut, list_luts, list_shutter_slots, remove_lut,
    shutter_audio,
};
use module_card::{
    CARD_WRITE, Card, current_card, install_modules, installed_version, mounted_cards,
};
use module_release::{ReleaseInfo, latest_release, module_payload};
use module_settings::{ModuleSettings, Setting, load_settings, save_setting};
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
async fn list_module_cards() -> Result<Vec<Card>, String> {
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
async fn read_module_settings(card_id: String) -> Result<ModuleSettings, String> {
    card_task(move || load_settings(&current_card(&card_id)?)).await
}

#[tauri::command]
async fn save_module_setting(
    card_id: String,
    setting: Setting,
    expected: u32,
    value: u32,
) -> Result<(), String> {
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        save_setting(&current_card(&card_id)?, setting, expected, value)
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
enum ShutterChange {
    Import { source: PathBuf },
    Remove,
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
    change: ShutterChange,
) -> Result<Option<PathBuf>, String> {
    let backup = media_backups(&app)?;
    card_task(move || {
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        let source = match &change {
            ShutterChange::Import { source } => Some(source.as_path()),
            ShutterChange::Remove => None,
        };
        change_shutter(&card, &backup, slot, source)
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
            LutChange::Remove { name } => remove_lut(&card, &backup, &name),
        }
    })
    .await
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
    let backup_parent = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("找不到应用数据目录：{error}"))?
        .join("module-backups");
    card_task(move || {
        let files = module_payload(downloaded, &release.version)?;
        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        if installed_version(card.path())?.is_some_and(|installed| installed > release.version) {
            return Err("这张卡上的模块版本高于当前 GitHub 正式版。".into());
        }
        let backup = install_modules(card.path(), &backup_parent, &files, || {
            current_card(&card_id).map(|_| ())
        })?;
        Ok(ModuleUpdate {
            version,
            backup_path: backup.map(|path| path.to_string_lossy().into_owned()),
        })
    })
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            list_module_cards,
            read_module_version,
            read_module_settings,
            save_module_setting,
            read_card_shutter_slots,
            preview_card_shutter,
            change_card_shutter,
            read_card_luts,
            change_card_lut,
            check_module_update,
            update_card_modules,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
