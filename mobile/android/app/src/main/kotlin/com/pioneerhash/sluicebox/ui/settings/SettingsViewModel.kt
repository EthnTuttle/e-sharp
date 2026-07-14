package com.pioneerhash.sluicebox.ui.settings

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.pioneerhash.sluicebox.daemon.DaemonInfo
import com.pioneerhash.sluicebox.daemon.DaemonStore
import com.pioneerhash.sluicebox.daemon.MintStore
import com.pioneerhash.sluicebox.discovery.DeviceStore
import com.pioneerhash.sluicebox.ui.wallet.WalletStore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * Theme preference: System, Dark, or Light.
 */
enum class ThemeMode {
    System,
    Dark,
    Light,
}

/**
 * Multi-step confirmation flow for "Change Mint" (reset).
 */
enum class ResetStep {
    None,
    Warning,
    TypeConfirm,
    FinalConfirm,
}

/**
 * UI state for the settings screen.
 */
data class SettingsUiState(
    val daemonInfo: DaemonInfo? = null,
    val autoMeltEnabled: Boolean = false,
    val bolt12Offer: String = "",
    val workerNameTemplate: String = "{hostname}",
    val themeMode: ThemeMode = ThemeMode.System,
    val deviceCount: Int = 0,
    val appVersion: String = "",
    val configBackupCompleted: Boolean = false,
    val showResetDialog: Boolean = false,
    val showUnpairDialog: Boolean = false,
    val resetStep: ResetStep = ResetStep.None,
)

/**
 * Persistent storage for app settings (worker template, theme).
 */
class SettingsStore(context: Context) {

    companion object {
        private const val PREFS_FILE = "ehash_settings_prefs"
        private const val KEY_WORKER_TEMPLATE = "worker_name_template"
        private const val KEY_THEME_MODE = "theme_mode"
    }

    private val prefs: SharedPreferences =
        context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)

    var workerNameTemplate: String
        get() = prefs.getString(KEY_WORKER_TEMPLATE, "{hostname}") ?: "{hostname}"
        set(value) { prefs.edit().putString(KEY_WORKER_TEMPLATE, value).apply() }

    var themeMode: ThemeMode
        get() {
            val ordinal = prefs.getInt(KEY_THEME_MODE, ThemeMode.System.ordinal)
            return ThemeMode.entries.getOrElse(ordinal) { ThemeMode.System }
        }
        set(value) { prefs.edit().putInt(KEY_THEME_MODE, value.ordinal).apply() }
}

class SettingsViewModel(application: Application) : AndroidViewModel(application) {

    private val daemonStore = DaemonStore(application)
    private val mintStore = MintStore(application)
    private val deviceStore = DeviceStore(application)
    private val walletStore = WalletStore(application)
    private val settingsStore = SettingsStore(application)

    private val _uiState = MutableStateFlow(SettingsUiState())
    val uiState: StateFlow<SettingsUiState> = _uiState.asStateFlow()

    init {
        loadSettings()
    }

    private fun loadSettings() {
        viewModelScope.launch {
            val info = daemonStore.getDaemonInfo()
            val devices = deviceStore.getDevices()
            val appVersion = try {
                val pInfo = getApplication<Application>().packageManager
                    .getPackageInfo(getApplication<Application>().packageName, 0)
                pInfo.versionName ?: "unknown"
            } catch (e: Exception) {
                "unknown"
            }

            _uiState.update {
                it.copy(
                    daemonInfo = info,
                    autoMeltEnabled = walletStore.autoMeltEnabled,
                    bolt12Offer = walletStore.bolt12Offer,
                    workerNameTemplate = settingsStore.workerNameTemplate,
                    themeMode = settingsStore.themeMode,
                    deviceCount = devices.size,
                    appVersion = appVersion,
                    configBackupCompleted = walletStore.configBackupCompleted,
                )
            }
        }
    }

    fun setWorkerNameTemplate(template: String) {
        settingsStore.workerNameTemplate = template
        _uiState.update { it.copy(workerNameTemplate = template) }
    }

    fun setThemeMode(mode: ThemeMode) {
        settingsStore.themeMode = mode
        _uiState.update { it.copy(themeMode = mode) }
    }

    fun updateDeviceCount(count: Int) {
        _uiState.update { it.copy(deviceCount = count) }
    }

    fun showResetDialog() {
        _uiState.update { it.copy(showResetDialog = true, resetStep = ResetStep.Warning) }
    }

    fun dismissResetDialog() {
        _uiState.update { it.copy(showResetDialog = false, resetStep = ResetStep.None) }
    }

    fun advanceResetStep() {
        _uiState.update { state ->
            val nextStep = when (state.resetStep) {
                ResetStep.None -> ResetStep.Warning
                ResetStep.Warning -> ResetStep.TypeConfirm
                ResetStep.TypeConfirm -> ResetStep.FinalConfirm
                ResetStep.FinalConfirm -> ResetStep.FinalConfirm
            }
            state.copy(resetStep = nextStep)
        }
    }

    fun showUnpairDialog() {
        _uiState.update { it.copy(showUnpairDialog = true) }
    }

    fun dismissUnpairDialog() {
        _uiState.update { it.copy(showUnpairDialog = false) }
    }

    /**
     * Unpair from the daemon. Clears stored daemon info and mint association.
     */
    fun unpair(onComplete: () -> Unit) {
        viewModelScope.launch {
            daemonStore.clearDaemonInfo()
            mintStore.clear()
            _uiState.update { it.copy(daemonInfo = null, showUnpairDialog = false) }
            onComplete()
        }
    }

    /**
     * Reset the entire app: clear daemon pairing, mint, wallet prefs, and settings.
     */
    fun resetApp(onComplete: () -> Unit) {
        viewModelScope.launch {
            daemonStore.clearDaemonInfo()
            mintStore.clear()
            walletStore.autoMeltEnabled = false
            walletStore.bolt12Offer = ""
            walletStore.backupCompleted = false
            walletStore.configBackupCompleted = false
            settingsStore.workerNameTemplate = "{hostname}"
            settingsStore.themeMode = ThemeMode.System
            _uiState.update {
                SettingsUiState(appVersion = it.appVersion)
            }
            dismissResetDialog()
            onComplete()
        }
    }
}
