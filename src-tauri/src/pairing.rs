use base64::{engine::general_purpose::STANDARD, Engine};
use mdns_sd::{ServiceDaemon, ServiceInfo};
use qrcode::{render::svg, QrCode};
use rand::{rngs::OsRng, Rng, RngCore};
use ring::{digest, signature};
use rustls::{pki_types::PrivatePkcs8KeyDer, ServerConfig};
use security_framework::passwords::{get_generic_password, set_generic_password};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    net::IpAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio_rustls::TlsAcceptor;

pub const PORT: u16 = 47851;
const SERVICE: &str = "dev.pocketpane.app";
const NOT_FOUND: i32 = -25300; // errSecItemNotFound
pub type Devices = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
}

fn load<T: serde::de::DeserializeOwned>(account: &str) -> Result<Option<T>, String> {
    match get_generic_password(SERVICE, account) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "Invalid PocketPane Keychain entry.".into()),
        Err(e) if e.code() == NOT_FOUND => Ok(None),
        Err(_) => Err("Allow PocketPane to access your login Keychain and retry.".into()),
    }
}

fn save(account: &str, data: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec(data).map_err(|_| "Could not encode device data.")?;
    set_generic_password(SERVICE, account, &bytes).map_err(|_| "Could not save to Keychain.".into())
}

pub fn save_devices(devices: &Devices) -> Result<(), String> {
    save("trusted-phones-v3", devices)
}

pub fn identity() -> Result<(TlsAcceptor, String, Devices), String> {
    let identity = match load::<Identity>("mac-v3")? {
        Some(identity) => identity,
        None => {
            let generated = rcgen::generate_simple_self_signed(vec!["pocketpane.local".into()])
                .map_err(|_| "Could not create Mac identity.")?;
            let identity = Identity {
                cert: generated.cert.der().to_vec(),
                key: generated.signing_key.serialize_der(),
            };
            save("mac-v3", &identity)?;
            identity
        }
    };
    let pin = fingerprint(&identity.cert);
    Ok((
        tls_acceptor(identity.cert, identity.key)?,
        pin,
        load("trusted-phones-v3")?.unwrap_or_default(),
    ))
}

pub(super) fn tls_acceptor(cert: Vec<u8>, key: Vec<u8>) -> Result<TlsAcceptor, String> {
    let config = ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| "TLS configuration failed.")?
    .with_no_client_auth()
    .with_single_cert(vec![cert.into()], PrivatePkcs8KeyDer::from(key).into())
    .map_err(|_| "Invalid Mac identity.")?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

pub fn fingerprint(data: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, data).as_ref())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn advertise(pin: &str) -> Result<ServiceDaemon, String> {
    let name = format!("PocketPane-{}", &pin[..16]);
    let service = ServiceInfo::new(
        "_pocketpane._tcp.local.",
        &name,
        &format!("{name}.local."),
        "",
        PORT,
        None,
    )
    .map_err(|e| e.to_string())?
    .enable_addr_auto();
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    if let Err(error) = daemon.register(service) {
        let _ = daemon.shutdown();
        return Err(error.to_string());
    }
    Ok(daemon)
}

pub struct Invitation {
    pub token: String,
    pub qr: String,
    pub expires: Instant,
    pub otp: Option<String>,
    attempts: u8,
}

impl Invitation {
    pub fn new(pin: &str) -> Result<Self, String> {
        let addresses: Vec<_> = if_addrs::get_if_addrs()
            .map_err(|_| "Could not read network addresses.")?
            .into_iter()
            .filter_map(|iface| match iface.ip() {
                IpAddr::V4(ip) if ip.is_private() => Some(ip.to_string()),
                _ => None,
            })
            .take(12)
            .collect();
        if addresses.is_empty() {
            return Err("Connect to Wi-Fi or a hotspot first.".into());
        }
        Self::with_addresses(pin, &addresses)
    }

    pub(super) fn with_addresses(pin: &str, addresses: &[String]) -> Result<Self, String> {
        let mut random = [0; 16];
        OsRng.fill_bytes(&mut random);
        let token = hex(&random);
        let payload = format!("PP3|{pin}|{token}|{}", addresses.join(","));
        let svg = QrCode::new(payload)
            .map_err(|_| "Could not create pairing code.")?
            .render::<svg::Color>()
            .min_dimensions(400, 400)
            .build();
        Ok(Self {
            token,
            qr: STANDARD.encode(svg),
            expires: Instant::now() + Duration::from_secs(120),
            otp: None,
            attempts: 3,
        })
    }

    pub fn claim(&mut self, token: &[u8]) -> bool {
        if self.expires <= Instant::now() || self.otp.is_some() || token != self.token.as_bytes() {
            return false;
        }
        self.otp = Some(format!("{:06}", OsRng.gen_range(0..1_000_000)));
        self.expires = Instant::now() + Duration::from_secs(60);
        true
    }

    pub fn check(&mut self, code: &[u8]) -> bool {
        if self.expires <= Instant::now() || self.attempts == 0 {
            return false;
        }
        self.attempts -= 1;
        let accepted = self.otp.as_deref().map(str::as_bytes) == Some(code);
        if accepted || self.attempts == 0 {
            self.expires = Instant::now();
        }
        accepted
    }
}

// A fresh challenge is sent only over the QR-pinned TLS connection.
// Android proves possession of its non-exportable Keystore signing key.
pub fn verify(key: &[u8], nonce: &[u8], proof: &[u8]) -> bool {
    signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_ASN1, key)
        .verify(nonce, proof)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn invite() -> Invitation {
        Invitation {
            token: "example".into(),
            qr: String::new(),
            expires: Instant::now() + Duration::from_secs(20),
            otp: None,
            attempts: 3,
        }
    }
    #[test]
    fn single_use_and_expiry() {
        let mut i = invite();
        assert!(!i.claim(b"wrong"));
        assert!(i.claim(b"example"));
        assert!(!i.claim(b"example"));
        let code = i.otp.clone().unwrap();
        assert_eq!(code.len(), 6);
        assert!(i.check(code.as_bytes()));
        assert!(!i.check(code.as_bytes()));
        let mut i = invite();
        i.expires = Instant::now();
        assert!(!i.claim(b"example"));
    }
    #[test]
    fn three_failures_invalidate_otp() {
        let mut i = invite();
        i.claim(b"example");
        for _ in 0..3 {
            assert!(!i.check(b"bad"));
        }
        assert!(!i.check(i.otp.clone().unwrap().as_bytes()));
    }
}
