package com.courseplanner.desktop

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities

object LanNetwork {
    /** Does not require internet access; only the active local Wi-Fi/Ethernet network. */
    @JvmStatic fun available(context: Context): Boolean {
        val manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val network = manager.activeNetwork ?: return false
        val caps = manager.getNetworkCapabilities(network) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) || caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }
}
