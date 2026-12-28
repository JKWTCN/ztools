use crate::{
    card_media::wav_info,
    dng,
    module_card::{safe_metadata, stage_file},
    zrv::ClipSequence,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{State, ipc::Channel};

#[tauri::command]
pub async fn save_shutter_wav(path: PathBuf, data: Vec<u8>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || write_shutter_wav(&path, &data))
        .await
        .map_err(|error| format!("保存音效中断：{error}"))?
}

fn write_shutter_wav(path: &Path, data: &[u8]) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
    {
        return Err("请选择扩展名为 .WAV 的输出文件。".into());
    }
    if wav_info(data).is_none() {
        return Err("输出必须为最长 1 秒的 48 kHz、16 位 PCM WAV。".into());
    }

    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or("请选择输出文件夹。")?;
    let staged = stage_file(folder, data).map_err(|error| format!("写入音效失败：{error}"))?;
    safe_metadata(path).map_err(|error| format!("无法保存音效：{error}"))?;
    staged
        .persist(path)
        .map_err(|error| format!("保存音效失败：{}", error.error))?;
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZrvInfo {
    width: u32,
    height: u32,
    fps: f64,
    frames: u32,
    parts: usize,
    dropped_frames: u32,
    audio: &'static str,
    black_level: Option<u16>,
    end_label: String,
}

fn validate_source(source: &Path) -> Result<(), String> {
    let valid = source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            let bytes = ext.as_bytes();
            ext.eq_ignore_ascii_case("zrv")
                || (bytes.len() >= 3
                    && bytes[0].eq_ignore_ascii_case(&b'z')
                    && bytes[1..].iter().all(u8::is_ascii_digit))
        });
    if !valid {
        return Err("请选择 .ZRV 首段或 .Z00 等续段。".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn inspect_zrv(source: PathBuf) -> Result<ZrvInfo, String> {
    tauri::async_runtime::spawn_blocking(move || read_zrv_info(&source))
        .await
        .map_err(|error| format!("ZRV 读取中断：{error}"))?
}

fn read_zrv_info(source: &Path) -> Result<ZrvInfo, String> {
    validate_source(source)?;
    let clip = ClipSequence::open(source).map_err(|error| format!("无法解析 ZRV：{error}"))?;
    let info = clip.info;
    Ok(ZrvInfo {
        width: info.width,
        height: info.height,
        fps: info.fps(),
        frames: info.frames,
        parts: clip.part_count(),
        dropped_frames: info.dropped_frames,
        audio: match info.audio {
            Some(track) if track.has_samples() && track.status == 0 => "双声道 PCM",
            Some(track) if track.has_samples() => "部分 PCM",
            _ => "无音频",
        },
        black_level: info.black_level,
        end_label: info.end_label(),
    })
}

#[derive(Default)]
pub struct ZrvExportState(Mutex<Option<Arc<AtomicBool>>>);

#[derive(Clone, Serialize)]
pub struct ExportProgress {
    done: u32,
    total: u32,
}

#[tauri::command]
pub async fn export_zrv(
    state: State<'_, ZrvExportState>,
    source: PathBuf,
    folder: PathBuf,
    movie: Option<PathBuf>,
    progress: Channel<ExportProgress>,
) -> Result<Option<PathBuf>, String> {
    validate_source(&source)?;
    if let Some(movie) = &movie {
        if !source
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zrv"))
        {
            return Err("同步视频时，请选择 .ZRV 首段。".into());
        }
        if !movie
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mov") || ext.eq_ignore_ascii_case("mp4"))
        {
            return Err("请选择对应的 MOV 或 MP4 文件。".into());
        }
    }

    let cancelled = Arc::new(AtomicBool::new(false));
    {
        let mut active = state.0.lock().map_err(|_| "无法读取导出状态。")?;
        if active.is_some() {
            return Err("已有一个 CinemaDNG 导出任务在运行。".into());
        }
        *active = Some(Arc::clone(&cancelled));
    }

    let result = tauri::async_runtime::spawn_blocking(move || {
        let result = dng::export(
            &source,
            &folder,
            None,
            None,
            movie.as_deref(),
            &cancelled,
            |done, total| {
                if done % 8 == 0 || done == total {
                    let _ = progress.send(ExportProgress { done, total });
                }
            },
        );
        match result {
            Ok(path) => Ok(Some(path)),
            Err(error)
                if error.kind() == std::io::ErrorKind::Interrupted
                    && cancelled.load(Ordering::Relaxed) =>
            {
                Ok(None)
            }
            Err(error) => Err(format!("CinemaDNG 导出失败：{error}")),
        }
    })
    .await;

    *state.0.lock().map_err(|_| "无法读取导出状态。")? = None;
    result.map_err(|error| format!("CinemaDNG 导出中断：{error}"))?
}

#[tauri::command]
pub fn cancel_zrv_export(state: State<'_, ZrvExportState>) -> Result<(), String> {
    if let Some(cancelled) = &*state.0.lock().map_err(|_| "无法读取导出状态。")? {
        cancelled.store(true, Ordering::Relaxed);
    }
    Ok(())
}
