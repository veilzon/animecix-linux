package com.veilzon.animecix.core

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import org.json.JSONArray
import org.json.JSONObject

data class MarathonItem(
    val title: Title,
    val completed: Boolean = false,
    val addedAt: Long = 0L,
    val updatedAt: Long = 0L,
)

/**
 * Cihazda yerel kitaplık: favoriler ve izleme maratonu (başlık düzeyinde).
 * Maraton sıralı bir listedir; tamamlandı işareti, sıralama ve silme desteklenir.
 */
object LibraryStore {
    private const val PREFS = "animecix_library"
    private const val KEY_FAVORITES = "favorites"
    private const val KEY_MARATHON = "marathon"
    private const val KEY_FAV_TIMES = "fav_times"
    private const val KEY_FAV_TOMB = "fav_tomb"
    private const val KEY_FAV_CLEARED = "fav_cleared"
    private const val KEY_MAR_TOMB = "mar_tomb"
    private const val KEY_MAR_CLEARED = "mar_cleared"
    private const val KEY_MAR_ORDER_TS = "mar_order_ts"

    private fun normalizeMs(v: Long): Long {
        if (v <= 0L) return 0L
        if (v <= 1_000_000_000L) return v
        var x = v
        while (x > 100_000_000_000_000L) x /= 1000L
        if (x < 100_000_000_000L) x *= 1000L
        return x
    }

    private fun normalizeSec(v: Long): Long {
        if (v <= 0L) return 0L
        var x = v
        while (x > 100_000_000_000L) x /= 1000L
        return x
    }

    private fun itemMs(item: MarathonItem): Long {
        val added = normalizeSec(item.addedAt)
        val raw = if (item.updatedAt > 0L) item.updatedAt else added * 1000L
        return normalizeMs(raw)
    }

    private var prefs: SharedPreferences? = null
    private var favoritesCache: MutableList<Title>? = null
    private var marathonCache: MutableList<MarathonItem>? = null
    private val favoriteTimes = mutableMapOf<Long, Long>()
    private val favoriteTombstones = mutableMapOf<Long, Long>()
    private var favoriteClearedAt = 0L
    private val marathonTombstones = mutableMapOf<Long, Long>()
    private var marathonClearedAt = 0L
    private var marathonOrderUpdatedAt = 0L

    var revision by mutableIntStateOf(0)
        private set

    fun init(context: Context) {
        if (prefs == null) {
            val p =
                context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            prefs = p
            favoritesCache = loadFavorites(p)
            marathonCache = loadMarathon(p)
            loadMeta(p)
        }
    }

    private fun loadJsonMap(p: SharedPreferences, key: String): MutableMap<Long, Long> {
        val out = mutableMapOf<Long, Long>()
        val raw = p.getString(key, null) ?: return out
        runCatching {
            val o = JSONObject(raw)
            val keys = o.keys()
            while (keys.hasNext()) {
                val k = keys.next().toLongOrNull() ?: continue
                val ts = o.optLong(k.toString(), 0L)
                if (ts > 0L) out[k] = ts
            }
        }
        return out
    }

    private fun loadMeta(p: SharedPreferences) {
        favoriteTimes.clear()
        loadJsonMap(p, KEY_FAV_TIMES).forEach { (k, v) ->
            favoriteTimes[k] = normalizeMs(v)
        }
        favoriteTombstones.clear()
        loadJsonMap(p, KEY_FAV_TOMB).forEach { (k, v) ->
            favoriteTombstones[k] = normalizeMs(v)
        }
        // Küresel temizleme zamanı eşitlemede kullanılmıyor; eski kalıntıyı sıfırla.
        favoriteClearedAt = 0L
        marathonTombstones.clear()
        loadJsonMap(p, KEY_MAR_TOMB).forEach { (k, v) ->
            marathonTombstones[k] = normalizeMs(v)
        }
        marathonClearedAt = 0L
        marathonOrderUpdatedAt = normalizeMs(p.getLong(KEY_MAR_ORDER_TS, 0L))
    }

    private fun ensureLoaded(): Pair<MutableList<Title>, MutableList<MarathonItem>> {
        val p = prefs
        if (favoritesCache == null) favoritesCache = p?.let { loadFavorites(it) } ?: mutableListOf()
        if (marathonCache == null) marathonCache = p?.let { loadMarathon(it) } ?: mutableListOf()
        return favoritesCache!! to marathonCache!!
    }

