package com.pioneerhash.sluicebox.discovery

import android.content.Context
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.util.Log
import com.pioneerhash.sluicebox.model.BitaxeDevice
import com.pioneerhash.sluicebox.network.BitaxeApiClient
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Discovers Bitaxe miners on the local network via mDNS/NSD.
 *
 * Scans for _http._tcp services, resolves each one, probes the AxeOS REST API,
 * and exposes confirmed Bitaxe devices as a [StateFlow].
 */
class BitaxeDiscoveryService(
    private val context: Context,
    private val scope: CoroutineScope,
    private val apiClient: BitaxeApiClient = BitaxeApiClient(),
) {
    companion object {
        private const val TAG = "BitaxeDiscovery"
        private const val SERVICE_TYPE = "_http._tcp."
    }

    private val nsdManager: NsdManager by lazy {
        context.getSystemService(Context.NSD_SERVICE) as NsdManager
    }

    private val _devices = MutableStateFlow<List<BitaxeDevice>>(emptyList())
    val devices: StateFlow<List<BitaxeDevice>> = _devices.asStateFlow()

    private val discoveredIps: MutableSet<String> = ConcurrentHashMap.newKeySet()

    private val isDiscovering = AtomicBoolean(false)

    private val discoveryListener = object : NsdManager.DiscoveryListener {
        override fun onDiscoveryStarted(serviceType: String) {
            Log.d(TAG, "NSD discovery started for $serviceType")
        }

        override fun onServiceFound(serviceInfo: NsdServiceInfo) {
            Log.d(TAG, "NSD service found: ${serviceInfo.serviceName}")
            resolveService(serviceInfo)
        }

        override fun onServiceLost(serviceInfo: NsdServiceInfo) {
            Log.d(TAG, "NSD service lost: ${serviceInfo.serviceName}")
        }

        override fun onDiscoveryStopped(serviceType: String) {
            Log.d(TAG, "NSD discovery stopped")
        }

        override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
            Log.e(TAG, "NSD start discovery failed: error $errorCode")
            isDiscovering.set(false)
        }

        override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) {
            Log.e(TAG, "NSD stop discovery failed: error $errorCode")
            isDiscovering.set(false)
        }
    }

    fun startDiscovery() {
        if (!isDiscovering.compareAndSet(false, true)) return
        discoveredIps.clear()
        _devices.value = emptyList()
        nsdManager.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, discoveryListener)
    }

    fun stopDiscovery() {
        if (!isDiscovering.compareAndSet(true, false)) return
        try {
            nsdManager.stopServiceDiscovery(discoveryListener)
        } catch (e: IllegalArgumentException) {
            Log.w(TAG, "Stop discovery called but listener not registered", e)
        }
    }

    /**
     * Probe a specific IP directly (manual entry).
     */
    fun probeDevice(ip: String, port: Int = 80) {
        scope.launch(Dispatchers.IO) {
            probeAndAdd(ip, port)
        }
    }

    private fun resolveService(serviceInfo: NsdServiceInfo) {
        nsdManager.resolveService(serviceInfo, object : NsdManager.ResolveListener {
            override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                Log.w(TAG, "Resolve failed for ${info.serviceName}: error $errorCode")
            }

            override fun onServiceResolved(info: NsdServiceInfo) {
                val host = info.host?.hostAddress ?: return
                val port = info.port
                Log.d(TAG, "Resolved ${info.serviceName} -> $host:$port")

                if (discoveredIps.contains(host)) return
                discoveredIps.add(host)

                scope.launch(Dispatchers.IO) {
                    probeAndAdd(host, port)
                }
            }
        })
    }

    private suspend fun probeAndAdd(ip: String, port: Int) {
        val result = apiClient.getSystemInfo(ip, port)
        result.onSuccess { info ->
            if (info.isBitaxe) {
                val device = info.toDevice(ip, port)
                _devices.update { current ->
                    val mutable = current.toMutableList()
                    val existingIdx = mutable.indexOfFirst { it.ip == ip }
                    if (existingIdx >= 0) {
                        mutable[existingIdx] = device
                    } else {
                        mutable.add(device)
                    }
                    mutable.toList()
                }
                Log.d(TAG, "Bitaxe confirmed: ${device.hostname} (${device.model}) at $ip")
            }
        }
        result.onFailure { e ->
            Log.d(TAG, "Probe $ip:$port failed: ${e.message}")
        }
    }
}
