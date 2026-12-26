@file:OptIn(
    androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class,
    androidx.compose.material3.ExperimentalMaterial3Api::class,
)

package com.veilzon.animecix

import android.app.Activity
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.WideNavigationRail
import androidx.compose.material3.WideNavigationRailItem
import androidx.compose.material3.rememberWideNavigationRailState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat

private data class NavItem(val label: String, val icon: String)

private val destinations =
    listOf(
        NavItem("Ana Sayfa", "home"),
        NavItem("Keşfet", "explore"),
        NavItem("Kitaplık", "collections_bookmark"),
        NavItem("İndirmeler", "download"),
    )

private data class PosterItem(val title: String, @DrawableRes val res: Int)

private val posters =
    listOf(
        PosterItem("Vinland Saga", R.drawable.poster_1),
        PosterItem("Call of the Night", R.drawable.poster_2),
        PosterItem("Oshi no Ko", R.drawable.poster_3),
        PosterItem("SPY×FAMILY", R.drawable.poster_4),
        PosterItem("Dandadan", R.drawable.poster_5),
    )

@Composable
fun AnimecixApp(
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
) {
    val view = LocalView.current
    val dark = themeMode != AppThemeMode.Light
    if (!view.isInEditMode) {
        SideEffect {
            (view.context as? Activity)?.window?.let { window ->
                val controller = WindowCompat.getInsetsController(window, view)
                controller.isAppearanceLightStatusBars = !dark
                controller.isAppearanceLightNavigationBars = !dark
            }
        }
    }

    var selectedTab by remember { mutableStateOf(0) }

    BoxWithConstraints(
        modifier =
            Modifier.fillMaxSize()
                .background(MaterialTheme.colorScheme.surface)
    ) {
        val expanded = maxWidth >= 840.dp
        if (expanded) {
            Row(
                modifier =
                    Modifier.fillMaxSize()
                        .statusBarsPadding()
                        .navigationBarsPadding()
            ) {
                AppRail(
                    selected = selectedTab,
                    onSelect = { selectedTab = it },
                )
                ContentArea(
                    selectedTab = selectedTab,
                    showBrand = false,
                    themeMode = themeMode,
                    onThemeChange = onThemeChange,
                    onTabSelect = { selectedTab = it },
                    modifier = Modifier.weight(1f),
                )
                SidePane(Modifier.width(300.dp))
            }
        } else {
            Box(Modifier.fillMaxSize()) {
                ContentArea(
                    selectedTab = selectedTab,
                    showBrand = true,
                    themeMode = themeMode,
                    onThemeChange = onThemeChange,
                    onTabSelect = { selectedTab = it },
                    modifier =
                        Modifier.fillMaxSize()
                            .statusBarsPadding()
                            .padding(bottom = 104.dp),
                )
                FloatingPillNav(
                    selected = selectedTab,
                    onSelect = { selectedTab = it },
                    modifier =
                        Modifier.align(Alignment.BottomCenter)
                            .navigationBarsPadding()
                            .padding(horizontal = 16.dp, vertical = 8.dp)
                            .fillMaxWidth(),
                )
            }
        }
    }
}

@Composable
private fun ContentArea(
    selectedTab: Int,
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onTabSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    if (selectedTab == 0) {
        HomeContent(
            showBrand = showBrand,
            themeMode = themeMode,
            onThemeChange = onThemeChange,
            onTabSelect = onTabSelect,
            modifier = modifier,
        )
    } else {
        PlaceholderContent(
            tab = destinations[selectedTab],
            showBrand = showBrand,
            themeMode = themeMode,
            onThemeChange = onThemeChange,
            modifier = modifier,
        )
    }
}

@Composable
private fun HomeContent(
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onTabSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                TopIdentityRow(
                    modifier = Modifier.padding(horizontal = 20.dp),
                    showBrand = showBrand,
                    title = "Ana Sayfa",
                    themeMode = themeMode,
                    onThemeChange = onThemeChange,
                )
                PillSearchBar(
                    placeholder = "Anime, bölüm veya tür ara",
                    modifier =
                        Modifier.fillMaxWidth()
                            .padding(horizontal = 16.dp)
                )
            }
        }
        item { HeroCard() }
        item {
            BentoGrid(onTabSelect = onTabSelect)
        }
        item { EveningSection(onTabSelect = { onTabSelect(1) }) }
        item { RecentSection() }
    }
}

@Composable
private fun PlaceholderContent(
    tab: NavItem,
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    modifier: Modifier = Modifier,
) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                TopIdentityRow(
                    modifier = Modifier.padding(horizontal = 20.dp),
                    showBrand = showBrand,
                    title = tab.label,
                    themeMode = themeMode,
                    onThemeChange = onThemeChange,
                )
                PillSearchBar(
                    placeholder = "Anime, bölüm veya tür ara",
                    modifier =
                        Modifier.fillMaxWidth()
                            .padding(horizontal = 16.dp)
                )
            }
        }
        item {
            Column(
                modifier =
                    Modifier.fillMaxWidth()
                        .padding(top = 48.dp, start = 24.dp, end = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.secondaryContainer,
                    modifier = Modifier.size(72.dp),
                ) {
                    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                        SymbolIcon(
                            name = tab.icon,
                            contentDescription = null,
                            size = 32.dp,
                            tint = MaterialTheme.colorScheme.onSecondaryContainer,
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
                Text(
                    text = tab.label,
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.ExtraBold,
                )
                Spacer(Modifier.height(8.dp))
                Text(
                    text = "Bu bölüm sonraki adımda gerçek verilerle bağlanacak.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.widthIn(max = 320.dp),
                )
            }
        }
    }
}

