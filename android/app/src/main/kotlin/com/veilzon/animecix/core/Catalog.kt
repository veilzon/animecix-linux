package com.veilzon.animecix.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Rust çekirdeğine (`libanimecix_core.so`) JNI köprüsü.
 * Her metot `{"ok":true,"data":...}` veya `{"ok":false,"error":"..."}`
 * zarfı içeren bir JSON dizesi döner.
 */
object NativeCore {
    init {
        System.loadLibrary("animecix_core")
    }

    external fun homeListsJson(): String
    external fun searchJson(query: String): String
    external fun episodesJson(titleId: Long, seasonCount: Int, isMovie: Boolean): String
    external fun resolveVideoJson(
        titleId: Long,
        episode: Int,
        season: Int,
        isMovie: Boolean,
        quality: String,
    ): String

    external fun sourcesJson(
        titleId: Long,
        episode: Int,
        season: Int,
        isMovie: Boolean,
    ): String

    external fun resolveEmbedJson(embed: String, quality: String): String
    external fun skipJson(
        titleId: Long,
        episode: Int,
        season: Int,
        isMovie: Boolean,
        embed: String,
    ): String
    external fun episodeThumbnailJson(
        titleId: Long,
        episode: Int,
        season: Int,
        isMovie: Boolean,
    ): String
    external fun calendarJson(): String
    external fun calendarFreshJson(): String
    external fun discoverJson(page: Int): String
    external fun settingsSchemaJson(): String
    external fun settingsDefaultsJson(): String
    external fun settingsNormalizeJson(raw: String): String
    external fun settingsUpdateJson(raw: String, key: String, valueJson: String): String
}

data class Title(
    val id: Long,
    val name: String,
    val year: Int?,
    val titleType: String,
    val poster: String?,
    val backdrop: String?,
    val description: String?,
    val seasonCount: Int,
    val episodeCount: Int?,
    val genres: List<String>,
    val runtime: Int?,
    val releaseDate: String?,
    val rating: Double?,
) {
    val isMovie: Boolean
        get() = titleType.equals("movie", ignoreCase = true)

    val typeLabel: String
        get() =
            when (titleType.lowercase()) {
                "anime" -> "Anime Serisi"
                "movie" -> "Film"
                else -> "Dizi"
            }

    val metaLine: String
        get() =
            listOfNotNull(
                    year?.toString(),
                    typeLabel,
                    seasonCount.takeIf { it > 1 && !isMovie }?.let { "$it Sezon" },
                    episodeCount?.takeIf { it > 0 && !isMovie }?.let { "$it bölüm" },
                    runtime?.takeIf { it > 0 }?.let { "$it dk" },
                )
                .joinToString("  •  ")

    val cardSubtitle: String
        get() = genres.firstOrNull() ?: year?.toString() ?: typeLabel

    val genreLine: String?
        get() = genres.take(3).joinToString("  •  ").takeIf { it.isNotBlank() }

    val ratingText: String?
        get() =
            rating?.takeIf { it > 0.0 }?.let {
                String.format(java.util.Locale.US, "%.1f", it)
            }
}

data class Episode(
    val season: Int,
    val episode: Int,
    val name: String,
    val thumbnail: String? = null,
)

private val seasonEpisodePattern =
    Regex("""^\s*(\d+)\.\s*Sezon\s+(\d+)\.\s*Bölüm\s*$""", RegexOption.IGNORE_CASE)
private val genericEpisodePattern =
    Regex(
        """^\s*(?:(\d+)\.\s*Bölüm|Bölüm\s+(\d+)|(\d+)\.\s*Episode|Episode\s+(\d+))\s*$""",
        RegexOption.IGNORE_CASE,
    )

/** "2. Sezon 1. Bölüm" gibi genel adları "Bölüm 1"e sadeleştirir. */
fun Episode.displayTitle(): String {
    val raw = name.trim()
    if (raw.isEmpty()) return "Bölüm $episode"
    seasonEpisodePattern.matchEntire(raw)?.let { match ->
        return "Bölüm ${match.groupValues[2]}"
    }
    if (genericEpisodePattern.matches(raw)) return "Bölüm $episode"
    return raw
}

data class HomeCategory(
    val name: String,
    val items: List<Title>,
)

data class ResolvedVideo(
    val url: String,
    val embed: String?,
    val quality: String,
    val referer: String?,
    val qualities: List<String> = emptyList(),
)

data class CatalogMirror(
    val id: Long,
    val url: String,
    val host: String,
    val quality: String,
    val approved: Boolean,
)

