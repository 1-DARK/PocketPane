use crate::controls;
use crate::pairing::{self, Devices, Invitation};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::{rngs::OsRng, RngCore};
use serde::Serialize;
use std::{
    collections::HashMap,
    io,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpListener,
    sync::{oneshot, Mutex as AsyncMutex},
    task::{JoinHandle, JoinSet},
    time::{sleep, timeout},
};

const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
const HANDSHAKE: Duration = Duration::from_secs(8);
type Shared = Arc<Mutex<Session>>;
#[derive(Default)]
pub struct Connection {
    session: Shared,
    listener: AsyncMutex<Option<Listening>>,
}

struct Listening {
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

impl Listening {
    async fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let _ = (&mut self.task).await;
    }
}

#[derive(Default)]
struct Session {
    pin: String,
    devices: Devices,
    invite: Option<Invitation>,
    online: HashMap<String, oneshot::Sender<()>>,
    active: Option<String>,
    message: Option<String>,
    discovery_warning: bool,
    frame_id: u32,
    frame: Option<String>,
    controls: controls::Bridge,
    updating: bool,
}

impl Connection {
    pub fn begin_update(&self) -> Result<(), String> {
        let mut session = self.session.lock().unwrap();
        if session.updating || session.active.is_some() || session.invite.is_some() {
            return Err("End pairing or mirroring before updating.".into());
        }
        session.updating = true;
        Ok(())
    }

    pub fn end_update(&self) {
        self.session.lock().unwrap().updating = false;
    }

    pub async fn stop_listening(&self) {
        let mut listening = self.listener.lock().await;
        if let Some(running) = listening.as_mut() {
            running.stop().await;
            *listening = None;
        }
    }
}

impl Session {
    fn expire(&mut self) {
        if self
            .invite
            .as_ref()
            .is_some_and(|i| i.expires <= Instant::now())
        {
            self.invite = None;
            self.message = Some("Pairing expired. Generate a new QR code.".into());
        }
    }
    fn disconnect(&mut self, id: &str) {
        // Dropping the sender cancels the socket task, including pending approval.
        self.online.remove(id);
        if self.active.as_deref() == Some(id) {
            self.active = None;
            self.frame = None;
            self.controls.clear();
        }
    }
}

#[tauri::command]
pub async fn enable_mirroring(state: tauri::State<'_, Connection>) -> Result<(), String> {
    let mut listening = state.listener.lock().await;
    if let Some(running) = listening.as_mut() {
        if running.stop.is_some() {
            return Ok(());
        }
        // A previous disable request may have been cancelled while awaiting shutdown.
        running.stop().await;
        *listening = None;
    }
    let (tls, pin, devices) = tokio::task::spawn_blocking(pairing::identity)
        .await
        .map_err(|_| "Keychain unavailable.")??;
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, pairing::PORT))
        .await
        .map_err(|_| "Could not listen on port 47851. Close other PocketPane windows and retry.")?;
    let discovery = pairing::advertise(&pin).ok();
    {
        let mut s = state.session.lock().unwrap();
        s.devices = devices;
        s.pin = pin;
        s.discovery_warning = discovery.is_none();
    }
    *listening = Some(start_listener(
        listener,
        tls,
        discovery,
        state.session.clone(),
    ));
    Ok(())
}

fn start_listener(
    listener: TcpListener,
    tls: tokio_rustls::TlsAcceptor,
    discovery: Option<mdns_sd::ServiceDaemon>,
    shared: Shared,
) -> Listening {
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(async move {
        accept_phones(listener, tls, &shared, stopped).await;
        if let Some(reply) = discovery.and_then(|daemon| daemon.shutdown().ok()) {
            let _ = timeout(Duration::from_secs(1), reply.recv_async()).await;
        }
        let mut s = shared.lock().unwrap();
        s.pin.clear();
        s.invite = None;
        s.online.clear();
        s.active = None;
        s.frame = None;
        s.controls.clear();
        s.message = None;
        s.discovery_warning = false;
    });
    Listening {
        stop: Some(stop),
        task,
    }
}