@Composable
private fun BrandMark(modifier: Modifier = Modifier) {
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Image(
            painter = painterResource(R.mipmap.ic_launcher),
            contentDescription = "AnimeciX",
            contentScale = ContentScale.Crop,
            modifier =
                Modifier.size(38.dp)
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
private fun TopIdentityRow(
    modifier: Modifier = Modifier,
    showBrand: Boolean = true,
    title: String = "Ana Sayfa",
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (showBrand) {
            BrandMark(Modifier.weight(1f))
        } else {
            Text(
                text = title,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.ExtraBold,
                modifier =
                    Modifier.weight(1f)
                        .semantics { heading() },
            )
        }
        ProfileMenu(themeMode = themeMode, onThemeChange = onThemeChange)
    }
}

@Composable
private fun ProfileMenu(
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    Box {
        Box(
            modifier =
                Modifier.size(48.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.secondaryContainer)
                    .clickable { expanded = true }
                    .semantics { contentDescription = "Hesap ve ayarlar" },
            contentAlignment = Alignment.Center,
        ) {
            SymbolIcon(
                name = "person",
                contentDescription = null,
                size = 22.dp,
                tint = MaterialTheme.colorScheme.onSecondaryContainer,
            )
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            AppThemeMode.entries.forEach { mode ->
                DropdownMenuItem(
                    text = { Text(mode.label) },
                    onClick = {
                        expanded = false
                        onThemeChange(mode)
                    },
                    leadingIcon = {
                        if (mode == themeMode) {
                            SymbolIcon(
                                name = "check",
                                contentDescription = null,
                                size = 20.dp,
                            )
                        }
                    },
                )
            }
        }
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
            modifier =
                Modifier.fillMaxWidth()
                    .height(56.dp)
                    .padding(start = 18.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SymbolIcon(
                name = "search",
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
                modifier =
                    Modifier.size(48.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.primaryContainer)
                        .clickable {}
                        .semantics { contentDescription = "Aramayı filtrele" },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    name = "tune",
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onPrimaryContainer,
                    size = 20.dp,
                )
            }
        }
    }
}

@Composable
private fun HeroCard() {
    Box(
        modifier =
            Modifier.fillMaxWidth()
                .padding(horizontal = 16.dp)
                .height(208.dp)
                .clip(RoundedCornerShape(30.dp))
    ) {
        Image(
            painter = painterResource(R.drawable.hero_vinland),
            contentDescription = "Vinland Saga",
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )
        Box(
            modifier =
                Modifier.fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            0f to Color.Transparent,
                            0.30f to Color.Transparent,
                            0.48f to MaterialTheme.colorScheme.surface,
                            1f to MaterialTheme.colorScheme.surface,
                        )
                    )
        )
        Row(
            modifier =
                Modifier.align(Alignment.BottomStart)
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
                modifier = Modifier.height(56.dp),
            ) {
                SymbolIcon("play_arrow", contentDescription = null, size = 22.dp)
                Spacer(Modifier.width(6.dp))
                Text("İzle")
            }
        }
    }
}

@Composable
private fun BentoGrid(onTabSelect: (Int) -> Unit) {
    Column(
        modifier = Modifier.padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BentoShortcut(
                title = "Favoriler",
                meta = "12 seri",
                icon = "favorite",
                onClick = { onTabSelect(2) },
                modifier = Modifier.weight(1f),
            )
            BentoShortcut(
                title = "Maraton",
                meta = "3 aktif",
                icon = "flag",
                onClick = { onTabSelect(2) },
                modifier = Modifier.weight(1f),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BentoShortcut(
                title = "Takvim",
                meta = "2 bölüm bugün",
                icon = "calendar_month",
                emphasized = true,
                onClick = {},
                modifier = Modifier.weight(1f),
            )
            BentoShortcut(
                title = "İndirmeler",
                meta = "5 bölüm",
                icon = "download_done",
                onClick = { onTabSelect(3) },
                modifier = Modifier.weight(1f),
            )
        }
    }
}

