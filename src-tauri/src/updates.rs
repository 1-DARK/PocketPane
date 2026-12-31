use crate::hotspot::Connection;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

fn release_url(version: &str) -> String {
    format!(
        "https://github.com/1-DARK/PocketPane/releases/download/v{version}/PocketPane.app.tar.gz"
    )
}

async fn latest(app: &AppHandle) -> Result<Option<Update>, String> {
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Updater unavailable. Open the installed PocketPane app.")?;
    let update = updater
        .check()
        .await
        .map_err(|_| "Could not check GitHub for updates. Try again later.")?;
    if let Some(item) = &update {
        if item.download_url.as_str() != release_url(&item.version) {
            return Err("Unexpected PocketPane release location.".into());
        }
    }
    Ok(update)
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    Ok(latest(&app).await?.map(|item| item.version))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    version: String,
    state: tauri::State<'_, Connection>,
) -> Result<(), String> {
    if !std::env::current_exe()
        .is_ok_and(|p| p.ends_with("PocketPane.app/Contents/MacOS/pocketpane"))
    {
        return Err(
            "Install updates from the PocketPane.app bundle, not a development build.".into(),
        );
    }
    // Never accept a package URL or signature from the webview. Recheck the
    // release the user approved, and let Tauri verify its signed version.
    let mut update = latest(&app)
        .await?
        .filter(|item| item.version == version)
        .ok_or("The offered version changed. Check for updates again.")?;
    update.timeout = Some(Duration::from_secs(120));
    state.begin_update()?;
    if update.download_and_install(|_, _| {}, || {}).await.is_err() {
        state.end_update();
        return Err("Could not download, verify or install the update. Check your network and that PocketPane is in Applications.".into());
    }
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "runs during npm run package:release with freshly built artifacts"]
    fn verify_packaged_release() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use minisign_verify::{PublicKey, Signature};
        use std::{fs, path::PathBuf};
        let dir = PathBuf::from(std::env::var_os("POCKETPANE_RELEASE_DIR").unwrap());
        let manifest = fs::read(dir.join("latest.json")).unwrap();
        let release: tauri_plugin_updater::RemoteRelease =
            serde_json::from_slice(&manifest).unwrap();
        let target = "darwin-aarch64";
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(release.version.to_string(), version);
        assert_eq!(
            release.download_url(target).unwrap().as_str(),
            release_url(version)
        );
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let decode = |data: &str| String::from_utf8(STANDARD.decode(data).unwrap()).unwrap();
        let key = PublicKey::decode(&decode(
            config["plugins"]["updater"]["pubkey"].as_str().unwrap(),
        ))
        .unwrap();
        let signature = Signature::decode(&decode(release.signature(target).unwrap())).unwrap();
        let bytes = fs::read(dir.join("PocketPane.app.tar.gz")).unwrap();
        key.verify(&bytes, &signature, false).unwrap();
        assert!(signature
            .trusted_comment()
            .split('\t')
            .any(|part| part == format!("version:{version}")));
        let feed: serde_json::Value = serde_json::from_slice(&manifest).unwrap();
        let apk = fs::read(dir.join("PocketPane.apk")).unwrap();
        assert_eq!(feed["android"]["sha256"], crate::pairing::fingerprint(&apk));
        assert!(feed["android"]["versionCode"].as_u64().unwrap() > 3);
    }

    #[test]
    fn feed_and_package_match_the_release_contract() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(updater["requireSignedVersion"], true);
        assert_eq!(
            updater["endpoints"][0],
            "https://github.com/1-DARK/PocketPane/releases/latest/download/latest.json"
        );
        assert_eq!(config["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(
            release_url("1.2.3"),
            "https://github.com/1-DARK/PocketPane/releases/download/v1.2.3/PocketPane.app.tar.gz"
        );
        let connection = Connection::default();
        connection.begin_update().unwrap();
        assert!(connection.begin_update().is_err());
        connection.end_update();
        connection.begin_update().unwrap();
    }
}