#[tauri::command]
pub async fn disable_mirroring(state: tauri::State<'_, Connection>) -> Result<(), String> {
    state.stop_listening().await;
    Ok(())
}

async fn accept_phones(
    listener: TcpListener,
    tls: tokio_rustls::TlsAcceptor,
    shared: &Shared,
    mut stopped: oneshot::Receiver<()>,
) {
    let mut phones = JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = &mut stopped => break,
            _ = phones.join_next(), if !phones.is_empty() => (),
            accepted = listener.accept() => {
                let Ok((tcp, peer)) = accepted else {
                    tokio::select! {
                        _ = &mut stopped => break,
                        _ = sleep(Duration::from_secs(1)) => continue,
                    }
                };
                if phones.len() >= 16 || !matches!(peer.ip(), std::net::IpAddr::V4(ip) if ip.is_private()) {
                    continue;
                }
                let (tls, shared) = (tls.clone(), shared.clone());
                phones.spawn(async move {
                    if let Ok(Ok(mut stream)) = timeout(HANDSHAKE, tls.accept(tcp)).await {
                        let _ = handle(&mut stream, &shared, pairing::save_devices).await;
                    }
                });
            }
        }
    }
    drop(listener);
    phones.shutdown().await;
}

#[tauri::command]
pub fn pair_phone(state: tauri::State<'_, Connection>) -> Result<(), String> {
    let mut s = state.session.lock().unwrap();
    if s.pin.is_empty() || s.active.is_some() || s.updating {
        return Err("Not ready to pair.".into());
    }
    s.invite = Some(Invitation::new(&s.pin)?);
    s.message = None;
    Ok(())
}

#[tauri::command]
pub fn cancel_pairing(state: tauri::State<'_, Connection>) {
    state.session.lock().unwrap().invite = None;
}

#[tauri::command]
pub fn forget_phone(id: String, state: tauri::State<'_, Connection>) -> Result<(), String> {
    let mut s = state.session.lock().unwrap();
    if s.pin.is_empty() {
        return Err("Enable Wi-Fi mirroring to manage paired phones.".into());
    }
    let mut devices = s.devices.clone();
    devices.remove(&id);
    pairing::save_devices(&devices)?;
    s.devices = devices;
    s.disconnect(&id);
    s.message = None;
    Ok(())
}

#[tauri::command]
pub fn connect_phone(id: String, state: tauri::State<'_, Connection>) -> Result<(), String> {
    let mut s = state.session.lock().unwrap();
    if s.updating {
        return Err("An update is being installed.".into());
    }
    if !s.online.contains_key(&id) {
        return Err("Open PocketPane on the paired phone.".into());
    }
    if s.active.is_some() {
        return Err("Disconnect the current phone first.".into());
    }
    s.invite = None;
    s.active = Some(id);
    s.message = None;
    Ok(())
}

#[tauri::command]
pub fn disconnect_phone(state: tauri::State<'_, Connection>) {
    let mut s = state.session.lock().unwrap();
    if let Some(id) = s.active.clone() {
        s.disconnect(&id);
    }
    s.message = None;
}

#[derive(Serialize)]
struct Device {
    id: String,
    name: String,
    online: bool,
}
#[derive(Serialize)]
struct Pairing {
    qr: Option<String>,
    otp: Option<String>,
    seconds: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    enabled: bool,
    devices: Vec<Device>,
    active: Option<String>,
    pairing: Option<Pairing>,
    message: Option<String>,
    discovery_warning: bool,
    frame_id: u32,
    frame: Option<String>,
    control_id: Option<u32>,
    revision: u32,
    catalog: Option<controls::Catalog>,
}

#[tauri::command]
pub fn phone_input(
    control_id: u32,
    command: controls::Command,
    state: tauri::State<'_, Connection>,
) -> Result<(), String> {
    let mut s = state.session.lock().unwrap();
    if s.active.is_none() || s.frame.is_none() {
        return Err("Wait for screen sharing.".into());
    }
    s.controls.submit(control_id, command)?;
    s.message = None;
    Ok(())
}