data class CatalogSourceGroup(
    val templateId: Long,
    val name: String,
    val rating: Double,
    val votes: Long,
    val approvedOnly: Boolean,
    val mirrors: List<CatalogMirror>,
)

data class CalendarEntry(
    val title: Title,
    val season: Int,
    val episode: Int,
    val name: String,
    val airDate: String,
    val description: String = "",
    val poster: String? = null,
    val aliases: List<String> = emptyList(),
    val altTitleIds: List<Long> = emptyList(),
)

data class CalendarDay(
    val date: String,
    val entries: List<CalendarEntry>,
)

data class DiscoverPage(
    val items: List<Title>,
    val total: Int,
    val page: Int,
    val lastPage: Int,
)

private fun envelope(raw: String?): Result<JSONObject> {
    if (raw == null) return Result.failure(IllegalStateException("Bağlantı kurulamadı"))
    return try {
        val obj = JSONObject(raw)
        if (obj.optBoolean("ok", false)) {
            Result.success(obj.optJSONObject("data") ?: JSONObject())
        } else {
            Result.failure(
                IllegalStateException(
                    obj.optString("error").ifBlank { "Bir sorun oluştu" }
                )
            )
        }
    } catch (t: Throwable) {
        Result.failure(IllegalStateException("Bir sorun oluştu"))
    }
}

private fun optStringOrNull(o: JSONObject, key: String): String? {
    if (!o.has(key) || o.isNull(key)) return null
    return o.optString(key, "").trim().ifEmpty { null }
}

private fun optThumbnailOrNull(o: JSONObject, key: String): String? {
    val raw = optStringOrNull(o, key) ?: return null
    val lower = raw.lowercase()
    // animecix random kapak adresleri HTML döndürüyor; kapak yerine poster yedeği kullanılır.
    if (lower.contains("animecix.com/random/") ||
        lower.contains("animecix.tv/random/") ||
        lower.contains("animecix.com/backgrounds/") ||
        lower.contains("animecix.tv/backgrounds/")
    ) {
        return null
    }
    return raw
}

private fun optIntOrNull(o: JSONObject, key: String): Int? {
    if (!o.has(key) || o.isNull(key)) return null
    val value = o.optInt(key, Int.MIN_VALUE)
    return value.takeIf { it != Int.MIN_VALUE }
}

private fun optDoubleOrNull(o: JSONObject, key: String): Double? {
    if (!o.has(key) || o.isNull(key)) return null
    val value = o.optDouble(key, Double.NaN)
    return value.takeIf { !it.isNaN() }
}

internal fun parseTitle(o: JSONObject): Title {
    val genres = mutableListOf<String>()
    o.optJSONArray("genres")?.let { arr ->
        for (i in 0 until arr.length()) {
            val g = arr.optString(i, "").trim()
            if (g.isNotEmpty()) genres.add(g)
        }
    }
    return Title(
        id = o.optLong("id"),
        name = o.optString("name", ""),
        year = optIntOrNull(o, "year"),
        titleType = o.optString("titleType", ""),
        poster = optStringOrNull(o, "poster"),
        backdrop = optStringOrNull(o, "backdrop"),
        description = optStringOrNull(o, "description"),
        seasonCount = optIntOrNull(o, "seasonCount") ?: 1,
        episodeCount = optIntOrNull(o, "episodeCount"),
        genres = genres,
        runtime = optIntOrNull(o, "runtime"),
        releaseDate = optStringOrNull(o, "releaseDate"),
        rating = optDoubleOrNull(o, "rating"),
    )
}

internal fun titleToJson(t: Title): JSONObject =
    JSONObject().apply {
        put("id", t.id)
        put("name", t.name)
        put("year", t.year ?: JSONObject.NULL)
        put("titleType", t.titleType)
        put("poster", t.poster ?: JSONObject.NULL)
        put("backdrop", t.backdrop ?: JSONObject.NULL)
        put("description", t.description ?: JSONObject.NULL)
        put("seasonCount", t.seasonCount)
        put("episodeCount", t.episodeCount ?: JSONObject.NULL)
        put("genres", JSONArray(t.genres))
        put("runtime", t.runtime ?: JSONObject.NULL)
        put("releaseDate", t.releaseDate ?: JSONObject.NULL)
        put("rating", t.rating ?: JSONObject.NULL)
    }

internal fun titleFromJson(o: JSONObject?): Title? =
    o?.let { runCatching { parseTitle(it) }.getOrNull() }

