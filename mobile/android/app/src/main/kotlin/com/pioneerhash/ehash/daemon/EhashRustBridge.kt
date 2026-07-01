package com.pioneerhash.ehash.daemon

import com.pioneerhash.ehash.core.ConnectPayload
import com.pioneerhash.ehash.core.DecodedTicket
import com.pioneerhash.ehash.core.Sv1Address
import com.pioneerhash.ehash.core.TranslatorInfo
import com.pioneerhash.ehash.core.discoverTranslator
import com.pioneerhash.ehash.core.getTranslatorSv1Address
import com.pioneerhash.ehash.core.parseConnectQr
import com.pioneerhash.ehash.core.decodeNodeTicket
import com.pioneerhash.ehash.core.generateHpub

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
        } catch (e: Exception) {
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
        } catch (e: Exception) {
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
}
