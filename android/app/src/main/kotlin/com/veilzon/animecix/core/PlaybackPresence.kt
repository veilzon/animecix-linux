package com.veilzon.animecix.core

import org.json.JSONObject

/**
 * Telefonda o an oynatılan bölümün masaüstüne eşitlenen özeti.
 * Masaüstü Discord Rich Presence'i bu bilgiyi telefon oynatımı olarak gösterir.
 */
object PlaybackPresence {
    @Volatile
    private var current: JSONObject? = null

    fun show(
        title: Title,
        episode: Episode,
        positionMs: Long = 0L,
        durationMs: Long = 0L,
    ) {
        if (title.id == 0L || title.name.isBlank()) return
        current =
            JSONObject().apply {
                put("titleId", title.id)
                put("title", title.name)
                put("season", episode.season)
                put("episode", episode.episode)
                put("episodeName", episode.displayTitle())
                put("isMovie", title.isMovie)
                put("image", title.backdrop ?: title.poster ?: JSONObject.NULL)
                put("positionMs", positionMs)
                put("durationMs", durationMs)
            }
    }

    fun clear() {
        current = null
    }

    fun current(): JSONObject? = current
}
