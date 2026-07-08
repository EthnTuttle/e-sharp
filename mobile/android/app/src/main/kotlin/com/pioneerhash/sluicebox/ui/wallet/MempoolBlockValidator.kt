package com.pioneerhash.sluicebox.ui.wallet

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.URL

/**
 * Spot-checks the current Bitcoin block height against mempool.space.
 * Caches results for 10 minutes to avoid rate limiting.
 */
object MempoolBlockValidator {

    private const val MEMPOOL_TIP_URL = "https://mempool.space/api/blocks/tip/height"
    private const val CACHE_DURATION_MS = 10L * 60L * 1000L // 10 minutes
    private const val CONNECT_TIMEOUT_MS = 5_000
    private const val READ_TIMEOUT_MS = 5_000

    private var cachedHeight: ULong? = null
    private var lastFetchTimestamp: Long = 0L

    suspend fun getBlockHeight(): Result<ULong> {
        val now = System.currentTimeMillis()
        val cached = cachedHeight
        if (cached != null && (now - lastFetchTimestamp) < CACHE_DURATION_MS) {
            return Result.success(cached)
        }

        return withContext(Dispatchers.IO) {
            try {
                val url = URL(MEMPOOL_TIP_URL)
                val connection = url.openConnection() as HttpURLConnection
                connection.requestMethod = "GET"
                connection.connectTimeout = CONNECT_TIMEOUT_MS
                connection.readTimeout = READ_TIMEOUT_MS

                try {
                    val responseCode = connection.responseCode
                    if (responseCode != HttpURLConnection.HTTP_OK) {
                        return@withContext Result.failure(
                            Exception("mempool.space returned HTTP $responseCode")
                        )
                    }

                    val body = connection.inputStream.bufferedReader().readText().trim()
                    val height = body.toULongOrNull()
                        ?: return@withContext Result.failure(
                            Exception("Invalid block height response: $body")
                        )

                    cachedHeight = height
                    lastFetchTimestamp = System.currentTimeMillis()
                    Result.success(height)
                } finally {
                    connection.disconnect()
                }
            } catch (e: Exception) {
                Result.failure(e)
            }
        }
    }
}
