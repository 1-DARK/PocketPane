package dev.pocketpane.phone;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.widget.Toast;

/** Explicit, non-exported destination for PackageInstaller's status callback. */
public final class InstallResult extends BroadcastReceiver {
    @Override public void onReceive(Context context, Intent result) {
        int status = result.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent prompt = result.getParcelableExtra(Intent.EXTRA_INTENT);
            if (prompt != null) {
                try {
                    context.startActivity(prompt.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                    return;
                } catch (RuntimeException unavailable) { /* Report below and allow retry. */ }
            }
        }
        String message = status == PackageInstaller.STATUS_SUCCESS ? "PocketPane updated."
            : status == PackageInstaller.STATUS_FAILURE_ABORTED ? "Update cancelled."
            : "Android could not install the update. Reopen PocketPane and try again.";
        Toast.makeText(context, message, Toast.LENGTH_LONG).show();
    }
}
