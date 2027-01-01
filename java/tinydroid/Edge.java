package tinydroid;

import android.graphics.*;
import android.os.SystemClock;
import android.view.*;

/**
 * The edges of the screen belong to the system first, as on a phone: a finger that goes up from the bar at the bottom goes home, and one that comes in from a side goes back. Until it is clear that
 * it means that, the window below it has the finger. A bar with buttons keeps its own. The rules are those of Android 11 (EdgeBackGestureHandler, NavigationBarEdgePanel).
 */
final class Edge {
    /** What a finger comes down on when it is a bar with buttons */
    static final Wm.Win BAR = new Wm.Win();
    private static final int NONE = 0, UP = 1, LEFT = 2, RIGHT = 3;
    private final Wm wm;
    /** What Back says of itself: see Wm.PHONE */
    private final int from;
    private int way; private boolean mine, passed, back;
    private float x, y, was, one; private long down;
    Edge(Wm w, int meta) { wm = w; from = meta; }

    private static float dp(float n) { return n * Sys.display()[2] / 160; }
    /** So far from a side a finger can come down and still mean it */
    static int side() { return Math.round(dp(24)); }

    /** A finger comes down on this window. */
    void begin(Wm.Win w, float x, float y, long time) {
        drop();
        this.x = x; this.y = y; down = time;
        Rect s = wm.screen(); int bar = wm.bottom();
        if (Boot.way() != 2 || bar == 0) return;
        if (y >= s.bottom - bar) { if (!Atm.get().atHome()) way = UP; }
        // (whoever writes fast slides over keys that lie there, and Android's keyboard keeps its sides, too)
        else if (y < s.bottom - 2 * bar && (x < side() || x >= s.right - side()) && w != Soft.KEYS && !KeyEditor.open()) { int k = x < side() ? LEFT : RIGHT; if (!keeps(w, k == LEFT ? 0 : s.right - side(), (int) y)) way = k; }
    }
    /** It is no finger of somebody who wants to go anywhere, or it is gone. */
    void drop() { if (mine && way != UP) Sys.host("edge"); way = NONE; mine = passed = back = false; was = one = 0; }
    /** What it does next. 0: that is for the window, 1: the window has had it until now, 2: the window has nothing to do with it any more */
    int goes(int action, float px, float py, long time) {
        if (way == NONE) return 0;
        boolean had = !mine, end = action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL;
        if (way == UP) { boolean far = y - py > dp(48); mine |= far; if (far && action == MotionEvent.ACTION_UP) Wm.home(action); }
        else if (!side(action, px, py, time)) { way = NONE; return 0; }
        int r = !mine ? 0 : had ? 1 : 2;
        if (end) { boolean b = back && action == MotionEvent.ACTION_UP; drop(); if (b) back(from); }
        return r;
    }
    /** From a side. False: it does not mean that. */
    private boolean side(int action, float px, float py, long time) {
        float in = Math.abs(px - x), off = Math.abs(py - y);
        if (!mine) {
            if (action == MotionEvent.ACTION_POINTER_DOWN) return false;
            if (action != MotionEvent.ACTION_MOVE) return true;
            // (three quarters of what an app waits for, so that this comes first)
            float slop = dp(6);
            if (time - down > 250 || off > in && off > slop) return false;
            mine = in > off && in > slop;
        }
        if (!mine || action != MotionEvent.ACTION_MOVE) return true;
        float d = in - was; was = in;
        if (d != 0) one = Math.signum(d) == Math.signum(one) ? one + d : d;
        if (!passed && in > dp(16)) passed = back = true;
        // whoever turns round has thought better of it
        if (passed && Math.abs(one) > dp(32)) back = one > 0;
        if (off > 2 * in) back = false;
        Sys.host("edge " + (way == RIGHT ? 1 : 0) + " " + y + " " + in + " " + (back ? 1 : 0));
        return true;
    }
    /** An app may keep parts of the sides for its own, but no more than 200 dp of each. If it wants more, the lowest ones count. */
    private static boolean keeps(Wm.Win w, int left, int y) {
        if (w.keeps == null) return false;
        Region g = new Region();
        for (Rect r : w.keeps) { Rect k = new Rect(r); k.offset(w.frame.left, w.frame.top); if (k.right > left && k.left < left + side()) g.op(0, k.top, 1, k.bottom, Region.Op.UNION); }
        if (!g.contains(0, y)) return false;
        int below = 0;
        RegionIterator i = new RegionIterator(g);
        for (Rect r = new Rect(); i.next(r); ) if (r.bottom > y) below += r.bottom - Math.max(r.top, y);
        return below <= dp(200);
    }

    static void back(int from) {
        if (KeyEditor.open()) { KeyEditor.pressed("" + KeyEvent.KEYCODE_BACK); return; }
        long t = SystemClock.uptimeMillis();
        for (int i = 0; i < 2; i++) Wm.get().key(i, KeyEvent.KEYCODE_BACK, t, t, from);
    }

    /** The button that a finger is on, and whose finger that is */
    private static int held, who;
    static int held() { return held; }
    /** What a finger does on the buttons. It counts when it is let go on the one that it came down on. */
    static void press(int action, int finger, float x, float y, int from) {
        if (action > MotionEvent.ACTION_CANCEL || (action == MotionEvent.ACTION_DOWN ? held != 0 : held == 0 || finger != who)) return;
        int on = Sys.button(x, y), was = held;
        who = finger;
        held = action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_MOVE && on == held ? on : 0;
        if (held != was) Wm.get().bars();
        // there is one app at a time, so there is no list of them that the square could show
        if (action == MotionEvent.ACTION_UP && on == was) { if (on == 1) back(from); else Wm.home(action); }
    }
}
