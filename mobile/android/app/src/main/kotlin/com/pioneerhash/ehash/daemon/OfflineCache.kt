package com.pioneerhash.ehash.daemon

import android.content.Context
import android.content.SharedPreferences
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
            put("totalEhash", balance.totalEhash)
            put("estimatedSats", balance.estimatedSats)
            val tranchesArray = JSONArray()
            for (t in balance.tranches) {
                tranchesArray.put(JSONObject().apply {
                    put("trancheIndex", t.trancheIndex)
                    put("ehash", t.ehash)
                    put("keysetState", t.keysetState.name)
                    put("estimatedSats", t.estimatedSats)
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
                    trancheIndex = t.getInt("trancheIndex"),
                    ehash = t.getLong("ehash"),
                    keysetState = KeysetState.valueOf(t.getString("keysetState")),
                    estimatedSats = t.getLong("estimatedSats"),
                )
            }
            TokenBalance(
                totalEhash = json.getLong("totalEhash"),
                tranches = tranches,
                estimatedSats = json.getLong("estimatedSats"),
            )
        } catch (_: Exception) {
            null
        }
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
