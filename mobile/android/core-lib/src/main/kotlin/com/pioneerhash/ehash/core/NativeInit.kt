package com.pioneerhash.ehash.core

import android.content.Context
import android.system.Os

/**
 * Initializes the native ehash_mobile_core library with the Android context.
 * Must be called once at app startup before any Iroh networking functions.
 *
 * This triggers JNI_OnLoad (capturing the JavaVM pointer) and passes the
 * Application context to ndk-context, which iroh/hickory-resolver need
 * for DNS resolution on Android.
 */
object NativeInit {
    private var initialized = false

    fun init(context: Context) {
        if (initialized) return
        Os.setenv("EHASH_DATA_DIR", context.applicationContext.filesDir.absolutePath, true)
        System.loadLibrary("ehash_mobile_core")
        nativeInitContext(context.applicationContext)
        initialized = true
    }

    @JvmStatic
    private external fun nativeInitContext(context: Context)
}
