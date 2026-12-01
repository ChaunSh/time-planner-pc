package com.courseplanner.desktop

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Ciphertext is app-private and excluded from Android backup; key never leaves Keystore. */
object AndroidSecretStore {
    private const val ALIAS = "courseplanner-lan-aes-v1"
    private val lock = Any()
    private fun file(context: Context, name: String): AtomicFile {
        val digest = MessageDigest.getInstance("SHA-256").digest(name.toByteArray(Charsets.UTF_8))
            .joinToString("") { "%02x".format(it) }
        return AtomicFile(File(File(context.noBackupFilesDir, "lan-secrets").apply { mkdirs() }, digest))
    }
    private fun key(create: Boolean): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        check(create) { "Keystore key unavailable" }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return generator.generateKey()
    }
    private fun write(target: AtomicFile, bytes: ByteArray) {
        val out = target.startWrite()
        try { out.write(bytes); target.finishWrite(out) } catch (error: Exception) { target.failWrite(out); throw error }
    }
    private fun journal(target: AtomicFile) = AtomicFile(File(target.baseFile.path + ".previous"))
    private fun exists(target: AtomicFile) = target.baseFile.exists() || File(target.baseFile.path + ".bak").exists()
    private fun recover(target: AtomicFile) {
        val previous = journal(target)
        if (!exists(previous)) return
        write(target, previous.readFully())
        previous.delete()
        check(!exists(previous)) { "Cannot finalize credential recovery" }
    }
    private fun decrypt(target: AtomicFile, name: String): String? {
        if (!target.baseFile.exists() && !File(target.baseFile.path + ".bak").exists()) return null
        val bytes = target.readFully()
        require(bytes.size >= 29 && bytes[0] == 1.toByte()) { "Invalid encrypted credential" }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(false), GCMParameterSpec(128, bytes.copyOfRange(1, 13)))
        cipher.updateAAD(name.toByteArray(Charsets.UTF_8))
        return cipher.doFinal(bytes.copyOfRange(13, bytes.size)).toString(Charsets.UTF_8)
    }
    @JvmStatic fun get(context: Context, name: String): String? = synchronized(lock) {
        val target = file(context, name)
        recover(target)
        decrypt(target, name)
    }
    @JvmStatic fun set(context: Context, name: String, value: String) = synchronized(lock) {
        val target = file(context, name)
        recover(target)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        // Never generate a replacement key while any ciphertext remains: doing so
        // would make other saved credentials permanently unrecoverable.
        val empty = target.baseFile.parentFile?.listFiles()?.isEmpty() != false
        cipher.init(Cipher.ENCRYPT_MODE, key(empty))
        cipher.updateAAD(name.toByteArray(Charsets.UTF_8))
        val data = byteArrayOf(1) + cipher.iv + cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val previous = journal(target)
        val hadPrevious = exists(target)
        if (hadPrevious) write(previous, target.readFully())
        try {
            write(target, data)
            check(decrypt(target, name) == value) { "Credential verification failed" }
            if (hadPrevious) {
                previous.delete()
                check(!exists(previous)) { "Cannot finalize credential update" }
            }
        } catch (error: Exception) {
            if (hadPrevious) recover(target) else target.delete()
            throw error
        }
    }
    @JvmStatic fun delete(context: Context, name: String) = synchronized(lock) {
        val target = file(context, name)
        recover(target)
        target.delete()
        check(!target.baseFile.exists() && !File(target.baseFile.path + ".bak").exists()) { "Cannot delete credential" }
    }
}
