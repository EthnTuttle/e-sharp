package com.pioneerhash.sluicebox.model

data class BitaxeDevice(
    val hostname: String,
    val ip: String,
    val port: Int = 80,
    val model: String,
    val hashrate: Double,
    val firmwareVersion: String,
    val temperature: Double = 0.0,
    val bestDiff: Double = 0.0,
    val stratumUrl: String = "",
    val stratumUser: String = "",
    val label: String? = null,
    val addedAt: Long? = null,
)

/**
 * Maps the full AxeOS /api/system/info JSON response.
 * Only commonly-used fields are modeled; unknown fields are ignored by the parser.
 */
data class BitaxeSystemInfo(
    val ASICModel: String = "",
    val boardVersion: String = "",
    val hostname: String = "",
    val hashRate: Double = 0.0,
    val temperature: Double = 0.0,
    val bestDiff: Double = 0.0,
    val freeHeap: Long = 0,
    val version: String = "",
    val uptimeSeconds: Long = 0,
    val stratumUrl: String = "",
    val stratumPort: Int = 0,
    val stratumUser: String = "",
    val frequency: Int = 0,
    val coreVoltage: Int = 0,
    val power: Double = 0.0,
    val sharesAccepted: Long = 0,
    val sharesRejected: Long = 0,
    val fanSpeed: Int = 0,
    val fanRpm: Int = 0,
) {
    /** True if this response looks like it came from a Bitaxe / AxeOS device. */
    val isBitaxe: Boolean
        get() = ASICModel.isNotBlank() || boardVersion.isNotBlank() || hashRate > 0.0

    fun toDevice(ip: String, port: Int): BitaxeDevice = BitaxeDevice(
        hostname = hostname.ifBlank { ip },
        ip = ip,
        port = port,
        model = ASICModel.ifBlank { boardVersion },
        hashrate = hashRate,
        firmwareVersion = version,
        temperature = temperature,
        bestDiff = bestDiff,
        stratumUrl = if (stratumPort > 0) "$stratumUrl:$stratumPort" else stratumUrl,
        stratumUser = stratumUser,
        label = null,
    )
}
