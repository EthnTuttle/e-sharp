package com.pioneerhash.ehash.ui.wallet

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.ehash.daemon.DaemonConnection
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.daemon.EhashRustBridge
import com.pioneerhash.ehash.daemon.MintStore
import com.pioneerhash.ehash.daemon.TokenEvent
import com.pioneerhash.ehash.notifications.EhashNotificationManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking

/**
 * How the wallet is connected to its mint.
 */
enum class ConnectionMode {
    /** No mint connection configured. */
    NotConnected,
    /** Connected directly to a mint via EhashRustBridge. */
    DirectMint,
    /** Connected through a paired daemon. */
    DaemonProxied,
}

/**
 * UI state for the wallet screen.
 */
data class WalletUiState(
    val isLoading: Boolean = true,
    val balance: TokenBalance? = null,
    val recentEvents: List<TokenEvent> = emptyList(),
    val btcPriceUsd: Double = 105_000.0, // Hardcoded placeholder BTC/USD rate
    val error: String? = null,
    /** Estimated current Bitcoin block height (derived from keyset lifecycle data). */
    val currentHeight: ULong? = null,
    /** Current connection mode for the wallet. */
    val connectionMode: ConnectionMode = ConnectionMode.NotConnected,
    /** Display name for the connected mint/daemon (e.g. daemon name or node ID prefix). */
    val connectedName: String? = null,
    /** Epoch millis of the last successful token mint/receive event. */
    val lastMintedAt: Long? = null,
)

class WalletViewModel(application: Application) : AndroidViewModel(application) {

    companion object {
        private const val REFRESH_INTERVAL_MS = 10_000L
        private const val MAX_RECENT_EVENTS = 20
    }

    private val daemonStore = DaemonStore(application)
    private val mintStore = MintStore(application)
    private val walletStore = WalletStore(application)
    private val notificationManager = EhashNotificationManager(application)
    private val offlineCache = com.pioneerhash.ehash.daemon.OfflineCache(application)

    private val _uiState = MutableStateFlow(WalletUiState())
    val uiState: StateFlow<WalletUiState> = _uiState.asStateFlow()

    private var connection: DaemonConnection? = null
    private var refreshJob: Job? = null
    private var eventsJob: Job? = null

    /** Track keyset IDs (tranche indices) already auto-melted to prevent double-melt. */
    private val autoMeltedKeysets = mutableSetOf<UInt>()

    /** Track keyset states already notified to avoid repeat notifications. */
    private val notifiedKeysetStates = mutableMapOf<UInt, KeysetStateInfo>()

    init {
        connectAndSubscribe()
    }

    private fun connectAndSubscribe() {
        viewModelScope.launch {
            // Try daemon-proxied path first
            val info = daemonStore.getDaemonInfo()
            if (info != null) {
                // Migrate mint node ID to MintStore if available
                info.mintNodeId?.let { mintStore.migrateFromDaemon(it) }

                val conn = DaemonConnection(info.nodeId)
                val result = conn.connect()
                if (result.isSuccess) {
                    connection = conn
                    _uiState.update {
                        it.copy(
                            connectionMode = ConnectionMode.DaemonProxied,
                            connectedName = info.daemonName,
                        )
                    }
                    startRefreshLoop()
                    startTokenEventListener()
                    return@launch
                }
                // Daemon connection failed — fall through to direct mint
            }

            // Try direct mint connection via MintStore
            val mintNodeId = mintStore.mintNodeId
            if (mintNodeId != null) {
                _uiState.update {
                    it.copy(
                        connectionMode = ConnectionMode.DirectMint,
                        connectedName = mintNodeId.take(8) + "…",
                    )
                }
                startDirectMintRefreshLoop(mintNodeId)
                return@launch
            }

            // Neither available — show NotConnected state (not an error)
            _uiState.update {
                it.copy(
                    isLoading = false,
                    connectionMode = ConnectionMode.NotConnected,
                )
            }
        }
    }

