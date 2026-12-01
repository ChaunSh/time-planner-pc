package com.courseplanner.desktop

import android.content.Intent
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class WidgetNavigationTest {
    @Test fun consumesValidDestinationOnceAndIgnoresUnrelatedIntents() {
        WidgetNavigation.take()
        WidgetNavigation.capture(Intent("other").putExtra("dateMillis", 123L))
        assertNull(WidgetNavigation.take())
        WidgetNavigation.capture(Intent("com.courseplanner.desktop.WIDGET_OPEN").putExtra("dateMillis", -1L))
        assertNull(WidgetNavigation.take())
        WidgetNavigation.capture(Intent("com.courseplanner.desktop.WIDGET_OPEN").putExtra("dateMillis", 1_700_000_000_000L))
        assertEquals("1700000000000", WidgetNavigation.take())
        assertNull(WidgetNavigation.take())
    }
}
