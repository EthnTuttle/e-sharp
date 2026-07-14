package com.pioneerhash.sluicebox.ui.dashboard

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.sluicebox.crypto.HpubKeyManager
import com.pioneerhash.sluicebox.daemon.DaemonConnection
import com.pioneerhash.sluicebox.daemon.DaemonStore
import com.pioneerhash.sluicebox.daemon.EhashRustBridge
import com.pioneerhash.sluicebox.daemon.MiningStatus
import com.pioneerhash.sluicebox.daemon.MintStore
import com.pioneerhash.sluicebox.discovery.DeviceStore
import com.pioneerhash.sluicebox.network.BitaxeApiClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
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
    /** Whether a daemon is paired (used to show setup-required vs dashboard). */
    val isPaired: Boolean = false,
    /** Discovered Bitaxe devices on the local network. */
    val localMiners: List<com.pioneerhash.sluicebox.model.BitaxeDevice> = emptyList(),
    /** This app's hpub for classifying miners. */
    val myHpub: String? = null,
    /** True while miners are being refreshed in background. */
    val isRefreshingMiners: Boolean = false,
    /** True when the current network differs from the network miners were saved on. */
    val networkMismatch: Boolean = false,
    /** The network key where miners were originally saved (for the mismatch banner). */
    val savedNetworkName: String? = null,
    /** Set of miner IPs that failed to respond during the last refresh. */
    val unreachableMiners: Set<String> = emptySet(),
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
    private val mintStore = MintStore(application)
    private val keyManager = HpubKeyManager(application)
    private val deviceStore = DeviceStore(application.applicationContext)
    private val apiClient = BitaxeApiClient()

    private val _uiState = MutableStateFlow(DashboardUiState())
    val uiState: StateFlow<DashboardUiState> = _uiState.asStateFlow()

    private var connection: DaemonConnection? = null
    private var refreshJob: Job? = null
    private var connectJob: Job? = null
    private var currentBackoff = INITIAL_BACKOFF_MS

    init {
        connectToDaemon()
        loadLocalMiners()
    }

    fun refreshLocalMiners() {
        loadLocalMiners()
    }

    private fun loadLocalMiners() {
        _uiState.update { it.copy(isRefreshingMiners = true) }

        // Check for network mismatch: get devices from best available network
        val currentNetworkKey = deviceStore.getCurrentNetworkKey()
        val bestNetwork = deviceStore.getDevicesFromBestNetwork()
        val saved: List<com.pioneerhash.sluicebox.model.BitaxeDevice>
        val mismatch: Boolean
        val savedNetwork: String?

        if (bestNetwork != null) {
            saved = bestNetwork.second
            mismatch = currentNetworkKey != null && currentNetworkKey != bestNetwork.first
            savedNetwork = if (mismatch) bestNetwork.first else null
        } else {
            saved = emptyList()
            mismatch = false
            savedNetwork = null
        }

        if (saved.isNotEmpty()) {
            _uiState.update {
                it.copy(
                    localMiners = saved,
                    networkMismatch = mismatch,
                    savedNetworkName = savedNetwork,
                )
            }
        } else {
            _uiState.update {
                it.copy(networkMismatch = mismatch, savedNetworkName = savedNetwork)
            }
        }

        // Load hpub for classification: prefer daemon, fall back to local key
        viewModelScope.launch(Dispatchers.IO) {
            val info = daemonStore.getDaemonInfo()
            val hpub = info?.hpub ?: keyManager.getOrCreateHpub()
            _uiState.update { it.copy(myHpub = hpub) }
        }
        // Refresh device info in background and track unreachable miners
        viewModelScope.launch(Dispatchers.IO) {
            val refreshed = mutableListOf<com.pioneerhash.sluicebox.model.BitaxeDevice>()
            val unreachable = mutableSetOf<String>()

            for (device in saved) {
                val result = apiClient.getSystemInfo(device.ip, device.port)
                val info = result.getOrNull()
                if (info != null) {
                    refreshed.add(info.toDevice(device.ip, device.port))
                } else {
                    unreachable.add(device.ip)
                }
            }

            if (refreshed.isNotEmpty()) {
                deviceStore.saveDevices(refreshed)
            }
            // Update UI: show refreshed devices first, then unreachable ones with stale data
            val allDevices = refreshed + saved.filter { it.ip in unreachable }
            _uiState.update {
                it.copy(
                    localMiners = allDevices,
                    unreachableMiners = unreachable,
                    isRefreshingMiners = false,
                )
            }
        }
    }

    /**
     * Initiate connection to the paired daemon.
     */
    private fun connectToDaemon() {
        connectJob?.cancel()
        connectJob = viewModelScope.launch(Dispatchers.IO) {
            val info = daemonStore.getDaemonInfo()
            if (info == null) {
                _uiState.update { it.copy(isPaired = false) }
                return@launch
            }

            // Ensure MintStore has the mint node ID if available.
            // Do NOT fall back to info.nodeId — that's the daemon's iroh node, not the mint.
            val mintNodeId = info.mintNodeId
            if (mintNodeId != null) {
                mintStore.migrateFromDaemon(mintNodeId)
            }

            _uiState.update { it.copy(isPaired = true, connectionState = ConnectionState.Connecting) }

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
        refreshJob = viewModelScope.launch(Dispatchers.IO) {
            while (true) {
                fetchStatus()
                delay(REFRESH_INTERVAL_MS)
            }
        }
    }

    /**
     * Fetch mining status from the forge via Iroh RPC, and token balance from the mint.
     * On failure, trigger reconnect with exponential backoff.
     */
    private suspend fun fetchStatus() {
        val conn = connection ?: return

        val statusResult = withTimeoutOrNull(15_000L) {
            conn.getMiningStatus()
        } ?: Result.failure(Exception("Mining status request timed out"))

        // Token balance: use real mint RPC if mintNodeId is available
        val mintNodeId = mintStore.mintNodeId
        val tokenResult = if (mintNodeId != null) {
            withTimeoutOrNull(15_000L) {
                EhashRustBridge.mintGetBalance(mintNodeId)
            } ?: Result.failure(Exception("Mint balance request timed out"))
        } else {
            Result.failure(IllegalStateException("No mint configured"))
        }

        if (statusResult.isSuccess) {
            val status = statusResult.getOrThrow()
            val workers = deriveWorkers(status)
            val tokens = tokenResult.getOrNull()

            val estimatedHeight = tokens?.tranches
                ?.mapNotNull { tranche ->
                    when (val state = tranche.keysetState) {
                        is KeysetStateInfo.Melting -> state.expiresAtHeight
                        is KeysetStateInfo.Calculating -> state.startedAtHeight
                        else -> null
                    }
                }
                ?.maxOrNull()

            _uiState.update {
                it.copy(
                    connectionState = ConnectionState.Connected,
                    miningStatus = status,
                    tokenBalance = tokens ?: it.tokenBalance,
                    workers = workers,
                    currentHeight = estimatedHeight ?: it.currentHeight,
                )
            }
        } else {
            // Connection lost — stop refresh and attempt reconnect
            refreshJob?.cancel()
            refreshJob = null

            val errorMsg = statusResult.exceptionOrNull()?.message ?: "Connection lost"
            if (errorMsg.contains("not paired", ignoreCase = true)) {
                // Forge rejected us — re-pairing is needed; do not retry
                _uiState.update {
                    it.copy(connectionState = ConnectionState.Error("Re-pair with forge needed"))
                }
            } else {
                _uiState.update { it.copy(connectionState = ConnectionState.Error("Connection lost")) }
                scheduleReconnect()
            }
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
        connectJob = viewModelScope.launch(Dispatchers.IO) {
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
