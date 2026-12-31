use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider},
    pki_types::{CertificateDer, ServerName, UnixTime},
    ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme,
};
use serde::Serialize;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    task::JoinHandle,
    time::{timeout, Instant},
};
use tokio_rustls::TlsConnector;

const PORT: u16 = 47851;
const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    #[default]
    Idle,
    Connecting,
    AwaitingApproval,
    Sharing,
    Ended,
}

#[derive(Default)]
struct Session {
    generation: u64,
    phase: Phase,
    message: Option<String>,
    frame_id: u32,
    frame: Option<String>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct Connection(Arc<Mutex<Session>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    phase: Phase,
    message: Option<String>,
    frame_id: u32,
    frame: Option<String>,
}

#[tauri::command]
pub async fn connect_phone(
    address: Option<String>,
    state: tauri::State<'_, Connection>,
) -> Result<(), String> {
    let address = match address
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => private_address(value)?,
        None => discover_gateway().await?,
    };
    let shared = Arc::clone(&state.0);
    let mut session = shared.lock().map_err(|_| "Connection unavailable.")?;
    reset(&mut session);
    let generation = session.generation;
    session.phase = Phase::Connecting;
    let worker_state = Arc::clone(&shared);
    session.worker = Some(tokio::spawn(async move {
        let result = receive_screen(address, &worker_state, generation).await;
        update(&worker_state, generation, |session| {
            session.phase = Phase::Ended;
            session.frame = None;
            session.message = Some(
                result
                    .err()
                    .unwrap_or_else(|| "Screen sharing ended.".into()),
            );
        });
    }));
    Ok(())
}

#[tauri::command]
pub fn session_status(
    last_frame: u32,
    state: tauri::State<'_, Connection>,
) -> Result<SessionStatus, String> {
    let session = state.0.lock().map_err(|_| "Connection unavailable.")?;
    Ok(SessionStatus {
        phase: session.phase,
        message: session.message.clone(),
        frame_id: session.frame_id,
        frame: if session.frame_id != last_frame {
            session.frame.clone()
        } else {
            None
        },
    })
}

#[tauri::command]
pub fn disconnect_phone(state: tauri::State<'_, Connection>) -> Result<(), String> {
    let mut session = state.0.lock().map_err(|_| "Connection unavailable.")?;
    reset(&mut session);
    session.phase = Phase::Idle;
    Ok(())
}

fn reset(session: &mut Session) {
    if let Some(worker) = session.worker.take() {
        worker.abort();
    }
    session.generation = session.generation.wrapping_add(1);
    session.message = None;
    session.frame = None;
}

fn update(state: &Mutex<Session>, generation: u64, action: impl FnOnce(&mut Session)) {
    if let Ok(mut session) = state.lock() {
        if session.generation == generation {
            action(&mut session);
        }
    }
}

async fn discover_gateway() -> Result<Ipv4Addr, String> {
    let output = timeout(
        Duration::from_secs(3),
        tokio::process::Command::new("/sbin/route")
            .args(["-n", "get", "-inet", "default"])
            .kill_on_drop(true)
            .output(),
    )
    .await;
    if let Ok(Ok(output)) = output {
        if output.status.success() {
            if let Some(address) = gateway_from_route(&String::from_utf8_lossy(&output.stdout)) {
                return Ok(address);
            }
        }
    }
    Err("Couldn't find the hotspot address. Join the phone's hotspot or enter the address shown in the Android app.".into())
}

fn gateway_from_route(route: &str) -> Option<Ipv4Addr> {
    route.lines().find_map(|line| {
        let value = line.trim().strip_prefix("gateway:")?;
        private_address(value.trim()).ok()
    })
}

fn private_address(value: &str) -> Result<Ipv4Addr, String> {
    value
        .parse::<Ipv4Addr>()
        .ok()
        .filter(Ipv4Addr::is_private)
        .ok_or_else(|| "Enter the private IPv4 address shown in the Android app.".into())
}

async fn receive_screen(
    address: Ipv4Addr,
    state: &Mutex<Session>,
    generation: u64,
) -> Result<(), String> {
    let mut stream = timeout(Duration::from_secs(5), open_session(address))
        .await
        .map_err(|_| {
            "Couldn't reach the phone. Join its hotspot and open PocketPane on Android."
        })??;

    receive_frames(&mut stream, state, generation).await
}

