package com.pioneerhash.ehash

import androidx.compose.runtime.Composable
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.pioneerhash.ehash.ui.devices.DeviceListScreen

@Composable
fun EhashApp() {
    val navController = rememberNavController()

    NavHost(
        navController = navController,
        startDestination = "devices",
    ) {
        composable("devices") {
            DeviceListScreen()
        }
    }
}
