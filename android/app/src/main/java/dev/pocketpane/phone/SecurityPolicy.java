package dev.pocketpane.phone;

import android.app.KeyguardManager;
import android.content.Context;
import android.os.Build;
import android.os.PowerManager;
import android.view.Window;
import android.view.WindowManager;

/** Fail closed when the user or the device cannot approve an operation. */
final class SecurityPolicy {
    private SecurityPolicy() {}

    static void protectWindow(Window window) {
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        if (Build.VERSION.SDK_INT >= 31) window.setHideOverlayWindows(true);
    }

    static boolean unlocked(Context context) {
        KeyguardManager guard = context.getSystemService(KeyguardManager.class);
        PowerManager power = context.getSystemService(PowerManager.class);
        return guard != null && power != null && power.isInteractive()
            && !guard.isKeyguardLocked() && !guard.isDeviceLocked();
    }

    static boolean acceptReply(boolean pairing, int attempts, int reply) {
        return reply == 2 && (pairing ? attempts >= 1 && attempts <= 3 : attempts == 0);
    }

    static boolean protectedPackage(String name, String self) {
        return name == null || name.isEmpty() || name.equals(self) || name.equals("android")
            || name.equals("com.android.settings") || name.equals("com.android.systemui")
            || name.endsWith(".permissioncontroller") || name.endsWith(".packageinstaller")
            || name.endsWith(".credentialmanager") || name.equals("com.samsung.android.biometrics.app.setting");
    }
}
