//! Independent apps use an authorized USB cable only. The phone's hotspot can
//! provide internet at the same time, but is never used as an ADB transport.
pub mod icons;
pub mod tools;
pub mod viewer;

use serde::Serialize;
use std::{
    collections::BTreeMap, fs, os::unix::fs::PermissionsExt, path::Path, process::Stdio,
    sync::Mutex, time::Duration,
};
use tauri::{AppHandle, State};
use tokio::{
    process::{Child, Command},
    time::timeout,
};

#[derive(Clone, Serialize)]
pub struct Phone {
    serial: String,
    model: String,
    transport: String,
    status: String,
}

impl Phone {
    fn authorized(&self, serial: &str, transport: &str) -> bool {
        self.status == "device" && self.serial == serial && self.transport == transport
    }
}
#[derive(Default)]
struct Session {
    grant: Option<u64>,
    phone: Option<Phone>,
    apps: BTreeMap<String, String>,
    windows: BTreeMap<String, Window>,
    tabs: BTreeMap<String, viewer::Tab>,
    external_audio: Option<String>,
    error: Option<String>,
}
struct Window {
    child: Child,
    // Keep the transport adapter available throughout scrcpy's lifetime.
    _adapter: tempfile::TempDir,
}

#[derive(Default)]
pub struct Desktop(Mutex<Session>);

impl Desktop {
    fn grant(&self) -> Result<u64, String> {
        self.0
            .lock()
            .unwrap()
            .grant
            .ok_or_else(|| "Start a new USB session first.".into())
    }

    pub fn close(&self) {
        // Every child is configured with kill_on_drop, including on app exit.
        *self.0.lock().unwrap() = Session::default();
    }
}

// Opt in before even enumerating phones: starting adb can bring up Android's
// trust prompt. The generation also invalidates in-flight scans on exit.
#[tauri::command]
pub fn independent_begin(state: State<'_, Desktop>) -> Result<(), String> {
    let mut s = state.0.lock().unwrap();
    if s.grant.is_some() {
        return Err("A USB session is already open.".into());
    }
    s.grant = Some(rand::random());
    Ok(())
}

fn tool(dir: &Path, name: &str) -> Command {
    let mut cmd = Command::new(dir.join(name));
    cmd.current_dir(dir)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .env("ADB", dir.join("adb"))
        .env("SCRCPY_SERVER_PATH", dir.join("scrcpy-server"))
        .env_remove("ANDROID_SERIAL")
        .env_remove("ADB_SERVER_SOCKET")
        .env_remove("ANDROID_ADB_SERVER_ADDRESS")
        .env_remove("ANDROID_ADB_SERVER_PORT")
        .env("ADB_MDNS_AUTO_CONNECT", "0");
    cmd
}

fn private_dir() -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix("pocketpane-usb-")
        .permissions(fs::Permissions::from_mode(0o700))
        // macOS Unix socket paths are limited to 103 bytes.
        .tempdir_in("/tmp")
}

fn scrcpy_for_phone(dir: &Path, phone: &Phone) -> Result<(Command, tempfile::TempDir), String> {
    let error = "Could not prepare the USB transport adapter.";
    let adapter = private_dir().map_err(|_| error)?;
    let executable = adapter.path().join("adb");
    fs::write(&executable, include_bytes!("independent/adb-transport.sh")).map_err(|_| error)?;
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).map_err(|_| error)?;
    let mut cmd = tool(dir, "scrcpy");
    cmd.env("ADB", executable)
        .env("POCKETPANE_ADB", dir.join("adb"))
        .env("POCKETPANE_SERIAL", &phone.serial)
        .env("POCKETPANE_TRANSPORT", &phone.transport);
    Ok((cmd, adapter))
}

async fn run(mut cmd: Command) -> Result<String, String> {
    let child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Could not start the local ADB or scrcpy tool.")?;
    let output = timeout(Duration::from_secs(25), child.wait_with_output())
        .await
        .map_err(|_| "Phone did not respond. Unlock it and check the USB data cable.")?
        .map_err(|_| "Could not read the tool response.")?;
    if !output.status.success() {
        return Err(
            "Phone unavailable. Check the USB cable and approve this Mac on the phone.".into(),
        );
    }
    Ok(format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    ))
}

