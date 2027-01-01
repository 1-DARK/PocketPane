use super::{devices, package_id, run, tool, tools, Desktop};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{collections::BTreeMap, io::Write};
use tauri::{AppHandle, State};

const HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/launcher-icons.jar"));
const PNG_PREFIX: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x60\0\0\0\x60";

fn parse(output: &str, apps: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut icons = BTreeMap::new();
    for line in output.lines() {
        let Some((id, encoded)) = line.strip_prefix("ICON ").and_then(|s| s.split_once(' ')) else {
            continue;
        };
        if apps.contains_key(id)
            && encoded.len() <= 65536
            && STANDARD
                .decode(encoded)
                .is_ok_and(|bytes| bytes.starts_with(PNG_PREFIX))
        {
            icons.insert(id.to_owned(), encoded.to_owned());
        }
    }
    icons
}

#[tauri::command]
pub async fn independent_icons(
    app: AppHandle,
    state: State<'_, Desktop>,
    transport: String,
) -> Result<BTreeMap<String, String>, String> {
    let grant = state.grant()?;
    let dir = tools::installed(&app)?;
    let online = devices(&dir).await?;
    let apps = {
        let session = state.0.lock().unwrap();
        session.check(grant)?;
        let phone = session.phone.as_ref().ok_or("No active phone")?;
        if phone.transport != transport
            || !online
                .iter()
                .any(|d| d.authorized(&phone.serial, &transport))
        {
            return Err("USB connection changed".into());
        }
        session.apps.clone()
    };
    // Only validated package names from this USB session enter the shell command.
    // No webview-provided labels, serials or package arguments are interpolated.
    let ids = apps
        .keys()
        .filter(|id| package_id(id))
        .take(512)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" ");
    if ids.is_empty() || ids.len() > 60000 {
        return Err("Unexpected app catalog".into());
    }
    let mut jar = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    jar.write_all(HELPER).map_err(|e| e.to_string())?;
    let path = format!(
        "/data/local/tmp/pocketpane-icons-{:016x}.jar",
        rand::random::<u64>()
    );
    let mut push = tool(&dir, "adb");
    push.args(["-t", &transport, "push"])
        .arg(jar.path())
        .arg(&path);
    run(push).await?;
    if state.grant() != Ok(grant) {
        let mut cleanup = tool(&dir, "adb");
        cleanup.args(["-t", &transport, "shell", "rm", "-f", &path]);
        let _ = run(cleanup).await;
        return Err("USB session ended.".into());
    }
    // ADB's transport ID prevents an unplug/replug from targeting another phone.
    // Android 14+ requires read-only dex files. Remove the helper on shell exit.
    let mut read = tool(&dir, "adb");
    read.args(["-t", &transport, "shell", "-T"]).arg(format!(
        "trap 'rm -f {path}' EXIT; chmod 400 {path} && CLASSPATH={path} app_process / dev.pocketpane.usb.LauncherIcons {ids}"
    ));
    let output = run(read).await?;
    state.0.lock().unwrap().check(grant)?;
    Ok(parse(&output, &apps))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_icons_to_the_current_catalog_and_expected_dimensions() {
        let apps = BTreeMap::from([
            ("com.example".into(), "Example".into()),
            ("com.bad".into(), "Bad".into()),
        ]);
        let encoded = STANDARD.encode(PNG_PREFIX);
        let output = format!("noise\nICON com.example {encoded}\r\nICON com.other {encoded}\nICON com.bad Zm9v\nICON com.bad !\n");
        assert_eq!(
            parse(&output, &apps),
            BTreeMap::from([("com.example".into(), encoded)])
        );
        assert!(HELPER.starts_with(b"PK"));
    }
}
