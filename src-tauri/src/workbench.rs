use crate::{
    card_media::wav_info,
    dng,
    module_card::{
        CARD_WRITE, HOST_FILE, change_card_files, current_card, read_file, safe_metadata,
        stage_file,
    },
    zrv::ClipSequence,
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{State, ipc::Channel};
use z7ii_host_builder::firmware::{self, BuildError, Stage};

const HOST_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Serialize)]
pub struct HostResult {
    firmware: PathBuf,
    report: PathBuf,
    sha256: String,
}

#[tauri::command]
pub async fn build_host_firmware(
    source: PathBuf,
    folder: Option<PathBuf>,
    progress: Channel<&'static str>,
) -> Result<HostResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(folder) = folder {
            if let (Ok(source), Ok(folder)) = (source.canonicalize(), folder.canonicalize()) {
                if source.parent() == Some(folder.as_path()) {
                    return Err("请选择与原厂固件不同的输出文件夹。".into());
                }
            }
            return build_host(&source, &folder, |stage| report_host_stage(&progress, stage));
        }

        let parent = source
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or("找不到原厂固件所在文件夹，请手动选择输出位置。")?;
        let folder = tempfile::Builder::new()
            .prefix("Z7II-host-1.70-r5.1-")
            .tempdir_in(parent)
            .map_err(|error| format!("无法创建宿主固件输出文件夹：{error}"))?;
        let host = build_host(&source, folder.path(), |stage| report_host_stage(&progress, stage))?;
        let _ = folder.keep();
        Ok(host)
    })
    .await
    .map_err(|error| format!("宿主固件生成中断：{error}"))?
}

fn report_host_stage(progress: &Channel<&'static str>, stage: Stage) {
    let _ = progress.send(match stage {
        Stage::Reading => "正在读取原厂固件…",
        Stage::Checking => "正在校验原厂固件…",
        Stage::Patching => "正在应用主、副 E6 宿主补丁…",
        Stage::Packing => "正在生成升级包…",
        Stage::Verifying => "正在校验生成结果…",
        Stage::Writing => "正在保存升级包和报告…",
    });
}

fn build_host(
    source: &Path,
    folder: &Path,
    progress: impl FnMut(Stage),
) -> Result<HostResult, String> {
    let output = folder.join(HOST_FILE);
    firmware::build(source, &output, progress)
        .map(|report| HostResult {
            firmware: report.output,
            report: report.manifest,
            sha256: report.sha256,
        })
        .map_err(|error| match error {
            BuildError::InvalidInput => {
                "原厂固件校验失败。请选择尼康 Z 7II C 1.70 原版升级包 Z7_2_0170.bin。".into()
            }
            BuildError::InvalidContainer => "原厂固件容器校验失败。".into(),
            BuildError::InvalidMaster => "主 E6 宿主补丁校验失败。".into(),
            BuildError::InvalidSlave => "副 E6 宿主补丁校验失败。".into(),
            BuildError::InvalidPackage => "生成的升级包未通过校验。".into(),
            BuildError::OutputExists(path) => format!(
                "固件或校验报告已存在，请选择另一个输出文件夹。{}",
                path.display()
            ),
            BuildError::Io(error) => format!("无法读取或保存固件文件：{error}"),
        })
}

