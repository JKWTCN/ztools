use reqwest::{Client, Response};
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub digest: Option<String>,
    pub size: usize,
}

impl Release {
    pub fn version(&self) -> Result<Version, String> {
        self.tag_name
            .strip_prefix('v')
            .and_then(|tag| Version::parse(tag).ok())
            .filter(|version| version.pre.is_empty())
            .ok_or_else(|| "GitHub 发布版本格式无效。".into())
    }
}

pub fn client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .user_agent(concat!("ztools/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|error| format!("无法初始化 GitHub 连接：{error}"))
}

pub async fn latest(client: &Client, repo: &str) -> Result<Release, String> {
    client
        .get(format!(
            "https://api.github.com/repos/JKWTCN/{repo}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .and_then(Response::error_for_status)
        .map_err(|error| format!("查询 GitHub 发布失败：{error}"))?
        .json()
        .await
        .map_err(|_| "无法读取 GitHub 发布信息。".into())
}
