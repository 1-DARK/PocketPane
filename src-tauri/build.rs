fn main() {
    println!("cargo:rerun-if-changed=android/LauncherIcons.java");
    println!("cargo:rerun-if-changed=android/build-icons.sh");
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT", "JAVA_HOME"] {
        println!("cargo:rerun-if-env-changed={key}");
    }
    let icons = std::process::Command::new("bash")
        .arg("android/build-icons.sh")
        .status()
        .expect("Could not run Android icon helper build");
    assert!(
        icons.success(),
        "Install a JDK and Android SDK 36 with Build Tools 36.0.0 to build the USB icon helper"
    );
    tauri_build::build();
}
