package com.pioneerhash.ehash

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.pioneerhash.ehash.ui.configure.ConfigureScreen
import com.pioneerhash.ehash.ui.configure.ConfigureViewModel
import com.pioneerhash.ehash.ui.devices.DeviceListScreen
import com.pioneerhash.ehash.ui.devices.DeviceListViewModel
import com.pioneerhash.ehash.ui.scanner.QrScannerScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupScreen
import com.pioneerhash.ehash.ui.translator.TranslatorSetupViewModel

@Composable
fun EhashApp() {
    val navController = rememberNavController()
    val deviceListViewModel: DeviceListViewModel = viewModel()

    NavHost(
        navController = navController,
        startDestination = "devices",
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
    }
}
