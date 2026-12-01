package com.courseplanner.desktop

import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import android.content.Context
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.util.UUID

@RunWith(AndroidJUnit4::class)
class AndroidSecretStoreTest {
    @Test fun encryptedRoundTripUpdateAndDelete() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val name = "test-" + UUID.randomUUID().toString()
        val first = "private-first-" + UUID.randomUUID().toString()
        val second = "private-second-" + UUID.randomUUID().toString()
        try {
            assertNull(AndroidSecretStore.get(context, name))
            AndroidSecretStore.set(context, name, first)
            assertEquals(first, AndroidSecretStore.get(context, name))
            val files = context.noBackupFilesDir.resolve("lan-secrets").listFiles().orEmpty()
            assertTrue(files.none { it.readBytes().toString(Charsets.UTF_8).contains(first) })
            AndroidSecretStore.set(context, name, second)
            assertEquals(second, AndroidSecretStore.get(context, name))
            AndroidSecretStore.delete(context, name)
            assertNull(AndroidSecretStore.get(context, name))
        } finally { AndroidSecretStore.delete(context, name) }
    }
}
