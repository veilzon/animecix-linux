@file:OptIn(
    androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class,
    androidx.compose.material3.ExperimentalMaterial3Api::class,
)

package com.veilzon.animecix

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.veilzon.animecix.core.LibraryStore
import com.veilzon.animecix.core.SettingsStore
import com.veilzon.animecix.core.SyncEngine
import com.veilzon.animecix.core.SyncStore
import com.veilzon.animecix.core.WatchStore
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import org.json.JSONObject

private data class SettingOption(val value: String, val label: String)

private data class SettingField(
    val key: String,
    val title: String,
    val description: String,
    val kind: String,
    val default: Any?,
    val options: List<SettingOption>,
    val min: Double?,
    val max: Double?,
    val step: Double?,
    val unit: String?,
)

private data class SettingGroup(val title: String, val fields: List<SettingField>)

private fun parseSchema(raw: JSONObject): List<SettingGroup> {
    val groupsArr = raw.optJSONArray("groups") ?: return emptyList()
    val out = ArrayList<SettingGroup>(groupsArr.length())
    for (i in 0 until groupsArr.length()) {
        val g = groupsArr.optJSONObject(i) ?: continue
        val fieldsArr = g.optJSONArray("settings") ?: continue
        val fields = ArrayList<SettingField>(fieldsArr.length())
        for (j in 0 until fieldsArr.length()) {
            val f = fieldsArr.optJSONObject(j) ?: continue
            val key = f.optString("key", "")
            if (key.isEmpty()) continue
            val options = ArrayList<SettingOption>()
            f.optJSONArray("options")?.let { opts ->
                for (k in 0 until opts.length()) {
                    val o = opts.optJSONObject(k) ?: continue
                    options.add(
                        SettingOption(
                            value = o.optString("value", ""),
                            label = o.optString("label", ""),
                        )
                    )
                }
            }
            val default: Any? =
                if (!f.has("default") || f.isNull("default")) null else f.opt("default")
            fields.add(
                SettingField(
                    key = key,
                    title = f.optString("title", key),
                    description = f.optString("description", ""),
                    kind = f.optString("kind", "text"),
                    default = default,
                    options = options,
                    min = if (f.has("min") && !f.isNull("min")) f.optDouble("min") else null,
                    max = if (f.has("max") && !f.isNull("max")) f.optDouble("max") else null,
                    step = if (f.has("step") && !f.isNull("step")) f.optDouble("step") else null,
                    unit = if (f.has("unit") && !f.isNull("unit")) f.optString("unit") else null,
                )
            )
        }
        if (fields.isNotEmpty()) out.add(SettingGroup(g.optString("title", "Ayarlar"), fields))
    }
    return out
}

