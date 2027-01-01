package com.veilzon.animecix.core

import org.json.JSONObject

data class SkipSong(
    val title: String,
    val artist: String,
    val url: String?,
) {
    val displayLine: String
        get() = listOf(title, artist).filter { it.isNotBlank() }.joinToString(" — ")
}

data class SkipPlan(
    val introFrom: Double? = null,
    val introTo: Double? = null,
    val outroFrom: Double? = null,
    val outroTo: Double? = null,
    val openingSong: SkipSong? = null,
    val endingSong: SkipSong? = null,
) {
    val hasTimes: Boolean
        get() =
            (introFrom != null && introTo != null) ||
                (outroFrom != null && outroTo != null)

    val hasContent: Boolean
        get() = hasTimes || openingSong != null || endingSong != null
}

data class ChapterPoint(val title: String, val startSeconds: Double)

data class ChapterSkipPlan(val times: SkipPlan, val named: Boolean)

enum class SkipKind {
    Intro,
    Outro,
}

data class SkipTarget(val kind: SkipKind, val targetSeconds: Double)

private data class ChapterMark(val title: String, val start: Double, val end: Double)

private fun chapterName(title: String): String =
    title.lowercase().filter { it.isLetterOrDigit() }

private fun hasOpName(title: String): Boolean {
    val n = chapterName(title)
    return n == "op" ||
        n.contains("opening") ||
        n.contains("intro") ||
        n.contains("acilis") ||
        n.contains("オープニング")
}

private fun hasEdName(title: String): Boolean {
    val n = chapterName(title)
    return n == "ed" ||
        n.contains("ending") ||
        n.contains("outro") ||
        n.contains("kapanis") ||
        n.contains("エンディング")
}

private fun rangeOk(start: Double, end: Double): Boolean =
    start >= 0.0 && end > start && end - start >= 5.0

/**
 * MKV chapter listesinden OP/ED çıkarır. VeilzonSubs dosyalarında isimli
 * chapter yoksa 2. chapter ~90 sn OP, sondan önceki ~90 sn ED deseni kullanılır.
 */
fun chapterSkipPlan(chapters: List<ChapterPoint>, duration: Double): ChapterSkipPlan? {
    if (chapters.size < 3 || !(duration > 0.0)) return null
    val sorted = chapters.sortedBy { it.startSeconds }
    val marks =
        sorted.mapIndexed { index, c ->
            val start = c.startSeconds.coerceAtLeast(0.0)
            val end = (sorted.getOrNull(index + 1)?.startSeconds ?: duration).coerceAtLeast(start)
            ChapterMark(c.title, start, end)
        }
    val namedOp = marks.firstOrNull { hasOpName(it.title) && rangeOk(it.start, it.end) }
    val namedEd = marks.asReversed().firstOrNull { hasEdName(it.title) && rangeOk(it.start, it.end) }
    val named = namedOp != null || namedEd != null

    var op: Pair<Double, Double>? =
        if (namedOp != null) namedOp.start to namedOp.end else null
    var ed: Pair<Double, Double>? =
        if (namedEd != null) namedEd.start to namedEd.end else null

    if (op == null && ed == null) {
        val posOp =
            marks.withIndex().firstOrNull { (index, mark) ->
                val len = mark.end - mark.start
                index >= 1 &&
                    len in 60.0..120.0 &&
                    mark.start < duration * 0.25 &&
                    mark.start < duration * 0.5
            }?.value
        val posEd =
            marks.asReversed().firstOrNull { mark ->
                val len = mark.end - mark.start
                mark.start > duration * 0.70 && len in 60.0..120.0
            }
        if (posOp != null && posEd != null && posEd.start > posOp.end) {
            op = posOp.start to posOp.end
            ed = posEd.start to posEd.end
        } else {
            op = namedOp?.let { it.start to it.end }
            ed = namedEd?.let { it.start to it.end }
        }
    }

    if (op == null && ed == null) return null
    val times =
        SkipPlan(
            introFrom = op?.first,
            introTo = op?.second,
            outroFrom = ed?.first,
            outroTo = ed?.second,
        )
    return ChapterSkipPlan(times = times, named = named)
}

