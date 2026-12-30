use crate::card_task;
use crate::module_release::{
    ModulePackage, ReleaseInfo, client, latest_release, local_module_payload, module_payload,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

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
fn run(request: Value) -> Result<UsbModuleStatus, String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Reply {
        Status { status: UsbModuleStatus },
        Error { error: String },
    }

    let path = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("ztools-usb.exe");
    let mut child = Command::new(path)
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动 ztools USB 组件：{error}"))?;
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes());
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        let report = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ztools USB 组件异常退出：{}", report.trim()));
    }
    written.map_err(|error| error.to_string())?;
    match serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("ztools USB 组件返回了无效响应：{error}"))?
    {
        Reply::Status { status } => Ok(status),
        Reply::Error { error } => Err(error),
    }
}

#[cfg(not(windows))]
fn run(_request: Value) -> Result<UsbModuleStatus, String> {
    Err("相机 USB 模块管理目前支持 Windows。".into())
}

fn install(target: UsbModuleStatus, package: ModulePackage) -> Result<UsbModuleStatus, String> {
    let [main, slave, ..] = package.files;
    if [&main, &slave].iter().any(|image| image.len() > 4 << 20) {
        return Err("主副模块分别不得超过 4 MiB。".into());
    }
    let temp = tempfile::tempdir().map_err(|error| error.to_string())?;
    let main_path = temp.path().join("Z72MAIN.BIN");
    let slave_path = temp.path().join("Z72SMAIN.BIN");
    std::fs::write(&main_path, main).map_err(|error| error.to_string())?;
    std::fs::write(&slave_path, slave).map_err(|error| error.to_string())?;
    run(json!({ "action": "install", "target": target, "main": main_path, "slave": slave_path }))
}

#[tauri::command]
pub async fn usb_module_status() -> Result<UsbModuleStatus, String> {
    card_task(|| run(json!({ "action": "status" }))).await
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
            card_task(move || install(target, module_payload(bytes, &release.version)?)).await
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
                install(target, package)
            })
            .await
        }
        Change::Uninstall => {
            card_task(move || run(json!({ "action": "uninstall", "target": target }))).await
        }
        Change::Finish => {
            card_task(move || run(json!({ "action": "finish", "target": target }))).await
        }
    }
}