fn validated_host(path: &Path) -> Result<Vec<u8>, String> {
    let data = read_file(path, HOST_LIMIT)
        .map_err(|error| format!("读取宿主固件失败：{error}"))?
        .ok_or("找不到宿主固件。")?;
    if !firmware::is_host_package(&data) {
        return Err("文件未通过 1.70-r5.1 宿主固件校验。".into());
    }
    Ok(data)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostCardResult {
    path: PathBuf,
    backup_path: Option<PathBuf>,
}

#[tauri::command]
pub async fn write_host_to_card(
    app: tauri::AppHandle,
    card_id: String,
    source: PathBuf,
    build: bool,
    progress: Channel<&'static str>,
) -> Result<HostCardResult, String> {
    let backup = crate::media_backups(&app)?;
    crate::card_task(move || {
        current_card(&card_id)?;
        let data = if build {
            let folder = tempfile::tempdir()
                .map_err(|error| format!("无法准备宿主固件生成目录：{error}"))?;
            let host = build_host(&source, folder.path(), |stage| {
                report_host_stage(&progress, stage)
            })?;
            validated_host(&host.firmware)?
        } else {
            let _ = progress.send("正在校验宿主固件…");
            validated_host(&source)?
        };

        let _guard = CARD_WRITE
            .lock()
            .map_err(|_| "存储卡写入服务异常，请重启应用。")?;
        let card = current_card(&card_id)?;
        let path = card.path().join(HOST_FILE);
        if build {
            if let (Ok(source), Ok(target)) = (source.canonicalize(), path.canonicalize()) {
                if source == target {
                    return Err("原厂固件位于写入目标，请先将原厂固件复制到电脑后再生成并写卡。".into());
                }
            }
        }
        let _ = progress.send("正在写入存储卡…");
        let backup_path = change_card_files(
            card.path(),
            &backup,
            &[(HOST_FILE, Some(&data))],
            HOST_LIMIT,
            || current_card(&card_id).map(|_| ()),
        )?;
        let _ = progress.send("正在校验卡上固件…");
        let verified = current_card(&card_id).and_then(|_| validated_host(&path));
        if let Err(error) = verified {
            let location = backup_path
                .as_ref()
                .map(|path| format!(" 电脑备份位于 {}", path.display()))
                .unwrap_or_default();
            return Err(format!(
                "写入后的宿主固件校验失败，请勿使用卡上的固件。{error}{location}"
            ));
        }
        Ok(HostCardResult { path, backup_path })
    })
    .await
}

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

fn validate_movie(source: &Path, movie: &Path) -> Result<(), String> {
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
    Ok(())
}

#[derive(Serialize)]
pub struct SyncVideo {
    path: PathBuf,
    frames: u32,
    timeout: u32,
    sync: u32,
    unknown: u32,
}

#[tauri::command]
pub async fn inspect_zrv_movie(
    source: PathBuf,
    movie: Option<PathBuf>,
) -> Result<Option<SyncVideo>, String> {
    validate_source(&source)?;
    let movie = movie.or_else(|| {
        ["MOV", "MP4", "mov", "mp4"]
            .into_iter()
            .map(|extension| source.with_extension(extension))
            .find(|path| path.is_file())
    });
    let Some(movie) = movie else {
        return Ok(None);
    };
    validate_movie(&source, &movie)?;
    tauri::async_runtime::spawn_blocking(move || {
        let clip = ClipSequence::open(&source).map_err(|error| error.to_string())?;
        let (positions, frames) = dng::movie_timeline(&clip, &source, &movie)
            .map_err(|error| format!("同步检查失败：{error}"))?;
        let counts = clip.movie_frame_counts(&positions, frames);
        Ok(Some(SyncVideo {
            path: movie,
            frames,
            timeout: counts.timeout,
            sync: counts.sync,
            unknown: counts.unknown,
        }))
    })
    .await
    .map_err(|error| format!("同步检查中断：{error}"))?
}

#[derive(Default)]
pub struct ZrvExportState(Mutex<Option<Arc<AtomicBool>>>);

#[derive(Clone, Serialize)]
pub struct ExportProgress {
    done: u32,
    total: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MissingFrame {
    Previous,
    Black,
}

#[tauri::command]
pub async fn export_zrv(
    state: State<'_, ZrvExportState>,
    source: PathBuf,
    folder: PathBuf,
    movie: Option<PathBuf>,
    black_level: Option<u16>,
    missing_frame: Option<MissingFrame>,
    progress: Channel<ExportProgress>,
) -> Result<Option<PathBuf>, String> {
    validate_source(&source)?;
    if let Some(movie) = &movie {
        validate_movie(&source, movie)?;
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
            black_level,
            missing_frame.map(|mode| match mode {
                MissingFrame::Previous => dng::MissingFrame::Previous,
                MissingFrame::Black => dng::MissingFrame::Black,
            }),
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

#[derive(Serialize)]
pub struct FrameReport {
    path: PathBuf,
    summary: String,
}

#[tauri::command]
pub async fn export_zrv_report(
    source: PathBuf,
    folder: PathBuf,
    movie: Option<PathBuf>,
    details: bool,
) -> Result<Option<FrameReport>, String> {
    validate_source(&source)?;
    let movie = if details { None } else { movie };
    if let Some(movie) = &movie {
        validate_movie(&source, movie)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let result = dng::write_frame_report(&source, &folder, movie.as_deref(), details)
            .map_err(|error| format!("帧报告导出失败：{error}"))?;
        Ok(result.map(|(path, report)| FrameReport {
            path,
            summary: match report {
                dng::Report::Details(count) => format!("已导出 {count} 帧的逐帧明细。"),
                dng::Report::Dropped(count) => format!("已导出 {count} 个超时帧的报告。"),
                dng::Report::Movie(counts) => format!(
                    "已导出 3 个同步报告 CSV（超时 {}、同步 {}、待确认 {}）。",
                    counts.timeout, counts.sync, counts.unknown
                ),
            },
        }))
    })
    .await
    .map_err(|error| format!("帧报告导出中断：{error}"))?
}

#[tauri::command]
pub fn cancel_zrv_export(state: State<'_, ZrvExportState>) -> Result<(), String> {
    if let Some(cancelled) = &*state.0.lock().map_err(|_| "无法读取导出状态。")? {
        cancelled.store(true, Ordering::Relaxed);
    }
    Ok(())
}
