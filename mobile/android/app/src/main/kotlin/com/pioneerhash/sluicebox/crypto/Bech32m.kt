package com.pioneerhash.sluicebox.crypto

/**
 * Minimal bech32m encoder conforming to BIP-350.
 * Only implements encoding (no decoding needed for hpub generation).
 */
object Bech32m {

    private const val CHARSET = "qpzry9x8gf2tvdw0s3jn54khce6mua7l"
    private const val BECH32M_CONST = 0x2bc830a3

    private val GENERATOR = intArrayOf(
        0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3,
    )

    private fun polymod(values: IntArray): Int {
        var chk = 1
        for (v in values) {
            val top = chk ushr 25
            chk = ((chk and 0x1ffffff) shl 5) xor v
            for (i in 0 until 5) {
                if ((top ushr i) and 1 == 1) {
                    chk = chk xor GENERATOR[i]
                }
            }
        }
        return chk
    }

    private fun hrpExpand(hrp: String): IntArray {
        val result = IntArray(hrp.length * 2 + 1)
        for (i in hrp.indices) {
            result[i] = hrp[i].code ushr 5
        }
        result[hrp.length] = 0
        for (i in hrp.indices) {
            result[hrp.length + 1 + i] = hrp[i].code and 31
        }
        return result
    }

    private fun createChecksum(hrp: String, data: IntArray): IntArray {
        val values = hrpExpand(hrp) + data + intArrayOf(0, 0, 0, 0, 0, 0)
        val polymod = polymod(values) xor BECH32M_CONST
        val checksum = IntArray(6)
        for (i in 0 until 6) {
            checksum[i] = (polymod ushr (5 * (5 - i))) and 31
        }
        return checksum
    }

    /**
     * Convert a byte array to 5-bit groups for bech32 encoding.
     * Pads the final group with zeros if needed.
     */
    private fun convertTo5Bit(data: ByteArray): IntArray {
        val result = mutableListOf<Int>()
        var buffer = 0
        var bits = 0
        for (byte in data) {
            buffer = (buffer shl 8) or (byte.toInt() and 0xff)
            bits += 8
            while (bits >= 5) {
                bits -= 5
                result.add((buffer ushr bits) and 31)
            }
        }
        if (bits > 0) {
            result.add((buffer shl (5 - bits)) and 31)
        }
        return result.toIntArray()
    }

    /**
     * Encode raw bytes as a bech32m string with the given HRP.
     *
     * @param hrp Human-readable part (e.g., "hpub")
     * @param data Raw bytes to encode (e.g., 33-byte compressed public key)
     * @return Bech32m encoded string (e.g., "hpub1...")
     */
    fun encode(hrp: String, data: ByteArray): String {
        val data5bit = convertTo5Bit(data)
        val checksum = createChecksum(hrp, data5bit)
        val combined = data5bit + checksum
        val sb = StringBuilder(hrp.length + 1 + combined.size)
        sb.append(hrp)
        sb.append('1')
        for (value in combined) {
            sb.append(CHARSET[value])
        }
        return sb.toString()
    }
}
