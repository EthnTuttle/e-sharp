package com.pioneerhash.sluicebox.daemon

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Persistent encrypted storage for paired daemon information.
 * Uses EncryptedSharedPreferences with AES256_GCM encryption.
 */
class DaemonStore(private val context: Context) {

    companion object {
        private const val PREFS_FILE = "ehash_daemon_prefs"
        private const val KEY_NODE_ID = "daemon_node_id"
        private const val KEY_DAEMON_NAME = "daemon_name"
        private const val KEY_PAIRED_AT = "paired_at"
        private const val KEY_HPUB = "hpub"
        private const val KEY_MINT_NODE_ID = "mint_node_id"
    }

    private val prefs: SharedPreferences by lazy {
        val masterKey = MasterKey.Builder(context)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()

        EncryptedSharedPreferences.create(
            context,
            PREFS_FILE,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }

    /**
     * Save paired daemon information. Runs on IO dispatcher to avoid blocking main thread.
     */
    suspend fun saveDaemonInfo(info: DaemonInfo) = withContext(Dispatchers.IO) {
        prefs.edit()
            .putString(KEY_NODE_ID, info.nodeId)
            .putString(KEY_DAEMON_NAME, info.daemonName)
            .putLong(KEY_PAIRED_AT, info.pairedAt)
            .putString(KEY_HPUB, info.hpub)
            .putString(KEY_MINT_NODE_ID, info.mintNodeId)
            .apply()
    }

    /**
     * Retrieve stored daemon information, or null if not yet paired.
     * Runs on IO dispatcher to avoid blocking main thread.
     */
    suspend fun getDaemonInfo(): DaemonInfo? = withContext(Dispatchers.IO) {
        val nodeId = prefs.getString(KEY_NODE_ID, null) ?: return@withContext null
        val daemonName = prefs.getString(KEY_DAEMON_NAME, null) ?: return@withContext null
        val pairedAt = prefs.getLong(KEY_PAIRED_AT, 0L)
        val hpub = prefs.getString(KEY_HPUB, null) ?: return@withContext null
        val mintNodeId = prefs.getString(KEY_MINT_NODE_ID, null)

        DaemonInfo(
            nodeId = nodeId,
            daemonName = daemonName,
            pairedAt = pairedAt,
            hpub = hpub,
            mintNodeId = mintNodeId,
        )
    }

    /**
     * Check if daemon is paired (synchronous, safe for quick UI decisions).
     * SharedPreferences is loaded once and cached in memory, so this does not perform I/O.
     */
    fun isPaired(): Boolean = prefs.getString(KEY_NODE_ID, null) != null

    /**
     * Clear all stored daemon pairing data (unpair).
     * Runs on IO dispatcher to avoid blocking main thread.
     */
    suspend fun clearDaemonInfo() = withContext(Dispatchers.IO) {
        prefs.edit().clear().apply()
    }
}

/**
 * Data class representing a paired daemon's stored information.
 */
data class DaemonInfo(
    val nodeId: String,
    val daemonName: String,
    val pairedAt: Long,
    val hpub: String,
    val mintNodeId: String? = null,
)
