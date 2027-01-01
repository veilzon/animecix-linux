@file:OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)

package com.veilzon.animecix

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.net.Uri
import android.util.Rational
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import coil.compose.AsyncImage
import io.github.yuroyami.libmpvkt.EndFileReason
import io.github.yuroyami.libmpvkt.Mpv
import io.github.yuroyami.libmpvkt.MpvChapter
import io.github.yuroyami.libmpvkt.MpvCommands
import io.github.yuroyami.libmpvkt.MpvEvent
import io.github.yuroyami.libmpvkt.MpvPlaybackState
import io.github.yuroyami.libmpvkt.MpvProperties
import io.github.yuroyami.libmpvkt.MpvTrack
import io.github.yuroyami.libmpvkt.SeekMode
import io.github.yuroyami.libmpvkt.SeekPrecision
import io.github.yuroyami.libmpvkt.TrackSelection
import io.github.yuroyami.libmpvkt.TrackType
import io.github.yuroyami.libmpvkt.getOrNull
import io.github.yuroyami.libmpvkt.compose.MpvSurface
import io.github.yuroyami.libmpvkt.compose.rememberMpv
import io.github.yuroyami.libmpvkt.view.SurfaceType
import com.veilzon.animecix.core.CatalogMirror
import com.veilzon.animecix.core.CatalogRepository
import com.veilzon.animecix.core.CatalogSourceGroup
import com.veilzon.animecix.core.DownloadManager
import com.veilzon.animecix.core.DownloadStatus
import com.veilzon.animecix.core.EpisodeThumbCache
import com.veilzon.animecix.core.Episode
import com.veilzon.animecix.core.PlaybackPresence
import com.veilzon.animecix.core.ResolvedVideo
import com.veilzon.animecix.core.ChapterPoint
import com.veilzon.animecix.core.SettingsStore
import com.veilzon.animecix.core.SkipKind
import com.veilzon.animecix.core.SkipPlan
import com.veilzon.animecix.core.SkipTarget
import com.veilzon.animecix.core.bufferFraction
import com.veilzon.animecix.core.chapterSkipPlan
import com.veilzon.animecix.core.mergeSkipPlans
import com.veilzon.animecix.core.skipTarget
import com.veilzon.animecix.core.Title
import com.veilzon.animecix.core.WatchEntry
import com.veilzon.animecix.core.WatchStore
import com.veilzon.animecix.core.displayTitle
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collect
import kotlin.math.roundToInt

internal data class PlaybackRequest(
    val title: Title,
    val episode: Episode,
    val localFile: String? = null,
    val initialVideo: ResolvedVideo? = null,
    val preferLocal: Boolean = false,
    val ignoreDownload: Boolean = false,
)

/**
 * Açık istekte verilen yerel dosya ya da cihazda tamamlanmış indirme varsa
 * onu döner; indirilen bölüm akışa göre önceliklidir.
 */
private fun localFileForEpisode(
    context: Context,
    request: PlaybackRequest,
    episode: Episode,
): String? {
    val requested =
        episode.season == request.episode.season &&
            episode.episode == request.episode.episode
    if (request.localFile != null && requested) {
        return request.localFile
    }
    if (request.initialVideo != null && requested) {
        return null
    }
    if (request.ignoreDownload) {
        return null
    }
    if (request.preferLocal && requested) {
        return DownloadManager.completedFileFor(
                context,
                request.title.id,
                episode.season,
                episode.episode,
            )
            ?.absolutePath
    }
    return DownloadManager.completedFileFor(
            context,
            request.title.id,
            episode.season,
            episode.episode,
        )
        ?.absolutePath
}

private sealed interface PlayerLoadState {
    data object Loading : PlayerLoadState

    data class Ready(val video: ResolvedVideo) : PlayerLoadState

    data class Failed(val message: String) : PlayerLoadState
}

private data class SeekHint(val text: String, val leftAligned: Boolean, val id: Long)

/**
 * Oturum boyunca yaşayan oynatma katmanı: libmpv çekirdeği burada tutulur.
 * `expanded` true iken modern tam ekran oynatıcı, false iken alttaki mini
 * oynatıcı görünür; ikisi aynı mpv çekirdeğini paylaşır.
 */
