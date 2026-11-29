//! 새 버전 확인. 자동 업데이트(서명 키·업데이트 서버)는 1.0 뒤 — 지금은 GitHub 최신 릴리스를 보고
//! 더 새 버전이 있으면 화면에 알리고, 누르면 릴리스 페이지를 연다.
use oauth2::reqwest;
use serde::{Deserialize, Serialize};

const LATEST: &str = "https://api.github.com/repos/jihyoung0103/HaruMaeil/releases/latest";

#[derive(Serialize)]
pub struct Release {
    /// 앞의 v를 뗀 버전 (v0.9.0 → 0.9.0)
    pub version: String,
    pub url: String,
}

#[derive(Deserialize)]
struct GRelease {
    tag_name: String,
    html_url: String,
}

/// 최신 정식 릴리스. 아직 하나도 없으면 None (GitHub이 404)
#[tauri::command]
pub async fn latest_release() -> Result<Option<Release>, String> {
    // GitHub API는 User-Agent가 없으면 거절한다
    let client = reqwest::Client::builder()
        .user_agent("HaruMaeil-update-check")
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !res.status().is_success() {
        return Err(format!("GitHub 응답 {}", res.status()));
    }
    let text = res.text().await.map_err(|e| e.to_string())?;
    let r: GRelease = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(Some(Release {
        version: r.tag_name.trim_start_matches('v').to_string(),
        url: r.html_url,
    }))
}
