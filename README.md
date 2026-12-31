# PocketPane

**Mirror your Android screen on an Apple Silicon Mac over Wi-Fi or a hotspot.** Pair once, then choose when to share. No account, cloud relay, or internet connection is needed while mirroring.

## Download and install

**[PocketPane v0.6.0](https://github.com/1-DARK/PocketPane/releases/tag/v0.6.0)** adds [Android app search and control](#control-android-apps), [dark mode on Android](#android-appearance), and [in-app updates](#in-app-updates).

**Upgrading from v0.3.0?** Install both files below once without uninstalling the old apps. Future releases can be installed from inside PocketPane.

| Platform | Download | Install |
| --- | --- | --- |
| Android 11+ | [Download APK](https://github.com/1-DARK/PocketPane/releases/download/v0.6.0/PocketPane.apk) | Open the debug-signed APK on your phone and follow the prompts. |
| Apple Silicon Mac | [Download Mac ZIP](https://github.com/1-DARK/PocketPane/releases/download/v0.6.0/PocketPane-macOS-arm64.zip) | Unzip and move `PocketPane.app` to Applications. The app is ad-hoc signed, not notarized, so macOS may block first launch. |

If a direct download fails, choose the APK or ZIP under **Assets** on the [release page](https://github.com/1-DARK/PocketPane/releases/tag/v0.6.0). The `.tar.gz` and `latest.json` files are for the updater.

[Pair your devices](#pair-your-devices) · [Troubleshooting](#troubleshooting) · [Build from source](#build-v060)

![PocketPane design preview: the Mac displays a six-digit code and Android shows Verify and pair](docs/pairing.svg)

*Design preview with an example code. Your Mac generates a new code for each pairing.*

## Pair your devices

Connect both devices to the same private Wi-Fi network, or join one device’s hotspot from the other. Open PocketPane on both devices.

| Step | On your Mac | On your Android phone |
| --- | --- | --- |
| 1. Scan | Click **Pair new device**. The QR code is valid for two minutes. | Tap **Scan QR code**, allow camera access, and scan the code on your Mac. |
| 2. Verify | A six-digit code replaces the QR code. | Enter the code and tap **Verify and pair**. You have 60 seconds and three attempts. |
| 3. Mirror | In **My devices**, click **Start mirroring** beside your online phone. | Choose **Share screen · view only** or [allow control](#control-android-apps), then confirm Android’s system prompt. |
| 4. Stop | Click **Disconnect**. | Alternatively, tap **Stop sharing** or use Android’s screen-sharing controls. |

### My devices

![Design preview of My devices on macOS: an online phone is ready to mirror and an offline phone remains saved](docs/my-devices.svg)

The next time you open both apps, Android looks for the last selected Mac using Bonjour/mDNS and its saved address. If you paired more than one Mac, select the one you want under **My devices** on Android.

**Reconnecting does not start screen capture.** Select **Start mirroring** on the Mac and approve sharing on Android each time. To remove a pairing from both lists, choose **Forget** on each device.

## Control Android apps

1. On Android, tap **Set up optional Mac controls**. Review the disclosure, then enable **PocketPane controls** in Android Accessibility settings. You can turn it off there at any time. If your device restricts accessibility services, view-only sharing remains available.
2. On your paired Mac, click **Start mirroring**. On Android choose **Share screen and allow control**, review the paired Mac’s identifier, and approve full-screen sharing. Only allow a Mac you trust: it can act on your behalf. The view-only option does not share the app list or accept input.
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

Install the first updater-enabled release manually on **both devices**, without uninstalling the old apps. On Mac, replace the existing copy in Applications. On Android, open the APK and choose **Update**. Android requires the same signing certificate; independently built APKs with a different key cannot update the published app in place.

Both apps check GitHub Releases on startup. You can also select **Check for updates** below **My devices** when not pairing or mirroring. Checks and downloads need internet access; offline mirroring does not. Neither app installs silently.

- **Mac:** Choose **Update and restart**. PocketPane verifies the signed archive and its version before replacing the app. The updater signature is separate from Apple notarization.
- **Android:** Choose **Update to …**. If prompted, allow PocketPane as an installation source in Android settings, return and tap Update again. PocketPane checks the APK digest, package name, version and installed signing identity. Confirm the update in Android’s installer.

An in-place update is designed to retain pairings. macOS may ask for Keychain access again.

## Build v0.6.0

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

- **Optional control.** In an approved control session, app names, launcher IDs and icons travel over the paired TLS connection. The Mac discards the list on disconnect. PocketPane does not request access to the Android view hierarchy or read text-field contents. Audio is not streamed.
- **Local video.** Android MediaProjection captures the screen. PocketPane sends JPEG frames over TLS and keeps the latest preview in memory without saving frames to disk.
- **Device identity.** The single-use QR contains local addresses, a temporary invitation and the Mac’s TLS certificate fingerprint. The phone pins that certificate and signs a fresh challenge using Android Keystore. The Mac stores its identity and trusted phone fingerprints in Keychain.
- **Consent.** Scan only your own Mac’s QR code and approve only requests you started. The camera is used for pairing, not screen capture.

## Troubleshooting

| Symptom | What to try |
| --- | --- |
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

The automated tests simulate pairing, reconnection, revocation, concurrent input and frame handling. Test camera scanning, app launching, gestures, keyboard input, lock and revocation on a physical Android phone and Mac before distributing a build.

### Packaging future releases (maintainers)

1. Bump the stable `X.Y.Z` version in npm, Cargo, `src-tauri/tauri.conf.json` and `android/build-apk.sh`. Increment Android’s integer version code for every release. Refresh the lockfiles.
2. Keep the original private signing files outside the repository and back them up securely. `npm run package:release` uses `~/.tauri/pocketpane.key` and `~/.tauri/pocketpane-android.keystore` by default. You can supply file paths using `TAURI_SIGNING_PRIVATE_KEY` and `POCKETPANE_ANDROID_KEYSTORE`. Never regenerate these keys for an existing distribution.
3. Run `npm ci` then `npm run package:release` on an Apple Silicon Mac. The packaging check verifies the Android certificate and the Mac updater signature against the pinned public key. The Android certificate is the existing debug signing identity; protect it like a release credential.
4. Attach **all four files** from `release/vX.Y.Z/` to the matching GitHub release: `PocketPane.apk`, `PocketPane-macOS-arm64.zip`, `PocketPane.app.tar.gz`, and `latest.json`. Publish it as the latest stable release only after testing. The ZIP is for manual installs; the signed tarball is for the Mac updater. The manifest contains its signature and the Android APK checksum and version code.
5. Verify `https://github.com/1-DARK/PocketPane/releases/latest/download/latest.json` and test updating both devices from the previous version. Do not rename or replace assets after publication.
