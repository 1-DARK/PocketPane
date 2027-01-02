//! Embedded viewer for the pinned scrcpy 5.2 server, over an authorized USB transport.
use super::{devices, package_id, private_dir, run, tool, tools, Desktop};
use serde::Deserialize;
use std::{
    io,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, State,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    sync::{mpsc, oneshot},
    time::timeout,
};

const STARTUP: Duration = Duration::from_secs(15);
const UNVERIFIED_PEER: &str = "Unverified USB tunnel peer";
const MAX_PACKET: usize = 2 * 1024 * 1024;
const SESSION: u64 = 1 << 63;
const CONFIG: u64 = 1 << 62;
const KEY: u64 = 1 << 61;
type Stream = Channel<InvokeResponseBody>;

pub(super) struct Tab {
    pub audio: bool,
    _close: oneshot::Sender<()>,
    input: mpsc::Sender<Vec<u8>>,
    last_refresh: Option<Instant>,
}

impl Tab {
    fn request_refresh(&mut self, now: Instant) -> Result<(), String> {
        if self
            .last_refresh
            .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(1500))
        {
            return Ok(());
        }
        // scrcpy 5.2 RESET_VIDEO requests a fresh configuration and keyframe.
        self.input
            .try_send(vec![17])
            .map_err(|_| "USB tab input unavailable")?;
        self.last_refresh = Some(now);
        Ok(())
    }
}

#[cfg(test)]
impl Tab {
    pub(super) fn test_tab(
        audio: bool,
        _close: oneshot::Sender<()>,
        input: mpsc::Sender<Vec<u8>>,
    ) -> Self {
        Self {
            audio,
            _close,
            input,
            last_refresh: None,
        }
    }
}

