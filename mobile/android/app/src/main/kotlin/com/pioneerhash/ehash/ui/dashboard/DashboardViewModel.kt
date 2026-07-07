package com.pioneerhash.ehash.ui.dashboard

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.ehash.daemon.DaemonConnection
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.daemon.MiningStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlin.math.min
import kotlin.random.Random

/**
 * Connection state for the daemon link.
 */
sealed class ConnectionState {
    object Disconnected : ConnectionState()
    object Connecting : ConnectionState()
    object Connected : ConnectionState()
    data class Error(val message: String) : ConnectionState()
}

/**
 * Aggregate UI state for the mining dashboard.
 */
data class DashboardUiState(
    val connectionState: ConnectionState = ConnectionState.Disconnected,
    val miningStatus: MiningStatus? = null,
    val tokenBalance: TokenBalance? = null,
    val workers: List<WorkerInfo> = emptyList(),
    /** Estimated current Bitcoin block height (derived from keyset lifecycle data). */
    val currentHeight: ULong? = null,
)

/**
 * Per-worker mining information (derived from stratum user suffix).
 */
data class WorkerInfo(
    val name: String,
    val hashrate: Double,
    val sharesAccepted: Long,
)

class DashboardViewModel(application: Application) : AndroidViewModel(application) {

    companion object {
        private const val REFRESH_INTERVAL_MS = 5_000L
        private const val INITIAL_BACKOFF_MS = 1_000L
        private const val MAX_BACKOFF_MS = 30_000L
        private const val JITTER_MAX_MS = 500L
    }

    private val daemonStore = DaemonStore(application)

    private val _uiState = MutableStateFlow(DashboardUiState())
    val uiState: StateFlow<DashboardUiState> = _uiState.asStateFlow()

    private var connection: DaemonConnection? = null
    private var refreshJob: Job? = null
    private var connectJob: Job? = null
    private var currentBackoff = INITIAL_BACKOFF_MS

    init {
        connectToDaemon()
    }

    /**
     * Initiate connection to the paired daemon.
     */
    private fun connectToDaemon() {
        connectJob?.cancel()
        connectJob = viewModelScope.launch {
            val info = daemonStore.getDaemonInfo()
            if (info == null) {
                _uiState.update { it.copy(connectionState = ConnectionState.Error("No paired daemon found")) }
                return@launch
            }

            _uiState.update { it.copy(connectionState = ConnectionState.Connecting) }

            val conn = DaemonConnection(info.nodeId)
            val result = conn.connect()

            if (result.isSuccess) {
                connection = conn
                currentBackoff = INITIAL_BACKOFF_MS
                _uiState.update { it.copy(connectionState = ConnectionState.Connected) }
                startRefreshLoop()
            } else {
                _uiState.update {
                    it.copy(
                        connectionState = ConnectionState.Error(
                            result.exceptionOrNull()?.message ?: "Connection failed"
                        )
                    )
                }
                scheduleReconnect()
            }
        }
    }

    /**
     * Start the periodic refresh loop (every 5 seconds).
     * Cancels any existing refresh loop first.
     */
    private fun startRefreshLoop() {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            while (true) {
                fetchStatus()
                delay(REFRESH_INTERVAL_MS)
            }
        }
    }

    /**
     * Fetch mining status and token balance from the daemon.
     * On failure, trigger reconnect with exponential backoff.
     */
    private suspend fun fetchStatus() {
        val conn = connection ?: return

        val statusResult = conn.getMiningStatus()
        val tokenResult = conn.getTokenBalance()

        if (statusResult.isSuccess && tokenResult.isSuccess) {
            val status = statusResult.getOrThrow()
            val tokens = tokenResult.getOrThrow()
            val workers = deriveWorkers(status)

            // Estimate current height from keyset lifecycle data
            val estimatedHeight = tokens.tranches
                .mapNotNull { tranche ->
                    when (val state = tranche.keysetState) {
                        is KeysetStateInfo.Melting -> state.expiresAtHeight
                        is KeysetStateInfo.Calculating -> state.startedAtHeight
                        else -> null
                    }
                }
                .maxOrNull()

            _uiState.update {
                it.copy(
                    connectionState = ConnectionState.Connected,
                    miningStatus = status,
                    tokenBalance = tokens,
                    workers = workers,
                    currentHeight = estimatedHeight ?: it.currentHeight,
                )
            }
        } else {
            // Connection lost — stop refresh and attempt reconnect
            refreshJob?.cancel()
            refreshJob = null
            _uiState.update { it.copy(connectionState = ConnectionState.Error("Connection lost")) }
            scheduleReconnect()
        }
    }

    /**
     * Derive per-worker info from mining status.
     *
     * TODO: When the Rust API provides per-worker breakdown via stratum user suffixes,
     * parse that data here. For now, simulate 2 workers splitting the aggregate stats.
     */
    private fun deriveWorkers(status: MiningStatus): List<WorkerInfo> {
        if (!status.isMining) return emptyList()

        // Simulated worker breakdown based on channel count
        val workerCount = status.activeChannels.coerceAtLeast(1)
        return (1..workerCount).map { i ->
            WorkerInfo(
                name = "bitaxe-$i",
                hashrate = status.hashrate / workerCount,
                sharesAccepted = status.sharesAccepted / workerCount,
            )
        }
    }

    /**
     * Schedule a reconnection attempt with exponential backoff and jitter.
     * Backoff: 1s, 2s, 4s, 8s, ..., capped at 30s. Jitter: random 0-500ms.
     */
    private fun scheduleReconnect() {
        connectJob?.cancel()
        connectJob = viewModelScope.launch {
            val jitter = Random.nextLong(0, JITTER_MAX_MS)
            delay(currentBackoff + jitter)
            currentBackoff = min(currentBackoff * 2, MAX_BACKOFF_MS)
            connectToDaemon()
        }
    }

    /**
     * Manually trigger a reconnection attempt (e.g. user tapped "Retry").
     */
    fun reconnect() {
        currentBackoff = INITIAL_BACKOFF_MS
        connectToDaemon()
    }

    /**
     * Disconnect and clean up when ViewModel is cleared.
     * Note: viewModelScope is already cancelled when onCleared() runs,
     * so we use runBlocking on Dispatchers.IO for the lightweight disconnect call.
     */
    override fun onCleared() {
        super.onCleared()
        refreshJob?.cancel()
        connectJob?.cancel()
        runBlocking(Dispatchers.IO) {
            connection?.disconnect()
        }
    }
}
