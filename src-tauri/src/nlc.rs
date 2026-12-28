// SPDX-License-Identifier: MIT
//! Convert the independently encoded Y and CbCr streams to 12-bit FFV1.
use serde::Serialize;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::ipc::Channel;
use tempfile::NamedTempFile;

#[path = "zrv_engine/zrv_nef.rs"]
mod nef;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

const PITCH: usize = 2880;
const PLANE: usize = PITCH * 1080;
#[derive(Clone, Copy)]
struct ClipInfo {
    width: usize,
    stride: usize,
}
impl ClipInfo {
    fn packed_bytes(self) -> usize {
        PLANE
    }
}

fn signature(plane: &[u8]) -> u32 {
    let prime = 16777619;
    let word = |i| u32::from_le_bytes(plane[i..i + 4].try_into().unwrap());
    let row = |i| {
        (word(i).wrapping_mul(prime) ^ word(i + PITCH / 2)).wrapping_mul(prime)
            ^ word(i + PITCH - 4)
    };
    let mut h = 2166136261;
    for i in (0..1080).step_by(31) {
        h = (h ^ row(i * PITCH)).wrapping_mul(prime);
    }
    h ^ row(PLANE - PITCH)
}

fn words(head: &[u8; 64]) -> [u32; 16] {
    std::array::from_fn(|i| u32::from_le_bytes(head[i * 4..i * 4 + 4].try_into().unwrap()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NlcInfo {
    frames: u32,
    pairs: u64,
    truncated: bool,
    ffmpeg: bool,
}

#[derive(Serialize, Clone)]
pub struct Progress {
    done: u32,
    total: u32,
}

// Audio can arrive several pictures late. Scan headers, seeking over image
// payloads, so FFmpeg can read both inputs concurrently with bounded memory.
fn scan(src: &mut File, mut pcm: Option<&mut File>) -> io::Result<NlcInfo> {
    let size = src.metadata()?.len();
    let mut previous = None;
    let (mut pos, mut samples, mut last, mut recorded) = (0u64, 0u64, 0u64, 0u64);
    let mut head = [0u8; 64];
    while size - pos >= 64 {
        src.seek(SeekFrom::Start(pos))?;
        src.read_exact(&mut head)?;
        let h = words(&head);
        let span = u64::from(h[1]);
        if span == 0 || span % 4096 != 0 || span > 6 * 1024 * 1024 + 4096 {
            return Err(invalid("Invalid NLC block length"));
        }
        if span > size - pos {
            break;
        }
        pos += span;
        match &head[..4] {
            b"NLC8" => {
                if h[4..8] != [1920, 1080, 25, 1]
                    || previous.is_some_and(|seq| seq != h[2])
                    || h[8] > 3 << 20
                    || h[9] > 3 << 20
                    || h[10] != (64 + h[8]).next_multiple_of(64)
                    || h[1] != (h[10] + h[9]).next_multiple_of(4096)
                {
                    return Err(invalid("Invalid NLC8 frame or sequence"));
                }
                previous = Some(h[2].wrapping_add(1));
                samples += 1920;
            }
            b"NLA1" => {
                let start = (u64::from(h[7]) << 32) | u64::from(h[2]);
                let count = u64::from(h[3]);
                if h[4..7] != [48000, 2, 16]
                    || !(1..=24024).contains(&count)
                    || (64 + count * 4).next_multiple_of(4096) != span
                    || start < last
                    || start > samples
                    || count > samples - start
                {
                    return Err(invalid("Invalid NLA1 audio timing or format"));
                }
                if let Some(out) = pcm.as_deref_mut() {
                    out.seek(SeekFrom::Start(start * 4))?;
                    if io::copy(&mut src.take(count * 4), out)? != count * 4 {
                        return Err(invalid("Incomplete PCM payload"));
                    }
                }
                last = start + count;
                recorded += count;
            }
            _ => return Err(invalid("Unknown NLC block")),
        }
    }
    if samples == 0 {
        return Err(invalid("No complete NLC frames"));
    }
    if recorded != 0 {
        if let Some(out) = pcm {
            out.set_len(samples * 4)?;
        }
    }
    src.rewind()?;
    Ok(NlcInfo {
        frames: (samples / 1920) as u32,
        pairs: recorded,
        truncated: pos != size,
        ffmpeg: ffmpeg_path().is_some(),
    })
}

fn decode(
    input: File,
    out: &mut dyn Write,
    progress: &Channel<Progress>,
    total: u32,
) -> io::Result<u32> {
    let info = ClipInfo {
        width: 1920,
        stride: PITCH,
    };
    let mut src = BufReader::new(input);
    let mut data = vec![0u8; PLANE];
    let mut pixels = vec![0u8; 1920 * 1080 * 4];
    let mut count = 0;
    let mut previous = None;
    let mut buf = Vec::new();
    let mut head = [0u8; 64];
    let invalid = || io::Error::other("Invalid NLC8 frame or sequence");
    loop {
        if src.read(&mut head[..1])? == 0 {
            break;
        }
        if let Err(e) = src.read_exact(&mut head[1..]) {
            if e.kind() != io::ErrorKind::UnexpectedEof {
                return Err(e);
            }
            eprintln!("Incomplete last header, kept {count} frames");
            break;
        }
        let h = words(&head);
        let (span, y, uv, offset) = (h[1] as usize, h[8] as usize, h[9] as usize, h[10] as usize);
        if &head[..4] == b"NLA1" && (4096..=98304).contains(&span) {
            src.seek_relative(span as i64 - 64)?;
            continue;
        }
        if &head[..4] != b"NLC8"
            || h[4..8] != [1920, 1080, 25, 1]
            || previous.is_some_and(|n| h[2] != n)
            || y > 3 << 20
            || uv > 3 << 20
            || offset != (64 + y).next_multiple_of(64)
            || span != (offset + uv).next_multiple_of(4096)
        {
            return Err(invalid());
        }
        buf.resize(span - 64, 0);
        if let Err(e) = src.read_exact(&mut buf) {
            if e.kind() != io::ErrorKind::UnexpectedEof {
                return Err(e);
            }
            eprintln!("Incomplete last frame, kept {count} frames");
            break;
        }
        for (plane, stream) in [&buf[..y], &buf[offset - 64..offset - 64 + uv]]
            .iter()
            .enumerate()
        {
            nef::unpack(stream, &mut data, info)?;
            if signature(&data) != h[14 + plane] {
                return Err(io::Error::other(format!(
                    "Source mismatch at frame {}, plane {plane}",
                    h[2]
                )));
            }
            for (i, v) in data.chunks_exact(3).enumerate() {
                let a = u16::from(v[0]) | (u16::from(v[1] & 15) << 8);
                let b = u16::from(v[1] >> 4) | (u16::from(v[2]) << 4);
                let (l, r) = if plane == 0 {
                    (4 * i, 4 * i + 2)
                } else {
                    (4147200 + 2 * i, 6220800 + 2 * i)
                };
                pixels[l..l + 2].copy_from_slice(&a.to_le_bytes());
                pixels[r..r + 2].copy_from_slice(&b.to_le_bytes());
            }
        }
        out.write_all(&pixels)?;
        previous = Some(h[2].wrapping_add(1));
        count += 1;
        if count % 8 == 0 || count == total {
            let _ = progress.send(Progress { done: count, total });
        }
    }
    if count == 0 {
        return Err(invalid());
    }
    Ok(count)
}

fn open_clip(path: &Path) -> io::Result<File> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("nlc"))
        || !path.is_file()
    {
        return Err(invalid("Select an NLC file"));
    }
    File::open(path)
}

fn ffmpeg_path() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Ok(exe) = std::env::current_exe() {
        let adjacent = exe.with_file_name(name);
        if adjacent.is_file() {
            return Some(adjacent);
        }
    }
    #[cfg(target_os = "macos")]
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let path = Path::new(dir).join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn convert(path: &Path, output: &Path, progress: &Channel<Progress>) -> io::Result<()> {
    let mut src = open_clip(path)?;
    if !output
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("mkv"))
        || !output.is_absolute()
    {
        return Err(invalid("Select an MKV destination"));
    }
    if output.exists() {
        return Err(io::Error::other("Output MKV exists, refusing to overwrite"));
    }
    let executable = ffmpeg_path().ok_or_else(|| invalid("FFmpeg: not found"))?;
    let mut track = NamedTempFile::new()?;
    let info = scan(&mut src, Some(track.as_file_mut()))?;
    let temp = tempfile::Builder::new()
        .suffix(".mkv")
        .tempfile_in(output.parent().unwrap())?
        .into_temp_path();
    let mut command = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "yuv422p12le",
        "-s",
        "1920x1080",
        "-framerate",
        "25",
        "-i",
        "pipe:0",
    ]);
    if info.pairs != 0 {
        command
            .args(["-f", "s16le", "-ar", "48000", "-ac", "2", "-i"])
            .arg(track.path())
            .args(["-c:a", "pcm_s16le"]);
    }
    let mut ff = command
        .args(["-c:v", "ffv1", "-level", "3", "-slicecrc", "1"])
        .arg(&temp)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| io::Error::other(format!("FFmpeg: {e}")))?;
    let result = decode(src, &mut ff.stdin.take().unwrap(), progress, info.frames);
    let exit = ff.wait()?;
    let count = result?;
    if !exit.success() {
        return Err(io::Error::other("FFmpeg failed"));
    }
    if count != info.frames {
        return Err(invalid("Source changed during export"));
    }
    temp.persist_noclobber(output).map_err(|e| e.error)?;
    Ok(())
}

#[tauri::command]
pub async fn inspect_nlc(source: PathBuf) -> Result<NlcInfo, String> {
    tauri::async_runtime::spawn_blocking(move || scan(&mut open_clip(&source)?, None))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn export_nlc(
    source: PathBuf,
    output: PathBuf,
    progress: Channel<Progress>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || convert(&source, &output, &progress))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}
