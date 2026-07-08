package com.pioneerhash.sluicebox.daemon

import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.MeltResult
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.ehash.core.TrancheBalance

/**
 * Types for the daemon layer.
 *
 * TokenBalance, TrancheBalance, MeltResult, and KeysetStateInfo are provided by
 * the UniFFI-generated bindings in com.pioneerhash.ehash.core.
 * This file contains only daemon-specific types not in UniFFI.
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

data class TokenEvent(
    val ehashAmount: Long,
    val keysetId: String,
    val trancheIndex: Int,
)

data class LogLine(
    val timestamp: Long,
    val level: LogLevel,
    val message: String,
)

enum class LogLevel { Trace, Debug, Info, Warn, Error }
