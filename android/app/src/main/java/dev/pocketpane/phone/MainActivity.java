package dev.pocketpane.phone;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.media.projection.MediaProjectionManager;
import android.os.Bundle;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.List;

public final class MainActivity extends Activity {
    private static final int SHARE_SCREEN_REQUEST = 15;
    private final HotspotServer server = HotspotServer.INSTANCE;
    private TextView status;
    private TextView address;
    private Button approve;
    private Button decline;
    private HotspotServer.Session requested;

    @Override
    public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(dp(24), dp(42), dp(24), dp(24));
        layout.setBackgroundColor(Color.rgb(247, 244, 252));

        TextView title = new TextView(this);
        title.setText("PocketPane");
        title.setTextColor(Color.rgb(33, 24, 45));
        title.setTextSize(31);
        layout.addView(title);

        status = new TextView(this);
        status.setTextSize(17);
        status.setPadding(0, dp(22), 0, dp(16));
        layout.addView(status);

        address = new TextView(this);
        address.setTextSize(14);
        address.setPadding(0, 0, 0, dp(16));
        layout.addView(address);

        approve = new Button(this);
        approve.setText("Share screen");
        approve.setOnClickListener(view -> requestSharing());
        layout.addView(approve);

        decline = new Button(this);
        decline.setOnClickListener(view -> {
            HotspotServer.Session session = server.current();
            if (session != null) session.finish(session.sharing ? 3 : 2);
        });
        layout.addView(decline);
        setContentView(layout);
    }

    @Override
    protected void onStart() {
        super.onStart();
        server.setObserver(this::render);
        server.start();
        render();
    }

    @Override
    protected void onStop() {
        server.setObserver(null);
        super.onStop();
    }

    private void render() {
        List<String> addresses = HotspotServer.localAddresses();
        address.setText(addresses.isEmpty() ? "" : "Local addresses: " + String.join(", ", addresses));
        HotspotServer.Session session = server.current();
        boolean pending = session != null && !session.sharing;
        approve.setVisibility(pending ? View.VISIBLE : View.GONE);
        approve.setEnabled(requested == null);
        decline.setVisibility(session == null ? View.GONE : View.VISIBLE);
        decline.setText(pending ? "Decline" : "Stop sharing");

        if (server.error() != null) {
            status.setText(server.error());
        } else if (pending) {
            status.setText("Connection request from " + session.address
                + ". Approve only if you just selected Connect on your Mac.");
        } else if (session != null) {
            status.setText("Sharing your screen with " + session.address + ".");
        } else {
            status.setText("Turn on your hotspot, join it on your Mac, and select Connect to phone.");
        }
    }

    private void requestSharing() {
        requested = server.current();
        if (requested == null || requested.sharing) {
            requested = null;
            return;
        }

        MediaProjectionManager manager = getSystemService(MediaProjectionManager.class);
        startActivityForResult(manager.createScreenCaptureIntent(), SHARE_SCREEN_REQUEST);
        render();
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != SHARE_SCREEN_REQUEST) return;

        HotspotServer.Session session = requested;
        requested = null;
        if (session == null || server.current() != session) return;
        if (resultCode != RESULT_OK || data == null) {
            session.finish(2);
            return;
        }

        try {
            ScreenService.start(this, session, resultCode, data);
        } catch (RuntimeException failure) {
            session.finish(3);
        }
        render();
    }

    private int dp(int pixels) {
        return Math.round(pixels * getResources().getDisplayMetrics().density);
    }
}
