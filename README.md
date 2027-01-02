# PocketPane

Use Android apps on an Apple Silicon Mac over USB, or mirror your phone over Wi‑Fi. Sessions stay local—no account or cloud relay required.

[Download](#download) · [Independent Apps](#independent-apps) · [Screen mirroring](#screen-mirroring) · [Build from source](#build-from-source)

## Download

Latest release: [v0.10.2](https://github.com/1-DARK/PocketPane/releases/tag/v0.10.2)

| Platform | Download | Setup |
| --- | --- | --- |
| Apple Silicon Mac | [Mac ZIP](https://github.com/1-DARK/PocketPane/releases/download/v0.10.2/PocketPane-macOS-arm64.zip) | Unzip and move `PocketPane.app` to Applications. The app is ad-hoc signed, not notarized. |
| Android 11+ | [Android APK](https://github.com/1-DARK/PocketPane/releases/download/v0.10.2/PocketPane.apk) | Optional companion for screen mirroring. **If Play Protect warns or blocks installation, stop.** |

**Updating?** On Mac, use **Check for updates** (under **Settings** in v0.10.0 and later). On Android, use the system installer to update the official APK without uninstalling. The in-app installer in v0.8.0 and earlier rejects the signing key introduced in v0.8.1. Android’s signing history is designed to preserve existing data; an in-place upgrade hasn’t been verified on hardware.

## Independent Apps

Open supported Android apps in their own virtual displays and control them with your Mac’s mouse and keyboard. **No Android APK, Accessibility permission, or wireless debugging required.** Your Mac can stay connected to the phone’s hotspot for internet while app traffic uses USB.

1. Enable **USB debugging** in Android’s **Developer options**. On Samsung, tap **Build number** seven times under **Settings → About phone → Software information** to reveal Developer options.
2. Connect the unlocked phone with a USB data cable. Approve only your own Mac on the phone and leave **Always allow** unchecked.
3. On Mac, choose **Independent apps → Install tools** (first time only). Then choose **Start USB session → Load apps**.
4. Search for an app by name and open it. On Android 13+, **Play phone audio on this Mac** forwards supported audio over USB.

On Macs with WebCodecs video support, apps open in tabs beside the launcher. Press **⌘F** to search, **⌘1–3** to switch tabs, or use **Focus mode** to hide the launcher. Use **Open in separate windows** if the built-in viewer doesn’t work for your setup or you prefer separate windows.

Apps still run on your phone and share its accounts and data. Some apps block secondary displays or audio capture. Audio forwarding is phone-wide, not isolated per app. Android may still show its on-screen keyboard or ask you to handle system prompts on the phone.

USB debugging grants broad device access. When finished, close the session and turn off USB debugging. To remove saved trust, use **Revoke USB debugging authorizations** in Android Developer options.

## Screen mirroring

Use the optional Android companion to show the phone’s physical screen over Wi‑Fi or a hotspot. Mirroring does not forward audio.

1. Connect both devices to the same private network and open PocketPane on both.
2. On Mac, open **Screen mirroring** and choose **Enable Wi-Fi mirroring**. For a new phone, choose **Pair new device**, scan the QR code with PocketPane on Android, then enter the six-digit code shown on the Mac.
3. On Mac, choose **Start mirroring**. On the phone, select **Share screen · view only** and approve Android’s screen-sharing prompt.

**Optional control:** Enable **PocketPane controls** from **Set up optional Mac controls** on Android. Choose **Share screen and allow control** when starting a session and verify your identity on the phone. Direct text entry requires Android 13+. Locking the phone or turning off its display ends sharing; reconnecting does not restart it.

Wi-Fi mirroring is off when PocketPane starts. Choose **Turn off mirroring** or leave the Screen mirroring page to close the listener. USB mode does not need the listener.

Pairing uses a one-time code and TLS 1.3 with certificate pinning. Frames are not recorded to disk. To remove a saved pairing, click the trash icon beside the phone on Mac and choose **Forget** on Android.

## Troubleshooting

| Problem | Try this |
| --- | --- |
| Phone missing from USB devices | Unlock it, check the authorization prompt, and try a USB data cable. Don’t bypass Android security restrictions. |
| App display is blank or closes | Try one app at a time. Protected content and apps that don’t support secondary displays may not work. |
| Embedded tab reports an unverified ADB process | Stop the ADB server started by another Android debugging tool before retrying, or use **Open in separate windows**. PocketPane won’t stop another tool’s ADB server for you. |
| Phone stays offline for mirroring | Enable Wi-Fi mirroring on the Mac and open PocketPane on Android. Confirm both devices are on the same private network and allow Local Network access on macOS if prompted. |
| QR code expired or Mac address changed | Cancel pairing and generate a new QR code. |

## Build from source

Install Node.js, Rust, Apple’s Command Line Tools, a JDK, Android SDK Platform 36, and Build Tools 36.0.0. Set `ANDROID_HOME` to your SDK directory. The Mac build uses the Android SDK to compile its bundled USB icon reader.

```sh
npm ci
npm run tauri -- dev                  # Run the Mac app locally
npm run tauri -- build                # Build the Mac app
cargo test --manifest-path src-tauri/Cargo.toml
./android/build-apk.sh                # Build an unsigned Android companion
```

Maintainers: see [release and signing instructions](docs/releasing.md).
