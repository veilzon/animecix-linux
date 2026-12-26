@file:OptIn(
    androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class,
    androidx.compose.material3.ExperimentalMaterial3Api::class,
)

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.WideNavigationRail
import androidx.compose.material3.WideNavigationRailItem
import androidx.compose.material3.rememberWideNavigationRailState
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import bot.charlies.androiddesign.preview.kit.BundledFont
import bot.charlies.androiddesign.preview.kit.PaletteVariant
import bot.charlies.androiddesign.preview.kit.SymbolIcon
import bot.charlies.androiddesign.preview.kit.bundledFontFamily
import bot.charlies.androiddesign.preview.kit.designBoard
import bot.charlies.androiddesign.preview.kit.designPainter

private data class NavItem(val label: String, val icon: String)

private val destinations = listOf(
    NavItem("Ana Sayfa", "home"),
    NavItem("Keşfet", "explore"),
    NavItem("Kitaplık", "collections_bookmark"),
    NavItem("İndirmeler", "download"),
)

private val posterPair = listOf(
    "Vinland Saga" to "poster_1",
    "Call of the Night" to "poster_2",
    "Oshi no Ko" to "poster_3",
    "SPY×FAMILY" to "poster_4",
    "Dandadan" to "poster_5",
)

@Composable
private fun BrandMark(modifier: Modifier = Modifier) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Image(
            painter = designPainter("assets/app_icon.png"),
            contentDescription = "AnimeciX",
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(38.dp)
                .clip(RoundedCornerShape(12.dp)),
        )
        Text(
            text = "animecix",
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.ExtraBold,
        )
    }
}

@Composable
private fun ProfileButton() {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.secondaryContainer,
    ) {
        Box(
            modifier = Modifier
                .size(48.dp)
                .clickable {}
                .semantics { contentDescription = "Hesap ve ayarlar" },
            contentAlignment = Alignment.Center,
        ) {
            SymbolIcon(
                "person",
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSecondaryContainer,
                size = 22.dp,
            )
        }
    }
}

@Composable
private fun TopIdentityRow(
    modifier: Modifier = Modifier,
    showBrand: Boolean = true,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (showBrand) {
            BrandMark(Modifier.weight(1f))
        } else {
            Text(
                text = "Ana Sayfa",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.ExtraBold,
                modifier = Modifier
                    .weight(1f)
                    .semantics { heading() },
            )
        }
        ProfileButton()
    }
}

@Composable
private fun PillSearchBar(
    placeholder: String,
    modifier: Modifier = Modifier,
) {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 3.dp,
        shadowElevation = 2.dp,
        modifier = modifier,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(56.dp)
                .padding(start = 18.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SymbolIcon(
                "search",
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(12.dp))
            Text(
                text = placeholder,
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(8.dp))
            Box(
                modifier = Modifier
                    .size(48.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.primaryContainer)
                    .clickable {}
                    .semantics { contentDescription = "Aramayı filtrele" },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    "tune",
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimaryContainer,
                    size = 20.dp,
                )
            }
        }
    }
}

