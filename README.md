# PocketPane

**Mirror your Android screen on an Apple Silicon Mac over Wi-Fi or a hotspot.** Pair once, then choose when to share. No account, cloud relay, or internet connection is needed while mirroring.

**[PocketPane v0.8.2](https://github.com/1-DARK/PocketPane/releases/tag/v0.8.2)** redesigns both apps and adds a searchable icon grid to [Independent apps](#independent-apps). Keep your Mac on the phone’s hotspot for internet while app windows use USB. No companion APK is needed for this mode.

## Download and install

**Audio fix (v0.8.2):** Independent apps can now play app audio on the Mac (Android 13+; some apps block capture). **Security update (v0.8.1):** The Android signing key has been rotated using Android’s signed certificate history. The APK no longer requests package-installation privileges, and the Mac asks for explicit consent before USB discovery. The Android in-app installer in v0.8.0 and earlier will reject the new signer; install the APK below with Android’s system installer instead, without uninstalling. Physical upgrade testing is pending. A reported Play Protect warning is unresolved. Do not disable protections or install a flagged APK. See [update instructions](#in-app-updates).

| Platform | Download | Install |
| --- | --- | --- |
| Android 11+ | [Download APK](https://github.com/1-DARK/PocketPane/releases/download/v0.8.2/PocketPane.apk) | Production-signed companion for mirroring only. If Play Protect warns or blocks installation, stop. Independent apps does not require this APK. |
| Apple Silicon Mac | [Download Mac ZIP](https://github.com/1-DARK/PocketPane/releases/download/v0.8.2/PocketPane-macOS-arm64.zip) | Unzip and move `PocketPane.app` to Applications. The app is ad-hoc signed, not notarized, so macOS may block first launch. |

If a direct download fails, choose the APK or ZIP under **Assets** on the [release page](https://github.com/1-DARK/PocketPane/releases/tag/v0.8.2). The `.tar.gz` and `latest.json` files are for the updater.

[Independent apps](#independent-apps) · [Pair for mirroring](#pair-your-devices) · [Troubleshooting](#troubleshooting) · [Build from source](#build-v082)

![PocketPane on Mac with separate USB apps and wireless mirroring options](docs/previews/mac-home.png)

*Design preview with an example code. Your Mac generates a new code for each pairing.*

## Independent apps

Use **Independent apps** on an Apple Silicon Mac to request a separate Android display for an app such as WhatsApp. This is different from **Start mirroring**, which shows the physical phone screen. You don’t need to open the PocketPane APK for Independent Mode. The Android apps still run on your phone and use the same accounts and data.

**Galaxy A14 5G · Android 15 · USB + optional personal hotspot**

The phone can stay on mobile data. Enable **Mobile Hotspot** and join it from your Mac’s Wi-Fi menu for internet. Independent app windows travel over the USB data cable, not through the hotspot. No router, USB tethering, Wireless debugging, IP address or Android APK is needed. After installing the tools, the USB connection works offline (individual apps may still need internet).

1. Click **Open independent apps** in the v0.8.2 Mac app and choose **Install tools**. PocketPane downloads [scrcpy 5.2 and ADB](https://github.com/Genymobile/scrcpy/releases/tag/v5.2) from Genymobile, verifies the pinned SHA-256 digest and extracts the tools into the app’s Application Support folder. No Homebrew installation is needed.
2. On Samsung, go to **Settings → About phone → Software information**, tap **Build number** seven times and confirm on the phone. Open **Settings → Developer options → USB debugging** and enable it if permitted.
3. Connect the unlocked phone to your Mac with a USB data cable. Review the authorization prompt on your phone and approve only your own Mac. Keep the cable connected.
4. Review the USB access notice and choose **Start USB session**. Leave **Always allow** unchecked on the phone. Wait for your phone under **USB devices**. PocketPane refreshes the list automatically and ignores network ADB connections.
5. Choose **Load apps** beside your phone, search for **WhatsApp** and press Enter. You can use ⌘F to search again in PocketPane. Close the app window when finished. Save work first: closing a virtual display can end the app’s task.

![Independent apps grid with sample launcher icons and names](docs/previews/mac-apps.png)

*Preview uses sample data. Live icon retrieval has not yet been verified on the Galaxy A14 5G. If a phone cannot supply an icon, you can still launch the app by name.*

**What to expect:** Each launch requests a new virtual display with mouse and keyboard input. Audio and automatic clipboard syncing are disabled. Up to three windows can be requested, but start with one on the A14. Samsung firmware, available video encoders and app policies may limit this. Android can reuse an existing task on the physical screen or block secondary displays. PocketPane does not force-stop the app or fall back to physical-screen mirroring. If WhatsApp was already open, close it yourself before retrying.

**Security:** ADB gives a trusted computer broad debugging access, separate from PocketPane’s view-only and Accessibility controls. Independent Mode starts a temporary scrcpy server on the authorized device. **Load apps** also runs a temporary icon reader over the authorized USB connection. It asks Android for launcher artwork, returns PNGs to the Mac and removes the helper on normal exit. No companion APK or online icon service is needed. Closing the app windows does **not** revoke ADB trust. Turn off USB debugging when finished. **Revoke USB debugging authorizations** clears all previously authorized computers. If you previously paired wirelessly, forget the Mac separately in Wireless debugging settings. For a shared or untrusted computer, use regular mirroring instead.

## Pair your devices

Connect both devices to the same private Wi-Fi network, or join one device’s hotspot from the other. Open PocketPane on both devices.

| Step | On your Mac | On your Android phone |
| --- | --- | --- |
| 1. Scan | Click **Pair new device**. The QR code is valid for two minutes. | Tap **Scan QR code**, allow camera access, and scan the code on your Mac. |
| 2. Verify | A six-digit code replaces the QR code. | Enter the code and tap **Verify and pair**. You have 60 seconds and three attempts. |
| 3. Mirror | Under **Screen mirroring**, click **Start mirroring** beside your online phone. | Choose **Share screen · view only** or [allow control](#control-android-apps), then confirm Android’s system prompt. |
| 4. Stop | Click **Disconnect**. | Alternatively, tap **Stop sharing** or use Android’s screen-sharing controls. |

### Reconnect a saved device

The next time you open both apps, Android looks for the last selected Mac using Bonjour/mDNS and its saved address. If you paired more than one Mac, select the one you want under **Paired Macs** on Android.

**Reconnecting does not start screen capture.** Select **Start mirroring** on the Mac and approve sharing on Android each time. To remove a pairing from both lists, choose **Forget** on each device.

## Control Android apps

1. On Android, tap **Set up optional Mac controls**. Review the disclosure, then enable **PocketPane controls** in Android Accessibility settings. You can turn it off there at any time. If your device restricts accessibility services, view-only sharing remains available.
2. On your paired Mac, click **Start mirroring**. On Android choose **Share screen and allow control** and review the paired Mac’s identifier. In v0.7.0, tap **Verify identity** and use a strong biometric or your phone’s PIN, password or pattern in Android’s system prompt. Then approve screen sharing. Only allow a Mac you trust: it can act on your behalf. View-only sharing does not require biometric verification, share the app list or accept input.
3. The Mac shows launchable apps alongside the phone screen. Search for a name, choose a result with ↑/↓ and press **Enter**, or click its icon. Use the refresh button after installing or removing apps.

| Mac input | Android action |
| --- | --- |
| ⌘F | Focus app search |
| Click, drag, scroll | Tap or swipe inside the mirrored app |
| Click a standard text field and type | Enter text on Android 13+; Enter and Backspace work in supported fields |
| Esc / Control+H with the screen focused | Back / Home |

Only apps exposed by Android’s launcher query are listed. App launches and remote input depend on Android and the foreground app. Handle system prompts and private fields on the phone. Android 11–12 support gestures but not direct keyboard text entry. Stop sharing, disconnect, or turn off the phone display to end control. Reconnecting requires fresh approval.

## Android appearance

When not pairing or sharing, tap **Appearance** below **My devices**. Choose **System** (default) to follow Android’s light and dark modes, or select **Light** or **Dark** to keep PocketPane in that mode across launches. This setting changes only the companion app, not the screen you mirror.

## In-app updates

End active sessions before updating. Keep the existing apps installed. Do not uninstall to work around a signing or security warning.

Both apps check GitHub Releases on startup. You can also select **Check for updates** when not pairing or mirroring. Checks and downloads need internet access; offline mirroring does not. Neither app installs silently.

- **Mac:** Choose **Update and restart**. PocketPane verifies the signed archive and its version before replacing the app. The updater signature is separate from Apple notarization.
- **Android (v0.8.1):** PocketPane only checks the version and links to the official release page. It no longer requests permission to install packages. The v0.8.0 and earlier in-app installers require an exact signer match and will reject a rotated key. Open the official APK with Android’s system installer and choose **Update**. The signed certificate history is designed to preserve data on Android 11+; physical upgrade testing is pending. Stop on any warning. No Android installation is required for Independent apps.

An in-place update is designed to retain pairings. macOS may ask for Keychain access again.

## Build v0.8.2

For Independent Mode, only the Mac build is required. For regular mirroring, build both apps on your Mac. Run the commands from the repository root. The first build needs internet access to fetch dependencies.

### Android 11+ · screen sender

Install a JDK, Android SDK Platform 36, and Build Tools 36.0.0. Set `ANDROID_HOME` to your SDK directory.

```sh
./android/build-apk.sh
```

This builds an **unsigned** `android/build/aligned.apk` and runs security policy tests without generating or accessing a signing key. Sign personal development builds with your own separate credentials; they cannot update the published app. The script verifies the SHA-256 digest of [ZXing Core 3.5.3](https://github.com/zxing/zxing), used to scan QR codes locally.

### macOS · screen viewer

Install Node.js with npm, Rust with Cargo, Apple’s Command Line Tools (`xcode-select --install`), and the JDK and Android SDK listed above. The source build compiles a small icon reader into the Mac app. Users of the packaged Mac app do not need these build tools.

```sh
npm ci
npm run tauri -- build
open src-tauri/target/release/bundle/macos/PocketPane.app
```

Allow **Local Network** access and incoming connections if macOS asks. For development, use `npm run tauri -- dev` after `npm ci`. The connection requires the Tauri desktop window, not a regular browser.

## Privacy and limits

### Android protections in v0.7.0

- **Per-session approval:** Android verifies the phone user before control and ties that approval to the current request. If no supported authentication method is available, use view-only sharing. PocketPane never receives your biometric data or lock credential.
- **Lock to stop:** Locking the phone or switching off its display ends both view-only and control sessions. Unlocking does not restart sharing.
- **Pairing and privacy:** The app requires a code exchange for new pairings and uses TLS 1.3 with the pinned Mac certificate. Android protects the QR scanner, pairing and approval windows against screenshots. The app filters obscured touches and requests that Android 12+ hide third-party overlays. Backup and device-transfer exclusions keep pairing preferences local.
- **Scope:** These controls apply to the PocketPane APK. They do **not** restrict a Mac separately authorized for [Independent apps](#independent-apps) through Android debugging. Disable debugging and revoke the pairing on the phone when finished.

### Regular mirroring

- **Optional control.** In an approved control session, app names, launcher IDs and icons travel over the paired TLS connection. The Mac discards the list on disconnect. PocketPane does not request access to the Android view hierarchy or read text-field contents. Audio is not streamed.
- **Local video.** Android MediaProjection captures the screen. PocketPane sends JPEG frames over TLS and keeps the latest preview in memory without saving frames to disk.
- **Device identity.** The single-use QR contains local addresses, a temporary invitation and the Mac’s TLS certificate fingerprint. The phone pins that certificate and signs a fresh challenge using Android Keystore. The Mac stores its identity and trusted phone fingerprints in Keychain.
- **Consent.** Scan only your own Mac’s QR code and approve only requests you started. The camera is used for pairing, not screen capture.

## Troubleshooting

| Symptom | What to try |
| --- | --- |
| No authorized device in Independent Mode | Unlock the phone, check USB debugging and the authorization prompt, try another data cable and click **Refresh**. If device policy disables debugging, do not bypass it. |
| An independent window is blank or closes immediately | Try a single non-protected app with the phone unlocked. Secure content and apps that do not support secondary displays may not work. |
| No **Pair new device** button | Use the same version on both devices. Versions before v0.3.0 do not support QR pairing. |
| Screen appears without an app list | Check that both apps are v0.6.0 or later, enable PocketPane controls on Android, then disconnect and start a new session with control allowed. |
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

The Android build runs host-side checks for QR validation, mandatory OTP exchange and protected package filtering. The Rust tests simulate pairing, reconnection, revocation, concurrent input and frame handling. Test camera scanning, app launching, gestures, keyboard input, lock and revocation on a physical Android phone and Mac before distributing a build.

### Packaging future releases (maintainers)

1. Bump the stable `X.Y.Z` version in npm, Cargo, `src-tauri/tauri.conf.json` and `android/build-apk.sh`. Increment Android’s integer version code for every release. Refresh the lockfiles.
2. Back up `~/.tauri/pocketpane.key` (Mac updater), `~/.tauri/pocketpane-release.p12` (Android production), `~/.tauri/pocketpane-signing.lineage` (rotation proof) and `~/.tauri/pocketpane-android.keystore` (legacy, recovery only) in secure offline storage. Back up the two Keychain items under `dev.pocketpane.signing.android` (accounts `release` and `legacy`) separately in a secure password manager. Never commit these files or passwords. Retire any older unprotected backups.
3. Run `npm ci` then `npm run package:release` on an Apple Silicon Mac. `./android/build-apk.sh --release` signs with the production key via Keychain and verifies the pinned production certificate and rotation history. Secure build systems may override `POCKETPANE_ANDROID_KEYSTORE`, `POCKETPANE_ANDROID_LINEAGE` and `POCKETPANE_ANDROID_KEYSTORE_PASSWORD`. The APK must be non-debuggable and must not request package installation. Test an in-place upgrade from v0.8.0, including saved pairings, and investigate any Play Protect warning before publishing. The Mac updater signature is verified separately.
4. Attach **all four files** from `release/vX.Y.Z/` to the matching GitHub release: `PocketPane.apk`, `PocketPane-macOS-arm64.zip`, `PocketPane.app.tar.gz`, and `latest.json`. Publish it as the latest stable release only after testing. The ZIP is for manual installs; the signed tarball is for the Mac updater. The manifest contains its signature and the Android APK checksum and version code.
5. Verify `https://github.com/1-DARK/PocketPane/releases/latest/download/latest.json` and test updating both devices from the previous version. Do not rename or replace assets after publication.
