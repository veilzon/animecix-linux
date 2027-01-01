@file:OptIn(
    androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class,
    androidx.compose.material3.ExperimentalMaterial3Api::class,
)

package com.veilzon.animecix

import android.app.Activity
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandHorizontally
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkHorizontally
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.WideNavigationRail
import androidx.compose.material3.WideNavigationRailItem
import androidx.compose.material3.rememberWideNavigationRailState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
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
import coil.compose.AsyncImage
import com.veilzon.animecix.core.CalendarDay
import com.veilzon.animecix.core.CalendarEntry
import com.veilzon.animecix.core.CatalogRepository
import com.veilzon.animecix.core.DownloadItem
import com.veilzon.animecix.core.DownloadManager
import com.veilzon.animecix.core.DownloadStatus
import com.veilzon.animecix.core.Episode
import com.veilzon.animecix.core.HomeCategory
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.ResolvedVideo
import com.veilzon.animecix.core.SettingsStore
import com.veilzon.animecix.core.Title
import com.veilzon.animecix.core.WatchEntry
import com.veilzon.animecix.core.WatchStore
import com.veilzon.animecix.core.displayTitle
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.absoluteValue
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private data class NavItem(val label: String, val icon: String)

private data class LocalPlayPrompt(
    val title: Title,
    val episode: Episode,
    val file: String,
)

private val destinations =
    listOf(
        NavItem("Ana Sayfa", "home"),
        NavItem("Keşfet", "explore"),
        NavItem("Kitaplık", "collections_bookmark"),
        NavItem("İndirmeler", "download"),
        NavItem("Takvim", "calendar_month"),
    )

internal val LocalOpenSettings = staticCompositionLocalOf<() -> Unit> { {} }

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

    val pagerState =
        rememberPagerState(pageCount = { destinations.size })
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val selectedTab = pagerState.currentPage
    val onTabSelect: (Int) -> Unit = { index ->
        scope.launch { pagerState.animateScrollToPage(index) }
    }
    var detailTitle by remember { mutableStateOf<Title?>(null) }
    var lastDetailTitle by remember { mutableStateOf<Title?>(null) }
    var playRequest by remember { mutableStateOf<PlaybackRequest?>(null) }
    var localPlayPrompt by remember { mutableStateOf<LocalPlayPrompt?>(null) }
    var playerExpanded by remember { mutableStateOf(true) }
    var playerClosing by remember { mutableStateOf(false) }
    var settingsOpen by remember { mutableStateOf(false) }
    val closePlayer: () -> Unit = {
        if (playRequest != null && !playerClosing) {
            playerClosing = true
        }
    }
    LaunchedEffect(playerClosing) {
        if (playerClosing) {
            delay(260)
            playRequest = null
            playerClosing = false
        }
    }
    LaunchedEffect(detailTitle) {
        if (detailTitle != null) lastDetailTitle = detailTitle
    }
    BackHandler(enabled = detailTitle != null) { detailTitle = null }
    BackHandler(enabled = playRequest != null && playerExpanded) { playerExpanded = false }
    val openTitle: (Title) -> Unit = {
        lastDetailTitle = it
        detailTitle = it
    }
    val startPlayWithEmbed: (Title, Episode, ResolvedVideo?, Boolean) -> Unit =
        { title, episode, video, preferLocal ->
            playRequest =
                PlaybackRequest(
                    title = title,
                    episode = episode,
                    initialVideo = video,
                    preferLocal = preferLocal,
                )
            playerExpanded = true
        }
    val startPlay: (Title, Episode) -> Unit = { title, episode ->
        val file =
            DownloadManager.completedFileFor(
                context,
                title.id,
                episode.season,
                episode.episode,
            )
        if (file != null) {
            localPlayPrompt = LocalPlayPrompt(title, episode, file.absolutePath)
        } else {
            startPlayWithEmbed(title, episode, null, false)
        }
    }
    val startLocalPlay: (DownloadItem) -> Unit = { item ->
        val file = DownloadManager.completedFileFor(context, item)
        if (file != null) {
            playRequest =
                PlaybackRequest(
                    title = item.title,
                    episode = item.episode,
                    localFile = file.absolutePath,
                )
            playerExpanded = true
        }
    }

    Surface(
        modifier = Modifier.fillMaxSize(),
        color = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        CompositionLocalProvider(LocalOpenSettings provides { settingsOpen = true }) {
        Box(Modifier.fillMaxSize()) {
            BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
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
                            onSelect = onTabSelect,
                        )
                        ContentArea(
                            pagerState = pagerState,
                            showBrand = false,
                            themeMode = themeMode,
                            onThemeChange = onThemeChange,
                            onTabSelect = onTabSelect,
                            onOpenTitle = openTitle,
                            onResume = { t, e -> startPlay(t, e) },
                            onPlayLocal = startLocalPlay,
                            modifier = Modifier.weight(1f),
                        )
                        SidePane(
                            modifier = Modifier.width(300.dp),
                            onOpenTitle = openTitle,
                            onResume = { t, e -> startPlay(t, e) },
                            onOpenCalendar = { onTabSelect(4) },
                        )
                    }
                } else {
                    Box(Modifier.fillMaxSize()) {
                        ContentArea(
                            pagerState = pagerState,
                            showBrand = true,
                            themeMode = themeMode,
                            onThemeChange = onThemeChange,
                            onTabSelect = onTabSelect,
                            onOpenTitle = openTitle,
                            onResume = { t, e -> startPlay(t, e) },
                            onPlayLocal = startLocalPlay,
                            modifier =
                                Modifier.fillMaxSize()
                                    .statusBarsPadding(),
                        )
                        FloatingPillNav(
                            selected = selectedTab,
                            onSelect = onTabSelect,
                            modifier =
                                Modifier.align(Alignment.BottomCenter)
                                    .navigationBarsPadding()
                                    .padding(horizontal = 16.dp, vertical = 8.dp)
                                    .fillMaxWidth(),
                        )
                    }
                }
            }
            AnimatedVisibility(
                visible = detailTitle != null,
                enter =
                    slideInHorizontally(
                        animationSpec = tween(320, easing = FastOutSlowInEasing)
                    ) { width -> width } +
                        fadeIn(animationSpec = tween(220)),
                exit =
                    slideOutHorizontally(
                        animationSpec = tween(280, easing = FastOutSlowInEasing)
                    ) { width -> width } +
                        fadeOut(animationSpec = tween(180)),
                modifier = Modifier.fillMaxSize(),
            ) {
                lastDetailTitle?.let { title ->
                    DetailScreen(
                        title = title,
                        onBack = { detailTitle = null },
                        onPlay = { episode, video, preferLocal ->
                            startPlayWithEmbed(title, episode, video, preferLocal)
                        },
                    )
                }
            }
            playRequest?.let { request ->
                key(request.title.id, request.episode.season, request.episode.episode) {
                    PlaybackHost(
                        request = request,
                        expanded = playerExpanded,
                        active = true,
                        closing = playerClosing,
                        onMinimize = { playerExpanded = false },
                        onExpand = { playerExpanded = true },
                        onClose = closePlayer,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
            localPlayPrompt?.let { prompt ->
                AlertDialog(
                    onDismissRequest = { localPlayPrompt = null },
                    title = { Text("İndirilen bölüm açılsın mı?") },
                    text = {
                        Text(
                            "${prompt.title.name} • S${prompt.episode.season} B${prompt.episode.episode} " +
                                "cihazında indirilmiş. İndirilen dosyadan mı yoksa internetten mi oynatılsın?"
                        )
                    },
                    confirmButton = {
                        TextButton(
                            onClick = {
                                localPlayPrompt = null
                                playRequest =
                                    PlaybackRequest(
                                        title = prompt.title,
                                        episode = prompt.episode,
                                        preferLocal = true,
                                    )
                                playerExpanded = true
                            }
                        ) {
                            Text("İndirilenden Oynat")
                        }
                    },
                    dismissButton = {
                        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            TextButton(
                                onClick = {
                                    localPlayPrompt = null
                                    playRequest =
                                        PlaybackRequest(
                                            title = prompt.title,
                                            episode = prompt.episode,
                                            ignoreDownload = true,
                                        )
                                    playerExpanded = true
                                }
                            ) {
                                Text("İnternetten Oynat")
                            }
                            TextButton(onClick = { localPlayPrompt = null }) { Text("İptal") }
                        }
                    },
                )
            }
            AnimatedVisibility(
                visible = settingsOpen,
                enter =
                    slideInHorizontally(
                        animationSpec = tween(320, easing = FastOutSlowInEasing)
                    ) { width -> width } +
                        fadeIn(animationSpec = tween(220)),
                exit =
                    slideOutHorizontally(
                        animationSpec = tween(280, easing = FastOutSlowInEasing)
                    ) { width -> width } +
                        fadeOut(animationSpec = tween(180)),
                modifier = Modifier.fillMaxSize(),
            ) {
                SettingsScreen(onBack = { settingsOpen = false })
            }
        }
        }
    }
}