#[tauri::command]
pub fn session_status(
    last_frame: u32,
    last_revision: u32,
    state: tauri::State<'_, Connection>,
) -> SessionStatus {
    let mut s = state.session.lock().unwrap();
    s.expire();
    SessionStatus {
        enabled: !s.pin.is_empty(),
        devices: s
            .devices
            .iter()
            .map(|(id, name)| Device {
                id: id.clone(),
                name: name.clone(),
                online: s.online.contains_key(id),
            })
            .collect(),
        active: s.active.clone(),
        message: s.message.clone(),
        discovery_warning: s.discovery_warning,
        pairing: s.invite.as_ref().map(|i| Pairing {
            qr: i.otp.is_none().then(|| i.qr.clone()),
            otp: i.otp.clone(),
            seconds: i
                .expires
                .saturating_duration_since(Instant::now())
                .as_secs()
                + 1,
        }),
        control_id: s.controls.catalog.as_ref().map(|_| s.controls.generation),
        revision: s.controls.revision,
        catalog: if last_revision != s.controls.revision {
            s.controls.catalog.clone()
        } else {
            None
        },
        frame_id: s.frame_id,
        frame: if s.frame_id != last_frame {
            s.frame.clone()
        } else {
            None
        },
    }
}

// PP3 hello: magic, 32-byte ASCII invitation (zeroes for reconnect), raw
// P-256 public key, length-prefixed model. Proof is DER ECDSA over a fresh nonce.
async fn hello(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
) -> io::Result<([u8; 32], String, String)> {
    let mut magic = [0; 4];
    stream.read_exact(&mut magic).await?;
    if &magic != b"PPC3" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut token = [0; 32];
    stream.read_exact(&mut token).await?;
    let mut key = [0; 65];
    stream.read_exact(&mut key).await?;
    let mut name = vec![0; stream.read_u8().await? as usize];
    stream.read_exact(&mut name).await?;
    let mut nonce = [0; 32];
    OsRng.fill_bytes(&mut nonce);
    stream.write_all(&nonce).await?;
    stream.flush().await?;
    let mut proof = vec![0; stream.read_u8().await? as usize];
    stream.read_exact(&mut proof).await?;
    if !pairing::verify(&key, &nonce, &proof) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let name: String = String::from_utf8_lossy(&name)
        .chars()
        .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
        .take(48)
        .collect();
    Ok((token, pairing::fingerprint(&key), name))
}

async fn send(stream: &mut (impl AsyncWrite + Unpin), byte: u8) -> io::Result<()> {
    timeout(HANDSHAKE, async {
        stream.write_u8(byte).await?;
        stream.flush().await
    })
    .await?
}

async fn handle(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    shared: &Shared,
    save: fn(&Devices) -> Result<(), String>,
) -> io::Result<()> {
    let (token, id, name) = timeout(HANDSHAKE, hello(stream)).await??;
    if token != [0; 32] {
        let claimed = shared
            .lock()
            .unwrap()
            .invite
            .as_mut()
            .is_some_and(|i| i.claim(&token));
        if !claimed {
            return send(stream, 3).await;
        }
        loop {
            send(stream, 1).await?;
            let mut code = [0; 6];
            timeout(Duration::from_secs(61), stream.read_exact(&mut code)).await??;
            let result = {
                let mut s = shared.lock().unwrap();
                let Some(i) = s.invite.as_mut().filter(|i| i.token.as_bytes() == token) else {
                    return Ok(());
                };
                if i.check(&code) {
                    s.invite = None;
                    let mut devices = s.devices.clone();
                    devices.insert(id.clone(), name.clone());
                    if let Err(error) = save(&devices) {
                        s.message = Some(error);
                        return Ok(());
                    }
                    s.devices = devices;
                    s.message = Some("Phone paired. Select Start mirroring when ready.".into());
                    true
                } else if i.expires <= Instant::now() {
                    s.invite = None;
                    s.message = Some("Code expired or too many attempts. Pair again.".into());
                    return Ok(());
                } else {
                    false
                }
            };
            if result {
                break;
            }
        }
    }
    let (sender, mut cancelled) = oneshot::channel();
    let rejection = {
        let mut s = shared.lock().unwrap();
        if !s.devices.contains_key(&id) {
            Some(3)
        } else if s.online.contains_key(&id) {
            Some(4) // The preceding socket may still be timing out.
        } else {
            s.online.insert(id.clone(), sender);
            None
        }
    };
    if let Some(reason) = rejection {
        return send(stream, reason).await;
    }
    let outcome = tokio::select! {
        _ = &mut cancelled => return Ok(()),
        result = serve(stream, shared, &id) => result,
    };
    let mut s = shared.lock().unwrap();
    // A cancelled worker must not remove a newer connection for this phone.
    if matches!(
        cancelled.try_recv(),
        Err(oneshot::error::TryRecvError::Closed)
    ) {
        return Ok(());
    }
    if s.active.as_deref() == Some(&id) {
        s.message = Some(
            outcome
                .err()
                .unwrap_or_else(|| "Screen sharing ended.".into()),
        );
    }
    s.disconnect(&id);
    Ok(())
}

