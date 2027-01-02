//! Optional, user-installed Apple Silicon tools. No PATH lookup, shell or automatic download.
use crate::pairing::fingerprint;
use std::{
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, Manager};

const DIRECTORY: &str = "scrcpy-macos-aarch64-v5.2";
const URL: &str =
    "https://github.com/Genymobile/scrcpy/releases/download/v5.2/scrcpy-macos-aarch64-v5.2.tar.gz";
const DIGEST: &str = "d17e8898825532316eb8b15fb1cd2a2c23059d621b1d5ff5918469c7b2ecf454";
const MAX_BYTES: usize = 16 * 1024 * 1024;
// Hash the installed files from the pinned archive, not a local manifest.
const ADB_DIGEST: &str = "4b33aa705f7c9ac99b8bf10fa145f92569ba23289cabeab5ab4b03b63ccfc1ba";
const FILES: [(&str, &str); 3] = [
    ("adb", ADB_DIGEST),
    (
        "scrcpy",
        "93905a5daf1f66a895fedc89bebf206a2a9d0accdd91dec5e1dd9072939806a8",
    ),
    (
        "scrcpy-server",
        "24c077cb675b72adfa759e9d46a561585201a999fba172e196de85c71aae7e56",
    ),
];

fn verified(dir: &Path) -> bool {
    if dir.is_symlink() {
        return false;
    }
    FILES
        .iter()
        .all(|(name, expected)| verified_file(&dir.join(name), expected))
}

fn verified_file(path: &Path, expected: &str) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 24 * 1024 * 1024)
        && fs::read(path).is_ok_and(|bytes| fingerprint(&bytes) == expected)
}

#[cfg(target_os = "macos")]
pub(super) fn is_pinned_adb(path: &Path) -> bool {
    verified_file(path, ADB_DIGEST)
}

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|p| p.join("tools"))
        .map_err(|_| "Application Support is unavailable.".into())
}

pub(super) fn installed(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = root(app)?.join(DIRECTORY);
    if verified(&dir) {
        Ok(dir)
    } else {
        Err("USB tools missing or modified. Remove the old tools folder in Application Support and reinstall the verified tools.".into())
    }
}

#[tauri::command]
pub async fn independent_setup(app: AppHandle, install: bool) -> Result<bool, String> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("Independent Mode currently requires an Apple Silicon Mac.".into());
    }
    if root(&app)?
        .join(DIRECTORY)
        .try_exists()
        .map_err(|_| "Cannot check USB tools.")?
    {
        installed(&app)?;
        return Ok(true);
    }
    if !install {
        return Ok(false);
    }
    let root = root(&app)?;
    let network = "Could not download scrcpy from GitHub. Check your connection and retry.";
    let mut response = reqwest::Client::builder()
        .https_only(true)
        .timeout(Duration::from_secs(100))
        .build()
        .map_err(|_| network)?
        .get(URL)
        .send()
        .await
        .map_err(|_| network)?
        .error_for_status()
        .map_err(|_| network)?;
    let mut archive = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| network)? {
        if archive.len() + chunk.len() > MAX_BYTES {
            return Err("Unexpected tools download size.".into());
        }
        archive.extend_from_slice(&chunk);
    }
    tokio::task::spawn_blocking(move || unpack(&root, &archive))
        .await
        .map_err(|_| "Tool installation interrupted.")??;
    Ok(true)
}

fn unpack(root: &Path, bytes: &[u8]) -> Result<(), String> {
    if fingerprint(bytes) != DIGEST {
        return Err("scrcpy checksum mismatch. Nothing was installed.".into());
    }
    let error = "Could not install scrcpy in Application Support.";
    fs::create_dir_all(root).map_err(|_| error)?;
    let temp = tempfile::tempdir_in(root).map_err(|_| error)?;
    let decoder = flate2::read::GzDecoder::new(Cursor::new(bytes));
    tar::Archive::new(decoder)
        .unpack(temp.path())
        .map_err(|_| error)?;
    let dir = temp.path().join(DIRECTORY);
    if !verified(&dir) {
        return Err("Incomplete scrcpy archive.".into());
    }
    fs::rename(dir, root.join(DIRECTORY)).map_err(|_| error.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_unverified_tools() {
        let root = tempfile::tempdir().unwrap();
        assert!(unpack(root.path(), b"not the pinned archive").is_err());
        assert!(!root.path().join(DIRECTORY).exists());
    }
    #[tokio::test]
    #[ignore = "requires the official scrcpy archive"]
    async fn verify_official_tools() {
        let bytes = fs::read(std::env::var_os("SCRCPY_ARCHIVE").unwrap()).unwrap();
        let root = tempfile::tempdir().unwrap();
        unpack(root.path(), &bytes).unwrap();
        let dir = root.path().join(DIRECTORY);
        let output = std::process::Command::new(dir.join("scrcpy"))
            .arg("--help")
            .output()
            .unwrap();
        let help = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success()
                && help.contains("--new-display")
                && help.contains("--start-app")
        );
        assert!(std::process::Command::new(dir.join("adb"))
            .arg("version")
            .status()
            .unwrap()
            .success());
        assert!(verified(&dir));
        #[cfg(target_os = "macos")]
        {
            // A real pinned ADB process connects to a private Unix socket without a phone.
            let endpoint = super::super::private_dir().unwrap();
            let path = endpoint.path().join("test");
            let listener = tokio::net::UnixListener::bind(&path).unwrap();
            let server = format!("localfilesystem:{}", path.display());
            let _child = super::super::tool(&dir, "adb")
                .args(["-L", &server, "server-status"])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let (stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            assert!(super::super::viewer::pinned_adb_peer(
                stream.peer_cred().unwrap()
            ));
        }
        fs::write(dir.join("scrcpy-server"), b"modified").unwrap();
        assert!(!verified(&dir));
    }
}
