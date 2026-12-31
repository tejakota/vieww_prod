package dev.vieww.cheyi;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.drawable.Drawable;
import android.os.Build;
import android.os.IBinder;
import android.provider.Settings;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.WindowManager;
import android.view.animation.OvershootInterpolator;
import android.animation.ValueAnimator;

/**
 * The hand over other apps: tap it and cheyi opens, listening. Drag it and it
 * goes where it is put, then to the nearer edge. It sees nothing of the apps
 * under it, and hears nothing.
 */
public final class FloatingHand extends Service {
    private static final int NOTE = 7001;
    private View hand;

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        Notification note = note();
        if (Build.VERSION.SDK_INT >= 34) startForeground(NOTE, note, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        else startForeground(NOTE, note);
        if (!Settings.canDrawOverlays(this)) {
            stopSelf();
            return START_NOT_STICKY;
        }
        if (hand == null) show();
        return START_STICKY;
    }

    @Override
    public void onDestroy() {
        if (hand != null) ((WindowManager) getSystemService(WINDOW_SERVICE)).removeView(hand);
        hand = null;
        super.onDestroy();
    }

    static Intent summon(Context context) {
        return new Intent(context, CheyiActivity.class).setAction(CheyiActivity.SUMMON).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
    }

    private Notification note() {
        Notification.Builder note;
        if (Build.VERSION.SDK_INT >= 26) {
            NotificationManager notes = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
            notes.createNotificationChannel(new NotificationChannel("hand", "Floating hand", NotificationManager.IMPORTANCE_MIN));
            note = new Notification.Builder(this, "hand");
        } else {
            note = new Notification.Builder(this);
        }
        return note.setSmallIcon(HandArt.icon(this, 24, true))
            .setContentTitle("Cheyi is at hand")
            .setContentText("It only listens after you tap it.")
            .setOngoing(true)
            .setContentIntent(PendingIntent.getActivity(this, 1, summon(this), PendingIntent.FLAG_IMMUTABLE))
            .build();
    }

    private void show() {
        final WindowManager windows = (WindowManager) getSystemService(WINDOW_SERVICE);
        final int side = Math.round(60 * getResources().getDisplayMetrics().density);
        int type = Build.VERSION.SDK_INT >= 26 ? WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY : WindowManager.LayoutParams.TYPE_PHONE;
        final WindowManager.LayoutParams at = new WindowManager.LayoutParams(
            side, side, type, WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE | WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS, PixelFormat.TRANSLUCENT);
        at.gravity = Gravity.TOP | Gravity.START;
        at.x = getResources().getDisplayMetrics().widthPixels - side;
        at.y = getResources().getDisplayMetrics().heightPixels / 3;
        hand = new Hand(this, windows, at, side);
        windows.addView(hand, at);
    }

    private static final class Hand extends View {
        private final WindowManager windows;
        private final WindowManager.LayoutParams at;
        private final int side;
        private final Paint ground = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path round = new Path();
        private final Drawable icon;
        private float downX, downY;
        private int fromX, fromY;
        private boolean dragged;
        private ValueAnimator settling;

        Hand(Context context, WindowManager windows, WindowManager.LayoutParams at, int side) {
            super(context);
            this.windows = windows;
            this.at = at;
            this.side = side;
            ground.setColor(0xFFDDD0FB);
            round.addCircle(side / 2f, side / 2f, side / 2f, Path.Direction.CW);
            icon = context.getPackageManager().getApplicationIcon(context.getApplicationInfo());
            setContentDescription("Talk to Cheyi");
        }

        @Override
        protected void onDraw(Canvas canvas) {
            // The app's own icon, cut round.
            canvas.drawCircle(side / 2f, side / 2f, side / 2f, ground);
            canvas.save();
            canvas.clipPath(round);
            icon.setBounds(0, 0, side, side);
            icon.draw(canvas);
            canvas.restore();
        }

        @Override
        public boolean performClick() {
            super.performClick();
            getContext().startActivity(summon(getContext()));
            return true;
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    if (settling != null) settling.cancel();
                    downX = e.getRawX();
                    downY = e.getRawY();
                    fromX = at.x;
                    fromY = at.y;
                    dragged = false;
                    animate().scaleX(.88f).scaleY(.88f).setDuration(90);
                    return true;
                case MotionEvent.ACTION_MOVE:
                    float dx = e.getRawX() - downX, dy = e.getRawY() - downY;
                    dragged |= Math.hypot(dx, dy) > ViewConfiguration.get(getContext()).getScaledTouchSlop();
                    if (dragged) move(fromX + Math.round(dx), fromY + Math.round(dy));
                    return true;
                case MotionEvent.ACTION_UP:
                    animate().scaleX(1).scaleY(1).setInterpolator(new OvershootInterpolator()).setDuration(220);
                    if (dragged) settle();
                    else performClick();
                    return true;
                default:
                    animate().scaleX(1).scaleY(1).setDuration(120);
                    if (dragged) settle();
                    return true;
            }
        }

        private void move(int x, int y) {
            int tall = getResources().getDisplayMetrics().heightPixels;
            at.x = x;
            at.y = Math.max(0, Math.min(y, tall - side));
            if (isAttachedToWindow()) windows.updateViewLayout(this, at);
        }

        private void settle() {
            int wide = getResources().getDisplayMetrics().widthPixels;
            settling = ValueAnimator.ofInt(at.x, at.x + side / 2 < wide / 2 ? 0 : wide - side);
            settling.setInterpolator(new OvershootInterpolator(1.1f));
            settling.setDuration(320);
            settling.addUpdateListener(new ValueAnimator.AnimatorUpdateListener() {
                @Override public void onAnimationUpdate(ValueAnimator now) { move((Integer) now.getAnimatedValue(), at.y); }
            });
            settling.start();
        }
    }
}
