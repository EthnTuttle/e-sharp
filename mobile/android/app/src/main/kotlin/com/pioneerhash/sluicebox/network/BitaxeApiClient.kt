package com.pioneerhash.sluicebox.network

import com.pioneerhash.sluicebox.model.BitaxeSystemInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.OutputStreamWriter
import java.net.HttpURLConnection
import java.net.URL

/**
 * HTTP client for the AxeOS REST API exposed by Bitaxe devices.
 * Attempts WiFi network binding for LAN access; falls back to plain connection.
 */
class BitaxeApiClient(
    private val wifiNetworkProvider: WifiNetworkProvider? = null,
) {

    companion object {
        private const val TAG = "BitaxeApiClient"
    }

    private fun openConnection(url: URL): HttpURLConnection {
        return url.openConnection() as HttpURLConnection
    }

    suspend fun getSystemInfo(ip: String, port: Int = 80): Result<BitaxeSystemInfo> =
        withContext(Dispatchers.IO) {
            runCatching {
                val url = URL("http://$ip:$port/api/system/info")
                val conn = openConnection(url)
                conn.connectTimeout = 5000
                conn.readTimeout = 10000
                conn.requestMethod = "GET"
                try {
                    if (conn.responseCode != 200) {
                        error("HTTP ${conn.responseCode} from $ip:$port")
                    }
                    val body = conn.inputStream.bufferedReader().use { it.readText() }
                    parseSystemInfo(JSONObject(body))
                } finally {
                    conn.disconnect()
                }
            }
        }

    suspend fun updateSettings(ip: String, port: Int = 80, settings: Map<String, Any>): Result<Boolean> =
        withContext(Dispatchers.IO) {
            runCatching {
                val url = URL("http://$ip:$port/api/system")
                val conn = openConnection(url)
                conn.connectTimeout = 5000
                conn.readTimeout = 10000
                conn.requestMethod = "PATCH"
                conn.doOutput = true
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                OutputStreamWriter(conn.outputStream).use { it.write(JSONObject(settings).toString()) }
                try {
                    if (conn.responseCode !in 200..299) {
                        error("HTTP ${conn.responseCode} from $ip:$port")
                    }
                    true
                } finally {
                    conn.disconnect()
                }
            }
        }

    suspend fun restart(ip: String, port: Int = 80): Result<Boolean> =
        withContext(Dispatchers.IO) {
            runCatching {
                val url = URL("http://$ip:$port/api/system/restart")
                val conn = openConnection(url)
                conn.connectTimeout = 5000
                conn.readTimeout = 10000
                conn.requestMethod = "POST"
                conn.doOutput = true
                conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                OutputStreamWriter(conn.outputStream).use { it.write("") }
                try {
                    if (conn.responseCode !in 200..299) {
                        error("HTTP ${conn.responseCode} from $ip:$port")
                    }
                    true
                } finally {
                    conn.disconnect()
                }
            }
        }

    private fun parseSystemInfo(json: JSONObject): BitaxeSystemInfo = BitaxeSystemInfo(
        ASICModel = json.optString("ASICModel", ""),
        boardVersion = json.optString("boardVersion", ""),
        hostname = json.optString("hostname", ""),
        hashRate = json.optDouble("hashRate", 0.0),
        temperature = json.optDouble("temp", 0.0),
        bestDiff = json.optDouble("bestDiff", 0.0),
        freeHeap = json.optLong("freeHeap", 0),
        version = json.optString("version", ""),
        uptimeSeconds = json.optLong("uptimeSeconds", 0),
        stratumUrl = json.optString("stratumURL", ""),
        stratumPort = json.optInt("stratumPort", 0),
        stratumUser = json.optString("stratumUser", ""),
        frequency = json.optInt("frequency", 0),
        coreVoltage = json.optInt("coreVoltage", 0),
        power = json.optDouble("power", 0.0),
        sharesAccepted = json.optLong("sharesAccepted", 0),
        sharesRejected = json.optLong("sharesRejected", 0),
        fanSpeed = json.optInt("fanspeed", 0),
        fanRpm = json.optInt("fanrpm", 0),
    )
}
