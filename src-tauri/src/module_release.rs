use crate::module_card::{
    MODULE_FILES, MODULE_LIMIT, read_file, safe_metadata, version_from_module,
};
use reqwest::{Client, Response};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    path::Path,
    time::Duration,
};
use zip::{ZipArchive, result::ZipError};

const RELEASE_API: &str = "https://api.github.com/repos/JKWTCN/z7ii-extensions/releases/latest";
const DOWNLOAD_ROOT: &str = "https://github.com/JKWTCN/z7ii-extensions/releases/download";
const PACKAGE_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: usize,
}

pub struct Release {
    pub version: Version,
    asset: ReleaseAsset,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    version: String,
    asset_name: String,
    size: usize,
}

pub fn client() -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("ztools/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|error| format!("无法初始化 GitHub 连接：{error}"))
}

pub async fn latest_release(client: &Client) -> Result<Release, String> {
    let release = client
        .get(RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(Response::error_for_status)
        .map_err(|error| format!("查询 GitHub 发布失败：{error}"))?;
    let release: ReleaseResponse = release
        .json()
        .await
        .map_err(|_| "无法读取 GitHub 发布信息。")?;
    let version = release
        .tag_name
        .strip_prefix('v')
        .and_then(|tag| Version::parse(tag).ok())
        .filter(|version| version.pre.is_empty())
        .ok_or("GitHub 发布版本格式无效。")?;
    let archive = format!("z7ii-extensions-{}-latest.zip", release.tag_name);
    let expected_url = format!("{DOWNLOAD_ROOT}/{}/{archive}", release.tag_name);
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == archive && asset.browser_download_url == expected_url)
        .ok_or("当前 GitHub 发布没有标准卡载包。")?;
    if asset.size == 0 || asset.size > PACKAGE_LIMIT {
        return Err("标准卡载包大小不符合要求。".into());
    }
    Ok(Release { version, asset })
}

impl Release {
    pub fn info(&self) -> ReleaseInfo {
        ReleaseInfo {
            version: format!("v{}", self.version),
            asset_name: self.asset.name.clone(),
            size: self.asset.size,
        }
    }

    pub async fn download(&self, client: &Client) -> Result<Vec<u8>, String> {
        let expected = self
            .asset
            .digest
            .as_deref()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .ok_or("GitHub 未提供发布包的 SHA-256，无法核对下载内容。")?;
        let mut response = client
            .get(&self.asset.browser_download_url)
            .send()
            .await
            .and_then(Response::error_for_status)
            .map_err(|error| format!("下载卡载包失败：{error}"))?;
        let mut bytes = Vec::with_capacity(self.asset.size);
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| format!("读取下载数据失败：{error}"))?
        {
            if bytes.len() + chunk.len() > self.asset.size {
                return Err("下载内容超过发布包声明的大小。".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.len() != self.asset.size || !sha256_matches(&bytes, expected) {
            return Err("发布包大小或 SHA-256 校验不一致。".into());
        }
        Ok(bytes)
    }
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256_matches(data: &[u8], expected: &str) -> bool {
    hex(&Sha256::digest(data)).eq_ignore_ascii_case(expected)
}

fn archive_file(
    archive: &mut ZipArchive<Cursor<Vec<u8>>>,
    name: &str,
    limit: u64,
) -> Result<Option<Vec<u8>>, String> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(format!("无法读取压缩包内的 {name}：{error}")),
    };
    if !file.is_file() || file.size() == 0 || file.size() > limit {
        return Err(format!("发布包内的 {name} 大小不符合要求。"));
    }
    let mut bytes = Vec::with_capacity(file.size() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("解压 {name} 失败：{error}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("解压后 {name} 超过大小限制。"));
    }
    Ok(Some(bytes))
}

pub struct ModulePackage {
    pub version: Version,
    pub files: [Vec<u8>; MODULE_FILES.len()],
}

impl ModulePackage {
    pub fn fingerprint(&self) -> String {
        let mut digest = Sha256::new();
        digest.update(self.version.to_string());
        for file in &self.files {
            digest.update(Sha256::digest(file));
        }
        hex(&digest.finalize())
    }
}

pub fn module_payload(data: Vec<u8>, version: &Version) -> Result<ModulePackage, String> {
    zip_package(data, Some(version))
}

pub fn local_module_payload(path: &Path) -> Result<ModulePackage, String> {
    let metadata = safe_metadata(path)
        .map_err(|error| format!("无法读取模块包：{error}"))?
        .ok_or("找不到选中的模块包。")?;
    if metadata.is_dir() {
        return read_package(None, |name, limit| {
            read_file(&path.join(name), limit).map_err(|error| format!("读取 {name} 失败：{error}"))
        });
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        return Err("请选择模块 ZIP 或包含四个 BIN 的文件夹。".into());
    }
    let data = read_file(path, PACKAGE_LIMIT as u64)
        .map_err(|error| format!("读取模块 ZIP 失败：{error}"))?
        .ok_or("找不到选中的模块 ZIP。")?;
    zip_package(data, None)
}

fn zip_package(data: Vec<u8>, version: Option<&Version>) -> Result<ModulePackage, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(data)).map_err(|error| format!("无法读取模块 ZIP：{error}"))?;
    let mut prefix = None;
    for name in archive.file_names() {
        let name = name.map_err(|error| format!("无法读取模块 ZIP 文件名：{error}"))?;
        let folder = match name.split_once('/') {
            None if name == MODULE_FILES[0] => String::new(),
            Some((folder, file))
                if file == MODULE_FILES[0]
                    && !matches!(folder, "" | "." | "..")
                    && !folder.contains('\\') =>
            {
                format!("{folder}/")
            }
            _ => continue,
        };
        if prefix.replace(folder).is_some() {
            return Err("模块 ZIP 包含多套模块，请选择单个模块包。".into());
        }
    }
    let prefix = prefix.ok_or("模块 ZIP 内缺少 Z72MAIN.BIN。")?;
    read_package(version, |name, limit| {
        archive_file(&mut archive, &format!("{prefix}{name}"), limit)
    })
}

