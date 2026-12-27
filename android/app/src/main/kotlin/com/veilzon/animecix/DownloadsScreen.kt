@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package com.veilzon.animecix

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import com.veilzon.animecix.core.DownloadItem
import com.veilzon.animecix.core.DownloadManager
import com.veilzon.animecix.core.DownloadStatus
import com.veilzon.animecix.core.displayTitle
import java.util.Locale

@Composable
internal fun DownloadsContent(
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onPlayLocal: (DownloadItem) -> Unit,
    onExplore: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val revision = DownloadManager.revision
    val allItems = remember(revision) { DownloadManager.items() }
    var searchOpen by remember { mutableStateOf(false) }
    var query by remember { mutableStateOf("") }
    val filtered =
        remember(allItems, query) {
            val q = query.trim()
            if (q.isEmpty()) {
                allItems
            } else {
                allItems.filter { item ->
                    item.title.name.contains(q, ignoreCase = true) ||
                        item.episode.name.contains(q, ignoreCase = true)
                }
            }
        }

    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = 16.dp, bottom = 112.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                TopIdentityRow(
                    modifier = Modifier.padding(horizontal = 20.dp),
                    showBrand = showBrand,
                    title = "İndirmeler",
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
                        placeholder = "İndirilenlerde ara",
                        autoFocus = searchOpen,
                        onClose = {
                            query = ""
                            searchOpen = false
                        },
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(horizontal = 16.dp),
                    )
                }
            }
        }
        if (allItems.isEmpty()) {
            item {
                Column(
                    modifier =
                        Modifier.fillMaxWidth()
                            .padding(top = 40.dp, start = 24.dp, end = 24.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    SymbolIcon(
                        name = "download",
                        contentDescription = null,
                        size = 42.dp,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        text = "Henüz indirme yok",
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.height(2.dp))
                    Button(onClick = onExplore) { Text("Keşfet'e göz at") }
                }
            }
        } else {
            item {
                Text(
                    text = "${filtered.size} indirme",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 20.dp),
                )
            }
            if (filtered.isEmpty()) {
                item {
                    Text(
                        text = "“${query.trim()}” için indirilenlerde sonuç bulunamadı",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(top = 24.dp, start = 24.dp, end = 24.dp),
                    )
                }
            } else {
                filtered.forEach { item ->
                    item(key = item.id) {
                        DownloadCard(
                            item = item,
                            modifier = Modifier.padding(horizontal = 16.dp),
                            onPlay = { onPlayLocal(item) },
                            onPause = { DownloadManager.pause(item.id) },
                            onResume = { DownloadManager.resume(context, item.id) },
                            onRemove = { DownloadManager.remove(context, item.id) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun DownloadCard(
    item: DownloadItem,
    modifier: Modifier = Modifier,
    onPlay: () -> Unit,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onRemove: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val isCompleted = item.status == DownloadStatus.Completed
    val isActive =
        item.status == DownloadStatus.Downloading || item.status == DownloadStatus.Queued
    val animatedFraction by
        animateFloatAsState(
            targetValue = item.fraction.coerceIn(0f, 1f),
            animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec(),
            label = "downloadProgress",
        )
    Surface(
        shape = RoundedCornerShape(22.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(12.dp)) {
            Row(
                modifier =
                    Modifier.fillMaxWidth()
                        .pressScale(interaction)
                        .clip(RoundedCornerShape(16.dp))
                        .clickable(
                            interactionSource = interaction,
                            indication = LocalIndication.current,
                        ) {
                            when (item.status) {
                                DownloadStatus.Completed -> onPlay()
                                DownloadStatus.Downloading,
                                DownloadStatus.Queued -> onPause()
                                DownloadStatus.Paused,
                                DownloadStatus.Failed -> onResume()
                            }
                        }
                        .padding(4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    modifier =
                        Modifier.width(58.dp)
                            .aspectRatio(2f / 3f)
                            .clip(RoundedCornerShape(14.dp))
                            .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                    contentAlignment = Alignment.Center,
                ) {
                    AsyncImage(
                        model = item.title.poster,
                        contentDescription = item.title.name,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                    if (isCompleted) {
                        Box(
                            modifier =
                                Modifier.size(28.dp)
                                    .clip(CircleShape)
                                    .background(
                                        MaterialTheme.colorScheme.primary.copy(alpha = 0.9f)
                                    ),
                            contentAlignment = Alignment.Center,
                        ) {
                            SymbolIcon(
                                name = "play_arrow",
                                contentDescription = null,
                                size = 18.dp,
                                tint = MaterialTheme.colorScheme.onPrimary,
                            )
                        }
                    } else if (isActive) {
                        Box(
                            modifier =
                                Modifier.size(28.dp)
                                    .clip(CircleShape)
                                    .background(
                                        MaterialTheme.colorScheme.surfaceContainerHighest
                                            .copy(alpha = 0.85f)
                                    ),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator(
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }
                }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        text = item.title.name,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val epLine =
                        if (item.title.isMovie) {
                            item.episode.name.ifBlank { "Film" }
                        } else if (item.episode.season > 1) {
                            "S${item.episode.season} B${item.episode.episode} • ${
                                item.episode.displayTitle()
                            }"
                        } else {
                            "${item.episode.episode}. Bölüm • ${item.episode.displayTitle()}"
                        }
                    Text(
                        text = epLine,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(4.dp))
                    val statusText =
                        when (item.status) {
                            DownloadStatus.Completed ->
                                listOfNotNull(
                                        item.quality.takeIf { it.isNotBlank() },
                                        formatBytes(item.totalBytes.let { if (it > 0) it else item.bytes }),
                                    )
                                    .joinToString(" • ")
                            DownloadStatus.Downloading ->
                                "İndiriliyor • %${(item.fraction * 100f).toInt()} • ${
                                    formatBytes(item.bytes)
                                } / ${
                                    if (item.totalBytes > 0) formatBytes(item.totalBytes) else "?"
                                }"
                            DownloadStatus.Queued -> "Sırada…"
                            DownloadStatus.Paused ->
                                if (item.error == DownloadManager.WIFI_WAIT_ERROR) {
                                    "Wi-Fi bekleniyor • %${(item.fraction * 100f).toInt()}"
                                } else {
                                    "Duraklatıldı • %${(item.fraction * 100f).toInt()} • ${
                                        formatBytes(item.bytes)
                                    }"
                                }
                            DownloadStatus.Failed -> "İndirilemedi"
                        }
                    Text(
                        text = statusText,
                        style = MaterialTheme.typography.labelSmall,
                        color =
                            if (item.status == DownloadStatus.Failed) MaterialTheme.colorScheme.error
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Spacer(Modifier.width(6.dp))
                when {
                    isCompleted -> CardActionButton(
                        icon = "delete",
                        description = "İndirmeyi sil",
                        onClick = onRemove,
                    )
                    isActive -> CardActionButton(
                        icon = "pause",
                        description = "İndirmeyi duraklat",
                        onClick = onPause,
                    )
                    else -> CardActionButton(
                        icon = "play_arrow",
                        description = "İndirmeyi sürdür",
                        onClick = onResume,
                    )
                }
                Spacer(Modifier.width(2.dp))
                if (!isCompleted) {
                    CardActionButton(
                        icon = "close",
                        description = "İndirmeyi iptal et",
                        onClick = onRemove,
                    )
                }
            }
            if (!isCompleted) {
                Spacer(Modifier.height(8.dp))
                if (item.status == DownloadStatus.Failed) {
                    Box(
                        modifier =
                            Modifier.fillMaxWidth()
                                .height(5.dp)
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                    ) {
                        if (animatedFraction > 0f) {
                            Box(
                                modifier =
                                    Modifier.fillMaxWidth(animatedFraction)
                                        .height(5.dp)
                                        .clip(CircleShape)
                                        .background(MaterialTheme.colorScheme.error)
                            )
                        }
                    }
                } else {
                    LinearWavyProgressIndicator(
                        progress = { animatedFraction },
                        modifier = Modifier.fillMaxWidth(),
                        color = MaterialTheme.colorScheme.primary,
                        trackColor = MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.4f),
                    )
                }
            }
        }
    }
}

@Composable
private fun CardActionButton(
    icon: String,
    description: String,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Box(
        modifier =
            Modifier.size(38.dp)
                .pressScale(interaction)
                .clip(CircleShape)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        SymbolIcon(
            name = icon,
            contentDescription = null,
            size = 21.dp,
            tint = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

private fun formatBytes(bytes: Long): String {
    if (bytes <= 0L) return "0 B"
    val kb = 1024.0
    return when {
        bytes >= kb * kb * kb ->
            String.format(Locale.US, "%.2f GB", bytes / (kb * kb * kb))
        bytes >= kb * kb ->
            String.format(Locale.US, "%.1f MB", bytes / (kb * kb))
        bytes >= kb -> String.format(Locale.US, "%.0f KB", bytes / kb)
        else -> "$bytes B"
    }
}
