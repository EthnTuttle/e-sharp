package com.pioneerhash.ehash

import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.ui.configure.ConfigureScreen
import com.pioneerhash.ehash.ui.dashboard.DashboardScreen
import com.pioneerhash.ehash.ui.devices.BitaxeDetailScreen
import com.pioneerhash.ehash.ui.devices.DeviceListScreen
import com.pioneerhash.ehash.ui.devices.DeviceListViewModel
import com.pioneerhash.ehash.ui.logviewer.LogViewerScreen
import com.pioneerhash.ehash.ui.pairing.PairingScreen
import com.pioneerhash.ehash.ui.pairing.PairingViewModel
import com.pioneerhash.ehash.ui.scanner.QrScannerScreen
import com.pioneerhash.ehash.ui.settings.ConfigExportScreen
import com.pioneerhash.ehash.ui.settings.SettingsScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupViewModel
import com.pioneerhash.ehash.ui.wallet.BackupScreen
import com.pioneerhash.ehash.ui.wallet.MeltScreen
import com.pioneerhash.ehash.ui.wallet.MeltViewModel
import com.pioneerhash.ehash.ui.wallet.WalletScreen

/**
 * Bottom navigation destinations shown when paired.
 */
private data class BottomNavItem(
    val route: String,
    val labelResId: Int,
    val icon: ImageVector,
)

