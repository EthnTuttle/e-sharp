package com.pioneerhash.sluicebox.network

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.util.Log
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import javax.net.SocketFactory
import kotlin.coroutines.resume

/**
 * Requests and holds a WiFi network so LAN traffic to miners bypasses VPN routing.
 * Uses [ConnectivityManager.requestNetwork] which grants binding permission,
 * unlike registerNetworkCallback which only observes.
 */
class WifiNetworkProvider(context: Context) {

    companion object {
        private const val TAG = "WifiNetworkProvider"
    }

    val connectivityManager: ConnectivityManager =
        context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager

    @Volatile
    private var wifiNetwork: Network? = null

    private val networkCallback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            Log.d(TAG, "WiFi network acquired: $network")
            wifiNetwork = network
        }

        override fun onLost(network: Network) {
            Log.d(TAG, "WiFi network lost: $network")
            if (wifiNetwork == network) {
                wifiNetwork = null
            }
        }

        override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
            if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) {
                wifiNetwork = network
            }
        }
    }

    init {
        val request = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED)
            .build()

        try {
            connectivityManager.requestNetwork(request, networkCallback)
        } catch (e: SecurityException) {
            Log.w(TAG, "requestNetwork denied, falling back to registerNetworkCallback", e)
            connectivityManager.registerNetworkCallback(request, networkCallback)
        }
    }

    fun getNetwork(): Network? = wifiNetwork

    fun getSocketFactory(): SocketFactory? = wifiNetwork?.socketFactory

    fun isVpnBlockingLan(): Boolean {
        val activeNetwork = connectivityManager.activeNetwork ?: return false
        val caps = connectivityManager.getNetworkCapabilities(activeNetwork) ?: return false
        return caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
    }

    suspend fun awaitSocketFactory(timeoutMs: Long = 5000): SocketFactory? {
        getSocketFactory()?.let { return it }

        return withTimeoutOrNull(timeoutMs) {
            suspendCancellableCoroutine { cont ->
                val request = NetworkRequest.Builder()
                    .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                    .addCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED)
                    .build()

                val callback = object : ConnectivityManager.NetworkCallback() {
                    override fun onAvailable(network: Network) {
                        wifiNetwork = network
                        connectivityManager.unregisterNetworkCallback(this)
                        if (cont.isActive) cont.resume(network.socketFactory)
                    }
                }

                try {
                    connectivityManager.requestNetwork(request, callback)
                } catch (e: SecurityException) {
                    connectivityManager.registerNetworkCallback(request, callback)
                }

                cont.invokeOnCancellation {
                    try {
                        connectivityManager.unregisterNetworkCallback(callback)
                    } catch (_: IllegalArgumentException) {}
                }
            }
        }
    }
}