async fn receive_frames(
    stream: &mut (impl AsyncReadExt + Unpin),
    state: &Mutex<Session>,
    generation: u64,
) -> Result<(), String> {
    update(state, generation, |session| {
        session.phase = Phase::AwaitingApproval
    });
    let mut first_frame = true;
    let approval_deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let deadline = if first_frame {
            approval_deadline.saturating_duration_since(Instant::now())
        } else {
            Duration::from_secs(15)
        };
        let kind = match timeout(deadline, stream.read_u8()).await {
            Ok(Ok(kind)) => kind,
            Ok(Err(_)) if !first_frame => return Ok(()),
            Ok(Err(_)) => return Err("The phone closed the request.".into()),
            Err(_) if first_frame => return Err("The approval request timed out.".into()),
            Err(_) => return Err("The phone stopped sending screen updates.".into()),
        };
        match kind {
            1 => {
                let frame = timeout(Duration::from_secs(5), read_frame(stream))
                    .await
                    .map_err(|_| "The connection stalled while receiving a screen update.")??;
                first_frame = false;
                update(state, generation, |session| {
                    session.phase = Phase::Sharing;
                    session.frame_id = session.frame_id.wrapping_add(1);
                    session.frame = Some(frame);
                });
            }
            2 => return Err("Screen sharing was declined on the phone.".into()),
            3 => return Ok(()),
            4 => {}
            _ => return Err("This Android app version uses a different sharing protocol.".into()),
        }
    }
}

async fn open_session(
    address: Ipv4Addr,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, String> {
    let socket = SocketAddr::from((address, PORT));
    let tcp = TcpStream::connect(socket).await.map_err(|_| {
        "Couldn't reach PocketPane on the phone. Check the hotspot and open the Android app."
    })?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(|_| "Couldn't configure the encrypted connection.")?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(HotspotCertificate(provider)))
        .with_no_client_auth();
    let mut stream = TlsConnector::from(Arc::new(config))
        .connect(ServerName::IpAddress(address.into()), tcp)
        .await
        .map_err(|_| "Couldn't establish an encrypted connection with the phone.")?;
    stream
        .write_all(b"PPC1")
        .await
        .map_err(|_| "The phone closed the connection.")?;
    let mut response = [0; 4];
    stream
        .read_exact(&mut response)
        .await
        .map_err(|_| "The phone is busy or PocketPane is closed.")?;
    if &response != b"PPS1" {
        return Err("The hotspot did not respond as a PocketPane device.".into());
    }
    Ok(stream)
}

async fn read_frame(reader: &mut (impl AsyncReadExt + Unpin)) -> Result<String, String> {
    let size = reader
        .read_u32()
        .await
        .map_err(|_| "Screen sharing ended.")? as usize;
    if !(4..=MAX_FRAME_BYTES).contains(&size) {
        return Err("The phone sent an invalid screen update.".into());
    }
    let mut jpeg = vec![0; size];
    reader
        .read_exact(&mut jpeg)
        .await
        .map_err(|_| "Screen sharing ended.")?;
    if !jpeg.starts_with(&[0xff, 0xd8]) || !jpeg.ends_with(&[0xff, 0xd9]) {
        return Err("The phone sent an invalid screen update.".into());
    }
    Ok(STANDARD.encode(jpeg))
}

// The temporary hotspot connection has no pre-provisioned phone certificate.
// TLS verifies possession of the presented key. The phone approves sharing
// on this socket before transmitting any screen data.
#[derive(Debug)]
struct HotspotCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for HotspotCertificate {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(
            message,
            cert,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(
            message,
            cert,
            signature,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_only_a_private_gateway() {
        assert_eq!(
            gateway_from_route("  gateway: 192.168.43.1\ninterface: en0\n"),
            Some(Ipv4Addr::new(192, 168, 43, 1))
        );
        assert!(gateway_from_route("  gateway: 8.8.8.8\n").is_none());
        assert!(private_address("127.0.0.1").is_err());
    }

    #[test]
    fn accepts_framed_jpeg_and_rejects_oversized_frames() {
        tauri::async_runtime::block_on(async {
            let bytes = [0, 0, 0, 4, 255, 216, 255, 217];
            assert_eq!(read_frame(&mut &bytes[..]).await.unwrap(), "/9j/2Q==");
            let size = ((MAX_FRAME_BYTES + 1) as u32).to_be_bytes();
            assert!(read_frame(&mut &size[..]).await.is_err());
        });
    }

    #[test]
    fn processes_sharing_and_decline_messages() {
        tauri::async_runtime::block_on(async {
            let state = Mutex::new(Session::default());
            let screen = [4, 1, 0, 0, 0, 4, 255, 216, 255, 217, 3];
            receive_frames(&mut &screen[..], &state, 0).await.unwrap();
            assert_eq!(state.lock().unwrap().frame.as_deref(), Some("/9j/2Q=="));

            let state = Mutex::new(Session::default());
            let result = receive_frames(&mut &[2][..], &state, 0).await;
            assert_eq!(
                result.unwrap_err(),
                "Screen sharing was declined on the phone."
            );
            assert!(state.lock().unwrap().frame.is_none());
        });
    }
}