@Composable
internal fun PlaybackHost(
    request: PlaybackRequest,
    expanded: Boolean,
    active: Boolean,
    closing: Boolean = false,
    onMinimize: () -> Unit,
    onExpand: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val view = LocalView.current
    val mpv = rememberMpv(MpvRuntime.options(context))
    var currentEpisode by remember { mutableStateOf(request.episode) }
    var episodes by remember { mutableStateOf<List<Episode>>(emptyList()) }
    var sources by remember { mutableStateOf<List<CatalogSourceGroup>>(emptyList()) }
    var selectedEmbed by remember { mutableStateOf<String?>(request.initialVideo?.embed) }
    var episodeResetDone by remember { mutableStateOf(false) }
    var usedInitialVideo by remember { mutableStateOf(false) }
    var preferredQuality by remember {
        mutableStateOf(SettingsStore.getString("preferred_quality", "best").ifBlank { "best" })
    }
    var resumeOverrideMs by remember { mutableStateOf<Long?>(null) }
    var tracks by remember { mutableStateOf<List<MpvTrack>>(emptyList()) }
    var chapters by remember { mutableStateOf<List<MpvChapter>>(emptyList()) }
    var bufferedSeconds by remember { mutableStateOf<Double?>(null) }
    var apiSkipPlan by remember { mutableStateOf<SkipPlan?>(null) }
    var introDone by remember(currentEpisode.season, currentEpisode.episode) {
        mutableStateOf(false)
    }
    var outroDone by remember(currentEpisode.season, currentEpisode.episode) {
        mutableStateOf(false)
    }
    var state by remember {
        mutableStateOf<PlayerLoadState>(
            request.initialVideo?.let { PlayerLoadState.Ready(it) } ?: PlayerLoadState.Loading
        )
    }
    var retryKey by remember { mutableIntStateOf(0) }
    var pendingResumeMs by remember { mutableStateOf(0L) }
    val settingsRevision = SettingsStore.revision
    val autoNextEnabled = remember(settingsRevision) { SettingsStore.getBool("auto_next", true) }
    val autoResumeEnabled = remember(settingsRevision) { SettingsStore.getBool("auto_resume", true) }
    val keepScreenOnEnabled =
        remember(settingsRevision) { SettingsStore.getBool("keep_screen_on", true) }
    var playback by remember {
        mutableStateOf(
            MpvPlaybackState(
                status = MpvPlaybackState.Status.Idle,
                path = null,
                positionSeconds = null,
                durationSeconds = null,
                seeking = false,
                bufferingPercent = null,
                seekable = false,
                speed = 1.0,
            )
        )
    }

    LaunchedEffect(mpv) {
        mpv.playback.collect { playback = it }
    }

    LaunchedEffect(mpv) {
        mpv.observe(MpvProperties.TrackList).collect { tracks = it.orEmpty() }
    }

    LaunchedEffect(mpv) {
        mpv.observe(MpvProperties.ChapterList).collect { chapters = it.orEmpty() }
    }

    LaunchedEffect(mpv) {
        mpv.observe(MpvProperties.DemuxerCacheTime).collect { bufferedSeconds = it }
    }

    LaunchedEffect(request.title.id) {
        if (request.localFile == null) {
            CatalogRepository.episodes(request.title).onSuccess { list ->
                episodes = list.sortedWith(compareBy({ it.season }, { it.episode }))
            }
        }
    }

    LaunchedEffect(currentEpisode.season, currentEpisode.episode) {
        if (episodeResetDone) {
            selectedEmbed = null
        } else {
            episodeResetDone = true
        }
        resumeOverrideMs = null
        if (request.localFile == null) {
            CatalogRepository.sources(request.title, currentEpisode).onSuccess { sources = it }
        }
    }

    LaunchedEffect(currentEpisode.season, currentEpisode.episode) {
        bufferedSeconds = null
        chapters = emptyList()
        apiSkipPlan = null
    }

    val readyVideo = (state as? PlayerLoadState.Ready)?.video
    LaunchedEffect(
        request.title.id,
        currentEpisode.season,
        currentEpisode.episode,
        readyVideo?.embed,
        readyVideo?.url,
        request.localFile,
    ) {
        apiSkipPlan = null
        if (localFileForEpisode(context, request, currentEpisode) != null) {
            val saved =
                DownloadManager.itemForEpisode(
                    request.title.id,
                    currentEpisode.season,
                    currentEpisode.episode,
                )?.skip
            if (saved != null && saved.hasContent) {
                apiSkipPlan = saved
                return@LaunchedEffect
            }
        }
        val video = readyVideo ?: return@LaunchedEffect
        CatalogRepository.skipPlan(request.title, currentEpisode, video.embed)
            .onSuccess { plan ->
                if (plan.hasContent) apiSkipPlan = plan
            }
    }

    val presenceReady = state is PlayerLoadState.Ready
    LaunchedEffect(
        presenceReady,
        playback.status,
        request.title.id,
        currentEpisode.season,
        currentEpisode.episode,
    ) {
        if (presenceReady && playback.status != MpvPlaybackState.Status.Ended) {
            PlaybackPresence.show(request.title, currentEpisode)
        } else {
            PlaybackPresence.clear()
        }
    }
    DisposableEffect(Unit) {
        onDispose { PlaybackPresence.clear() }
    }

    val chapterPlan =
        remember(chapters, playback.durationSeconds) {
            chapterSkipPlan(
                chapters.map { ChapterPoint(it.title.orEmpty(), it.timeSeconds) },
                playback.durationSeconds ?: 0.0,
            )
        }
    val skipPlan = remember(apiSkipPlan, chapterPlan, playback.durationSeconds) {
        mergeSkipPlans(apiSkipPlan, chapterPlan, playback.durationSeconds ?: 0.0)
    }

    LaunchedEffect(
        currentEpisode.season,
        currentEpisode.episode,
        selectedEmbed,
        preferredQuality,
        retryKey,
    ) {
        val localPath = localFileForEpisode(context, request, currentEpisode)
        if (localPath != null) {
            state =
                PlayerLoadState.Ready(
                    ResolvedVideo(
                        url = localPath,
                        embed = null,
                        quality = "Çevrimdışı",
                        referer = null,
                    )
                )
            return@LaunchedEffect
        }
        val initialVideo = request.initialVideo
        val isInitialEpisode =
            currentEpisode.season == request.episode.season &&
                currentEpisode.episode == request.episode.episode
        if (
            initialVideo != null &&
                isInitialEpisode &&
                selectedEmbed == initialVideo.embed &&
                retryKey == 0 &&
                !usedInitialVideo
        ) {
            usedInitialVideo = true
            state = PlayerLoadState.Ready(initialVideo)
            return@LaunchedEffect
        }
        state = PlayerLoadState.Loading
        runCatching { mpv.command(MpvCommands.stop()) }
        val result =
            if (selectedEmbed != null) {
                CatalogRepository.resolveEmbed(selectedEmbed!!, preferredQuality)
            } else {
                CatalogRepository.resolveVideo(request.title, currentEpisode, preferredQuality)
            }
        result
            .onSuccess { state = PlayerLoadState.Ready(it) }
            .onFailure {
                state = PlayerLoadState.Failed("Video açılamadı")
            }
    }

    val ready = state as? PlayerLoadState.Ready
    val savedResumeMs =
        remember(currentEpisode.season, currentEpisode.episode) {
            WatchStore.entryFor(
                    request.title.id,
                    currentEpisode.season,
                    currentEpisode.episode,
                )
                ?.takeIf { !it.isCompleted && it.positionMs > 3_000L }
                ?.positionMs ?: 0L
        }
    val resumeMs = resumeOverrideMs ?: if (autoResumeEnabled) savedResumeMs else 0L

    // Kaynak hazır olunca mpv'ye yükle; kaldığın yer varsa dosya açılınca oraya sıçra.
    LaunchedEffect(mpv, ready?.video?.url, ready?.video?.referer) {
        val video = ready?.video ?: return@LaunchedEffect
        val headers =
            video.referer
                ?.takeIf { it.isNotBlank() }
                ?.let { listOf("Referer: $it") }
                .orEmpty()
        mpv[MpvProperties.HttpHeaderFields] = headers
        pendingResumeMs = resumeMs
        mpv.command(MpvCommands.loadFile(video.url))
    }

    LaunchedEffect(mpv) {
        mpv.events.collect { event ->
            when (event) {
                is MpvEvent.FileLoaded -> {
                    val resume = pendingResumeMs
                    if (resume > 0L) {
                        pendingResumeMs = 0L
                        mpv.command(
                            MpvCommands.seek(
                                resume / 1000.0,
                                SeekMode.Absolute,
                                SeekPrecision.Exact,
                            )
                        )
                    }
                    resumeOverrideMs = null
                    mpv[MpvProperties.Pause] = false
                }
                is MpvEvent.EndFile -> {
                    if (event.reason == EndFileReason.Error) {
                        state = PlayerLoadState.Failed("Video oynatılamadı")
                    }
                }
                else -> Unit
            }
        }
    }

    // Kapak fotoğrafı olmayan bölümlerde oynatılan kareden kapak oluştur.
    var coverAttempted by remember(
        request.title.id,
        currentEpisode.season,
        currentEpisode.episode,
    ) {
        mutableStateOf(
            EpisodeThumbCache.cachedFile(
                context,
                request.title.id,
                currentEpisode.season,
                currentEpisode.episode,
            ) != null
        )
    }
    LaunchedEffect(
        playback.status,
        playback.positionSeconds,
        playback.durationSeconds,
        currentEpisode,
        request.title.id,
    ) {
        if (
            !coverAttempted &&
                currentEpisode.thumbnail.isNullOrBlank() &&
                playback.positionSeconds != null
        ) {
            val pos = playback.positionSeconds ?: 0.0
            val dur = playback.durationSeconds ?: 0.0
            val threshold =
                if (dur > 0.0) minOf(8.0, maxOf(1.0, dur * 0.5)) else 8.0
            val ready =
                playback.status == MpvPlaybackState.Status.Playing ||
                    playback.status == MpvPlaybackState.Status.Paused
            if (ready && pos >= threshold) {
                coverAttempted = true
                EpisodeThumbCache.captureFromPlayer(
                    mpv,
                    context,
                    request.title.id,
                    currentEpisode.season,
                    currentEpisode.episode,
                )
                if (!coverAttempted) {
                    // başarısızsa başka bir karede yeniden denenebilir
                }
            }
        }
    }

    // Kaldığın yeri düzenli olarak kaydet; duraklatınca/küçültünce/kapanınca
    // anında yaz ve ekranları tazele.
    LaunchedEffect(mpv, currentEpisode, expanded) {
        while (true) {
            val snapshot = mpv.playback.value
            val posMs = ((snapshot.positionSeconds ?: 0.0) * 1000.0).toLong()
            val durMs = ((snapshot.durationSeconds ?: 0.0) * 1000.0).toLong()
            val ended = snapshot.status == MpvPlaybackState.Status.Ended
            bufferedSeconds =
                mpv[MpvProperties.DemuxerCacheTime].getOrNull() ?: bufferedSeconds
            if (durMs > 0L && posMs > 0L) {
                val effectivePos = if (ended) durMs else posMs
                WatchStore.saveProgress(
                    request.title,
                    currentEpisode,
                    effectivePos,
                    durMs,
                    notify = true,
                )
                PlaybackPresence.show(request.title, currentEpisode, effectivePos, durMs)
            }
            delay(1000)
        }
    }
    DisposableEffect(mpv, currentEpisode) {
        onDispose {
            runCatching {
                val snapshot = mpv.playback.value
                val posMs = ((snapshot.positionSeconds ?: 0.0) * 1000.0).toLong()
                val durMs = ((snapshot.durationSeconds ?: 0.0) * 1000.0).toLong()
                if (durMs > 0L && posMs > 0L) {
                    WatchStore.saveProgress(
                        request.title,
                        currentEpisode,
                        if (snapshot.status == MpvPlaybackState.Status.Ended) durMs else posMs,
                        durMs,
                        notify = true,
                    )
                }
            }
        }
    }

    LaunchedEffect(active) {
        if (!active) {
            runCatching { mpv[MpvProperties.Pause] = true }
        }
    }

    // Bölüm bitince sıradaki bölüme otomatik geç.
    val episodeIndex =
        episodes.indexOfFirst {
            it.season == currentEpisode.season && it.episode == currentEpisode.episode
        }
    val nextEpisode = episodes.getOrNull(episodeIndex + 1)
    val currentPositionMs: () -> Long = {
        ((playback.positionSeconds ?: 0.0) * 1000.0).toLong().coerceAtLeast(0L)
    }
    val selectEmbed: (String?) -> Unit = { embed ->
        val pos = currentPositionMs()
        if (pos > 3_000L) resumeOverrideMs = pos
        selectedEmbed = embed
    }
    val selectQuality: (String) -> Unit = { quality ->
        if (quality != preferredQuality) {
            val pos = currentPositionMs()
            if (pos > 3_000L) resumeOverrideMs = pos
            preferredQuality = quality
        }
    }
    LaunchedEffect(playback.status, nextEpisode, currentEpisode, autoNextEnabled) {
        if (playback.status == MpvPlaybackState.Status.Ended) {
            val durMs = ((playback.durationSeconds ?: 0.0) * 1000.0).toLong()
            if (durMs > 0L) {
                WatchStore.saveProgress(
                    request.title,
                    currentEpisode,
                    durMs,
                    durMs,
                    notify = true,
                )
            }
            if (autoNextEnabled && nextEpisode != null) {
                currentEpisode = nextEpisode
            }
        }
    }

    // Tam ekranda sistem çubuklarını gizle, ekranı açık tut; yönlendirmeyi
    // yalnızca telefonlarda zorla (tablet/DeX kendi yöneliminde kalır).
    val isPhone = LocalConfiguration.current.smallestScreenWidthDp < 600
    val activity = view.context as? Activity
    val previousOrientation =
        remember {
            activity?.requestedOrientation ?: ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
    val initialKeepScreenOn = remember { view.keepScreenOn }
    DisposableEffect(expanded, isPhone, keepScreenOnEnabled) {
        val window = activity?.window
        val controller = window?.let { WindowCompat.getInsetsController(it, view) }
        if (expanded) {
            view.keepScreenOn = keepScreenOnEnabled
            if (isPhone) {
                activity?.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            }
            controller?.systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller?.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            view.keepScreenOn = initialKeepScreenOn
            if (isPhone) {
                // Mini oynatıcıya düşünce telefonda dikey moda dön.
                activity?.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            } else {
                activity?.requestedOrientation = previousOrientation
            }
            controller?.show(WindowInsetsCompat.Type.systemBars())
        }
        onDispose {
            view.keepScreenOn = initialKeepScreenOn
            controller?.show(WindowInsetsCompat.Type.systemBars())
        }
    }
    DisposableEffect(Unit) {
        onDispose { activity?.requestedOrientation = previousOrientation }
    }

    BoxWithConstraints(modifier.fillMaxSize()) {
        val wideLandscape = maxWidth >= 720.dp && maxWidth > maxHeight * 1.15f
        var sidePanelOpen by remember { mutableStateOf(false) }
        val readyState = state as? PlayerLoadState.Ready
        val miniVisible = !expanded && !closing
        val miniTransition by
            animateFloatAsState(
                targetValue = if (miniVisible) 1f else 0f,
                animationSpec =
                    tween(
                        durationMillis = if (miniVisible) 320 else 220,
                        easing = FastOutSlowInEasing,
                    ),
                label = "miniPlayerTransition",
            )
        val miniSlidePx = with(LocalDensity.current) { 140.dp.toPx() }
        fun Modifier.miniCardMotion(): Modifier =
            this.graphicsLayer {
                alpha = miniTransition
                translationY = (1f - miniTransition) * miniSlidePx
                val s = 0.86f + 0.14f * miniTransition
                scaleX = s
                scaleY = s
                transformOrigin = TransformOrigin(0.5f, 1f)
            }

        // Katman 1: tam ekranda siyah zemin (mini modda zemin şeffaf kalır).
        if (expanded) {
            Box(
                modifier =
                    Modifier.fillMaxSize()
                        .background(Color.Black)
            )
        }

        // Katman 2: mini oynatıcı kartı arka planı.
        if (!expanded) {
            MiniPlayerBackground(modifier = Modifier.align(Alignment.BottomCenter).miniCardMotion())
        }

        // Mini oynatıcıdaki video penceresinin konumu (kart yüksekliği 92dp).
        val miniVideoModifier =
            Modifier.align(Alignment.BottomStart)
                .navigationBarsPadding()
                .padding(start = 22.dp, bottom = 102.dp)
                .width(118.dp)
                .height(66.dp)

        // Katman 3: tek ve kalıcı mpv yüzeyi. TextureView tabanlı yüzey
        // sayesinde kartla birlikte yumuşakça taşınır, ölçeklenir ve yuvarlatılır.
        if (readyState != null) {
            val videoModifier =
                if (expanded) {
                    val panelWidth = if (wideLandscape && sidePanelOpen) 320.dp else 0.dp
                    Modifier.align(Alignment.TopStart)
                        .fillMaxHeight()
                        .width((maxWidth - panelWidth).coerceAtLeast(1.dp))
                } else {
                    miniVideoModifier.miniCardMotion().clip(RoundedCornerShape(12.dp))
                }
            MpvSurface(
                mpv = mpv,
                modifier = videoModifier,
                surfaceType = SurfaceType.Texture,
            )
        }

        // Katman 4: tam ekran kontroller / yükleme / hata.
        AnimatedVisibility(
            visible = expanded && !closing,
            enter =
                fadeIn(animationSpec = tween(200)) +
                    scaleIn(
                        initialScale = 0.97f,
                        animationSpec = tween(220, easing = FastOutSlowInEasing),
                    ) +
                    slideInVertically(
                        animationSpec = tween(220, easing = FastOutSlowInEasing)
                    ) { height -> height / 16 },
            exit =
                fadeOut(animationSpec = tween(200)) +
                    scaleOut(
                        targetScale = 0.94f,
                        animationSpec = tween(200, easing = FastOutSlowInEasing),
                    ) +
                    slideOutVertically(
                        animationSpec = tween(200, easing = FastOutSlowInEasing)
                    ) { height -> height / 16 },
            modifier = Modifier.fillMaxSize(),
        ) {
            when (val current = state) {
                PlayerLoadState.Loading ->
                    PlayerLoadingScreen(
                        title = request.title,
                        episode = currentEpisode,
                        resumeFromMs = resumeMs,
                        onMinimize = onMinimize,
                        onClose = onClose,
                    )
                is PlayerLoadState.Failed ->
                    PlayerErrorScreen(
                        onRetry = { retryKey++ },
                        onMinimize = onMinimize,
                        onClose = onClose,
                    )
                is PlayerLoadState.Ready ->
                    FullPlayer(
                        title = request.title,
                        episode = currentEpisode,
                        video = current.video,
                        player = mpv,
                        playback = playback,
                        episodes = episodes,
                        nextEpisode = nextEpisode,
                        sources = sources,
                        selectedEmbed = selectedEmbed,
                        sidePanelOpen = sidePanelOpen,
                        onSidePanelOpenChange = { sidePanelOpen = it },
                        tracks = tracks,
                        preferredQuality = preferredQuality,
                        onSelectQuality = selectQuality,
                        onSelectEmbed = selectEmbed,
                        onSelectEpisode = { currentEpisode = it },
                        bufferedSeconds = bufferedSeconds,
                        skipPlan = skipPlan,
                        introDone = introDone,
                        outroDone = outroDone,
                        onSkipDone = { kind ->
                            when (kind) {
                                SkipKind.Intro -> introDone = true
                                SkipKind.Outro -> outroDone = true
                            }
                        },
                        onMinimize = onMinimize,
                        onClose = onClose,
                    )
            }
        }

        // Katman 5: mini oynatıcı ön plan içeriği; kartla aynı hareketi paylaşır.
        if (!expanded) {
            Box(
                modifier =
                    Modifier.align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .miniCardMotion()
            ) {
                MiniPlayerForeground(
                    title = request.title,
                    episode = currentEpisode,
                    player = mpv,
                    playback = playback,
                    bufferedSeconds = bufferedSeconds,
                    loading = state is PlayerLoadState.Loading,
                    failed = state is PlayerLoadState.Failed,
                    quality = readyState?.video?.quality.orEmpty(),
                    onExpand = onExpand,
                    onClose = onClose,
                )
            }
        }
    }
}
private fun episodeLine(title: Title, episode: Episode): String =
    if (title.isMovie) {
        title.name
    } else if (episode.season > 1) {
        "${title.name} • S${episode.season} B${episode.episode}"
    } else {
        "${title.name} • ${episode.episode}. Bölüm"
    }

private fun episodeShort(episode: Episode): String =
    if (episode.season > 1) {
        "S${episode.season} B${episode.episode}"
    } else {
        "${episode.episode}. Bölüm"
    }

@Composable
private fun PlayerLoadingScreen(
    title: Title,
    episode: Episode,
    resumeFromMs: Long,
    onMinimize: () -> Unit,
    onClose: () -> Unit,
) {
    Box(
        modifier =
            Modifier.fillMaxSize()
                .background(Color.Black)
    ) {
        Row(
            modifier =
                Modifier.fillMaxWidth()
                    .windowInsetsPadding(WindowInsets.displayCutout)
                    .statusBarsPadding()
                    .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassButton(
                icon = "keyboard_arrow_down",
                description = "Küçült",
                onClick = onMinimize,
            )
            Spacer(Modifier.width(6.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = title.name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = Color.White,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = episodeShort(episode),
                    style = MaterialTheme.typography.bodySmall,
                    color = Color.White.copy(alpha = 0.7f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            GlassButton(
                icon = "close",
                description = "Oynatıcıyı kapat",
                onClick = onClose,
            )
        }
        Column(
            modifier = Modifier.align(Alignment.Center),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            LinearWavyProgressIndicator(modifier = Modifier.width(200.dp))
            Text(
                text = "Bölüm hazırlanıyor…",
                style = MaterialTheme.typography.titleMedium,
                color = Color.White,
            )
            Text(
                text =
                    if (resumeFromMs > 0L) {
                        "Kaldığın yerden devam ediyor… (${formatTime(resumeFromMs)})"
                    } else {
                        episodeLine(title, episode)
                    },
                style = MaterialTheme.typography.bodyMedium,
                color = Color.White.copy(alpha = 0.7f),
                textAlign = TextAlign.Center,
                modifier = Modifier.padding(horizontal = 24.dp),
            )
        }
    }
}

@Composable
private fun PlayerErrorScreen(
    onRetry: () -> Unit,
    onMinimize: () -> Unit,
    onClose: () -> Unit,
) {
    Box(
        modifier =
            Modifier.fillMaxSize()
                .background(Color.Black)
    ) {
        Row(
            modifier =
                Modifier.fillMaxWidth()
                    .windowInsetsPadding(WindowInsets.displayCutout)
                    .statusBarsPadding()
                    .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            GlassButton(
                icon = "keyboard_arrow_down",
                description = "Küçült",
                onClick = onMinimize,
            )
            Spacer(Modifier.weight(1f))
            GlassButton(
                icon = "close",
                description = "Oynatıcıyı kapat",
                onClick = onClose,
            )
        }
        Column(
            modifier =
                Modifier.align(Alignment.Center)
                    .padding(horizontal = 28.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            SymbolIcon(
                name = "error",
                contentDescription = null,
                size = 42.dp,
                tint = Color.White.copy(alpha = 0.85f),
            )
            Text(
                text = "Oynatılamadı",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.ExtraBold,
                color = Color.White,
            )
            Spacer(Modifier.height(4.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(onClick = onRetry) { Text("Tekrar dene") }
                Button(onClick = onClose) { Text("Kapat") }
            }
        }
    }
}

@Composable
private fun FullPlayer(
    title: Title,
    episode: Episode,
    video: ResolvedVideo,
    player: Mpv,
    playback: MpvPlaybackState,
    episodes: List<Episode>,
    nextEpisode: Episode?,
    sources: List<CatalogSourceGroup>,
    selectedEmbed: String?,
    sidePanelOpen: Boolean,
    onSidePanelOpenChange: (Boolean) -> Unit,
    tracks: List<MpvTrack>,
    preferredQuality: String,
    onSelectQuality: (String) -> Unit,
    onSelectEmbed: (String?) -> Unit,
    onSelectEpisode: (Episode) -> Unit,
    bufferedSeconds: Double?,
    skipPlan: SkipPlan?,
    introDone: Boolean,
    outroDone: Boolean,
    onSkipDone: (SkipKind) -> Unit,
    onMinimize: () -> Unit,
    onClose: () -> Unit,
) {
    var showEpisodesSheet by remember { mutableStateOf(false) }
    var showSourcesSheet by remember { mutableStateOf(false) }
    var showQualitySheet by remember { mutableStateOf(false) }
    var showTracksSheet by remember { mutableStateOf(false) }
    var subtitleSize by remember {
        mutableFloatStateOf(
            SettingsStore.getFloat("subtitle_size", 55f).coerceIn(25f, 90f)
        )
    }
    LaunchedEffect(player) {
        runCatching { player[MpvProperties.SubFontSize] = subtitleSize.toDouble() }
    }
    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val wideLandscape = maxWidth >= 720.dp && maxWidth > maxHeight * 1.15f
        val toggleEpisodes: () -> Unit = {
            if (wideLandscape) {
                onSidePanelOpenChange(!sidePanelOpen)
            } else {
                showEpisodesSheet = true
            }
        }
        if (wideLandscape) {
            Row(Modifier.fillMaxSize()) {
                PlayerViewport(
                    title = title,
                    episode = episode,
                    video = video,
                    player = player,
                    playback = playback,
                    nextEpisode = nextEpisode,
                    bufferedSeconds = bufferedSeconds,
                    skipPlan = skipPlan,
                    introDone = introDone,
                    outroDone = outroDone,
                    onSkipDone = onSkipDone,
                    onSelectEpisode = onSelectEpisode,
                    onOpenEpisodes = toggleEpisodes,
                    onOpenSources = { showSourcesSheet = true },
                    onOpenQuality = { showQualitySheet = true },
                    onOpenTracks = { showTracksSheet = true },
                    showEpisodesButton = true,
                    onMinimize = onMinimize,
                    onClose = onClose,
                    modifier =
                        Modifier.weight(1f)
                            .fillMaxHeight(),
                )
                AnimatedVisibility(
                    visible = sidePanelOpen,
                    enter =
                        slideInHorizontally(
                            animationSpec = tween(280, easing = FastOutSlowInEasing)
                        ) { width -> width } +
                            fadeIn(animationSpec = tween(180)),
                    exit =
                        slideOutHorizontally(
                            animationSpec = tween(220, easing = FastOutSlowInEasing)
                        ) { width -> width } +
                            fadeOut(animationSpec = tween(140)),
                ) {
                    PlayerSidePanel(
                        title = title,
                        episode = episode,
                        episodes = episodes,
                        onSelectEpisode = onSelectEpisode,
                        onOpenSources = { showSourcesSheet = true },
                        onCollapse = { onSidePanelOpenChange(false) },
                        modifier =
                            Modifier.width(320.dp)
                                .fillMaxHeight(),
                    )
                }
            }
        } else {
            PlayerViewport(
                title = title,
                episode = episode,
                video = video,
                player = player,
                playback = playback,
                nextEpisode = nextEpisode,
                bufferedSeconds = bufferedSeconds,
                skipPlan = skipPlan,
                introDone = introDone,
                outroDone = outroDone,
                onSkipDone = onSkipDone,
                onSelectEpisode = onSelectEpisode,
                onOpenEpisodes = toggleEpisodes,
                onOpenSources = { showSourcesSheet = true },
                onOpenQuality = { showQualitySheet = true },
                onOpenTracks = { showTracksSheet = true },
                showEpisodesButton = true,
                onMinimize = onMinimize,
                onClose = onClose,
                modifier = Modifier.fillMaxSize(),
            )
        }
        if (showEpisodesSheet) {
            ModalBottomSheet(
                onDismissRequest = { showEpisodesSheet = false },
                containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
            ) {
                EpisodesSheetContent(
                    title = title,
                    episode = episode,
                    episodes = episodes,
                    onSelectEpisode = {
                        onSelectEpisode(it)
                        showEpisodesSheet = false
                    },
                )
            }
        }
        if (showSourcesSheet) {
            ModalBottomSheet(
                onDismissRequest = { showSourcesSheet = false },
                containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
            ) {
                SourcesSheetContent(
                    sources = sources,
                    selectedEmbed = selectedEmbed,
                    onSelect = { embed ->
                        onSelectEmbed(embed)
                        showSourcesSheet = false
                    },
                )
            }
        }
        if (showQualitySheet) {
            ModalBottomSheet(
                onDismissRequest = { showQualitySheet = false },
                containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
            ) {
                QualitySheetContent(
                    video = video,
                    preferredQuality = preferredQuality,
                    onSelect = { quality ->
                        onSelectQuality(quality)
                        showQualitySheet = false
                    },
                )
            }
        }
        if (showTracksSheet) {
            ModalBottomSheet(
                onDismissRequest = { showTracksSheet = false },
                containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
            ) {
                TracksSheetContent(
                    tracks = tracks,
                    subtitleSize = subtitleSize,
                    onSubtitleSizeChange = { newSize ->
                        subtitleSize = newSize
                        SettingsStore.update("subtitle_size", newSize)
                        player[MpvProperties.SubFontSize] = newSize.toDouble()
                    },
                    onSelectAudio = { id ->
                        player[MpvProperties.Aid] = TrackSelection.Id(id)
                    },
                    onSelectSubtitle = { id ->
                        player[MpvProperties.Sid] = TrackSelection.Id(id)
                    },
                    onSubtitlesAuto = {
                        player[MpvProperties.Sid] = TrackSelection.Auto
                    },
                    onSubtitlesOff = {
                        player[MpvProperties.Sid] = TrackSelection.No
                    },
                )
            }
        }
    }
}

@Composable
private fun PlayerViewport(
    title: Title,
    episode: Episode,
    video: ResolvedVideo,
    player: Mpv,
    playback: MpvPlaybackState,
    nextEpisode: Episode?,
    bufferedSeconds: Double?,
    skipPlan: SkipPlan?,
    introDone: Boolean,
    outroDone: Boolean,
    onSkipDone: (SkipKind) -> Unit,
    onSelectEpisode: (Episode) -> Unit,
    onOpenEpisodes: () -> Unit,
    onOpenSources: () -> Unit,
    onOpenQuality: () -> Unit,
    onOpenTracks: () -> Unit,
    showEpisodesButton: Boolean,
    onMinimize: () -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val activity = context as? Activity
    var controlsVisible by remember { mutableStateOf(true) }
    var locked by remember { mutableStateOf(false) }
    var scrubbing by remember { mutableStateOf(false) }
    val settingsRevision = SettingsStore.revision
    val doubleTapSeekEnabled =
        remember(settingsRevision) { SettingsStore.getBool("double_tap_seek", true) }
    val verticalGesturesEnabled =
        remember(settingsRevision) {
            SettingsStore.getBool("brightness_volume_gestures", true)
        }
    var scrubValue by remember { mutableStateOf(0f) }
    var speedIndex by remember { mutableIntStateOf(0) }
    var seekHint by remember { mutableStateOf<SeekHint?>(null) }
    var gestureHint by remember { mutableStateOf<String?>(null) }
    var brightness by remember {
        mutableFloatStateOf(
            activity?.window?.attributes?.screenBrightness?.takeIf { it in 0f..1f } ?: 0.5f
        )
    }
    val originalBrightness = remember {
        activity?.window?.attributes?.screenBrightness ?: -1f
    }
    val downloadRevision = DownloadManager.revision
    val downloadItem =
        remember(downloadRevision, title.id, episode.season, episode.episode) {
            DownloadManager.itemForEpisode(title.id, episode.season, episode.episode)
        }
    val speeds = remember { listOf(1f, 1.25f, 1.5f, 2f, 0.75f) }

    DisposableEffect(Unit) {
        onDispose {
            activity?.window?.let { w ->
                runCatching {
                    val lp = w.attributes
                    lp.screenBrightness = originalBrightness
                    w.attributes = lp
                }
            }
        }
    }

    val positionMs =
        ((playback.positionSeconds ?: 0.0) * 1000.0).toLong().coerceAtLeast(0L)
    val durationMs =
        ((playback.durationSeconds ?: 0.0) * 1000.0).toLong().coerceAtLeast(0L)
    val isPlaying =
        playback.status == MpvPlaybackState.Status.Playing ||
            playback.status == MpvPlaybackState.Status.Buffering
    val isBuffering =
        playback.status == MpvPlaybackState.Status.Buffering ||
            playback.status == MpvPlaybackState.Status.Loading
    val isEnded = playback.status == MpvPlaybackState.Status.Ended
    val positionSeconds = playback.positionSeconds ?: 0.0
    val durationSeconds = playback.durationSeconds ?: 0.0
    val activeSkip = skipTarget(skipPlan, positionSeconds, introDone, outroDone)
    LaunchedEffect(activeSkip != null) {
        if (activeSkip != null) controlsVisible = true
    }
    val activeSong =
        when (activeSkip?.kind) {
            SkipKind.Intro -> skipPlan?.openingSong
            SkipKind.Outro -> skipPlan?.endingSong
            null -> null
        }
    val openSong: (String) -> Unit = { url ->
        runCatching {
            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        }.onFailure { gestureHint = "Bağlantı açılamadı" }
    }
    val performSkip: (SkipTarget) -> Unit = { target ->
        player.command(
            MpvCommands.seek(
                target.targetSeconds,
                SeekMode.Absolute,
                SeekPrecision.Exact,
            )
        )
        onSkipDone(target.kind)
        gestureHint = if (target.kind == SkipKind.Intro) "İntro atlandı" else "Outro atlandı"
    }

    LaunchedEffect(positionMs, durationMs, scrubbing) {
        if (!scrubbing) {
            scrubValue =
                if (durationMs > 0L) {
                    positionMs.coerceIn(0L, durationMs).toFloat()
                } else {
                    0f
                }
        }
    }

    LaunchedEffect(controlsVisible, isPlaying, scrubbing, locked, activeSkip != null) {
        if (!locked && controlsVisible && isPlaying && !scrubbing && activeSkip == null) {
            delay(3200)
            controlsVisible = false
        }
    }

    LaunchedEffect(seekHint) {
        if (seekHint != null) {
            delay(650)
            seekHint = null
        }
    }

    LaunchedEffect(gestureHint) {
        if (gestureHint != null) {
            delay(900)
            gestureHint = null
        }
    }

    val seekBy: (Long) -> Unit = { deltaMs ->
        // Göreli (relative) sıçrama: bayat konum/süre hesabına bağlı kalmaz.
        player.command(
            MpvCommands.seek(
                deltaMs / 1000.0,
                SeekMode.Relative,
                SeekPrecision.Exact,
            )
        )
        seekHint =
            SeekHint(
                text = if (deltaMs > 0) "+10 sn" else "-10 sn",
                leftAligned = deltaMs < 0,
                id = System.nanoTime(),
            )
    }
    val latestSeekBy = rememberUpdatedState(seekBy)

    val togglePlay: () -> Unit = {
        if (isEnded) {
            player.command(
                MpvCommands.seek(0.0, SeekMode.Absolute, SeekPrecision.Exact)
            )
            player[MpvProperties.Pause] = false
        } else if (isPlaying) {
            if (durationMs > 0L && positionMs > 0L) {
                WatchStore.saveProgress(
                    title,
                    episode,
                    positionMs,
                    durationMs,
                    notify = true,
                )
            }
            player[MpvProperties.Pause] = true
        } else {
            player[MpvProperties.Pause] = false
        }
        controlsVisible = true
    }

    Box(modifier = modifier) {
        // Dokunma + dikey kaydırma: tek dokunuş kontrolleri açar/kapatır,
        // çift dokunuş ±10 sn; sol yarı parlaklık, sağ yarı ses.
        Box(
            modifier =
                Modifier.fillMaxSize()
                    .pointerInput(player, locked, doubleTapSeekEnabled) {
                        if (!locked) {
                            detectTapGestures(
                                onTap = { controlsVisible = !controlsVisible },
                                onDoubleTap =
                                    if (doubleTapSeekEnabled) {
                                        { offset ->
                                            latestSeekBy.value(
                                                if (offset.x < size.width / 2f) -10_000L
                                                else 10_000L
                                            )
                                        }
                                    } else {
                                        null
                                    },
                            )
                        } else {
                            detectTapGestures(onTap = {})
                        }
                    }
                    .pointerInput(player, locked, verticalGesturesEnabled) {
                        if (!locked && verticalGesturesEnabled) {
                            var onLeft = false
                            detectVerticalDragGestures(
                                onDragStart = { offset -> onLeft = offset.x < size.width / 2f },
                                onVerticalDrag = { change, dragAmount ->
                                    change.consume()
                                    val h = size.height.coerceAtLeast(1).toFloat()
                                    if (onLeft) {
                                        val next =
                                            (brightness - dragAmount / h).coerceIn(0.02f, 1f)
                                        brightness = next
                                        activity?.window?.let { w ->
                                            runCatching {
                                                val lp = w.attributes
                                                lp.screenBrightness = next
                                                w.attributes = lp
                                            }
                                        }
                                        gestureHint = "Parlaklık: %${(next * 100f).roundToInt()}"
                                    } else {
                                        val cur =
                                            player[MpvProperties.Volume].getOrNull() ?: 100.0
                                        val next =
                                            (cur - dragAmount.toDouble() / h * 100.0)
                                                .coerceIn(0.0, 100.0)
                                        player[MpvProperties.Volume] = next
                                        gestureHint = "Ses: %${next.roundToInt()}"
                                    }
                                },
                            )
                        }
                    }
        )

        if (isBuffering && !isEnded) {
            Box(
                modifier =
                    Modifier.align(Alignment.Center)
                        .size(58.dp)
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.45f)),
                contentAlignment = Alignment.Center,
            ) {
                CircularProgressIndicator(
                    color = Color.White,
                    strokeWidth = 3.dp,
                    modifier = Modifier.size(32.dp),
                )
            }
        }

        seekHint?.let { hint ->
            AnimatedVisibility(
                visible = true,
                enter = fadeIn(tween(80)) + scaleIn(tween(120), initialScale = 0.85f),
                exit = fadeOut(tween(160)),
                modifier =
                    Modifier.align(Alignment.Center)
                        .fillMaxWidth()
                        .padding(horizontal = 18.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement =
                        if (hint.leftAligned) Arrangement.Start else Arrangement.End,
                ) {
                    Surface(
                        shape = CircleShape,
                        color = Color.Black.copy(alpha = 0.6f),
                        contentColor = Color.White,
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            SymbolIcon(
                                name = if (hint.leftAligned) "replay_10" else "forward_10",
                                contentDescription = null,
                                size = 20.dp,
                                tint = Color.White,
                            )
                            Text(hint.text, style = MaterialTheme.typography.labelLarge)
                        }
                    }
                }
            }
        }

        gestureHint?.let { text ->
            Box(
                modifier =
                    Modifier.align(Alignment.Center)
                        .clip(CircleShape)
                        .background(Color.Black.copy(alpha = 0.62f))
                        .padding(horizontal = 16.dp, vertical = 10.dp),
            ) {
                Text(
                    text = text,
                    style = MaterialTheme.typography.labelLarge,
                    color = Color.White,
                )
            }
        }

        // İntro/outro atla düğmesi ve şarkı kartı; alt kontrol paneliyle birlikte
        // aşağı kayıp gizlenir.
        AnimatedVisibility(
            visible = controlsVisible && !locked && activeSkip != null,
            enter =
                slideInVertically(
                    animationSpec = tween(220, easing = FastOutSlowInEasing)
                ) { height -> height } +
                    fadeIn(tween(180)),
            exit =
                slideOutVertically(
                    animationSpec = tween(180, easing = FastOutSlowInEasing)
                ) { height -> height } +
                    fadeOut(tween(140)),
            modifier =
                Modifier.align(Alignment.BottomEnd)
                    .navigationBarsPadding()
                    .padding(end = 16.dp, bottom = 142.dp),
        ) {
            val interaction = remember { MutableInteractionSource() }
            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.primary,
                contentColor = MaterialTheme.colorScheme.onPrimary,
                modifier =
                    Modifier.pressScale(interaction)
                        .clip(CircleShape)
                        .clickable(
                            interactionSource = interaction,
                            indication = LocalIndication.current,
                        ) {
                            activeSkip?.let(performSkip)
                        },
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    SymbolIcon(
                        name = "skip_next",
                        contentDescription = null,
                        size = 20.dp,
                        tint = MaterialTheme.colorScheme.onPrimary,
                    )
                    Text(
                        text =
                            if (activeSkip?.kind == SkipKind.Intro) "İntroyu Atla"
                            else "Outro'yu Atla",
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        }

        AnimatedVisibility(
            visible = controlsVisible && !locked && activeSkip != null && activeSong != null,
            enter =
                slideInVertically(
                    animationSpec = tween(220, easing = FastOutSlowInEasing)
                ) { height -> height } +
                    fadeIn(tween(180)),
            exit =
                slideOutVertically(
                    animationSpec = tween(180, easing = FastOutSlowInEasing)
                ) { height -> height } +
                    fadeOut(tween(140)),
            modifier =
                Modifier.align(Alignment.BottomStart)
                    .navigationBarsPadding()
                    .padding(start = 16.dp, bottom = 142.dp, end = 150.dp),
        ) {
            val skipNow = activeSkip
            val songNow = activeSong
            if (skipNow != null && songNow != null) {
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = Color.Black.copy(alpha = 0.68f),
                    contentColor = Color.White,
                    modifier = Modifier.widthIn(max = 310.dp),
                ) {
                    Row(
                        modifier =
                            Modifier.padding(start = 14.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        SymbolIcon("music_note", contentDescription = null, size = 20.dp)
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(
                                text =
                                    (if (skipNow.kind == SkipKind.Intro) "Açılış: "
                                    else "Kapanış: ") +
                                        songNow.displayLine.ifBlank { "Şarkı" },
                                style = MaterialTheme.typography.bodySmall,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (!songNow.url.isNullOrBlank()) {
                            val songInteraction = remember { MutableInteractionSource() }
                            Surface(
                                shape = CircleShape,
                                color = Color.White.copy(alpha = 0.16f),
                                contentColor = Color.White,
                                modifier =
                                    Modifier.pressScale(songInteraction)
                                        .clip(CircleShape)
                                        .clickable(
                                            interactionSource = songInteraction,
                                            indication = LocalIndication.current,
                                        ) { songNow.url?.let(openSong) },
                            ) {
                                Text(
                                    text = "Dinle",
                                    style = MaterialTheme.typography.labelMedium,
                                    fontWeight = FontWeight.SemiBold,
                                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                                )
                            }
                        }
                    }
                }
            }
        }

        // Orta kontroller
        AnimatedVisibility(
            visible = controlsVisible && !locked,
            enter = fadeIn(tween(160)),
            exit = fadeOut(tween(180)),
            modifier = Modifier.align(Alignment.Center),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(20.dp),
            ) {
                GlassButton(
                    icon = "replay_10",
                    description = "10 saniye geri",
                    onClick = { seekBy(-10_000) },
                    size = 52.dp,
                    iconSize = 24.dp,
                )
                GlassButton(
                    icon = if (isPlaying) "pause" else "play_arrow",
                    description = if (isPlaying) "Duraklat" else "Oynat",
                    onClick = togglePlay,
                    size = 76.dp,
                    iconSize = 38.dp,
                    container = MaterialTheme.colorScheme.primary.copy(alpha = 0.92f),
                    tint = MaterialTheme.colorScheme.onPrimary,
                )
                GlassButton(
                    icon = "forward_10",
                    description = "10 saniye ileri",
                    onClick = { seekBy(10_000) },
                    size = 52.dp,
                    iconSize = 24.dp,
                )
            }
        }

        // Üst bar
        AnimatedVisibility(
            visible = controlsVisible && !locked,
            enter = fadeIn(tween(160)),
            exit = fadeOut(tween(180)),
            modifier = Modifier.align(Alignment.TopCenter),
        ) {
            Row(
                modifier =
                    Modifier.fillMaxWidth()
                        .background(
                            Brush.verticalGradient(
                                0f to Color.Black.copy(alpha = 0.78f),
                                1f to Color.Transparent,
                            )
                        )
                        .windowInsetsPadding(WindowInsets.displayCutout)
                        .statusBarsPadding()
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                GlassButton(
                    icon = "keyboard_arrow_down",
                    description = "Küçült",
                    onClick = onMinimize,
                )
                Spacer(Modifier.width(6.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        text = title.name,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = Color.White,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val shortLabel =
                        if (episode.season > 1) {
                            "S${episode.season} B${episode.episode}"
                        } else {
                            "${episode.episode}. Bölüm"
                        }
                    val displayTitle = episode.displayTitle()
                    val subtitle =
                        if (displayTitle == "Bölüm ${episode.episode}") shortLabel
                        else "$shortLabel • $displayTitle"
                    Text(
                        text = subtitle,
                        style = MaterialTheme.typography.bodySmall,
                        color = Color.White.copy(alpha = 0.75f),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                val qualityInteraction = remember { MutableInteractionSource() }
                Surface(
                    shape = CircleShape,
                    color = Color.White.copy(alpha = 0.16f),
                    contentColor = Color.White,
                    modifier =
                        Modifier.pressScale(qualityInteraction)
                            .clip(CircleShape)
                            .clickable(
                                interactionSource = qualityInteraction,
                                indication = LocalIndication.current,
                                onClick = onOpenQuality,
                            )
                            .semantics { contentDescription = "Kalite seçimi" },
                ) {
                    Text(
                        text = video.quality.ifBlank { "Kalite" },
                        style = MaterialTheme.typography.labelSmall,
                        modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp),
                    )
                }
                Spacer(Modifier.width(4.dp))
                GlassButton(
                    icon = "picture_in_picture_alt",
                    description = "Resim içinde resim",
                    onClick = {
                        runCatching {
                            activity?.enterPictureInPictureMode(
                                PictureInPictureParams.Builder()
                                    .setAspectRatio(Rational(16, 9))
                                    .build()
                            )
                        }
                    },
                    size = 40.dp,
                    iconSize = 20.dp,
                )
                GlassButton(
                    icon = "lock",
                    description = "Ekranı kilitle",
                    onClick = {
                        locked = true
                        controlsVisible = false
                    },
                    size = 40.dp,
                    iconSize = 20.dp,
                )
                GlassButton(
                    icon = "close",
                    description = "Oynatıcıyı kapat",
                    onClick = onClose,
                )
            }
        }

        // Alt cam kontrol paneli
        AnimatedVisibility(
            visible = controlsVisible && !locked,
            enter =
                slideInVertically(
                    animationSpec = tween(240, easing = FastOutSlowInEasing)
                ) { height -> height } +
                    fadeIn(tween(180)),
            exit =
                slideOutVertically(
                    animationSpec = tween(180, easing = FastOutSlowInEasing)
                ) { height -> height } +
                    fadeOut(tween(140)),
            modifier = Modifier.align(Alignment.BottomCenter),
        ) {
            val duration = durationMs.coerceAtLeast(1L).toFloat()
            val sliderValue = (if (scrubbing) scrubValue else positionMs.toFloat())
                .coerceIn(0f, duration)
            Surface(
                shape = RoundedCornerShape(28.dp),
                color = Color.Black.copy(alpha = 0.58f),
                contentColor = Color.White,
                modifier =
                    Modifier.fillMaxWidth()
                        .navigationBarsPadding()
                        .padding(horizontal = 12.dp, vertical = 12.dp),
            ) {
                Column(
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                ) {
                    val playedFraction = (sliderValue / duration).coerceIn(0f, 1f)
                    val bufferedFraction =
                        bufferFraction(
                            positionSeconds,
                            bufferedSeconds,
                            durationSeconds,
                        )
                    val accent = MaterialTheme.colorScheme.primary
                    Box(
                        modifier =
                            Modifier.fillMaxWidth()
                                .height(32.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        Canvas(
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(horizontal = 10.dp)
                                    .height(4.dp)
                        ) {
                            val radius = CornerRadius(size.height / 2f)
                            drawRoundRect(
                                color = Color.White.copy(alpha = 0.25f),
                                size = size,
                                cornerRadius = radius,
                            )
                            if (bufferedFraction > 0f) {
                                drawRoundRect(
                                    color = Color.White.copy(alpha = 0.45f),
                                    size =
                                        Size(
                                            size.width * bufferedFraction.coerceAtLeast(playedFraction),
                                            size.height,
                                        ),
                                    cornerRadius = radius,
                                )
                            }
                            if (playedFraction > 0f) {
                                drawRoundRect(
                                    color = accent,
                                    size = Size(size.width * playedFraction, size.height),
                                    cornerRadius = radius,
                                )
                            }
                        }
                        Slider(
                            value = sliderValue,
                            onValueChange = {
                                scrubbing = true
                                scrubValue = it
                            },
                            onValueChangeFinished = {
                                player.command(
                                    MpvCommands.seek(
                                        scrubValue / 1000.0,
                                        SeekMode.Absolute,
                                        SeekPrecision.Exact,
                                    )
                                )
                                scrubbing = false
                            },
                            valueRange = 0f..duration,
                            colors =
                                SliderDefaults.colors(
                                    thumbColor = Color.White,
                                    activeTrackColor = Color.Transparent,
                                    inactiveTrackColor = Color.Transparent,
                                    activeTickColor = Color.Transparent,
                                    inactiveTickColor = Color.Transparent,
                                ),
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = formatTime(if (scrubbing) scrubValue.toLong() else positionMs),
                            style = MaterialTheme.typography.labelSmall,
                            color = Color.White.copy(alpha = 0.85f),
                        )
                        Spacer(Modifier.weight(1f))
                        Text(
                            text = formatTime(durationMs),
                            style = MaterialTheme.typography.labelSmall,
                            color = Color.White.copy(alpha = 0.85f),
                        )
                    }
                    Spacer(Modifier.height(2.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        GlassButton(
                            icon = if (isPlaying) "pause" else "play_arrow",
                            description = if (isPlaying) "Duraklat" else "Oynat",
                            onClick = togglePlay,
                            size = 42.dp,
                            iconSize = 22.dp,
                            container = Color.Transparent,
                        )
                        if (showEpisodesButton) {
                            GlassButton(
                                icon = "format_list_bulleted",
                                description = "Bölümler",
                                onClick = onOpenEpisodes,
                                size = 42.dp,
                                iconSize = 22.dp,
                                container = Color.Transparent,
                            )
                        }
                        GlassButton(
                            icon = "subtitles",
                            description = "Altyazı ve ses",
                            onClick = onOpenTracks,
                            size = 42.dp,
                            iconSize = 22.dp,
                            container = Color.Transparent,
                        )
                        GlassButton(
                            icon =
                                when (downloadItem?.status) {
                                    DownloadStatus.Completed -> "download_done"
                                    DownloadStatus.Downloading,
                                    DownloadStatus.Queued -> "downloading"
                                    DownloadStatus.Failed -> "refresh"
                                    else -> "download"
                                },
                            description =
                                when (downloadItem?.status) {
                                    DownloadStatus.Completed -> "İndirildi"
                                    DownloadStatus.Downloading,
                                    DownloadStatus.Queued -> "İndirmeyi duraklat"
                                    DownloadStatus.Paused,
                                    DownloadStatus.Failed -> "İndirmeyi sürdür"
                                    null -> "İndir"
                                },
                            onClick = {
                                val item =
                                    DownloadManager.itemForEpisode(
                                        title.id,
                                        episode.season,
                                        episode.episode,
                                    )
                                when (item?.status) {
                                    DownloadStatus.Completed -> Unit
                                    DownloadStatus.Downloading,
                                    DownloadStatus.Queued -> DownloadManager.pause(item.id)
                                    DownloadStatus.Paused,
                                    DownloadStatus.Failed ->
                                        if (item.url == video.url) {
                                            DownloadManager.resume(context, item.id)
                                        } else {
                                            DownloadManager.enqueue(
                                                context,
                                                title,
                                                episode,
                                                video,
                                            )
                                        }
                                    null ->
                                        DownloadManager.enqueue(
                                            context,
                                            title,
                                            episode,
                                            video,
                                        )
                                }
                            },
                            size = 42.dp,
                            iconSize = 22.dp,
                            container = Color.Transparent,
                        )
                        Spacer(Modifier.weight(1f))
                        GlassButton(
                            icon = "tune",
                            description = "Kaynak seçimi",
                            onClick = onOpenSources,
                            size = 42.dp,
                            iconSize = 20.dp,
                            container = Color.Transparent,
                        )
                        val speedInteraction = remember { MutableInteractionSource() }
                        Box(
                            modifier =
                                Modifier.pressScale(speedInteraction)
                                    .clip(CircleShape)
                                    .background(Color.White.copy(alpha = 0.12f))
                                    .clickable(
                                        interactionSource = speedInteraction,
                                        indication = LocalIndication.current,
                                    ) {
                                        speedIndex = (speedIndex + 1) % speeds.size
                                        player[MpvProperties.Speed] =
                                            speeds[speedIndex].toDouble()
                                        controlsVisible = true
                                    }
                                    .semantics {
                                        contentDescription = "Oynatma hızı"
                                    }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                        ) {
                            Text(
                                text = formatSpeed(speeds[speedIndex]),
                                style = MaterialTheme.typography.labelLarge,
                                color = Color.White,
                            )
                        }
                        if (nextEpisode != null) {
                            GlassButton(
                                icon = "skip_next",
                                description = "Sonraki bölüm",
                                onClick = { onSelectEpisode(nextEpisode) },
                                size = 42.dp,
                                iconSize = 24.dp,
                                container = Color.Transparent,
                            )
                        }
                    }
                }
            }
        }
        if (locked) {
            Box(
                modifier =
                    Modifier.align(Alignment.CenterEnd)
                        .padding(end = 12.dp),
            ) {
                GlassButton(
                    icon = "lock_open",
                    description = "Ekran kilidini aç",
                    onClick = {
                        locked = false
                        controlsVisible = true
                    },
                    size = 46.dp,
                    iconSize = 22.dp,
                )
            }
        }
    }
}

@Composable
private fun GlassButton(
    icon: String,
    description: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 46.dp,
    iconSize: Dp = 22.dp,
    container: Color = Color.Black.copy(alpha = 0.45f),
    tint: Color = Color.White,
) {
    val interactionSource = remember { MutableInteractionSource() }
    Box(
        modifier =
            modifier
                .size(size)
                .pressScale(interactionSource)
                .clip(CircleShape)
                .background(container)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        SymbolIcon(
            name = icon,
            contentDescription = null,
            size = iconSize,
            tint = tint,
        )
    }
}

@Composable
private fun PlayerSidePanel(
    title: Title,
    episode: Episode,
    episodes: List<Episode>,
    onSelectEpisode: (Episode) -> Unit,
    onOpenSources: () -> Unit,
    onCollapse: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(
            modifier =
                Modifier.fillMaxSize()
                    .windowInsetsPadding(
                        WindowInsets.displayCutout.only(
                            WindowInsetsSides.Top + WindowInsetsSides.End
                        )
                    )
        ) {
            PlayerEpisodesHeader(
                title = title,
                episodes = episodes,
                onOpenSources = onOpenSources,
                onClose = onCollapse,
                closeIcon = "chevron_right",
                closeDescription = "Bölümler panelini kapat",
                modifier =
                    Modifier.statusBarsPadding()
                        .padding(start = 20.dp, end = 10.dp, top = 14.dp, bottom = 8.dp),
            )
            EpisodeBrowser(
                title = title,
                currentEpisode = episode,
                episodes = episodes,
                onSelectEpisode = onSelectEpisode,
                modifier =
                    Modifier.fillMaxWidth()
                        .weight(1f),
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 16.dp),
            )
        }
    }
}

@Composable
private fun PlayerEpisodesHeader(
    title: Title,
    episodes: List<Episode>,
    onOpenSources: (() -> Unit)?,
    onClose: (() -> Unit)?,
    modifier: Modifier = Modifier,
    closeIcon: String = "close",
    closeDescription: String = "Oynatıcıyı kapat",
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                text = "Bölümler",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.ExtraBold,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text =
                    if (episodes.isEmpty()) title.name
                    else "${title.name} • ${episodes.size} bölüm",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (onOpenSources != null) {
            val sourceInteraction = remember { MutableInteractionSource() }
            Box(
                modifier =
                    Modifier.size(42.dp)
                        .pressScale(sourceInteraction)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                        .clickable(
                            interactionSource = sourceInteraction,
                            indication = LocalIndication.current,
                            onClick = onOpenSources,
                        )
                        .semantics { contentDescription = "Kaynak seçimi" },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon("tune", contentDescription = null, size = 20.dp)
            }
            Spacer(Modifier.width(6.dp))
        }
        if (onClose != null) {
            val interaction = remember { MutableInteractionSource() }
            Box(
                modifier =
                    Modifier.size(42.dp)
                        .pressScale(interaction)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                        .clickable(
                            interactionSource = interaction,
                            indication = LocalIndication.current,
                            onClick = onClose,
                        )
                        .semantics { contentDescription = closeDescription },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon(closeIcon, contentDescription = null, size = 22.dp)
            }
        }
    }
}

@Composable
private fun EpisodesSheetContent(
    title: Title,
    episode: Episode,
    episodes: List<Episode>,
    onSelectEpisode: (Episode) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        PlayerEpisodesHeader(
            title = title,
            episodes = episodes,
            onOpenSources = null,
            onClose = null,
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp),
        )
        EpisodeBrowser(
            title = title,
            currentEpisode = episode,
            episodes = episodes,
            onSelectEpisode = onSelectEpisode,
            modifier =
                Modifier.fillMaxWidth()
                    .heightIn(max = 460.dp),
            contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 20.dp),
        )
    }
}

@Composable
private fun EpisodeBrowser(
    title: Title,
    currentEpisode: Episode,
    episodes: List<Episode>,
    onSelectEpisode: (Episode) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(12.dp),
) {
    if (episodes.isEmpty()) {
        Box(
            modifier =
                modifier
                    .fillMaxWidth()
                    .padding(28.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = "Bölümler yükleniyor…",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        return
    }
    val watchRevision = WatchStore.revision
    val seasons = remember(episodes) { episodes.map { it.season }.distinct().sorted() }
    var selectedSeason by remember(currentEpisode.season, currentEpisode.episode) {
        mutableStateOf(currentEpisode.season)
    }
    val filtered = remember(episodes, selectedSeason) {
        episodes.filter { it.season == selectedSeason }
    }
    val listState = rememberLazyListState()
    LaunchedEffect(selectedSeason, filtered.size, currentEpisode.season, currentEpisode.episode) {
        if (selectedSeason == currentEpisode.season) {
            val index = filtered.indexOfFirst { it.episode == currentEpisode.episode }
            if (index > 0) {
                listState.scrollToItem(index)
            }
        } else if (listState.firstVisibleItemIndex > 0) {
            listState.scrollToItem(0)
        }
    }
    Column(modifier) {
        if (seasons.size > 1) {
            Row(
                modifier =
                    Modifier.fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp, vertical = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                seasons.forEach { season ->
                    val selected = season == selectedSeason
                    val interaction = remember(season) { MutableInteractionSource() }
                    Surface(
                        shape = CircleShape,
                        color =
                            if (selected) MaterialTheme.colorScheme.primary
                            else MaterialTheme.colorScheme.surfaceContainerHigh,
                        contentColor =
                            if (selected) MaterialTheme.colorScheme.onPrimary
                            else MaterialTheme.colorScheme.onSurface,
                        modifier =
                            Modifier.pressScale(interaction)
                                .clip(CircleShape)
                                .clickable(
                                    interactionSource = interaction,
                                    indication = LocalIndication.current,
                                    onClick = { selectedSeason = season },
                                ),
                    ) {
                        Text(
                            text = "Sezon $season",
                            style = MaterialTheme.typography.labelLarge,
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                        )
                    }
                }
            }
        }
        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            contentPadding = contentPadding,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            items(filtered, key = { "${it.season}-${it.episode}" }) { ep ->
                PlayerEpisodeRow(
                    title = title,
                    episode = ep,
                    current =
                        ep.season == currentEpisode.season && ep.episode == currentEpisode.episode,
                    progress =
                        remember(watchRevision, ep.season, ep.episode) {
                            WatchStore.entryFor(title.id, ep.season, ep.episode)
                        },
                    onClick = { onSelectEpisode(ep) },
                )
            }
        }
    }
}

@Composable
private fun PlayerEpisodeRow(
    title: Title,
    episode: Episode,
    current: Boolean,
    progress: WatchEntry?,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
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
    val container =
        if (current) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent
    val contentColor =
        if (current) MaterialTheme.colorScheme.onSecondaryContainer
        else MaterialTheme.colorScheme.onSurface
    val display = episode.displayTitle()
    val episodeText = "Bölüm ${episode.episode}"
    Row(
        modifier =
            Modifier.fillMaxWidth()
                .clip(RoundedCornerShape(18.dp))
                .background(container)
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier =
                Modifier.width(112.dp)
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
                    name = if (current) "graphic_eq" else "play_arrow",
                    contentDescription = null,
                    size = 17.dp,
                    tint = Color.White,
                    filled = current,
                )
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = display,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = if (current) FontWeight.Bold else FontWeight.SemiBold,
                color = contentColor,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            val sub =
                when {
                    display == episodeText ->
                        if (current) "Şu an oynatılıyor" else null
                    current -> "$episodeText • Şu an oynatılıyor"
                    else -> episodeText
                }
            if (sub != null) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = sub,
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal,
                    color =
                        if (current) contentColor.copy(alpha = 0.82f)
                        else MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.height(5.dp))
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
                        else "%${progress.percent} izlendi",
                    style = MaterialTheme.typography.labelSmall,
                    color =
                        if (progress.isCompleted) MaterialTheme.colorScheme.primary
                        else MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun SourcesSheetContent(
    sources: List<CatalogSourceGroup>,
    selectedEmbed: String?,
    onSelect: (String?) -> Unit,
) {
    Column(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 20.dp)) {
            Text(
                text = "Kaynak / Çevirmen",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
            if (sources.isEmpty()) {
                Text(
                    text = "Kaynaklar yükleniyor…",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        LazyColumn(
            modifier =
                Modifier.fillMaxWidth()
                    .heightIn(max = 460.dp),
            contentPadding = PaddingValues(bottom = 20.dp),
        ) {
            item {
                SourceOptionRow(
                    title = "Otomatik (en iyi)",
                    subtitle = "",
                    selected = selectedEmbed == null,
                    onClick = { onSelect(null) },
                )
            }
            sources.forEach { group ->
                item(key = "src-head-${group.templateId}-${group.name}") {
                    Row(
                        modifier =
                            Modifier.fillMaxWidth()
                                .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = group.name,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = buildString {
                                append(String.format(java.util.Locale.US, "%.1f", group.rating))
                                append(" puan")
                                if (group.votes > 0) append(" • ${group.votes} oy")
                            },
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                items(
                    items = group.mirrors,
                    key = { m -> "src-${group.templateId}-${m.id}-${m.url}" },
                ) { mirror -> SourceMirrorRow(mirror, selectedEmbed == mirror.url) { onSelect(mirror.url) } }
            }
        }
    }
}

@Composable
private fun SourceOptionRow(
    title: String,
    subtitle: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier =
            Modifier.fillMaxWidth()
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(horizontal = 20.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                text = title,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            )
            if (subtitle.isNotBlank()) {
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        if (selected) {
            SymbolIcon(
                "check_circle",
                contentDescription = "Seçili",
                size = 22.dp,
                tint = MaterialTheme.colorScheme.primary,
                filled = true,
            )
        }
    }
}

@Composable
private fun SourceMirrorRow(
    mirror: CatalogMirror,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier =
            Modifier.fillMaxWidth()
                .clickable(
                    interactionSource = interaction,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(start = 32.dp, end = 20.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                text = mirror.host,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            )
            Text(
                text =
                    buildString {
                        if (mirror.approved) append("Onaylı")
                        if (mirror.quality.isNotBlank()) {
                            if (isNotEmpty()) append(" • ")
                            append(mirror.quality)
                        }
                    }.ifEmpty { "Kaynak" },
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        if (selected) {
            SymbolIcon(
                "check_circle",
                contentDescription = "Seçili",
                size = 20.dp,
                tint = MaterialTheme.colorScheme.primary,
                filled = true,
            )
        }
    }
}

@Composable
private fun QualitySheetContent(
    video: ResolvedVideo,
    preferredQuality: String,
    onSelect: (String) -> Unit,
) {
    val labels =
        (video.qualities.ifEmpty {
                listOfNotNull(video.quality.takeIf { it.isNotBlank() && it != "Çevrimdışı" })
            })
            .distinct()
    Column(modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(horizontal = 20.dp)) {
            Text(
                text = "Kalite",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
        }
        Spacer(Modifier.height(8.dp))
        Column(
            modifier =
                Modifier.fillMaxWidth()
                    .heightIn(max = 420.dp)
                    .verticalScroll(rememberScrollState())
        ) {
            SourceOptionRow(
                title = "Otomatik (en iyi)",
                subtitle = if (video.quality.isNotBlank()) "Şu an: ${video.quality}" else "",
                selected = preferredQuality.isBlank() || preferredQuality == "best",
                onClick = { onSelect("best") },
            )
            labels.forEach { label ->
                SourceOptionRow(
                    title = label,
                    subtitle = if (label.equals(video.quality, ignoreCase = true)) "Oynatılıyor" else "",
                    selected = preferredQuality.equals(label, ignoreCase = true),
                    onClick = { onSelect(label) },
                )
            }
            Spacer(Modifier.height(16.dp))
        }
    }
}

private fun trackLanguageName(lang: String?): String? {
    val code = lang?.trim()?.lowercase().orEmpty()
    return when (code) {
        "" -> null
        "tur", "tr" -> "Türkçe"
        "eng", "en" -> "İngilizce"
        "jpn", "ja" -> "Japonca"
        "ger", "deu", "de" -> "Almanca"
        "ara", "ar" -> "Arapça"
        "spa", "es" -> "İspanyolca"
        "fra", "fre", "fr" -> "Fransızca"
        else -> code.uppercase()
    }
}

private fun trackLabel(track: MpvTrack): String =
    track.title?.takeIf { it.isNotBlank() }
        ?: trackLanguageName(track.lang)
        ?: when (track.type) {
            TrackType.Audio -> "Ses ${track.id}"
            TrackType.Sub -> "Altyazı ${track.id}"
            TrackType.Video -> "Video ${track.id}"
        }

private fun trackSubtitle(track: MpvTrack): String =
    listOfNotNull(
            trackLanguageName(track.lang),
            track.codecDesc ?: track.codec,
            if (track.isDefault) "Varsayılan" else null,
            if (track.isForced) "Zorunlu" else null,
            if (track.externalFilename != null) "Harici" else null,
        )
        .distinct()
        .joinToString(" • ")

@Composable
private fun TracksSheetContent(
    tracks: List<MpvTrack>,
    subtitleSize: Float,
    onSubtitleSizeChange: (Float) -> Unit,
    onSelectAudio: (Int) -> Unit,
    onSelectSubtitle: (Int) -> Unit,
    onSubtitlesAuto: () -> Unit,
    onSubtitlesOff: () -> Unit,
) {
    val audioTracks = tracks.filter { it.type == TrackType.Audio }
    val subTracks = tracks.filter { it.type == TrackType.Sub }
    val anySubSelected = subTracks.any { it.selected }
    Column(
        modifier =
            Modifier.fillMaxWidth()
                .heightIn(max = 520.dp)
                .verticalScroll(rememberScrollState())
                .padding(bottom = 20.dp)
    ) {
        Column(Modifier.padding(horizontal = 20.dp)) {
            Text(
                text = "Altyazı & Ses",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
        }
        Row(
            modifier =
                Modifier.fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    text = "Altyazı boyutu",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = "%${subtitleSize.roundToInt()}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            GlassButton(
                icon = "text_decrease",
                description = "Altyazıyı küçült",
                onClick = { onSubtitleSizeChange((subtitleSize - 5f).coerceIn(25f, 90f)) },
                size = 40.dp,
                iconSize = 20.dp,
            )
            Spacer(Modifier.width(6.dp))
            GlassButton(
                icon = "text_increase",
                description = "Altyazıyı büyüt",
                onClick = { onSubtitleSizeChange((subtitleSize + 5f).coerceIn(25f, 90f)) },
                size = 40.dp,
                iconSize = 20.dp,
            )
        }
        Text(
            text = "Altyazılar",
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
        )
        SourceOptionRow(
            title = "Otomatik",
            subtitle = "",
            selected = false,
            onClick = onSubtitlesAuto,
        )
        SourceOptionRow(
            title = "Kapalı",
            subtitle = "",
            selected = !anySubSelected,
            onClick = onSubtitlesOff,
        )
        subTracks.forEach { track ->
            SourceOptionRow(
                title = trackLabel(track),
                subtitle = trackSubtitle(track),
                selected = track.selected,
                onClick = { onSelectSubtitle(track.id) },
            )
        }
        if (subTracks.isEmpty()) {
            Text(
                text = "Altyazı yok.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp),
            )
        }
        Text(
            text = "Ses",
            style = MaterialTheme.typography.titleSmall,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
        )
        audioTracks.forEach { track ->
            SourceOptionRow(
                title = trackLabel(track),
                subtitle = trackSubtitle(track),
                selected = track.selected,
                onClick = { onSelectAudio(track.id) },
            )
        }
        if (audioTracks.isEmpty()) {
            Text(
                text = "Ses yok.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp),
            )
        }
    }
}

@Composable
private fun MiniPlayerBackground(modifier: Modifier = Modifier) {
    Surface(
        shape = RoundedCornerShape(22.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        tonalElevation = 0.dp,
        shadowElevation = 12.dp,
        modifier =
            modifier.fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 12.dp)
                .padding(bottom = 86.dp)
                .height(92.dp)
                .clip(RoundedCornerShape(22.dp)),
    ) {}
}

@Composable
private fun MiniPlayerForeground(
    title: Title,
    episode: Episode,
    player: Mpv,
    playback: MpvPlaybackState,
    bufferedSeconds: Double?,
    loading: Boolean,
    failed: Boolean,
    quality: String,
    onExpand: () -> Unit,
    onClose: () -> Unit,
) {
    val isPlaying =
        playback.status == MpvPlaybackState.Status.Playing ||
            playback.status == MpvPlaybackState.Status.Buffering
    val positionMs =
        ((playback.positionSeconds ?: 0.0) * 1000.0).toLong().coerceAtLeast(0L)
    val durationMs =
        ((playback.durationSeconds ?: 0.0) * 1000.0).toLong().coerceAtLeast(0L)
    val progress =
        if (durationMs > 0L) {
            (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
        } else {
            0f
        }
    val animatedProgress by
        animateFloatAsState(
            targetValue = progress,
            animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec(),
            label = "miniProgress",
        )
    val bufferedFraction =
        bufferFraction(
            playback.positionSeconds ?: 0.0,
            bufferedSeconds,
            playback.durationSeconds ?: 0.0,
        )
    val animatedBuffer by
        animateFloatAsState(
            targetValue = bufferedFraction.coerceAtLeast(progress),
            animationSpec = MaterialTheme.motionScheme.defaultEffectsSpec(),
            label = "miniBuffer",
        )
    val buffering =
        playback.status == MpvPlaybackState.Status.Buffering ||
            playback.status == MpvPlaybackState.Status.Loading
    val showSpinner = loading || (!failed && buffering)

    val playInteraction = remember { MutableInteractionSource() }
    val closeInteraction = remember { MutableInteractionSource() }
    Box(
        modifier =
            Modifier.fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 12.dp)
                .padding(bottom = 86.dp)
                .height(92.dp)
    ) {
        Row(
            modifier =
                Modifier.fillMaxWidth()
                    .height(86.dp)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = LocalIndication.current,
                        onClick = onExpand,
                    )
                    .padding(start = 10.dp, top = 10.dp, bottom = 10.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Video yüzeyi bu 118x66 dp alanın arkasında duruyor; yüklenirken/hata
            // durumunda poster yedeği burada gösterilir.
            Box(
                modifier =
                    Modifier.width(118.dp)
                        .height(66.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(if (loading || failed) Color.Black else Color.Transparent),
                contentAlignment = Alignment.Center,
            ) {
                if (loading || failed) {
                    AsyncImage(
                        model = title.poster,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier =
                            Modifier.fillMaxSize()
                                .clip(RoundedCornerShape(12.dp)),
                    )
                    if (loading) {
                        CircularProgressIndicator(
                            strokeWidth = 2.dp,
                            color = Color.White,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
            }
            Spacer(Modifier.width(10.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = title.name,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text =
                        when {
                            loading -> "Hazırlanıyor…"
                            failed -> "Oynatılamadı • dokun ve tekrar dene"
                            quality.isNotBlank() -> "${episodeShort(episode)} • $quality"
                            else -> {
                                val displayTitle = episode.displayTitle()
                                if (displayTitle == "Bölüm ${episode.episode}") {
                                    episodeShort(episode)
                                } else {
                                    "${episodeShort(episode)} • $displayTitle"
                                }
                            }
                        },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (showSpinner) {
                Box(
                    modifier = Modifier.size(40.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(
                        strokeWidth = 2.dp,
                        modifier = Modifier.size(20.dp),
                    )
                }
            } else if (!failed) {
                Box(
                    modifier =
                        Modifier.size(40.dp)
                            .pressScale(playInteraction)
                            .clip(CircleShape)
                            .clickable(
                                interactionSource = playInteraction,
                                indication = LocalIndication.current,
                            ) {
                                if (playback.status == MpvPlaybackState.Status.Ended) {
                                    player.command(
                                        MpvCommands.seek(
                                            0.0,
                                            SeekMode.Absolute,
                                            SeekPrecision.Exact,
                                        )
                                    )
                                    player[MpvProperties.Pause] = false
                                } else if (isPlaying) {
                                    if (durationMs > 0L && positionMs > 0L) {
                                        WatchStore.saveProgress(
                                            title,
                                            episode,
                                            positionMs,
                                            durationMs,
                                            notify = true,
                                        )
                                    }
                                    player[MpvProperties.Pause] = true
                                } else {
                                    player[MpvProperties.Pause] = false
                                }
                            }
                            .semantics {
                                contentDescription =
                                    if (isPlaying) "Duraklat" else "Oynat"
                            },
                    contentAlignment = Alignment.Center,
                ) {
                    SymbolIcon(
                        name = if (isPlaying) "pause" else "play_arrow",
                        contentDescription = null,
                        size = 24.dp,
                    )
                }
            }
            Box(
                modifier =
                    Modifier.size(40.dp)
                        .pressScale(closeInteraction)
                        .clip(CircleShape)
                        .clickable(
                            interactionSource = closeInteraction,
                            indication = LocalIndication.current,
                            onClick = onClose,
                        )
                        .semantics { contentDescription = "Oynatıcıyı kapat" },
                contentAlignment = Alignment.Center,
            ) {
                SymbolIcon("close", contentDescription = null, size = 20.dp)
            }
        }
        // İlerleme çubuğu kartın içinde, alt köşelerden güvenli mesafede.
        Box(
            modifier =
                Modifier.align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .padding(start = 16.dp, end = 16.dp, bottom = 4.dp)
                    .height(3.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surfaceContainerHighest)
        ) {
            Box(
                modifier =
                    Modifier.fillMaxWidth(animatedBuffer.coerceIn(0f, 1f))
                        .height(3.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.28f))
            )
            Box(
                modifier =
                    Modifier.fillMaxWidth(animatedProgress)
                        .height(3.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.primary)
            )
        }
    }
}

private fun formatTime(ms: Long): String {
    val totalSeconds = (ms.coerceAtLeast(0L) / 1000L)
    val hours = totalSeconds / 3600
    val minutes = (totalSeconds % 3600) / 60
    val seconds = totalSeconds % 60
    return if (hours > 0) {
        "%d:%02d:%02d".format(hours, minutes, seconds)
    } else {
        "%d:%02d".format(minutes, seconds)
    }
}

private fun formatSpeed(speed: Float): String =
    if (speed % 1f == 0f) "${speed.toInt()}x" else "${speed}x"
