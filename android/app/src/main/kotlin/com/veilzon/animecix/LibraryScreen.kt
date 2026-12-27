@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package com.veilzon.animecix

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import coil.compose.AsyncImage
import com.veilzon.animecix.core.CatalogRepository
import com.veilzon.animecix.core.Episode
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.MarathonItem
import com.veilzon.animecix.core.WatchEntry
import com.veilzon.animecix.core.Title
import com.veilzon.animecix.core.WatchStore
import com.veilzon.animecix.core.displayTitle
import kotlin.math.roundToInt

@Composable
internal fun LibraryContent(
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onOpenTitle: (Title) -> Unit,
    onResume: (Title, Episode) -> Unit,
    onExplore: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val libraryRevision = LibraryStore.revision
    val watchRevision = WatchStore.revision
    val favorites = remember(libraryRevision) { LibraryStore.favorites() }
    val marathonItems = remember(libraryRevision) { LibraryStore.marathonItems() }
    val historyEntries = remember(watchRevision) { WatchStore.history() }
    var episodeCounts by remember { mutableStateOf<Map<Long, Int>>(emptyMap()) }
    val countTargets = marathonItems.map { it.title.id to it.title.episodeCount }
    LaunchedEffect(countTargets) {
        for (item in marathonItems) {
            val t = item.title
            if (t.isMovie) continue
            val known = t.episodeCount?.takeIf { it > 0 } ?: episodeCounts[t.id]
            if (known != null) continue
            CatalogRepository.episodes(t).onSuccess { list ->
                val n = list.map { it.season to it.episode }.distinct().size
                if (n > 0) episodeCounts = episodeCounts + (t.id to n)
            }
        }
    }
    var selectedTab by remember { mutableIntStateOf(0) }
    var searchOpen by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val filteredFavorites =
        remember(favorites, query) {
            val q = query.trim()
            if (q.isEmpty()) favorites
            else favorites.filter { it.name.contains(q, ignoreCase = true) }
        }
    val filteredMarathon =
        remember(marathonItems, query) {
            val q = query.trim()
            if (q.isEmpty()) marathonItems
            else marathonItems.filter { it.title.name.contains(q, ignoreCase = true) }
        }
    val filteredHistory =
        remember(historyEntries, query) {
            val q = query.trim()
            if (q.isEmpty()) historyEntries
            else historyEntries.filter {
                it.title.name.contains(q, ignoreCase = true) ||
                    it.episode.name.contains(q, ignoreCase = true)
            }
        }
    val filteredCount =
        when (selectedTab) {
            0 -> filteredFavorites.size
            1 -> filteredMarathon.size
            else -> filteredHistory.size
        }

    val listState = rememberLazyListState()
    var draggingId by remember { mutableStateOf<Long?>(null) }
    var draggedOffsetY by remember { mutableFloatStateOf(0f) }
    var dropTargetId by remember { mutableStateOf<Long?>(null) }

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        val columns =
            when {
                maxWidth >= 720.dp -> 4
                maxWidth >= 520.dp -> 3
                else -> 2
            }
        val favoriteRows = filteredFavorites.chunked(columns)
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 16.dp, bottom = 112.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    TopIdentityRow(
                        modifier = Modifier.padding(horizontal = 20.dp),
                        showBrand = showBrand,
                        title = "Kitaplık",
                        themeMode = themeMode,
                        onThemeChange = onThemeChange,
                        onSearchClick = {
                            searchOpen = !searchOpen
                            if (!searchOpen) query = ""
                        },
                        searchActive = searchOpen,
                    )
                    AnimatedVisibility(
                        visible = searchOpen,
                        enter =
                            expandVertically(
                                animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                            ) + fadeIn(animationSpec = MaterialTheme.motionScheme.fastEffectsSpec()),
                        exit =
                            shrinkVertically(
                                animationSpec = MaterialTheme.motionScheme.defaultSpatialSpec()
                            ) + fadeOut(animationSpec = MaterialTheme.motionScheme.fastEffectsSpec()),
                    ) {
                        SearchPillField(
                            value = query,
                            onValueChange = { query = it },
                            placeholder = "Kitaplıkta ara",
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(horizontal = 16.dp),
                        )
                    }
                }
            }
            item {
                LibraryTabs(
                    selectedTab = selectedTab,
                    favoriteCount = favorites.size,
                    marathonCount = marathonItems.size,
                    historyCount = historyEntries.size,
                    onSelect = {
                        selectedTab = it
                        draggingId = null
                        draggedOffsetY = 0f
                        dropTargetId = null
                    },
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
            }
            if (filteredCount == 0) {
                item {
                    LibraryEmptyState(
                        tab = selectedTab,
                        hasQuery = query.isNotBlank(),
                        query = query.trim(),
                        onExplore = onExplore,
                    )
                }
            } else if (selectedTab == 0) {
                item {
                    Text(
                        text = "${filteredFavorites.size} favori",
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 20.dp),
                    )
                }
                favoriteRows.forEachIndexed { rowIndex, row ->
                    item(
                        key =
                            "lib-fav-$rowIndex-${row.joinToString("-") { it.id.toString() }}"
                    ) {
                        Row(
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(horizontal = 20.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            row.forEach { title ->
                                LibraryPosterCard(
                                    title = title,
                                    marathonMode = false,
                                    watchRevision = watchRevision,
                                    modifier = Modifier.weight(1f),
                                    onClick = { onOpenTitle(title) },
                                )
                            }
                            repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                        }
                    }
                }
            } else if (selectedTab == 1) {
                item {
                    MarathonSummaryCard(
                        items = filteredMarathon,
                        watchRevision = watchRevision,
                        episodeCounts = episodeCounts,
                        modifier = Modifier.padding(horizontal = 20.dp),
                    )
                }
                item {
                    Row(
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 20.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "${filteredMarathon.size} maraton yapımı",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.weight(1f),
                        )
                        val clearInteraction = remember { MutableInteractionSource() }
                        Text(
                            text = "Tümünü temizle",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                            modifier =
                                Modifier.pressScale(clearInteraction)
                                    .clip(CircleShape)
                                    .clickable(
                                        interactionSource = clearInteraction,
                                        indication = LocalIndication.current,
                                    ) {
                                        draggingId = null
                                        dropTargetId = null
                                        LibraryStore.clearMarathon()
                                    }
                                    .padding(horizontal = 10.dp, vertical = 6.dp),
                        )
                    }
                }
                filteredMarathon.forEach { item ->
                    item(key = "marathon-${item.title.id}") {
                        val myId = item.title.id
                        MarathonRow(
                            item = item,
                            watchRevision = watchRevision,
                            totalEpisodesOverride = episodeCounts[myId],
                            isDragging = draggingId == myId,
                            dragOffsetY = if (draggingId == myId) draggedOffsetY else 0f,
                            isDropTarget =
                                draggingId != null &&
                                    dropTargetId == myId &&
                                    draggingId != myId,
                            modifier = Modifier.animateItem().padding(horizontal = 20.dp),
                            onDragStart = {
                                draggingId = myId
                                draggedOffsetY = 0f
                                dropTargetId = null
                            },
                            onDrag = { deltaY ->
                                if (draggingId == myId) {
                                    draggedOffsetY += deltaY
                                    val myKey = "marathon-$myId"
                                    val info =
                                        listState.layoutInfo.visibleItemsInfo
                                            .firstOrNull { it.key == myKey }
                                    if (info != null) {
                                        val center = info.offset + draggedOffsetY + info.size / 2f
                                        val target =
                                            listState.layoutInfo.visibleItemsInfo
                                                .firstOrNull { other ->
                                                    val k = other.key as? String ?: return@firstOrNull false
                                                    k.startsWith("marathon-") &&
                                                        k != myKey &&
                                                        center >= other.offset &&
                                                        center <= other.offset + other.size
                                                }
                                        dropTargetId =
                                            (target?.key as? String)
                                                ?.removePrefix("marathon-")
                                                ?.toLongOrNull()
                                    }
                                }
                            },
                            onDragEnd = {
                                val target = dropTargetId
                                if (draggingId == myId && target != null && target != myId) {
                                    LibraryStore.moveMarathonRelative(myId, target)
                                }
                                draggingId = null
                                draggedOffsetY = 0f
                                dropTargetId = null
                            },
                            onDragCancel = {
                                draggingId = null
                                draggedOffsetY = 0f
                                dropTargetId = null
                            },
                            onToggleCompleted = {
                                LibraryStore.setMarathonCompleted(myId, !item.completed)
                            },
                            onRemove = { LibraryStore.removeMarathon(myId) },
                            onOpen = { onOpenTitle(item.title) },
                        )
                    }
                }
            } else {
                item {
                    Row(
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 20.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "${filteredHistory.size} izleme kaydı",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.weight(1f),
                        )
                        val clearHistoryInteraction = remember { MutableInteractionSource() }
                        Text(
                            text = "Tümünü temizle",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                            modifier =
                                Modifier.pressScale(clearHistoryInteraction)
                                    .clip(CircleShape)
                                    .clickable(
                                        interactionSource = clearHistoryInteraction,
                                        indication = LocalIndication.current,
                                    ) { WatchStore.clearHistory() }
                                    .padding(horizontal = 10.dp, vertical = 6.dp),
                        )
                    }
                }
                filteredHistory.forEach { entry ->
                    item(
                        key =
                            "history-${entry.title.id}-${entry.episode.season}-${entry.episode.episode}"
                    ) {
                        HistoryRow(
                            entry = entry,
                            modifier = Modifier.animateItem().padding(horizontal = 20.dp),
                            onOpen = { onOpenTitle(entry.title) },
                            onPlay = { onResume(entry.title, entry.episode) },
                            onRemove = {
                                WatchStore.removeEntry(
                                    entry.title.id,
                                    entry.episode.season,
                                    entry.episode.episode,
                                )
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun HistoryRow(
    entry: WatchEntry,
    modifier: Modifier = Modifier,
    onOpen: () -> Unit,
    onPlay: () -> Unit,
    onRemove: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val playInteraction = remember { MutableInteractionSource() }
    val removeInteraction = remember { MutableInteractionSource() }
    val progress = entry.fraction.coerceIn(0f, 1f)
    val shape = RoundedCornerShape(20.dp)
    Surface(
        shape = shape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier =
            modifier
                .fillMaxWidth()
                .pressScale(interaction)
                .clip(shape)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onOpen,
                ),
    ) {
        Row(
            modifier = Modifier.padding(start = 10.dp, end = 6.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AsyncImage(
                model = entry.title.poster,
                contentDescription = entry.title.name,
                contentScale = ContentScale.Crop,
                modifier =
                    Modifier.width(46.dp)
                        .aspectRatio(2f / 3f)
                        .clip(RoundedCornerShape(10.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
            )
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = entry.title.name,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val shortEp =
                    if (entry.episode.season > 1) {
                        "S${entry.episode.season} B${entry.episode.episode}"
                    } else {
                        "${entry.episode.episode}. Bölüm"
                    }
                val displayName = entry.episode.displayTitle()
                val epLabel =
                    if (entry.title.isMovie) {
                        "Film"
                    } else if (displayName == "Bölüm ${entry.episode.episode}") {
                        shortEp
                    } else {
                        "$shortEp • $displayName"
                    }
                Text(
                    text = epLabel,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Box(
                    modifier =
                        Modifier.fillMaxWidth()
                            .height(4.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                ) {
                    if (progress > 0f) {
                        Box(
                            modifier =
                                Modifier.fillMaxWidth(progress)
                                    .height(4.dp)
                                    .clip(CircleShape)
                                    .background(
                                        if (entry.isCompleted) MaterialTheme.colorScheme.tertiary
                                        else MaterialTheme.colorScheme.primary
                                    )
                        )
                    }
                }
                Spacer(Modifier.height(3.dp))
                Text(
                    text =
                        when {
                            entry.isCompleted -> "Tamamlandı"
                            entry.hasProgress -> "%${entry.percent} izlendi"
                            else -> "Başlandı"
                        },
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
            Spacer(Modifier.width(4.dp))
            Box(
                modifier =
                    Modifier.size(38.dp)
                        .pressScale(playInteraction)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.primaryContainer)
                        .clickable(
                            interactionSource = playInteraction,
                            indication = LocalIndication.current,
                            onClick = onPlay,
                        )
                        .semantics { contentDescription = "Devam et" },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    name = "play_arrow",
                    contentDescription = null,
                    size = 22.dp,
                    tint = MaterialTheme.colorScheme.onPrimaryContainer,
                )
            }
            MarathonSmallButton(
                icon = "delete",
                description = "Geçmişten sil",
                enabled = true,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                size = 36.dp,
                iconSize = 20.dp,
                onClick = onRemove,
            )
        }
    }
}

@Composable
private fun MarathonSummaryCard(
    items: List<MarathonItem>,
    watchRevision: Int,
    episodeCounts: Map<Long, Int>,
    modifier: Modifier = Modifier,
) {
    if (items.isEmpty()) return
    val fractions =
        remember(items, watchRevision, episodeCounts) {
            items.map { item ->
                if (item.completed) 1f
                else WatchStore.marathonProgressFor(item.title, episodeCounts[item.title.id]).fraction
            }
        }
    val done = fractions.count { it >= 0.999f }
    val average = if (fractions.isEmpty()) 0f else fractions.sum() / fractions.size
    val animated by
        animateFloatAsState(
            targetValue = average.coerceIn(0f, 1f),
            animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec(),
            label = "marathonSummary",
        )
    Surface(
        shape = RoundedCornerShape(24.dp),
        color = MaterialTheme.colorScheme.secondaryContainer,
        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(
                        text = "İzleme Maratonu İlerlemesi",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "$done / ${items.size} anime tamamlandı",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSecondaryContainer.copy(alpha = 0.78f),
                    )
                }
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.primary,
                    contentColor = MaterialTheme.colorScheme.onPrimary,
                ) {
                    Text(
                        text = "%${(animated * 100f).roundToInt()}",
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.ExtraBold,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    )
                }
            }
            Box(
                modifier =
                    Modifier.fillMaxWidth()
                        .height(7.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.onSecondaryContainer.copy(alpha = 0.16f))
            ) {
                Box(
                    modifier =
                        Modifier.fillMaxWidth(animated)
                            .height(7.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.primary)
                )
            }
        }
    }
}

private fun formatMarathonTime(ms: Long): String {
    val totalMinutes = (ms / 60_000L).coerceAtLeast(0L)
    val hours = totalMinutes / 60L
    val minutes = totalMinutes % 60L
    return when {
        hours > 0L && minutes > 0L -> "$hours sa $minutes dk"
        hours > 0L -> "$hours sa"
        minutes > 0L -> "$minutes dk"
        else -> "<1 dk"
    }
}

@Composable
private fun MarathonRow(
    item: MarathonItem,
    watchRevision: Int,
    totalEpisodesOverride: Int?,
    isDragging: Boolean,
    dragOffsetY: Float,
    isDropTarget: Boolean,
    modifier: Modifier = Modifier,
    onDragStart: () -> Unit,
    onDrag: (Float) -> Unit,
    onDragEnd: () -> Unit,
    onDragCancel: () -> Unit,
    onToggleCompleted: () -> Unit,
    onRemove: () -> Unit,
    onOpen: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val dragInteraction = remember { MutableInteractionSource() }
    val title = item.title
    val marathonProgress =
        remember(watchRevision, title.id, title.episodeCount, totalEpisodesOverride) {
            WatchStore.marathonProgressFor(title, totalEpisodesOverride)
        }
    val fraction = if (item.completed) 1f else marathonProgress.fraction
    val animatedFraction by
        animateFloatAsState(
            targetValue = fraction.coerceIn(0f, 1f),
            animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec(),
            label = "marathonRowProgress",
        )
    val elevation by
        animateDpAsState(
            targetValue = if (isDragging) 16.dp else if (isDropTarget) 6.dp else 0.dp,
            animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
            label = "marathonElevation",
        )
    val shape = RoundedCornerShape(20.dp)
    val currentOnDragStart by rememberUpdatedState(onDragStart)
    val currentOnDrag by rememberUpdatedState(onDrag)
    val currentOnDragEnd by rememberUpdatedState(onDragEnd)
    val currentOnDragCancel by rememberUpdatedState(onDragCancel)
    Surface(
        shape = shape,
        color =
            if (isDropTarget) MaterialTheme.colorScheme.secondaryContainer
            else MaterialTheme.colorScheme.surfaceContainerHigh,
        border = if (isDropTarget) BorderStroke(2.dp, MaterialTheme.colorScheme.primary) else null,
        shadowElevation = elevation,
        modifier =
            modifier
                .fillMaxWidth()
                .zIndex(if (isDragging) 2f else 0f)
                .graphicsLayer {
                    translationY = dragOffsetY
                    scaleX = if (isDragging) 1.02f else 1f
                    scaleY = if (isDragging) 1.02f else 1f
                    alpha = if (isDragging) 0.96f else 1f
                }
                .pressScale(interaction)
                .clip(shape)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onOpen,
                ),
    ) {
        Row(
            modifier = Modifier.padding(start = 4.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                modifier =
                    Modifier.size(36.dp)
                        .clip(CircleShape)
                        .background(
                            if (isDragging) MaterialTheme.colorScheme.primaryContainer
                            else Color.Transparent
                        )
                        .pointerInput(item.title.id) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = { currentOnDragStart() },
                                onDrag = { change, dragAmount ->
                                    change.consume()
                                    currentOnDrag(dragAmount.y)
                                },
                                onDragEnd = { currentOnDragEnd() },
                                onDragCancel = { currentOnDragCancel() },
                            )
                        }
                        .semantics {
                            contentDescription = "Uzun basıp sürükleyerek sırala"
                        },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    name = "drag_handle",
                    contentDescription = null,
                    size = 22.dp,
                    tint =
                        if (isDragging) MaterialTheme.colorScheme.onPrimaryContainer
                        else MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(Modifier.width(2.dp))
            AsyncImage(
                model = title.poster,
                contentDescription = title.name,
                contentScale = ContentScale.Crop,
                modifier =
                    Modifier.width(44.dp)
                        .aspectRatio(2f / 3f)
                        .clip(RoundedCornerShape(10.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
            )
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = title.name,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    textDecoration =
                        if (item.completed) TextDecoration.LineThrough else TextDecoration.None,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                val meta =
                    listOfNotNull(
                            title.year?.toString(),
                            title.genres.firstOrNull(),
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
                Spacer(Modifier.height(3.dp))
                Text(
                    text =
                        when {
                            item.completed -> "Tamamlandı"
                            marathonProgress.totalEpisodes > 0 ->
                                "İzlenen ${marathonProgress.watchedEpisodes} / ${marathonProgress.totalEpisodes} bölüm"
                            else -> "Henüz izlenme kaydı yok"
                        },
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
                Spacer(Modifier.height(4.dp))
                Box(
                    modifier =
                        Modifier.fillMaxWidth()
                            .height(4.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                ) {
                    if (animatedFraction > 0f) {
                        Box(
                            modifier =
                                Modifier.fillMaxWidth(animatedFraction)
                                    .height(4.dp)
                                    .clip(CircleShape)
                                    .background(MaterialTheme.colorScheme.primary)
                        )
                    }
                }
            }
            Spacer(Modifier.width(4.dp))
            MarathonSmallButton(
                icon = if (item.completed) "check_circle" else "radio_button_unchecked",
                description =
                    if (item.completed) "Tamamlandı işaretini kaldır"
                    else "Tamamlandı olarak işaretle",
                enabled = true,
                tint =
                    if (item.completed) MaterialTheme.colorScheme.primary
                    else MaterialTheme.colorScheme.onSurfaceVariant,
                size = 38.dp,
                iconSize = 22.dp,
                onClick = onToggleCompleted,
            )
            MarathonSmallButton(
                icon = "delete",
                description = "Maratondan sil",
                enabled = true,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                size = 38.dp,
                iconSize = 21.dp,
                onClick = onRemove,
            )
        }
    }
}

@Composable
private fun MarathonSmallButton(
    icon: String,
    description: String,
    enabled: Boolean,
    onClick: () -> Unit,
    tint: Color = MaterialTheme.colorScheme.onSurfaceVariant,
    size: androidx.compose.ui.unit.Dp = 30.dp,
    iconSize: androidx.compose.ui.unit.Dp = 20.dp,
) {
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier =
            Modifier.size(size)
                .pressScale(interaction)
                .clip(CircleShape)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    enabled = enabled,
                    onClick = onClick,
                )
                .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        SymbolIcon(
            name = icon,
            contentDescription = null,
            size = iconSize,
            tint = tint.copy(alpha = if (enabled) 1f else 0.32f),
        )
    }
}

@Composable
private fun LibraryTabs(
    selectedTab: Int,
    favoriteCount: Int,
    marathonCount: Int,
    historyCount: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        LibraryTab(
            icon = "favorite",
            label = "Favoriler",
            count = favoriteCount,
            selected = selectedTab == 0,
            onClick = { onSelect(0) },
            modifier = Modifier.weight(1f),
        )
        LibraryTab(
            icon = "flag",
            label = "Maraton",
            count = marathonCount,
            selected = selectedTab == 1,
            onClick = { onSelect(1) },
            modifier = Modifier.weight(1f),
        )
        LibraryTab(
            icon = "history",
            label = "Geçmiş",
            count = historyCount,
            selected = selectedTab == 2,
            onClick = { onSelect(2) },
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
private fun LibraryTab(
    icon: String,
    label: String,
    count: Int,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        shape = CircleShape,
        color =
            if (selected) MaterialTheme.colorScheme.secondaryContainer
            else MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor =
            if (selected) MaterialTheme.colorScheme.onSecondaryContainer
            else MaterialTheme.colorScheme.onSurfaceVariant,
        modifier =
            modifier
                .pressScale(interaction)
                .clip(CircleShape)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 4.dp, vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SymbolIcon(
                    name = icon,
                    contentDescription = null,
                    filled = selected,
                    size = 18.dp,
                )
                Text(
                    text = count.toString(),
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                )
            }
            Text(
                text = label,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                softWrap = false,
            )
        }
    }
}

@Composable
private fun LibraryPosterCard(
    title: Title,
    marathonMode: Boolean,
    watchRevision: Int,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val progressInfo =
        remember(watchRevision, title.id, title.episodeCount, marathonMode) {
            if (!marathonMode) {
                null
            } else {
                val entries = WatchStore.entries().filter { it.title.id == title.id }
                val completed = entries.count { it.isCompleted }
                val partial =
                    entries
                        .filter { it.hasProgress && !it.isCompleted }
                        .maxByOrNull { it.updatedAt }
                val total = title.episodeCount ?: 0
                val fraction =
                    if (total > 0) {
                        ((completed + (partial?.fraction ?: 0f)).toFloat() / total.toFloat())
                            .coerceIn(0f, 1f)
                    } else {
                        0f
                    }
                Triple(completed, total, fraction)
            }
        }
    Column(
        modifier =
            modifier
                .pressScale(interaction)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                ),
    ) {
        Box {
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
            val removeInteraction = remember { MutableInteractionSource() }
            Box(
                modifier =
                    Modifier.align(Alignment.TopEnd)
                        .padding(8.dp)
                        .size(34.dp)
                        .pressScale(removeInteraction)
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.55f))
                        .clickable(
                            interactionSource = removeInteraction,
                            indication = LocalIndication.current,
                        ) {
                            if (marathonMode) {
                                LibraryStore.removeMarathon(title.id)
                            } else {
                                LibraryStore.removeFavorite(title.id)
                            }
                        }
                        .semantics {
                            contentDescription =
                                if (marathonMode) "Maratondan çıkar"
                                else "Favorilerden çıkar"
                        },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(
                    name = if (marathonMode) "flag" else "favorite",
                    contentDescription = null,
                    filled = true,
                    size = 18.dp,
                    tint = Color.White,
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        Text(
            text = title.name,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        val meta =
            listOfNotNull(title.year?.toString(), title.genres.firstOrNull())
                .joinToString(" • ")
                .ifBlank { title.typeLabel }
        Text(
            text = meta,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (progressInfo != null) {
            val (completed, total, fraction) = progressInfo
            Spacer(Modifier.height(6.dp))
            Box(
                modifier =
                    Modifier.fillMaxWidth()
                        .height(4.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest)
            ) {
                if (fraction > 0f) {
                    Box(
                        modifier =
                            Modifier.fillMaxWidth(fraction)
                                .height(4.dp)
                                .background(MaterialTheme.colorScheme.primary)
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            Text(
                text =
                    if (total > 0) "İzlenen $completed / $total bölüm"
                    else "İzlenen $completed bölüm",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun LibraryEmptyState(
    tab: Int,
    hasQuery: Boolean,
    query: String,
    onExplore: () -> Unit,
) {
    Column(
        modifier =
            Modifier.fillMaxWidth()
                .padding(top = 40.dp, start = 24.dp, end = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        SymbolIcon(
            name = when (tab) {
                0 -> "favorite"
                1 -> "flag"
                else -> "history"
            },
            contentDescription = null,
            size = 40.dp,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text =
                when {
                    hasQuery -> "“$query” kitaplıkta bulunamadı"
                    tab == 0 -> "Henüz favori yok"
                    tab == 1 -> "Maratonunda yapım yok"
                    else -> "Henüz izleme geçmişin yok"
                },
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
        )
        if (!hasQuery) {
            Spacer(Modifier.height(4.dp))
            Button(onClick = onExplore) { Text("Keşfet'e göz at") }
        }
    }
}