fun mergeSkipPlans(
    api: SkipPlan?,
    chapter: ChapterSkipPlan?,
    durationSeconds: Double = 0.0,
): SkipPlan? {
    if (api == null && chapter == null) return null
    if (api == null) return chapter?.times
    val usableApi =
        if (durationSeconds > 60.0) {
            val introOk =
                api.introFrom == null ||
                    api.introTo == null ||
                    api.introFrom <= durationSeconds * 0.45
            val outroOk =
                api.outroFrom == null ||
                    api.outroTo == null ||
                    api.outroFrom >= durationSeconds * 0.45
            api.copy(
                introFrom = api.introFrom.takeIf { introOk },
                introTo = api.introTo.takeIf { introOk },
                outroFrom = api.outroFrom.takeIf { outroOk },
                outroTo = api.outroTo.takeIf { outroOk },
            )
        } else {
            api
        }
    if (chapter == null) return usableApi
    val chapterTimes = chapter.times
    val base =
        if (chapter.named) {
            chapterTimes
        } else {
            usableApi
        }
    val fallback =
        if (chapter.named) {
            usableApi
        } else {
            chapterTimes
        }
    val useBaseIntro = base.introFrom != null && base.introTo != null
    val introFrom = if (useBaseIntro) base.introFrom else fallback.introFrom
    val introTo = if (useBaseIntro) base.introTo else fallback.introTo
    val useBaseOutro = base.outroFrom != null && base.outroTo != null
    val outroFrom = if (useBaseOutro) base.outroFrom else fallback.outroFrom
    val outroTo = if (useBaseOutro) base.outroTo else fallback.outroTo
    return SkipPlan(
        introFrom = introFrom,
        introTo = introTo,
        outroFrom = outroFrom,
        outroTo = outroTo,
        openingSong = usableApi.openingSong,
        endingSong = usableApi.endingSong,
    )
}

fun skipTarget(
    plan: SkipPlan?,
    positionSeconds: Double,
    introDone: Boolean,
    outroDone: Boolean,
): SkipTarget? {
    if (plan == null) return null
    val opStart = plan.introFrom
    val opEnd = plan.introTo
    if (!introDone && opStart != null && opEnd != null) {
        if (positionSeconds >= opStart - 1.5 && positionSeconds < opEnd) {
            return SkipTarget(SkipKind.Intro, opEnd)
        }
    }
    val edStart = plan.outroFrom
    val edEnd = plan.outroTo
    if (!outroDone && edStart != null && edEnd != null) {
        if (positionSeconds >= edStart - 1.5 && positionSeconds < edEnd) {
            return SkipTarget(SkipKind.Outro, edEnd)
        }
    }
    return null
}

/** 0..1: oynatılan konumun ötesinde mpv'nin indirdiği kısım. */
fun bufferFraction(positionSeconds: Double, cacheTimeSeconds: Double?, durationSeconds: Double): Float {
    if (!(durationSeconds > 0.0) || cacheTimeSeconds == null || !cacheTimeSeconds.isFinite()) {
        return 0f
    }
    val end = maxOf(cacheTimeSeconds, positionSeconds, 0.0)
    return (end / durationSeconds).coerceIn(0.0, 1.0).toFloat()
}

private fun skipJsonDouble(o: JSONObject, key: String): Double? {
    if (!o.has(key) || o.isNull(key)) return null
    val value = o.optDouble(key, Double.NaN)
    return value.takeIf { !it.isNaN() }
}

private fun skipJsonString(o: JSONObject, key: String): String? {
    if (!o.has(key) || o.isNull(key)) return null
    return o.optString(key, "").trim().ifEmpty { null }
}

private fun parseSkipSongJson(o: JSONObject?): SkipSong? {
    if (o == null) return null
    val title = o.optString("title", "").trim()
    val artist = o.optString("artist", "").trim()
    if (title.isEmpty() && artist.isEmpty()) return null
    return SkipSong(title = title, artist = artist, url = skipJsonString(o, "url"))
}

fun parseSkipPlanJson(o: JSONObject?): SkipPlan? {
    if (o == null) return null
    val introFrom = skipJsonDouble(o, "introFrom")
    val introTo = skipJsonDouble(o, "introTo")
    val outroFrom = skipJsonDouble(o, "outroFrom")
    val outroTo = skipJsonDouble(o, "outroTo")
    val plan =
        SkipPlan(
            introFrom = introFrom.takeIf { introTo != null && it != null },
            introTo = introTo.takeIf { introFrom != null && it != null },
            outroFrom = outroFrom.takeIf { outroTo != null && it != null },
            outroTo = outroTo.takeIf { outroFrom != null && it != null },
            openingSong = parseSkipSongJson(o.optJSONObject("openingSong")),
            endingSong = parseSkipSongJson(o.optJSONObject("endingSong")),
        )
    return plan.takeIf { it.hasContent }
}

private fun skipSongToJson(song: SkipSong): JSONObject =
    JSONObject().apply {
        put("title", song.title)
        put("artist", song.artist)
        put("url", song.url ?: JSONObject.NULL)
    }

fun skipPlanToJson(plan: SkipPlan): JSONObject =
    JSONObject().apply {
        put("introFrom", plan.introFrom ?: JSONObject.NULL)
        put("introTo", plan.introTo ?: JSONObject.NULL)
        put("outroFrom", plan.outroFrom ?: JSONObject.NULL)
        put("outroTo", plan.outroTo ?: JSONObject.NULL)
        put("openingSong", plan.openingSong?.let { skipSongToJson(it) } ?: JSONObject.NULL)
        put("endingSong", plan.endingSong?.let { skipSongToJson(it) } ?: JSONObject.NULL)
    }
