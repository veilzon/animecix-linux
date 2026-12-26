package com.veilzon.animecix

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private fun symbolFamily(filled: Boolean): FontFamily =
    FontFamily(
        Font(
            resId = R.font.material_symbols_rounded,
            weight = FontWeight.Normal,
            style = FontStyle.Normal,
            variationSettings =
                FontVariation.Settings(
                    FontVariation.Setting("FILL", if (filled) 1f else 0f),
                    FontVariation.Setting("GRAD", 0f),
                    FontVariation.Setting("opsz", 24f),
                    FontVariation.Setting("wght", 400f),
                ),
        )
    )

private val SymbolsOutlined by lazy { symbolFamily(false) }
private val SymbolsFilled by lazy { symbolFamily(true) }

@Composable
fun SymbolIcon(
    name: String,
    contentDescription: String? = null,
    modifier: Modifier = Modifier,
    filled: Boolean = false,
    size: Dp = 24.dp,
    tint: Color = LocalContentColor.current,
) {
    val fontSize = size.value.sp
    val semanticsModifier =
        if (contentDescription != null) {
            Modifier.semantics {
                this.contentDescription = contentDescription
                role = Role.Image
            }
        } else {
            Modifier.clearAndSetSemantics {}
        }
    Box(
        modifier = modifier.size(size).then(semanticsModifier),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = name,
            modifier = Modifier.wrapContentSize(Alignment.Center, unbounded = true),
            color = tint,
            maxLines = 1,
            softWrap = false,
            style =
                TextStyle(
                    fontFamily = if (filled) SymbolsFilled else SymbolsOutlined,
                    fontSize = fontSize,
                    fontWeight = FontWeight.Normal,
                    letterSpacing = 0.sp,
                    lineHeight = fontSize,
                    textAlign = TextAlign.Center,
                    lineHeightStyle =
                        LineHeightStyle(
                            LineHeightStyle.Alignment.Center,
                            LineHeightStyle.Trim.Both,
                        ),
                ),
        )
    }
}
