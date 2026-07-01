package com.pioneerhash.ehash.daemon

/**
 * Kotlin data classes mirroring the Rust types in crates/ehash-mobile-core/src/types.rs.
 *
 * TODO: Replace these with UniFFI-generated bindings once the Rust → Kotlin bridge is wired.
 */

data class MiningStatus(
    val isMining: Boolean,
    val hashrate: Double,
    val sharesSubmitted: Long,
    val sharesAccepted: Long,
    val uptimeSecs: Long,
    val upstream: String?,
    val mode: String,
    val activeChannels: Int,
)

data class TokenBalance(
    val totalEhash: Long,
    val tranches: List<TrancheBalance>,
    val estimatedSats: Long,
)

data class TrancheBalance(
    val trancheIndex: Int,
    val ehash: Long,
    val keysetState: KeysetState,
    val estimatedSats: Long,
)

enum class KeysetState { Active, Calculating, Melting, Expired }

data class PairAck(
    val daemonName: String,
    val nodeId: String,
    val version: String,
)

data class TokenEvent(
    val ehashAmount: Long,
    val keysetId: String,
    val trancheIndex: Int,
)

data class MeltResult(
    val state: String, // "paid", "pending", "failed"
    val satAmount: Long,
    val paymentPreimage: String?,
)

data class LogLine(
    val timestamp: Long,
    val level: LogLevel,
    val message: String,
)

enum class LogLevel { Trace, Debug, Info, Warn, Error }
