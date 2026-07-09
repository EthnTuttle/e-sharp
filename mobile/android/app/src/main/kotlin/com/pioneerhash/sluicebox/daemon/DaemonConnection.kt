package com.pioneerhash.sluicebox.daemon

/**
 * Thin wrapper over the UniFFI-exported [EhashRustBridge.getMiningStatus] call.
 *
 * This class exists only to keep the DashboardViewModel's connection lifecycle
 * (connect/disconnect/reconnect) in one place. The actual RPC is a stateless
 * UniFFI free-function; the "connection" is implicit in Iroh's QUIC layer.
 */
class DaemonConnection(private val nodeId: String) {

    @Volatile
    private var connected = false

    /**
     * Mark this connection as ready. The Iroh layer creates ephemeral connections
     * per-RPC, so there is no persistent socket to open; this validates the nodeId
     * format upfront and sets the connected flag.
     */
    suspend fun connect(): Result<Unit> {
        return try {
            // Validate that nodeId looks like a 64-char hex Iroh node ID
            if (nodeId.length != 64 || !nodeId.all { it in '0'..'9' || it in 'a'..'f' }) {
                return Result.failure(IllegalArgumentException("Invalid node ID: $nodeId"))
            }
            connected = true
            Result.success(Unit)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    /**
     * Fetch current mining status from the forge via the real Iroh RPC.
     */
    suspend fun getMiningStatus(): Result<MiningStatus> {
        if (!connected) {
            return Result.failure(IllegalStateException("Not connected to daemon"))
        }
        return EhashRustBridge.getMiningStatus(nodeId).map { result ->
            MiningStatus(
                isMining = result.isMining,
                hashrate = result.hashrate,
                sharesSubmitted = result.sharesSubmitted.toLong(),
                sharesAccepted = result.sharesAccepted.toLong(),
                uptimeSecs = result.uptimeSecs.toLong(),
                upstream = result.upstream.ifEmpty { null },
                mode = result.mode,
                activeChannels = result.activeChannels.toInt(),
            )
        }
    }

    /**
     * Disconnect: clear connected flag. No persistent socket to close.
     */
    suspend fun disconnect() {
        connected = false
    }
}
