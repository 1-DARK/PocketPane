//! A separate, explicitly authorized Android Debug Bridge workflow. Never use
//! PocketPane's QR identity as ADB permission or fall back to the main display.
pub mod tools;

use serde::Serialize;
use std::{
    collections::BTreeMap, net::SocketAddrV4, path::Path, process::Stdio, sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, State};
use tokio::{
    io::AsyncWriteExt,
    process::{Child, Command},
    time::timeout,
};

#[derive(Clone, Serialize)]
pub struct Phone {
    serial: String,
    model: String,
    transport: String,
}
#[derive(Default)]
struct Session {
    phone: Option<Phone>,
    apps: BTreeMap<String, String>,
    windows: BTreeMap<String, Child>,
    error: Option<String>,
}
#[derive(Default)]
pub struct Desktop(Mutex<Session>);

impl Desktop {
    pub fn close(&self) {
        // Every child is configured with kill_on_drop, including on app exit.
        *self.0.lock().unwrap() = Session::default();
    }
}

fn endpoint(value: &str) -> Result<String, String> {
    value
        .trim()
        .parse::<SocketAddrV4>()
        .ok()
        .filter(|s| s.ip().is_private() && s.port() != 0)
        .map(|s| s.to_string())
        .ok_or_else(|| {
            "Enter the phone’s private IPv4 address and port, e.g. 192.168.1.10:37801.".into()
        })
}

fn tool(dir: &Path, name: &str) -> Command {
    let mut cmd = Command::new(dir.join(name));
    cmd.current_dir(dir)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .env("ADB", dir.join("adb"))
        .env("SCRCPY_SERVER_PATH", dir.join("scrcpy-server"))
        .env_remove("ANDROID_SERIAL")
        .env_remove("ADB_SERVER_SOCKET");
    cmd
}

async fn run(mut cmd: Command, code: Option<&str>) -> Result<String, String> {
    if code.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Could not start the local ADB or scrcpy tool.")?;
    if let Some(code) = code {
        // Don't expose the pairing code in process arguments, logs or preferences.
        let mut input = child.stdin.take().ok_or("Pairing input unavailable.")?;
        input
            .write_all(format!("{code}\n").as_bytes())
            .await
            .map_err(|_| "Could not submit the pairing code.")?;
    }
    let output = timeout(Duration::from_secs(25), child.wait_with_output())
        .await
        .map_err(|_| "Phone did not respond. Check Wireless debugging and the current port.")?
        .map_err(|_| "Could not read the tool response.")?;
    if !output.status.success() {
        return Err("Phone unavailable. Check authorization, port and connection.".into());
    }
    Ok(format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

#[tauri::command]
pub async fn independent_connect(
    app: AppHandle,
    address: String,
    code: Option<String>,
) -> Result<(), String> {
    let address = endpoint(&address)?;
    let mut adb = tool(&tools::installed(&app)?, "adb");
    if let Some(code) = code {
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Enter the six digits on the phone.".into());
        }
        adb.args(["pair", &address]);
        let failure = "Pairing failed. Open Pair device with pairing code again and use its temporary port and code.";
        let result = run(adb, Some(&code)).await.map_err(|_| failure)?;
        if !result.contains("Successfully paired") {
            return Err(failure.into());
        }
    } else {
        adb.args(["connect", &address]);
        let result = run(adb, None).await?;
        if !result.lines().any(|line| {
            line.starts_with("connected to ") || line.starts_with("already connected to ")
        }) {
            return Err(
                "Use IP address & port on the main Wireless debugging page, not the pairing port."
                    .into(),
            );
        }
    }
    Ok(())
}

fn phones(text: &str) -> Vec<Phone> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            if fields.next()? != "device" || serial.starts_with('-') || serial.len() > 256 {
                return None;
            }
            let mut model = "Android";
            let mut transport = None;
            for field in fields {
                if let Some(label) = field.strip_prefix("model:") {
                    model = label;
                }
                if let Some(id) = field.strip_prefix("transport_id:") {
                    transport = Some(id);
                }
            }
            Some(Phone {
                serial: serial.into(),
                model: model.replace('_', " "),
                transport: transport?.into(),
            })
        })
        .collect()
}

async fn devices(dir: &Path) -> Result<Vec<Phone>, String> {
    let mut adb = tool(dir, "adb");
    adb.args(["devices", "-l"]);
    Ok(phones(&run(adb, None).await?))
}

#[tauri::command]
pub async fn independent_devices(app: AppHandle) -> Result<Vec<Phone>, String> {
    devices(&tools::installed(&app)?).await
}

fn package_id(id: &str) -> bool {
    id.len() <= 255
        && id.contains('.')
        && id.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

// scrcpy --list-apps uses '*' for system and '-' for third-party apps. Labels
// of 30+ characters put the package name on a separate, indented line.
fn parse_apps(text: &str) -> BTreeMap<String, String> {
    let mut apps = BTreeMap::new();
    let mut pending = None;
    for line in text
        .lines()
        .skip_while(|line| !line.contains("List of apps:"))
        .skip(1)
    {
        let trimmed = line.trim();
        let (label, id) = if let Some(row) = trimmed
            .strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix("- "))
        {
            pending = None;
            match row.rsplit_once(char::is_whitespace) {
                Some((label, id)) if package_id(id) => (label.trim(), id),
                _ => {
                    pending = Some(row);
                    continue;
                }
            }
        } else if let Some(label) = pending.take() {
            (label, trimmed)
        } else {
            continue;
        };
        if package_id(id) && !label.is_empty() && !label.chars().any(char::is_control) {
            apps.insert(id.to_string(), label.chars().take(96).collect());
        }
    }
    apps
}

