@file:OptIn(
    androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class,
    androidx.compose.material3.ExperimentalMaterial3Api::class,
)

package com.veilzon.animecix

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import com.veilzon.animecix.core.CalendarDay
import com.veilzon.animecix.core.CalendarEntry
import com.veilzon.animecix.core.CatalogRepository
import com.veilzon.animecix.core.Episode
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.Title
import com.veilzon.animecix.core.displayTitle
import java.time.Instant
import java.time.LocalDate
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

private val calendarLocale = Locale.forLanguageTag("tr-TR")

@Composable
internal fun CalendarContent(
    showBrand: Boolean,
    themeMode: AppThemeMode,
    onThemeChange: (AppThemeMode) -> Unit,
    onOpenTitle: (Title) -> Unit,
    modifier: Modifier = Modifier,
) {
    var days by remember { mutableStateOf<List<CalendarDay>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var reloadKey by remember { mutableIntStateOf(0) }
    var query by remember { mutableStateOf("") }
    var selectedDate by remember { mutableStateOf<String?>(null) }
    var onlyLibrary by remember { mutableStateOf(false) }
    val libraryRevision = LibraryStore.revision
    val libraryIds =
        remember(libraryRevision) {
            (
                LibraryStore.favorites().map { it.id } +
                    LibraryStore.marathonItems().map { it.title.id }
                ).toSet()
        }
    val todayIso = remember { LocalDate.now().toString() }

    LaunchedEffect(reloadKey) {
        loading = true
        error = null
        CatalogRepository.calendar(fresh = reloadKey > 0)
            .onSuccess { list ->
                days =
                    list.map { day ->
                            day.copy(
                                entries =
                                    day.entries
                                        .filter { it.episode > 0 }
                                        .distinctBy { Triple(it.title.id, it.season, it.episode) }
                            )
                        }
                        .sortedBy { it.date }
                loading = false
            }
            .onFailure {
                error = "Takvim yüklenemedi"
                loading = false
            }
    }

    val visibleDays =
        remember(days, query, onlyLibrary, libraryIds) {
            val q = calendarFold(query.trim())
            days.mapNotNull { day ->
                val filtered =
                    day.entries.filter { entry ->
                        (!onlyLibrary || entry.title.id in libraryIds) &&
                            (q.isEmpty() || calendarSearchText(entry).contains(q))
                    }
                if (filtered.isEmpty()) null else day.copy(entries = filtered)
            }
        }

    LaunchedEffect(visibleDays, todayIso) {
        if (visibleDays.isEmpty()) {
            selectedDate = null
            return@LaunchedEffect
        }
        if (selectedDate == null || visibleDays.none { it.date == selectedDate }) {
            selectedDate =
                when {
                    visibleDays.any { it.date == todayIso } -> todayIso
                    else -> visibleDays.firstOrNull { it.date > todayIso }?.date ?: visibleDays.first().date
                }
        }
    }
    val activeDay = visibleDays.firstOrNull { it.date == selectedDate } ?: visibleDays.firstOrNull()

    BoxWithConstraints(modifier = modifier.fillMaxSize()) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(top = 16.dp, bottom = 112.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            item {
                TopIdentityRow(
                    modifier = Modifier.padding(horizontal = 20.dp),
                    showBrand = showBrand,
                    title = "Yayın Takvimi",
                    themeMode = themeMode,
                    onThemeChange = onThemeChange,
                )
            }
            item {
                SearchPillField(
                    value = query,
                    onValueChange = { query = it },
                    placeholder = "Takvimde ara…",
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                )
            }
            if (!loading && error == null && days.isNotEmpty()) {
                item {
                    Row(
                        modifier =
                            Modifier.fillMaxWidth().padding(horizontal = 20.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        CalendarFilterChip(
                            label = "Sadece kitaplığım",
                            selected = onlyLibrary,
                            onClick = { onlyLibrary = !onlyLibrary },
                        )
                        Spacer(Modifier.weight(1f))
                        val interaction = remember { MutableInteractionSource() }
                        Text(
                            text = "Yenile",
                            style = MaterialTheme.typography.labelLarge,
                            color = MaterialTheme.colorScheme.primary,
                            modifier =
                                Modifier.pressScale(interaction)
                                    .clip(CircleShape)
                                    .clickable(
                                        interactionSource = interaction,
                                        indication = LocalIndication.current,
                                    ) { reloadKey++ }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                        )
                    }
                }
            }
            when {
                loading ->
                    item {
                        CalendarStateCard(
                            text = "Takvim yükleniyor…",
                            showProgress = true,
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                error != null ->
                    item {
                        CalendarErrorCard(
                            message = error ?: "Takvim yüklenemedi",
                            onRetry = { reloadKey++ },
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                days.isEmpty() ->
                    item {
                        CalendarStateCard(
                            text = "Bu hafta yayınlanan bölüm bulunamadı",
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                visibleDays.isEmpty() ->
                    item {
                        CalendarStateCard(
                            text =
                                when {
                                    query.isNotBlank() -> "Aramanızla eşleşen bölüm yok"
                                    onlyLibrary -> "Kitaplığında yayınlanan bölüm yok"
                                    else -> "Bu hafta yayınlanan bölüm bulunamadı"
                                },
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                else -> {
                    item {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = 16.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            items(visibleDays, key = { it.date }) { day ->
                                CalendarDayChip(
                                    date = day.date,
                                    count = day.entries.size,
                                    selected = day.date == activeDay?.date,
                                    todayIso = todayIso,
                                    onClick = { selectedDate = day.date },
                                )
                            }
                        }
                    }
                    activeDay?.let { day ->
                        item {
                            Row(
                                modifier =
                                    Modifier.fillMaxWidth().padding(horizontal = 20.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = calendarLongDate(day.date),
                                    style = MaterialTheme.typography.titleLarge,
                                    fontWeight = FontWeight.Bold,
                                    modifier =
                                        Modifier.weight(1f).semantics { heading() },
                                )
                                Text(
                                    text = "${day.entries.size} bölüm",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        items(
                            items = day.entries,
                            key = { "${it.title.id}-${it.season}-${it.episode}" },
                        ) { entry ->
                            CalendarEntryCard(entry = entry, onClick = { onOpenTitle(entry.title) })
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CalendarFilterChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        shape = CircleShape,
        color =
            if (selected) MaterialTheme.colorScheme.primaryContainer
            else MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor =
            if (selected) MaterialTheme.colorScheme.onPrimaryContainer
            else MaterialTheme.colorScheme.onSurface,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelLarge,
            modifier =
                Modifier.pressScale(interaction)
                    .clip(CircleShape)
                    .clickable(
                        interactionSource = interaction,
                        indication = LocalIndication.current,
                        onClick = onClick,
                    )
                    .padding(horizontal = 14.dp, vertical = 9.dp),
        )
    }
}

@Composable
private fun CalendarDayChip(
    date: String,
    count: Int,
    selected: Boolean,
    todayIso: String,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val shape = RoundedCornerShape(16.dp)
    Surface(
        shape = shape,
        color =
            if (selected) MaterialTheme.colorScheme.primaryContainer
            else MaterialTheme.colorScheme.surfaceContainerHigh,
        contentColor =
            if (selected) MaterialTheme.colorScheme.onPrimaryContainer
            else MaterialTheme.colorScheme.onSurface,
    ) {
        Column(
            modifier =
                Modifier.pressScale(interaction)
                    .clip(shape)
                    .clickable(
                        interactionSource = interaction,
                        indication = LocalIndication.current,
                        onClick = onClick,
                    )
                    .padding(horizontal = 14.dp, vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = calendarRelativeLabel(date, todayIso),
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
            Text(
                text = calendarShortDate(date),
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
            Text(
                text = "$count bölüm",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun CalendarEntryCard(
    entry: CalendarEntry,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Surface(
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
    ) {
        Row(
            modifier =
                Modifier.fillMaxWidth()
                    .pressScale(interaction)
                    .clip(MaterialTheme.shapes.large)
                    .clickable(
                        interactionSource = interaction,
                        indication = LocalIndication.current,
                        onClick = onClick,
                    )
                    .padding(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AsyncImage(
                model = entry.poster ?: entry.title.poster,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier =
                    Modifier.width(48.dp)
                        .aspectRatio(2f / 3f)
                        .clip(RoundedCornerShape(10.dp))
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
            )
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(
                    text = entry.title.name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = calendarEntryLine(entry),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            calendarAirTime(entry.airDate)?.let { time ->
                Spacer(Modifier.width(10.dp))
                Text(
                    text = time,
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun CalendarStateCard(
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
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (showProgress) {
                LinearWavyProgressIndicator(modifier = Modifier.width(150.dp))
            }
            Text(
                text = text,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Composable
private fun CalendarErrorCard(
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
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = message,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
            val interaction = remember { MutableInteractionSource() }
            Text(
                text = "Tekrar dene",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                modifier =
                    Modifier.pressScale(interaction)
                        .clip(CircleShape)
                        .clickable(
                            interactionSource = interaction,
                            indication = LocalIndication.current,
                            onClick = onRetry,
                        )
                        .padding(horizontal = 12.dp, vertical = 8.dp),
            )
        }
    }
}

private fun calendarEntryLine(entry: CalendarEntry): String {
    val display = Episode(entry.season, entry.episode, entry.name).displayTitle()
    val short =
        if (entry.season > 1) "S${entry.season} B${entry.episode}"
        else "${entry.episode}. Bölüm"
    return if (display == "Bölüm ${entry.episode}") short else "$short • $display"
}

internal fun calendarAirTime(raw: String): String? {
    val value = raw.trim()
    if (value.isEmpty()) return null
    val instant =
        runCatching { Instant.parse(value) }.getOrNull()
            ?: runCatching { OffsetDateTime.parse(value).toInstant() }.getOrNull()
            ?: return null
    return instant
        .atZone(ZoneId.systemDefault())
        .format(DateTimeFormatter.ofPattern("HH:mm", calendarLocale))
}

private fun calendarFold(input: String): String =
    input.replace('İ', 'i')
        .replace('I', 'i')
        .replace('ı', 'i')
        .lowercase(Locale.ROOT)
        .replace('ğ', 'g')
        .replace('ü', 'u')
        .replace('ş', 's')
        .replace('ö', 'o')
        .replace('ç', 'c')

private fun calendarSearchText(entry: CalendarEntry): String =
    calendarFold(
        (
            listOf(
                entry.title.name,
                entry.name,
                "S${entry.season}E${entry.episode}",
                "S${entry.season} B${entry.episode}",
                "${entry.season}. sezon ${entry.episode}. bölüm",
            ) + entry.aliases
            ).joinToString(" ")
    )

private fun calendarDate(date: String): LocalDate? = runCatching { LocalDate.parse(date) }.getOrNull()

private fun calendarShortDate(date: String): String =
    calendarDate(date)?.format(DateTimeFormatter.ofPattern("d MMM", calendarLocale)) ?: date

private fun calendarLongDate(date: String): String =
    calendarDate(date)?.format(DateTimeFormatter.ofPattern("d MMMM EEEE", calendarLocale)) ?: date

private fun calendarRelativeLabel(date: String, todayIso: String): String {
    val day = calendarDate(date) ?: return ""
    val today = calendarDate(todayIso) ?: return day.format(DateTimeFormatter.ofPattern("EEE", calendarLocale))
    return when (day) {
        today -> "Bugün"
        today.plusDays(1) -> "Yarın"
        else -> day.format(DateTimeFormatter.ofPattern("EEE", calendarLocale))
    }
}
