package com.pioneerhash.sluicebox.daemon

import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.MeltResult
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.ehash.core.TrancheBalance
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlin.random.Random

/**
 * Kotlin stub mirroring the Rust DaemonConnection in crates/ehash-mobile-core/src/daemon.rs.
 *
 * TODO: Replace this entire class with UniFFI-generated bindings. The Rust side exposes:
 *   - DaemonConnection::connect()
 *   - DaemonConnection::pair(pair_token, hpub)
 *   - DaemonConnection::get_mining_status()
 *   - DaemonConnection::disconnect()
 *
 * Token balance and melt operations have moved to the mint connection (see EhashRustBridge).
 *
 * For now, all methods return simulated data with realistic delays.
 */
class DaemonConnection(private val nodeId: String) {

    private var connected = false

    /**
     * Establish connection to the ehash daemon identified by [nodeId].
     *
     * TODO: Replace with UniFFI call to Rust DaemonConnection::connect()
     */
    suspend fun connect(): Result<Unit> {
        // Simulate network handshake latency
        delay(Random.nextLong(200, 600))
        connected = true
        return Result.success(Unit)
    }

    /**
     * Pair this mobile device with the daemon using the one-time [pairToken]
     * and the device's [hpub] (public key for receiving e-cash tokens).
     *
     * TODO: Replace with UniFFI call to Rust DaemonConnection::pair(pair_token, hpub)
     */
    suspend fun pair(pairToken: String, hpub: String): Result<PairAck> {
        // Simulate pairing handshake
        delay(Random.nextLong(300, 800))
        if (!connected) {
            return Result.failure(IllegalStateException("Not connected to daemon"))
        }
        return Result.success(
            PairAck(
                daemonName = "ehash-daemon-${nodeId.take(6)}",
                nodeId = nodeId,
                version = "0.3.0",
            )
        )
    }

    /**
     * Fetch current mining status from the daemon.
     *
     * TODO: Replace with UniFFI call to Rust DaemonConnection::get_mining_status()
     */
    suspend fun getMiningStatus(): Result<MiningStatus> {
        // Simulate RPC round-trip
        delay(Random.nextLong(50, 150))
        if (!connected) {
            return Result.failure(IllegalStateException("Not connected to daemon"))
        }
        return Result.success(
            MiningStatus(
                isMining = true,
                hashrate = Random.nextDouble(450.0, 650.0), // GH/s typical for Bitaxe
                sharesSubmitted = 1_247 + Random.nextLong(0, 20),
                sharesAccepted = 1_235 + Random.nextLong(0, 15),
                uptimeSecs = 86_400 + Random.nextLong(0, 3_600),
                upstream = "stratum+tcp://pool.ehash.dev:3333",
                mode = "pool",
                activeChannels = 2,
            )
        )
    }

    /**
     * Stream log lines from the daemon, optionally filtered by [filter] level.
     *
     * TODO: Replace with real StreamLogs RPC via UniFFI.
     * Currently returns a simulated Flow emitting sample log lines.
     */
    fun streamLogs(filter: LogLevel? = null): Flow<LogLine> = flow {
        val sampleMessages = listOf(
            LogLine(System.currentTimeMillis() - 5000, LogLevel.Info, "Stratum connection established to pool.ehash.dev:3333"),
            LogLine(System.currentTimeMillis() - 4500, LogLevel.Debug, "Received mining.notify job_id=a3f2"),
            LogLine(System.currentTimeMillis() - 4000, LogLevel.Info, "New block template height=854321 diff=3.2T"),
            LogLine(System.currentTimeMillis() - 3500, LogLevel.Debug, "Distributing work to 2 downstream channels"),
            LogLine(System.currentTimeMillis() - 3000, LogLevel.Info, "Share accepted share_id=1248 diff=512"),
            LogLine(System.currentTimeMillis() - 2500, LogLevel.Warn, "Channel 2 latency elevated: 340ms"),
            LogLine(System.currentTimeMillis() - 2000, LogLevel.Info, "Token minting: 150 e# from tranche #0"),
            LogLine(System.currentTimeMillis() - 1500, LogLevel.Debug, "Heartbeat sent to peer node"),
            LogLine(System.currentTimeMillis() - 1000, LogLevel.Error, "Channel 2 reconnect failed (attempt 1/5)"),
            LogLine(System.currentTimeMillis() - 500, LogLevel.Info, "Channel 2 reconnected successfully"),
        )

        for (line in sampleMessages) {
            if (filter == null || line.level.ordinal >= filter.ordinal) {
                emit(line)
                delay(200)
            }
        }

        // Simulate ongoing log stream
        var counter = 0
        while (true) {
            delay(2000)
            counter++
            val level = when {
                counter % 10 == 0 -> LogLevel.Warn
                counter % 7 == 0 -> LogLevel.Debug
                else -> LogLevel.Info
            }
            val msg = LogLine(
                timestamp = System.currentTimeMillis(),
                level = level,
                message = "Share accepted share_id=${1248 + counter} diff=${Random.nextInt(256, 1024)}",
            )
            if (filter == null || msg.level.ordinal >= filter.ordinal) {
                emit(msg)
            }
        }
    }

    /**
     * Stream token events from the daemon (simulating mining income).
     *
     * TODO: Replace with real TokenEvent stream via UniFFI.
     * Currently emits a simulated token event every ~30 seconds.
     */
    fun tokenEvents(): Flow<TokenEvent> = flow {
        while (true) {
            delay(Random.nextLong(25_000, 35_000))
            if (connected) {
                emit(
                    TokenEvent(
                        ehashAmount = Random.nextLong(50, 500),
                        keysetId = "keyset_${Random.nextInt(1000, 9999)}",
                        trancheIndex = Random.nextInt(0, 4),
                    )
                )
            }
        }
    }

    /**
     * Fetch token balance from the mint via daemon.
     *
     * TODO: Replace with real mint RPC via EhashRustBridge.mintGetBalance()
     */
    suspend fun getTokenBalance(): Result<TokenBalance> {
        delay(Random.nextLong(100, 300))
        if (!connected) return Result.failure(IllegalStateException("Not connected"))
        return Result.success(
            TokenBalance(
                totalEhash = 15_000u.toULong(),
                tranches = listOf(
                    TrancheBalance(
                        trancheIndex = 0u,
                        ehash = 10_000u.toULong(),
                        keysetState = KeysetStateInfo.Active,
                        estimatedSats = 5_000u.toULong(),
                    ),
                    TrancheBalance(
                        trancheIndex = 1u,
                        ehash = 5_000u.toULong(),
                        keysetState = KeysetStateInfo.Melting(1.8, 870_000u.toULong()),
                        estimatedSats = 2_500u.toULong(),
                    ),
                ),
                estimatedSats = 7_500u.toULong(),
            )
        )
    }

    /**
     * Melt tokens: exchange ehash for sats via Lightning.
     *
     * TODO: Replace with real mint melt RPC via EhashRustBridge.mintCreateMeltQuote()
     */
    suspend fun melt(amount: ULong, keysetId: String, bolt11: String): Result<MeltResult> {
        delay(Random.nextLong(500, 1500))
        if (!connected) return Result.failure(IllegalStateException("Not connected"))
        return Result.success(
            MeltResult(
                satAmount = amount / 2u.toULong(),
                paymentPreimage = "0".repeat(64),
            )
        )
    }

    /**
     * Disconnect from the daemon cleanly.
     *
     * TODO: Replace with UniFFI call to Rust DaemonConnection::disconnect()
     */
    suspend fun disconnect() {
        delay(50)
        connected = false
    }
}
