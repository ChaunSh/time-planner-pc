package com.courseplanner.desktop

/** An exclusive end prevents a completed event from reappearing at a boundary. */
internal fun <T> upcomingItems(items: List<T>, now: Long, tomorrow: Long,
    start: (T) -> Long, end: (T) -> Long): List<T> =
    items.filter { start(it) < tomorrow && end(it) > now && end(it) > start(it) }
        .sortedBy(start)

internal fun isForecastStale(now: Long, generated: Long, validUntil: Long, dirtyAt: Long?): Boolean =
    now - generated < -60_000L || now >= validUntil || (dirtyAt != null && dirtyAt >= generated)
