package dev.vieww.cheyi;

import android.app.PendingIntent;
import android.os.Build;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

/** Cheyi among the quick settings: pull down, tap, talk. */
public final class HandTile extends TileService {
    @Override
    public void onStartListening() {
        Tile tile = getQsTile();
        if (tile == null) return;
        tile.setState(Tile.STATE_INACTIVE);
        tile.updateTile();
    }

    @Override
    public void onClick() {
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 2, FloatingHand.summon(this), PendingIntent.FLAG_IMMUTABLE));
        } else {
            startActivityAndCollapse(FloatingHand.summon(this));
        }
    }
}