// Only trust a positive USB indication from ADB. Some macOS USB backends
// omit the usb: field, so also accept the serial selected by adb -d.
fn usb_phones(text: &str, usb_serial: Option<&str>) -> Vec<Phone> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            let status = fields.next()?;
            if !matches!(status, "device" | "offline" | "unauthorized")
                || serial.starts_with('-')
                || serial.starts_with("emulator-")
                || serial.contains(':')
                || serial.contains("_adb-tls-")
                || serial.len() > 256
            {
                return None;
            }
            let mut usb = usb_serial == Some(serial);
            let mut model = "Android";
            let mut transport = None;
            for field in fields {
                if field
                    .strip_prefix("usb:")
                    .is_some_and(|path| !path.is_empty())
                {
                    usb = true;
                }
                if let Some(label) = field.strip_prefix("model:") {
                    model = label;
                }
                if let Some(id) = field.strip_prefix("transport_id:") {
                    transport = Some(id);
                }
            }
            let transport = transport?;
            if !usb || transport.parse::<u64>().is_err() {
                return None;
            }
            Some(Phone {
                serial: serial.into(),
                model: model.replace('_', " "),
                transport: transport.into(),
                status: status.into(),
            })
        })
        .collect()
}

async fn devices(dir: &Path) -> Result<Vec<Phone>, String> {
    let mut adb = tool(dir, "adb");
    adb.args(["devices", "-l"]);
    let listing = run(adb).await?;
    let mut phones = usb_phones(&listing, None);
    if phones.is_empty() && listing.contains("transport_id:") {
        let mut usb = tool(dir, "adb");
        usb.args(["-d", "get-serialno"]);
        if let Ok(serial) = run(usb).await {
            phones = usb_phones(&listing, serial.lines().next().map(str::trim));
        }
    }
    Ok(phones)
}

#[tauri::command]
pub async fn independent_devices(
    app: AppHandle,
    state: State<'_, Desktop>,
) -> Result<Vec<Phone>, String> {
    let grant = state.grant()?;
    let connected = devices(&tools::installed(&app)?).await?;
    let mut session = state.0.lock().unwrap();
    session.check(grant)?;
    session.reconcile(&connected);
    Ok(connected)
}

impl Session {
    fn has_audio(&self) -> bool {
        self.external_audio.is_some() || self.tabs.values().any(|tab| tab.audio)
    }
    fn can_open(&self, id: &str) -> Result<(), String> {
        if self.windows.contains_key(id) || self.tabs.contains_key(id) {
            return Err("This app already has a window or tab.".into());
        }
        if self.windows.len() + self.tabs.len() >= 3 {
            return Err("Close an app first. Up to three displays can be requested.".into());
        }
        Ok(())
    }
    fn check(&self, grant: u64) -> Result<(), String> {
        if self.grant == Some(grant) {
            Ok(())
        } else {
            Err("USB session ended.".into())
        }
    }

    fn reconcile(&mut self, devices: &[Phone]) {
        if self.phone.as_ref().is_some_and(|p| {
            !devices
                .iter()
                .any(|d| d.authorized(&p.serial, &p.transport))
        }) {
            // A new cable connection gets a new transport ID, even on the same handset.
            *self = Self::default();
        }
    }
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
    let grant = state.grant()?;
    let dir = tools::installed(&app)?;
    let phone = devices(&dir)
        .await?
        .into_iter()
        .find(|p| p.authorized(&serial, &transport))
        .ok_or("That connection is no longer authorized. Refresh devices and select it again.")?;
    state.0.lock().unwrap().check(grant)?;
    let (mut scrcpy, _adapter) = scrcpy_for_phone(&dir, &phone)?;
    scrcpy.arg(format!("--serial={serial}")).arg("--list-apps");
    let apps = parse_apps(&run(scrcpy).await?);
    if apps.is_empty() {
        return Err("No launchable apps returned. Unlock the phone and retry.".into());
    }
    state.0.lock().unwrap().check(grant)?;
    if !devices(&dir)
        .await?
        .iter()
        .any(|p| p.authorized(&serial, &transport))
    {
        return Err(
            "USB disconnected while loading apps. Reconnect and select your phone again.".into(),
        );
    }
    let mut session = state.0.lock().unwrap();
    session.check(grant)?;
    if !session.windows.is_empty() || !session.tabs.is_empty() {
        return Err("Close the independent app windows before refreshing.".into());
    }
    session.phone = Some(phone);
    session.apps = apps.clone();
    Ok(apps)
}

fn launch_args(phone: &Phone, id: &str, label: &str, audio: bool) -> Vec<String> {
    let mut args = vec![
        format!("--serial={}", phone.serial),
        "--new-display=900x1600/320".into(),
        format!("--start-app={id}"),
        "--no-clipboard-autosync".into(),
        "--no-power-on".into(),
        "--no-vd-system-decorations".into(),
        "--max-fps=30".into(),
        "--window-height=700".into(),
        format!("--window-title=PocketPane · {label}"),
    ];
    // Playback capture (Android 13+) sends app audio to the Mac and, without
    // --audio-dup, mutes that playback on the phone. Apps may opt out of capture.
    args.push(if audio {
        "--audio-source=playback".into()
    } else {
        "--no-audio".into()
    });
    args
}

