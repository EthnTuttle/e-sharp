package com.pioneerhash.sluicebox.discovery

import android.content.Context
import android.content.SharedPreferences
import android.net.ConnectivityManager
import android.net.wifi.WifiManager
import com.pioneerhash.sluicebox.model.BitaxeDevice
import org.json.JSONArray
import org.json.JSONObject

/**
 * Persists discovered Bitaxe devices keyed by network (SSID/BSSID).
 * Uses SharedPreferences with JSON serialization.
 */
class DeviceStore(private val context: Context) {

    companion object {
        private const val PREFS_FILE = "ehash_device_store"
        private const val KEY_PREFIX_DEVICES = "devices_"
        private const val KEY_ALL_NETWORKS = "all_networks"
    }

    private val prefs: SharedPreferences by lazy {
        context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)
    }

    /**
     * Save a list of devices for the current network.
     */
    fun saveDevices(devices: List<BitaxeDevice>) {
        val networkKey = getCurrentNetworkKey() ?: "unknown"
        val json = serializeAll(devices)
        val networks = prefs.getStringSet(KEY_ALL_NETWORKS, emptySet())!!.toMutableSet()
        networks.add(networkKey)
        prefs.edit()
            .putString("$KEY_PREFIX_DEVICES$networkKey", json.toString())
            .putStringSet(KEY_ALL_NETWORKS, networks)
            .apply()
    }

    /**
     * Load devices for the current network.
     */
    fun getDevices(): List<BitaxeDevice> {
        val networkKey = getCurrentNetworkKey() ?: "unknown"
        val raw = prefs.getString("$KEY_PREFIX_DEVICES$networkKey", null) ?: return emptyList()
        return deserializeAll(JSONArray(raw))
    }

    /**
     * Get devices from the best available network (current if available, otherwise most recent).
     * Returns pair of (networkKey, devices) or null if no devices saved anywhere.
     */
    fun getDevicesFromBestNetwork(): Pair<String, List<BitaxeDevice>>? {
        val currentKey = getCurrentNetworkKey()
        if (currentKey != null) {
            val raw = prefs.getString("$KEY_PREFIX_DEVICES$currentKey", null)
            if (raw != null) {
                val devices = deserializeAll(JSONArray(raw))
                if (devices.isNotEmpty()) return currentKey to devices
            }
        }
        // Fall back to any stored network
        val networks = prefs.getStringSet(KEY_ALL_NETWORKS, emptySet()) ?: emptySet()
        for (key in networks) {
            val raw = prefs.getString("$KEY_PREFIX_DEVICES$key", null) ?: continue
            val devices = deserializeAll(JSONArray(raw))
            if (devices.isNotEmpty()) return key to devices
        }
        return null
    }

    /**
     * Get the current WiFi network key (SSID or a fallback).
     */
    fun getCurrentNetworkKey(): String? {
        return try {
            val wifiManager = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            val info = wifiManager?.connectionInfo
            val ssid = info?.ssid?.removeSurrounding("\"")
            if (ssid.isNullOrBlank() || ssid == "<unknown ssid>") null else ssid
        } catch (_: Exception) {
            null
        }
    }

    /**
     * Update just the label for a device identified by IP.
     */
    fun updateDeviceLabel(ip: String, label: String?) {
        val networkKey = getCurrentNetworkKey() ?: "unknown"
        val raw = prefs.getString("$KEY_PREFIX_DEVICES$networkKey", null) ?: return
        val array = JSONArray(raw)
        var modified = false
        for (i in 0 until array.length()) {
            val obj = array.getJSONObject(i)
            if (obj.optString("ip") == ip) {
                obj.put("label", label ?: "")
                modified = true
                break
            }
        }
        if (modified) {
            prefs.edit()
                .putString("$KEY_PREFIX_DEVICES$networkKey", array.toString())
                .apply()
        }
    }

    /**
     * Remove a device by IP from the current network's stored list.
     */
    fun removeDevice(ip: String) {
        val networkKey = getCurrentNetworkKey() ?: "unknown"
        val raw = prefs.getString("$KEY_PREFIX_DEVICES$networkKey", null) ?: return
        val array = JSONArray(raw)
        val filtered = JSONArray()
        for (i in 0 until array.length()) {
            val obj = array.getJSONObject(i)
            if (obj.optString("ip") != ip) {
                filtered.put(obj)
            }
        }
        prefs.edit()
            .putString("$KEY_PREFIX_DEVICES$networkKey", filtered.toString())
            .apply()
    }

    /**
     * Get a single device by IP from the current network.
     */
    fun getDevice(ip: String): BitaxeDevice? {
        return getDevices().find { it.ip == ip }
    }

    private fun serializeAll(devices: List<BitaxeDevice>): JSONArray {
        val array = JSONArray()
        for (d in devices) {
            val obj = JSONObject()
            obj.put("hostname", d.hostname)
            obj.put("ip", d.ip)
            obj.put("port", d.port)
            obj.put("model", d.model)
            obj.put("hashrate", d.hashrate)
            obj.put("firmwareVersion", d.firmwareVersion)
            obj.put("temperature", d.temperature)
            obj.put("bestDiff", d.bestDiff)
            obj.put("stratumUrl", d.stratumUrl)
            obj.put("stratumUser", d.stratumUser)
            obj.put("label", d.label ?: "")
            obj.put("addedAt", d.addedAt ?: 0L)
            array.put(obj)
        }
        return array
    }

    private fun deserializeAll(array: JSONArray): List<BitaxeDevice> {
        val devices = mutableListOf<BitaxeDevice>()
        for (i in 0 until array.length()) {
            val d = array.getJSONObject(i)
            devices.add(
                BitaxeDevice(
                    hostname = d.optString("hostname", ""),
                    ip = d.optString("ip", ""),
                    port = d.optInt("port", 80),
                    model = d.optString("model", ""),
                    hashrate = d.optDouble("hashrate", 0.0),
                    firmwareVersion = d.optString("firmwareVersion", ""),
                    temperature = d.optDouble("temperature", 0.0),
                    bestDiff = d.optDouble("bestDiff", 0.0),
                    stratumUrl = d.optString("stratumUrl", ""),
                    stratumUser = d.optString("stratumUser", ""),
                    label = d.optString("label", "").ifBlank { null },
                    addedAt = d.optLong("addedAt", 0L).let { if (it == 0L) null else it },
                )
            )
        }
        return devices
    }
}
