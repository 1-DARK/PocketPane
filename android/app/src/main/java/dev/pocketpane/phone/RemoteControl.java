package dev.pocketpane.phone;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.AccessibilityServiceInfo;
import android.accessibilityservice.GestureDescription;
import android.accessibilityservice.InputMethod;
import android.app.KeyguardManager;
import android.content.ComponentName;
import android.content.Intent;
import android.graphics.Path;
import android.graphics.Rect;
import android.os.Build;
import android.os.PowerManager;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.WindowManager;
import android.view.accessibility.AccessibilityEvent;
import android.view.inputmethod.EditorInfo;
import org.json.JSONException;
import org.json.JSONObject;

/** User-enabled, local accessibility bridge. No view hierarchy or field contents are read. */
public final class RemoteControl extends AccessibilityService {
    private static RemoteControl instance;
    private RemoteSession active;
    private String foreground;

    static boolean available() { return instance != null; }

    @Override protected void onServiceConnected() {
        super.onServiceConnected();
        instance = this;
    }

    @Override public void onAccessibilityEvent(AccessibilityEvent event) {
        if (active != null && event.getEventType() == AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) {
            foreground = event.getPackageName() == null ? null : event.getPackageName().toString();
        }
    }
    @Override public void onInterrupt() { if (active != null) active.stop(); }
    @Override public void onDestroy() {
        if (instance == this) instance = null;
        if (active != null) active.stop();
        super.onDestroy();
    }

    static void attach(RemoteSession session) {
        if (instance == null || instance.active != null) throw new IllegalStateException();
        instance.active = session;
        instance.keyboard(true);
    }
    static void detach(RemoteSession session) {
        if (instance == null || instance.active != session) return;
        instance.active = null;
        instance.foreground = null;
        instance.keyboard(false);
    }
    private void keyboard(boolean enabled) {
        if (Build.VERSION.SDK_INT < 33) return;
        AccessibilityServiceInfo info = getServiceInfo();
        if (info == null) return;
        if (enabled) info.flags |= AccessibilityServiceInfo.FLAG_INPUT_METHOD_EDITOR;
        else info.flags &= ~AccessibilityServiceInfo.FLAG_INPUT_METHOD_EDITOR;
        setServiceInfo(info);
    }

    static String apply(RemoteSession session, JSONObject command) throws JSONException {
        RemoteControl service = instance;
        if (service == null || service.active != session || !session.live()) return "Control has ended.";
        if (service.getSystemService(KeyguardManager.class).isKeyguardLocked()
                || !service.getSystemService(PowerManager.class).isInteractive()) {
            session.stop();
            return "Unlock your phone and start a new session.";
        }
        try { return service.perform(command); }
        catch (RuntimeException denied) { return "Android could not perform that action."; }
    }

    private String perform(JSONObject command) throws JSONException {
        String action = command.getString("action");
        switch (action) {
            case "home": return performGlobalAction(GLOBAL_ACTION_HOME) ? "" : "Home is unavailable.";
            case "back": return performGlobalAction(GLOBAL_ACTION_BACK) ? "" : "Back is unavailable.";
            case "launch": {
                ComponentName app = active.apps.get(command.getString("id"));
                if (app == null) return "Refresh the app list and try again.";
                Intent intent = Intent.makeMainActivity(app).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK
                    | Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED);
                startActivity(intent);
                return "";
            }
            case "gesture":
            case "text":
            case "backspace":
            case "enter":
                if (!active.permits(foreground)) return "Open an app from the launcher. Handle system prompts on the phone.";
                if (action.equals("gesture")) return gesture(command);
                if (Build.VERSION.SDK_INT < 33) return "Typing needs Android 13 or newer.";
                return type(action, command);
            default: return "Unsupported control.";
        }
    }

    private String gesture(JSONObject command) throws JSONException {
        Rect bounds = getSystemService(WindowManager.class).getMaximumWindowMetrics().getBounds();
        int w = bounds.width(), h = bounds.height();
        double ratio = command.getDouble("ratio");
        if (!Double.isFinite(ratio) || Math.abs(ratio * h / w - 1) > 0.03) return "Wait for the rotated screen.";
        float x = position(command, "x", w), y = position(command, "y", h);
        float endX = position(command, "endX", w), endY = position(command, "endY", h);
        Path path = new Path();
        path.moveTo(x, y);
        if (x != endX || y != endY) path.lineTo(endX, endY);
        long duration = Math.max(45, Math.min(1000, command.getLong("duration")));
        GestureDescription gesture = new GestureDescription.Builder()
            .addStroke(new GestureDescription.StrokeDescription(path, 0, duration)).build();
        return dispatchGesture(gesture, null, null) ? "" : "Gesture not available.";
    }
    private static float position(JSONObject command, String key, int size) throws JSONException {
        double n = command.getDouble(key);
        if (!Double.isFinite(n) || n < 0 || n > 1) throw new IllegalArgumentException();
        return (float) (n * (size - 1));
    }

    private String type(String action, JSONObject command) throws JSONException {
        InputMethod method = getInputMethod();
        EditorInfo field = method == null ? null : method.getCurrentInputEditorInfo();
        InputMethod.AccessibilityInputConnection input = method == null ? null : method.getCurrentInputConnection();
        if (field == null || input == null || !foreground.equals(field.packageName)) return "Tap a text field first.";
        int kind = field.inputType & InputType.TYPE_MASK_CLASS;
        int variation = field.inputType & InputType.TYPE_MASK_VARIATION;
        if (kind == InputType.TYPE_NULL || (kind == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD)
                || (kind == InputType.TYPE_CLASS_TEXT && (variation == InputType.TYPE_TEXT_VARIATION_PASSWORD
                || variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD)))
            return "Use your phone for private fields.";
        if (action.equals("text")) {
            String text = command.getString("text");
            if (text.isEmpty() || text.length() > 512) return "Enter up to 512 characters.";
            input.commitText(text, 1, null);
        } else {
            int key = action.equals("enter") ? KeyEvent.KEYCODE_ENTER : KeyEvent.KEYCODE_DEL;
            input.sendKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, key));
            input.sendKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, key));
        }
        return "";
    }
}
