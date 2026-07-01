package com.pioneerhash.ehash.daemon

import kotlinx.coroutines.delay
import kotlin.random.Random

/**
 * Kotlin stub mirroring the Rust DaemonConnection in crates/ehash-mobile-core/src/daemon.rs.
 *
 * TODO: Replace this entire class with UniFFI-generated bindings. The Rust side exposes:
 *   - DaemonConnection::connect()
 *   - DaemonConnection::pair(pair_token, hpub)
 *   - DaemonConnection::get_mining_status()
 *   - DaemonConnection::get_tokens()
 *   - DaemonConnection::disconnect()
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
     * Fetch current token (e-cash) balance from the daemon.
     *
     * TODO: Replace with UniFFI call to Rust DaemonConnection::get_tokens()
     */
    suspend fun getTokenBalance(): Result<TokenBalance> {
        // Simulate RPC round-trip
        delay(Random.nextLong(50, 150))
        if (!connected) {
            return Result.failure(IllegalStateException("Not connected to daemon"))
        }
        return Result.success(
            TokenBalance(
                totalEhash = 42_000,
                estimatedSats = 8_400,
                tranches = listOf(
                    TrancheBalance(
                        trancheIndex = 0,
                        ehash = 30_000,
                        keysetState = KeysetState.Active,
                        estimatedSats = 6_000,
                    ),
                    TrancheBalance(
                        trancheIndex = 1,
                        ehash = 12_000,
                        keysetState = KeysetState.Calculating,
                        estimatedSats = 2_400,
                    ),
                ),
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
