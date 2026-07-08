package com.pioneerhash.sluicebox.daemon

import android.content.Context
import android.content.SharedPreferences
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.ehash.core.TrancheBalance
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Simple SharedPreferences-based offline cache for balance and melt queue.
 * Balance data is not secret so we use plain (unencrypted) prefs for performance.
 */
class OfflineCache(context: Context) {

    companion object {
        private const val PREFS_FILE = "ehash_offline_cache"
        private const val KEY_CACHED_BALANCE = "cached_balance"
        private const val KEY_PENDING_MELTS = "pending_melts"
    }

    private val prefs: SharedPreferences =
        context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)

    /**
     * Cache the last-known token balance as JSON.
     */
    suspend fun cacheTokenBalance(balance: TokenBalance) = withContext(Dispatchers.IO) {
        val json = JSONObject().apply {
            put("totalEhash", balance.totalEhash.toLong())
            put("estimatedSats", balance.estimatedSats.toLong())
            val tranchesArray = JSONArray()
            for (t in balance.tranches) {
                tranchesArray.put(JSONObject().apply {
                    put("trancheIndex", t.trancheIndex.toInt())
                    put("ehash", t.ehash.toLong())
                    put("keysetState", serializeKeysetState(t.keysetState))
                    put("estimatedSats", t.estimatedSats.toLong())
                })
            }
            put("tranches", tranchesArray)
        }
        prefs.edit().putString(KEY_CACHED_BALANCE, json.toString()).apply()
    }

    /**
     * Retrieve the cached token balance, or null if nothing is cached.
     */
    suspend fun getCachedTokenBalance(): TokenBalance? = withContext(Dispatchers.IO) {
        val raw = prefs.getString(KEY_CACHED_BALANCE, null) ?: return@withContext null
        try {
            val json = JSONObject(raw)
            val tranchesArray = json.getJSONArray("tranches")
            val tranches = (0 until tranchesArray.length()).map { i ->
                val t = tranchesArray.getJSONObject(i)
                TrancheBalance(
                    trancheIndex = t.getInt("trancheIndex").toUInt(),
                    ehash = t.getLong("ehash").toULong(),
                    keysetState = deserializeKeysetState(t.getString("keysetState")),
                    estimatedSats = t.getLong("estimatedSats").toULong(),
                )
            }
            TokenBalance(
                totalEhash = json.getLong("totalEhash").toULong(),
                tranches = tranches,
                estimatedSats = json.getLong("estimatedSats").toULong(),
            )
        } catch (_: Exception) {
            null
        }
    }

    private fun serializeKeysetState(state: KeysetStateInfo): String = when (state) {
        is KeysetStateInfo.Active -> "Active"
        is KeysetStateInfo.Calculating -> "Calculating"
        is KeysetStateInfo.Melting -> "Melting"
        is KeysetStateInfo.Expired -> "Expired"
    }

    private fun deserializeKeysetState(name: String): KeysetStateInfo = when (name) {
        "Calculating" -> KeysetStateInfo.Calculating(0u.toULong())
        "Melting" -> KeysetStateInfo.Melting(0.0, 0u.toULong())
        else -> KeysetStateInfo.Active
    }

    /**
     * Append a melt request to the offline queue.
     */
    suspend fun queueMeltRequest(request: MeltRequest) = withContext(Dispatchers.IO) {
        val existing = prefs.getString(KEY_PENDING_MELTS, "[]") ?: "[]"
        val array = try { JSONArray(existing) } catch (_: Exception) { JSONArray() }
        array.put(JSONObject().apply {
            put("amount", request.amount)
            put("keysetId", request.keysetId)
            put("bolt11", request.bolt11)
        })
        prefs.edit().putString(KEY_PENDING_MELTS, array.toString()).apply()
    }

    /**
     * Retrieve all pending melt requests.
     */
    suspend fun getPendingMelts(): List<MeltRequest> = withContext(Dispatchers.IO) {
        val raw = prefs.getString(KEY_PENDING_MELTS, "[]") ?: "[]"
        try {
            val array = JSONArray(raw)
            (0 until array.length()).map { i ->
                val obj = array.getJSONObject(i)
                MeltRequest(
                    amount = obj.getLong("amount"),
                    keysetId = obj.getString("keysetId"),
                    bolt11 = obj.getString("bolt11"),
                )
            }
        } catch (_: Exception) {
            emptyList()
        }
    }

    /**
     * Remove a pending melt at the given index after successful submission.
     */
    suspend fun clearPendingMelt(index: Int) = withContext(Dispatchers.IO) {
        val raw = prefs.getString(KEY_PENDING_MELTS, "[]") ?: "[]"
        try {
            val array = JSONArray(raw)
            if (index in 0 until array.length()) {
                array.remove(index)
                prefs.edit().putString(KEY_PENDING_MELTS, array.toString()).apply()
            }
        } catch (_: Exception) {
            // ignore
        }
    }
}

/**
 * Represents a melt request queued while offline.
 */
data class MeltRequest(
    val amount: Long,
    val keysetId: String,
    val bolt11: String,
)
