package com.koray.tboxtesla

import android.app.Application
import com.koray.tboxtesla.data.Settings

/** Holds the services for the whole process, they outlive a recreated activity. */
class DriveDeckApp : Application() {
    lateinit var box: Box
        private set
    lateinit var settings: Settings
        private set

    override fun onCreate() {
        super.onCreate()
        settings = Settings(this)
        box = Box(this)
        box.start()
        WirelessDebugJob.schedule(this)
    }
}
