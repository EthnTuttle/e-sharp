package com.pioneerhash.sluicebox.daemon

import com.pioneerhash.ehash.core.ConnectPayload
import com.pioneerhash.ehash.core.DecodedTicket
import com.pioneerhash.ehash.core.HarvestResult
import com.pioneerhash.ehash.core.ImportResult
import com.pioneerhash.ehash.core.MeltQuoteResponse
import com.pioneerhash.ehash.core.MiningStatusResult
import com.pioneerhash.ehash.core.PairResult
import com.pioneerhash.ehash.core.ServiceHealth
import com.pioneerhash.ehash.core.Sv1Address
import com.pioneerhash.ehash.core.SwapResult
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.ehash.core.TranslatorInfo
import com.pioneerhash.ehash.core.discoverTranslator
import com.pioneerhash.ehash.core.getMiningStatus
import com.pioneerhash.ehash.core.getTranslatorSv1Address
import com.pioneerhash.ehash.core.harvestFromForge
import com.pioneerhash.ehash.core.importToken
import com.pioneerhash.ehash.core.mintCreateMeltQuote
import com.pioneerhash.ehash.core.mintGetBalance
import com.pioneerhash.ehash.core.mintHealthCheck
import com.pioneerhash.ehash.core.pairWithForge
import com.pioneerhash.ehash.core.parseConnectQr
import com.pioneerhash.ehash.core.decodeNodeTicket
import com.pioneerhash.ehash.core.generateHpub
import com.pioneerhash.ehash.core.swapPendingProofs

/**
 * Bridge to the Rust ehash-mobile-core library via UniFFI.
 *
 * Wraps raw UniFFI functions with Kotlin-idiomatic error handling.
 * All functions that call Rust are wrapped in try/catch to convert
 * UniFFI exceptions into Kotlin Result types.
 */
object EhashRustBridge {

    /**
     * Discover an ehash Translator on the local network via mDNS.
     * Returns null if no translator is found within the timeout.
     */
    suspend fun discoverTranslator(timeoutMs: Long): TranslatorInfo? {
        return try {
            com.pioneerhash.ehash.core.discoverTranslator(timeoutMs.toUInt())
        } catch (e: Throwable) {
            null
        }
    }

    /**
     * Query the SV1 listen address from a known Translator by its node ID.
     */
    suspend fun getTranslatorSv1Address(nodeId: String): Result<Sv1Address> {
        return try {
            Result.success(com.pioneerhash.ehash.core.getTranslatorSv1Address(nodeId))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Parse an ehash://connect QR code string into its components.
     */
    fun parseConnectQr(qrString: String): Result<ConnectPayload> {
        return try {
            Result.success(com.pioneerhash.ehash.core.parseConnectQr(qrString))
        } catch (e: Throwable) {
            Result.failure(e)
        }
    }

    /**
     * Decode/validate an Iroh node ticket string and extract the node ID.
     */
    fun decodeNodeTicket(ticket: String): Result<DecodedTicket> {
        return try {
            Result.success(com.pioneerhash.ehash.core.decodeNodeTicket(ticket))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Generate a new secp256k1 keypair and return the bech32m "hpub1..." public key.
     */
    fun generateHpub(): String {
        return com.pioneerhash.ehash.core.generateHpub()
    }

    // --- Mint connection methods (delegated to Rust via Iroh RPC to mint node) ---

    /**
     * Fetch the current token balance from the mint identified by [mintNodeId].
     */
    suspend fun mintGetBalance(mintNodeId: String): Result<TokenBalance> {
        return try {
            Result.success(com.pioneerhash.ehash.core.mintGetBalance(mintNodeId))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Check the health/availability of the mint identified by [mintNodeId].
     */
    suspend fun mintHealthCheck(mintNodeId: String): Result<ServiceHealth> {
        return try {
            Result.success(com.pioneerhash.ehash.core.mintHealthCheck(mintNodeId))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Create a melt quote on the mint — estimates fee and reserves funds for a Lightning payment.
     */
    suspend fun mintCreateMeltQuote(
        mintNodeId: String,
        keysetId: String,
        amount: Long,
        bolt11: String,
    ): Result<MeltQuoteResponse> {
        return try {
            Result.success(
                com.pioneerhash.ehash.core.mintCreateMeltQuote(mintNodeId, keysetId, amount.toULong(), bolt11)
            )
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    // --- Pairing ---

    /**
     * Pair with a forge using a one-time pair token.
     * Returns node_id, daemon_name, and mint_node_id from the forge's PairAck.
     */
    suspend fun pairWithForge(forgeNodeId: String, pairToken: String, hpub: String): Result<PairResult> {
        return try {
            Result.success(com.pioneerhash.ehash.core.pairWithForge(forgeNodeId, pairToken, hpub))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    // --- Mining status ---

    /**
     * Get the current mining status from the forge (paired daemon).
     * Returns a [MiningStatusResult] with real-time mining statistics.
     */
    suspend fun getMiningStatus(forgeNodeId: String): Result<MiningStatusResult> {
        return try {
            Result.success(com.pioneerhash.ehash.core.getMiningStatus(forgeNodeId))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    // --- Harvest & swap methods ---

    /**
     * Harvest available tokens from the forge (paired daemon).
     * Returns a [HarvestResult] with the cashuB token and amount, or null token if nothing available.
     */
    suspend fun harvestFromForge(forgeNodeId: String): Result<HarvestResult> {
        return try {
            Result.success(com.pioneerhash.ehash.core.harvestFromForge(forgeNodeId))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Import a cashuB token string into the local proof store.
     */
    fun importToken(tokenStr: String, storePath: String): Result<ImportResult> {
        return try {
            Result.success(com.pioneerhash.ehash.core.importToken(tokenStr, storePath))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Swap all unswapped proofs at the mint for fresh signatures.
     * This should be called in the background after a successful harvest/import.
     */
    suspend fun swapPendingProofs(mintNodeId: String, storePath: String): Result<SwapResult> {
        return try {
            Result.success(com.pioneerhash.ehash.core.swapPendingProofs(mintNodeId, storePath))
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
}
