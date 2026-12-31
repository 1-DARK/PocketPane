# PocketPane

**Share your Android screen. View it on your Mac.**

PocketPane is a two-app project for mirroring an Android phone’s screen to a Mac over the phone’s Wi-Fi hotspot. The **Android app shares** the screen after you approve it; the **Mac app displays** it. No account or cloud relay is required.

## Which app goes where?

| App | Install on | What it does | Build output |
| --- | --- | --- | --- |
| **PocketPane for Android** | Android 11 or newer | Receives the connection request, asks for permission, and shares the phone screen. | [`android/build/PocketPane.apk`](#1-build-and-install-pocketpane-for-android) |
| **PocketPane for Mac** | macOS | Connects to the phone and displays its screen in a desktop window. | [`src-tauri/target/release/bundle/macos/PocketPane.app`](#2-build-and-open-pocketpane-for-mac) |

You need **both apps**. Download them from GitHub or build them from source using the instructions below.

## Download and install

Download PocketPane **v0.1.0** below. No GitHub account is needed. If a direct download doesn’t start, open the [v0.1.0 release page](https://github.com/1-DARK/PocketPane/releases/tag/v0.1.0) in your browser and choose the file under **Assets**.

| Platform | Download | Install |
| --- | --- | --- |
| **Android 11+** | [Download APK](https://github.com/1-DARK/PocketPane/releases/download/v0.1.0/PocketPane.apk) | Open `PocketPane.apk` on your phone and follow the prompts. This is a debug-signed APK. |
| **Apple Silicon Mac (M-series)** | [Download Mac app](https://github.com/1-DARK/PocketPane/releases/download/v0.1.0/PocketPane-macOS-arm64.zip) | Unzip the download and move `PocketPane.app` to Applications. |

The Mac app is not notarized. If macOS blocks it on first launch and you trust the download, go to **System Settings → Privacy & Security** and choose **Open Anyway** if offered.

Once both apps are installed, follow [Connect and share](#3-connect-and-share).

## 1. Build and install PocketPane for Android

On your Mac, install a JDK and the Android SDK with **Android Platform 36** and **Build Tools 36.0.0**. Point `ANDROID_HOME` to your SDK, then run this from the repository root:

```sh
./android/build-apk.sh
```

1. Transfer `android/build/PocketPane.apk` to your Android phone.
2. Open the APK on the phone and complete installation. If Android asks to allow installs from that source, enable it only for the app you’re using to open the APK.
3. Launch **PocketPane** on the phone and leave it open.

The script produces a debug-signed APK. If USB debugging is already configured, you can install it with `adb install android/build/PocketPane.apk` instead.

## 2. Build and open PocketPane for Mac

Install Node.js with npm, Rust with Cargo, and Apple’s Command Line Tools (`xcode-select --install`). From the repository root, run:

```sh
npm ci
npm run tauri -- build
```

Open `src-tauri/target/release/bundle/macos/PocketPane.app` in Finder, or run:

```sh
open src-tauri/target/release/bundle/macos/PocketPane.app
```

If macOS asks for **Local Network** access, allow it so PocketPane can reach the phone. For development, run `npm run tauri -- dev` after `npm ci`. The desktop connection works in the Tauri app, not in a regular browser.

## 3. Connect and share

1. **Android:** Turn on the phone’s personal hotspot and open PocketPane.
2. **Mac:** Join that hotspot in Wi-Fi settings. Open PocketPane and click **Connect to phone**.
3. **Android:** Review the incoming request, tap **Share screen**, then confirm Android’s system screen-sharing prompt.
4. **Mac:** The phone screen appears in the PocketPane window. To end the session, click **Disconnect** on the Mac or **Stop sharing** on Android. You can also stop from Android’s system screen-sharing controls.

If automatic discovery fails, select **Enter phone address manually** in the Mac app and enter the hotspot address displayed in the Android app.

## What it does today

- **View-only mirroring.** You can see the Android screen on your Mac, but the Mac’s mouse and keyboard do not control the phone.
- **Local streaming.** Android’s MediaProjection API captures the screen. The Android app sends JPEG frames over TLS, the Rust/Tauri backend receives them, and the React UI displays the latest frame. PocketPane does not save frames to disk.
- **Phone-side consent.** Each connection requires approval on the phone. Use a private hotspot you control: TLS encrypts the stream, but the Mac accepts the phone’s self-signed certificate without independently verifying the phone’s identity. Approve only requests you initiated.

## Troubleshooting

| Problem | What to check |
| --- | --- |
| The Mac can’t find the phone | Confirm that the Mac joined the phone’s hotspot and that PocketPane is open on Android. Try the phone address manually. |
| macOS blocks the connection | Check **System Settings → Privacy & Security → Local Network** and allow PocketPane if it’s listed. |
| The Mac is waiting for approval | Check the PocketPane request on the phone and accept Android’s separate screen-sharing prompt. |

## Project layout

| Path | Purpose |
| --- | --- |
| [`android/app/src/main/java/dev/pocketpane/phone/`](android/app/src/main/java/dev/pocketpane/phone/) | Android app: approval, capture, and streaming. |
| [`src-tauri/`](src-tauri/) | Mac app backend: hotspot discovery, session handling, and frame reception. |
| [`src/`](src/) | Mac app interface built with React and TypeScript. |

### Development checks

```sh
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
./android/build-apk.sh
```
