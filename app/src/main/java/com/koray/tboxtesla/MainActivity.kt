package com.koray.tboxtesla

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.koray.tboxtesla.ui.AppModel
import com.koray.tboxtesla.ui.DriveDeckTheme
import com.koray.tboxtesla.ui.Shell

/**
 * The home screen of the box. The interface is Compose, the services live in [Box].
 */
class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()
    private val box: Box get() = (application as DriveDeckApp).box

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        WindowInsetsControllerCompat(window, window.decorView).apply {
            hide(WindowInsetsCompat.Type.systemBars())
            systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)

        // wireless debugging back on whenever a Wi-Fi comes up, Android switches it off on every change
        WirelessDebug.enable(this)
        val handler = Handler(Looper.getMainLooper())
        (getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager).registerNetworkCallback(
            NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(),
            object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    handler.postDelayed({ WirelessDebug.enable(this@MainActivity) }, 3000)
                }
            })

        askPermissions()
        setContent {
            DriveDeckTheme {
                Shell(model)
            }
        }
    }

    private fun askPermissions() {
        val wanted = listOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.RECORD_AUDIO)
            .filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (wanted.isNotEmpty()) {
            requestPermissions(wanted.toTypedArray(), 1)
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        model.permissionsChanged()
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (box.keys.handle(event)) {
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun onResume() {
        super.onResume()
        box.resumed = true
        model.refreshApps()
        model.media.refresh()
    }

    override fun onPause() {
        // other apps (phone calls, CarPlay) get the microphone back while DriveDeck is in the background
        box.resumed = false
        box.cancelListening()
        super.onPause()
    }
}
