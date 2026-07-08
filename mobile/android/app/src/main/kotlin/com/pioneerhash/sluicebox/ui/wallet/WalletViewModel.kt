package com.pioneerhash.sluicebox.ui.wallet

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.ehash.core.KeysetStateInfo
import com.pioneerhash.ehash.core.TokenBalance
import com.pioneerhash.sluicebox.daemon.DaemonStore
import com.pioneerhash.sluicebox.daemon.EhashRustBridge
import com.pioneerhash.sluicebox.daemon.MintStore
import com.pioneerhash.sluicebox.notifications.EhashNotificationManager
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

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
    /** Paired but missing mint node ID — user needs to re-pair with a newer QR. */
    RepairNeeded,
}

/**
 * UI state for the wallet screen.
 */
data class WalletUiState(
    val isLoading: Boolean = true,
    val balance: TokenBalance? = null,
    val btcPriceUsd: Double = 105_000.0,
    val error: String? = null,
    val currentHeight: ULong? = null,
    val connectionMode: ConnectionMode = ConnectionMode.NotConnected,
    val connectedName: String? = null,
    val lastMintedAt: Long? = null,
    val backupCompleted: Boolean = false,
    val blockHeightMismatch: Boolean = false,
    val blockHeightMismatchDetail: String? = null,
)

class WalletViewModel(application: Application) : AndroidViewModel(application) {

    companion object {
        private const val REFRESH_INTERVAL_MS = 10_000L
    }

    private val daemonStore = DaemonStore(application)
    private val mintStore = MintStore(application)
    private val walletStore = WalletStore(application)
    private val notificationManager = EhashNotificationManager(application)
    private val offlineCache = com.pioneerhash.sluicebox.daemon.OfflineCache(application)

    private val _uiState = MutableStateFlow(WalletUiState())
    val uiState: StateFlow<WalletUiState> = _uiState.asStateFlow()

    private var refreshJob: Job? = null

    /** Track keyset IDs (tranche indices) already auto-melted to prevent double-melt. */
    private val autoMeltedKeysets = mutableSetOf<UInt>()

    /** Previous block height from mint — used to detect changes for mempool spot-check. */
    private var previousHeight: ULong? = null

    /** Track keyset states already notified to avoid repeat notifications. */
    private val notifiedKeysetStates = mutableMapOf<UInt, KeysetStateInfo>()

    init {
        loadBackupState()
        connectAndSubscribe()
    }

    private fun loadBackupState() {
        _uiState.update { it.copy(backupCompleted = walletStore.backupCompleted) }
    }

    private fun connectAndSubscribe() {
        viewModelScope.launch {
            // Try daemon-proxied path first — use its mintNodeId for real balance queries.
            val info = daemonStore.getDaemonInfo()
            if (info != null) {
                val mintNodeId = info.mintNodeId
                if (mintNodeId == null) {
                    _uiState.update {
                        it.copy(
                            isLoading = false,
                            connectionMode = ConnectionMode.RepairNeeded,
                        )
                    }
                    return@launch
                }
                mintStore.migrateFromDaemon(mintNodeId)

                _uiState.update {
                    it.copy(
                        connectionMode = ConnectionMode.DaemonProxied,
                        connectedName = info.daemonName,
                    )
                }
                startDirectMintRefreshLoop(mintNodeId)
                return@launch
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

            // Spot-check block height against mempool.space when mint reports a change
            if (estimatedHeight != null && estimatedHeight != previousHeight) {
                previousHeight = estimatedHeight
                viewModelScope.launch {
                    val mempoolResult = MempoolBlockValidator.getBlockHeight()
                    mempoolResult.onSuccess { mempoolHeight ->
                        val diff = if (estimatedHeight > mempoolHeight) {
                            estimatedHeight - mempoolHeight
                        } else {
                            mempoolHeight - estimatedHeight
                        }
                        if (diff > 2u.toULong()) {
                            _uiState.update {
                                it.copy(
                                    blockHeightMismatch = true,
                                    blockHeightMismatchDetail = "Mint reports block ${estimatedHeight}, mempool.space reports $mempoolHeight",
                                )
                            }
                        } else {
                            _uiState.update {
                                it.copy(
                                    blockHeightMismatch = false,
                                    blockHeightMismatchDetail = null,
                                )
                            }
                        }
                    }
                }
            }

            checkMeltDeadlineNotifications(balance, estimatedHeight)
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
            checkAutoMelt(mintNodeId, balance)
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

    /**
     * Check if any tranches are in Melting state and auto-melt is enabled.
     * Uses EhashRustBridge to execute the melt via the mint.
     */
    private suspend fun checkAutoMelt(mintNodeId: String, balance: TokenBalance) {
        if (!walletStore.autoMeltEnabled) return
        val bolt12Offer = walletStore.bolt12Offer
        if (bolt12Offer.isBlank()) return

        val meltingTranches = balance.tranches.filter {
            it.keysetState is KeysetStateInfo.Melting && it.trancheIndex !in autoMeltedKeysets
        }

        for (tranche in meltingTranches) {
            autoMeltedKeysets.add(tranche.trancheIndex)
            EhashRustBridge.mintCreateMeltQuote(
                mintNodeId = mintNodeId,
                keysetId = tranche.trancheIndex.toString(),
                amount = tranche.ehash.toLong(),
                bolt11 = bolt12Offer,
            )
        }
    }

    fun refresh() {
        loadBackupState()
        val mintNodeId = mintStore.mintNodeId ?: return
        viewModelScope.launch { fetchDirectMintBalance(mintNodeId) }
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
    }
}
