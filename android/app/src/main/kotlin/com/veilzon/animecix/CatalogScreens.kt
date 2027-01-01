@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.veilzon.animecix

import android.widget.Toast
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import com.veilzon.animecix.core.CatalogRepository
import com.veilzon.animecix.core.CatalogSourceGroup
import com.veilzon.animecix.core.DownloadItem
import com.veilzon.animecix.core.DownloadManager
import com.veilzon.animecix.core.DownloadStatus
import com.veilzon.animecix.core.EpisodeThumbCache
import com.veilzon.animecix.core.Episode
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.ResolvedVideo
import com.veilzon.animecix.core.SettingsStore
import com.veilzon.animecix.core.WatchEntry
import com.veilzon.animecix.core.WatchStore
import com.veilzon.animecix.core.displayTitle
import com.veilzon.animecix.core.Title
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collect
import kotlinx.coroutines.launch

// ---------------------------------------------------------------------------
// Keşfet / canlı arama
// ---------------------------------------------------------------------------

@Composable
internal fun DiscoverContent(
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onOpenTitle: (Title) -> Unit,
    modifier: Modifier = Modifier,
) {
    var query by remember { mutableStateOf("") }
    var results by remember { mutableStateOf<List<Title>>(emptyList()) }
    var searching by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var searchNonce by remember { mutableIntStateOf(0) }

    var discoverItems by remember { mutableStateOf<List<Title>>(emptyList()) }
    var discoverPage by remember { mutableIntStateOf(0) }
    var discoverLastPage by remember { mutableIntStateOf(1) }
    var discoverTotal by remember { mutableIntStateOf(0) }
    var discoverLoading by remember { mutableStateOf(true) }
    var discoverLoadingMore by remember { mutableStateOf(false) }
    var discoverError by remember { mutableStateOf<String?>(null) }
    var discoverNonce by remember { mutableIntStateOf(0) }
    var discoverRetry by remember { mutableIntStateOf(0) }
    val listState = rememberLazyListState()

    LaunchedEffect(discoverNonce) {
        discoverLoading = true
        discoverError = null
        discoverPage = 0
        CatalogRepository.discover(1)
            .onSuccess { page ->
                discoverItems = page.items
                discoverPage = page.page
                discoverLastPage = page.lastPage
                discoverTotal = page.total
                discoverLoading = false
            }
            .onFailure {
                discoverError = "Keşfet yüklenemedi"
                discoverLoading = false
            }
    }

    LaunchedEffect(query, searchNonce) {
        val q = query.trim()
        if (q.isEmpty()) {
            results = emptyList()
            searching = false
            error = null
            return@LaunchedEffect
        }
        searching = true
        error = null
        delay(350)
        CatalogRepository.search(q)
            .onSuccess {
                results = it
                searching = false
            }
            .onFailure {
                error = "Arama başarısız"
                searching = false
            }
    }

    // Aşağı kaydırdıkça sonraki sayfayı yükle.
    LaunchedEffect(
        listState,
        discoverItems.size,
        discoverPage,
        discoverLastPage,
        discoverRetry,
        query,
    ) {
        if (query.isNotBlank() || discoverPage >= discoverLastPage) return@LaunchedEffect
        snapshotFlow {
                val info = listState.layoutInfo
                val last = info.visibleItemsInfo.lastOrNull()?.index ?: 0
                last to info.totalItemsCount
            }
            .collect { (last, total) ->
                if (
                    total > 0 &&
                        last >= total - 3 &&
                        !discoverLoading &&
                        !discoverLoadingMore &&
                        discoverPage < discoverLastPage
                ) {
                    discoverLoadingMore = true
                    val next = discoverPage + 1
                    CatalogRepository.discover(next)
                        .onSuccess { page ->
                            discoverItems =
                                (discoverItems + page.items).distinctBy { it.id }
                            discoverPage = page.page
                            discoverLastPage = page.lastPage
                            discoverTotal = page.total
                            discoverError = null
                        }
                        .onFailure {
                            discoverError = "Daha fazla yüklenemedi"
                        }
                    discoverLoadingMore = false
                }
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
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 16.dp, bottom = 112.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            item {
                TopIdentityRow(
                    modifier = Modifier.padding(horizontal = 20.dp),
                    showBrand = showBrand,
                    title = "Keşfet",
                    themeMode = themeMode,
                    onThemeChange = onThemeChange,
                )
            }
            item {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    SearchPillField(
                        value = query,
                        onValueChange = { query = it },
                        placeholder = "Anime, film veya tür ara",
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 16.dp),
                    )
                    SearchLoadingBar(
                        active = query.isNotBlank() && searching,
                        modifier = Modifier.padding(horizontal = 24.dp),
                    )
                }
            }
            when {
                query.isBlank() -> {
                    item {
                        Row(
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(horizontal = 20.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "Tüm Animeler",
                                style = MaterialTheme.typography.titleLarge,
                                fontWeight = FontWeight.Bold,
                                modifier =
                                    Modifier.weight(1f)
                                        .semantics { heading() },
                            )
                            if (discoverTotal > 0) {
                                Text(
                                    text = "$discoverTotal anime",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                    when {
                        discoverLoading ->
                            item {
                                MessageSurface(
                                    text = "Animeler yükleniyor…",
                                    modifier = Modifier.padding(horizontal = 16.dp),
                                    showProgress = true,
                                )
                            }
                        discoverError != null && discoverItems.isEmpty() ->
                            item {
                                ErrorSurface(
                                    message = discoverError ?: "İçerik yüklenemedi",
                                    onRetry = { discoverNonce++ },
                                    modifier = Modifier.padding(horizontal = 16.dp),
                                )
                            }
                        discoverItems.isEmpty() ->
                            item {
                                MessageSurface(
                                    text = "Anime bulunamadı.",
                                    modifier = Modifier.padding(horizontal = 16.dp),
                                )
                            }
                        else -> {
                            discoverItems.chunked(columns).forEachIndexed { rowIndex, row ->
                                item(key = "discover-$rowIndex-${row.first().id}") {
                                    PopularRow(
                                        row = row,
                                        onOpenTitle = onOpenTitle,
                                        modifier = Modifier.padding(horizontal = 20.dp),
                                    )
                                }
                            }
                            if (discoverLoadingMore) {
                                item {
                                    LinearWavyProgressIndicator(
                                        modifier =
                                            Modifier.fillMaxWidth()
                                                .padding(horizontal = 24.dp)
                                    )
                                }
                            } else if (discoverError != null) {
                                item {
                                    Column(
                                        modifier =
                                            Modifier.fillMaxWidth()
                                                .padding(vertical = 8.dp),
                                        horizontalAlignment = Alignment.CenterHorizontally,
                                        verticalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        Text(
                                            text = "Daha fazla yüklenemedi",
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            textAlign = TextAlign.Center,
                                        )
                                        Button(
                                            onClick = {
                                                discoverError = null
                                                discoverRetry++
                                            }
                                        ) {
                                            Text("Tekrar dene")
                                        }
                                    }
                                }
                            } else if (discoverPage >= discoverLastPage) {
                                item {
                                    Text(
                                        text = "Tüm animeler yüklendi",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        textAlign = TextAlign.Center,
                                        modifier =
                                            Modifier.fillMaxWidth()
                                                .padding(vertical = 8.dp),
                                    )
                                }
                            }
                        }
                    }
                }
                error != null ->
                    item {
                        ErrorSurface(
                            message = error ?: "Arama yapılamadı",
                            onRetry = { searchNonce++ },
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                results.isEmpty() && !searching ->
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
                                text = "“${query.trim()}” için sonuç bulunamadı",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.SemiBold,
                                textAlign = TextAlign.Center,
                            )
                        }
                    }
                else -> {
                    if (results.isNotEmpty()) {
                        item {
                            Text(
                                text = "${results.size} sonuç",
                                style = MaterialTheme.typography.labelLarge,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 20.dp),
                            )
                        }
                        results.forEach { title ->
                            item(key = "search-${title.id}") {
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
    }
}

@Composable
internal fun SearchLoadingBar(active: Boolean, modifier: Modifier = Modifier) {
    AnimatedVisibility(
        visible = active,
        enter =
            fadeIn(animationSpec = MaterialTheme.motionScheme.fastEffectsSpec()) +
                expandVertically(
                    animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                ),
        exit =
            fadeOut(animationSpec = MaterialTheme.motionScheme.fastEffectsSpec()) +
                shrinkVertically(
                    animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                ),
        modifier = modifier,
    ) {
        LinearWavyProgressIndicator(
            modifier = Modifier.fillMaxWidth().height(10.dp),
            color = MaterialTheme.colorScheme.primary,
            trackColor = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f),
        )
    }
}

@Composable
internal fun SearchPillField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    autoFocus: Boolean = false,
    onClose: (() -> Unit)? = null,
) {
    val focusRequester = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    val buttonInteraction = remember { MutableInteractionSource() }
    LaunchedEffect(autoFocus) {
        if (autoFocus) {
            runCatching { focusRequester.requestFocus() }
        }
    }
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
            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                if (value.isEmpty()) {
                    Text(
                        text = placeholder,
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                BasicTextField(
                    value = value,
                    onValueChange = onValueChange,
                    modifier =
                        Modifier.fillMaxWidth()
                            .focusRequester(focusRequester),
                    singleLine = true,
                    textStyle =
                        MaterialTheme.typography.bodyLarge.copy(
                            color = MaterialTheme.colorScheme.onSurface
                        ),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    keyboardOptions =
                        KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions =
                        KeyboardActions(onSearch = { focusManager.clearFocus() }),
                )
            }
            if (value.isNotEmpty() || onClose != null) {
                Spacer(Modifier.width(8.dp))
                Box(
                    modifier =
                        Modifier.size(48.dp)
                            .pressScale(buttonInteraction)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.primaryContainer)
                            .clickable(
                                interactionSource = buttonInteraction,
                                indication = LocalIndication.current,
                            ) {
                                if (value.isNotEmpty()) {
                                    onValueChange("")
                                    focusManager.clearFocus()
                                } else {
                                    focusManager.clearFocus()
                                    onClose?.invoke()
                                }
                            }
                            .semantics {
                                contentDescription =
                                    if (value.isNotEmpty()) "Aramayı temizle"
                                    else "Aramayı kapat"
                            },
                    contentAlignment = Alignment.Center,
                ) {
                    SymbolIcon(
                        name = "close",
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.onPrimaryContainer,
                        size = 20.dp,
                    )
                }
            }
        }
    }
}

@Composable
private fun PopularRow(
    row: List<Title>,
    onOpenTitle: (Title) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        row.forEach { title ->
            DiscoverPosterCell(
                title = title,
                modifier = Modifier.weight(1f),
                onClick = { onOpenTitle(title) },
            )
        }
        if (row.size == 1) {
            Spacer(Modifier.weight(1f))
        }
    }
}

@Composable
private fun DiscoverPosterCell(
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
                    .clip(RoundedCornerShape(20.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
        )
        Spacer(Modifier.height(7.dp))
        Text(
            text = title.name,
            style = MaterialTheme.typography.titleSmall,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val sub =
            listOfNotNull(title.year?.toString(), title.genres.firstOrNull())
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

// ---------------------------------------------------------------------------
// Başlık detayı + bölüm listesi
// ---------------------------------------------------------------------------

private enum class SourcePickerMode {
    Play,
    Download,
}

private data class SourcePickerRequest(
    val episode: Episode,
    val mode: SourcePickerMode,
)

private fun mirrorLikelySupported(url: String): Boolean {
    val lower = url.lowercase()
    val path = lower.substringBefore('?')
    return lower.contains("tau-video.xyz/embed/") ||
        lower.contains("sibnet.ru") ||
        lower.contains("streamtape.com") ||
        lower.contains("veilzonsubs") ||
        path.endsWith(".mp4") ||
        path.endsWith(".m3u8") ||
        path.endsWith(".mkv") ||
        path.endsWith(".webm")
}

@Composable
internal fun DetailScreen(
    title: Title,
    onBack: () -> Unit,
    onPlay: (Episode, ResolvedVideo?, Boolean) -> Unit,
) {
    var episodes by remember(title.id) { mutableStateOf<List<Episode>>(emptyList()) }
    var loading by remember(title.id) { mutableStateOf(true) }
    var error by remember(title.id) { mutableStateOf<String?>(null) }
    var reloadKey by remember(title.id) { mutableIntStateOf(0) }
    var selectedSeason by remember(title.id) { mutableStateOf<Int?>(null) }
    val watchRevision = WatchStore.revision
    val libraryRevision = LibraryStore.revision
    val isFavorite = LibraryStore.isFavorite(title.id)
    val inMarathon = LibraryStore.isInMarathon(title.id)
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val downloadRevision = DownloadManager.revision
    var pickerRequest by remember(title.id) { mutableStateOf<SourcePickerRequest?>(null) }
    var pickerSources by remember(title.id) {
        mutableStateOf<List<CatalogSourceGroup>>(emptyList())
    }
    var pickerLoading by remember(title.id) { mutableStateOf(false) }
    var pickerError by remember(title.id) { mutableStateOf<String?>(null) }
    var pickerReload by remember(title.id) { mutableIntStateOf(0) }
    var pickerResolvingKey by remember(title.id) { mutableStateOf<String?>(null) }

    LaunchedEffect(title.id, reloadKey) {
        loading = true
        error = null
        CatalogRepository.episodes(title)
            .onSuccess {
                episodes = it
                loading = false
            }
            .onFailure {
                error = "Bölüm listesi yüklenemedi"
                loading = false
            }
    }

    LaunchedEffect(pickerRequest, pickerReload) {
        val req = pickerRequest ?: return@LaunchedEffect
        pickerLoading = true
        pickerError = null
        pickerSources = emptyList()
        CatalogRepository.sources(title, req.episode)
            .onSuccess {
                pickerSources = it
                pickerLoading = false
            }
            .onFailure {
                pickerError = "Kaynaklar yüklenemedi"
                pickerLoading = false
            }
    }

    val chooseSourceGroup: (CatalogSourceGroup) -> Unit = { group ->
        val req = pickerRequest
        if (req != null && pickerResolvingKey == null) {
            val key = "${group.templateId}:${group.name}"
            pickerResolvingKey = key
            scope.launch {
                val quality =
                    if (req.mode == SourcePickerMode.Download) {
                        SettingsStore.getString("download_quality", "best")
                    } else {
                        "best"
                    }
                val ordered =
                    group.mirrors.sortedByDescending {
                        if (mirrorLikelySupported(it.url)) 1 else 0
                    }
                var resolved: ResolvedVideo? = null
                for (mirror in ordered) {
                    val video = CatalogRepository.resolveEmbed(mirror.url, quality).getOrNull()
                    if (video != null) {
                        resolved = video
                        break
                    }
                }
                pickerResolvingKey = null
                if (pickerRequest != req) return@launch
                val video = resolved
                if (video == null) {
                    Toast.makeText(context, "Bu kaynak açılamadı", Toast.LENGTH_SHORT).show()
                } else {
                    pickerRequest = null
                    if (req.mode == SourcePickerMode.Play) {
                        onPlay(req.episode, video, false)
                    } else {
                        DownloadManager.enqueue(context, title, req.episode, video)
                    }
                }
            }
        }
    }

    val seasons = remember(episodes) { episodes.map { it.season }.distinct().sorted() }
    LaunchedEffect(seasons) {
        if (selectedSeason == null || selectedSeason !in seasons) {
            selectedSeason = seasons.firstOrNull() ?: 1
        }
    }
    val seasonEpisodes =
        remember(episodes, selectedSeason) {
            episodes.filter { it.season == (selectedSeason ?: 1) }
        }

    Surface(
        modifier = Modifier.fillMaxSize(),
        color = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        LazyColumn(
            modifier =
                Modifier.fillMaxSize()
                    .statusBarsPadding()
                    .navigationBarsPadding(),
            contentPadding = PaddingValues(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            item {
                DetailHeader(title = title, onBack = onBack)
            }
            item {
                Column(
                    modifier = Modifier.padding(horizontal = 20.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(verticalAlignment = Alignment.Top) {
                        AsyncImage(
                            model = title.poster,
                            contentDescription = title.name,
                            contentScale = ContentScale.Crop,
                            modifier =
                                Modifier.width(92.dp)
                                    .aspectRatio(2f / 3f)
                                    .clip(RoundedCornerShape(18.dp))
                                    .background(MaterialTheme.colorScheme.surfaceContainerHigh),
                        )
                        Spacer(Modifier.width(14.dp))
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                text = title.name,
                                style = MaterialTheme.typography.headlineSmall,
                                fontWeight = FontWeight.ExtraBold,
                                modifier = Modifier.semantics { heading() },
                            )
                            if (title.metaLine.isNotBlank()) {
                                Text(
                                    text = title.metaLine,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            title.genreLine?.let { genres ->
                                Text(
                                    text = genres,
                                    style = MaterialTheme.typography.labelMedium,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            }
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                title.ratingText?.let { rating ->
                                    RatingPill(rating)
                                }
                                Text(
                                    text = title.typeLabel,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                    title.description?.let { desc ->
                        Text(
                            text = desc,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        LibraryActionPill(
                            icon = "favorite",
                            label = if (isFavorite) "Favorilerde" else "Favorile",
                            selected = isFavorite,
                            filled = isFavorite,
                            onClick = { LibraryStore.toggleFavorite(title) },
                        )
                        LibraryActionPill(
                            icon = "flag",
                            label = if (inMarathon) "Maratonda" else "Maratona ekle",
                            selected = inMarathon,
                            filled = inMarathon,
                            onClick = { LibraryStore.toggleMarathon(title) },
                        )
                    }
                }
            }
            item {
                Row(
                    modifier =
                        Modifier.fillMaxWidth()
                            .padding(horizontal = 20.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "Bölümler",
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold,
                        modifier =
                            Modifier.weight(1f)
                                .semantics { heading() },
                    )
                    if (!loading && error == null && episodes.isNotEmpty()) {
                        Text(
                            text = "${episodes.size} bölüm",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            if (seasons.size > 1) {
                item {
                    Row(
                        modifier =
                            Modifier.fillMaxWidth()
                                .horizontalScroll(rememberScrollState())
                                .padding(horizontal = 20.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        seasons.forEach { season ->
                            SeasonChip(
                                label = "Sezon $season",
                                selected = season == selectedSeason,
                                onClick = { selectedSeason = season },
                            )
                        }
                    }
                }
            }
            when {
                loading ->
                    item {
                        Column(
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(horizontal = 20.dp),
                            verticalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            LinearWavyProgressIndicator(Modifier.fillMaxWidth())
                            Text(
                                text = "Bölümler yükleniyor…",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                error != null ->
                    item {
                        ErrorSurface(
                            message = error ?: "Bölümler yüklenemedi",
                            onRetry = { reloadKey++ },
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                episodes.isEmpty() ->
                    item {
                        MessageSurface(
                            text = "Bölüm bulunamadı.",
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                else -> {
                    seasonEpisodes.forEach { ep ->
                        item(key = "ep-${ep.season}-${ep.episode}") {
                            val download =
                                remember(downloadRevision, title.id, ep.season, ep.episode) {
                                    DownloadManager.itemForEpisode(
                                        title.id,
                                        ep.season,
                                        ep.episode,
                                    )
                                }
                            val watchEntry =
                                remember(watchRevision, ep.season, ep.episode) {
                                    WatchStore.entryFor(title.id, ep.season, ep.episode)
                                }
                            EpisodeRow(
                                title = title,
                                episode = ep,
                                isMovie = title.isMovie,
                                progress = watchEntry,
                                download = download,
                                onToggleWatched = {
                                    WatchStore.setEpisodeWatched(
                                        title,
                                        ep,
                                        watchEntry?.isCompleted != true,
                                    )
                                },
                                onDownload = {
                                    val current =
                                        DownloadManager.itemForEpisode(
                                            title.id,
                                            ep.season,
                                            ep.episode,
                                        )
                                    when (current?.status) {
                                        DownloadStatus.Completed -> Unit
                                        DownloadStatus.Downloading,
                                        DownloadStatus.Queued -> DownloadManager.pause(current.id)
                                        DownloadStatus.Paused,
                                        DownloadStatus.Failed ->
                                            DownloadManager.resume(context, current.id)
                                        null -> {
                                            pickerResolvingKey = null
                                            pickerRequest =
                                                SourcePickerRequest(ep, SourcePickerMode.Download)
                                        }
                                    }
                                },
                                onClick = {
                                    pickerResolvingKey = null
                                    pickerRequest = SourcePickerRequest(ep, SourcePickerMode.Play)
                                },
                            )
                        }
                    }
                }
            }
        }
        val activeReq = pickerRequest
        if (activeReq != null) {
            ModalBottomSheet(
                onDismissRequest = {
                    pickerRequest = null
                    pickerResolvingKey = null
                },
                containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
            ) {
                val downloadedFile =
                    if (activeReq.mode == SourcePickerMode.Play) {
                        DownloadManager.completedFileFor(
                                context,
                                title.id,
                                activeReq.episode.season,
                                activeReq.episode.episode,
                            )
                            ?.absolutePath
                    } else {
                        null
                    }
                SourcePickerSheetContent(
                    episode = activeReq.episode,
                    mode = activeReq.mode,
                    loading = pickerLoading,
                    error = pickerError,
                    sources = pickerSources,
                    resolvingKey = pickerResolvingKey,
                    downloaded = downloadedFile != null,
                    onRetry = { pickerReload++ },
                    onSelect = chooseSourceGroup,
                    onPlayDownloaded = {
                        pickerRequest = null
                        onPlay(activeReq.episode, null, true)
                    },
                )
            }
        }
    }
}

@Composable
private fun SourcePickerSheetContent(
    episode: Episode,
    mode: SourcePickerMode,
    loading: Boolean,
    error: String?,
    sources: List<CatalogSourceGroup>,
    resolvingKey: String?,
    downloaded: Boolean,
    onRetry: () -> Unit,
    onSelect: (CatalogSourceGroup) -> Unit,
    onPlayDownloaded: () -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Column(modifier = Modifier.padding(horizontal = 20.dp)) {
            Text(
                text =
                    if (mode == SourcePickerMode.Play) "Kaynak Seç"
                    else "İndirmek için Kaynak Seç",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
            Spacer(Modifier.height(4.dp))
            val epTitle = episode.displayTitle().ifBlank { "Bölüm ${episode.episode}" }
            val epLabel =
                if (epTitle == "Bölüm ${episode.episode}") epTitle
                else "$epTitle • Bölüm ${episode.episode}"
            Text(
                text =
                    "$epLabel • " +
                        if (mode == SourcePickerMode.Play) "Açmak için bir fansub seç"
                        else "İndirmek için bir fansub seç",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (mode == SourcePickerMode.Play && downloaded) {
            Spacer(Modifier.height(12.dp))
            DownloadedSourceRow(
                onClick = onPlayDownloaded,
                modifier = Modifier.padding(horizontal = 16.dp),
            )
        }
        Spacer(Modifier.height(10.dp))
        when {
            loading -> SourcePickerSkeleton()
            error != null ->
                Column(
                    modifier =
                        Modifier.fillMaxWidth()
                            .padding(horizontal = 20.dp, vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        text = error,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                    Spacer(Modifier.height(8.dp))
                    Button(onClick = onRetry) { Text("Tekrar dene") }
                }
            sources.isEmpty() ->
                Box(
                    modifier = Modifier.fillMaxWidth().padding(24.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = "Kaynak bulunamadı.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            else ->
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().heightIn(max = 460.dp),
                    contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(
                        items = sources,
                        key = { "${it.templateId}:${it.name}" },
                    ) { group ->
                        val key = "${group.templateId}:${group.name}"
                        SourcePickerRow(
                            group = group,
                            mode = mode,
                            busy = resolvingKey == key,
                            enabled = resolvingKey == null,
                            onClick = { onSelect(group) },
                        )
                    }
                }
        }
    }
}

@Composable
private fun DownloadedSourceRow(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.primaryContainer,
        contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
        modifier =
            modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier =
                    Modifier.size(38.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.primary),
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    name = "download_done",
                    contentDescription = null,
                    size = 20.dp,
                    tint = MaterialTheme.colorScheme.onPrimary,
                )
            }
            Column(Modifier.weight(1f)) {
                Text(
                    text = "İndirilen dosyayı aç",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = "Çevrimdışı oynat • cihazda indirilmiş",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = 0.75f),
                )
            }
            SymbolIcon(
                name = "play_arrow",
                contentDescription = null,
                size = 22.dp,
            )
        }
    }
}

@Composable
private fun SourcePickerRow(
    group: CatalogSourceGroup,
    mode: SourcePickerMode,
    busy: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor = MaterialTheme.colorScheme.onSurface,
        modifier =
            Modifier.fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .clickable(
                    enabled = enabled,
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier =
                    Modifier.size(38.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.secondaryContainer),
                contentAlignment = Alignment.Center,
            ) {
                if (busy) {
                    CircularProgressIndicator(
                        strokeWidth = 2.dp,
                        modifier = Modifier.size(20.dp),
                    )
                } else {
                    SymbolIcon(
                        name = if (mode == SourcePickerMode.Play) "play_arrow" else "download",
                        contentDescription = null,
                        size = 20.dp,
                        tint = MaterialTheme.colorScheme.onSecondaryContainer,
                    )
                }
            }
            Column(Modifier.weight(1f)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = group.name,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (!group.approvedOnly) {
                        Text(
                            text = "eski",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                Spacer(Modifier.height(2.dp))
                val meta =
                    buildString {
                        if (group.rating > 0.0) {
                            append(String.format(java.util.Locale.US, "★ %.1f", group.rating))
                            append(" • ")
                        }
                        append("${group.mirrors.size} kaynak")
                    }
                Text(
                    text = meta,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun SourcePickerSkeleton() {
    val transition = rememberInfiniteTransition(label = "sourceSkeleton")
    val alpha by
        transition.animateFloat(
            initialValue = 0.35f,
            targetValue = 0.75f,
            animationSpec = infiniteRepeatable(tween(700), RepeatMode.Reverse),
            label = "sourceSkeletonAlpha",
        )
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        repeat(5) {
            Surface(
                shape = RoundedCornerShape(16.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                modifier = Modifier.fillMaxWidth().alpha(alpha),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Box(
                        modifier =
                            Modifier.size(38.dp)
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.12f))
                    )
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Box(
                            modifier =
                                Modifier.fillMaxWidth(0.55f)
                                    .height(14.dp)
                                    .clip(RoundedCornerShape(5.dp))
                                    .background(
                                        MaterialTheme.colorScheme.onSurface.copy(alpha = 0.14f)
                                    )
                        )
                        Box(
                            modifier =
                                Modifier.fillMaxWidth(0.35f)
                                    .height(10.dp)
                                    .clip(RoundedCornerShape(5.dp))
                                    .background(
                                        MaterialTheme.colorScheme.onSurface.copy(alpha = 0.10f)
                                    )
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun DetailHeader(
    title: Title,
    onBack: () -> Unit,
) {
    val backInteraction = remember { MutableInteractionSource() }
    Box(
        modifier =
            Modifier.fillMaxWidth()
                .height(196.dp)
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
                            0f to MaterialTheme.colorScheme.surface.copy(alpha = 0.10f),
                            0.45f to Color.Transparent,
                            0.82f to MaterialTheme.colorScheme.surface.copy(alpha = 0.75f),
                            1f to MaterialTheme.colorScheme.surface,
                        )
                    )
        )
        Box(
            modifier =
                Modifier.align(Alignment.TopStart)
                    .padding(12.dp)
                    .size(44.dp)
                    .pressScale(backInteraction)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.88f))
                    .clickable(
                        interactionSource = backInteraction,
                        indication = LocalIndication.current,
                        onClick = onBack,
                    )
                    .semantics { contentDescription = "Geri" },
            contentAlignment = Alignment.Center,
        ) {
            SymbolIcon(
                name = "arrow_back",
                contentDescription = null,
                size = 22.dp,
            )
        }
    }
}

@Composable
private fun LibraryActionPill(
    icon: String,
    label: String,
    selected: Boolean,
    filled: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        shape = CircleShape,
        color =
            if (selected) MaterialTheme.colorScheme.secondaryContainer
            else MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor =
            if (selected) MaterialTheme.colorScheme.onSecondaryContainer
            else MaterialTheme.colorScheme.onSurface,
        modifier =
            Modifier.pressScale(interaction)
                .clip(CircleShape)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SymbolIcon(
                name = icon,
                contentDescription = null,
                filled = filled,
                size = 18.dp,
            )
            Text(
                text = label,
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

@Composable
private fun RatingPill(rating: String) {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.tertiaryContainer,
        contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            SymbolIcon("star", contentDescription = null, filled = true, size = 14.dp)
            Text(text = rating, style = MaterialTheme.typography.labelMedium)
        }
    }
}

@Composable
private fun SeasonChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Surface(
        shape = CircleShape,
        color =
            if (selected) MaterialTheme.colorScheme.primary
            else MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor =
            if (selected) MaterialTheme.colorScheme.onPrimary
            else MaterialTheme.colorScheme.onSurface,
        modifier =
            Modifier.pressScale(interactionSource)
                .clip(CircleShape)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelLarge,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 9.dp),
        )
    }
}

@Composable
private fun EpisodeRow(
    title: Title,
    episode: Episode,
    isMovie: Boolean,
    progress: WatchEntry?,
    download: DownloadItem?,
    onToggleWatched: () -> Unit,
    onDownload: () -> Unit,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val context = LocalContext.current
    val thumbRevision = EpisodeThumbCache.revision
    val frameFile =
        remember(title.id, episode.season, episode.episode, thumbRevision) {
            if (episode.thumbnail.isNullOrBlank()) {
                EpisodeThumbCache.cachedFile(
                    context,
                    title.id,
                    episode.season,
                    episode.episode,
                )
            } else {
                null
            }
        }
    LaunchedEffect(title.id, episode.season, episode.episode, episode.thumbnail, thumbRevision) {
        if (episode.thumbnail.isNullOrBlank() && frameFile == null) {
            EpisodeThumbCache.ensure(context, title, episode.season, episode.episode)
        }
    }
    val display = if (isMovie) episode.name else episode.displayTitle()
    val episodeText = if (isMovie) null else "Bölüm ${episode.episode}"
    val sub = if (episodeText != null && display != episodeText) episodeText else null
    Row(
        modifier =
            Modifier.fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 4.dp)
                .pressScale(interactionSource)
                .clip(RoundedCornerShape(18.dp))
                .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier =
                Modifier.width(108.dp)
                    .aspectRatio(16f / 9f)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surfaceContainerHighest),
            contentAlignment = Alignment.Center,
        ) {
            val fallbackCover: Any? =
                frameFile
                    ?: title.backdrop?.takeIf { it.isNotBlank() }
                    ?: title.poster
            if (fallbackCover != null) {
                AsyncImage(
                    model = fallbackCover,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            }
            val episodeCover = episode.thumbnail?.takeIf { it.isNotBlank() }
            if (episodeCover != null) {
                AsyncImage(
                    model = episodeCover,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            }
            Box(
                modifier =
                    Modifier.fillMaxSize()
                        .background(
                            Brush.verticalGradient(
                                0f to Color.Transparent,
                                1f to Color.Black.copy(alpha = 0.35f),
                            )
                        )
            )
            Box(
                modifier =
                    Modifier.size(30.dp)
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.55f)),
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    name = if (isMovie) "movie" else "play_arrow",
                    contentDescription = null,
                    size = 18.dp,
                    tint = Color.White,
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = display,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (sub != null) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = sub,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.height(6.dp))
            Box(
                modifier =
                    Modifier.fillMaxWidth()
                        .height(4.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest)
            ) {
                val frac = progress?.fraction ?: 0f
                if (frac > 0f) {
                    Box(
                        modifier =
                            Modifier.fillMaxWidth(frac)
                                .height(4.dp)
                                .background(MaterialTheme.colorScheme.primary)
                    )
                }
            }
            if (progress != null && progress.hasProgress) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text =
                        if (progress.isCompleted) "İzlendi"
                        else "Kaldığın yer: %${progress.percent}",
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = if (progress.isCompleted) FontWeight.SemiBold else FontWeight.Normal,
                    color =
                        if (progress.isCompleted) MaterialTheme.colorScheme.primary
                        else MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.width(4.dp))
        val downloadInteraction = remember { MutableInteractionSource() }
        Box(
            modifier =
                Modifier.size(40.dp)
                    .pressScale(downloadInteraction)
                    .clip(CircleShape)
                    .clickable(
                        interactionSource = downloadInteraction,
                        indication = LocalIndication.current,
                        onClick = onDownload,
                    )
                    .semantics {
                        contentDescription =
                            when (download?.status) {
                                DownloadStatus.Completed -> "İndirildi"
                                DownloadStatus.Downloading,
                                DownloadStatus.Queued,
                                null -> "İndir"
                                DownloadStatus.Paused,
                                DownloadStatus.Failed -> "İndirmeyi sürdür"
                            }
                    },
            contentAlignment = Alignment.Center,
        ) {
            when {
                download?.status == DownloadStatus.Downloading ||
                    download?.status == DownloadStatus.Queued ->
                    CircularProgressIndicator(
                        strokeWidth = 2.dp,
                        modifier = Modifier.size(20.dp),
                    )
                download?.status == DownloadStatus.Completed ->
                    SymbolIcon(
                        name = "download_done",
                        contentDescription = null,
                        size = 22.dp,
                        tint = MaterialTheme.colorScheme.primary,
                    )
                download?.status == DownloadStatus.Failed ->
                    SymbolIcon(
                        name = "refresh",
                        contentDescription = null,
                        size = 22.dp,
                        tint = MaterialTheme.colorScheme.error,
                    )
                else ->
                    SymbolIcon(
                        name = "download",
                        contentDescription = null,
                        size = 22.dp,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
            }
        }
        Spacer(Modifier.width(2.dp))
        val watched = progress?.isCompleted == true
        val watchedInteraction = remember { MutableInteractionSource() }
        Box(
            modifier =
                Modifier.size(42.dp)
                    .pressScale(watchedInteraction)
                    .clip(CircleShape)
                    .clickable(
                        interactionSource = watchedInteraction,
                        indication = LocalIndication.current,
                        onClick = onToggleWatched,
                    )
                    .semantics {
                        contentDescription =
                            if (watched) "İzlendi işaretini kaldır"
                            else "İzlendi olarak işaretle"
                    },
            contentAlignment = Alignment.Center,
        ) {
            SymbolIcon(
                name = if (watched) "check_circle" else "radio_button_unchecked",
                contentDescription = null,
                size = 27.dp,
                filled = watched,
                tint =
                    if (watched) MaterialTheme.colorScheme.primary
                    else MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun MessageSurface(
    text: String,
    modifier: Modifier = Modifier,
    showProgress: Boolean = false,
) {
    Surface(
        shape = MaterialTheme.shapes.extraLarge,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (showProgress) {
                LinearWavyProgressIndicator(Modifier.fillMaxWidth())
            }
            Text(
                text = text,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun ErrorSurface(
    message: String,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        shape = MaterialTheme.shapes.extraLarge,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = "Bir sorun oluştu",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.ExtraBold,
            )
            Text(
                text = message,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.primaryContainer,
                contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                modifier = Modifier.clickable(onClick = onRetry),
            ) {
                Text(
                    text = "Tekrar dene",
                    style = MaterialTheme.typography.labelLarge,
                    modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp),
                )
            }
        }
    }
}
