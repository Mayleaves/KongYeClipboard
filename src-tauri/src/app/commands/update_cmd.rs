use crate::error::{AppError, AppResult};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::time::Duration;

const RELEASES: &str = "https://github.com/Mayleaves/KongYeClipboard/releases/download/";

fn is_installer(url: &str) -> bool {
    let Some((tag, file)) = url.strip_prefix(RELEASES).and_then(|s| s.split_once('/')) else {
        return false;
    };
    !tag.is_empty()
        && tag.starts_with('v')
        && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        && !file.contains(['/', '\\', '?', '#'])
        && file.to_ascii_lowercase().ends_with("-setup.exe")
}

fn verify_digest(bytes: &[u8], digest: &str) -> AppResult<()> {
    let actual = format!("sha256:{:x}", Sha256::digest(bytes));
    if !actual.eq_ignore_ascii_case(digest) {
        return Err(AppError::Validation("安装包校验失败，请重新检查更新".into()));
    }
    Ok(())
}

#[tauri::command]
pub async fn download_and_install_update(url: String, digest: String) -> AppResult<()> {
    if !is_installer(&url) {
        return Err(AppError::Validation("无效的空叶剪切板安装包地址".into()));
    }

    let network_error = |err: reqwest::Error| AppError::Network(err.to_string());
    let response = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(network_error)?
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(network_error)?;
    let bytes = response.bytes().await.map_err(network_error)?;
    verify_digest(&bytes, &digest)?;

    let installer = std::env::temp_dir().join(format!(
        "{}_{}_Update_Installer.exe",
        crate::APP_DISPLAY_NAME,
        uuid::Uuid::new_v4()
    ));
    let mut file = std::fs::File::create_new(&installer)?;
    let written = file.write_all(&bytes);
    drop(file);
    if let Err(err) = written.and_then(|_| std::process::Command::new(&installer).spawn()) {
        let _ = std::fs::remove_file(installer);
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accept_releases_from_our_repository() {
        let url = format!("{RELEASES}v1.10.0/%E7%A9%BA%E5%8F%B6_1.10.0_x64-setup.exe");
        assert!(is_installer(&url));
        assert!(!is_installer(&url.replace("Mayleaves", "another-owner")));
        assert!(!is_installer(&url.replace("-setup.exe", ".zip")));
        assert!(!is_installer(&format!("{RELEASES}../x-setup.exe")));
        assert!(!is_installer(&format!("{RELEASES}v1.10.0/../x-setup.exe")));
    }

    #[test]
    fn reject_missing_or_mismatched_release_digest() {
        let digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(verify_digest(b"abc", digest).is_ok());
        assert!(verify_digest(b"abc", "").is_err());
        assert!(verify_digest(b"changed", digest).is_err());
    }
}
