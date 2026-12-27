package com.veilzon.animecix.core

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

data class WatchEntry(
    val title: Title,
    val episode: Episode,
    val positionMs: Long,
    val durationMs: Long,
    val updatedAt: Long,
) {
    val fraction: Float
        get() =
            if (durationMs > 0L) {
                (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f)
            } else {
                0f
            }

    val hasProgress: Boolean
        get() = durationMs > 0L && fraction > 0.01f

    val isCompleted: Boolean
        get() = durationMs > 0L && fraction >= 0.95f

    val percent: Int
        get() = (fraction * 100f).roundToInt()
}

data class WeekWatchStats(
    val episodes: Int,
    val totalMs: Long,
)

data class TitleWatchTime(
    val watchedMs: Long,
    val totalMs: Long,
    val fraction: Float,
)

data class MarathonProgress(
    val watchedEpisodes: Int,
    val totalEpisodes: Int,
    val fraction: Float,
)

/**
 * Cihazda yerel izleme verisi.
 *
 * İki ayrı katman tutulur:
 * - `entries` / ilerleme kayıtları: kaldığın yer, maraton süresi ve eşitleme
 * - `history`: ana sayfa ve Kitaplık > Geçmiş listesi
 *
 * Geçmişi temizlemek veya tek kayıt silmek ilerleme/maraton verisini etkilemez.
 */
object WatchStore {
    private const val PREFS = "animecix_watch"
    private const val KEY = "entries"
    private const val KEY_HISTORY = "history"
    private const val KEY_HIDDEN = "history_hidden"
    private const val KEY_HISTORY_CLEARED = "history_cleared_at"
    private const val KEY_TOMBSTONES = "tombstones"
    private const val KEY_CLEARED_AT = "clearedAt"
    private const val MAX_ENTRIES = 200
    private const val MAX_HISTORY = 200
    private const val DEFAULT_EPISODE_MS = 24L * 60L * 1000L

    private fun normMs(v: Long): Long {
        if (v <= 0L) return 0L
        if (v <= 1_000_000_000L) return v
        var x = v
        while (x > 100_000_000_000_000L) x /= 1000L
        if (x < 100_000_000_000L) x *= 1000L
        return x
    }

    private var prefs: SharedPreferences? = null
    private var cache: MutableList<WatchEntry>? = null
    private var historyCache: MutableList<WatchEntry>? = null
    private var tombstones: MutableMap<String, Long> = mutableMapOf()
    private var clearedAt: Long = 0L
    private var historyHidden: MutableMap<String, Long> = mutableMapOf()
    private var historyClearedAt: Long = 0L

    /** İzleme kaydı değiştiğinde Compose ekranlarının tazelenmesi için. */
    var revision by mutableIntStateOf(0)
        private set

    private fun entryKey(titleId: Long, season: Int, episode: Int): String =
        "$titleId:$season:$episode"

    private fun keyOf(entry: WatchEntry): String =
        entryKey(entry.title.id, entry.episode.season, entry.episode.episode)

    fun init(context: Context) {
        if (prefs == null) {
            val p = context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            prefs = p
            cache = loadList(p, KEY)
            tombstones = loadTombstones(p, KEY_TOMBSTONES)
            clearedAt = 0L
            historyHidden = loadTombstones(p, KEY_HIDDEN)
            historyClearedAt = 0L
            historyCache =
                if (p.contains(KEY_HISTORY)) loadList(p, KEY_HISTORY)
                else cache!!.toMutableList().also { persistHistory(it) }
        }
    }

    private fun ensureLoaded(): MutableList<WatchEntry> {
        cache?.let { return it }
        val p = prefs ?: return mutableListOf()
        clearedAt = 0L
        tombstones = loadTombstones(p, KEY_TOMBSTONES)
        return loadList(p, KEY).also { cache = it }
    }

    private fun ensureHistory(): MutableList<WatchEntry> {
        historyCache?.let { return it }
        val p = prefs ?: return mutableListOf()
        historyHidden = loadTombstones(p, KEY_HIDDEN)
        historyClearedAt = 0L
        val loaded =
            if (p.contains(KEY_HISTORY)) loadList(p, KEY_HISTORY)
            else ensureLoaded().toMutableList()
        return loaded.also { historyCache = it }
    }