#[tauri::command]
pub async fn independent_embed(
    app: AppHandle,
    state: State<'_, Desktop>,
    id: String,
    transport: String,
    audio: bool,
    stream: Stream,
    audio_stream: Stream,
) -> Result<(), String> {
    let grant = state.grant()?;
    let dir = tools::installed(&app)?;
    let online = devices(&dir).await?;
    let mut session = state.0.lock().unwrap();
    session.check(grant)?;
    session.reconcile(&online);
    if !session
        .phone
        .as_ref()
        .is_some_and(|p| p.transport == transport)
        || !package_id(&id)
        || !session.apps.contains_key(&id)
    {
        return Err("Choose an app from the authorized USB phone.".into());
    }
    session.can_open(&id)?;
    // One phone-wide playback stream, not one copy of the same sound per tab.
    let audio = audio && !session.has_audio();
    let (close, mut closed) = oneshot::channel();
    let (input, commands) = mpsc::channel(64);
    session.tabs.insert(
        id.clone(),
        Tab {
            audio,
            _close: close,
            input,
            last_refresh: None,
        },
    );
    tauri::async_runtime::spawn(async move {
        let suffix = format!("{:08x}", rand::random::<u32>() & 0x7fff_ffff);
        let socket = format!("localabstract:scrcpy_{suffix}");
        let remote = format!("/data/local/tmp/pocketpane-view-{suffix}.jar");
        let result = tokio::select! {
            _ = &mut closed => None,
            result = serve(&dir, &transport, &suffix, &socket, &remote, &id, audio, &stream, &audio_stream, commands) => Some(result),
        };
        if let Some(result) = result {
            let kind = if result.as_ref().err().is_some_and(|e| e == UNVERIFIED_PEER) {
                7
            } else {
                5
            };
            let _ = stream.send(vec![kind].into());
        }
        let mut reverse = tool(&dir, "adb");
        reverse.args(["-t", &transport, "reverse", "--remove", &socket]);
        let _ = timeout(Duration::from_secs(3), run(reverse)).await;
        let mut rm = tool(&dir, "adb");
        rm.args(["-t", &transport, "shell", "rm", "-f", &remote]);
        let _ = timeout(Duration::from_secs(3), run(rm)).await;
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn serve(
    dir: &Path,
    transport: &str,
    suffix: &str,
    socket: &str,
    remote: &str,
    id: &str,
    audio: bool,
    stream: &Stream,
    audio_stream: &Stream,
    mut commands: mpsc::Receiver<Vec<u8>>,
) -> Result<(), String> {
    let endpoint = private_dir().map_err(|e| e.to_string())?;
    let path = endpoint.path().join("stream");
    let listener = UnixListener::bind(&path).map_err(|e| e.to_string())?;
    let target = format!("localfilesystem:{}", path.display());
    let mut adb = tool(dir, "adb");
    adb.args(["-t", transport, "reverse", "--no-rebind", socket, &target]);
    run(adb).await?;
    let mut adb = tool(dir, "adb");
    adb.args(["-t", transport, "push"])
        .arg(dir.join("scrcpy-server"))
        .arg(remote);
    run(adb).await?;
    let mut adb = tool(dir, "adb");
    // Only a numeric transport and a generated hexadecimal suffix enter shell arguments.
    // Use the platform encoder defaults. On the tested Samsung, forcing a display
    // IME policy during startup also caused its media encoder process to abort.
    let mut server = adb.args(["-t", transport, "shell", "-T"])
        .arg(format!("trap 'rm -f {remote}' EXIT; chmod 400 {remote} && CLASSPATH={remote} app_process / com.genymobile.scrcpy.Server 5.2 scid={suffix} log_level=warn cleanup=false new_display=720x1280/280 power_on=false clipboard_autosync=false send_device_meta=false send_dummy_byte=false audio={audio} audio_codec=raw audio_source=playback"))
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let (video, sound, mut control) = tokio::select! {
        result = timeout(STARTUP, accept_streams(&listener, audio, pinned_adb_peer)) => result.map_err(|_| "Timed out starting Android display")?.map_err(|e| e.to_string())?,
        _ = server.wait() => return Err("Android display server stopped".into()),
    };
    drop(listener);
    drop(endpoint);
    let mut start = vec![16, id.len() as u8];
    start.extend(id.as_bytes());
    control.write_all(&start).await.map_err(|e| e.to_string())?;
    let input = async {
        while let Some(packet) = commands.recv().await {
            control.write_all(&packet).await?;
        }
        Ok(())
    };
    let output = async {
        if let Some(sound) = sound {
            // A large video frame must not block ordered delivery of PCM packets.
            if audio_packets(sound, audio_stream).await.is_err() {
                let _ = audio_stream.send(vec![6].into());
            }
        }
        std::future::pending::<()>().await;
    };
    tokio::select! {
        result = video_packets(video, stream) => result.map_err(|e| e.to_string()),
        result = input => result.map_err(|e: io::Error| e.to_string()),
        _ = output => Ok(()),
        _ = server.wait() => Err("Android display server stopped".into()),
    }
}

// Only accept streams from the verified ADB daemon, using kernel peer credentials.
// All three connections must come from the same process before any control is sent.
async fn accept_streams(
    listener: &UnixListener,
    audio: bool,
    verify: impl Fn(tokio::net::unix::UCred) -> bool,
) -> io::Result<(UnixStream, Option<UnixStream>, UnixStream)> {
    let denied = || io::Error::new(io::ErrorKind::PermissionDenied, UNVERIFIED_PEER);
    let (video, _) = listener.accept().await?;
    let peer = video.peer_cred()?;
    if peer.pid().is_none() || !verify(peer) {
        return Err(denied());
    }
    let sound = if audio {
        let (sound, _) = listener.accept().await?;
        if sound.peer_cred()? != peer {
            return Err(denied());
        }
        Some(sound)
    } else {
        None
    };
    let (control, _) = listener.accept().await?;
    if control.peer_cred()? != peer {
        return Err(denied());
    }
    Ok((video, sound, control))
}

#[cfg(target_os = "macos")]
pub(super) fn pinned_adb_peer(peer: tokio::net::unix::UCred) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Some(pid) = peer.pid().filter(|pid| *pid > 0) else {
        return false;
    };
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: geteuid has no arguments; proc_pidpath receives a writable buffer of the supplied size.
    let size = unsafe {
        if peer.uid() != libc::geteuid() {
            return false;
        }
        libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32)
    };
    let Ok(path) = std::ffi::CStr::from_bytes_until_nul(&path) else {
        return false;
    };
    size > 0 && tools::is_pinned_adb(Path::new(std::ffi::OsStr::from_bytes(path.to_bytes())))
}

#[cfg(not(target_os = "macos"))]
fn pinned_adb_peer(_: tokio::net::unix::UCred) -> bool {
    false
}

async fn packet<T: AsyncReadExt + Unpin>(
    socket: &mut T,
    header: &[u8; 12],
    kind: u8,
    stream: &Stream,
) -> io::Result<()> {
    let len = u32::from_be_bytes(header[8..12].try_into().unwrap()) as usize;
    if len == 0 || len > MAX_PACKET {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; 9 + len];
    data[0] = kind;
    data[1..9].copy_from_slice(&header[..8]);
    socket.read_exact(&mut data[9..]).await?;
    stream.send(data.into()).map_err(io::Error::other)
}

async fn video_packets(mut socket: UnixStream, stream: &Stream) -> io::Result<()> {
    if socket.read_u32().await? != u32::from_be_bytes(*b"h264") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    loop {
        let mut header = [0; 12];
        socket.read_exact(&mut header).await?;
        let flags = u64::from_be_bytes(header[..8].try_into().unwrap());
        if flags & SESSION != 0 {
            let mut data = vec![0];
            data.extend(&header[4..12]);
            stream.send(data.into()).map_err(io::Error::other)?;
        } else {
            let kind = if flags & CONFIG != 0 {
                1
            } else if flags & KEY != 0 {
                2
            } else {
                3
            };
            packet(&mut socket, &header, kind, stream).await?;
        }
    }
}

async fn audio_packets(mut socket: UnixStream, stream: &Stream) -> io::Result<()> {
    if socket.read_u32().await? != u32::from_be_bytes(*b"\0raw") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    loop {
        let mut header = [0; 12];
        socket.read_exact(&mut header).await?;
        packet(&mut socket, &header, 4, stream).await?;
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Input {
    Text {
        text: String,
    },
    Key {
        code: u32,
    },
    Touch {
        action: u8,
        x: u16,
        y: u16,
        width: u16,
        height: u16,
    },
    Scroll {
        x: u16,
        y: u16,
        width: u16,
        height: u16,
        vertical: i16,
        horizontal: i16,
    },
}

impl Input {
    fn packet(self) -> Option<Vec<u8>> {
        match self {
            Input::Text { text }
                if !text.is_empty() && text.len() <= 300 && !text.chars().any(char::is_control) =>
            {
                let mut bytes = vec![1];
                bytes.extend((text.len() as u32).to_be_bytes());
                bytes.extend(text.as_bytes());
                Some(bytes)
            }
            Input::Key { code } if matches!(code, 4 | 19..=22 | 61 | 66 | 67 | 112 | 122 | 123) => {
                let mut bytes = Vec::with_capacity(28);
                for action in 0..=1 {
                    bytes.extend([0, action]);
                    bytes.extend(code.to_be_bytes());
                    bytes.extend([0; 8]);
                }
                Some(bytes)
            }
            Input::Touch {
                action,
                x,
                y,
                width,
                height,
            } if action <= 2 && x < width && y < height && width <= 4096 && height <= 4096 => {
                let mut bytes = vec![2, action];
                bytes.extend((-2_i64).to_be_bytes()); // virtual finger (not physical mouse)
                bytes.extend(u32::from(x).to_be_bytes());
                bytes.extend(u32::from(y).to_be_bytes());
                bytes.extend(width.to_be_bytes());
                bytes.extend(height.to_be_bytes());
                bytes.extend(if action == 1 { 0u16 } else { u16::MAX }.to_be_bytes());
                bytes.extend([0; 8]);
                Some(bytes)
            }
            Input::Scroll {
                x,
                y,
                width,
                height,
                vertical,
                horizontal,
            } if x < width && y < height && width <= 4096 && height <= 4096 => {
                let mut bytes = vec![3];
                bytes.extend(u32::from(x).to_be_bytes());
                bytes.extend(u32::from(y).to_be_bytes());
                bytes.extend(width.to_be_bytes());
                bytes.extend(height.to_be_bytes());
                bytes.extend(horizontal.to_be_bytes());
                bytes.extend(vertical.to_be_bytes());
                bytes.extend([0; 4]);
                Some(bytes)
            }
            _ => None,
        }
    }
}

#[tauri::command]
pub fn independent_tab_input(
    state: State<'_, Desktop>,
    id: String,
    input: Input,
) -> Result<(), String> {
    let session = state.0.lock().unwrap();
    let tab = session.tabs.get(&id).ok_or("This tab is closed")?;
    let packet = input.packet().ok_or("Unsupported input")?;
    tab.input
        .try_send(packet)
        .map_err(|_| "USB tab input unavailable".into())
}

#[tauri::command]
pub fn independent_tab_resync(state: State<'_, Desktop>, id: String) -> Result<(), String> {
    let mut session = state.0.lock().unwrap();
    let tab = session.tabs.get_mut(&id).ok_or("This tab is closed")?;
    tab.request_refresh(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn private_tunnel_rejects_non_adb_peers() {
        use std::os::unix::fs::PermissionsExt;
        let dir = private_dir().unwrap();
        assert_eq!(
            dir.path().metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        let path = dir.path().join("stream");
        let listener = UnixListener::bind(&path).unwrap();
        let _client = UnixStream::connect(&path).await.unwrap();
        let Err(error) = accept_streams(&listener, false, pinned_adb_peer).await else {
            panic!("non-ADB peer was accepted");
        };
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn tunnel_checks_every_stream_before_returning_control() {
        use tokio::process::Command;
        let dir = private_dir().unwrap();
        let path = dir.path().join("stream");
        let listener = UnixListener::bind(&path).unwrap();
        let pid = std::process::id() as i32;
        let _video = UnixStream::connect(&path).await.unwrap();
        let _audio = UnixStream::connect(&path).await.unwrap();
        let _control = UnixStream::connect(&path).await.unwrap();
        assert!(
            accept_streams(&listener, true, |peer| peer.pid() == Some(pid))
                .await
                .is_ok()
        );

        let _video = UnixStream::connect(&path).await.unwrap();
        let _audio = UnixStream::connect(&path).await.unwrap();
        let _other_process = Command::new("/usr/bin/nc")
            .arg("-U")
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let Err(error) = timeout(
            STARTUP,
            accept_streams(&listener, true, |peer| peer.pid() == Some(pid)),
        )
        .await
        .unwrap() else {
            panic!("control stream from a different process was accepted");
        };
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    }
    #[test]
    fn resync_is_rate_limited() {
        let (close, _) = oneshot::channel();
        let (input, mut rx) = mpsc::channel(2);
        let mut tab = Tab::test_tab(false, close, input);
        let now = Instant::now();
        tab.request_refresh(now).unwrap();
        tab.request_refresh(now + Duration::from_millis(900))
            .unwrap();
        tab.request_refresh(now + Duration::from_millis(1500))
            .unwrap();
        assert_eq!(rx.try_recv().unwrap(), vec![17]);
        assert_eq!(rx.try_recv().unwrap(), vec![17]);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn control_packets_are_bounded_and_use_virtual_finger() {
        let data = Input::Touch {
            action: 0,
            x: 42,
            y: 100,
            width: 720,
            height: 1280,
        }
        .packet()
        .unwrap();
        assert_eq!(data.len(), 32);
        assert_eq!(&data[2..10], &(-2_i64).to_be_bytes());
        assert!(Input::Touch {
            action: 3,
            x: 0,
            y: 0,
            width: 720,
            height: 1280
        }
        .packet()
        .is_none());
        assert_eq!(Input::Key { code: 66 }.packet().unwrap().len(), 28);
        assert!(Input::Key { code: 26 }.packet().is_none());
        assert!(Input::Text {
            text: "x".repeat(301)
        }
        .packet()
        .is_none());
    }
}
