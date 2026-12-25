package com.renstek.ninedarter;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import org.json.JSONObject;

/** Android's answer to an update: it wants to ask the player first, or it did not work. */
public class InstallReceiver extends BroadcastReceiver {
  @SuppressWarnings("deprecation")
  @Override public void onReceive(Context c, Intent i) {
    int s = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE); MainActivity a = MainActivity.now;
    if (s == PackageInstaller.STATUS_PENDING_USER_ACTION) {
      Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT); if (ask == null) return;
      if (a != null) a.startActivity(ask); else c.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    } else if (s != PackageInstaller.STATUS_SUCCESS && a != null) {
      android.util.Log.w("ninedarter", "install " + s + " " + i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
      try { a.send("update", new JSONObject().put("state", s == PackageInstaller.STATUS_FAILURE_ABORTED ? "denied" : "fail").put("pct", 0)); } catch (Exception e) { /* cannot happen */ }
    }
  }
}