async fn serve(
    stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
    shared: &Shared,
    id: &str,
) -> Result<(), String> {
    let lost = "The phone disconnected.";
    send(stream, 2).await.map_err(|_| lost)?;
    loop {
        let commands = {
            let mut s = shared.lock().unwrap();
            (s.active.as_deref() == Some(id)).then(|| s.controls.open())
        };
        if let Some(commands) = commands {
            send(stream, 1).await.map_err(|_| lost)?;
            let (mut reader, writer) = tokio::io::split(stream);
            return tokio::select! {
                result = receive_frames(&mut reader, shared, id) => result,
                result = controls::forward(writer, commands) => result,
            };
        }
        send(stream, 0).await.map_err(|_| lost)?;
        if !matches!(timeout(HANDSHAKE, stream.read_u8()).await, Ok(Ok(0))) {
            return Err(lost.into());
        }
        sleep(Duration::from_millis(850)).await;
    }
}

async fn receive_frames(
    stream: &mut (impl AsyncRead + Unpin),
    shared: &Shared,
    id: &str,
) -> Result<(), String> {
    let mut first = true;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let limit = if first {
            deadline.saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(15)
        };
        match timeout(limit, stream.read_u8()).await {
            Ok(Ok(1)) => {
                let frame = timeout(Duration::from_secs(5), read_frame(stream))
                    .await
                    .map_err(|_| "Screen update stalled.")??;
                let mut s = shared.lock().unwrap();
                if s.active.as_deref() != Some(id) {
                    return Ok(());
                }
                s.frame_id = s.frame_id.wrapping_add(1);
                s.frame = Some(frame);
                first = false;
            }
            Ok(Ok(2)) => return Err("Screen sharing was declined on the phone.".into()),
            Ok(Ok(3)) => return Ok(()),
            Ok(Ok(4)) => (),
            Ok(Ok(5)) => {
                let catalog = controls::read_catalog(stream).await?;
                let mut s = shared.lock().unwrap();
                if s.active.as_deref() != Some(id) {
                    return Ok(());
                }
                s.controls.install(catalog);
            }
            Ok(Ok(6)) => {
                let bytes = controls::payload(stream, 512).await?;
                let mut s = shared.lock().unwrap();
                if s.active.as_deref() != Some(id) {
                    return Ok(());
                }
                s.message = Some(String::from_utf8_lossy(&bytes).into_owned());
            }
            Err(_) if first => return Err("The approval request timed out.".into()),
            _ => return Err("The screen connection ended.".into()),
        }
    }
}

