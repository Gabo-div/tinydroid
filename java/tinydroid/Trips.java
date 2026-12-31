package tinydroid;

import android.app.Application;
import android.content.Context;
import android.content.pm.PackageManager;
import android.content.res.TypedArray;
import android.graphics.Matrix;
import android.provider.Settings;
import android.view.SurfaceControl;
import android.view.WindowManager;
import android.view.animation.*;

/**
 * Dialogs, menus and the like are not there all of a sudden: each comes and goes as its style says (LayoutParams.windowAnimations), and what lies behind it gets dark and light again with it. All of the
 * way is worked out before it begins, and the compositor does the rest (core/src/fw/anim.rs). The windows of activities still take the place of one another at once.
 */
final class Trips {
    private static final int[] STYLE = { android.R.attr.windowEnterAnimation, android.R.attr.windowExitAnimation };
    /** For each step x, y, how large (1: as it is) across and down, and how much one sees of it. This is how something is seen little by little. */
    private static final float[] FADES = { 0, 0, 1, 1, 0, 0, 0, 1, 1, 1 }, GOES = { 0, 0, 1, 1, 1, 0, 0, 1, 1, 0 };
    /** So long it takes to get dark behind a window that is there at once (ms) */
    private static final int DARK = 200;
    private final float[] way; private final int ms;
    private Trips(float[] way, int ms) { this.way = way; this.ms = ms; }

    /** As soon as something is drawn into it it goes this way, for so many ms, until it is where it belongs. */
    private static native void come(SurfaceControl s, float[] way, int ms);
    /** What is on the screen of it goes this way, and then it is over, whatever becomes of `s`. */
    private static native void go(SurfaceControl s, float[] way, int ms);

    static void window(Wm.Win w, boolean in) {
        Trips t = of(w, in);
        if (t == null) return;
        if (in) come(w.sc, t.way, t.ms); else go(w.sc, t.way, t.ms);
    }
    /** It gets dark behind this one, or light again. */
    static void dim(SurfaceControl s, Wm.Win w, boolean in) {
        Trips t = of(w, in);
        int ms = t != null ? t.ms : (int) (DARK * scale());
        if (ms == 0) return;
        if (in) come(s, FADES, ms); else go(s, GOES, ms);
    }
    /** Somebody has set how much longer than usual it takes. 0: nothing of this, as people have it who test an app */
    private static float scale() {
        Application a = Boot.thread.getApplication();
        return a == null ? 0 : Math.max(0, Math.min(20, Settings.Global.getFloat(a.getContentResolver(), Settings.Global.WINDOW_ANIMATION_SCALE, 1)));
    }
    private static Trips of(Wm.Win w, boolean in) {
        int style = w.a.windowAnimations;
        if (style == 0 || w.on != null || w.a.type == WindowManager.LayoutParams.TYPE_BASE_APPLICATION) return null;
        float k = scale();
        if (k == 0) return null;
        try {
            Context c = Boot.thread.getApplication();
            if (w.a.packageName != null && !w.a.packageName.equals(c.getPackageName())) c = c.createPackageContext(w.a.packageName, 0);
            TypedArray l = c.obtainStyledAttributes(style, STYLE);
            int id = l.getResourceId(in ? 0 : 1, 0);
            l.recycle();
            if (id == 0) return null;
            Animation a = AnimationUtils.loadAnimation(c, id);
            android.graphics.Rect d = Wm.get().screen();
            a.initialize(w.frame.width(), w.frame.height(), d.width(), d.height());
            a.restrictDuration(10000);
            a.scaleCurrentDuration(k);
            a.setStartTime(0);
            int ms = (int) a.computeDurationHint(), n = Math.max(1, Math.min(ms / 8, 1000));
            if (ms <= 0) return null;
            float[] way = new float[(n + 1) * 5], m = new float[9];
            Transformation t = new Transformation();
            for (int i = 0, o = 0; i <= n; i++) {
                t.clear();
                a.getTransformation((long) ms * i / n, t);
                t.getMatrix().getValues(m);
                way[o++] = m[Matrix.MTRANS_X]; way[o++] = m[Matrix.MTRANS_Y];
                // (a window can be somewhere else and of another size, but not turned)
                way[o++] = (float) Math.hypot(m[Matrix.MSCALE_X], m[Matrix.MSKEW_Y]); way[o++] = (float) Math.hypot(m[Matrix.MSCALE_Y], m[Matrix.MSKEW_X]);
                way[o++] = t.getAlpha();
            }
            return new Trips(way, ms);
        } catch (RuntimeException | PackageManager.NameNotFoundException e) { return null; }
    }
}
