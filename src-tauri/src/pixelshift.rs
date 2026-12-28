use serde::Serialize;
use std::{
    fs,
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    thread,
};
use tauri::{State, ipc::Channel};

const HELPER: &[u8] = include_bytes!(env!("ZTOOLS_PIXELSHIFT_HELPER"));

#[derive(Default)]
pub struct PixelshiftState(Mutex<Option<PathBuf>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PixelshiftResult {
    exit_code: Option<i32>,
    cancelled: bool,
}

fn stream_logs(reader: impl Read, channel: &Channel<String>) {
    for line in BufReader::new(reader).split(b'\n').map_while(Result::ok) {
        let _ = channel.send(
            String::from_utf8_lossy(&line)
                .trim_end_matches('\r')
                .to_owned(),
        );
    }
}

fn launch(
    directory: &Path,
    cancel: &Path,
    arguments: Vec<String>,
    logs: Channel<String>,
) -> io::Result<PixelshiftResult> {
    let path = directory.join(if cfg!(windows) {
        "z7ii-pixelshift.exe"
    } else {
        "z7ii-pixelshift"
    });
    fs::write(&path, HELPER)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    }

    let mut command = Command::new(path);
    command
        .args(arguments)
        .env("ZTOOLS_PIXELSHIFT_CANCEL", cancel)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("piped child stdout");
    let stderr = child.stderr.take().expect("piped child stderr");
    let status = thread::scope(|scope| {
        scope.spawn(|| stream_logs(stdout, &logs));
        scope.spawn(|| stream_logs(stderr, &logs));
        child.wait()
    })?;
    Ok(PixelshiftResult {
        exit_code: status.code(),
        cancelled: !status.success() && cancel.exists(),
    })
}

#[tauri::command]
pub async fn run_pixelshift(
    state: State<'_, PixelshiftState>,
    arguments: Vec<String>,
    logs: Channel<String>,
) -> Result<PixelshiftResult, String> {
    let allowed = [
        "merge", "synth", "wrap", "eval", "bench", "lenscal", "licenses", "help", "version",
    ];
    if !arguments
        .first()
        .is_some_and(|command| allowed.contains(&command.as_str()))
    {
        return Err("请选择有效的高级像素偏移命令。".into());
    }
    let directory = tempfile::Builder::new()
        .prefix("ztools-pixelshift-")
        .tempdir()
        .map_err(|error| format!("无法准备像素偏移工具：{error}"))?;
    let cancel = directory.path().join("cancel");
    {
        let mut active = state.0.lock().map_err(|_| "无法读取像素偏移任务状态。")?;
        if active.is_some() {
            return Err("已有一个高级像素偏移任务在运行。".into());
        }
        *active = Some(cancel.clone());
    }

    let result = tauri::async_runtime::spawn_blocking(move || {
        launch(directory.path(), &cancel, arguments, logs)
    })
    .await;
    *state.0.lock().map_err(|_| "无法读取像素偏移任务状态。")? = None;
    result
        .map_err(|error| format!("高级像素偏移任务中断：{error}"))?
        .map_err(|error| format!("无法运行高级像素偏移工具：{error}"))
}

#[tauri::command]
pub fn cancel_pixelshift(state: State<'_, PixelshiftState>) -> Result<(), String> {
    if let Some(path) = &*state.0.lock().map_err(|_| "无法读取像素偏移任务状态。")? {
        match fs::write(path, []) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("取消像素偏移任务失败：{error}")),
        }
    }
    Ok(())
}