@Composable
internal fun SettingsScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val groups = remember { parseSchema(SettingsStore.schema()) }
    var query by remember { mutableStateOf("") }
    var resetTick by remember { mutableIntStateOf(0) }
    var scanMessage by remember { mutableStateOf<String?>(null) }
    var scanOpen by remember { mutableStateOf(false) }
    val revision = SettingsStore.revision
    val syncRevision = SyncStore.revision
    val paired = remember(syncRevision) { SyncStore.isPaired() }
    val statusText = remember(syncRevision) {
        if (!SyncStore.isPaired()) {
            "Masaüstündeki QR kodu okutarak eşleştir"
        } else if (SyncStore.lastSyncAt() > 0L) {
            "Son eşitleme: ${formatSyncTime(SyncStore.lastSyncAt())}"
        } else {
            SyncStore.lastStatus().ifBlank { "Bağlantı bekleniyor" }
        }
    }
    val q = query.trim().lowercase()
    val filtered =
        remember(groups, q) {
            if (q.isEmpty()) groups
            else {
                groups.mapNotNull { group ->
                    if (group.title.lowercase().contains(q)) group
                    else {
                        val matched =
                            group.fields.filter { f ->
                                f.title.lowercase().contains(q) ||
                                    f.description.lowercase().contains(q)
                            }
                        if (matched.isEmpty()) null else group.copy(fields = matched)
                    }
                }
            }
        }
    val count = filtered.sumOf { it.fields.size }
    val syncMatches = q.isEmpty() || "eşitleme cihaz qr telefon".contains(q)
    val dataMatches = q.isEmpty() || "veri geçmiş favori maraton sıfırla temizle".contains(q)
    val totalMatches =
        count +
            (if (q.isNotEmpty() && syncMatches) 1 else 0) +
            (if (q.isNotEmpty() && dataMatches) 1 else 0)

    val notificationPermissionLauncher =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    val handleQrScanned: (String) -> String? = { contents ->
        val pairedResult = SyncStore.pair(contents)
        if (pairedResult.isSuccess) {
            scanMessage = null
            scanOpen = false
            if (
                Build.VERSION.SDK_INT >= 33 &&
                    context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) !=
                        PackageManager.PERMISSION_GRANTED
            ) {
                runCatching {
                    notificationPermissionLauncher.launch(
                        Manifest.permission.POST_NOTIFICATIONS
                    )
                }
            }
            SyncService.start(context)
            null
        } else {
            pairedResult.exceptionOrNull()?.message ?: "QR kod okunamadı"
        }
    }
    val cameraPermissionLauncher =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) scanOpen = true
            else scanMessage = "QR kodu okutmak için kamera izni gerekli"
        }
    val launchScanner: () -> Unit = {
        if (
            context.checkSelfPermission(Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED
        ) {
            scanOpen = true
        } else {
            cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }
    BackHandler(enabled = !scanOpen) { onBack() }

    if (scanOpen) {
        QrScannerScreen(
            onBack = { scanOpen = false },
            onScanned = handleQrScanned,
        )
    } else {
        Surface(
            modifier = Modifier.fillMaxSize(),
        color = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(
            modifier =
                Modifier.fillMaxSize()
                    .statusBarsPadding()
                    .navigationBarsPadding()
        ) {
            Row(
                modifier =
                    Modifier.fillMaxWidth()
                        .padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val backInteraction = remember { MutableInteractionSource() }
                Box(
                    modifier =
                        Modifier.size(48.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                            .clickable(
                                interactionSource = backInteraction,
                                indication = LocalIndication.current,
                                onClick = onBack,
                            )
                            .semantics { contentDescription = "Ayarlardan dön" },
                    contentAlignment = Alignment.Center,
                ) {
                    SymbolIcon("arrow_back", contentDescription = null, size = 22.dp)
                }
                Spacer(Modifier.width(12.dp))
                Text(
                    text = "Ayarlar",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.ExtraBold,
                    modifier = Modifier.semantics { heading() },
                )
            }
            SearchPillField(
                value = query,
                onValueChange = { query = it },
                placeholder = "Ayarlarda ara…",
                modifier =
                    Modifier.fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 6.dp),
            )
            if (q.isNotEmpty()) {
                Text(
                    text = if (totalMatches == 0) "Eşleşen ayar yok" else "$totalMatches sonuç",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 2.dp),
                )
            }
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(top = 4.dp, bottom = 32.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (syncMatches) {
                    item(key = "settings-sync") {
                        SyncSettingsCard(
                            paired = paired,
                            statusText = statusText,
                            scanMessage = scanMessage,
                            onScan = launchScanner,
                            onSyncNow = {
                                scope.launch(Dispatchers.IO) {
                                    SyncEngine.syncOnce(context.applicationContext)
                                }
                            },
                            onUnpair = {
                                SyncService.stop(context)
                                SyncStore.unpair()
                            },
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                }
                filtered.forEach { group ->
                    item(key = "settings-group-${group.title}") {
                        SettingsGroupCard(
                            group = group,
                            revision = revision,
                            resetTick = resetTick,
                        )
                    }
                }
                if (dataMatches) {
                    item(key = "settings-data") {
                        DataActionsCard(
                            onHistoryCleared = {
                                WatchStore.clearHistory()
                                Toast.makeText(context, "İzleme geçmişi temizlendi", Toast.LENGTH_SHORT).show()
                            },
                            onFavoritesCleared = {
                                LibraryStore.clearFavorites()
                                Toast.makeText(context, "Favoriler temizlendi", Toast.LENGTH_SHORT).show()
                            },
                            onMarathonCleared = {
                                LibraryStore.clearMarathon()
                                Toast.makeText(context, "Maraton temizlendi", Toast.LENGTH_SHORT).show()
                            },
                            onResetSettings = {
                                SettingsStore.resetAll()
                                resetTick++
                                Toast.makeText(context, "Ayarlar sıfırlandı", Toast.LENGTH_SHORT).show()
                            },
                            modifier = Modifier.padding(horizontal = 16.dp),
                        )
                    }
                }
                if (totalMatches == 0 && q.isNotEmpty()) {
                    item {
                        Text(
                            text = "“${query.trim()}” için ayar bulunamadı",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            textAlign = TextAlign.Center,
                            modifier =
                                Modifier.fillMaxWidth()
                                    .padding(top = 24.dp, start = 24.dp, end = 24.dp),
                        )
                    }
                }
            }
        }
    }
    }
}

private fun formatSyncTime(ts: Long): String =
    SimpleDateFormat("HH:mm:ss", Locale.getDefault()).format(Date(ts))

@Composable
private fun SyncSettingsCard(
    paired: Boolean,
    statusText: String,
    scanMessage: String?,
    onScan: () -> Unit,
    onSyncNow: () -> Unit,
    onUnpair: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = "Cihaz Eşitleme",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 4.dp).semantics { heading() },
        )
        Surface(
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = if (paired) SyncStore.name() else "Telefon ve bilgisayar eşitleme",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = scanMessage ?: statusText,
                    style = MaterialTheme.typography.bodySmall,
                    color =
                        if (scanMessage != null) MaterialTheme.colorScheme.error
                        else MaterialTheme.colorScheme.onSurfaceVariant,
                )
                if (!paired) {
                    Button(onClick = onScan) {
                        SymbolIcon("qr_code_scanner", contentDescription = null, size = 18.dp)
                        Spacer(Modifier.width(8.dp))
                        Text("QR Kod Okut")
                    }
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(onClick = onSyncNow) {
                            Text("Şimdi Eşitle")
                        }
                        TextButton(onClick = onUnpair) {
                            Text("Eşleşmeyi Kaldır")
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DataActionsCard(
    onHistoryCleared: () -> Unit,
    onFavoritesCleared: () -> Unit,
    onMarathonCleared: () -> Unit,
    onResetSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = "Veriler",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 4.dp).semantics { heading() },
        )
        Surface(
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(Modifier.fillMaxWidth()) {
                DataActionRow("İzleme geçmişini temizle", "Geçmiş listesini temizle; maraton ilerlemen korunur", "Temizle", onHistoryCleared)
                SettingsDivider()
                DataActionRow("Favorileri temizle", "Tüm favori animeleri kaldır", "Temizle", onFavoritesCleared)
                SettingsDivider()
                DataActionRow("Maratonu temizle", "Maraton listesindeki tüm yapımları kaldır", "Temizle", onMarathonCleared)
                SettingsDivider()
                DataActionRow("Ayarları sıfırla", "Tüm ayarları varsayılana döndür", "Sıfırla", onResetSettings)
            }
        }
    }
}