@Composable
private fun FloatingPillNav(
    selected: Int = 0,
    modifier: Modifier = Modifier,
) {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 3.dp,
        shadowElevation = 10.dp,
        modifier = modifier,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(72.dp)
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            destinations.forEachIndexed { index, item ->
                val isSelected = index == selected
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(64.dp)
                        .clip(CircleShape)
                        .background(
                            if (isSelected) MaterialTheme.colorScheme.secondaryContainer
                            else Color.Transparent,
                        )
                        .selectable(
                            selected = isSelected,
                            onClick = {},
                            role = Role.Tab,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        SymbolIcon(
                            name = item.icon,
                            contentDescription = null,
                            filled = isSelected,
                            size = 22.dp,
                            tint = if (isSelected) MaterialTheme.colorScheme.onSecondaryContainer
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            text = item.label,
                            style = MaterialTheme.typography.labelSmall,
                            color = if (isSelected) MaterialTheme.colorScheme.onSecondaryContainer
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ExpandedRail() {
    WideNavigationRail(
        state = rememberWideNavigationRailState(),
        header = {
            Box(
                modifier = Modifier.width(96.dp),
                contentAlignment = Alignment.Center,
            ) {
                Image(
                    painter = designPainter("assets/app_icon.png"),
                    contentDescription = "AnimeciX",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .size(44.dp)
                        .clip(RoundedCornerShape(14.dp)),
                )
            }
        },
    ) {
        destinations.forEachIndexed { index, item ->
            WideNavigationRailItem(
                railExpanded = false,
                selected = index == 0,
                onClick = {},
                icon = {
                    SymbolIcon(
                        name = item.icon,
                        contentDescription = item.label,
                        filled = index == 0,
                    )
                },
                label = { Text(item.label, maxLines = 1) },
            )
        }
    }
}

@Composable
private fun SectionTitle(
    text: String,
    modifier: Modifier = Modifier,
    action: String? = null,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier
                .weight(1f)
                .semantics { heading() },
        )
        if (action != null) {
            Text(
                text = action,
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier
                    .clip(CircleShape)
                    .clickable {}
                    .padding(horizontal = 12.dp, vertical = 8.dp),
            )
        }
    }
}

@Composable
private fun MetaLine(
    items: List<String>,
    modifier: Modifier = Modifier,
    color: Color? = null,
) {
    val textColor = color ?: MaterialTheme.colorScheme.onSurfaceVariant
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        items.forEachIndexed { index, item ->
            if (index > 0) {
                Box(
                    Modifier
                        .size(3.dp)
                        .clip(CircleShape)
                        .background(textColor),
                )
            }
            Text(
                text = item,
                style = MaterialTheme.typography.labelMedium,
                color = textColor,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun RoundTonalAction(
    icon: String,
    description: String,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .size(48.dp)
            .clip(CircleShape)
            .background(MaterialTheme.colorScheme.surfaceContainerHighest)
            .clickable {}
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        SymbolIcon(icon, contentDescription = null, size = 22.dp)
    }
}

@Composable
private fun HeroGradientOverlay(modifier: Modifier = Modifier) {
    Box(
        modifier = modifier.background(
            Brush.verticalGradient(
                0f to Color.Transparent,
                0.30f to Color.Transparent,
                0.48f to MaterialTheme.colorScheme.surface,
                1f to MaterialTheme.colorScheme.surface,
            ),
        ),
    )
}

/* -------------------------------------------------------------------------- */
/* 1. Gece Sineması — sinematik tam taşra afiş, sakin tipografi, yüzen hap arayüz */
/* -------------------------------------------------------------------------- */

@Composable
private fun GeceSinemasiHome() {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val expanded = maxWidth >= 840.dp
        if (expanded) {
            Row(
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                ExpandedRail()
                GeceSinemasiContent(Modifier.weight(1f), showBrand = false)
                GeceSinemasiSidePane(Modifier.width(300.dp))
            }
        } else {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                GeceSinemasiContent(
                    Modifier
                        .fillMaxSize()
                        .padding(bottom = 96.dp),
                )
                FloatingPillNav(
                    selected = 0,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 16.dp, vertical = 12.dp)
                        .fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun GeceSinemasiContent(
    modifier: Modifier = Modifier,
    showBrand: Boolean = true,
) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(22.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                TopIdentityRow(Modifier.padding(horizontal = 20.dp), showBrand = showBrand)
                PillSearchBar(
                    placeholder = "Anime, karakter veya tür ara",
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                )
            }
        }
        item {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .height(452.dp)
                    .clip(RoundedCornerShape(30.dp)),
            ) {
                Image(
                    painter = designPainter("assets/hero_vinland.jpg"),
                    contentDescription = "Vinland Saga",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
                HeroGradientOverlay(Modifier.fillMaxSize())
                Column(
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .widthIn(max = 420.dp)
                        .padding(20.dp),
                ) {
                    Text(
                        text = "Vinland Saga",
                        style = MaterialTheme.typography.displaySmall,
                        fontWeight = FontWeight.ExtraBold,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(8.dp))
                    MetaLine(listOf("Dram", "2019", "2 sezon", "★ 8.7"))
                    Spacer(Modifier.height(10.dp))
                    Text(
                        text = "Viking savaşçısı Thorfinn, şiddetin gölgesinde barışı arıyor.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.widthIn(max = 360.dp),
                    )
                    Spacer(Modifier.height(16.dp))
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Button(
                            onClick = {},
                            shapes = ButtonDefaults.shapesFor(56.dp),
                            contentPadding = ButtonDefaults.contentPaddingFor(56.dp),
                            modifier = Modifier
                                .height(56.dp)
                                .testTag("ad:primary"),
                        ) {
                            SymbolIcon("play_arrow", contentDescription = null, size = 22.dp)
                            Spacer(Modifier.width(8.dp))
                            Text("Kaldığın yerden")
                        }
                        RoundTonalAction("bookmark_add", "Favorilere ekle")
                        RoundTonalAction("download", "İndir")
                    }
                }
            }
        }
        item {
            Column {
                SectionTitle(
                    text = "Devam edenler",
                    action = "Tümü",
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
                Spacer(Modifier.height(12.dp))
                BoxWithConstraints(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                ) {
                    val gap = 12.dp
                    val columns = if (maxWidth >= 452.dp) 4 else 3
                    val itemWidth = minOf(
                        (maxWidth - gap * (columns - 1)) / columns,
                        160.dp,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(gap)) {
                        posterPair.drop(1).take(columns).forEach { (title, asset) ->
                            Column(Modifier.width(itemWidth)) {
                                Box(
                                    Modifier
                                        .fillMaxWidth()
                                        .aspectRatio(2f / 3f)
                                        .clip(RoundedCornerShape(22.dp)),
                                ) {
                                Image(
                                    painter = designPainter("assets/$asset.jpg"),
                                    contentDescription = title,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize(),
                                )
                                LinearWavyProgressIndicator(
                                    progress = { if (title == "Call of the Night") 0.64f else 0.28f },
                                    modifier = Modifier
                                        .align(Alignment.BottomCenter)
                                        .fillMaxWidth()
                                        .padding(10.dp),
                                )
                            }
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleSmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "S01 E11 • 24 dk",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            }
        }
        }
        item {
            Column(
                Modifier.padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SectionTitle(text = "Yeni bölümler")
                Spacer(Modifier.height(6.dp))
                listOf(
                    Triple("Vinland Saga", "S02 E07 • 24 dk", "poster_1"),
                    Triple("Oshi no Ko", "S02 E04 • 23 dk", "poster_3"),
                    Triple("SPY×FAMILY", "S03 E02 • 24 dk", "poster_4"),
                ).forEach { (title, meta, asset) ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(20.dp))
                            .clickable {}
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Image(
                            painter = designPainter("assets/$asset.jpg"),
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .width(46.dp)
                                .aspectRatio(2f / 3f)
                                .clip(RoundedCornerShape(12.dp)),
                        )
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = meta,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.secondaryContainer,
                            modifier = Modifier.size(44.dp),
                        ) {
                            Box(
                                Modifier.fillMaxSize(),
                                contentAlignment = Alignment.Center,
                            ) {
                                SymbolIcon(
                                    "play_arrow",
                                    contentDescription = "Oynat",
                                    tint = MaterialTheme.colorScheme.onSecondaryContainer,
                                    size = 22.dp,
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun GeceSinemasiSidePane(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxHeight()
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = "Sıradaki",
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.semantics { heading() },
        )
        Surface(
            shape = RoundedCornerShape(28.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                Modifier.padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Image(
                        painter = designPainter("assets/poster_1.jpg"),
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .width(58.dp)
                            .aspectRatio(2f / 3f)
                            .clip(RoundedCornerShape(14.dp)),
                    )
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Vinland Saga", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "S02 E08 • 24 dk",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                LinearWavyProgressIndicator(
                    progress = { 0.62f },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    "18 dakika kaldı",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Surface(
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surfaceContainer,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                Modifier.padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SymbolIcon("calendar_month", contentDescription = null, size = 20.dp)
                    Spacer(Modifier.width(8.dp))
                    Text("Bugün", style = MaterialTheme.typography.titleMedium)
                }
                listOf("18:30" to "Dandadan S02 E04", "21:00" to "SPY×FAMILY S03 E02").forEach { (time, name) ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            time,
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        Spacer(Modifier.width(10.dp))
                        Text(
                            name,
                            style = MaterialTheme.typography.bodyMedium,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

/* -------------------------------------------------------------------------- */
/* 2. Pop Fanzin — renkli tonal tuval, şekil maskeli afiş, sıralı listede editöryel */
/* -------------------------------------------------------------------------- */

@Composable
private fun PopFanzinHome() {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val expanded = maxWidth >= 840.dp
        if (expanded) {
            Row(
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                ExpandedRail()
                PopFanzinContent(Modifier.weight(1f), showBrand = false)
                PopFanzinSidePane(Modifier.width(300.dp))
            }
        } else {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                PopFanzinContent(
                    Modifier
                        .fillMaxSize()
                        .padding(bottom = 96.dp),
                )
                FloatingPillNav(
                    selected = 0,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 16.dp, vertical = 12.dp)
                        .fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun PopFanzinContent(
    modifier: Modifier = Modifier,
    showBrand: Boolean = true,
) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                TopIdentityRow(Modifier.padding(horizontal = 20.dp), showBrand = showBrand)
                PillSearchBar(
                    placeholder = "Hangi animeye başlıyoruz?",
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                )
            }
        }
        item {
            Surface(
                shape = MaterialTheme.shapes.extraLarge,
                color = MaterialTheme.colorScheme.primaryContainer,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .height(300.dp),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(20.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "Vinland Saga",
                            style = MaterialTheme.typography.headlineLarge,
                            fontWeight = FontWeight.ExtraBold,
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        MetaLine(
                            items = listOf("S02 E07", "18 dk kaldı"),
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                        )
                        Spacer(Modifier.height(6.dp))
                        Button(
                            onClick = {},
                            shapes = ButtonDefaults.shapesFor(56.dp),
                            contentPadding = ButtonDefaults.contentPaddingFor(56.dp),
                            modifier = Modifier
                                .height(56.dp)
                                .testTag("ad:primary"),
                        ) {
                            SymbolIcon("play_arrow", contentDescription = null, size = 22.dp)
                            Spacer(Modifier.width(8.dp))
                            Text("Devam et")
                        }
                    }
                    Spacer(Modifier.width(12.dp))
                    Image(
                        painter = designPainter("assets/poster_1.jpg"),
                        contentDescription = "Vinland Saga kapağı",
                        contentScale = ContentScale.Crop,
                        modifier = Modifier
                            .width(124.dp)
                            .fillMaxHeight()
                            .clip(MaterialShapes.Cookie9Sided.toShape()),
                    )
                }
            }
        }
        item {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                listOf("Tümü", "Popüler", "Yeni", "Favorilerim").forEach { filter ->
                    FilterChip(
                        selected = filter == "Tümü",
                        onClick = {},
                        label = { Text(filter, maxLines = 1) },
                        shapes = FilterChipDefaults.shapes(),
                    )
                }
            }
        }
        item {
            Column {
                SectionTitle(
                    text = "Şu an popüler",
                    action = "Tümü",
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
                Spacer(Modifier.height(12.dp))
                BoxWithConstraints(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                ) {
                    val gap = 12.dp
                    val columns = if (maxWidth >= 476.dp) 4 else 3
                    val itemWidth = minOf(
                        (maxWidth - gap * (columns - 1)) / columns,
                        160.dp,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(gap)) {
                        posterPair.take(columns).forEach { (title, asset) ->
                            Column(Modifier.width(itemWidth)) {
                                Box(
                                    Modifier
                                        .fillMaxWidth()
                                        .aspectRatio(2f / 3f)
                                        .clip(MaterialTheme.shapes.large),
                                ) {
                                Image(
                                    painter = designPainter("assets/$asset.jpg"),
                                    contentDescription = title,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.fillMaxSize(),
                                )
                            }
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleMedium,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "24 bölüm",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
        }
        item {
            Column(
                Modifier.padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SectionTitle(text = "Haftanın ilk üçü")
                Spacer(Modifier.height(8.dp))
                listOf(
                    Triple("01", "Oshi no Ko", "poster_3"),
                    Triple("02", "SPY×FAMILY", "poster_4"),
                    Triple("03", "Dandadan", "poster_5"),
                ).forEach { (rank, title, asset) ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(20.dp))
                            .clickable {}
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = rank,
                            style = MaterialTheme.typography.headlineMedium.copy(
                                fontFamily = bundledFontFamily(
                                    BundledFont.GoogleSansCode,
                                    weight = 700,
                                ),
                            ),
                            color = MaterialTheme.colorScheme.primary,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier.width(52.dp),
                        )
                        Image(
                            painter = designPainter("assets/$asset.jpg"),
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .width(48.dp)
                                .aspectRatio(2f / 3f)
                                .clip(MaterialTheme.shapes.small),
                        )
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "Yeni bölüm her cuma",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        SymbolIcon("arrow_forward", contentDescription = "İncele", size = 20.dp)
                    }
                }
            }
        }
    }
}

@Composable
private fun PopFanzinSidePane(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxHeight()
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = "Bu akşam",
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.semantics { heading() },
        )
        Surface(
            shape = MaterialTheme.shapes.extraLarge,
            color = MaterialTheme.colorScheme.tertiaryContainer,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    "2 yeni bölüm",
                    style = MaterialTheme.typography.titleLarge,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
                Text(
                    "Dandadan S02 E04 • 18:30",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
                Text(
                    "SPY×FAMILY S03 E02 • 21:00",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
            }
        }
        Surface(
            shape = MaterialTheme.shapes.large,
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Row(
                Modifier.padding(18.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.secondaryContainer,
                ) {
                    SymbolIcon(
                        "download",
                        contentDescription = null,
                        modifier = Modifier.padding(10.dp),
                    )
                }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text("İndirme sırası", style = MaterialTheme.typography.titleSmall)
                    Text(
                        "%68 • 2 bölüm",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

/* -------------------------------------------------------------------------- */
/* 3. Cep Panosu — kompakt bento, hızlı erişim, tek elle kullanım              */
/* -------------------------------------------------------------------------- */

@Composable
private fun CepPanosuHome() {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val expanded = maxWidth >= 840.dp
        if (expanded) {
            Row(
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                ExpandedRail()
                CepPanosuContent(Modifier.weight(1f), showBrand = false)
                CepPanosuSidePane(Modifier.width(300.dp))
            }
        } else {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surface),
            ) {
                CepPanosuContent(
                    Modifier
                        .fillMaxSize()
                        .padding(bottom = 96.dp),
                )
                FloatingPillNav(
                    selected = 0,
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(horizontal = 16.dp, vertical = 12.dp)
                        .fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun CepPanosuContent(
    modifier: Modifier = Modifier,
    showBrand: Boolean = true,
) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                TopIdentityRow(Modifier.padding(horizontal = 20.dp), showBrand = showBrand)
                PillSearchBar(
                    placeholder = "Anime, bölüm veya tür ara",
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp),
                )
            }
        }
        item {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .height(208.dp)
                    .clip(RoundedCornerShape(30.dp)),
            ) {
                Image(
                    painter = designPainter("assets/hero_vinland.jpg"),
                    contentDescription = "Vinland Saga",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
                HeroGradientOverlay(Modifier.fillMaxSize())
                Row(
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .fillMaxWidth()
                        .padding(18.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = "Vinland Saga",
                            style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.ExtraBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = "S02 E07 • %62 tamamlandı",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.height(8.dp))
                        LinearWavyProgressIndicator(
                            progress = { 0.62f },
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    Button(
                        onClick = {},
                        shapes = ButtonDefaults.shapesFor(56.dp),
                        contentPadding = ButtonDefaults.contentPaddingFor(56.dp),
                        modifier = Modifier
                            .height(56.dp)
                            .testTag("ad:primary"),
                    ) {
                        SymbolIcon("play_arrow", contentDescription = null, size = 22.dp)
                        Spacer(Modifier.width(6.dp))
                        Text("İzle")
                    }
                }
            }
        }
        item {
            Column(
                modifier = Modifier.padding(horizontal = 16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    BentoShortcut(
                        title = "Favoriler",
                        meta = "12 seri",
                        icon = "favorite",
                        modifier = Modifier.weight(1f),
                    )
                    BentoShortcut(
                        title = "Maraton",
                        meta = "3 aktif",
                        icon = "flag",
                        modifier = Modifier.weight(1f),
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    BentoShortcut(
                        title = "Takvim",
                        meta = "2 bölüm bugün",
                        icon = "calendar_month",
                        emphasized = true,
                        modifier = Modifier.weight(1f),
                    )
                    BentoShortcut(
                        title = "İndirmeler",
                        meta = "5 bölüm",
                        icon = "download_done",
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
        item {
            Column {
                SectionTitle(
                    text = "Bu akşam",
                    action = "Tümü",
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
                Spacer(Modifier.height(12.dp))
                BoxWithConstraints(
                    Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                ) {
                    val gap = 12.dp
                    val columns = when {
                        maxWidth >= 720.dp -> 4
                        maxWidth >= 520.dp -> 3
                        else -> 2
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(gap),
                    ) {
                        posterPair.drop(1).take(columns).forEach { (title, asset) ->
                            Column(Modifier.weight(1f)) {
                                Image(
                                    painter = designPainter("assets/$asset.jpg"),
                                    contentDescription = title,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .aspectRatio(2f / 3f)
                                        .clip(RoundedCornerShape(22.dp)),
                                )
                            Spacer(Modifier.height(8.dp))
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "Yeni bölüm • 24 dk",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
        }
        item {
            Column(
                Modifier.padding(horizontal = 20.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SectionTitle(text = "Son izlenenler")
                Spacer(Modifier.height(8.dp))
                listOf(
                    Triple("Call of the Night", "S01 E11 • dün", "poster_2"),
                    Triple("SPY×FAMILY", "S03 E01 • 2 gün önce", "poster_4"),
                ).forEach { (title, meta, asset) ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(20.dp))
                            .clickable {}
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Image(
                            painter = designPainter("assets/$asset.jpg"),
                            contentDescription = null,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .width(42.dp)
                                .aspectRatio(2f / 3f)
                                .clip(RoundedCornerShape(12.dp)),
                        )
                        Spacer(Modifier.width(12.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleMedium,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = meta,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        SymbolIcon("history", contentDescription = "Geçmiş", size = 20.dp)
                    }
                }
            }
        }
    }
}

@Composable
private fun BentoShortcut(
    title: String,
    meta: String,
    icon: String,
    modifier: Modifier = Modifier,
    emphasized: Boolean = false,
) {
    val container = if (emphasized) MaterialTheme.colorScheme.tertiaryContainer
    else MaterialTheme.colorScheme.surfaceContainerHigh
    val content = if (emphasized) MaterialTheme.colorScheme.onTertiaryContainer
    else MaterialTheme.colorScheme.onSurface
    val iconContainer = if (emphasized) MaterialTheme.colorScheme.tertiary
    else MaterialTheme.colorScheme.secondaryContainer
    val iconTint = if (emphasized) MaterialTheme.colorScheme.onTertiary
    else MaterialTheme.colorScheme.onSecondaryContainer
    Surface(
        shape = MaterialTheme.shapes.large,
        color = container,
        modifier = modifier
            .clip(MaterialTheme.shapes.large)
            .clickable {},
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Surface(
                shape = CircleShape,
                color = iconContainer,
                modifier = Modifier.size(38.dp),
            ) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    SymbolIcon(
                        icon,
                        contentDescription = null,
                        tint = iconTint,
                        size = 20.dp,
                    )
                }
            }
            Spacer(Modifier.height(6.dp))
            Text(title, style = MaterialTheme.typography.titleSmall, color = content)
            Text(
                meta,
                style = MaterialTheme.typography.bodySmall,
                color = if (emphasized) MaterialTheme.colorScheme.onTertiaryContainer
                else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun CepPanosuSidePane(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxHeight()
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = "Kısa bakış",
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.semantics { heading() },
        )
        Surface(
            shape = MaterialTheme.shapes.extraLarge,
            color = MaterialTheme.colorScheme.tertiaryContainer,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    "Bu hafta",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
                Text(
                    "7 bölüm",
                    style = MaterialTheme.typography.displaySmall,
                    fontWeight = FontWeight.ExtraBold,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
                Text(
                    "4 saat 12 dakika",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
            }
        }
        Surface(
            shape = MaterialTheme.shapes.large,
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                Modifier.padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SymbolIcon("calendar_month", contentDescription = null, size = 20.dp)
                    Spacer(Modifier.width(8.dp))
                    Text("Takvim", style = MaterialTheme.typography.titleMedium)
                }
                Text(
                    "18:30 Dandadan",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    "21:00 SPY×FAMILY",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
    }
}

/* -------------------------------------------------------------------------- */
/* Board                                                                      */
/* -------------------------------------------------------------------------- */

val preview = designBoard(
    name = "AnimeciX Mobil",
    seed = 0xFF3584E4L,
    variant = PaletteVariant.TonalSpot,
    brandFont = BundledFont.BricolageGrotesque,
) {
    direction("Gece Sineması") {
        screen(id = "main") { GeceSinemasiHome() }
    }
    direction("Pop Fanzin") {
        screen(id = "main") { PopFanzinHome() }
    }
    direction("Cep Panosu") {
        screen(id = "main") { CepPanosuHome() }
    }
}
