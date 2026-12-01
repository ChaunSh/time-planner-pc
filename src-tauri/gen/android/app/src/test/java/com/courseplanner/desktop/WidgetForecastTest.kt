package com.courseplanner.desktop

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WidgetForecastTest {
    data class Item(val name: String, val start: Long, val end: Long)

    @Test fun filtersAndSortsAcrossRefreshBoundaries() {
        val items = listOf(Item("tomorrow", 200, 300), Item("later", 150, 180),
            Item("running", 50, 120), Item("ended", 0, 100), Item("invalid", 140, 130))
        fun select(now: Long) = upcomingItems(items, now, 200, { it.start }, { it.end }).map { it.name }
        assertEquals(listOf("running", "later"), select(100))
        assertEquals(listOf("later"), select(120))
        assertEquals(emptyList<String>(), select(180))
    }

    @Test fun syncInvalidatesOnlyForecastsNotNewerThanChange() {
        assertFalse(isForecastStale(150, 100, 200, null))
        assertTrue(isForecastStale(150, 100, 200, 120))
        assertTrue(isForecastStale(150, 100, 200, 100))
        assertFalse(isForecastStale(150, 130, 200, 120))
        assertTrue(isForecastStale(200, 130, 200, null))
    }
}
