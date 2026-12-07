package dev.vbie.flutter_gallery

import android.os.Build
import android.util.Log
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

class MainActivity : FlutterActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "dev.vbie.gallery/display")
            .setMethodCallHandler { call, result ->
                if (call.method == "setHighRefresh") {
                    result.success(setHighRefresh())
                } else {
                    result.notImplemented()
                }
            }
    }

    // Pick the supported mode with the highest refresh rate at the current resolution.
    // Returns true when a mode was requested. Uses the activity's display rather than
    // window.decorView.display, which is null until the first traversal.
    @Suppress("DEPRECATION")
    private fun setHighRefresh(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return false
        val activeDisplay = (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            this.display
        } else {
            windowManager.defaultDisplay
        }) ?: run {
            Log.i(TAG, "setHighRefresh: no display")
            return false
        }
        val current = activeDisplay.mode
        val best = activeDisplay.supportedModes
            .filter {
                it.physicalWidth == current.physicalWidth &&
                    it.physicalHeight == current.physicalHeight
            }
            .maxByOrNull { it.refreshRate } ?: return false
        val attrs = window.attributes
        attrs.preferredDisplayModeId = best.modeId
        window.attributes = attrs
        Log.i(TAG, "setHighRefresh: requested mode ${best.modeId} @ ${best.refreshRate} Hz")
        return true
    }

    private companion object {
        const val TAG = "VbieGallery"
    }
}
