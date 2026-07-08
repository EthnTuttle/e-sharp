package com.pioneerhash.sluicebox.ui.settings

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.pioneerhash.sluicebox.R
import com.pioneerhash.sluicebox.discovery.DeviceStore
import com.pioneerhash.sluicebox.ui.wallet.WalletStore
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

private sealed class ExportState {
    data object Idle : ExportState()
    data object Success : ExportState()
    data class Error(val message: String) : ExportState()
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ConfigExportScreen(
    onNavigateBack: () -> Unit,
) {
    val context = LocalContext.current
    val deviceStore = remember { DeviceStore(context) }
    val settingsStore = remember { SettingsStore(context) }
    val walletStore = remember { WalletStore(context) }

    val devices = remember { deviceStore.getDevicesFromBestNetwork()?.second ?: emptyList() }
    val workerNameTemplate = remember { settingsStore.workerNameTemplate }
    val autoMeltEnabled = remember { walletStore.autoMeltEnabled }
    val bolt12Offer = remember { walletStore.bolt12Offer }
    val themeMode = remember { settingsStore.themeMode }

    var exportState by remember { mutableStateOf<ExportState>(ExportState.Idle) }

    val exportLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/json"),
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        try {
            val json = buildExportJson(
                devices = devices.map { d ->
                    DeviceExportEntry(
                        ip = d.ip,
                        port = d.port,
                        label = d.label ?: "",
                        hostname = d.hostname,
                    )
                },
                workerNameTemplate = workerNameTemplate,
                autoMeltEnabled = autoMeltEnabled,
                bolt12Offer = bolt12Offer,
                themeMode = themeMode.name,
            )
            context.contentResolver.openOutputStream(uri)?.use { stream ->
                stream.write(json.toByteArray(Charsets.UTF_8))
            }
            walletStore.configBackupCompleted = true
            exportState = ExportState.Success
        } catch (e: Exception) {
            exportState = ExportState.Error(e.message ?: "Unknown error")
        }
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.config_export_title)) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = stringResource(R.string.back),
                        )
                    }
                },
            )
        }
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // Preview card
            Text(
                text = stringResource(R.string.config_export_preview_title),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.primary,
            )

            ElevatedCard(
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.config_export_devices_count, devices.size),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Text(
                        text = "Worker: $workerNameTemplate",
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Text(
                        text = "Theme: ${themeMode.name}",
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    Text(
                        text = "Auto-melt: ${if (autoMeltEnabled) "On" else "Off"}",
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }

            Spacer(modifier = Modifier.height(8.dp))

            // Export button
            Button(
                onClick = {
                    val dateStr = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
                    val filename = "ehash-config-$dateStr.json"
                    exportLauncher.launch(filename)
                },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.config_export_button))
            }

            // Status messages
            when (val state = exportState) {
                is ExportState.Success -> {
                    Text(
                        text = stringResource(R.string.config_export_success),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                is ExportState.Error -> {
                    Text(
                        text = stringResource(R.string.config_export_failed, state.message),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                is ExportState.Idle -> { /* nothing */ }
            }
        }
    }
}

private data class DeviceExportEntry(
    val ip: String,
    val port: Int,
    val label: String,
    val hostname: String,
)

private fun buildExportJson(
    devices: List<DeviceExportEntry>,
    workerNameTemplate: String,
    autoMeltEnabled: Boolean,
    bolt12Offer: String,
    themeMode: String,
): String {
    val root = JSONObject()
    root.put("version", 1)
    root.put("exportedAt", SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.US).format(Date()))

    val devicesArray = JSONArray()
    for (d in devices) {
        val obj = JSONObject()
        obj.put("ip", d.ip)
        obj.put("port", d.port)
        obj.put("label", d.label)
        obj.put("hostname", d.hostname)
        devicesArray.put(obj)
    }
    root.put("devices", devicesArray)

    val settings = JSONObject()
    settings.put("workerNameTemplate", workerNameTemplate)
    settings.put("autoMeltEnabled", autoMeltEnabled)
    settings.put("bolt12Offer", bolt12Offer)
    settings.put("themeMode", themeMode)
    root.put("settings", settings)

    return root.toString(2)
}
