package com.pioneerhash.ehash

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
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
import com.pioneerhash.ehash.ui.devices.DeviceListScreen
import com.pioneerhash.ehash.ui.devices.DeviceListViewModel
import com.pioneerhash.ehash.ui.logviewer.LogViewerScreen
import com.pioneerhash.ehash.ui.pairing.PairingScreen
import com.pioneerhash.ehash.ui.pairing.PairingViewModel
import com.pioneerhash.ehash.ui.scanner.QrScannerScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupViewModel
import com.pioneerhash.ehash.ui.wallet.BackupScreen
import com.pioneerhash.ehash.ui.wallet.MeltScreen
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

    // Check if daemon is already paired to determine start destination
    var startDestination by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        val daemonStore = DaemonStore(context)
        val info = daemonStore.getDaemonInfo()
        startDestination = if (info != null) "dashboard" else "devices"
    }

    // Wait for start destination to be determined
    val destination = startDestination ?: return

    // Determine if we should show bottom nav (only on main paired screens)
    val navBackStackEntry by navController.currentBackStackEntryAsState()
    val currentRoute = navBackStackEntry?.destination?.route
    val bottomNavRoutes = listOf("dashboard", "wallet", "settings")
    val showBottomNav = currentRoute in bottomNavRoutes

    val bottomNavItems = listOf(
        BottomNavItem("dashboard", R.string.nav_dashboard, Icons.Default.Home),
        BottomNavItem("wallet", R.string.nav_wallet, Icons.Default.Home), // placeholder icon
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
            startDestination = destination,
            modifier = if (showBottomNav) Modifier.padding(innerPadding) else Modifier,
        ) {
            composable("devices") {
                DeviceListScreen(
                    viewModel = deviceListViewModel,
                    onSetupTranslator = {
                        navController.navigate("translator-setup")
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
                val translatorPort = backStackEntry.arguments?.getInt("translatorPort") ?: 34255
                val devices = remember { deviceListViewModel.uiState.value.devices }

                ConfigureScreen(
                    translatorIp = translatorIp,
                    translatorPort = translatorPort,
                    devices = devices,
                    onNavigateBack = { navController.popBackStack() },
                    onDone = {
                        navController.popBackStack("devices", inclusive = false)
                    },
                )
            }

            composable("scanner") {
                val translatorViewModel: TranslatorSetupViewModel = try {
                    val backStackEntry = navController.getBackStackEntry("translator-setup")
                    viewModel(viewModelStoreOwner = backStackEntry)
                } catch (e: IllegalArgumentException) {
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
                        navController.navigate("dashboard") {
                            popUpTo("pairing") { inclusive = true }
                        }
                    },
                )
            }

            composable("pairing-scanner") {
                val pairingViewModel: PairingViewModel = try {
                    val backStackEntry = navController.getBackStackEntry("pairing")
                    viewModel(viewModelStoreOwner = backStackEntry)
                } catch (e: IllegalArgumentException) {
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
                )
            }

            composable("logs") {
                LogViewerScreen(
                    onNavigateBack = {
                        navController.popBackStack()
                    },
                )
            }

            // Wallet screen
            composable("wallet") {
                WalletScreen(
                    onNavigateToMelt = { keysetId ->
                        navController.navigate("melt/$keysetId")
                    },
                    onNavigateToBackup = {
                        navController.navigate("backup")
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
                    onDone = {
                        navController.popBackStack("wallet", inclusive = false)
                    },
                )
            }

            // Mnemonic backup
            composable("backup") {
                BackupScreen(
                    onNavigateBack = { navController.popBackStack() },
                )
            }

            // Settings placeholder
            composable("settings") {
                SettingsPlaceholder()
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SettingsPlaceholder() {
    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.nav_settings)) },
            )
        }
    ) { padding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = stringResource(R.string.settings_placeholder),
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
