package dev.vbie.flutter_gallery

import android.os.Build
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

class MainActivity : FlutterActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "dev.vbie.gallery/display")
            .setMethodCallHandler { call, result ->
                if (call.method == "setHighRefresh") {
                    setHighRefresh()
                    result.success(null)
                } else {
                    result.notImplemented()
                }
            }
    }

    // Pick the supported mode with the highest refresh rate at the current resolution.
    private fun setHighRefresh() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        val display = window.decorView.display ?: return
        val current = display.mode
        val best = display.supportedModes
            .filter {
                it.physicalWidth == current.physicalWidth &&
                    it.physicalHeight == current.physicalHeight
            }
            .maxByOrNull { it.refreshRate } ?: return
        val attrs = window.attributes
        attrs.preferredDisplayModeId = best.modeId
        window.attributes = attrs
    }
}