    /**
     * Refresh loop for direct mint connection (no daemon).
     * Uses EhashRustBridge to query the mint directly.
     */
    private fun startDirectMintRefreshLoop(mintNodeId: String) {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            while (true) {
                fetchDirectMintBalance(mintNodeId)
                delay(REFRESH_INTERVAL_MS)
            }
        }
    }

    private suspend fun fetchDirectMintBalance(mintNodeId: String) {
        val result = EhashRustBridge.mintGetBalance(mintNodeId)
        if (result.isSuccess) {
            val balance = result.getOrThrow()
            val estimatedHeight = estimateCurrentHeight(balance)
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = balance,
                    error = null,
                    currentHeight = estimatedHeight ?: it.currentHeight,
                )
            }
            offlineCache.cacheTokenBalance(balance)
            checkMeltDeadlineNotifications(balance, estimatedHeight)
        } else {
            val cached = offlineCache.getCachedTokenBalance()
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = cached ?: it.balance,
                    error = result.exceptionOrNull()?.message ?: "Failed to fetch balance",
                )
            }
        }
    }

    private fun startRefreshLoop() {
        refreshJob?.cancel()
        refreshJob = viewModelScope.launch {
            while (true) {
                fetchBalance()
                delay(REFRESH_INTERVAL_MS)
            }
        }
    }

    private suspend fun fetchBalance() {
        val conn = connection ?: return
        val result = conn.getTokenBalance()
        if (result.isSuccess) {
            val balance = result.getOrThrow()
            // Estimate current height from the highest entered_at_height in melting keysets.
            // The real chain tip is at or above this — it's our best lower-bound estimate.
            val estimatedHeight = estimateCurrentHeight(balance)
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = balance,
                    error = null,
                    currentHeight = estimatedHeight ?: it.currentHeight,
                )
            }
            // Cache balance for offline use
            offlineCache.cacheTokenBalance(balance)
            // Check melt deadline notifications
            checkMeltDeadlineNotifications(balance, estimatedHeight)
            // Notify on keyset state transitions
            for (tranche in balance.tranches) {
                val previousState = notifiedKeysetStates[tranche.trancheIndex]
                if (previousState != null && previousState != tranche.keysetState) {
                    notificationManager.notifyKeysetStateChange(
                        keysetId = tranche.trancheIndex.toString(),
                        newState = tranche.keysetState,
                    )
                }
                notifiedKeysetStates[tranche.trancheIndex] = tranche.keysetState
            }
            checkAutoMelt(conn, balance)
        } else {
            // Fall back to cached balance when daemon is unreachable
            val cached = offlineCache.getCachedTokenBalance()
            _uiState.update {
                it.copy(
                    isLoading = false,
                    balance = cached ?: it.balance,
                    error = result.exceptionOrNull()?.message ?: "Failed to fetch balance",
                )
            }
        }
    }

    /**
     * Check if any tranches are in Melting state and auto-melt is enabled.
     * Attempts melt for each melting tranche not already handled.
     */
    private suspend fun checkAutoMelt(conn: DaemonConnection, balance: TokenBalance) {
        if (!walletStore.autoMeltEnabled) return
        val bolt12Offer = walletStore.bolt12Offer
        if (bolt12Offer.isBlank()) return

        val meltingTranches = balance.tranches.filter {
            it.keysetState is KeysetStateInfo.Melting && it.trancheIndex !in autoMeltedKeysets
        }

        for (tranche in meltingTranches) {
            autoMeltedKeysets.add(tranche.trancheIndex)
            conn.melt(
                amount = tranche.ehash,
                keysetId = tranche.trancheIndex.toString(),
                bolt11 = bolt12Offer,
            )
        }
    }

    private fun startTokenEventListener() {
        eventsJob?.cancel()
        eventsJob = viewModelScope.launch {
            val conn = connection ?: return@launch
            conn.tokenEvents()
                .catch { /* ignore stream errors */ }
                .collect { event ->
                    _uiState.update { state ->
                        val events = (listOf(event) + state.recentEvents)
                            .take(MAX_RECENT_EVENTS)
                        state.copy(
                            recentEvents = events,
                            lastMintedAt = System.currentTimeMillis(),
                        )
                    }
                    notificationManager.notifyTokenReceived(
                        amount = event.ehashAmount,
                        trancheIndex = event.trancheIndex,
                    )
                }
        }
    }

    fun refresh() {
        viewModelScope.launch { fetchBalance() }
    }

    /**
     * Estimate current Bitcoin block height from keyset lifecycle data.
     * Uses the highest entered_at_height from melting/calculating keysets as a lower bound.
     */
    private fun estimateCurrentHeight(balance: TokenBalance): ULong? {
        return balance.tranches
            .mapNotNull { tranche ->
                when (val state = tranche.keysetState) {
                    is KeysetStateInfo.Melting -> state.expiresAtHeight
                    is KeysetStateInfo.Calculating -> state.startedAtHeight
                    else -> null
                }
            }
            .maxOrNull()
    }

    /**
     * Check for approaching melt deadlines and fire notifications.
     * Called after each balance refresh; fires at most once per keyset per threshold.
     */
    private val notifiedDeadlineKeysets = mutableSetOf<UInt>()

    private fun checkMeltDeadlineNotifications(balance: TokenBalance, currentHeight: ULong?) {
        if (currentHeight == null) return

        for (tranche in balance.tranches) {
            val melting = tranche.keysetState as? KeysetStateInfo.Melting ?: continue
            if (tranche.ehash == 0u.toULong()) continue
            if (tranche.trancheIndex in notifiedDeadlineKeysets) continue

            val expiresAt = melting.expiresAtHeight
            if (expiresAt <= currentHeight) continue

            val blocksRemaining = (expiresAt - currentHeight).toLong()
            val secsRemaining = blocksRemaining * 600L
            val hoursRemaining = secsRemaining / 3600L

            // Notify when less than 48 hours remain
            if (hoursRemaining < 48) {
                notifiedDeadlineKeysets.add(tranche.trancheIndex)
                notificationManager.notifyMeltDeadlineApproaching(
                    ehashAmount = tranche.ehash.toLong(),
                    remainingSeconds = secsRemaining,
                )
            }
        }
    }

    override fun onCleared() {
        super.onCleared()
        refreshJob?.cancel()
        eventsJob?.cancel()
        runBlocking(Dispatchers.IO) {
            connection?.disconnect()
        }
    }
}
