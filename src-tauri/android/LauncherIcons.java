package dev.pocketpane.usb;

import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.os.Looper;
import android.util.Base64;
import java.io.ByteArrayOutputStream;

/** One-shot USB helper. No installed package, network connection or persistent service. */
public final class LauncherIcons {
    private static final int SIZE = 96;

    public static void main(String[] packages) throws Exception {
        if (Looper.myLooper() == null) Looper.prepareMainLooper();
        // app_process has no Application. Obtain the framework context in this
        // process, then use the shell identity for package-manager requests.
        Class<?> thread = Class.forName("android.app.ActivityThread");
        Object instance = thread.getMethod("systemMain").invoke(null);
        Context system = (Context) thread.getMethod("getSystemContext").invoke(instance);
        Context shell = system.createPackageContext("com.android.shell", 0);
        PackageManager pm = shell.getPackageManager();
        Bitmap bitmap = Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888);
        Canvas canvas = new Canvas(bitmap);
        ByteArrayOutputStream png = new ByteArrayOutputStream();
        for (String id : packages) {
            try {
                Intent launch = pm.getLaunchIntentForPackage(id);
                Drawable icon = launch == null ? pm.getApplicationIcon(id) : pm.getActivityIcon(launch);
                bitmap.eraseColor(0);
                icon.setBounds(0, 0, SIZE, SIZE);
                icon.draw(canvas);
                png.reset();
                if (bitmap.compress(Bitmap.CompressFormat.PNG, 100, png) && png.size() <= 49152) {
                    System.out.println("ICON " + id + " " + Base64.encodeToString(png.toByteArray(), Base64.NO_WRAP));
                }
            } catch (PackageManager.NameNotFoundException | RuntimeException ignored) {
                // A removed app or unsupported drawable should not break the grid.
            }
        }
        System.out.flush();
        System.exit(0);
    }
}