@Composable
fun EhashApp() {
    val navController = rememberNavController()
    val deviceListViewModel: DeviceListViewModel = viewModel()
    val context = LocalContext.current

    // Wallet is always the start destination (wallet-first experience)
    val daemonStore = remember { DaemonStore(context) }

    // Determine if we should show bottom nav (only on main screens)
    val navBackStackEntry by navController.currentBackStackEntryAsState()
    val currentRoute = navBackStackEntry?.destination?.route
    val bottomNavRoutes = listOf("wallet", "dashboard", "settings")
    val showBottomNav = currentRoute in bottomNavRoutes

    val bottomNavItems = listOf(
        BottomNavItem("wallet", R.string.nav_wallet, Icons.Default.Star),
        BottomNavItem("dashboard", R.string.nav_mining, Icons.Default.Build),
        BottomNavItem("settings", R.string.nav_settings, Icons.Default.Settings),
    )

    Scaffold(
        bottomBar = {
            if (showBottomNav) {
                NavigationBar {
                    bottomNavItems.forEach { item ->
                        NavigationBarItem(
                            icon = {
                                Icon(item.icon, contentDescription = stringResource(item.labelResId))
                            },
                            label = { Text(stringResource(item.labelResId)) },
                            selected = currentRoute == item.route,
                            onClick = {
                                navController.navigate(item.route) {
                                    popUpTo(navController.graph.findStartDestination().id) {
                                        saveState = true
                                    }
                                    launchSingleTop = true
                                    restoreState = true
                                }
                            },
                        )
                    }
                }
            }
        },
    ) { innerPadding ->
        NavHost(
            navController = navController,
            startDestination = "wallet",
            modifier = if (showBottomNav) Modifier.padding(innerPadding) else Modifier,
        ) {
            composable("devices") {
                DeviceListScreen(
                    viewModel = deviceListViewModel,
                    onSetupTranslator = {
                        navController.navigate("translator-setup")
                    },
                    onSkipToWallet = {
                        navController.navigate("wallet") {
                            popUpTo("devices") { inclusive = true }
                        }
                    },
                    onNavigateBack = {
                        navController.popBackStack()
                    },
                    onNavigateToDevice = { ip, port ->
                        navController.navigate("bitaxe-detail/$ip/$port")
                    },
                )
            }

            composable("miner-setup") {
                DeviceListScreen(
                    viewModel = deviceListViewModel,
                    onSetupTranslator = {
                        navController.navigate("translator-setup")
                    },
                    onSkipToWallet = {
                        navController.navigate("wallet") {
                            popUpTo("miner-setup") { inclusive = true }
                        }
                    },
                    onNavigateBack = {
                        navController.popBackStack()
                    },
                    onNavigateToDevice = { ip, port ->
                        navController.navigate("bitaxe-detail/$ip/$port")
                    },
                )
            }

            composable("translator-setup") {
                val translatorViewModel: TranslatorSetupViewModel = viewModel()
                TranslatorSetupScreen(
                    viewModel = translatorViewModel,
                    onNavigateBack = { navController.popBackStack() },
                    onNavigateToScanner = {
                        navController.navigate("scanner")
                    },
                    onTranslatorFound = { ip, port ->
                        navController.navigate("configure/$ip/$port") {
                            popUpTo("translator-setup") { inclusive = true }
                        }
                    },
                )
            }

            composable(
                route = "configure/{translatorIp}/{translatorPort}",
                arguments = listOf(
                    navArgument("translatorIp") { type = NavType.StringType },
                    navArgument("translatorPort") { type = NavType.IntType },
                ),
            ) { backStackEntry ->
                val translatorIp = backStackEntry.arguments?.getString("translatorIp") ?: ""
                val translatorPort = backStackEntry.arguments?.getInt("translatorPort") ?: 3333
                val devices = remember { deviceListViewModel.uiState.value.devices }

                ConfigureScreen(
                    translatorIp = translatorIp,
                    translatorPort = translatorPort,
                    devices = devices,
                    onNavigateBack = { navController.popBackStack() },
                    onDone = {
                        val daemonStore = DaemonStore(context)
                        if (daemonStore.isPaired()) {
                            navController.popBackStack("devices", inclusive = false)
                        } else {
                            navController.navigate("pairing") {
                                popUpTo("devices") { inclusive = false }
                            }
                        }
                    },
                )
            }

            composable("scanner") {
                val backStackEntry = remember {
                    try { navController.getBackStackEntry("translator-setup") } catch (_: IllegalArgumentException) { null }
                }
                val translatorViewModel: TranslatorSetupViewModel = if (backStackEntry != null) {
                    viewModel(viewModelStoreOwner = backStackEntry)
                } else {
                    viewModel()
                }
                QrScannerScreen(
                    onQrScanned = { rawValue ->
                        translatorViewModel.onQrScanned(rawValue)
                        navController.popBackStack()
                    },
                    onNavigateBack = { navController.popBackStack() },
                )
            }

            composable("pairing") {
                val pairingViewModel: PairingViewModel = viewModel()
                PairingScreen(
                    viewModel = pairingViewModel,
                    onNavigateToScanner = {
                        navController.navigate("pairing-scanner")
                    },
                    onPaired = {
                        navController.navigate("wallet") {
                            popUpTo("pairing") { inclusive = true }
                        }
                    },
                )
            }

            composable("pairing-scanner") {
                val backStackEntry = remember {
                    try { navController.getBackStackEntry("pairing") } catch (_: IllegalArgumentException) { null }
                }
                val pairingViewModel: PairingViewModel = if (backStackEntry != null) {
                    viewModel(viewModelStoreOwner = backStackEntry)
                } else {
                    viewModel()
                }
                QrScannerScreen(
                    onQrScanned = { rawValue ->
                        pairingViewModel.onQrScanned(rawValue)
                        navController.popBackStack()
                    },
                    onNavigateBack = { navController.popBackStack() },
                )
            }

            composable("dashboard") {
                DashboardScreen(
                    onNavigateBack = {
                        navController.popBackStack()
                    },
                    onNavigateToLogs = {
                        navController.navigate("logs")
                    },
                    onNavigateToMinerSetup = {
                        navController.navigate("miner-setup")
                    },
                    onNavigateToDevice = { ip, port ->
                        navController.navigate("bitaxe-detail/$ip/$port")
                    },
                )
            }

            composable("logs") {
                LogViewerScreen(
                    onNavigateBack = {
                        navController.popBackStack()
                    },
                )
            }

            composable(
                route = "bitaxe-detail/{ip}/{port}",
                arguments = listOf(
                    navArgument("ip") { type = NavType.StringType },
                    navArgument("port") { type = NavType.IntType },
                ),
            ) { backStackEntry ->
                val ip = backStackEntry.arguments?.getString("ip") ?: ""
                val port = backStackEntry.arguments?.getInt("port") ?: 80
                BitaxeDetailScreen(
                    ip = ip,
                    port = port,
                    onNavigateBack = { navController.popBackStack() },
                )
            }

            // Wallet screen (primary destination)
            composable("wallet") {
                WalletScreen(
                    deviceListViewModel = deviceListViewModel,
                    onNavigateToMelt = { keysetId ->
                        navController.navigate("melt/$keysetId")
                    },
                    onNavigateToBackup = {
                        navController.navigate("backup")
                    },
                    onConnectMint = {
                        navController.navigate("pairing")
                    },
                    onEnterMintManually = {
                        navController.navigate("pairing")
                    },
                    onNavigateToMinerSetup = {
                        navController.navigate("miner-setup")
                    },
                )
            }

            // Melt flow
            composable(
                route = "melt/{keysetId}",
                arguments = listOf(
                    navArgument("keysetId") { type = NavType.StringType },
                ),
            ) { backStackEntry ->
                val keysetId = backStackEntry.arguments?.getString("keysetId") ?: "all"
                MeltScreen(
                    keysetId = keysetId,
                    onNavigateBack = { navController.popBackStack() },
                    onNavigateToScanner = {
                        navController.navigate("melt-scanner")
                    },
                    onDone = {
                        navController.popBackStack("wallet", inclusive = false)
                    },
                )
            }

            // Melt QR scanner — scans an invoice and passes it back to the MeltViewModel
            composable("melt-scanner") {
                val backStackEntry = remember {
                    try {
                        navController.getBackStackEntry("melt/{keysetId}")
                    } catch (_: IllegalArgumentException) { null }
                }
                val meltViewModel: MeltViewModel = if (backStackEntry != null) {
                    viewModel(viewModelStoreOwner = backStackEntry)
                } else {
                    viewModel()
                }
                QrScannerScreen(
                    onQrScanned = { rawValue ->
                        meltViewModel.setDestination(rawValue)
                        navController.popBackStack()
                    },
                    onNavigateBack = { navController.popBackStack() },
                )
            }

            // Mnemonic backup
            composable("backup") {
                BackupScreen(
                    onNavigateBack = { navController.popBackStack() },
                )
            }

            // Settings
            composable("settings") {
                SettingsScreen(
                    onUnpaired = {
                        navController.navigate("wallet") {
                            popUpTo(0) { inclusive = true }
                        }
                    },
                    onReset = {
                        navController.navigate("wallet") {
                            popUpTo(0) { inclusive = true }
                        }
                    },
                    onNavigateToMinerSetup = {
                        navController.navigate("miner-setup")
                    },
                    onNavigateToConfigExport = {
                        navController.navigate("config-export")
                    },
                )
            }

            // Config Export
            composable("config-export") {
                ConfigExportScreen(
                    onNavigateBack = { navController.popBackStack() },
                )
            }
        }
    }
}