@Composable
private fun ContentArea(
    pagerState: PagerState,
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onTabSelect: (Int) -> Unit,
    onOpenTitle: (Title) -> Unit,
    onResume: (Title, Episode) -> Unit,
    onPlayLocal: (DownloadItem) -> Unit,
    modifier: Modifier = Modifier,
) {
    HorizontalPager(
        state = pagerState,
        modifier = modifier,
    ) { page ->
        Box(
            modifier =
                Modifier.fillMaxSize().graphicsLayer {
                    val offset =
                        ((pagerState.currentPage - page) + pagerState.currentPageOffsetFraction)
                            .absoluteValue
                            .coerceIn(0f, 1f)
                    val s = 1f - offset * 0.055f
                    scaleX = s
                    scaleY = s
                    alpha = 1f - offset * 0.28f
                }
        ) {
            when (page) {
                0 ->
                    HomeContent(
                        showBrand = showBrand,
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        onTabSelect = onTabSelect,
                        onOpenTitle = onOpenTitle,
                        onResume = onResume,
                        modifier = Modifier.fillMaxSize(),
                    )
                1 ->
                    DiscoverContent(
                        showBrand = showBrand,
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        onOpenTitle = onOpenTitle,
                        modifier = Modifier.fillMaxSize(),
                    )
                2 ->
                    LibraryContent(
                        showBrand = showBrand,
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        onOpenTitle = onOpenTitle,
                        onResume = onResume,
                        onExplore = { onTabSelect(1) },
                        modifier = Modifier.fillMaxSize(),
                    )
                3 ->
                    DownloadsContent(
                        showBrand = showBrand,
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        onPlayLocal = onPlayLocal,
                        onExplore = { onTabSelect(1) },
                        modifier = Modifier.fillMaxSize(),
                    )
                4 ->
                    CalendarContent(
                        showBrand = showBrand,
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        onOpenTitle = onOpenTitle,
                        modifier = Modifier.fillMaxSize(),
                    )
                else ->
                    PlaceholderContent(
                        tab = destinations[page],
                        showBrand = showBrand,
                        showPillSearch = false,
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        modifier = Modifier.fillMaxSize(),
                    )
            }
        }
    }
}