#[tauri::command]
pub async fn independent_launch(
    app: AppHandle,
    state: State<'_, Desktop>,
    id: String,
    transport: String,
    audio: bool,
) -> Result<(), String> {
    let grant = state.grant()?;
    let dir = tools::installed(&app)?;
    let online = devices(&dir).await?;
    let mut s = state.0.lock().unwrap();
    s.check(grant)?;
    s.reconcile(&online);
    let phone = s
        .phone
        .as_ref()
        .filter(|p| p.transport == transport)
        .ok_or("The phone disconnected. Select the device again.")?;
    let label = s
        .apps
        .get(&id)
        .ok_or("Choose an app from this phone’s list.")?;
    s.can_open(&id)?;
    let audio = audio && !s.has_audio();
    let (mut cmd, adapter) = scrcpy_for_phone(&dir, phone)?;
    let child = cmd
        .args(launch_args(phone, &id, label, audio))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not open scrcpy.")?;
    if audio {
        s.external_audio = Some(id.clone());
    }
    s.windows.insert(
        id,
        Window {
            child,
            _adapter: adapter,
        },
    );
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
    s.windows.retain(|_, window| match window.child.try_wait() {
        Ok(None) => true,
        Ok(Some(status)) if status.success() => false,
        _ => {
            failed = true;
            false
        }
    });
    if s.external_audio
        .as_ref()
        .is_some_and(|id| !s.windows.contains_key(id))
    {
        s.external_audio = None;
    }
    if failed {
        s.error = Some("The app window ended unexpectedly. Check the phone connection or try a single app. Some devices and apps restrict secondary displays.".into());
    }
    WindowStatus {
        open: s.windows.keys().chain(s.tabs.keys()).cloned().collect(),
        error: s.error.take(),
    }
}

#[tauri::command]
pub fn independent_close(state: State<'_, Desktop>, id: Option<String>) {
    if let Some(id) = id {
        let mut s = state.0.lock().unwrap();
        s.windows.remove(&id);
        s.tabs.remove(&id);
        if s.external_audio.as_ref() == Some(&id) {
            s.external_audio = None;
        }
    } else {
        state.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn scrcpy_adapter_scopes_listing_and_device_commands() {
        let dir = private_dir().unwrap();
        let adb = dir.path().join("adb");
        fs::write(&adb, r#"#!/bin/sh
case "$*" in
    'start-server') exit 0 ;;
    'devices -l') printf 'List of devices attached\nphone device usb:1 transport_id:9\nphone device usb:2 transport_id:12\nphone device usb:3 transport_id:120\nother device transport_id:12\n' ;;
    '-t 12 get-serialno') printf '%s\n' "${TEST_SERIAL-phone}" ;;
    '-t 12 push server.jar /data/local/tmp/server.jar'|'-t 12 shell getprop ro.build.version.sdk'|'-t 12 reverse --remove localabstract:scrcpy_01'|'-t 12 forward --remove tcp:1234') printf '%s\n' "$*" ;;
    *) exit 20 ;;
