package com.pioneerhash.ehash

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.pioneerhash.ehash.daemon.DaemonStore
import com.pioneerhash.ehash.ui.configure.ConfigureScreen
import com.pioneerhash.ehash.ui.configure.ConfigureViewModel
import com.pioneerhash.ehash.ui.dashboard.DashboardScreen
import com.pioneerhash.ehash.ui.devices.DeviceListScreen
import com.pioneerhash.ehash.ui.devices.DeviceListViewModel
import com.pioneerhash.ehash.ui.logviewer.LogViewerScreen
import com.pioneerhash.ehash.ui.pairing.PairingScreen
import com.pioneerhash.ehash.ui.pairing.PairingViewModel
import com.pioneerhash.ehash.ui.scanner.QrScannerScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupViewModel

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

    NavHost(
        navController = navController,
        startDestination = destination,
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
                // Fallback: create a local ViewModel (scan result will be lost but app won't crash)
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
    }
}
