package com.timeandtimestudio.tml;

import android.content.Context;
import java.io.File;
import java.io.FileOutputStream;

/** Persist each attempt before native loading, so a crash leaves evidence behind. */
final class StartupRecovery {
    private static File marker(Context context) { return new File(context.getFilesDir(), "starling-starting"); }
    static void begin(Context context) {
        try { new FileOutputStream(marker(context)).close(); }
        catch (java.io.IOException error) { android.util.Log.w("starling", "Cannot record startup", error); }
    }
    static void shown(Context context) { marker(context).delete(); }
}
