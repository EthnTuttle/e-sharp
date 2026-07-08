package com.pioneerhash.sluicebox.crypto

import android.content.Context
import android.content.SharedPreferences
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import java.security.MessageDigest
import java.security.SecureRandom

/**
 * Pure-Kotlin key manager that generates and persists a secp256k1 keypair
 * encoded as an "hpub1..." bech32m string, backed by a 12-word BIP39 mnemonic.
 *
 * The mnemonic is stored in EncryptedSharedPreferences (Android Keystore-backed AES256).
 * The derived hpub is cached in regular SharedPreferences for fast non-blocking reads.
 *
 * This allows wallet-only users to have an hpub without requiring the native Rust bridge
 * or daemon pairing.
 */
class HpubKeyManager(private val context: Context) {

    companion object {
        private const val ENCRYPTED_PREFS_FILE = "ehash_key_prefs"
        private const val PLAIN_PREFS_FILE = "ehash_hpub_cache"
        private const val KEY_MNEMONIC = "mnemonic"
        private const val KEY_HPUB = "hpub"
        private const val HRP = "hpub"
    }

    private val encryptedPrefs: SharedPreferences by lazy {
        val masterKey = MasterKey.Builder(context)
            .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
            .build()

        EncryptedSharedPreferences.create(
            context,
            ENCRYPTED_PREFS_FILE,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    }

    private val plainPrefs: SharedPreferences by lazy {
        context.getSharedPreferences(PLAIN_PREFS_FILE, Context.MODE_PRIVATE)
    }

    /**
     * Returns true if a key has already been generated.
     */
    fun hasKey(): Boolean {
        return plainPrefs.getString(KEY_HPUB, null) != null
    }

    /**
     * Get the existing hpub or create a new one on first call.
     * This is idempotent: subsequent calls return the same hpub.
     *
     * @return The bech32m-encoded "hpub1..." public key string.
     */
    fun getOrCreateHpub(): String {
        // Fast path: return cached hpub
        plainPrefs.getString(KEY_HPUB, null)?.let { return it }

        // Generate new mnemonic and derive hpub
        val mnemonic = generateMnemonic()
        val hpub = deriveHpubFromMnemonic(mnemonic)

        // Persist
        encryptedPrefs.edit().putString(KEY_MNEMONIC, mnemonic).apply()
        plainPrefs.edit().putString(KEY_HPUB, hpub).apply()

        return hpub
    }

    /**
     * Get the stored mnemonic phrase, or null if no key has been generated.
     * This is sensitive data -- callers should protect it from screenshots/logging.
     */
    fun getMnemonic(): String? {
        return encryptedPrefs.getString(KEY_MNEMONIC, null)
    }

    /**
     * Restore a keypair from a mnemonic phrase.
     * Overwrites any existing key.
     *
     * @param words Space-separated 12-word BIP39 mnemonic.
     * @return The derived hpub string.
     * @throws IllegalArgumentException if the mnemonic is invalid.
     */
    fun restoreFromMnemonic(words: String): String {
        val wordList = words.trim().lowercase().split("\\s+".toRegex())
        require(wordList.size == 12) { "Mnemonic must be exactly 12 words" }

        val validWords = Bip39Wordlist.words
        for (word in wordList) {
            require(word in validWords) { "Invalid BIP39 word: $word" }
        }

        val mnemonic = wordList.joinToString(" ")
        val hpub = deriveHpubFromMnemonic(mnemonic)

        // Persist (overwrites existing)
        encryptedPrefs.edit().putString(KEY_MNEMONIC, mnemonic).apply()
        plainPrefs.edit().putString(KEY_HPUB, hpub).apply()

        return hpub
    }

    /**
     * Generate a 12-word BIP39 mnemonic from 128 bits of entropy.
     *
     * BIP39 process:
     * 1. Generate 128 bits (16 bytes) of entropy
     * 2. SHA-256 hash the entropy, take first 4 bits as checksum
     * 3. Append checksum to entropy (132 bits total)
     * 4. Split into 12 groups of 11 bits each
     * 5. Each 11-bit value indexes into the 2048-word list
     */
    private fun generateMnemonic(): String {
        val entropy = ByteArray(16)
        SecureRandom().nextBytes(entropy)
        return entropyToMnemonic(entropy)
    }

    /**
     * Convert 16 bytes of entropy to a 12-word mnemonic.
     */
    private fun entropyToMnemonic(entropy: ByteArray): String {
        val hash = MessageDigest.getInstance("SHA-256").digest(entropy)
        // checksum = first 4 bits of hash (for 128-bit entropy)
        val checksumByte = hash[0].toInt() and 0xff

        // Build bit string: 128 bits of entropy + 4 bits of checksum = 132 bits
        // We'll work with an array of bits for clarity
        val bits = BooleanArray(132)
        for (i in 0 until 16) {
            val b = entropy[i].toInt() and 0xff
            for (j in 0 until 8) {
                bits[i * 8 + j] = (b ushr (7 - j)) and 1 == 1
            }
        }
        // Append 4 checksum bits
        for (j in 0 until 4) {
            bits[128 + j] = (checksumByte ushr (7 - j)) and 1 == 1
        }

        // Split into 12 groups of 11 bits
        val wordlist = Bip39Wordlist.words
        val words = mutableListOf<String>()
        for (i in 0 until 12) {
            var index = 0
            for (j in 0 until 11) {
                if (bits[i * 11 + j]) {
                    index = index or (1 shl (10 - j))
                }
            }
            words.add(wordlist[index])
        }

        return words.joinToString(" ")
    }

    /**
     * Derive an hpub from a mnemonic.
     *
     * Process:
     * 1. SHA-256 hash the mnemonic string -> 32-byte private key scalar
     * 2. Multiply the secp256k1 generator point by the scalar -> public key point
     * 3. Compress the public key to 33 bytes (02/03 prefix + 32-byte x-coordinate)
     * 4. Bech32m encode with "hpub" HRP
     */
    private fun deriveHpubFromMnemonic(mnemonic: String): String {
        // Step 1: Derive 32-byte private key from mnemonic via SHA-256
        val privKey = MessageDigest.getInstance("SHA-256")
            .digest(mnemonic.toByteArray(Charsets.UTF_8))

        // Step 2 & 3: Derive compressed secp256k1 public key
        val pubKey = Secp256k1.derivePublicKey(privKey)

        // Step 4: Bech32m encode
        return Bech32m.encode(HRP, pubKey)
    }
}
