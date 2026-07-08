package com.pioneerhash.sluicebox.daemon

import android.content.Context
import android.content.SharedPreferences

/**
 * Stores the mint node ID separately from the daemon pairing info.
 * This allows the wallet to talk directly to the mint even if the
 * daemon (forge) layer is refactored.
 */
class MintStore(private val context: Context) {

    companion object {
        private const val PREFS_FILE = "ehash_mint_store"
        private const val KEY_MINT_NODE_ID = "mint_node_id"
    }

    private val prefs: SharedPreferences by lazy {
        context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)
    }

    /**
     * The iroh node ID of the mint (nullable if not yet configured).
     */
    val mintNodeId: String?
        get() = prefs.getString(KEY_MINT_NODE_ID, null)

    /**
     * Persist the mint node ID.
     */
    fun saveMintNodeId(nodeId: String) {
        prefs.edit().putString(KEY_MINT_NODE_ID, nodeId).apply()
    }

    /**
     * Migrate from daemon store: if the daemon pairing contains a mint node ID,
     * persist it here for direct wallet-to-mint communication.
     */
    fun migrateFromDaemon(mintNodeId: String) {
        if (this.mintNodeId == null) {
            saveMintNodeId(mintNodeId)
        }
    }

    /**
     * Clear stored mint info (e.g. on unpair/reset).
     */
    fun clear() {
        prefs.edit().clear().apply()
    }
}