esac
"#).unwrap();
        fs::set_permissions(&adb, fs::Permissions::from_mode(0o700)).unwrap();
        let phone = Phone {
            serial: "phone".into(),
            transport: "12".into(),
            model: "Test".into(),
            status: "device".into(),
        };
        let (scrcpy, _adapter) = scrcpy_for_phone(dir.path(), &phone).unwrap();
        let env = scrcpy
            .as_std()
            .get_envs()
            .filter_map(|(k, v)| v.map(|v| (k.to_owned(), v.to_owned())))
            .collect::<BTreeMap<_, _>>();
        let call = |args: &[&str], actual_serial: Option<&str>| {
            let mut cmd = Command::new(&env[std::ffi::OsStr::new("ADB")]);
            cmd.env_clear().envs(&env).args(args);
            if let Some(serial) = actual_serial {
                cmd.env("TEST_SERIAL", serial);
            }
            cmd.output()
        };
        let listing = call(&["devices", "-l"], None).await.unwrap();
        assert!(listing.status.success());
        assert_eq!(
            String::from_utf8_lossy(&listing.stdout),
            "List of devices attached\nphone device usb:2 transport_id:12\n"
        );
        for args in [
            ["push", "server.jar", "/data/local/tmp/server.jar"],
            ["shell", "getprop", "ro.build.version.sdk"],
            ["reverse", "--remove", "localabstract:scrcpy_01"],
            ["forward", "--remove", "tcp:1234"],
        ] {
            let output = call(&[&["-s", "phone"][..], &args].concat(), None)
                .await
                .unwrap();
            assert!(output.status.success());
            assert_eq!(
                String::from_utf8_lossy(&output.stdout).trim(),
                format!("-t 12 {}", args.join(" "))
            );
        }
        for (args, serial) in [
            (&["-s", "other", "shell"][..], None),
            (
                &["-s", "phone", "shell", "getprop", "ro.build.version.sdk"][..],
                Some("other"),
            ),
            (&["-d", "shell"][..], None),
            (&["-s", "phone", "tcpip", "5555"][..], None),
        ] {
            let output = call(args, serial).await.unwrap();
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
        }
    }
    #[test]
    fn consent_expires_on_exit_or_transport_change() {
        let desktop = Desktop::default();
        assert!(desktop.grant().is_err());
        desktop.0.lock().unwrap().grant = Some(11);
        let old = desktop.grant().unwrap();
        desktop.close();
        assert!(desktop.grant().is_err());
        let mut s = desktop.0.lock().unwrap();
        s.grant = Some(12);
        assert!(s.check(old).is_err());
        s.phone = usb_phones("R58 device usb:1-1 transport_id:1", None).pop();
        s.reconcile(&[]);
        assert!(s.check(12).is_err());
    }
    #[test]
    fn independent_session_shares_the_three_app_limit() {
        let mut s = Session::default();
        let (input, _) = tokio::sync::mpsc::channel(1);
        let (close, _) = tokio::sync::oneshot::channel();
        s.tabs.insert(
            "com.first".into(),
            viewer::Tab::test_tab(true, close, input),
        );
        assert!(s.has_audio());
        assert!(s.can_open("com.first").is_err());
        for id in ["com.second", "com.third"] {
            assert!(s.can_open(id).is_ok());
            let (input, _) = tokio::sync::mpsc::channel(1);
            let (close, _) = tokio::sync::oneshot::channel();
            s.tabs
                .insert(id.into(), viewer::Tab::test_tab(false, close, input));
        }
        assert!(s.can_open("com.fourth").is_err());
    }
    #[test]
    fn requires_authorized_usb_transport() {
        let result = usb_phones("List of devices attached\nabc unauthorized usb:1-1 transport_id:1\nother offline usb:1-2 transport_id:2\nadb-a14._adb-tls-connect._tcp device transport_id:3\n192.168.1.5:5555 device transport_id:4\nemulator-5554 device transport_id:5\nR58 device usb:337600000X product:a14 model:SM_A146B transport_id:6\n", None);
        assert_eq!(result.len(), 3);
        assert!(!result[0].authorized("abc", "1"));
        assert!(!result[1].authorized("other", "2"));
        assert!(result[2].authorized("R58", "6"));
        assert_eq!(result[2].model, "SM A146B");
    }
    #[test]
    fn mac_usb_fallback_and_cable_reconnect() {
        let listing = "R58 device model:SM_A146B transport_id:1\nunknown device transport_id:2";
        assert!(usb_phones(listing, None).is_empty());
        let usb = usb_phones(listing, Some("R58"));
        assert_eq!(usb.len(), 1);
        let mut session = Session {
            phone: Some(usb[0].clone()),
            ..Default::default()
        };
        session.apps.insert("com.example".into(), "Example".into());
        session.reconcile(&usb);
        assert!(session.phone.is_some());
        session.reconcile(&usb_phones("R58 device usb:1-1 transport_id:3", None));
        assert!(session.phone.is_none() && session.apps.is_empty());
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
        let phone = &usb_phones("abc device usb:1-1 transport_id:1", None)[0];
        let args = launch_args(phone, "com.whatsapp", "WhatsApp", true);
        assert!(
            args.contains(&"--audio-source=playback".into())
                && !args.iter().any(|a| a == "--audio-dup" || a == "--no-audio")
        );
        assert!(
            launch_args(phone, "com.whatsapp", "WhatsApp", false).contains(&"--no-audio".into())
        );
        assert!(args.contains(&"--start-app=com.whatsapp".into()));
        assert!(args.iter().any(|arg| arg.starts_with("--new-display=")));
        assert!(!args.iter().any(|arg| arg == "--keyboard=disabled"));
        assert!(!args
            .iter()
            .any(|arg| arg.contains("force-stop") || arg.contains("--no-vd-destroy-content")));
    }
}
