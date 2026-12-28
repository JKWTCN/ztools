use crate::{card_media::lut_name_valid, cube_fit, module_card::stage_file, nefx_repair};
use parsek_nefx::{Language, Options, Update};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use tauri::ipc::Channel;

pub fn cube_pair(source: &Path) -> Result<(Vec<u8>, Vec<u8>), String> {
    if !source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cube"))
    {
        return Err("请选择 .cube 文件。".into());
    }
    let text = fs::read_to_string(source).map_err(|error| format!("读取 .cube 失败：{error}"))?;
    cube_fit::convert(&text)
}

#[derive(Serialize)]
pub struct LutExport {
    preview: PathBuf,
    table: PathBuf,
    format: String,
}

#[tauri::command]
pub async fn convert_photo_lut(source: PathBuf, output: PathBuf) -> Result<LutExport, String> {
    tauri::async_runtime::spawn_blocking(move || export_lut(&source, &output))
        .await
        .map_err(|error| format!("转换任务中断：{error}"))?
}

fn export_lut(source: &Path, output: &Path) -> Result<LutExport, String> {
    let preview = output.with_extension("LUT");
    let table = output.with_extension("Y3D");
    let name = preview
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("");
    if !lut_name_valid(name) {
        return Err("LUT 文件名请使用 1–19 个英文字母、数字、空格、短横线或下划线。".into());
    }
    let folder = preview
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or("请选择输出文件夹。")?;
    for path in [&preview, &table] {
        if path.try_exists().map_err(|error| error.to_string())? {
            return Err(format!("文件已存在：{}", path.display()));
        }
    }

    let (preview_data, table_data) = cube_pair(source)?;
    let preview_staged =
        stage_file(folder, &preview_data).map_err(|error| format!("写入 LUT 失败：{error}"))?;
    let table_staged =
        stage_file(folder, &table_data).map_err(|error| format!("写入 Y3D 失败：{error}"))?;
    table_staged
        .persist_noclobber(&table)
        .map_err(|error| format!("保存 Y3D 失败：{}", error.error))?;
    if let Err(error) = preview_staged.persist_noclobber(&preview) {
        fs::remove_file(&table).map_err(|cleanup| {
            format!("保存 LUT 失败：{}；清理 Y3D 失败：{cleanup}", error.error)
        })?;
        return Err(format!("保存 LUT 失败：{}", error.error));
    }
    Ok(LutExport {
        preview,
        table,
        format: String::from_utf8_lossy(&table_data[..4]).into_owned(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsekOptions {
    correct_ca: bool,
    reference_motion: bool,
    #[serde(default)]
    english: bool,
}

#[derive(Serialize)]
pub struct PhotoProgress {
    percent: Option<u32>,
    message: String,
}

#[tauri::command]
pub async fn run_parsek(
    files: Vec<PathBuf>,
    output: Option<PathBuf>,
    options: ParsekOptions,
    progress: Channel<PhotoProgress>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let report = |update| {
            let update = match update {
                Update::Status(percent, message) => PhotoProgress {
                    percent: Some(percent),
                    message,
                },
                Update::Log(message) => PhotoProgress {
                    percent: None,
                    message,
                },
            };
            let _ = progress.send(update);
        };
        let language = if options.english {
            Language::English
        } else {
            Language::Chinese
        };
        let result = match output {
            Some(path) => parsek_nefx::merge(
                &files,
                &path,
                Options {
                    correct_ca: options.correct_ca,
                    reference_motion: options.reference_motion,
                },
                language,
                report,
            ),
            None => parsek_nefx::calculate_alignment(&files, language, report),
        };
        result.map_err(|error| format!("{error:#}"))
    })
    .await
    .map_err(|error| format!("像素偏移任务中断：{error}"))?
}

#[derive(Serialize)]
pub struct RepairResult {
    source: PathBuf,
    output: Option<PathBuf>,
    error: Option<String>,
}

#[tauri::command]
pub async fn repair_nefx(
    inputs: Vec<PathBuf>,
    folder: Option<PathBuf>,
    progress: Channel<PhotoProgress>,
) -> Result<Vec<RepairResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut files = BTreeSet::new();
        for input in inputs {
            files.extend(
                nefx_repair::source_files(&input)
                    .map_err(|error| format!("无法读取 {}：{error}", input.display()))?,
            );
        }
        if files.is_empty() {
            return Err("所选位置没有可处理的 NEFX 文件。".into());
        }
        let count = files.len();
        let results = files
            .into_iter()
            .enumerate()
            .map(|(index, source)| {
                let _ = progress.send(PhotoProgress {
                    percent: Some((100 * index / count) as u32),
                    message: format!("正在检查 {}/{} · {}", index + 1, count, source.display()),
                });
                let result = nefx_repair::repair(&source, folder.as_deref());
                match result {
                    Ok(output) => RepairResult {
                        source,
                        output,
                        error: None,
                    },
                    Err(error) => RepairResult {
                        source,
                        output: None,
                        error: Some(error.to_string()),
                    },
                }
            })
            .collect();
        Ok(results)
    })
    .await
    .map_err(|error| format!("NEFX 修复任务中断：{error}"))?
}
