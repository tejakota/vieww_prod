package dev.compare.marketwatch_flutter

import android.os.Build
import android.os.Process
import io.flutter.embedding.android.FlutterActivity

/**
 * The stock activity, plus what Dart cannot read for itself, passed as `main`'s
 * arguments: when the process started (for the cold start), and on a Firebase
 * Test Lab launch the Game Loop scenario and the phone's name.
 */
class MainActivity : FlutterActivity() {
    override fun getDartEntrypointArgs(): List<String> {
        val args = mutableListOf("started=${Process.getStartUptimeMillis()}")
        if (intent?.action == "com.google.intent.action.TEST_LOOP") {
            args += "loop=${intent.getIntExtra("scenario", 0)}"
            args += "model=${Build.MODEL}"
            args += "android=${Build.VERSION.RELEASE}"
            args += "soc=" + if (Build.VERSION.SDK_INT >= 31) Build.SOC_MODEL else Build.BOARD
        }
        return args
    }
}
