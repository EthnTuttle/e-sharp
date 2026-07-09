package com.pioneerhash.sluicebox.daemon

/**
 * Types for the daemon layer.
 *
 * TokenBalance, TrancheBalance, MeltResult, KeysetStateInfo, and MiningStatusResult
 * are provided by the UniFFI-generated bindings in com.pioneerhash.ehash.core.
 * This file contains only Kotlin-side types used by the DashboardViewModel.
 */

/**
 * Mining status as presented to the UI layer.
 * Mapped from the UniFFI [com.pioneerhash.ehash.core.MiningStatusResult].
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

data class PairAck(
    val daemonName: String,
    val nodeId: String,
    val version: String,
)

// --- Legacy types kept for LogViewerScreen compilation (screen is unreachable) ---

data class LogLine(
    val timestamp: Long,
    val level: LogLevel,
    val message: String,
)

enum class LogLevel { Trace, Debug, Info, Warn, Error }