@Composable
private fun BentoShortcut(
    title: String,
    meta: String,
    icon: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    emphasized: Boolean = false,
) {
    val container =
        if (emphasized) MaterialTheme.colorScheme.tertiaryContainer
        else MaterialTheme.colorScheme.surfaceContainerHigh
    val content =
        if (emphasized) MaterialTheme.colorScheme.onTertiaryContainer
        else MaterialTheme.colorScheme.onSurface
    val iconContainer =
        if (emphasized) MaterialTheme.colorScheme.tertiary
        else MaterialTheme.colorScheme.secondaryContainer
    val iconTint =
        if (emphasized) MaterialTheme.colorScheme.onTertiary
        else MaterialTheme.colorScheme.onSecondaryContainer
    Surface(
        shape = MaterialTheme.shapes.large,
        color = container,
        modifier = modifier.clip(MaterialTheme.shapes.large).clickable { onClick() },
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
                        name = icon,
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
                color =
                    if (emphasized) MaterialTheme.colorScheme.onTertiaryContainer
                    else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun SectionTitle(
    text: String,
    action: String? = null,
    onAction: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.titleLarge,
            modifier =
                Modifier.weight(1f)
                    .semantics { heading() },
        )
        if (action != null) {
            Text(
                text = action,
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                modifier =
                    Modifier.clip(CircleShape)
                        .clickable { onAction() }
                        .padding(horizontal = 12.dp, vertical = 12.dp),
            )
        }
    }
}

@Composable
private fun EveningSection(onTabSelect: () -> Unit) {
    Column {
        SectionTitle(
            text = "Bu akşam",
            action = "Tümü",
            onAction = onTabSelect,
            modifier = Modifier.padding(horizontal = 20.dp),
        )
        Spacer(Modifier.height(12.dp))
        BoxWithConstraints(
            Modifier.fillMaxWidth().padding(horizontal = 20.dp)
        ) {
            val gap = 12.dp
            val columns =
                when {
                    maxWidth >= 720.dp -> 4
                    maxWidth >= 520.dp -> 3
                    else -> 2
                }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(gap),
            ) {
                posters.drop(1).take(columns).forEach { poster ->
                    Column(Modifier.weight(1f)) {
                        Image(
                            painter = painterResource(poster.res),
                            contentDescription = poster.title,
                            contentScale = ContentScale.Crop,
                            modifier =
                                Modifier.fillMaxWidth()
                                    .aspectRatio(2f / 3f)
                                    .clip(RoundedCornerShape(22.dp)),
                        )
                        Spacer(Modifier.height(8.dp))
                        Text(
                            text = poster.title,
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

@Composable
private fun RecentSection() {
    Column(
        modifier = Modifier.padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        SectionTitle(text = "Son izlenenler")
        Spacer(Modifier.height(8.dp))
        listOf(
            Triple("Call of the Night", "S01 E11 • dün", R.drawable.poster_2),
            Triple("SPY×FAMILY", "S03 E01 • 2 gün önce", R.drawable.poster_4),
        ).forEach { (title, meta, res) ->
            Row(
                modifier =
                    Modifier.fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .clickable {}
                        .padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Image(
                    painter = painterResource(res),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier =
                        Modifier.width(42.dp)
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

@Composable
private fun FloatingPillNav(
    selected: Int,
    onSelect: (Int) -> Unit,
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
            modifier =
                Modifier.fillMaxWidth()
                    .height(72.dp)
                    .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            destinations.forEachIndexed { index, item ->
                val isSelected = index == selected
                Box(
                    modifier =
                        Modifier.weight(1f)
                            .height(64.dp)
                            .clip(CircleShape)
                            .background(
                                if (isSelected) MaterialTheme.colorScheme.secondaryContainer
                                else Color.Transparent
                            )
                            .selectable(
                                selected = isSelected,
                                onClick = { onSelect(index) },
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
                            tint =
                                if (isSelected) MaterialTheme.colorScheme.onSecondaryContainer
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            text = item.label,
                            style = MaterialTheme.typography.labelSmall,
                            color =
                                if (isSelected) MaterialTheme.colorScheme.onSecondaryContainer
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
private fun AppRail(
    selected: Int,
    onSelect: (Int) -> Unit,
) {
    WideNavigationRail(
        state = rememberWideNavigationRailState(),
        header = {
            Box(
                modifier = Modifier.width(96.dp),
                contentAlignment = Alignment.Center,
            ) {
                Image(
                    painter = painterResource(R.mipmap.ic_launcher),
                    contentDescription = "AnimeciX",
                    contentScale = ContentScale.Crop,
                    modifier =
                        Modifier.size(44.dp)
                            .clip(RoundedCornerShape(14.dp)),
                )
            }
        },
    ) {
        destinations.forEachIndexed { index, item ->
            WideNavigationRailItem(
                railExpanded = false,
                selected = index == selected,
                onClick = { onSelect(index) },
                icon = {
                    SymbolIcon(
                        name = item.icon,
                        contentDescription = item.label,
                        filled = index == selected,
                    )
                },
                label = { Text(item.label, maxLines = 1) },
            )
        }
    }
}

@Composable
private fun SidePane(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.padding(20.dp),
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
                modifier = Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = "Bu hafta",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
                Text(
                    text = "7 bölüm",
                    style = MaterialTheme.typography.displaySmall,
                    fontWeight = FontWeight.ExtraBold,
                    color = MaterialTheme.colorScheme.onTertiaryContainer,
                )
                Text(
                    text = "4 saat 12 dakika",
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
                modifier = Modifier.padding(18.dp),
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
