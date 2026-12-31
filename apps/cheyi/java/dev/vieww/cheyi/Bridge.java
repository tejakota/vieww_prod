package dev.vieww.cheyi;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.ContactsContract;
import android.provider.Settings;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Everything the Rust side asks of the phone, through one method
 * (src/phone.rs). It never throws: an answer that cannot be given is "no".
 *
 * Called on the app's native thread, so whatever needs the main thread is
 * posted to it, and whatever takes time is started here and asked after.
 */
public final class Bridge {
    private static final int ASKED = 71;
    private static volatile String contacts = "wait";
    private static volatile long contactsAsked;

    private Bridge() {}

    public static String ask(Activity activity, String what, String with) {
        try {
            switch (what) {
                case "summoned": return CheyiActivity.takeSummons() ? "yes" : CheyiActivity.takeReturn() ? "back" : "no";
                case "leave": activity.runOnUiThread(new Runnable() {
                    @Override public void run() { activity.moveTaskToBack(true); }
                }); return "ok";
                case "voice": return Voice.canHear(activity) ? "yes" : "no";
                case "listen": return listen(activity);
                case "heard": return Voice.heard();
                case "hush": Voice.finish(activity); return "ok";
                case "cancel": Voice.cancel(activity); return "ok";
                case "say": return Voice.say(activity, with);
                case "saying": return Voice.saying() ? "yes" : "no";
                case "quiet": Voice.quiet(); return "ok";
                case "remind": Reminders.keep(activity, with); return "ok";
                case "float": return floating(activity, with.equals("on"));
                case "assistant": return open(activity, new Intent(Settings.ACTION_VOICE_INPUT_SETTINGS));
                case "dial": return open(activity, new Intent(Intent.ACTION_DIAL, Uri.fromParts("tel", with, null)));
                case "share": return share(activity, with);
                case "contacts": return contacts(activity, with.equals("ask"));
                default: return "no";
            }
        } catch (RuntimeException refused) {
            return "no";
        }
    }

    private static boolean allowed(Activity activity, String permission) {
        return activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    private static void request(final Activity activity, final String... permissions) {
        activity.runOnUiThread(new Runnable() {
            @Override public void run() { activity.requestPermissions(permissions, ASKED); }
        });
    }

    private static String listen(Activity activity) {
        if (!Voice.canHear(activity)) return "no";
        if (!allowed(activity, Manifest.permission.RECORD_AUDIO)) {
            request(activity, Manifest.permission.RECORD_AUDIO);
            return "asked";
        }
        Voice.listen(activity);
        return "ok";
    }

    private static String open(Activity activity, Intent intent) {
        activity.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        return "ok";
    }

    /** The words go to an app the person picks, and they press send there. */
    private static String share(Activity activity, String words) {
        Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, words);
        return open(activity, Intent.createChooser(send, null));
    }

    private static String floating(Activity activity, boolean on) {
        Intent hand = new Intent(activity, FloatingHand.class);
        if (!on) {
            activity.stopService(hand);
            return "ok";
        }
        if (!Settings.canDrawOverlays(activity)) {
            open(activity, new Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.fromParts("package", activity.getPackageName(), null)));
            return "asked";
        }
        if (Build.VERSION.SDK_INT >= 26) activity.startForegroundService(hand);
        else activity.startService(hand);
        return "ok";
    }

    // ---- contacts -------------------------------------------------------------

    private static String contacts(final Activity activity, boolean begin) {
        if (begin) {
            contacts = "wait";
            contactsAsked = System.currentTimeMillis();
            if (allowed(activity, Manifest.permission.READ_CONTACTS)) read(activity);
            else request(activity, Manifest.permission.READ_CONTACTS);
            return "ok";
        }
        if (contactsAsked != 0) {
            if (allowed(activity, Manifest.permission.READ_CONTACTS)) {
                read(activity);
            } else if (activity.hasWindowFocus() && System.currentTimeMillis() - contactsAsked > 1500) {
                // The question has gone from the screen, and the answer was no.
                contactsAsked = 0;
                contacts = "denied";
            }
        }
        return contacts;
    }

    private static void read(final Activity activity) {
        contactsAsked = 0;
        new Thread(new Runnable() {
            @Override public void run() {
                try {
                    contacts = everyone(activity);
                } catch (Exception refused) {
                    contacts = "denied";
                }
            }
        }, "cheyi-contacts").start();
    }

    /** People with a birthday, and their first number: nobody else is of use. */
    private static String everyone(Activity activity) throws Exception {
        Map<Long, JSONObject> found = new LinkedHashMap<>();
        String[] event = {
            ContactsContract.Data.CONTACT_ID,
            ContactsContract.Data.DISPLAY_NAME,
            ContactsContract.CommonDataKinds.Event.START_DATE,
        };
        String birthdays = ContactsContract.Data.MIMETYPE + "=? AND " + ContactsContract.CommonDataKinds.Event.TYPE + "=?";
        String[] which = {
            ContactsContract.CommonDataKinds.Event.CONTENT_ITEM_TYPE,
            String.valueOf(ContactsContract.CommonDataKinds.Event.TYPE_BIRTHDAY),
        };
        try (Cursor c = activity.getContentResolver().query(ContactsContract.Data.CONTENT_URI, event, birthdays, which, null)) {
            while (c != null && c.moveToNext()) {
                String name = c.getString(1);
                int[] day = dayAndMonth(c.getString(2));
                if (name == null || day == null) continue;
                found.put(c.getLong(0), new JSONObject().put("name", name).put("birthday", new JSONArray().put(day[0]).put(day[1])));
            }
        }
        String[] phone = {
            ContactsContract.CommonDataKinds.Phone.CONTACT_ID,
            ContactsContract.CommonDataKinds.Phone.NUMBER,
        };
        try (Cursor c = activity.getContentResolver().query(ContactsContract.CommonDataKinds.Phone.CONTENT_URI, phone, null, null, null)) {
            while (c != null && c.moveToNext()) {
                JSONObject person = found.get(c.getLong(0));
                if (person != null && !person.has("phone") && c.getString(1) != null) person.put("phone", c.getString(1));
            }
        }
        return new JSONArray(found.values()).toString();
    }

    /** "1990-03-04", "--03-04" or "19900304": day, month. */
    private static int[] dayAndMonth(String date) {
        if (date == null) return null;
        String digits = date.replaceAll("[^0-9]", "");
        if (date.startsWith("--") && digits.length() >= 4) digits = digits.substring(0, 4);
        else if (digits.length() >= 8) digits = digits.substring(4, 8);
        else return null;
        int month = Integer.parseInt(digits.substring(0, 2));
        int day = Integer.parseInt(digits.substring(2, 4));
        return month >= 1 && month <= 12 && day >= 1 && day <= 31 ? new int[] {day, month} : null;
    }
}
