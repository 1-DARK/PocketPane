# PocketPane

PocketPane mirrors an Android phone’s screen to a Mac over the phone’s Wi-Fi hotspot. Sharing starts only after you approve it on the phone. The stream stays on the local network; no account or cloud relay is required.

**Current scope:** Android 11 or newer and a Mac. Screen mirroring is view-only: remote mouse and keyboard input are not supported.

## Quick start

Build the [Android companion](#build-the-android-companion) and [start the Mac app](#run-the-mac-app), then:

1. Install `android/build/PocketPane.apk` on your phone and open **PocketPane**.
2. Turn on the phone’s personal hotspot, then join it from the Mac’s Wi-Fi settings.
3. On the Mac, open PocketPane and click **Connect to phone**. If automatic discovery fails, choose **Enter phone address manually** and enter the hotspot address displayed in the Android app.
4. On Android, review the incoming request, tap **Share screen**, and confirm the Android screen-sharing prompt.
5. To end the session, click **Disconnect** on the Mac, tap **Stop sharing** on Android, or use Android’s screen-sharing controls.

## Build the Android companion

You’ll need a JDK and the Android SDK with **Android Platform 36** and **Build Tools 36.0.0**. Set `ANDROID_HOME` to your Android SDK directory, then run from the repository root:

```sh
./android/build-apk.sh
```

The script writes a locally signed debug APK to `android/build/PocketPane.apk`. Build outputs are not checked into Git. Transfer the APK to your phone and open it to install, or use `adb install android/build/PocketPane.apk` if you have ADB and USB debugging configured.

## Run the Mac app

You’ll need Node.js with npm, Rust with Cargo, and Apple’s Command Line Tools (`xcode-select --install`).

```sh
npm ci
npm run tauri -- dev
```

Run PocketPane in the Tauri window, not in a regular browser. If macOS prompts for **Local Network** access, allow it so the app can reach the phone.

To build a standalone `.app` bundle:

```sh
npm run tauri -- build
```

The bundle is written to `src-tauri/target/release/bundle/macos/PocketPane.app`.

## How it works

```text
Android MediaProjection → JPEG frames over local TLS → Rust/Tauri receiver → React preview
```

- [`android/app/src/main/java/dev/pocketpane/phone/`](android/app/src/main/java/dev/pocketpane/phone/) — Java companion that handles approval, captures the screen, and streams JPEG frames.
- [`src-tauri/src/hotspot.rs`](src-tauri/src/hotspot.rs) — Mac backend that locates the hotspot gateway, connects to the phone, and keeps the latest frame in memory.
- [`src/main.tsx`](src/main.tsx) — React interface for connecting, viewing the screen, and ending the session.

## Privacy and trust

Use a private hotspot you control. TLS encrypts the connection, but the Mac accepts the phone’s self-signed certificate without independently verifying the phone’s identity. Approve only requests you initiated. PocketPane asks for approval on the phone for each connection and does not save frames to disk.

## Troubleshooting

- **Phone not found:** Keep PocketPane open on Android, verify the Mac is connected to that phone’s hotspot, and try the address shown in the Android app.
- **Connection blocked on the Mac:** Check **System Settings → Privacy & Security → Local Network** and allow PocketPane if it’s listed.
- **No preview yet:** Confirm both the PocketPane request and Android’s system screen-sharing prompt.

## Development checks

```sh
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
./android/build-apk.sh
```
