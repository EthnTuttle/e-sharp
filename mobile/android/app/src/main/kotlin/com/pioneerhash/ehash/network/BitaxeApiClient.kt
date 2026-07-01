package com.pioneerhash.ehash.network

import com.pioneerhash.ehash.model.BitaxeSystemInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/**
 * Lightweight OkHttp client for the AxeOS REST API exposed by Bitaxe devices.
 */
class BitaxeApiClient {

    private val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(5, TimeUnit.SECONDS)
        .readTimeout(10, TimeUnit.SECONDS)
        .build()

    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()

    /**
     * GET /api/system/info — returns full device telemetry.
     */
    suspend fun getSystemInfo(ip: String, port: Int = 80): Result<BitaxeSystemInfo> =
        withContext(Dispatchers.IO) {
            runCatching {
                val request = Request.Builder()
                    .url("http://$ip:$port/api/system/info")
                    .get()
                    .build()

                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) {
                        error("HTTP ${response.code} from $ip:$port")
                    }
                    val body = response.body?.string()
                        ?: error("Empty response from $ip:$port")
                    parseSystemInfo(JSONObject(body))
                }
            }
        }

    /**
     * PATCH /api/system/settings — update device configuration.
     */
    suspend fun updateSettings(ip: String, port: Int = 80, settings: Map<String, Any>): Result<Boolean> =
        withContext(Dispatchers.IO) {
            runCatching {
                val json = JSONObject(settings).toString()
                val request = Request.Builder()
                    .url("http://$ip:$port/api/system")
                    .patch(json.toRequestBody(jsonMediaType))
                    .build()

                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) {
                        error("HTTP ${response.code} from $ip:$port")
                    }
                    true
                }
            }
        }

    /**
     * POST /api/system/restart — reboot the device.
     */
    suspend fun restart(ip: String, port: Int = 80): Result<Boolean> =
        withContext(Dispatchers.IO) {
            runCatching {
                val request = Request.Builder()
                    .url("http://$ip:$port/api/system/restart")
                    .post("".toRequestBody(jsonMediaType))
                    .build()

                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) {
                        error("HTTP ${response.code} from $ip:$port")
                    }
                    true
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
