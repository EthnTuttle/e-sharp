package com.pioneerhash.sluicebox.ui.settings

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.pioneerhash.sluicebox.R
import com.pioneerhash.sluicebox.daemon.MintStore

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(
    viewModel: SettingsViewModel = viewModel(),
    onUnpaired: () -> Unit = {},
    onReset: () -> Unit = {},
    onNavigateToMinerSetup: () -> Unit = {},
    onNavigateToConfigExport: () -> Unit = {},
) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val mintStore = remember { MintStore(context.applicationContext) }
    val mintNodeId = mintStore.mintNodeId

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.nav_settings)) },
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Paired Daemon section
            SettingsSectionHeader(title = stringResource(R.string.settings_daemon_section))

            if (state.daemonInfo != null) {
                val info = state.daemonInfo!!
                ElevatedCard(
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = info.daemonName,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = info.nodeId.take(16) + "...",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(modifier = Modifier.height(4.dp))
                        OutlinedButton(
                            onClick = { viewModel.showUnpairDialog() },
                            colors = ButtonDefaults.outlinedButtonColors(
                                contentColor = MaterialTheme.colorScheme.error,
                            ),
                        ) {
                            Text(stringResource(R.string.settings_unpair))
                        }
                    }
                }
            } else {
                Text(
                    text = stringResource(R.string.settings_no_daemon),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            HorizontalDivider()

            // Mint Connection section
            SettingsSectionHeader(title = "Mint Connection")

            if (mintNodeId != null) {
                ElevatedCard(
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "Connected",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = mintNodeId.take(16) + "...",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = "via Forge",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            } else {
                Text(
                    text = "No mint configured",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            HorizontalDivider()

            // Auto-melt section
            SettingsSectionHeader(title = stringResource(R.string.settings_auto_melt_section))

            ElevatedCard(
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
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
                            checked = state.autoMeltEnabled,
                            onCheckedChange = null, // Read-only; managed in wallet
                            enabled = false,
                        )
                    }
                    if (state.bolt12Offer.isNotBlank()) {
                        Text(
                            text = state.bolt12Offer.take(24) + "...",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            HorizontalDivider()

            // Worker name template
            SettingsSectionHeader(title = stringResource(R.string.settings_worker_section))

            OutlinedTextField(
                value = state.workerNameTemplate,
                onValueChange = { viewModel.setWorkerNameTemplate(it) },
                label = { Text(stringResource(R.string.settings_worker_template_label)) },
                supportingText = { Text(stringResource(R.string.settings_worker_template_hint)) },
                modifier = Modifier.fillMaxWidth(),
                singleLine = true,
            )

            HorizontalDivider()

            // Theme
            SettingsSectionHeader(title = stringResource(R.string.settings_theme_section))

            SingleChoiceSegmentedButtonRow(
                modifier = Modifier.fillMaxWidth(),
            ) {
                ThemeMode.entries.forEachIndexed { index, mode ->
                    SegmentedButton(
                        selected = state.themeMode == mode,
                        onClick = { viewModel.setThemeMode(mode) },
                        shape = SegmentedButtonDefaults.itemShape(
                            index = index,
                            count = ThemeMode.entries.size,
                        ),
                    ) {
                        Text(
                            text = when (mode) {
                                ThemeMode.System -> stringResource(R.string.settings_theme_system)
                                ThemeMode.Dark -> stringResource(R.string.settings_theme_dark)
                                ThemeMode.Light -> stringResource(R.string.settings_theme_light)
                            }
                        )
                    }
                }
            }

            HorizontalDivider()

            // Mining Hardware section
            SettingsSectionHeader(title = stringResource(R.string.settings_mining_section))

            FilledTonalButton(
                onClick = onNavigateToMinerSetup,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.settings_manage_miners))
            }

            // Translator suggestion when fleet is large
            if (state.deviceCount >= 4) {
                val context = LocalContext.current
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.tertiaryContainer,
                    ),
                ) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.settings_translator_suggestion_title),
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = stringResource(R.string.settings_translator_suggestion_body, state.deviceCount),
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        TextButton(
                            onClick = {
                                Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/PioneerHash/e-sharp")).also {
                                    context.startActivity(it)
                                }
                            },
                        ) {
                            Text(stringResource(R.string.settings_translator_suggestion_learn_more))
                        }
                    }
                }
            }

            HorizontalDivider()

            // Device count and app version
            SettingsSectionHeader(title = stringResource(R.string.settings_about_section))

            ElevatedCard(
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    SettingsInfoRow(
                        label = stringResource(R.string.settings_devices_count),
                        value = state.deviceCount.toString(),
                    )
                    SettingsInfoRow(
                        label = stringResource(R.string.settings_app_version),
                        value = state.appVersion,
                    )
                }
            }

            HorizontalDivider()

            // Backup Config
            SettingsSectionHeader(title = stringResource(R.string.settings_backup_config))

            Text(
                text = stringResource(R.string.settings_backup_config_hint),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedButton(
                    onClick = onNavigateToConfigExport,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(stringResource(R.string.settings_backup_config))
                }
                if (state.configBackupCompleted) {
                    Icon(
                        Icons.Default.CheckCircle,
                        contentDescription = stringResource(R.string.config_backup_done),
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(24.dp),
                    )
                } else {
                    Text(
                        text = stringResource(R.string.config_backup_needed),
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }

            Spacer(modifier = Modifier.height(8.dp))

            // Change Mint button
            Button(
                onClick = { viewModel.showResetDialog() },
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.error,
                    contentColor = MaterialTheme.colorScheme.onError,
                ),
            ) {
                Icon(
                    Icons.Default.Refresh,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text(stringResource(R.string.settings_change_mint))
            }

            Spacer(modifier = Modifier.height(16.dp))
        }
    }

    // Unpair confirmation dialog
    if (state.showUnpairDialog) {
        AlertDialog(
            onDismissRequest = { viewModel.dismissUnpairDialog() },
            icon = { Icon(Icons.Default.Info, contentDescription = null) },
            title = { Text(stringResource(R.string.settings_unpair_title)) },
            text = { Text(stringResource(R.string.settings_unpair_confirm)) },
            confirmButton = {
                TextButton(
                    onClick = { viewModel.unpair(onUnpaired) },
                    colors = ButtonDefaults.textButtonColors(
                        contentColor = MaterialTheme.colorScheme.error,
                    ),
                ) {
                    Text(stringResource(R.string.settings_unpair))
                }
            },
            dismissButton = {
                TextButton(onClick = { viewModel.dismissUnpairDialog() }) {
                    Text(stringResource(R.string.cancel))
                }
            },
        )
    }

    // Change Mint multi-step confirmation dialog
    when (state.resetStep) {
        ResetStep.Warning -> {
            AlertDialog(
                onDismissRequest = { viewModel.dismissResetDialog() },
                icon = { Icon(Icons.Default.Refresh, contentDescription = null) },
                title = { Text(stringResource(R.string.settings_change_mint_warning_title)) },
                text = { Text(stringResource(R.string.settings_change_mint_warning_body)) },
                confirmButton = {
                    TextButton(
                        onClick = { viewModel.advanceResetStep() },
                    ) {
                        Text(stringResource(R.string.settings_change_mint_continue))
                    }
                },
                dismissButton = {
                    TextButton(onClick = { viewModel.dismissResetDialog() }) {
                        Text(stringResource(R.string.cancel))
                    }
                },
            )
        }
        ResetStep.TypeConfirm -> {
            var confirmText by remember { mutableStateOf("") }
            AlertDialog(
                onDismissRequest = { viewModel.dismissResetDialog() },
                title = { Text(stringResource(R.string.settings_change_mint_type_confirm)) },
                text = {
                    OutlinedTextField(
                        value = confirmText,
                        onValueChange = { confirmText = it },
                        label = { Text(stringResource(R.string.settings_change_mint_type_hint)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = { viewModel.advanceResetStep() },
                        enabled = confirmText == "RESET",
                    ) {
                        Text(stringResource(R.string.settings_change_mint_continue))
                    }
                },
                dismissButton = {
                    TextButton(onClick = { viewModel.dismissResetDialog() }) {
                        Text(stringResource(R.string.cancel))
                    }
                },
            )
        }
        ResetStep.FinalConfirm -> {
            AlertDialog(
                onDismissRequest = { viewModel.dismissResetDialog() },
                icon = { Icon(Icons.Default.Delete, contentDescription = null) },
                title = { Text(stringResource(R.string.settings_change_mint_final_title)) },
                text = { Text(stringResource(R.string.settings_change_mint_final_body)) },
                confirmButton = {
                    TextButton(
                        onClick = { viewModel.resetApp(onReset) },
                        colors = ButtonDefaults.textButtonColors(
                            contentColor = MaterialTheme.colorScheme.error,
                        ),
                    ) {
                        Text(stringResource(R.string.settings_change_mint_final_confirm))
                    }
                },
                dismissButton = {
                    TextButton(onClick = { viewModel.dismissResetDialog() }) {
                        Text(stringResource(R.string.cancel))
                    }
                },
            )
        }
        ResetStep.None -> { /* No dialog shown */ }
    }
}

@Composable
private fun SettingsSectionHeader(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.titleSmall,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.primary,
    )
}

@Composable
private fun SettingsInfoRow(
    label: String,
    value: String,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = value,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
        )
    }
}