async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> Result<String, String> {
    let size = reader
        .read_u32()
        .await
        .map_err(|_| "Screen sharing ended.")? as usize;
    if !(4..=MAX_FRAME_BYTES).contains(&size) {
        return Err("Invalid frame size.".into());
    }
    let mut jpeg = vec![0; size];
    reader
        .read_exact(&mut jpeg)
        .await
        .map_err(|_| "Screen sharing ended.")?;
    if !jpeg.starts_with(&[255, 216]) || !jpeg.ends_with(&[255, 217]) {
        return Err("Invalid JPEG.".into());
    }
    Ok(STANDARD.encode(jpeg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
    };

    #[tokio::test]
    async fn listener_is_opt_in_and_shutdown_releases_port_and_session() {
        let connection = Connection::default();
        assert!(connection.listener.lock().await.is_none());
        assert!(connection.session.lock().unwrap().pin.is_empty());

        let identity = rcgen::generate_simple_self_signed(vec!["pocketpane.local".into()]).unwrap();
        let tls = pairing::tls_acceptor(
            identity.cert.der().to_vec(),
            identity.signing_key.serialize_der(),
        )
        .unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        {
            let mut session = connection.session.lock().unwrap();
            session.pin = "a".repeat(64);
            session.devices.insert("phone".into(), "Pixel".into());
            session.active = Some("phone".into());
            session.frame = Some("frame".into());
            session.online.insert("phone".into(), oneshot::channel().0);
        }
        *connection.listener.lock().await = Some(start_listener(
            listener,
            tls,
            None,
            connection.session.clone(),
        ));
        assert!(TcpListener::bind(addr).await.is_err());

        connection.stop_listening().await;
        assert!(connection.listener.lock().await.is_none());
        assert!(tokio::net::TcpStream::connect(addr).await.is_err());
        assert!(TcpListener::bind(addr).await.is_ok());
        let session = connection.session.lock().unwrap();
        assert!(session.pin.is_empty());
        assert!(session.active.is_none() && session.frame.is_none() && session.online.is_empty());
        assert_eq!(session.devices["phone"], "Pixel");
    }

    async fn phone(state: Shared, key: &EcdsaKeyPair, token: &[u8]) -> tokio::io::DuplexStream {
        let (mut server, mut client) = tokio::io::duplex(1024);
        tokio::spawn(async move {
            let _ = handle(&mut server, &state, |_| Ok(())).await;
        });
        client.write_all(b"PPC3").await.unwrap();
        client.write_all(token).await.unwrap();
        client.write_all(key.public_key().as_ref()).await.unwrap();
        client.write_all(b"\x05Pixel").await.unwrap();
        let mut nonce = [0; 32];
        client.read_exact(&mut nonce).await.unwrap();
        let proof = key.sign(&SystemRandom::new(), &nonce).unwrap();
        client.write_u8(proof.as_ref().len() as u8).await.unwrap();
        client.write_all(proof.as_ref()).await.unwrap();
        client
    }

    #[tokio::test]
    async fn pair_reconnect_and_revoke() {
        let rng = SystemRandom::new();
        let algorithm = &ECDSA_P256_SHA256_ASN1_SIGNING;
        let der = EcdsaKeyPair::generate_pkcs8(algorithm, &rng).unwrap();
        let key = EcdsaKeyPair::from_pkcs8(algorithm, der.as_ref(), &rng).unwrap();
        let id = pairing::fingerprint(key.public_key().as_ref());
        let state = Shared::default();
        let mut unknown = phone(state.clone(), &key, &[0; 32]).await;
        assert_eq!(unknown.read_u8().await.unwrap(), 3);
        let invitation =
            Invitation::with_addresses(&"a".repeat(64), &["192.168.1.2".into()]).unwrap();
        let token = invitation.token.clone();
        state.lock().unwrap().invite = Some(invitation);
        let mut client = phone(state.clone(), &key, token.as_bytes()).await;
        assert_eq!(client.read_u8().await.unwrap(), 1);
        let code = state
            .lock()
            .unwrap()
            .invite
            .as_ref()
            .unwrap()
            .otp
            .clone()
            .unwrap();
        client.write_all(b"xxxxxx").await.unwrap();
        assert_eq!(client.read_u8().await.unwrap(), 1);
        assert!(state.lock().unwrap().devices.is_empty());
        client.write_all(code.as_bytes()).await.unwrap();
        assert_eq!(client.read_u8().await.unwrap(), 2);
        assert_eq!(state.lock().unwrap().devices[&id], "Pixel");
        state.lock().unwrap().disconnect(&id);
        let mut replay = phone(state.clone(), &key, token.as_bytes()).await;
        assert_eq!(replay.read_u8().await.unwrap(), 3);
        let mut returning = phone(state.clone(), &key, &[0; 32]).await;
        assert_eq!(returning.read_u8().await.unwrap(), 2);
        assert_eq!(returning.read_u8().await.unwrap(), 0);
        state.lock().unwrap().active = Some(id.clone());
        returning.write_u8(0).await.unwrap();
        assert_eq!(returning.read_u8().await.unwrap(), 1);
        returning.write_u8(2).await.unwrap();
        assert!(returning.read_u8().await.is_err());
        assert!(state.lock().unwrap().active.is_none());
        state.lock().unwrap().devices.remove(&id);
        let mut revoked = phone(state, &key, &[0; 32]).await;
        assert_eq!(revoked.read_u8().await.unwrap(), 3);
    }

    #[tokio::test]
    async fn commands_do_not_interrupt_video_and_disconnect_revokes_access() {
        let shared = Shared::default();
        shared.lock().unwrap().active = Some("phone".into());
        let (mut server, mut phone) = tokio::io::duplex(1024);
        let state = shared.clone();
        let task = tokio::spawn(async move { serve(&mut server, &state, "phone").await });
        assert_eq!(phone.read_u8().await.unwrap(), 2);
        assert_eq!(phone.read_u8().await.unwrap(), 1);
        let catalog = br#"{"apps":[{"id":"demo","name":"Demo","icon":""}],"typing":true}"#;
        phone.write_u8(5).await.unwrap();
        phone.write_u32(catalog.len() as u32).await.unwrap();
        phone.write_all(catalog).await.unwrap();
        // Disconnecting a read here would lose the beginning of this frame.
        phone.write_all(&[1, 0, 0, 0, 4, 255, 216]).await.unwrap();
        timeout(Duration::from_secs(2), async {
            while shared.lock().unwrap().controls.catalog.is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let generation = {
            let s = shared.lock().unwrap();
            let generation = s.controls.generation;
            s.controls
                .submit(generation, controls::Command::Launch { id: "demo".into() })
                .unwrap();
            generation
        };
        let bytes = controls::payload(&mut phone, 4096).await.unwrap();
        assert_eq!(bytes, br#"{"action":"launch","id":"demo"}"#);
        phone.write_all(&[255, 217, 3]).await.unwrap();
        task.await.unwrap().unwrap();
        let mut s = shared.lock().unwrap();
        assert_eq!(s.frame.as_deref(), Some("/9j/2Q=="));
        s.disconnect("phone");
        assert!(s.controls.catalog.is_none() && s.frame.is_none());
        assert!(s
            .controls
            .submit(generation, controls::Command::Back)
            .is_err());
    }

    #[tokio::test]
    async fn accepts_framed_jpeg_and_rejects_oversized_frames() {
        let bytes = [0, 0, 0, 4, 255, 216, 255, 217];
        assert_eq!(read_frame(&mut &bytes[..]).await.unwrap(), "/9j/2Q==");
        let size = ((MAX_FRAME_BYTES + 1) as u32).to_be_bytes();
        assert!(read_frame(&mut &size[..]).await.is_err());
    }
    #[tokio::test]
    async fn requires_approval_and_handles_decline() {
        let state = Shared::default();
        state.lock().unwrap().active = Some("test".into());
        let mut decline = &[2u8][..];
        assert!(receive_frames(&mut decline, &state, "test").await.is_err());
        assert!(state.lock().unwrap().frame.is_none());
        let mut screen = &[4, 1, 0, 0, 0, 4, 255, 216, 255, 217, 3][..];
        receive_frames(&mut screen, &state, "test").await.unwrap();
        assert_eq!(state.lock().unwrap().frame.as_deref(), Some("/9j/2Q=="));
    }
}