private fun parseTitles(arr: JSONArray?): List<Title> {
    if (arr == null) return emptyList()
    val out = ArrayList<Title>(arr.length())
    for (i in 0 until arr.length()) {
        val o = arr.optJSONObject(i) ?: continue
        val t = runCatching { parseTitle(o) }.getOrNull() ?: continue
        if (t.id != 0L && t.name.isNotBlank()) out.add(t)
    }
    return out
}

object CatalogRepository {
    private fun <T> fromCore(block: () -> String, map: (JSONObject) -> T): Result<T> =
        runCatching { envelope(block()).getOrThrow() }.mapCatching(map)

    suspend fun homeLists(): Result<List<HomeCategory>> =
        withContext(Dispatchers.IO) {
            fromCore({ NativeCore.homeListsJson() }) { data ->
                val arr = data.optJSONArray("categories") ?: JSONArray()
                val cats = ArrayList<HomeCategory>(arr.length())
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val name = o.optString("name", "").trim()
                    val items = parseTitles(o.optJSONArray("items"))
                    if (name.isNotEmpty() && items.isNotEmpty()) cats.add(HomeCategory(name, items))
                }
                cats
            }
        }

    suspend fun search(query: String): Result<List<Title>> =
        withContext(Dispatchers.IO) {
            fromCore({ NativeCore.searchJson(query) }) { data ->
                parseTitles(data.optJSONArray("items"))
            }
        }

    suspend fun resolveVideo(
        title: Title,
        episode: Episode,
        quality: String = "best",
    ): Result<ResolvedVideo> =
        withContext(Dispatchers.IO) {
            fromCore({
                NativeCore.resolveVideoJson(
                    title.id,
                    episode.episode,
                    episode.season,
                    title.isMovie,
                    quality,
                )
            }) { data ->
                val url = data.optString("url", "").trim()
                if (url.isEmpty()) {
                    throw IllegalStateException("Video bulunamadı")
                }
                val qualities = mutableListOf<String>()
                data.optJSONArray("qualities")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        val q = arr.optString(i, "").trim()
                        if (q.isNotEmpty()) qualities.add(q)
                    }
                }
                ResolvedVideo(
                    url = url,
                    embed = optStringOrNull(data, "embed"),
                    quality = data.optString("quality", ""),
                    referer = optStringOrNull(data, "referer"),
                    qualities = qualities,
                )
            }
        }

    suspend fun sources(title: Title, episode: Episode): Result<List<CatalogSourceGroup>> =
        withContext(Dispatchers.IO) {
            fromCore({
                NativeCore.sourcesJson(
                    title.id,
                    episode.episode,
                    episode.season,
                    title.isMovie,
                )
            }) { data ->
                val arr = data.optJSONArray("groups") ?: JSONArray()
                val groups = ArrayList<CatalogSourceGroup>(arr.length())
                for (i in 0 until arr.length()) {
                    val g = arr.optJSONObject(i) ?: continue
                    val mirrorsArr = g.optJSONArray("mirrors") ?: JSONArray()
                    val mirrors = ArrayList<CatalogMirror>(mirrorsArr.length())
                    for (j in 0 until mirrorsArr.length()) {
                        val m = mirrorsArr.optJSONObject(j) ?: continue
                        val url = m.optString("url", "").trim()
                        if (url.isEmpty()) continue
                        mirrors.add(
                            CatalogMirror(
                                id = m.optLong("id"),
                                url = url,
                                host = m.optString("host", "kaynak"),
                                quality = m.optString("quality", ""),
                                approved = m.optBoolean("approved", false),
                            )
                        )
                    }
                    if (mirrors.isEmpty()) continue
                    groups.add(
                        CatalogSourceGroup(
                            templateId = g.optLong("templateId"),
                            name = g.optString("name", "Kaynak"),
                            rating = g.optDouble("rating", 0.0).takeIf { !it.isNaN() } ?: 0.0,
                            votes = g.optLong("votes"),
                            approvedOnly = g.optBoolean("approvedOnly", false),
                            mirrors = mirrors,
                        )
                    )
                }
                groups
            }
        }

    suspend fun resolveEmbed(
        embed: String,
        quality: String = "best",
    ): Result<ResolvedVideo> =
        withContext(Dispatchers.IO) {
            fromCore({ NativeCore.resolveEmbedJson(embed, quality) }) { data ->
                val url = data.optString("url", "").trim()
                if (url.isEmpty()) {
                    throw IllegalStateException("Video bulunamadı")
                }
                val qualities = mutableListOf<String>()
                data.optJSONArray("qualities")?.let { arr ->
                    for (i in 0 until arr.length()) {
                        val q = arr.optString(i, "").trim()
                        if (q.isNotEmpty()) qualities.add(q)
                    }
                }
                ResolvedVideo(
                    url = url,
                    embed = optStringOrNull(data, "embed"),
                    quality = data.optString("quality", ""),
                    referer = optStringOrNull(data, "referer"),
                    qualities = qualities,
                )
            }
        }

    private fun parseSkipPlan(o: JSONObject): SkipPlan =
        parseSkipPlanJson(o) ?: SkipPlan()

    suspend fun skipPlan(
        title: Title,
        episode: Episode,
        embed: String?,
    ): Result<SkipPlan> =
        withContext(Dispatchers.IO) {
            fromCore({
                NativeCore.skipJson(
                    title.id,
                    episode.episode,
                    episode.season,
                    title.isMovie,
                    embed.orEmpty(),
                )
            }) { data -> parseSkipPlan(data) }
        }

    suspend fun episodeThumbnail(
        title: Title,
        season: Int,
        episode: Int,
    ): Result<String?> =
        withContext(Dispatchers.IO) {
            fromCore({
                NativeCore.episodeThumbnailJson(
                    title.id,
                    episode,
                    season,
                    title.isMovie,
                )
            }) { data -> optStringOrNull(data, "thumbnail") }
        }

    suspend fun discover(page: Int): Result<DiscoverPage> =
        withContext(Dispatchers.IO) {
            fromCore({ NativeCore.discoverJson(page.coerceAtLeast(1)) }) { data ->
                val items = parseTitles(data.optJSONArray("items"))
                DiscoverPage(
                    items = items,
                    total = data.optInt("total", 0),
                    page = data.optInt("page", page),
                    lastPage = data.optInt("lastPage", 1).coerceAtLeast(1),
                )
            }
        }

    suspend fun calendar(fresh: Boolean = false): Result<List<CalendarDay>> =
        withContext(Dispatchers.IO) {
            fromCore({ if (fresh) NativeCore.calendarFreshJson() else NativeCore.calendarJson() }) { data ->
                val arr = data.optJSONArray("days") ?: JSONArray()
                val days = ArrayList<CalendarDay>(arr.length())
                for (i in 0 until arr.length()) {
                    val d = arr.optJSONObject(i) ?: continue
                    val date = d.optString("date", "").trim()
                    val epsArr = d.optJSONArray("episodes") ?: JSONArray()
                    val entries = ArrayList<CalendarEntry>(epsArr.length())
                    for (j in 0 until epsArr.length()) {
                        val e = epsArr.optJSONObject(j) ?: continue
                        val tObj = e.optJSONObject("title") ?: continue
                        val title = runCatching { parseTitle(tObj) }.getOrNull() ?: continue
                        if (title.id == 0L || title.name.isBlank()) continue
                        val aliasesArr = e.optJSONArray("aliases")
                        val aliases = ArrayList<String>(aliasesArr?.length() ?: 0)
                        if (aliasesArr != null) {
                            for (k in 0 until aliasesArr.length()) {
                                val a = aliasesArr.optString(k, "").trim()
                                if (a.isNotEmpty()) aliases.add(a)
                            }
                        }
                        val altArr = e.optJSONArray("altTitleIds")
                        val altIds = ArrayList<Long>(altArr?.length() ?: 0)
                        if (altArr != null) {
                            for (k in 0 until altArr.length()) {
                                val id = altArr.optLong(k, 0L)
                                if (id > 0L) altIds.add(id)
                            }
                        }
                        entries.add(
                            CalendarEntry(
                                title = title,
                                season = e.optInt("season", 1),
                                episode = e.optInt("episode", 0),
                                name = e.optString("name", ""),
                                airDate = e.optString("airDate", ""),
                                description = e.optString("description", ""),
                                poster = optStringOrNull(e, "poster"),
                                aliases = aliases,
                                altTitleIds = altIds,
                            )
                        )
                    }
                    days.add(CalendarDay(date = date, entries = entries))
                }
                days
            }
        }

    suspend fun episodes(title: Title): Result<List<Episode>> =
        withContext(Dispatchers.IO) {
            fromCore({
                NativeCore.episodesJson(title.id, title.seasonCount, title.isMovie)
            }) { data ->
                val arr = data.optJSONArray("episodes") ?: JSONArray()
                val out = ArrayList<Episode>(arr.length())
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val season = o.optInt("season", 1)
                    val ep = o.optInt("episode", 0)
                    if (ep <= 0) continue
                    out.add(
                        Episode(
                            season = season,
                            episode = ep,
                            name = o.optString("name", "Bölüm $ep"),
                            thumbnail = optThumbnailOrNull(o, "thumbnail"),
                        )
                    )
                }
                out
            }
        }
}
