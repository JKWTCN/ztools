use crate::module_card::{MODULE_FILES, MODULE_LIMIT, version_from_module};
use reqwest::{Client, Response};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    time::Duration,
};
use zip::ZipArchive;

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

fn sha256_matches(data: &[u8], expected: &str) -> bool {
    let actual: String = Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    actual.eq_ignore_ascii_case(expected)
}

fn archive_file(
    archive: &mut ZipArchive<Cursor<Vec<u8>>>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, String> {
    let file = archive
        .by_name(name)
        .map_err(|_| format!("发布包缺少 {name}。"))?;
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
    Ok(bytes)
}

pub fn module_payload(
    data: Vec<u8>,
    version: &Version,
) -> Result<[Vec<u8>; MODULE_FILES.len()], String> {
    let mut archive =
        ZipArchive::new(Cursor::new(data)).map_err(|error| format!("无法读取发布包：{error}"))?;
    let version_file = archive_file(&mut archive, "VERSION", 256)?;
    if std::str::from_utf8(&version_file).map(str::trim) != Ok(format!("v{version}").as_str()) {
        return Err("发布包 VERSION 与 GitHub 版本不符。".into());
    }
    let sums = archive_file(&mut archive, "SHA256SUMS", 64 * 1024)?;
    let sums = std::str::from_utf8(&sums).map_err(|_| "发布包的 SHA256SUMS 格式无效。")?;
    let mut files = [const { Vec::new() }; MODULE_FILES.len()];
    for (index, name) in MODULE_FILES.into_iter().enumerate() {
        let expected = sums
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find_map(|(digest, filename)| (filename == name).then_some(digest))
            .ok_or_else(|| format!("SHA256SUMS 缺少 {name} 校验值。"))?;
        files[index] = archive_file(&mut archive, name, MODULE_LIMIT)?;
        if !sha256_matches(&files[index], expected) {
            return Err(format!("{name} 的 SHA-256 校验未通过。"));
        }
    }
    if version_from_module(&files[0])
        .as_ref()
        .is_some_and(|embedded| embedded != version)
    {
        return Err("发布包主模块的内置版本与 VERSION 不符。".into());
    }
    Ok(files)
}