fn validate_module(name: &str, data: &[u8]) -> Result<(), String> {
    const HEADER_SIZE: usize = 64;
    const TARGET_Z7II_170: u32 = 0x01700072;
    let magic = if matches!(name, "Z72MAIN.BIN" | "Z72APP.BIN") {
        b"Z72M"
    } else {
        b"Z72S"
    };
    let field = |offset| u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap());
    if data.len() < HEADER_SIZE
        || !data.starts_with(magic)
        || field(4) != 1
        || field(8) != TARGET_Z7II_170
        || field(12) as usize != data.len()
    {
        return Err(format!("{name} 的卡载模块格式无效。"));
    }
    let mut checksum = crc32fast::Hasher::new();
    checksum.update(&data[..32]);
    checksum.update(&[0; 4]);
    checksum.update(&data[36..]);
    if checksum.finalize() != field(32) {
        return Err(format!("{name} 的模块 CRC 校验未通过。"));
    }
    Ok(())
}

fn read_package(
    expected_version: Option<&Version>,
    mut read: impl FnMut(&str, u64) -> Result<Option<Vec<u8>>, String>,
) -> Result<ModulePackage, String> {
    let version_file = read("VERSION", 256)?;
    let sums_file = read("SHA256SUMS", 64 * 1024)?;
    let declared_version = version_file
        .as_deref()
        .map(|data| {
            std::str::from_utf8(data)
                .ok()
                .and_then(|text| text.trim().strip_prefix('v'))
                .and_then(|text| Version::parse(text).ok())
                .ok_or("模块包 VERSION 格式无效。")
        })
        .transpose()?;
    if let Some(version) = expected_version {
        if declared_version.as_ref() != Some(version) {
            return Err("模块包 VERSION 与 GitHub 版本不符。".into());
        }
        if sums_file.is_none() {
            return Err("GitHub 模块包缺少 SHA256SUMS。".into());
        }
    }
    let sums = sums_file
        .as_deref()
        .map(std::str::from_utf8)
        .transpose()
        .map_err(|_| "模块包的 SHA256SUMS 格式无效。")?;
    let mut files = [const { Vec::new() }; MODULE_FILES.len()];
    for (index, name) in MODULE_FILES.into_iter().enumerate() {
        let data = read(name, MODULE_LIMIT)?.ok_or_else(|| format!("模块包缺少 {name}。"))?;
        validate_module(name, &data)?;
        if let Some(sums) = sums {
            let expected = sums
                .lines()
                .filter_map(|line| line.split_once("  "))
                .find_map(|(digest, filename)| (filename == name).then_some(digest))
                .ok_or_else(|| format!("SHA256SUMS 缺少 {name} 校验值。"))?;
            if !sha256_matches(&data, expected) {
                return Err(format!("{name} 的 SHA-256 校验未通过。"));
            }
        }
        files[index] = data;
    }
    let embedded_version = version_from_module(&files[0]);
    if let (Some(declared), Some(embedded)) = (&declared_version, &embedded_version) {
        if declared != embedded {
            return Err("模块包主模块的内置版本与 VERSION 不符。".into());
        }
    }
    let version = declared_version
        .or(embedded_version)
        .ok_or("无法识别本地模块包版本。")?;
    Ok(ModulePackage { version, files })
}
