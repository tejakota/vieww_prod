package dev.vieww.cheyi;

import android.Manifest;
import android.app.Activity;
import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Build;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Reminders that come whether or not the app is open.
 *
 * Android forgets alarms when the phone restarts, so the times are written
 * down to be set again; the words are not, because this file is not sealed.
 * A reminder set again after a restart says only that there is one, until the
 * app is next opened.
 */
public final class Reminders extends BroadcastReceiver {
    private static final String CHANNEL = "reminders";
    private static final String KEPT = "reminders";
    private static final String TITLE = "title";
    private static String last = "";

    /** These are all the reminders there are: [{id, at, title}]. */
    static synchronized void keep(Activity activity, String json) {
        if (json.equals(last)) return;
        last = json;
        Context context = activity.getApplicationContext();
        JSONArray times = new JSONArray();
        try {
            JSONArray all = new JSONArray(json);
            for (int i = 0; i < all.length(); i++) {
                JSONObject one = all.getJSONObject(i);
                set(context, one.getInt("id"), one.getLong("at"), one.getString("title"));
                times.put(one.getLong("at"));
            }
            SharedPreferences kept = context.getSharedPreferences(KEPT, Context.MODE_PRIVATE);
            // Ids run from one, so what is past the end is no longer wanted.
            int before = new JSONArray(kept.getString("times", "[]")).length();
            for (int id = all.length() + 1; id <= before; id++) manager(context).cancel(intent(context, id, ""));
            kept.edit().putString("times", times.toString()).apply();
            if (all.length() > 0 && Build.VERSION.SDK_INT >= 33
                && activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                && !kept.getBoolean("asked", false)) {
                kept.edit().putBoolean("asked", true).apply();
                final Activity asking = activity;
                activity.runOnUiThread(new Runnable() {
                    @Override public void run() { asking.requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 72); }
                });
            }
        } catch (JSONException wrong) {
            // Written by the Rust half; nothing to do about it here.
        }
    }

    private static AlarmManager manager(Context context) {
        return (AlarmManager) context.getSystemService(Context.ALARM_SERVICE);
    }

    private static PendingIntent intent(Context context, int id, String title) {
        Intent ring = new Intent(context, Reminders.class).putExtra("id", id).putExtra(TITLE, title);
        return PendingIntent.getBroadcast(context, id, ring, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    private static void set(Context context, int id, long at, String title) {
        AlarmManager alarms = manager(context);
        // To the minute where the person allows it, near enough where not.
        if (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()) {
            alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent(context, id, title));
        } else {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, intent(context, id, title));
        }
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        if (!intent.hasExtra("id")) {
            again(context);
            return;
        }
        String title = intent.getStringExtra(TITLE);
        NotificationManager notes = (NotificationManager) context.getSystemService(Context.NOTIFICATION_SERVICE);
        Notification.Builder note;
        if (Build.VERSION.SDK_INT >= 26) {
            notes.createNotificationChannel(new NotificationChannel(CHANNEL, "Reminders", NotificationManager.IMPORTANCE_HIGH));
            note = new Notification.Builder(context, CHANNEL);
        } else {
            note = new Notification.Builder(context).setPriority(Notification.PRIORITY_HIGH);
        }
        Intent open = new Intent(context, CheyiActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        note.setSmallIcon(HandArt.icon(context, 24, true))
            .setContentTitle(title == null || title.isEmpty() ? "You asked me to remind you" : title)
            .setContentText("Tap to see your hand.")
            .setAutoCancel(true)
            .setContentIntent(PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE));
        notes.notify(intent.getIntExtra("id", 0), note.build());
    }

    private static void again(Context context) {
        try {
            JSONArray times = new JSONArray(context.getSharedPreferences(KEPT, Context.MODE_PRIVATE).getString("times", "[]"));
            for (int i = 0; i < times.length(); i++) {
                if (times.getLong(i) > System.currentTimeMillis()) set(context, i + 1, times.getLong(i), "");
            }
        } catch (JSONException none) {
            // Nothing was kept.
        }
    }
}
