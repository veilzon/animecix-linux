@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package com.veilzon.animecix

import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import com.materialkolor.PaletteStyle
import com.materialkolor.dynamicColorScheme
import com.materialkolor.dynamiccolor.ColorSpec

enum class AppThemeMode(val label: String) {
    Light("Açık"),
    Dark("Koyu"),
    Amoled("AMOLED"),
}

private fun variableFamily(
    resId: Int,
    weights: List<Int>,
    extra: List<Pair<String, Float>> = emptyList(),
): FontFamily =
    FontFamily(
        weights.map { weight ->
            Font(
                resId = resId,
                weight = FontWeight(weight),
                style = FontStyle.Normal,
                variationSettings =
                    FontVariation.Settings(
                        *(
                            listOf(FontVariation.Setting("wght", weight.toFloat())) +
                                extra.map { (tag, value) -> FontVariation.Setting(tag, value) }
                        ).toTypedArray()
                    ),
            )
        }
    )

private val DisplayFamily =
    variableFamily(R.font.bricolage_grotesque, listOf(800), listOf("opsz" to 72f))

private val SansFamily =
    variableFamily(R.font.google_sans_flex, listOf(400, 500, 600, 700, 800))

private val CodeFamily =
    variableFamily(R.font.google_sans_code, listOf(400, 500, 700))

private val baseTypography = Typography()

private val AppTypography =
    baseTypography.copy(
        displayLarge = baseTypography.displayLarge.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        displayMedium = baseTypography.displayMedium.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        displaySmall = baseTypography.displaySmall.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        headlineLarge = baseTypography.headlineLarge.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        headlineMedium = baseTypography.headlineMedium.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        headlineSmall = baseTypography.headlineSmall.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        titleLarge = baseTypography.titleLarge.copy(fontFamily = DisplayFamily, fontWeight = FontWeight.ExtraBold),
        titleMedium = baseTypography.titleMedium.copy(fontFamily = SansFamily, fontWeight = FontWeight.Medium),
        titleSmall = baseTypography.titleSmall.copy(fontFamily = SansFamily, fontWeight = FontWeight.Medium),
        bodyLarge = baseTypography.bodyLarge.copy(fontFamily = SansFamily),
        bodyMedium = baseTypography.bodyMedium.copy(fontFamily = SansFamily),
        bodySmall = baseTypography.bodySmall.copy(fontFamily = SansFamily),
        labelLarge = baseTypography.labelLarge.copy(fontFamily = SansFamily, fontWeight = FontWeight.Medium),
        labelMedium = baseTypography.labelMedium.copy(fontFamily = SansFamily, fontWeight = FontWeight.Medium),
        labelSmall = baseTypography.labelSmall.copy(fontFamily = SansFamily, fontWeight = FontWeight.Medium),
    )

private fun desktopThemeSeed(theme: String): Color =
    when (theme) {
        "bordo" -> Color(0xFFE5484D)
        "orman" -> Color(0xFF2EC27E)
        "lacivert" -> Color(0xFF62A0EA)
        "mor" -> Color(0xFF7C3AED)
        "aurora" -> Color(0xFF38BDF8)
        "gunbatimi" -> Color(0xFFFB923C)
        "neon" -> Color(0xFF22D3EE)
        "aurora_akisi" -> Color(0xFF5EEAD4)
        "alacakaranlik" -> Color(0xFFFB7185)
        else -> Color(0xFF3584E4)
    }

@Composable
fun AnimecixTheme(
    mode: AppThemeMode,
    desktopTheme: String = "koyu",
    content: @Composable () -> Unit,
) {
    val dark = mode != AppThemeMode.Light
    val colorScheme =
        remember(mode, desktopTheme) {
            dynamicColorScheme(
                seedColor = desktopThemeSeed(desktopTheme),
                isDark = dark,
                isAmoled = mode == AppThemeMode.Amoled,
                style = PaletteStyle.TonalSpot,
                contrastLevel = 0.0,
                specVersion = ColorSpec.SpecVersion.SPEC_2025,
            )
        }
    MaterialExpressiveTheme(
        colorScheme = colorScheme,
        motionScheme = MotionScheme.expressive(),
        typography = AppTypography,
        content = content,
    )
}
