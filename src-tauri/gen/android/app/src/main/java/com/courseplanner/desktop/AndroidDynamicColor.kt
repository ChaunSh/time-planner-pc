package com.courseplanner.desktop

import android.app.WallpaperManager
import android.content.Context
import android.graphics.Color
import android.os.Build
import android.view.ContextThemeWrapper
import androidx.core.graphics.ColorUtils
import com.google.android.material.color.DynamicColors
import com.google.android.material.color.MaterialColors
import org.json.JSONObject

/**
 * Extracts Android system wallpaper-derived Material 3 color palettes.
 *
 * - Android 12+ (API 31+): Reads the system Material You dynamic color scheme
 *   directly from Material 3's dynamic light and dark themes.
 * - Android 8.1–11 (API 27–30): Reads `WallpaperManager.getWallpaperColors`
 *   (no storage permission required) and derives a high-contrast M3 tonal scheme.
 */
object AndroidDynamicColor {
    @JvmStatic
    fun readPaletteJson(context: Context): String? {
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && DynamicColors.isDynamicColorAvailable()) {
                val lightCtx = ContextThemeWrapper(
                    context,
                    com.google.android.material.R.style.Theme_Material3_DynamicColors_Light,
                )
                val darkCtx = ContextThemeWrapper(
                    context,
                    com.google.android.material.R.style.Theme_Material3_DynamicColors_Dark,
                )
                JSONObject().apply {
                    put("available", true)
                    put("source", "material_you")
                    put("light", extractFromTheme(lightCtx, isDark = false))
                    put("dark", extractFromTheme(darkCtx, isDark = true))
                }.toString()
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
                val colors = WallpaperManager.getInstance(context)
                    .getWallpaperColors(WallpaperManager.FLAG_SYSTEM) ?: return null
                val primary = colors.primaryColor.toArgb()
                val secondary = colors.secondaryColor?.toArgb() ?: shiftHue(primary, 36f)
                val tertiary = colors.tertiaryColor?.toArgb() ?: shiftHue(primary, -48f)
                JSONObject().apply {
                    put("available", true)
                    put("source", "wallpaper")
                    put("light", synthesizeScheme(primary, secondary, tertiary, isDark = false))
                    put("dark", synthesizeScheme(primary, secondary, tertiary, isDark = true))
                }.toString()
            } else {
                null
            }
        } catch (_: Exception) {
            null
        }
    }

    private fun extractFromTheme(ctx: Context, isDark: Boolean): JSONObject {
        val primary = resolve(ctx, androidx.appcompat.R.attr.colorPrimary, if (isDark) 0xFFBFC2FF.toInt() else 0xFF4F46E5.toInt())
        val onPrimary = resolve(ctx, com.google.android.material.R.attr.colorOnPrimary, if (isDark) 0xFF1D1B60.toInt() else 0xFFFFFFFF.toInt())
        val primaryContainer = resolve(ctx, com.google.android.material.R.attr.colorPrimaryContainer, if (isDark) 0xFF34327B.toInt() else 0xFFE0E7FF.toInt())
        val onPrimaryContainer = resolve(ctx, com.google.android.material.R.attr.colorOnPrimaryContainer, if (isDark) 0xFFE1E0FF.toInt() else 0xFF1E1B4B.toInt())
        val secondary = resolve(ctx, com.google.android.material.R.attr.colorSecondary, if (isDark) 0xFF7BD8CC.toInt() else 0xFF0F766E.toInt())
        val onSecondary = resolve(ctx, com.google.android.material.R.attr.colorOnSecondary, if (isDark) 0xFF003731.toInt() else 0xFFFFFFFF.toInt())
        val secondaryContainer = resolve(ctx, com.google.android.material.R.attr.colorSecondaryContainer, if (isDark) 0xFF005048.toInt() else 0xFFCCFBF1.toInt())
        val onSecondaryContainer = resolve(ctx, com.google.android.material.R.attr.colorOnSecondaryContainer, if (isDark) 0xFF99F2E5.toInt() else 0xFF134E4A.toInt())
        val tertiary = resolve(ctx, com.google.android.material.R.attr.colorTertiary, if (isDark) 0xFFFFB690.toInt() else 0xFFB45309.toInt())
        val onTertiary = resolve(ctx, com.google.android.material.R.attr.colorOnTertiary, if (isDark) 0xFF532006.toInt() else 0xFFFFFFFF.toInt())
        val tertiaryContainer = resolve(ctx, com.google.android.material.R.attr.colorTertiaryContainer, if (isDark) 0xFF713610.toInt() else 0xFFFFEDD5.toInt())
        val onTertiaryContainer = resolve(ctx, com.google.android.material.R.attr.colorOnTertiaryContainer, if (isDark) 0xFFFFDBC9.toInt() else 0xFF7C2D12.toInt())
        val surface = resolve(ctx, com.google.android.material.R.attr.colorSurface, if (isDark) 0xFF111116.toInt() else 0xFFFBF8FF.toInt())
        val surfaceDim = resolve(ctx, com.google.android.material.R.attr.colorSurfaceDim, if (isDark) 0xFF111116.toInt() else 0xFFDBD8E3.toInt())
        val surfaceBright = resolve(ctx, com.google.android.material.R.attr.colorSurfaceBright, if (isDark) 0xFF37363D.toInt() else 0xFFFBF8FF.toInt())
        val surfaceContainerLowest = resolve(ctx, com.google.android.material.R.attr.colorSurfaceContainerLowest, if (isDark) 0xFF0C0C11.toInt() else 0xFFFFFFFF.toInt())
        val surfaceContainerLow = resolve(ctx, com.google.android.material.R.attr.colorSurfaceContainerLow, if (isDark) 0xFF19181E.toInt() else 0xFFF5F2FB.toInt())
        val surfaceContainer = resolve(ctx, com.google.android.material.R.attr.colorSurfaceContainer, if (isDark) 0xFF1D1C22.toInt() else 0xFFEFECF5.toInt())
        val surfaceContainerHigh = resolve(ctx, com.google.android.material.R.attr.colorSurfaceContainerHigh, if (isDark) 0xFF28272D.toInt() else 0xFFE9E5EF.toInt())
        val surfaceContainerHighest = resolve(ctx, com.google.android.material.R.attr.colorSurfaceContainerHighest, if (isDark) 0xFF333138.toInt() else 0xFFE3DFE9.toInt())
        val onSurface = resolve(ctx, com.google.android.material.R.attr.colorOnSurface, if (isDark) 0xFFE6E1E9.toInt() else 0xFF1B1B21.toInt())
        val onSurfaceVariant = resolve(ctx, com.google.android.material.R.attr.colorOnSurfaceVariant, if (isDark) 0xFFC8C5D0.toInt() else 0xFF46464F.toInt())
        val outline = resolve(ctx, com.google.android.material.R.attr.colorOutline, if (isDark) 0xFF928F9A.toInt() else 0xFF777680.toInt())
        val outlineVariant = resolve(ctx, com.google.android.material.R.attr.colorOutlineVariant, if (isDark) 0xFF46464F.toInt() else 0xFFC7C5D0.toInt())
        val inverseSurface = resolve(ctx, com.google.android.material.R.attr.colorSurfaceInverse, if (isDark) 0xFFE6E1E9.toInt() else 0xFF303038.toInt())
        val inverseOnSurface = resolve(ctx, com.google.android.material.R.attr.colorOnSurfaceInverse, if (isDark) 0xFF303038.toInt() else 0xFFF3EFF7.toInt())

        return buildSchemeJson(
            primary, onPrimary, primaryContainer, onPrimaryContainer,
            secondary, onSecondary, secondaryContainer, onSecondaryContainer,
            tertiary, onTertiary, tertiaryContainer, onTertiaryContainer,
            surface, surfaceDim, surfaceBright,
            surfaceContainerLowest, surfaceContainerLow, surfaceContainer, surfaceContainerHigh, surfaceContainerHighest,
            onSurface, onSurfaceVariant, outline, outlineVariant, inverseSurface, inverseOnSurface,
        )
    }

    private fun synthesizeScheme(primarySeed: Int, secondarySeed: Int, tertiarySeed: Int, isDark: Boolean): JSONObject {
        val pHsl = FloatArray(3).also { ColorUtils.colorToHSL(primarySeed, it) }
        val sHsl = FloatArray(3).also { ColorUtils.colorToHSL(secondarySeed, it) }
        val tHsl = FloatArray(3).also { ColorUtils.colorToHSL(tertiarySeed, it) }
        val pSat = pHsl[1].coerceIn(0.32f, 0.78f)
        val sSat = sHsl[1].coerceIn(0.24f, 0.60f)
        val tSat = tHsl[1].coerceIn(0.28f, 0.65f)
        val nSat = (pHsl[1] * 0.16f).coerceIn(0.04f, 0.14f)

        return if (!isDark) {
            buildSchemeJson(
                primary = hsl(pHsl[0], pSat, 0.40f),
                onPrimary = Color.WHITE,
                primaryContainer = hsl(pHsl[0], (pSat * 0.85f).coerceAtMost(0.85f), 0.90f),
                onPrimaryContainer = hsl(pHsl[0], pSat, 0.15f),
                secondary = hsl(sHsl[0], sSat, 0.38f),
                onSecondary = Color.WHITE,
                secondaryContainer = hsl(sHsl[0], sSat, 0.90f),
                onSecondaryContainer = hsl(sHsl[0], sSat, 0.16f),
                tertiary = hsl(tHsl[0], tSat, 0.40f),
                onTertiary = Color.WHITE,
                tertiaryContainer = hsl(tHsl[0], tSat, 0.90f),
                onTertiaryContainer = hsl(tHsl[0], tSat, 0.16f),
                surface = hsl(pHsl[0], nSat, 0.985f),
                surfaceDim = hsl(pHsl[0], nSat, 0.87f),
                surfaceBright = hsl(pHsl[0], nSat, 0.985f),
                surfaceContainerLowest = Color.WHITE,
                surfaceContainerLow = hsl(pHsl[0], nSat, 0.965f),
                surfaceContainer = hsl(pHsl[0], nSat, 0.945f),
                surfaceContainerHigh = hsl(pHsl[0], nSat, 0.92f),
                surfaceContainerHighest = hsl(pHsl[0], nSat, 0.895f),
                onSurface = hsl(pHsl[0], nSat, 0.11f),
                onSurfaceVariant = hsl(pHsl[0], nSat, 0.29f),
                outline = hsl(pHsl[0], nSat, 0.47f),
                outlineVariant = hsl(pHsl[0], nSat, 0.78f),
                inverseSurface = hsl(pHsl[0], nSat, 0.20f),
                inverseOnSurface = hsl(pHsl[0], nSat, 0.95f),
            )
        } else {
            buildSchemeJson(
                primary = hsl(pHsl[0], (pSat * 0.92f).coerceAtMost(0.85f), 0.80f),
                onPrimary = hsl(pHsl[0], pSat, 0.18f),
                primaryContainer = hsl(pHsl[0], pSat, 0.29f),
                onPrimaryContainer = hsl(pHsl[0], pSat, 0.91f),
                secondary = hsl(sHsl[0], sSat, 0.78f),
                onSecondary = hsl(sHsl[0], sSat, 0.16f),
                secondaryContainer = hsl(sHsl[0], sSat, 0.27f),
                onSecondaryContainer = hsl(sHsl[0], sSat, 0.90f),
                tertiary = hsl(tHsl[0], tSat, 0.80f),
                onTertiary = hsl(tHsl[0], tSat, 0.18f),
                tertiaryContainer = hsl(tHsl[0], tSat, 0.28f),
                onTertiaryContainer = hsl(tHsl[0], tSat, 0.90f),
                surface = hsl(pHsl[0], nSat, 0.08f),
                surfaceDim = hsl(pHsl[0], nSat, 0.08f),
                surfaceBright = hsl(pHsl[0], nSat, 0.23f),
                surfaceContainerLowest = hsl(pHsl[0], nSat, 0.05f),
                surfaceContainerLow = hsl(pHsl[0], nSat, 0.11f),
                surfaceContainer = hsl(pHsl[0], nSat, 0.13f),
                surfaceContainerHigh = hsl(pHsl[0], nSat, 0.17f),
                surfaceContainerHighest = hsl(pHsl[0], nSat, 0.21f),
                onSurface = hsl(pHsl[0], nSat, 0.90f),
                onSurfaceVariant = hsl(pHsl[0], nSat, 0.78f),
                outline = hsl(pHsl[0], nSat, 0.58f),
                outlineVariant = hsl(pHsl[0], nSat, 0.29f),
                inverseSurface = hsl(pHsl[0], nSat, 0.90f),
                inverseOnSurface = hsl(pHsl[0], nSat, 0.19f),
            )
        }
    }

    private fun resolve(ctx: Context, attr: Int, fallback: Int): Int =
        MaterialColors.getColor(ctx, attr, fallback)

    private fun shiftHue(color: Int, degrees: Float): Int {
        val hsl = FloatArray(3)
        ColorUtils.colorToHSL(color, hsl)
        hsl[0] = (hsl[0] + degrees + 360f) % 360f
        return ColorUtils.HSLToColor(hsl)
    }

    private fun hsl(h: Float, s: Float, l: Float): Int =
        ColorUtils.HSLToColor(floatArrayOf(h, s, l))

    private fun toHex(color: Int): String = String.format("#%06x", color and 0xFFFFFF)

    private fun buildSchemeJson(
        primary: Int, onPrimary: Int, primaryContainer: Int, onPrimaryContainer: Int,
        secondary: Int, onSecondary: Int, secondaryContainer: Int, onSecondaryContainer: Int,
        tertiary: Int, onTertiary: Int, tertiaryContainer: Int, onTertiaryContainer: Int,
        surface: Int, surfaceDim: Int, surfaceBright: Int,
        surfaceContainerLowest: Int, surfaceContainerLow: Int, surfaceContainer: Int,
        surfaceContainerHigh: Int, surfaceContainerHighest: Int,
        onSurface: Int, onSurfaceVariant: Int, outline: Int, outlineVariant: Int,
        inverseSurface: Int, inverseOnSurface: Int,
    ): JSONObject = JSONObject().apply {
        put("primary", toHex(primary))
        put("onPrimary", toHex(onPrimary))
        put("primaryContainer", toHex(primaryContainer))
        put("onPrimaryContainer", toHex(onPrimaryContainer))
        put("secondary", toHex(secondary))
        put("onSecondary", toHex(onSecondary))
        put("secondaryContainer", toHex(secondaryContainer))
        put("onSecondaryContainer", toHex(onSecondaryContainer))
        put("tertiary", toHex(tertiary))
        put("onTertiary", toHex(onTertiary))
        put("tertiaryContainer", toHex(tertiaryContainer))
        put("onTertiaryContainer", toHex(onTertiaryContainer))
        put("surface", toHex(surface))
        put("surfaceDim", toHex(surfaceDim))
        put("surfaceBright", toHex(surfaceBright))
        put("surfaceContainerLowest", toHex(surfaceContainerLowest))
        put("surfaceContainerLow", toHex(surfaceContainerLow))
        put("surfaceContainer", toHex(surfaceContainer))
        put("surfaceContainerHigh", toHex(surfaceContainerHigh))
        put("surfaceContainerHighest", toHex(surfaceContainerHighest))
        put("onSurface", toHex(onSurface))
        put("onSurfaceVariant", toHex(onSurfaceVariant))
        put("outline", toHex(outline))
        put("outlineVariant", toHex(outlineVariant))
        put("inverseSurface", toHex(inverseSurface))
        put("inverseOnSurface", toHex(inverseOnSurface))
    }
}
