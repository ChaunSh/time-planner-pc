package com.courseplanner.desktop

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.wifi.WifiManager

object LanNetwork {
    private var multicastLock: WifiManager.MulticastLock? = null
    private var lockRefCount: Int = 0

    /** Does not require internet access; only the active local Wi-Fi/Ethernet network. */
    @JvmStatic fun available(context: Context): Boolean {
        val manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val network = manager.activeNetwork ?: return false
        val caps = manager.getNetworkCapabilities(network) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }

    /** Acquire a Wi-Fi multicast lock while browsing mDNS so Android delivers UDP 224.0.0.251 packets. */
    @JvmStatic @Synchronized fun acquireMulticastLock(context: Context) {
        try {
            if (lockRefCount == 0) {
                val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
                val lock = wifi?.createMulticastLock("hkust-scheduler-mdns")
                lock?.setReferenceCounted(false)
                lock?.acquire()
                multicastLock = lock
            }
            lockRefCount += 1
        } catch (_: Exception) {
            // Best-effort: Ethernet or restricted devices may not expose WifiManager.
        }
    }

    @JvmStatic @Synchronized fun releaseMulticastLock() {
        try {
            if (lockRefCount > 0) {
                lockRefCount -= 1
            }
            if (lockRefCount == 0) {
                multicastLock?.let { lock ->
                    if (lock.isHeld) lock.release()
                }
                multicastLock = null
            }
        } catch (_: Exception) {
            multicastLock = null
            lockRefCount = 0
        }
    }
}