#[tauri::command]
pub async fn independent_apps(
    app: AppHandle,
    state: State<'_, Desktop>,
    serial: String,
    transport: String,
) -> Result<BTreeMap<String, String>, String> {
    let dir = tools::installed(&app)?;
    let phone = devices(&dir)
        .await?
        .into_iter()
        .find(|p| p.serial == serial && p.transport == transport)
        .ok_or("That connection is no longer authorized. Refresh devices and select it again.")?;
    let mut scrcpy = tool(&dir, "scrcpy");
    scrcpy.arg(format!("--serial={serial}")).arg("--list-apps");
    let apps = parse_apps(&run(scrcpy, None).await?);
    if apps.is_empty() {
        return Err("No launchable apps returned. Unlock the phone and retry.".into());
    }
    let mut session = state.0.lock().unwrap();
    if !session.windows.is_empty() {
        return Err("Close the independent app windows before refreshing.".into());
    }
    session.phone = Some(phone);
    session.apps = apps.clone();
    Ok(apps)
}

fn launch_args(phone: &Phone, id: &str, label: &str) -> Vec<String> {
    vec![
        format!("--serial={}", phone.serial),
        "--new-display=900x1600/320".into(),
        format!("--start-app={id}"),
        "--no-audio".into(),
        "--no-clipboard-autosync".into(),
        "--no-power-on".into(),
        "--no-vd-system-decorations".into(),
        "--max-fps=30".into(),
        "--window-height=700".into(),
        format!("--window-title=PocketPane · {label}"),
    ]
}

#[tauri::command]
pub async fn independent_launch(
    app: AppHandle,
    state: State<'_, Desktop>,
    id: String,
    transport: String,
) -> Result<(), String> {
    let dir = tools::installed(&app)?;
    let online = devices(&dir).await?;
    let mut s = state.0.lock().unwrap();
    let phone = s
        .phone
        .as_ref()
        .filter(|p| {
            p.transport == transport
                && online
                    .iter()
                    .any(|d| d.serial == p.serial && d.transport == transport)
        })
        .ok_or("The phone disconnected. Select the device again.")?;
    let label = s
        .apps
        .get(&id)
        .ok_or("Choose an app from this phone’s list.")?;
    if s.windows.contains_key(&id) {
        return Err("This app already has a window.".into());
    }
    if s.windows.len() >= 3 {
        return Err("Close a window first. Up to three displays can be requested.".into());
    }
    let window = tool(&dir, "scrcpy")
        .args(launch_args(phone, &id, label))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not open scrcpy.")?;
    s.windows.insert(id, window);
    Ok(())
}

#[derive(Serialize)]
pub struct WindowStatus {
    open: Vec<String>,
    error: Option<String>,
}

#[tauri::command]
pub fn independent_windows(state: State<'_, Desktop>) -> WindowStatus {
    let mut s = state.0.lock().unwrap();
    let mut failed = false;
    s.windows.retain(|_, child| match child.try_wait() {
        Ok(None) => true,
        Ok(Some(status)) if status.success() => false,
        _ => {
            failed = true;
            false
        }
    });
    if failed {
        s.error = Some("The app window ended unexpectedly. Check the phone connection or try a single app. Some devices and apps restrict secondary displays.".into());
    }
    WindowStatus {
        open: s.windows.keys().cloned().collect(),
        error: s.error.take(),
    }
}

#[tauri::command]
pub fn independent_close(state: State<'_, Desktop>, id: Option<String>) {
    if let Some(id) = id {
        state.0.lock().unwrap().windows.remove(&id);
    } else {
        state.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_private_endpoints_and_authorized_transports() {
        assert!(endpoint("192.168.1.8:45021").is_ok());
        for invalid in [
            "127.0.0.1:5555",
            "10.0.0.1:0",
            "8.8.8.8:49222",
            "10.0.0.1:1;pwd",
            "--help",
        ] {
            assert!(endpoint(invalid).is_err());
        }
        let result = phones("List of devices attached\nabc unauthorized transport_id:1\nother offline transport_id:2\nadb-a14._adb-tls-connect._tcp device product:a14 model:SM_A146B transport_id:3\n");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].model, "SM A146B");
    }
    #[test]
    fn parses_scrcpy_app_rows_and_never_forces_or_mirrors() {
        let apps = parse_apps("[server] INFO: List of apps:\n * Play Store                     com.android.vending\n - WhatsApp                       com.whatsapp\n - Another app with a very long label\n                                  example.longapp\n - Invalid                        +com.other\n");
        assert_eq!(apps.len(), 3);
        assert_eq!(apps["com.whatsapp"], "WhatsApp");
        assert_eq!(
            apps["example.longapp"],
            "Another app with a very long label"
        );
        let phone = &phones("abc device transport_id:1")[0];
        let args = launch_args(phone, "com.whatsapp", "WhatsApp");
        assert!(args.contains(&"--start-app=com.whatsapp".into()));
        assert!(args.iter().any(|arg| arg.starts_with("--new-display=")));
        assert!(!args
            .iter()
            .any(|arg| arg.contains("force-stop") || arg.contains("--no-vd-destroy-content")));
    }
}