    private fun loadTombstones(p: SharedPreferences, key: String): MutableMap<String, Long> {
        val out = mutableMapOf<String, Long>()
        val raw = p.getString(key, null) ?: return out
        runCatching {
            val obj = JSONObject(raw)
            val keys = obj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val ts = normMs(obj.optLong(k, 0L))
                if (ts > 0L) out[k] = ts
            }
        }
        return out
    }

    private fun loadList(p: SharedPreferences, key: String): MutableList<WatchEntry> {
        val out = mutableListOf<WatchEntry>()
        val raw = p.getString(key, null) ?: return out
        runCatching {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val tObj = o.optJSONObject("title") ?: continue
                val title = runCatching { parseTitle(tObj) }.getOrNull() ?: continue
                if (title.id == 0L) continue
                val ep =
                    Episode(
                        season = o.optInt("season", 1),
                        episode = o.optInt("episode", 0),
                        name = o.optString("episodeName", ""),
                        thumbnail =
                            if (o.isNull("episodeThumb")) null else o.optString("episodeThumb"),
                    )
                if (ep.episode <= 0) continue
                out.add(
                    WatchEntry(
                        title = title,
                        episode = ep,
                        positionMs = o.optLong("positionMs", 0L),
                        durationMs = o.optLong("durationMs", 0L),
                        updatedAt = o.optLong("updatedAt", 0L),
                    )
                )
            }
        }
        out.sortByDescending { it.updatedAt }
        return out
    }

    private fun entryToJson(e: WatchEntry): JSONObject =
        JSONObject().apply {
            put("title", titleToJson(e.title))
            put("season", e.episode.season)
            put("episode", e.episode.episode)
            put("episodeName", e.episode.name)
            put("episodeThumb", e.episode.thumbnail ?: JSONObject.NULL)
            put("positionMs", e.positionMs)
            put("durationMs", e.durationMs)
            put("updatedAt", e.updatedAt)
        }

    private fun mapToJson(map: Map<String, Long>): String {
        val o = JSONObject()
        map.forEach { (k, v) -> o.put(k, v) }
        return o.toString()
    }

    private fun persistProgress(list: List<WatchEntry>) {
        val p = prefs ?: return
        val arr = JSONArray()
        list.forEach { arr.put(entryToJson(it)) }
        p.edit()
            .putString(KEY, arr.toString())
            .putString(KEY_TOMBSTONES, mapToJson(tombstones))
            .putLong(KEY_CLEARED_AT, clearedAt)
            .apply()
    }

    private fun persistHistory(list: List<WatchEntry>) {
        val p = prefs ?: return
        val arr = JSONArray()
        list.forEach { arr.put(entryToJson(it)) }
        p.edit()
            .putString(KEY_HISTORY, arr.toString())
            .putString(KEY_HIDDEN, mapToJson(historyHidden))
            .putLong(KEY_HISTORY_CLEARED, historyClearedAt)
            .apply()
    }

    private fun persist(list: List<WatchEntry>) {
        persistProgress(list)
    }

    /** İlerleme kayıtları (maraton, devam et, kaldığın yer). */
    fun entries(): List<WatchEntry> = ensureLoaded().sortedByDescending { it.updatedAt }

    /** Geçmiş sekmesi ve ana sayfa "Son izlenenler" listesi. */
    fun history(): List<WatchEntry> =
        ensureHistory().sortedByDescending { it.updatedAt }

    fun entryFor(titleId: Long, season: Int, episode: Int): WatchEntry? =
        ensureLoaded().firstOrNull {
            it.title.id == titleId && it.episode.season == season && it.episode.episode == episode
        }

    fun latestForTitle(titleId: Long): WatchEntry? =
        ensureLoaded()
            .filter { it.title.id == titleId && it.positionMs > 0L }
            .maxByOrNull { it.updatedAt }

    fun continueWatching(limit: Int = 4): List<WatchEntry> =
        ensureLoaded()
            .filter { it.hasProgress && !it.isCompleted }
            .sortedByDescending { it.updatedAt }
            .distinctBy { it.title.id }
            .take(limit)

    fun recent(limit: Int = 4): List<WatchEntry> =
        ensureHistory()
            .filter { it.positionMs > 0L }
            .sortedByDescending { it.updatedAt }
            .distinctBy { it.title.id }
            .take(limit)

    fun saveProgress(
        title: Title,
        episode: Episode,
        positionMs: Long,
        durationMs: Long,
        notify: Boolean = true,
    ) {
        if (durationMs <= 0L || title.id == 0L || episode.episode <= 0) return
        val pos = positionMs.coerceIn(0L, durationMs)
        val now = System.currentTimeMillis()
        val key = entryKey(title.id, episode.season, episode.episode)
        val entry =
            WatchEntry(
                title = title,
                episode = episode,
                positionMs = pos,
                durationMs = durationMs,
                updatedAt = now,
            )

        // 1) İlerleme kaydı
        val list = ensureLoaded()
        tombstones.remove(key)
        val idx =
            list.indexOfFirst {
                it.title.id == title.id &&
                    it.episode.season == episode.season &&
                    it.episode.episode == episode.episode
            }
        if (idx >= 0) list[idx] = entry else list.add(entry)
        list.sortByDescending { it.updatedAt }
        while (list.size > MAX_ENTRIES) list.removeAt(list.size - 1)
        persistProgress(list)

        // 2) Geçmiş listesi (ayrı; temizlenmesi ilerlemeyi etkilemez)
        val hist = ensureHistory()
        historyHidden.remove(key)
        val hIdx =
            hist.indexOfFirst {
                it.title.id == title.id &&
                    it.episode.season == episode.season &&
                    it.episode.episode == episode.episode
            }
        if (hIdx >= 0) hist[hIdx] = entry else hist.add(entry)
        hist.sortByDescending { it.updatedAt }
        while (hist.size > MAX_HISTORY) hist.removeAt(hist.size - 1)
        persistHistory(hist)

        if (notify) revision++
    }

    /** Bölümü elle "izlendi" işaretler veya işareti kaldırır (geçmişi kirletmez). */
    fun setEpisodeWatched(title: Title, episode: Episode, watched: Boolean) {
        if (title.id == 0L || episode.episode <= 0) return
        val now = System.currentTimeMillis()
        val key = entryKey(title.id, episode.season, episode.episode)
        val list = ensureLoaded()
        val idx =
            list.indexOfFirst {
                it.title.id == title.id &&
                    it.episode.season == episode.season &&
                    it.episode.episode == episode.episode
            }
        if (watched) {
            val duration =
                list.getOrNull(idx)?.durationMs?.takeIf { it > 0L } ?: DEFAULT_EPISODE_MS
            val previousTs = list.getOrNull(idx)?.updatedAt ?: 0L
            val entry =
                WatchEntry(
                    title = title,
                    episode = episode,
                    positionMs = duration,
                    durationMs = duration,
                    updatedAt = maxOf(now, previousTs + 1L),
                )
            tombstones.remove(key)
            if (idx >= 0) list[idx] = entry else list.add(entry)
            list.sortByDescending { it.updatedAt }
            while (list.size > MAX_ENTRIES) list.removeAt(list.size - 1)
            persistProgress(list)
        } else {
            val removed = if (idx >= 0) list.removeAt(idx) else null
            val ts = maxOf(now, (removed?.updatedAt ?: 0L) + 1L)
            tombstones[key] = ts
            persistProgress(list)
        }
        revision++
    }

    /** Yalnızca geçmiş listesinden siler; ilerleme/maraton verisi korunur. */
    fun removeEntry(titleId: Long, season: Int, episode: Int) {
        val hist = ensureHistory()
        val key = entryKey(titleId, season, episode)
        val idx =
            hist.indexOfFirst {
                it.title.id == titleId &&
                    it.episode.season == season &&
                    it.episode.episode == episode
            }
        if (idx >= 0) {
            val removed = hist.removeAt(idx)
            historyHidden[key] =
                maxOf(System.currentTimeMillis(), normMs(removed.updatedAt) + 1L)
            persistHistory(hist)
            revision++
        }
    }

    /** Geçmiş listesini temizler; ilerleme ve maraton verisi dokunulmadan kalır. */
    fun clearHistory() {
        val hist = ensureHistory()
        if (hist.isEmpty()) return
        val now = System.currentTimeMillis()
        hist.forEach { e ->
            val key = keyOf(e)
            val ts = maxOf(now, normMs(e.updatedAt) + 1L)
            historyHidden[key] = maxOf(historyHidden[key] ?: 0L, ts)
        }
        hist.clear()
        historyClearedAt = 0L
        persistHistory(hist)
        revision++
    }

    /** QR eşitleme: ilerleme kayıtlarını ve silme bilgilerini dışa aktarır. */
    fun exportSync(): JSONObject {
        val list = ensureLoaded()
        val entriesArr = JSONArray()
        list.forEach { e ->
            entriesArr.put(
                entryToJson(e).apply {
                    put("titleId", e.title.id)
                    put("removed", false)
                }
            )
        }
        val existingKeys = list.map { keyOf(it) }.toSet()
        tombstones.forEach { (key, ts) ->
            if (key in existingKeys || ts <= 0L) return@forEach
            val parts = key.split(':')
            if (parts.size != 3) return@forEach
            entriesArr.put(
                JSONObject().apply {
                    put("titleId", parts[0].toLongOrNull() ?: 0L)
                    put("season", parts[1].toIntOrNull() ?: 1)
                    put("episode", parts[2].toIntOrNull() ?: 0)
                    put("updatedAt", ts)
                    put("removed", true)
                }
            )
        }
        val histArr = JSONArray()
        val hist = ensureHistory()
        hist.forEach { e ->
            histArr.put(
                entryToJson(e).apply {
                    put("titleId", e.title.id)
                    put("removed", false)
                }
            )
        }
        val histKeys = hist.map { keyOf(it) }.toSet()
        historyHidden.forEach { (key, ts) ->
            if (key in histKeys || ts <= 0L) return@forEach
            val parts = key.split(':')
            if (parts.size != 3) return@forEach
            histArr.put(
                JSONObject().apply {
                    put("titleId", parts[0].toLongOrNull() ?: 0L)
                    put("season", parts[1].toIntOrNull() ?: 1)
                    put("episode", parts[2].toIntOrNull() ?: 0)
                    put("updatedAt", ts)
                    put("removed", true)
                }
            )
        }
        return JSONObject().apply {
            put("entries", entriesArr)
            put("history", histArr)
            put("clearedAt", 0L)
        }
    }

    /** Sunucudan dönen birleştirilmiş ilerleme kayıtlarını uygular. */
    fun applySync(watch: JSONObject): Boolean {
        val current = ensureLoaded()
        val localByKey = current.associateBy { keyOf(it) }
        val mergedByKey = localByKey.toMutableMap()
        val mergedTomb = tombstones.toMutableMap()
        // Küresel clearedAt güvenli değil (eski sürümler tüm veriyi siliyordu);
        // yalnızca kayıt bazlı silme kayıtları uygulanır.
        val mergedCleared = 0L
        val remoteEntries = watch.optJSONArray("entries") ?: JSONArray()
        for (i in 0 until remoteEntries.length()) {
            val o = remoteEntries.optJSONObject(i) ?: continue
            val tid = o.optLong("titleId", o.optJSONObject("title")?.optLong("id", 0L) ?: 0L)
            val season = o.optInt("season", 1)
            val episode = o.optInt("episode", 0)
            if (tid == 0L || episode <= 0) continue
            val key = entryKey(tid, season, episode)
            val ts = normMs(o.optLong("updatedAt", 0L))
            if (o.optBoolean("removed", false)) {
                if (ts > 0L) {
                    mergedTomb[key] = maxOf(mergedTomb[key] ?: 0L, ts)
                }
                continue
            }
            if (ts <= 0L) continue
            val existing = mergedByKey[key]
            if (existing != null && existing.updatedAt >= ts) continue
            val title =
                runCatching { parseTitle(o.optJSONObject("title") ?: JSONObject()) }.getOrNull()
                    ?: continue
            val ep =
                Episode(
                    season = season,
                    episode = episode,
                    name = o.optString("episodeName", ""),
                    thumbnail =
                        if (o.has("thumbnail") && !o.isNull("thumbnail")) o.optString("thumbnail")
                        else if (o.has("episodeThumb") && !o.isNull("episodeThumb"))
                            o.optString("episodeThumb")
                        else null,
                )
            mergedByKey[key] =
                WatchEntry(
                    title = title,
                    episode = ep,
                    positionMs = o.optLong("positionMs", 0L),
                    durationMs = o.optLong("durationMs", 0L),
                    updatedAt = ts,
                )
        }
        mergedByKey.entries.removeAll { (key, entry) ->
            val tomb = mergedTomb[key] ?: 0L
            tomb >= entry.updatedAt
        }
        val result =
            mergedByKey.values.sortedByDescending { it.updatedAt }.take(MAX_ENTRIES).toMutableList()
        val same =
            clearedAt == 0L &&
                tombstones == mergedTomb &&
                current.size == result.size &&
                current.indices.all { idx ->
                    val a = current[idx]
                    val b = result[idx]
                    a.title.id == b.title.id &&
                        a.episode.season == b.episode.season &&
                        a.episode.episode == b.episode.episode &&
                        a.positionMs == b.positionMs &&
                        a.durationMs == b.durationMs &&
                        a.updatedAt == b.updatedAt
                }
        val progressChanged = !same
        if (progressChanged) {
            cache = result
            tombstones = mergedTomb
            clearedAt = 0L
            persistProgress(result)
        }

        // Geçmiş listesi ayrı eşitlenir; ilerleme kayıtlarından türetilmez.
        val hist = ensureHistory()
        val histMap = hist.associateBy { keyOf(it) }.toMutableMap()
        val histTomb = historyHidden.toMutableMap()
        val remoteHist = watch.optJSONArray("history")
        if (remoteHist != null) {
            for (i in 0 until remoteHist.length()) {
                val o = remoteHist.optJSONObject(i) ?: continue
                val tid =
                    o.optLong("titleId", o.optJSONObject("title")?.optLong("id", 0L) ?: 0L)
                val season = o.optInt("season", 1)
                val episode = o.optInt("episode", 0)
                if (tid == 0L || episode <= 0) continue
                val key = entryKey(tid, season, episode)
                val ts = normMs(o.optLong("updatedAt", 0L))
                if (o.optBoolean("removed", false)) {
                    if (ts > 0L) histTomb[key] = maxOf(histTomb[key] ?: 0L, ts)
                    continue
                }
                if (ts <= 0L) continue
                val existing = histMap[key]
                if (existing != null && existing.updatedAt >= ts) continue
                val title =
                    runCatching { parseTitle(o.optJSONObject("title") ?: JSONObject()) }.getOrNull()
                        ?: continue
                val ep =
                    Episode(
                        season = season,
                        episode = episode,
                        name = o.optString("episodeName", ""),
                        thumbnail =
                            if (o.has("thumbnail") && !o.isNull("thumbnail")) o.optString("thumbnail")
                            else if (o.has("episodeThumb") && !o.isNull("episodeThumb"))
                                o.optString("episodeThumb")
                            else null,
                    )
                val remotePos = o.optLong("positionMs", 0L)
                val remoteDur = o.optLong("durationMs", 0L)
                val mergedEntry =
                    if (remoteDur == 0L && existing != null) {
                        existing.copy(title = title, episode = ep, updatedAt = ts)
                    } else {
                        WatchEntry(
                            title = title,
                            episode = ep,
                            positionMs = remotePos,
                            durationMs = remoteDur,
                            updatedAt = ts,
                        )
                    }
                histMap[key] = mergedEntry
            }
            val keys = histMap.keys.toList()
            for (k in keys) {
                val entry = histMap[k] ?: continue
                val tomb = histTomb[k] ?: 0L
                if (tomb >= entry.updatedAt) {
                    histMap.remove(k)
                    histTomb.remove(k)
                } else if (tomb > 0L) {
                    histTomb.remove(k)
                }
            }
        }
        val newHist =
            histMap.values.sortedByDescending { it.updatedAt }.take(MAX_HISTORY).toMutableList()
        val histChanged =
            hist.size != newHist.size ||
                hist.indices.any { idx ->
                    val a = hist[idx]
                    val b = newHist[idx]
                    keyOf(a) != keyOf(b) ||
                        a.updatedAt != b.updatedAt ||
                        a.positionMs != b.positionMs ||
                        a.durationMs != b.durationMs
                } ||
                historyHidden != histTomb
        if (histChanged) {
            historyCache = newHist
            historyHidden.clear()
            historyHidden.putAll(histTomb)
            historyClearedAt = 0L
            persistHistory(newHist)
        }
        if (progressChanged || histChanged) {
            revision++
            return true
        }
        return false
    }

    /**
     * Masaüstüyle aynı maraton yüzdesi: izlenen bölüm sayısı / toplam bölüm.
     * Elle "izlendi" işaretlenen bölümler ve %90+ izlenenler sayılır.
     */
    fun marathonProgressFor(title: Title, totalEpisodesOverride: Int? = null): MarathonProgress {
        val entries = ensureLoaded().filter { it.title.id == title.id && it.durationMs > 0L }
        if (title.isMovie) {
            val main = entries.maxByOrNull { it.updatedAt }
            val fraction = (main?.fraction ?: 0f).coerceIn(0f, 1f)
            return MarathonProgress(
                watchedEpisodes = if (fraction >= 0.9f) 1 else 0,
                totalEpisodes = 1,
                fraction = fraction,
            )
        }
        val watchedKeys =
            entries
                .filter { it.fraction >= 0.9f }
                .map { it.episode.season.coerceAtLeast(1) to it.episode.episode }
                .toSet()
        val fallbackTotal = entries.size.coerceAtLeast(1)
        val total =
            totalEpisodesOverride?.takeIf { it > 0 }
                ?: title.episodeCount?.takeIf { it > 0 }
                ?: fallbackTotal
        val watched = watchedKeys.size.coerceAtMost(total)
        val fraction = if (total > 0) (watched.toFloat() / total.toFloat()).coerceIn(0f, 1f) else 0f
        return MarathonProgress(watchedEpisodes = watched, totalEpisodes = total, fraction = fraction)
    }

    /**
     * Bir yapımın izlenme süresi ilerlemesi: bölüm sayısı yerine gerçek
     * izlenen süre / tahmini toplam süre. Tamamlanan bölümler tam süre sayılır;
     * yarım kalan bölümler pozisyon kadar eklenir. Geçmiş listesinden bağımsızdır.
     */
    fun watchTimeFor(title: Title, episodeCountOverride: Int? = null): TitleWatchTime {
        val entries = ensureLoaded().filter { it.title.id == title.id && it.durationMs > 0L }
        if (entries.isEmpty()) return TitleWatchTime(0L, 0L, 0f)
        val watchedMs =
            entries.sumOf { entry ->
                if (entry.isCompleted) entry.durationMs
                else entry.positionMs.coerceIn(0L, entry.durationMs)
            }
        val totalEpisodes =
            if (title.isMovie) 1
            else (episodeCountOverride ?: title.episodeCount ?: entries.size).coerceAtLeast(1)
        val avgDurationMs = entries.sumOf { it.durationMs } / entries.size.toLong()
        val totalMs =
            if (title.isMovie) entries.maxOfOrNull { it.durationMs } ?: 0L
            else (avgDurationMs * totalEpisodes).coerceAtLeast(0L)
        val fraction =
            if (totalMs > 0L) (watchedMs.toFloat() / totalMs.toFloat()).coerceIn(0f, 1f) else 0f
        return TitleWatchTime(watchedMs = watchedMs, totalMs = totalMs, fraction = fraction)
    }

    fun weekStats(now: Long = System.currentTimeMillis()): WeekWatchStats {
        val cutoff = now - 7L * 24L * 3600L * 1000L
        val recent = ensureHistory().filter { it.updatedAt >= cutoff && it.positionMs > 0L }
        val totalMs =
            recent.sumOf { entry ->
                if (entry.durationMs > 0L) {
                    entry.positionMs.coerceIn(0L, entry.durationMs)
                } else {
                    0L
                }
            }
        return WeekWatchStats(episodes = recent.size, totalMs = totalMs)
    }
}