@Composable
private fun HomeContent(
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onTabSelect: (Int) -> Unit,
    onOpenTitle: (Title) -> Unit,
    onResume: (Title, Episode) -> Unit,
    modifier: Modifier = Modifier,
) {
    var categories by remember { mutableStateOf<List<HomeCategory>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableIntStateOf(0) }
    var expandedCategory by remember { mutableStateOf<String?>(null) }

    var searchActive by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    var searchResults by remember { mutableStateOf<List<Title>>(emptyList()) }
    var searching by remember { mutableStateOf(false) }
    var searchError by remember { mutableStateOf<String?>(null) }
    var searchNonce by remember { mutableIntStateOf(0) }

    val watchRevision = WatchStore.revision
    val settingsRevision = SettingsStore.revision
    val showHomeHero = remember(settingsRevision) { SettingsStore.getBool("show_home_hero", true) }
    val showContinueWatching =
        remember(settingsRevision) { SettingsStore.getBool("show_continue_watching", true) }
    val recentEntries = remember(watchRevision) { WatchStore.recent(4) }
    LaunchedEffect(reloadKey) {
        loading = true
        error = null
        CatalogRepository.homeLists()
            .onSuccess {
                categories = it
                loading = false
            }
            .onFailure {
                error = "Ana sayfa yüklenemedi"
                loading = false
            }
    }
    LaunchedEffect(query, searchActive, searchNonce) {
        val q = query.trim()
        if (!searchActive || q.isEmpty()) {
            searchResults = emptyList()
            searching = false
            searchError = null
            return@LaunchedEffect
        }
        searching = true
        searchError = null
        delay(350)
        CatalogRepository.search(q)
            .onSuccess {
                searchResults = it
                searching = false
            }
            .onFailure {
                searchError = "Arama yapılamadı"
                searching = false
            }
    }

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val columns =
            when {
                maxWidth >= 720.dp -> 4
                maxWidth >= 520.dp -> 3
                else -> 2
            }
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 16.dp, bottom = 112.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            item {
                StaggeredReveal(index = 0) {
                    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        TopIdentityRow(
                            modifier = Modifier.padding(horizontal = 20.dp),
                            showBrand = showBrand,
                            title = "Ana Sayfa",
                            themeMode = themeMode,
                            onThemeChange = onThemeChange,
                        )
                        if (searchActive) {
                            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                SearchPillField(
                                    value = query,
                                    onValueChange = { query = it },
                                    placeholder = "Anime, bölüm veya tür ara",
                                    autoFocus = true,
                                    onClose = {
                                        searchActive = false
                                        query = ""
                                        searchResults = emptyList()
                                        searchError = null
                                    },
                                    modifier =
                                        Modifier.fillMaxWidth()
                                            .padding(horizontal = 16.dp),
                                )
                                SearchLoadingBar(
                                    active = searching,
                                    modifier = Modifier.padding(horizontal = 24.dp),
                                )
                            }
                        } else {
                            PillSearchBar(
                                placeholder = "Anime, bölüm veya tür ara",
                                onClick = { searchActive = true },
                                modifier =
                                    Modifier.fillMaxWidth()
                                        .padding(horizontal = 16.dp)
                            )
                        }
                    }
                }
            }
            if (searchActive) {
                val q = query.trim()
                if (q.isEmpty()) {
                    item {
                        Column(
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(top = 48.dp, start = 24.dp, end = 24.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            SymbolIcon(
                                name = "search",
                                contentDescription = null,
                                size = 40.dp,
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )

                        }
                    }
                } else {
                    when {
                        searchError != null ->
                            item {
                                Surface(
                                    shape = MaterialTheme.shapes.extraLarge,
                                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                                    modifier =
                                        Modifier.fillMaxWidth()
                                            .padding(horizontal = 16.dp)
                                ) {
                                    Column(
                                        modifier = Modifier.padding(20.dp),
                                        verticalArrangement = Arrangement.spacedBy(10.dp),
                                    ) {
                                        Text(
                                            text = "Arama başarısız",
                                            style = MaterialTheme.typography.titleMedium,
                                            fontWeight = FontWeight.ExtraBold,
                                        )
                                        Text(
                                            text = searchError ?: "Arama yapılamadı",
                                            style = MaterialTheme.typography.bodyMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                        Button(onClick = { searchNonce++ }) {
                                            Text("Tekrar dene")
                                        }
                                    }
                                }
                            }
                        searchResults.isEmpty() && !searching ->
                            item {
                                Column(
                                    modifier =
                                        Modifier.fillMaxWidth()
                                            .padding(top = 28.dp, start = 24.dp, end = 24.dp),
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                    verticalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    SymbolIcon(
                                        name = "search_off",
                                        contentDescription = null,
                                        size = 34.dp,
                                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    Text(
                                        text = "“$q” için sonuç bulunamadı",
                                        style = MaterialTheme.typography.titleMedium,
                                        fontWeight = FontWeight.SemiBold,
                                        textAlign = TextAlign.Center,
                                    )

                                }
                            }
                        else -> {
                            if (searchResults.isNotEmpty()) {
                                item {
                                    Text(
                                        text = "${searchResults.size} sonuç",
                                        style = MaterialTheme.typography.labelLarge,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.padding(horizontal = 20.dp),
                                    )
                                }
                                searchResults.forEach { title ->
                                    item(key = "home-search-${title.id}") {
                                        LiveTitleRow(
                                            title = title,
                                            modifier = Modifier.padding(horizontal = 20.dp),
                                            onClick = { onOpenTitle(title) },
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            } else if (loading && categories.isEmpty()) {
                item {
                    Surface(
                        shape = MaterialTheme.shapes.extraLarge,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 16.dp)
                    ) {
                        Column(
                            modifier = Modifier.padding(22.dp),
                            verticalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            LinearWavyProgressIndicator(Modifier.fillMaxWidth())
                            Text(
                                text = "Ana sayfa yükleniyor…",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            } else if (error != null && categories.isEmpty()) {
                item {
                    Surface(
                        shape = MaterialTheme.shapes.extraLarge,
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 16.dp)
                    ) {
                        Column(
                            modifier = Modifier.padding(22.dp),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Text(
                                text = "Bir sorun oluştu",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.ExtraBold,
                            )
                            Text(
                                text = error ?: "Ana sayfa yüklenemedi",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Button(onClick = { reloadKey++ }) { Text("Tekrar dene") }
                        }
                    }
                }
            } else {
                val heroCategory = categories.firstOrNull()
                val heroTitle = heroCategory?.items?.firstOrNull()
                if (showHomeHero && heroTitle != null) {
                    item {
                        val heroProgress =
                            remember(watchRevision, heroTitle.id) {
                                WatchStore.latestForTitle(heroTitle.id)
                                    ?.takeIf { !it.isCompleted && it.hasProgress }
                            }
                        StaggeredReveal(index = 1) {
                            LiveHeroCard(
                                title = heroTitle,
                                category = heroCategory.name,
                                progress = heroProgress,
                                onClick = { onOpenTitle(heroTitle) },
                                onResume = {
                                    heroProgress?.let { onResume(it.title, it.episode) }
                                },
                            )
                        }
                    }
                }
                if (showContinueWatching && recentEntries.isNotEmpty()) {
                    item {
                        StaggeredReveal(index = 2) {
                            LiveHistorySection(entries = recentEntries, onResume = onResume)
                        }
                    }
                    item {
                        StaggeredReveal(index = 3) {
                            BentoGrid(onTabSelect = onTabSelect)
                        }
                    }
                } else {
                    item {
                        StaggeredReveal(index = 2) {
                            BentoGrid(onTabSelect = onTabSelect)
                        }
                    }
                }
                categories.forEachIndexed { index, category ->
                    val posterStyle =
                        index == 0 || category.name.contains("Son Çıkan", ignoreCase = true)
                    val expanded = expandedCategory == category.name
                    if (posterStyle) {
                        val hasMore = category.items.size > columns
                        item(key = "home-cat-head-${category.name}") {
                            SectionTitle(
                                text = category.name,
                                action =
                                    if (hasMore) {
                                        if (expanded) "Daralt" else "Tümü"
                                    } else {
                                        null
                                    },
                                onAction = {
                                    expandedCategory =
                                        if (expanded) null else category.name
                                },
                                modifier = Modifier.padding(horizontal = 20.dp),
                            )
                        }
                        val rows = category.items.chunked(columns).let {
                            if (expanded) it else it.take(1)
                        }
                        rows.forEachIndexed { rowIndex, row ->
                            item(key = "home-cat-${category.name}-row-$rowIndex") {
                                Row(
                                    modifier =
                                        Modifier.fillMaxWidth()
                                            .padding(horizontal = 20.dp),
                                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                                ) {
                                    row.forEach { title ->
                                        LivePosterCard(
                                            title = title,
                                            modifier = Modifier.weight(1f),
                                            onClick = { onOpenTitle(title) },
                                        )
                                    }
                                    repeat(columns - row.size) {
                                        Spacer(Modifier.weight(1f))
                                    }
                                }
                            }
                        }
                    } else {
                        item(key = "home-cat-${category.name}") {
                            LiveListSection(
                                category = category,
                                expanded = expanded,
                                onToggleExpand = {
                                    expandedCategory =
                                        if (expanded) null else category.name
                                },
                                onTitleClick = onOpenTitle,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LiveHeroCard(
    title: Title,
    category: String,
    progress: WatchEntry?,
    onClick: () -> Unit,
    onResume: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Box(
        modifier =
            Modifier.fillMaxWidth()
                .padding(horizontal = 16.dp)
                .height(244.dp)
                .pressScale(interactionSource)
                .clip(RoundedCornerShape(30.dp))
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = if (progress != null) onResume else onClick,
                )
    ) {
        AsyncImage(
            model = title.backdrop ?: title.poster,
            contentDescription = title.name,
            contentScale = ContentScale.Crop,
            modifier = Modifier.fillMaxSize(),
        )
        Box(
            modifier =
                Modifier.fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            0f to Color.Transparent,
                            0.34f to Color.Transparent,
                            0.60f to MaterialTheme.colorScheme.surface,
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
                    text = category,
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = title.name,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.ExtraBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text =
                        if (progress != null) {
                            "${episodeShortLabel(progress.episode)} • %${progress.percent} tamamlandı"
                        } else {
                            title.metaLine
                        },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (progress != null) {
                    Spacer(Modifier.height(6.dp))
                    LinearWavyProgressIndicator(
                        progress = { progress.fraction },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            Spacer(Modifier.width(12.dp))
            Button(
                onClick = if (progress != null) onResume else onClick,
                shapes = ButtonDefaults.shapesFor(56.dp),
                contentPadding = ButtonDefaults.contentPaddingFor(56.dp),
                modifier = Modifier.height(56.dp),
            ) {
                SymbolIcon("play_arrow", contentDescription = null, size = 22.dp)
                Spacer(Modifier.width(6.dp))
                Text(if (progress != null) "Devam et" else "İzle")
            }
        }
    }
}

private fun episodeShortLabel(episode: Episode): String =
    if (episode.season > 1) {
        "S${episode.season} B${episode.episode}"
    } else {
        "${episode.episode}. Bölüm"
    }

@Composable
private fun LiveHistorySection(
    entries: List<WatchEntry>,
    onResume: (Title, Episode) -> Unit,
) {
    Column {
        SectionTitle(
            text = "Son izlenenler",
            modifier = Modifier.padding(horizontal = 20.dp),
        )
        Spacer(Modifier.height(6.dp))
        Column(
            modifier = Modifier.padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            entries.forEach { entry ->
                HistoryRow(entry = entry, onClick = { onResume(entry.title, entry.episode) })
            }
        }
    }
}

@Composable
private fun HistoryRow(
    entry: WatchEntry,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Row(
        modifier =
            Modifier.fillMaxWidth()
                .pressScale(interactionSource)
                .clip(RoundedCornerShape(20.dp))
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AsyncImage(
            model = entry.title.poster,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier =
                Modifier.width(46.dp)
                    .aspectRatio(2f / 3f)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = entry.title.name,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val statusText =
                if (entry.isCompleted) "İzlendi"
                else "%${entry.percent} kaldı"
            Text(
                text = "${episodeShortLabel(entry.episode)} • $statusText",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(5.dp))
            Box(
                modifier =
                    Modifier.fillMaxWidth()
                        .height(3.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest)
            ) {
                Box(
                    modifier =
                        Modifier.fillMaxWidth(entry.fraction)
                            .height(3.dp)
                            .background(MaterialTheme.colorScheme.primary)
                )
            }
        }
        Spacer(Modifier.width(10.dp))
        SymbolIcon(
            name = "play_circle",
            contentDescription = "Devam et",
            size = 24.dp,
            tint = MaterialTheme.colorScheme.primary,
        )
    }
}

@Composable
private fun LivePosterSection(
    category: HomeCategory,
    onSeeAll: () -> Unit,
    onTitleClick: (Title) -> Unit,
) {
    Column {
        SectionTitle(
            text = category.name,
            action = "Tümü",
            onAction = onSeeAll,
            modifier = Modifier.padding(horizontal = 20.dp),
        )
        Spacer(Modifier.height(12.dp))
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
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
                category.items.take(columns).forEach { title ->
                    LivePosterCard(
                        title = title,
                        modifier = Modifier.weight(1f),
                        onClick = { onTitleClick(title) },
                    )
                }
            }
        }
    }
}

@Composable
private fun LivePosterCard(
    title: Title,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Column(
        modifier =
            modifier
                .pressScale(interactionSource)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
    ) {
        AsyncImage(
            model = title.poster,
            contentDescription = title.name,
            contentScale = ContentScale.Crop,
            modifier =
                Modifier.fillMaxWidth()
                    .aspectRatio(2f / 3f)
                    .clip(RoundedCornerShape(22.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = title.name,
            style = MaterialTheme.typography.titleMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val sub =
            listOfNotNull(title.genres.firstOrNull(), title.year?.toString())
                .joinToString(" • ")
                .ifBlank { title.typeLabel }
        Text(
            text = sub,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun LiveListSection(
    category: HomeCategory,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onTitleClick: (Title) -> Unit,
) {
    val hasMore = category.items.size > 6
    Column {
        SectionTitle(
            text = category.name,
            action =
                if (hasMore) {
                    if (expanded) "Daralt" else "Tümü"
                } else {
                    null
                },
            onAction = onToggleExpand,
            modifier = Modifier.padding(horizontal = 20.dp),
        )
        Spacer(Modifier.height(6.dp))
        Column(
            modifier = Modifier.padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            (if (expanded) category.items else category.items.take(6)).forEach { title ->
                LiveTitleRow(title = title, onClick = { onTitleClick(title) })
            }
        }
    }
}

@Composable
internal fun LiveTitleRow(
    title: Title,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Row(
        modifier =
            modifier.fillMaxWidth()
                .pressScale(interactionSource)
                .clip(RoundedCornerShape(20.dp))
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AsyncImage(
            model = title.poster,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier =
                Modifier.width(46.dp)
                    .aspectRatio(2f / 3f)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
        )
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = title.name,
                style = MaterialTheme.typography.titleMedium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val meta =
                listOfNotNull(
                        title.year?.toString(),
                        title.genres.firstOrNull(),
                        title.ratingText?.let { "★ $it" },
                    )
                    .joinToString(" • ")
                    .ifBlank { title.typeLabel }
            Text(
                text = meta,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        SymbolIcon("chevron_right", contentDescription = null, size = 22.dp)
    }
}

@Composable
private fun PlaceholderContent(
    tab: NavItem,
    showBrand: Boolean,
    showPillSearch: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    modifier: Modifier = Modifier,
) {
    var searchOpen by remember { mutableStateOf(false) }
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 112.dp),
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
                    onSearchClick =
                        if (showPillSearch) null
                        else { { searchOpen = !searchOpen } },
                    searchActive = showPillSearch || searchOpen,
                )
                AnimatedVisibility(
                    visible = showPillSearch || searchOpen,
                    enter =
                        expandHorizontally(
                            animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                        ) +
                            expandVertically(
                                animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                            ) +
                            fadeIn(animationSpec = MaterialTheme.motionScheme.fastEffectsSpec()),
                    exit =
                        shrinkHorizontally(
                            animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                        ) +
                            shrinkVertically(
                                animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                            ) +
                            fadeOut(animationSpec = MaterialTheme.motionScheme.fastEffectsSpec()),
                ) {
                    PillSearchBar(
                        placeholder = "Anime, bölüm veya tür ara",
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 16.dp)
                    )
                }
            }
        }
        item {
            Column(
                modifier =
                    Modifier.fillMaxWidth()
                        .padding(top = 48.dp, start = 24.dp, end = 24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                StaggeredReveal(index = 1) {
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
                }
                Spacer(Modifier.height(16.dp))
                StaggeredReveal(index = 2) {
                    Text(
                        text = tab.label,
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.ExtraBold,
                    )
                }
                Spacer(Modifier.height(8.dp))

            }
        }
    }
}

@Composable
internal fun StaggeredReveal(
    index: Int,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { visible = true }
    val delay = index * 70
    AnimatedVisibility(
        visible = visible,
        enter =
            fadeIn(
                animationSpec =
                    tween(
                        durationMillis = 360,
                        delayMillis = delay,
                        easing = FastOutSlowInEasing,
                    )
            ) +
                slideInVertically(
                    animationSpec =
                        tween(
                            durationMillis = 420,
                            delayMillis = delay,
                            easing = FastOutSlowInEasing,
                        )
                ) { height -> height / 6 },
        modifier = modifier,
    ) {
        content()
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
internal fun TopIdentityRow(
    modifier: Modifier = Modifier,
    showBrand: Boolean = true,
    title: String = "Ana Sayfa",
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onSearchClick: (() -> Unit)? = null,
    searchActive: Boolean = false,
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
        if (onSearchClick != null) {
            val interactionSource = remember { MutableInteractionSource() }
            val iconEffectsSpec: FiniteAnimationSpec<Float> =
                MaterialTheme.motionScheme.fastEffectsSpec()
            val iconSpatialSpec: FiniteAnimationSpec<Float> =
                MaterialTheme.motionScheme.fastSpatialSpec()
            Box(
                modifier =
                    Modifier.size(48.dp)
                        .pressScale(interactionSource)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                        .clickable(
                            interactionSource = interactionSource,
                            indication = LocalIndication.current,
                            onClick = onSearchClick,
                        )
                        .semantics { contentDescription = if (searchActive) "Aramayı kapat" else "Ara" },
                contentAlignment = Alignment.Center,
            ) {
                AnimatedContent(
                    targetState = searchActive,
                    transitionSpec = {
                        (fadeIn(iconEffectsSpec) +
                                scaleIn(
                                    initialScale = 0.5f,
                                    animationSpec = iconSpatialSpec,
                                ))
                            .togetherWith(
                                fadeOut(iconEffectsSpec) +
                                    scaleOut(
                                        targetScale = 0.5f,
                                        animationSpec = iconSpatialSpec,
                                    )
                            )
                    },
                    label = "searchIconSwap",
                ) { active ->
                    SymbolIcon(
                        name = if (active) "close" else "search",
                        contentDescription = null,
                        size = 22.dp,
                    )
                }
            }
            Spacer(Modifier.width(8.dp))
        }
        ProfileMenu(themeMode = themeMode, onThemeChange = onThemeChange)
    }
}

@Composable
internal fun Modifier.pressScale(interactionSource: MutableInteractionSource): Modifier {
    val pressed by interactionSource.collectIsPressedAsState()
    val pressScale by
        animateFloatAsState(
            targetValue = if (pressed) 0.95f else 1f,
            animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
            label = "pressScale",
        )
    return this.scale(pressScale)
}

@Composable
private fun ProfileMenu(
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
) {
    val openSettings = LocalOpenSettings.current
    val interactionSource = remember { MutableInteractionSource() }
    Box(
        modifier =
            Modifier.size(48.dp)
                .pressScale(interactionSource)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.secondaryContainer)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                ) { openSettings() }
                .semantics { contentDescription = "Ayarlar" },
        contentAlignment = Alignment.Center,
    ) {
        SymbolIcon(
            name = "settings",
            contentDescription = null,
            size = 22.dp,
            tint = MaterialTheme.colorScheme.onSecondaryContainer,
        )
    }
}

@Composable
private fun PillSearchBar(
    placeholder: String,
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
) {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 3.dp,
        shadowElevation = 2.dp,
        modifier =
            modifier
                .clip(CircleShape)
                .clickable(enabled = onClick != null) { onClick?.invoke() },
    ) {
        Row(
            modifier =
                Modifier.fillMaxWidth()
                    .height(56.dp)
                    .padding(start = 18.dp, end = 18.dp),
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
        }
    }
}

@Composable
private fun BentoGrid(onTabSelect: (Int) -> Unit) {
    val libraryRevision = LibraryStore.revision
    val favoriteCount = remember(libraryRevision) { LibraryStore.favorites().size }
    val marathonCount = remember(libraryRevision) { LibraryStore.marathon().size }
    val downloadRevision = DownloadManager.revision
    val downloadItems = remember(downloadRevision) { DownloadManager.items() }
    val completedDownloads =
        remember(downloadItems) {
            downloadItems.count { it.status == DownloadStatus.Completed }
        }
    val downloadMeta =
        if (downloadItems.isEmpty()) "Henüz yok"
        else "$completedDownloads/${downloadItems.size} bölüm"
    Column(
        modifier = Modifier.padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BentoShortcut(
                title = "Favoriler",
                meta = "$favoriteCount seri",
                icon = "favorite",
                onClick = { onTabSelect(2) },
                modifier = Modifier.weight(1f),
            )
            BentoShortcut(
                title = "Maraton",
                meta = "$marathonCount aktif",
                icon = "flag",
                onClick = { onTabSelect(2) },
                modifier = Modifier.weight(1f),
            )
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            BentoShortcut(
                title = "Takvim",
                meta = "Yayın takvimi",
                icon = "calendar_month",
                emphasized = true,
                onClick = { onTabSelect(4) },
                modifier = Modifier.weight(1f),
            )
            BentoShortcut(
                title = "İndirmeler",
                meta = downloadMeta,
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
    val interactionSource = remember { MutableInteractionSource() }
    Surface(
        shape = MaterialTheme.shapes.large,
        color = container,
        modifier =
            modifier
                .pressScale(interactionSource)
                .clip(MaterialTheme.shapes.large)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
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
internal fun SectionTitle(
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
            val actionInteraction = remember { MutableInteractionSource() }
            Text(
                text = action,
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                modifier =
                    Modifier.pressScale(actionInteraction)
                        .clip(CircleShape)
                        .clickable(
                            interactionSource = actionInteraction,
                            indication = LocalIndication.current,
                        ) { onAction() }
                        .padding(horizontal = 12.dp, vertical = 12.dp),
            )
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
        BoxWithConstraints(
            modifier =
                Modifier.fillMaxWidth()
                    .height(72.dp)
                    .padding(horizontal = 8.dp)
        ) {
            val gap = 4.dp
            val itemWidth = (maxWidth - gap * (destinations.size - 1)) / destinations.size
            val indicatorOffset by
                animateDpAsState(
                    targetValue = (itemWidth + gap) * selected.toFloat(),
                    animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec(),
                    label = "tabIndicatorOffset",
                )
            Box(
                modifier =
                    Modifier.align(Alignment.CenterStart)
                        .offset(x = indicatorOffset)
                        .width(itemWidth)
                        .height(64.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.secondaryContainer)
            )
            Row(
                modifier = Modifier.fillMaxSize(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(gap),
            ) {
                destinations.forEachIndexed { index, item ->
                    val isSelected = index == selected
                    val tabInteraction = remember { MutableInteractionSource() }
                    val contentColor by
                        animateColorAsState(
                            targetValue =
                                if (isSelected) MaterialTheme.colorScheme.onSecondaryContainer
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                            animationSpec = MaterialTheme.motionScheme.fastEffectsSpec(),
                            label = "tabContentColor",
                        )
                    val iconScale by
                        animateFloatAsState(
                            targetValue = if (isSelected) 1.08f else 1f,
                            animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
                            label = "tabIconScale",
                        )
                    Box(
                        modifier =
                            Modifier.weight(1f)
                                .height(64.dp)
                                .pressScale(tabInteraction)
                                .clip(CircleShape)
                                .selectable(
                                    selected = isSelected,
                                    interactionSource = tabInteraction,
                                    indication = LocalIndication.current,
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
                                modifier = Modifier.scale(iconScale),
                                filled = isSelected,
                                size = 22.dp,
                                tint = contentColor,
                            )
                            Text(
                                text = item.label,
                                style = MaterialTheme.typography.labelSmall,
                                color = contentColor,
                                maxLines = 1,
                            )
                        }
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
    Surface(
        color = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
        modifier =
            Modifier.width(96.dp)
                .fillMaxHeight(),
    ) {
        Column(
            modifier =
                Modifier.fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(vertical = 12.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Image(
                painter = painterResource(R.mipmap.ic_launcher),
                contentDescription = "AnimeciX",
                contentScale = ContentScale.Crop,
                modifier =
                    Modifier.size(44.dp)
                        .clip(RoundedCornerShape(14.dp)),
            )
            Spacer(Modifier.height(6.dp))
            destinations.forEachIndexed { index, item ->
                val isSelected = index == selected
                val interaction = remember { MutableInteractionSource() }
                val contentColor by
                    animateColorAsState(
                        targetValue =
                            if (isSelected) MaterialTheme.colorScheme.onSecondaryContainer
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        animationSpec = MaterialTheme.motionScheme.fastEffectsSpec(),
                        label = "railContentColor",
                    )
                Column(
                    modifier =
                        Modifier.fillMaxWidth()
                            .pressScale(interaction)
                            .clip(RoundedCornerShape(18.dp))
                            .selectable(
                                selected = isSelected,
                                interactionSource = interaction,
                                indication = LocalIndication.current,
                                onClick = { onSelect(index) },
                                role = Role.Tab,
                            )
                            .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Box(
                        modifier =
                            Modifier.width(56.dp)
                                .height(32.dp)
                                .clip(CircleShape)
                                .background(
                                    if (isSelected) MaterialTheme.colorScheme.secondaryContainer
                                    else Color.Transparent
                                ),
                        contentAlignment = Alignment.Center,
                    ) {
                        SymbolIcon(
                            name = item.icon,
                            contentDescription = null,
                            filled = isSelected,
                            size = 22.dp,
                            tint = contentColor,
                        )
                    }
                    Text(
                        text = item.label,
                        style = MaterialTheme.typography.labelSmall,
                        color =
                            if (isSelected) MaterialTheme.colorScheme.onSurface
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

@Composable
private fun SidePane(
    modifier: Modifier = Modifier,
    onOpenTitle: (Title) -> Unit,
    onResume: (Title, Episode) -> Unit,
    onOpenCalendar: () -> Unit = {},
) {
    val watchRevision = WatchStore.revision
    val stats = remember(watchRevision) { WatchStore.weekStats() }
    val continueEntries =
        remember(watchRevision) {
            val partial = WatchStore.continueWatching(3)
            if (partial.isNotEmpty()) partial else WatchStore.recent(3)
        }
    var calendarDays by remember { mutableStateOf<List<CalendarDay>>(emptyList()) }
    var calendarLoading by remember { mutableStateOf(true) }
    var calendarError by remember { mutableStateOf<String?>(null) }
    var calendarRetry by remember { mutableIntStateOf(0) }
    val todayIso = remember { LocalDate.now().toString() }
    LaunchedEffect(calendarRetry) {
        calendarLoading = true
        calendarError = null
        CatalogRepository.calendar()
            .onSuccess {
                calendarDays = it
                calendarLoading = false
            }
            .onFailure {
                calendarError = "Takvim yüklenemedi"
                calendarLoading = false
            }
    }
    val targetDay =
        remember(calendarDays, todayIso) {
            calendarDays.firstOrNull { it.date == todayIso && it.entries.isNotEmpty() }
                ?: calendarDays
                    .filter { it.date > todayIso && it.entries.isNotEmpty() }
                    .minByOrNull { it.date }
        }
    Surface(
        modifier = modifier.fillMaxHeight(),
        color = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(
            modifier =
                Modifier.fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                text = "Kısa bakış",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.ExtraBold,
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
                        text = "${stats.episodes} bölüm",
                        style = MaterialTheme.typography.displaySmall,
                        fontWeight = FontWeight.ExtraBold,
                        color = MaterialTheme.colorScheme.onTertiaryContainer,
                    )
                    Text(
                        text =
                            if (stats.episodes == 0) "Henüz izlemeye başlamadın"
                            else formatWatchDuration(stats.totalMs),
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
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        SymbolIcon("play_circle", contentDescription = null, size = 20.dp)
                        Spacer(Modifier.width(8.dp))
                        Text("Kaldığın yerden", style = MaterialTheme.typography.titleMedium)
                    }
                    continueEntries.forEach { entry ->
                        SideContinueRow(entry = entry) {
                            onResume(entry.title, entry.episode)
                        }
                    }
                }
            }
            Surface(
                shape = MaterialTheme.shapes.large,
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier.padding(18.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        SymbolIcon("calendar_month", contentDescription = null, size = 20.dp)
                        Spacer(Modifier.width(8.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Takvim", style = MaterialTheme.typography.titleMedium)
                            val daySubtitle =
                                when {
                                    targetDay == null && calendarLoading -> "Yükleniyor…"
                                    targetDay == null -> formatCalendarDate(todayIso)
                                    targetDay.date == todayIso ->
                                        "Bugün • ${formatCalendarDate(todayIso)}"
                                    else -> formatCalendarDate(targetDay.date)
                                }
                            Text(
                                text = daySubtitle,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        val calendarInteraction = remember { MutableInteractionSource() }
                        Text(
                            text = "Tümü",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                            modifier =
                                Modifier.pressScale(calendarInteraction)
                                    .clip(CircleShape)
                                    .clickable(
                                        interactionSource = calendarInteraction,
                                        indication = LocalIndication.current,
                                        onClick = onOpenCalendar,
                                    )
                                    .padding(horizontal = 8.dp, vertical = 8.dp),
                        )
                    }
                    when {
                        calendarLoading ->
                            LinearWavyProgressIndicator(Modifier.fillMaxWidth())
                        calendarError != null -> {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Text(
                                    text = "Takvim yüklenemedi",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                                Text(
                                    text = "Tekrar dene",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = MaterialTheme.colorScheme.primary,
                                    modifier =
                                        Modifier.clip(CircleShape)
                                            .clickable { calendarRetry++ }
                                            .padding(vertical = 4.dp),
                                )
                            }
                        }
                        targetDay == null || targetDay.entries.isEmpty() -> Unit
                        else -> {
                            Text(
                                text = "${targetDay.entries.size} bölüm",
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.primary,
                            )
                            targetDay.entries.take(4).forEach { entry ->
                                SideCalendarRow(entry = entry) { onOpenTitle(entry.title) }
                            }
                            if (targetDay.entries.size > 4) {
                                Text(
                                    text = "+${targetDay.entries.size - 4} bölüm daha",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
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
private fun SideContinueRow(
    entry: WatchEntry,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Column(
        modifier =
            Modifier.fillMaxWidth()
                .pressScale(interaction)
                .clip(RoundedCornerShape(14.dp))
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(vertical = 4.dp)
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            AsyncImage(
                model = entry.title.poster,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier =
                    Modifier.width(34.dp)
                        .aspectRatio(2f / 3f)
                        .clip(RoundedCornerShape(8.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = entry.title.name,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text =
                        "${episodeShortLabel(entry.episode)} • ${
                            if (entry.isCompleted) "İzlendi" else "%${entry.percent} kaldı"
                        }",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            SymbolIcon(
                name = "play_arrow",
                contentDescription = "Devam et",
                size = 18.dp,
                tint = MaterialTheme.colorScheme.primary,
            )
        }
        Spacer(Modifier.height(5.dp))
        Box(
            modifier =
                Modifier.fillMaxWidth()
                    .height(3.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surfaceContainerHighest)
        ) {
            Box(
                modifier =
                    Modifier.fillMaxWidth(entry.fraction)
                        .height(3.dp)
                        .background(MaterialTheme.colorScheme.primary)
            )
        }
    }
}

@Composable
private fun SideCalendarRow(
    entry: CalendarEntry,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val ep = Episode(entry.season, entry.episode, entry.name)
    val display = ep.displayTitle()
    val short = if (entry.season > 1) "S${entry.season} B${entry.episode}" else "${entry.episode}. Bölüm"
    val line = if (display == "Bölüm ${entry.episode}") short else "$short • $display"
    Row(
        modifier =
            Modifier.fillMaxWidth()
                .pressScale(interaction)
                .clip(RoundedCornerShape(12.dp))
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AsyncImage(
            model = entry.title.poster,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier =
                Modifier.width(30.dp)
                    .aspectRatio(2f / 3f)
                    .clip(RoundedCornerShape(8.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHighest),
        )
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = entry.title.name,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = line,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private fun formatCalendarDate(iso: String): String =
    runCatching {
            LocalDate.parse(iso)
                .format(DateTimeFormatter.ofPattern("d MMMM", Locale.forLanguageTag("tr-TR")))
        }
        .getOrDefault(iso)

private fun formatWatchDuration(totalMs: Long): String {
    val totalMinutes = (totalMs / 60_000L).coerceAtLeast(0L)
    val hours = totalMinutes / 60L
    val minutes = totalMinutes % 60L
    return when {
        hours > 0L && minutes > 0L -> "$hours saat $minutes dakika"
        hours > 0L -> "$hours saat"
        minutes > 0L -> "$minutes dakika"
        else -> "1 dakikadan az"
    }
}
