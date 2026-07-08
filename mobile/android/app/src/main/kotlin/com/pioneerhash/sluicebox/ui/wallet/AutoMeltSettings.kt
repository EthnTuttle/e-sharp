package com.pioneerhash.sluicebox.ui.wallet

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.pioneerhash.sluicebox.R

/**
 * Persistent storage for auto-melt settings.
 */
class WalletStore(context: Context) {

    companion object {
        private const val PREFS_FILE = "ehash_wallet_prefs"
        private const val KEY_AUTO_MELT_ENABLED = "auto_melt_enabled"
        private const val KEY_BOLT12_OFFER = "bolt12_offer"
        private const val KEY_BACKUP_COMPLETED = "backup_completed"
        private const val KEY_CONFIG_BACKUP_COMPLETED = "config_backup_completed"
    }

    private val prefs: SharedPreferences =
        context.getSharedPreferences(PREFS_FILE, Context.MODE_PRIVATE)

    var autoMeltEnabled: Boolean
        get() = prefs.getBoolean(KEY_AUTO_MELT_ENABLED, false)
        set(value) { prefs.edit().putBoolean(KEY_AUTO_MELT_ENABLED, value).apply() }

    var bolt12Offer: String
        get() = prefs.getString(KEY_BOLT12_OFFER, "") ?: ""
        set(value) { prefs.edit().putString(KEY_BOLT12_OFFER, value).apply() }

    var backupCompleted: Boolean
        get() = prefs.getBoolean(KEY_BACKUP_COMPLETED, false)
        set(value) { prefs.edit().putBoolean(KEY_BACKUP_COMPLETED, value).apply() }

    var configBackupCompleted: Boolean
        get() = prefs.getBoolean(KEY_CONFIG_BACKUP_COMPLETED, false)
        set(value) { prefs.edit().putBoolean(KEY_CONFIG_BACKUP_COMPLETED, value).apply() }
}

@Composable
fun AutoMeltSettings(
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val walletStore = remember { WalletStore(context) }

    var autoMeltEnabled by remember { mutableStateOf(walletStore.autoMeltEnabled) }
    var bolt12Offer by remember { mutableStateOf(walletStore.bolt12Offer) }

    ElevatedCard(
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = stringResource(R.string.auto_melt_title),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.auto_melt_toggle),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.weight(1f),
                )
                Switch(
                    checked = autoMeltEnabled,
                    onCheckedChange = { enabled ->
                        autoMeltEnabled = enabled
                        walletStore.autoMeltEnabled = enabled
                    },
                )
            }

            if (autoMeltEnabled) {
                OutlinedTextField(
                    value = bolt12Offer,
                    onValueChange = { value ->
                        bolt12Offer = value
                        walletStore.bolt12Offer = value
                    },
                    label = { Text(stringResource(R.string.auto_melt_offer_label)) },
                    placeholder = { Text(stringResource(R.string.auto_melt_offer_placeholder)) },
                    modifier = Modifier.fillMaxWidth(),
                    minLines = 2,
                    maxLines = 4,
                    supportingText = {
                        Text(stringResource(R.string.auto_melt_offer_hint))
                    },
                )
            }
        }
    }
}
