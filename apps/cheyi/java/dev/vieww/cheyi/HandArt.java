package dev.vieww.cheyi;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.drawable.Icon;

/** The hand's outline in one colour, which is all a notification's icon may be. */
final class HandArt {
    private HandArt() {}

    /** An open hand: x, y, x, y, width. */
    private static final float[][] FINGERS = {
        {74, 176, 21, 125, 27}, {69, 122, 54, 47, 25}, {94, 115, 91, 29, 25}, {119, 119, 129, 43, 25}, {142, 130, 161, 76, 22},
    };

    static void draw(Canvas canvas, float side, int skin, int tips) {
        float s = side / 268f;
        canvas.save();
        canvas.scale(s, s);
        canvas.translate(134f - 103f, 134f - 142f);
        Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        paint.setStrokeCap(Paint.Cap.ROUND);
        for (float[] f : FINGERS) {
            paint.setColor(skin);
            paint.setStrokeWidth(f[4]);
            canvas.drawLine(f[0], f[1], f[2], f[3], paint);
            paint.setColor(tips);
            canvas.drawLine(f[2] + (f[0] - f[2]) * .07f, f[3] + (f[1] - f[3]) * .07f, f[2], f[3], paint);
        }
        paint.setColor(skin);
        Path palm = new Path();
        palm.moveTo(57, 126);
        palm.cubicTo(60, 104, 150, 100, 153, 132);
        palm.cubicTo(157, 172, 146, 192, 133, 214);
        palm.lineTo(133, 262);
        palm.lineTo(79, 262);
        palm.lineTo(79, 216);
        palm.cubicTo(62, 200, 53, 168, 57, 126);
        palm.close();
        canvas.drawPath(palm, paint);
        canvas.restore();
    }

    static Icon icon(Context context, int dp, boolean plain) {
        int side = Math.round(dp * context.getResources().getDisplayMetrics().density);
        Bitmap bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888);
        draw(new Canvas(bitmap), side, plain ? 0xFFFFFFFF : 0xFFFFB22C, plain ? 0xFFFFFFFF : 0xFFD81E4E);
        return Icon.createWithBitmap(bitmap);
    }
}
