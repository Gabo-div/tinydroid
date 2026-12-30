package id.tinydroid.beside;

import android.content.*;
import android.inputmethodservice.InputMethodService;
import android.view.inputmethod.InputConnection;

/** A keyboard without keys, as tools for tests bring one along: somebody chooses it with `ime set`, and a broadcast says what it writes. So they write what no key has. */
public final class Board extends InputMethodService {
    private static Board now;
    @Override public void onCreate() { super.onCreate(); now = this; }
    @Override public void onDestroy() { now = null; super.onDestroy(); }

    /** `--es text TEXT`. It answers 1 if nobody has chosen the keyboard, 2 if nobody takes text, else 0, and what stands before the cursor then. */
    public static class Word extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            InputConnection k = now == null ? null : now.getCurrentInputConnection();
            setResultCode(now == null ? 1 : k == null ? 2 : 0);
            if (k == null) return;
            if (i.hasExtra("text")) k.commitText(i.getStringExtra("text"), 1);
            setResultData("" + k.getTextBeforeCursor(99, 0));
        }
    }
    /** The same, but not for others */
    public static final class Inside extends Word { }
}
