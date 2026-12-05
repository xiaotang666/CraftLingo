use std::path::Path;
use std::time::Duration;

use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Base64 编码的 minisign 公钥（与 tauri.conf.json 中 updater.pubkey 一致）。
const PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU1MDA0ODIxNjdDNzEyMjcKUldRbkVzZG5JVWdBVlFrT3AraHJKa0VKYlRVNm81YkhORWl1RzFadk9vdStlaUNPL1ExZ0kxR3oK";

#[derive(Clone, Serialize)]
struct UpdateDownloadProgress {
    url: String,
    downloaded: u64,
    total: u64,
}

/// 按顺序尝试多个下载地址，验签通过后静默安装并退出。
#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    version: String,
    signature: String,
    urls: Vec<String>,
) -> Result<String, String> {
    if urls.is_empty() {
        return Err("没有可用的更新下载地址".to_string());
    }

    let client = reqwest::Client::builder()
        .user_agent("CraftLingo-Updater")
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(1200))
        .build()
        .map_err(|err| format!("创建下载客户端失败: {err}"))?;

    let mut errors: Vec<String> = Vec::new();
    for url in &urls {
        match download(&client, &app, url).await {
            Ok(bytes) => {
                if let Err(err) = verify_signature(&bytes, &signature) {
                    errors.push(format!("{url}: 签名校验失败 ({err})"));
                    continue;
                }
                let safe_version: String = version
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                    .collect();
                let installer = std::env::temp_dir()
                    .join(format!("CraftLingo_{safe_version}_x64-setup.exe"));
                std::fs::write(&installer, &bytes)
                    .map_err(|err| format!("写入临时安装包失败: {err}"))?;
                launch_installer(&installer)?;
                return Ok(url.clone());
            }
            Err(err) => errors.push(format!("{url}: {err}")),
        }
    }

    Err(format!("所有更新源均下载失败：{}", errors.join("；")))
}

async fn download(
    client: &reqwest::Client,
    app: &AppHandle,
    url: &str,
) -> Result<Vec<u8>, String> {
    let mut response = client.get(url).send().await.map_err(|err| err.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }

    let total = response.content_length().unwrap_or(0);
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;
    let mut bytes: Vec<u8> = Vec::with_capacity(total as usize);
    let _ = app.emit(
        "update-download-progress",
        UpdateDownloadProgress {
            url: url.to_string(),
            downloaded: 0,
            total,
        },
    );

    while let Some(chunk) = response.chunk().await.map_err(|err| err.to_string())? {
        bytes.extend_from_slice(&chunk);
        downloaded += chunk.len() as u64;
        if downloaded - last_emit >= 256 * 1024 {
            last_emit = downloaded;
            let _ = app.emit(
                "update-download-progress",
                UpdateDownloadProgress {
                    url: url.to_string(),
                    downloaded,
                    total,
                },
            );
        }
    }

    let _ = app.emit(
        "update-download-progress",
        UpdateDownloadProgress {
            url: url.to_string(),
            downloaded,
            total,
        },
    );
    Ok(bytes)
}

fn verify_signature(data: &[u8], signature_b64: &str) -> Result<(), String> {
    let engine = base64::engine::general_purpose::STANDARD;
    let pub_text = String::from_utf8(engine.decode(PUBKEY_B64).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let sig_text = String::from_utf8(
        engine
            .decode(signature_b64)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let public_key = minisign_verify::PublicKey::decode(&pub_text).map_err(|e| e.to_string())?;
    let signature =
        minisign_verify::Signature::decode(&sig_text).map_err(|e| e.to_string())?;
    public_key
        .verify(data, &signature, true)
        .map_err(|e| e.to_string())
}

fn launch_installer(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(path)
            .args(["/S", "/UPDATE", "/R"])
            .spawn()
            .map_err(|err| format!("启动安装程序失败: {err}"))?;
        std::process::exit(0);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("当前平台不支持应用内更新".to_string())
    }
}