    private fun loadFavorites(p: SharedPreferences): MutableList<Title> {
        val out = mutableListOf<Title>()
        val raw = p.getString(KEY_FAVORITES, null) ?: return out
        runCatching {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                // Eski biçim doğrudan Title; yeni biçim sarmalayıcı olabilir.
                val titleObj = o.optJSONObject("title") ?: o
                val t = titleFromJson(titleObj) ?: continue
                if (t.id != 0L && out.none { it.id == t.id }) out.add(t)
            }
        }
        return out
    }

    private fun loadMarathon(p: SharedPreferences): MutableList<MarathonItem> {
        val out = mutableListOf<MarathonItem>()
        val raw = p.getString(KEY_MARATHON, null) ?: return out
        runCatching {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                val wrapped = o.optJSONObject("title")
                val title = titleFromJson(wrapped ?: o) ?: continue
                if (title.id == 0L || out.any { it.title.id == title.id }) continue
                val rawAdded = if (wrapped != null) o.optLong("addedAt", 0L) else 0L
                val addedAt = normalizeSec(rawAdded)
                val rawUpdated =
                    if (wrapped != null) o.optLong("updatedAt", 0L) else 0L
                val updatedAt =
                    normalizeMs(if (rawUpdated > 0L) rawUpdated else addedAt * 1000L)
                out.add(
                    MarathonItem(
                        title = title,
                        completed = if (wrapped != null) o.optBoolean("completed", false) else false,
                        addedAt = addedAt,
                        updatedAt = updatedAt,
                    )
                )
            }
        }
        return out
    }

    private fun mapToJson(map: Map<Long, Long>): String {
        val o = JSONObject()
        map.forEach { (k, v) -> o.put(k.toString(), v) }
        return o.toString()
    }

    private fun persist() {
        val p = prefs ?: return
        val favs = favoritesCache ?: return
        val favArr = JSONArray()
        favs.forEach { favArr.put(titleToJson(it)) }
        val marArr = JSONArray()
        marathonCache?.forEach { item ->
            marArr.put(
                JSONObject().apply {
                    put("title", titleToJson(item.title))
                    put("completed", item.completed)
                    put("addedAt", item.addedAt)
                    put("updatedAt", item.updatedAt)
                }
            )
        }
        p.edit()
            .putString(KEY_FAVORITES, favArr.toString())
            .putString(KEY_MARATHON, marArr.toString())
            .putString(KEY_FAV_TIMES, mapToJson(favoriteTimes))
            .putString(KEY_FAV_TOMB, mapToJson(favoriteTombstones))
            .putLong(KEY_FAV_CLEARED, favoriteClearedAt)
            .putString(KEY_MAR_TOMB, mapToJson(marathonTombstones))
            .putLong(KEY_MAR_CLEARED, marathonClearedAt)
            .putLong(KEY_MAR_ORDER_TS, marathonOrderUpdatedAt)
            .apply()
    }

    private fun observeRevision() {
        if (revision < 0) Unit
    }

    fun favorites(): List<Title> {
        observeRevision()
        ensureLoaded()
        return favoritesCache?.toList().orEmpty()
    }

    fun marathonItems(): List<MarathonItem> {
        observeRevision()
        ensureLoaded()
        return marathonCache?.toList().orEmpty()
    }

    fun marathon(): List<Title> = marathonItems().map { it.title }

    fun isFavorite(titleId: Long): Boolean {
        observeRevision()
        ensureLoaded()
        return favoritesCache?.any { it.id == titleId } == true
    }

    fun isInMarathon(titleId: Long): Boolean {
        observeRevision()
        ensureLoaded()
        return marathonCache?.any { it.title.id == titleId } == true
    }

    fun toggleFavorite(title: Title): Boolean {
        val (list, _) = ensureLoaded()
        val idx = list.indexOfFirst { it.id == title.id }
        val now = System.currentTimeMillis()
        val added: Boolean
        if (idx >= 0) {
            list.removeAt(idx)
            val ts = maxOf(now, normalizeMs(favoriteTimes[title.id] ?: 0L) + 1L)
            favoriteTimes.remove(title.id)
            favoriteTombstones[title.id] =
                maxOf(favoriteTombstones[title.id] ?: 0L, ts)
            added = false
        } else {
            list.add(0, title)
            favoriteTimes[title.id] = now
            favoriteTombstones.remove(title.id)
            added = true
        }
        persist()
        revision++
        return added
    }

    fun toggleMarathon(title: Title): Boolean {
        val (_, list) = ensureLoaded()
        val idx = list.indexOfFirst { it.title.id == title.id }
        val now = System.currentTimeMillis()
        val added: Boolean
        if (idx >= 0) {
            val removed = list.removeAt(idx)
            val ts = maxOf(now, itemMs(removed) + 1L)
            marathonTombstones[title.id] =
                maxOf(marathonTombstones[title.id] ?: 0L, ts)
            added = false
        } else {
            list.add(
                MarathonItem(
                    title = title,
                    completed = false,
                    addedAt = now / 1000L,
                    updatedAt = now,
                )
            )
            marathonTombstones.remove(title.id)
            added = true
        }
        marathonOrderUpdatedAt = now
        persist()
        revision++
        return added
    }

    fun removeFavorite(titleId: Long) {
        val (list, _) = ensureLoaded()
        val removed = list.removeAll { it.id == titleId }
        if (removed) {
            val ts =
                maxOf(
                    System.currentTimeMillis(),
                    normalizeMs(favoriteTimes[titleId] ?: 0L) + 1L,
                )
            favoriteTimes.remove(titleId)
            favoriteTombstones[titleId] =
                maxOf(favoriteTombstones[titleId] ?: 0L, ts)
            persist()
            revision++
        }
    }

    fun clearFavorites() {
        val (list, _) = ensureLoaded()
        if (list.isEmpty()) return
        val now = System.currentTimeMillis()
        list.forEach { t ->
            val ts = maxOf(now, normalizeMs(favoriteTimes[t.id] ?: 0L) + 1L)
            favoriteTombstones[t.id] = maxOf(favoriteTombstones[t.id] ?: 0L, ts)
        }
        list.clear()
        favoriteTimes.clear()
        favoriteClearedAt = 0L
        persist()
        revision++
    }

    fun removeMarathon(titleId: Long) {
        val (_, list) = ensureLoaded()
        val idx = list.indexOfFirst { it.title.id == titleId }
        if (idx >= 0) {
            val removed = list.removeAt(idx)
            val now = System.currentTimeMillis()
            val tombTs = maxOf(now, itemMs(removed) + 1L)
            marathonTombstones[titleId] = tombTs
            marathonOrderUpdatedAt = tombTs
            persist()
            revision++
        }
    }

    fun clearMarathon() {
        val (_, list) = ensureLoaded()
        if (list.isEmpty()) return
        val now = System.currentTimeMillis()
        var maxTs = now
        list.forEach { item ->
            val ts = maxOf(now, itemMs(item) + 1L)
            maxTs = maxOf(maxTs, ts)
            marathonTombstones[item.title.id] =
                maxOf(marathonTombstones[item.title.id] ?: 0L, ts)
        }
        list.clear()
        marathonClearedAt = 0L
        marathonOrderUpdatedAt = maxTs
        persist()
        revision++
    }

    fun setMarathonCompleted(titleId: Long, done: Boolean) {
        val (_, list) = ensureLoaded()
        val idx = list.indexOfFirst { it.title.id == titleId }
        if (idx < 0) return
        if (list[idx].completed != done) {
            val ts = maxOf(System.currentTimeMillis(), itemMs(list[idx]) + 1L)
            list[idx] = list[idx].copy(completed = done, updatedAt = ts)
            persist()
            revision++
        }
    }

    /**
     * Görünür listedeki komşusuna göre yukarı/aşağı taşır. `visibleIds`,
     * arama filtrelenmiş olsa bile doğru komşuyu bulmayı sağlar.
     */
    fun moveMarathonVisible(titleId: Long, delta: Int, visibleIds: List<Long>): Boolean {
        val (_, list) = ensureLoaded()
        val visibleIdx = visibleIds.indexOf(titleId)
        if (visibleIdx < 0) return false
        val targetIdxInVisible = visibleIdx + delta
        if (targetIdxInVisible !in visibleIds.indices) return false
        val neighborId = visibleIds[targetIdxInVisible]
        val from = list.indexOfFirst { it.title.id == titleId }
        val to = list.indexOfFirst { it.title.id == neighborId }
        if (from < 0 || to < 0 || from == to) return false
        val moved = list.removeAt(from)
        list.add(to, moved)
        marathonOrderUpdatedAt = System.currentTimeMillis()
        persist()
        revision++
        return true
    }

    /** Sürüklenen yapımı hedef yapımın bulunduğu konuma taşır (filtreli liste uyumlu). */
    fun moveMarathonRelative(titleId: Long, targetTitleId: Long): Boolean {
        val (_, list) = ensureLoaded()
        if (titleId == targetTitleId) return false
        val from = list.indexOfFirst { it.title.id == titleId }
        val target = list.indexOfFirst { it.title.id == targetTitleId }
        if (from < 0 || target < 0) return false
        val item = list.removeAt(from)
        val insertAt = target.coerceIn(0, list.size)
        list.add(insertAt, item)
        marathonOrderUpdatedAt = System.currentTimeMillis()
        persist()
        revision++
        return true
    }

    fun moveMarathonUp(titleId: Long): Boolean {
        val (_, list) = ensureLoaded()
        val idx = list.indexOfFirst { it.title.id == titleId }
        if (idx <= 0) return false
        val item = list.removeAt(idx)
        list.add(idx - 1, item)
        marathonOrderUpdatedAt = System.currentTimeMillis()
        persist()
        revision++
        return true
    }

    fun moveMarathonDown(titleId: Long): Boolean {
        val (_, list) = ensureLoaded()
        val idx = list.indexOfFirst { it.title.id == titleId }
        if (idx < 0 || idx >= list.lastIndex) return false
        val item = list.removeAt(idx)
        list.add(idx + 1, item)
        marathonOrderUpdatedAt = System.currentTimeMillis()
        persist()
        revision++
        return true
    }

    /** QR eşitleme: favori ve maraton kayıtlarını silme bilgileriyle dışa aktarır. */
    fun exportSync(): JSONObject {
        val (favs, mars) = ensureLoaded()
        val favCleared = 0L
        val favArr = JSONArray()
        favs.forEach { t ->
            favArr.put(
                JSONObject().apply {
                    put("id", t.id)
                    put("title", titleToJson(t))
                    put("updatedAt", normalizeMs(favoriteTimes[t.id] ?: 0L))
                    put("removed", false)
                }
            )
        }
        favoriteTombstones.forEach { (id, ts) ->
            val t = normalizeMs(ts)
            if (favs.none { it.id == id } && t > favCleared) {
                favArr.put(
                    JSONObject().apply {
                        put("id", id)
                        put("updatedAt", t)
                        put("removed", true)
                    }
                )
            }
        }
        val marCleared = 0L
        val marArr = JSONArray()
        mars.forEach { item ->
            marArr.put(
                JSONObject().apply {
                    put("id", item.title.id)
                    put("title", titleToJson(item.title))
                    put("completed", item.completed)
                    put("addedAt", normalizeSec(item.addedAt))
                    put("updatedAt", itemMs(item))
                    put("removed", false)
                }
            )
        }
        marathonTombstones.forEach { (id, ts) ->
            val t = normalizeMs(ts)
            if (mars.none { it.title.id == id } && t > marCleared) {
                marArr.put(
                    JSONObject().apply {
                        put("id", id)
                        put("updatedAt", t)
                        put("removed", true)
                    }
                )
            }
        }
        val order = JSONArray()
        mars.forEach { order.put(it.title.id) }
        return JSONObject().apply {
            put("favorites", favArr)
            put("favoritesClearedAt", favCleared)
            put("marathon", marArr)
            put("marathonClearedAt", marCleared)
            put("marathonOrder", order)
            put("marathonOrderUpdatedAt", normalizeMs(marathonOrderUpdatedAt))
        }
    }

    /** Sunucudan dönen birleştirilmiş kitaplık verisini uygular. */
    fun applySync(lib: JSONObject): Boolean {
        val (curFavs, curMars) = ensureLoaded()
        val oldFavs = curFavs.toList()
        val oldMars = curMars.toList()
        val oldFavTimes = favoriteTimes.toMap()
        val oldFavTomb = favoriteTombstones.toMap()
        val oldFavCleared = favoriteClearedAt
        val oldMarTomb = marathonTombstones.toMap()
        val oldMarCleared = marathonClearedAt
        val oldOrderTs = marathonOrderUpdatedAt

        // Favoriler
        val mergedFavCleared = 0L
        val favMap = LinkedHashMap<Long, Pair<Title, Long>>()
        curFavs.forEach { t -> favMap[t.id] = t to (favoriteTimes[t.id] ?: 0L) }
        val favTomb = favoriteTombstones.toMutableMap()
        val remoteFavs = lib.optJSONArray("favorites") ?: JSONArray()
        for (i in 0 until remoteFavs.length()) {
            val o = remoteFavs.optJSONObject(i) ?: continue
            val id = o.optLong("id", 0L)
            if (id == 0L) continue
            val ts = normalizeMs(o.optLong("updatedAt", 0L))
            if (o.optBoolean("removed", false)) {
                if (ts > mergedFavCleared) favTomb[id] = maxOf(favTomb[id] ?: 0L, ts)
                continue
            }
            if (ts <= 0L) continue
            val local = favMap[id]
            if (local != null && local.second >= ts) continue
            val title = runCatching { parseTitle(o.optJSONObject("title") ?: JSONObject()) }.getOrNull() ?: continue
            favMap[id] = title to ts
        }
        val favKeys = favMap.keys.toList()
        for (id in favKeys) {
            val (_, ts) = favMap[id] ?: continue
            val tomb = favTomb[id] ?: 0L
            if (tomb >= ts) {
                favMap.remove(id)
                favTomb.remove(id)
            }
        }
        // clearedAt filtresi yok; yalnızca kayıt bazlı silmeler geçerli.
        val newFavs = mutableListOf<Title>()
        curFavs.forEach { t -> favMap[t.id]?.let { newFavs.add(it.first) } }
        favMap.forEach { (id, pair) ->
            if (newFavs.none { it.id == id }) newFavs.add(pair.first)
        }

        // Maraton
        val mergedMarCleared = 0L
        val marMap = LinkedHashMap<Long, Pair<MarathonItem, Long>>()
        curMars.forEach { item ->
            marMap[item.title.id] = item to itemMs(item)
        }
        val marTomb = marathonTombstones.toMutableMap()
        val remoteMars = lib.optJSONArray("marathon") ?: JSONArray()
        for (i in 0 until remoteMars.length()) {
            val o = remoteMars.optJSONObject(i) ?: continue
            val id = o.optLong("id", 0L)
            if (id == 0L) continue
            val ts = normalizeMs(o.optLong("updatedAt", 0L))
            if (o.optBoolean("removed", false)) {
                if (ts > mergedMarCleared) marTomb[id] = maxOf(marTomb[id] ?: 0L, ts)
                continue
            }
            if (ts <= 0L) continue
            val local = marMap[id]
            if (local != null && local.second > ts) continue
            val title = runCatching { parseTitle(o.optJSONObject("title") ?: JSONObject()) }.getOrNull() ?: continue
            val item =
                MarathonItem(
                    title = title,
                    completed = o.optBoolean("completed", false),
                    addedAt = normalizeSec(o.optLong("addedAt", 0L)),
                    updatedAt = ts,
                )
            marMap[id] = item to ts
        }
        val marKeys = marMap.keys.toList()
        for (id in marKeys) {
            val (_, ts) = marMap[id] ?: continue
            val tomb = marTomb[id] ?: 0L
            if (tomb >= ts) {
                marMap.remove(id)
                marTomb.remove(id)
            }
        }

        val remoteOrderArr = lib.optJSONArray("marathonOrder")
        val remoteOrderTs = normalizeMs(lib.optLong("marathonOrderUpdatedAt", 0L))
        val newOrderTs = maxOf(normalizeMs(marathonOrderUpdatedAt), remoteOrderTs)
        val orderIds = mutableListOf<Long>()
        if (remoteOrderArr != null && remoteOrderTs > normalizeMs(marathonOrderUpdatedAt)) {
            for (i in 0 until remoteOrderArr.length()) {
                val id = remoteOrderArr.optLong(i, 0L)
                if (id != 0L && marMap.containsKey(id) && id !in orderIds) orderIds.add(id)
            }
        } else {
            curMars.forEach { item ->
                val id = item.title.id
                if (marMap.containsKey(id) && id !in orderIds) orderIds.add(id)
            }
        }
        marMap.keys.sortedBy { marMap[it]?.first?.addedAt ?: 0L }.forEach { id ->
            if (id !in orderIds) orderIds.add(id)
        }
        val newMars = orderIds.mapNotNull { id -> marMap[id]?.first }

        val newFavTimes = mutableMapOf<Long, Long>()
        newFavs.forEach { t -> favMap[t.id]?.let { newFavTimes[t.id] = it.second } }
        val favChanged =
            oldFavs != newFavs ||
                oldFavTimes != newFavTimes ||
                oldFavTomb != favTomb ||
                oldFavCleared != mergedFavCleared
        val marChanged =
            oldMars != newMars ||
                oldMarTomb != marTomb ||
                oldMarCleared != mergedMarCleared ||
                oldOrderTs != newOrderTs
        // Uygula
        curFavs.clear()
        curFavs.addAll(newFavs)
        favoriteTimes.clear()
        favoriteTimes.putAll(newFavTimes)
        favoriteTombstones.clear()
        favoriteTombstones.putAll(favTomb)
        favoriteClearedAt = 0L
        curMars.clear()
        curMars.addAll(newMars)
        marathonTombstones.clear()
        marathonTombstones.putAll(marTomb)
        marathonClearedAt = 0L
        marathonOrderUpdatedAt = newOrderTs
        val changed = favChanged || marChanged
        if (changed) {
            persist()
            revision++
        }
        return changed
    }
}
