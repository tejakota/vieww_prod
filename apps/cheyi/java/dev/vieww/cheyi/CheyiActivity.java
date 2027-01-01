package dev.vieww.cheyi;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;

/** The one window. All it adds to NativeActivity is knowing it was called for. */
public final class CheyiActivity extends NativeActivity {
    static final String SUMMON = "dev.vieww.cheyi.SUMMON";
    private static volatile boolean summoned;
    private static volatile boolean returned;
    private long left;

    @Override
    protected void onCreate(Bundle state) {
        // After a rotation or a return the old intent is still here; only a
        // fresh start is a call.
        if (state == null) note(getIntent());
        super.onCreate(state);
        // Dark icons in the system's bars: the ground under them is light.
        int light = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
        if (Build.VERSION.SDK_INT >= 26) light |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        View window = getWindow().getDecorView();
        window.setSystemUiVisibility(window.getSystemUiVisibility() | light);
        // The list of recent apps is no place for what was said to it.
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        note(intent);
    }

    /** Nobody is listened to once they have looked away. */
    @Override
    protected void onPause() {
        Voice.stopAll();
        left = SystemClock.elapsedRealtime();
        super.onPause();
    }

    /** Come back to, and not merely from a question the system asked. */
    @Override
    protected void onResume() {
        super.onResume();
        if (left != 0 && SystemClock.elapsedRealtime() - left > 15_000) returned = true;
        left = 0;
    }

    private static void note(Intent intent) {
        String action = intent == null ? null : intent.getAction();
        if (Intent.ACTION_ASSIST.equals(action) || SUMMON.equals(action)) summoned = true;
    }

    /** Whether it was called for since this was last asked. */
    static boolean takeSummons() {
        boolean was = summoned;
        summoned = false;
        return was;
    }

    /** Whether it was come back to since this was last asked. */
    static boolean takeReturn() {
        boolean was = returned;
        returned = false;
        return was;
    }
}
