package dev.pocketpane.phone;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.os.Build;
import android.util.Base64;
import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import org.json.JSONArray;
import org.json.JSONObject;

/** Only created after both local control consent and successful MediaProjection setup. */
final class RemoteSession {
    private final MacClient.Session owner;
    private final Context context;
    volatile Map<String, ComponentName> apps = new HashMap<>();

    RemoteSession(Context context, MacClient.Session owner) {
        this.context = context.getApplicationContext();
        this.owner = owner;
    }
    boolean live() {
        return owner == MacClient.INSTANCE.current() && owner.remote == this && owner.sharing;
    }
    void stop() { owner.finish(3); }
    boolean permits(String pkg) {
        if (pkg == null || pkg.equals(context.getPackageName()) || pkg.equals("com.android.settings")
                || pkg.equals("com.android.systemui") || pkg.endsWith(".permissioncontroller")
                || pkg.endsWith(".packageinstaller")) return false;
        for (ComponentName app : apps.values()) if (pkg.equals(app.getPackageName())) return true;
        return false;
    }

    // Commands run in wire order. Never execute queued gestures on another session.
    void receive(byte[] bytes) throws Exception {
        JSONObject command = new JSONObject(new String(bytes, StandardCharsets.UTF_8));
        if (!live()) return;
        if ("refresh".equals(command.getString("action"))) { catalog(); return; }
        FutureTask<String> task = new FutureTask<>(() -> RemoteControl.apply(this, command));
        MacClient.INSTANCE.main.post(task);
        String problem;
        try { problem = task.get(2, TimeUnit.SECONDS); }
        finally { task.cancel(false); }
        if (!problem.isEmpty() && live()) owner.metadata(6, problem.getBytes(StandardCharsets.UTF_8));
    }

    void catalog() {
        try {
            PackageManager manager = context.getPackageManager();
            Intent launcher = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
            List<ResolveInfo> found = manager.queryIntentActivities(launcher, 0);
            Map<String, ComponentName> allowed = new HashMap<>();
            JSONArray list = new JSONArray();
            int iconBudget = 3 * 1024 * 1024;
            for (ResolveInfo entry : found) {
                if (!live()) return;
                if (entry.activityInfo == null || !entry.activityInfo.exported || !entry.activityInfo.enabled) continue;
                ComponentName component = new ComponentName(entry.activityInfo.packageName, entry.activityInfo.name);
                String id = component.flattenToShortString();
                if (id.length() > 512 || allowed.containsKey(id) || component.getPackageName().equals(context.getPackageName())) continue;
                String label = entry.loadLabel(manager).toString();
                String icon = iconBudget > 0 ? icon(manager, entry) : "";
                iconBudget -= icon.length();
                list.put(new JSONObject().put("id", id).put("name", label.substring(0, Math.min(96, label.length()))).put("icon", icon));
                allowed.put(id, component);
                if (allowed.size() >= 1024) break;
            }
            if (!live()) return;
            apps = allowed;
            byte[] payload = new JSONObject().put("apps", list).put("typing", Build.VERSION.SDK_INT >= 33)
                .toString().getBytes(StandardCharsets.UTF_8);
            owner.metadata(5, payload);
        } catch (Exception failure) { stop(); }
    }

    private static String icon(PackageManager manager, ResolveInfo entry) {
        Bitmap bitmap = Bitmap.createBitmap(48, 48, Bitmap.Config.ARGB_8888);
        try {
            Drawable drawable = entry.loadIcon(manager);
            drawable.setBounds(0, 0, 48, 48);
            drawable.draw(new Canvas(bitmap));
            ByteArrayOutputStream output = new ByteArrayOutputStream();
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, output);
            return Base64.encodeToString(output.toByteArray(), Base64.NO_WRAP);
        } catch (RuntimeException missing) { return ""; }
        finally { bitmap.recycle(); }
    }
}
