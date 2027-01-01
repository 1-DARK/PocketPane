package dev.pocketpane.phone;

// Runs on the build host. Android window/lock and biometric behaviour needs a device.
public final class SecurityPolicyTest {
    private static void check(boolean condition, String message) {
        if (!condition) throw new AssertionError(message);
    }

    private static void rejectQr(String value) {
        try { new Pairing(value); }
        catch (IllegalArgumentException expected) { return; }
        throw new AssertionError("Invalid QR accepted");
    }

    public static void main(String[] args) {
        check(!SecurityPolicy.acceptReply(true, 0, 2), "New pairing cannot skip OTP");
        check(SecurityPolicy.acceptReply(true, 1, 2), "First OTP attempt");
        check(SecurityPolicy.acceptReply(true, 3, 2), "Last OTP attempt");
        check(!SecurityPolicy.acceptReply(true, 4, 2), "Attempt limit");
        check(!SecurityPolicy.acceptReply(true, 1, 3), "Rejected pairing");
        check(SecurityPolicy.acceptReply(false, 0, 2), "Trusted reconnection");
        check(!SecurityPolicy.acceptReply(false, 0, 3), "Revoked connection");

        String self = "dev.pocketpane.phone";
        for (String pkg : new String[]{null, "", self, "android", "com.android.systemui", "com.android.settings",
                "com.google.android.permissioncontroller", "com.android.packageinstaller",
                "com.samsung.android.biometrics.app.setting"}) {
            check(SecurityPolicy.protectedPackage(pkg, self), "Expected protected package: " + pkg);
        }
        check(!SecurityPolicy.protectedPackage("com.example.notes", self), "Ordinary launcher package");
        String prefix = "PP3|" + "1".repeat(64) + "|" + "a".repeat(32) + "|";
        check(new Pairing(prefix + "192.168.0.2,10.0.0.2").addresses.length == 2, "Private addresses");
        for (String bad : new String[]{"", "127.0.0.1", "8.8.8.8", "169.254.1.1", "localhost", "10.1.2.999",
                "192.168.0.1,1.1.1.1", "10.0.0.1:443", "10.0.0.1,".repeat(12) + "10.0.0.2"}) rejectQr(prefix + bad);
        rejectQr(prefix + "0".repeat(500));
        rejectQr("PP3|bad|short|10.0.0.2");
        System.out.println("Android pairing and control policy checks passed.");
    }
}
