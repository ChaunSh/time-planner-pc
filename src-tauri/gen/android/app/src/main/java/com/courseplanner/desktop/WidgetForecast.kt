package com.courseplanner.desktop

/** An exclusive end prevents a completed event from reappearing at a boundary. */
internal fun <T> upcomingItems(
    items: List<T>,
    now: Long,
    tomorrow: Long,
    start: (T) -> Long,
    end: (T) -> Long,
): List<T> =
    items.filter { start(it) < tomorrow && end(it) > now && end(it) > start(it) }
        .sortedBy(start)

/** All future or ongoing items across the forecast horizon, used when nothing remains today. */
internal fun <T> futureUpcomingItems(
    items: List<T>,
    now: Long,
    start: (T) -> Long,
    end: (T) -> Long,
): List<T> =
    items.filter { end(it) > now && end(it) > start(it) }
        .sortedBy(start)

internal fun isForecastStale(now: Long, generated: Long, validUntil: Long, dirtyAt: Long?): Boolean =
    now - generated < -60_000L || now >= validUntil || (dirtyAt != null && dirtyAt >= generated)
