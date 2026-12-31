# PocketPane

**Mirror your Android screen on an Apple Silicon Mac over Wi-Fi or a hotspot.** Pair once, then choose when to share. No account, cloud relay, or internet connection is needed while mirroring.

## Download and install

**[PocketPane v0.3.0](https://github.com/1-DARK/PocketPane/releases/tag/v0.3.0)** · Update both apps. The older v0.1.0 apps cannot connect to v0.3.0.

| Platform | Download | Install |
| --- | --- | --- |
| Android 11+ | [Download APK](https://github.com/1-DARK/PocketPane/releases/download/v0.3.0/PocketPane.apk) | Open the debug-signed APK on your phone and follow the prompts. |
| Apple Silicon Mac | [Download Mac ZIP](https://github.com/1-DARK/PocketPane/releases/download/v0.3.0/PocketPane-macOS-arm64.zip) | Unzip and move `PocketPane.app` to Applications. The app is ad-hoc signed, not notarized, so macOS may block first launch. |

If a direct download fails, select the file under **Assets** on the [release page](https://github.com/1-DARK/PocketPane/releases/tag/v0.3.0).

[Pair your devices](#pair-your-devices) · [Troubleshooting](#troubleshooting) · [Build from source](#build-v030)

![PocketPane design preview: the Mac displays a six-digit code and Android shows Verify and pair](docs/pairing.svg)

*Design preview with an example code. Your Mac generates a new code for each pairing.*

## Pair your devices

Connect both devices to the same private Wi-Fi network, or join one device’s hotspot from the other. Open PocketPane on both devices.

| Step | On your Mac | On your Android phone |
| --- | --- | --- |
| 1. Scan | Click **Pair new device**. The QR code is valid for two minutes. | Tap **Scan QR code**, allow camera access, and scan the code on your Mac. |
| 2. Verify | A six-digit code replaces the QR code. | Enter the code and tap **Verify and pair**. You have 60 seconds and three attempts. |
| 3. Mirror | In **My devices**, click **Start mirroring** beside your online phone. | Tap **Share screen**, then confirm Android’s system prompt. |
| 4. Stop | Click **Disconnect**. | Alternatively, tap **Stop sharing** or use Android’s screen-sharing controls. |

### My devices

![Design preview of My devices on macOS: an online phone is ready to mirror and an offline phone remains saved](docs/my-devices.svg)

The next time you open both apps, Android looks for the last selected Mac using Bonjour/mDNS and its saved address. If you paired more than one Mac, select the one you want under **My devices** on Android.

**Reconnecting does not start screen capture.** Select **Start mirroring** on the Mac and approve sharing on Android each time. To remove a pairing from both lists, choose **Forget** on each device.

## Build v0.3.0

Build both apps on your Mac. Run the commands from the repository root. The first build needs internet access to fetch dependencies.

### Android 11+ · screen sender

Install a JDK, Android SDK Platform 36, and Build Tools 36.0.0. Set `ANDROID_HOME` to your SDK directory.

```sh
./android/build-apk.sh
```

Transfer **`android/build/PocketPane.apk`** to your phone and open it to install. If USB debugging is configured, you can instead run `adb install -r android/build/PocketPane.apk`. Android requires the same signing key to upgrade an existing installation.

The script creates a debug-signed APK and verifies the SHA-256 digest of [ZXing Core 3.5.3](https://github.com/zxing/zxing), the library used to scan QR codes locally.

### macOS · screen viewer

Install Node.js with npm, Rust with Cargo, and Apple’s Command Line Tools (`xcode-select --install`).

```sh
npm ci
npm run tauri -- build
open src-tauri/target/release/bundle/macos/PocketPane.app
```

Allow **Local Network** access and incoming connections if macOS asks. For development, use `npm run tauri -- dev` after `npm ci`. The connection requires the Tauri desktop window, not a regular browser.

## Privacy and limits

- **View only.** The Mac displays the phone screen. It does not control the phone or stream audio.
- **Local video.** Android MediaProjection captures the screen. PocketPane sends JPEG frames over TLS and keeps the latest preview in memory without saving frames to disk.
- **Device identity.** The single-use QR contains local addresses, a temporary invitation and the Mac’s TLS certificate fingerprint. The phone pins that certificate and signs a fresh challenge using Android Keystore. The Mac stores its identity and trusted phone fingerprints in Keychain.
- **Consent.** Scan only your own Mac’s QR code and approve only requests you started. The camera is used for pairing, not screen capture.

## Troubleshooting

| Symptom | What to try |
| --- | --- |
| No **Pair new device** button | [Install v0.3.0](#download-and-install) on both devices. The older release does not support QR pairing. |
| QR or verification code expired | Cancel pairing on both devices and generate a new QR code. Check camera permission on Android. |
| Phone stays offline | Keep PocketPane open on Android and check the selected Mac. Guest networks may block devices from reaching each other. The Mac needs a reachable private IPv4 address and TCP port 47851. |
| Mac address changed | If the network blocks multicast discovery, scan a new QR code to update the saved address. |
| macOS blocks the connection | Check **System Settings → Privacy & Security → Local Network** and allow PocketPane if listed. |
| Mac is waiting for approval | Accept both the PocketPane request and Android’s separate screen-sharing prompt. |

## Development

| Source | Responsibility |
| --- | --- |
| [Android app](android/app/src/main/java/dev/pocketpane/phone/) | Java UI, QR scanning, Mac discovery, screen capture and streaming |
| [Mac backend](src-tauri/src/) | Rust/Tauri, pairing, device trust, TLS and frame reception |
| [Mac interface](src/) | React and TypeScript pairing, device list and live preview |

```sh
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
./android/build-apk.sh
```

The automated tests simulate pairing, reconnection, revocation and frame handling. Camera scanning and end-to-end mirroring still need validation on a physical Android phone and Mac.
