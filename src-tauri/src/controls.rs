use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::mpsc,
    time::timeout,
};

#[derive(Clone, Serialize, Deserialize)]
pub struct App {
    id: String,
    name: String,
    icon: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Catalog {
    apps: Vec<App>,
    typing: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(
    tag = "action",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    Launch {
        id: String,
    },
    Refresh,
    Back,
    Home,
    Gesture {
        x: f64,
        y: f64,
        end_x: f64,
        end_y: f64,
        duration: u16,
        ratio: f64,
    },
    Text {
        text: String,
    },
    Backspace,
    Enter,
}

#[derive(Default)]
pub struct Bridge {
    pub generation: u32,
    pub revision: u32,
    pub catalog: Option<Catalog>,
    sender: Option<mpsc::Sender<Vec<u8>>>,
}
impl Bridge {
    pub fn open(&mut self) -> mpsc::Receiver<Vec<u8>> {
        self.clear();
        let (tx, rx) = mpsc::channel(32);
        self.sender = Some(tx);
        rx
    }
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.catalog = None;
        self.sender = None;
    }
    pub fn install(&mut self, catalog: Catalog) {
        self.catalog = Some(catalog);
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn submit(&self, generation: u32, command: Command) -> Result<(), String> {
        let Some(catalog) = self
            .catalog
            .as_ref()
            .filter(|_| generation == self.generation)
        else {
            return Err("No authorized control session.".into());
        };
        let valid = match &command {
            Command::Launch { id } => catalog.apps.iter().any(|app| &app.id == id),
            Command::Text { text } => {
                catalog.typing && !text.is_empty() && text.encode_utf16().count() <= 512
            }
            Command::Backspace | Command::Enter => catalog.typing,
            Command::Gesture {
                x,
                y,
                end_x,
                end_y,
                ratio,
                duration,
            } => {
                [x, y, end_x, end_y]
                    .into_iter()
                    .all(|n| (0.0..=1.0).contains(n))
                    && *ratio > 0.0
                    && *duration <= 1000
            }
            _ => true,
        };
        if !valid {
            return Err("Unsupported input or unknown app.".into());
        }
        let bytes = serde_json::to_vec(&command).map_err(|_| "Invalid input.")?;
        if bytes.len() > 4096 {
            return Err("Input is too long.".into());
        }
        self.sender
            .as_ref()
            .ok_or("Control session ended.")?
            .try_send(bytes)
            .map_err(|_| "Phone busy or disconnected.".into())
    }
}

// Run independently of the frame reader. Cancelling a partial JPEG read for a
// keystroke would permanently desynchronize the stream.
pub async fn forward(
    mut writer: impl AsyncWrite + Unpin,
    mut receiver: mpsc::Receiver<Vec<u8>>,
) -> Result<(), String> {
    while let Some(bytes) = receiver.recv().await {
        timeout(Duration::from_secs(3), async {
            writer.write_u32(bytes.len() as u32).await?;
            writer.write_all(&bytes).await?;
            writer.flush().await
        })
        .await
        .map_err(|_| "Input connection timed out.")?
        .map_err(|_| "Phone disconnected.")?;
    }
    Ok(())
}

pub async fn payload(
    reader: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<Vec<u8>, String> {
    timeout(Duration::from_secs(10), async {
        let size = reader
            .read_u32()
            .await
            .map_err(|_| "Missing payload size.")? as usize;
        if size == 0 || size > limit {
            return Err("Invalid control payload size.".to_string());
        }
        let mut bytes = vec![0; size];
        reader
            .read_exact(&mut bytes)
            .await
            .map_err(|_| "Incomplete control payload.")?;
        Ok(bytes)
    })
    .await
    .map_err(|_| "Control payload timed out.")?
}

pub async fn read_catalog(reader: &mut (impl AsyncRead + Unpin)) -> Result<Catalog, String> {
    let bytes = payload(reader, 6 * 1024 * 1024).await?;
    let catalog: Catalog = serde_json::from_slice(&bytes).map_err(|_| "Invalid app list.")?;
    if catalog.apps.len() > 1024
        || catalog.apps.iter().any(|app| {
            app.id.is_empty()
                || app.id.len() > 1024
                || app.name.len() > 512
                || app.icon.len() > 16384
        })
    {
        return Err("Invalid app list entry.".into());
    }
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn input_is_scoped_to_an_approved_session_and_catalog() {
        let mut bridge = Bridge::default();
        let mut rx = bridge.open();
        let first = bridge.generation;
        assert!(bridge.submit(first, Command::Home).is_err());
        bridge.install(Catalog {
            typing: false,
            apps: vec![App {
                id: "known".into(),
                name: "Example".into(),
                icon: String::new(),
            }],
        });
        assert!(bridge
            .submit(first, Command::Text { text: "x".into() })
            .is_err());
        assert!(bridge
            .submit(first, Command::Launch { id: "other".into() })
            .is_err());
        bridge
            .submit(first, Command::Launch { id: "known".into() })
            .unwrap();
        assert_eq!(
            rx.recv().await.unwrap(),
            br#"{"action":"launch","id":"known"}"#
        );
        let _new_rx = bridge.open();
        bridge.install(Catalog {
            typing: true,
            apps: vec![],
        });
        assert!(bridge.submit(first, Command::Home).is_err());
        assert!(rx.recv().await.is_none());
    }
    #[tokio::test]
    async fn rejects_oversized_metadata_before_allocating() {
        let mut input = &[255u8; 4][..];
        assert!(read_catalog(&mut input).await.is_err());
    }
}