@Composable
private fun DataActionRow(title: String, description: String, actionLabel: String, onClick: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(start = 16.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(text = title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
            Text(
                text = description,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        TextButton(onClick = onClick) { Text(actionLabel) }
    }
}

@Composable
private fun SettingsDivider() {
    Box(
        modifier =
            Modifier.fillMaxWidth()
                .padding(horizontal = 18.dp)
                .height(1.dp)
                .background(MaterialTheme.colorScheme.outlineVariant)
    )
}

@Composable
private fun SettingsGroupCard(
    group: SettingGroup,
    revision: Int,
    resetTick: Int,
) {
    Column(
        modifier = Modifier.padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = group.title,
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 4.dp).semantics { heading() },
        )
        Surface(
            shape = RoundedCornerShape(24.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(Modifier.fillMaxWidth()) {
                group.fields.forEachIndexed { index, field ->
                    if (index > 0) SettingsDivider()
                    SettingFieldRow(field = field, revision = revision, resetTick = resetTick)
                }
            }
        }
    }
}

@Composable
private fun SettingFieldRow(
    field: SettingField,
    revision: Int,
    resetTick: Int,
) {
    val key = field.key
    val defaultBool = field.default as? Boolean ?: false
    val defaultNumber = (field.default as? Number)?.toDouble() ?: 0.0
    Column(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        when (field.kind) {
            "switch" -> {
                val checked = remember(revision, key) { SettingsStore.getBool(key, defaultBool) }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = field.title,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                        )
                        if (field.description.isNotBlank()) {
                            Text(
                                text = field.description,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    Switch(
                        checked = checked,
                        onCheckedChange = { SettingsStore.update(key, it) },
                    )
                }
            }
            "select" -> {
                val current =
                    remember(revision, key) {
                        SettingsStore.getString(key, field.default as? String ?: "")
                    }
                val label = field.options.firstOrNull { it.value == current }?.label ?: current
                var expanded by remember(key) { mutableStateOf(false) }
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = field.title,
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                    )
                    if (field.description.isNotBlank()) {
                        Text(
                            text = field.description,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                Box {
                    val interaction = remember { MutableInteractionSource() }
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.secondaryContainer,
                        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                        modifier =
                            Modifier.clip(CircleShape)
                                .clickable(
                                    interactionSource = interaction,
                                    indication = LocalIndication.current,
                                ) { expanded = true },
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 9.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = FontWeight.SemiBold,
                            )
                            SymbolIcon("expand_more", contentDescription = null, size = 18.dp)
                        }
                    }
                    DropdownMenu(
                        expanded = expanded,
                        onDismissRequest = { expanded = false },
                    ) {
                        field.options.forEach { option ->
                            DropdownMenuItem(
                                text = { Text(option.label) },
                                onClick = {
                                    expanded = false
                                    SettingsStore.update(key, option.value)
                                },
                                leadingIcon = {
                                    if (option.value == current) {
                                        SymbolIcon(
                                            name = "check",
                                            contentDescription = null,
                                            size = 18.dp,
                                        )
                                    }
                                },
                            )
                        }
                    }
                }
            }
            "slider" -> {
                val min = field.min ?: 0.0
                val max = field.max ?: 1.0
                val step = field.step ?: 1.0
                var sliderValue by remember(key, resetTick) {
                    mutableFloatStateOf(
                        SettingsStore.getFloat(key, defaultNumber.toFloat())
                            .coerceIn(min.toFloat(), max.toFloat())
                    )
                }
                val valueText =
                    "${if (step >= 1.0) sliderValue.roundToInt().toString() else String.format(Locale.US, "%.2f", sliderValue)}${
                        field.unit?.let { " $it" } ?: ""
                    }"
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = field.title,
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                        )
                        if (field.description.isNotBlank()) {
                            Text(
                                text = field.description,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                    Spacer(Modifier.width(10.dp))
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.tertiaryContainer,
                        contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
                    ) {
                        Text(
                            text = valueText,
                            style = MaterialTheme.typography.labelLarge,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                        )
                    }
                }
                val steps = (((max - min) / step).roundToInt() - 1).coerceAtLeast(0)
                Slider(
                    value = sliderValue,
                    onValueChange = { sliderValue = it },
                    onValueChangeFinished = {
                        val normalized =
                            if (step >= 1.0) sliderValue.roundToInt().toFloat()
                            else (sliderValue * 100f).roundToInt() / 100f
                        SettingsStore.update(key, normalized)
                    },
                    valueRange = min.toFloat()..max.toFloat(),
                    steps = steps.coerceAtMost(48),
                )
            }
            else -> {
                Text(
                    text = field.title,
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
    }
}
