@file:OptIn(androidx.compose.material3.ExperimentalMaterial3ExpressiveApi::class)

package com.veilzon.animecix

import android.view.View
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.ResultPoint
import com.journeyapps.barcodescanner.BarcodeCallback
import com.journeyapps.barcodescanner.BarcodeResult
import com.journeyapps.barcodescanner.DecoratedBarcodeView
import com.journeyapps.barcodescanner.DefaultDecoderFactory
import com.journeyapps.barcodescanner.camera.CenterCropStrategy
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Masaüstü eşitleme QR kodunu okumak için Material 3 tasarımlı tam ekran tarayıcı.
 * [onScanned] null dönerse eşleştirme tamamlanmıştır; hata metni dönerse tarayıcı açık kalır.
 */
@Composable
internal fun QrScannerScreen(
    onBack: () -> Unit,
    onScanned: (String) -> String?,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val currentOnScanned by rememberUpdatedState(onScanned)
    val handling = remember { mutableStateOf(false) }
    var torchOn by remember { mutableStateOf(false) }
    var errorMessage by remember { mutableStateOf<String?>(null) }

    val callback =
        remember {
            object : BarcodeCallback {
                override fun barcodeResult(result: BarcodeResult?) {
                    val text = result?.text?.trim().orEmpty()
                    if (text.isEmpty() || handling.value) return
                    handling.value = true
                    scope.launch {
                        val error = currentOnScanned(text)
                        if (error != null) {
                            errorMessage = error
                            delay(1600)
                            errorMessage = null
                            handling.value = false
                        }
                    }
                }

                override fun possibleResultPoints(resultPoints: MutableList<ResultPoint>?) = Unit
            }
        }

    val scannerView =
        remember {
            DecoratedBarcodeView(context).apply {
                setDecoderFactory(DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE)))
                getViewFinder().visibility = View.GONE
                getStatusView().visibility = View.GONE
                getCameraSettings().apply {
                    setContinuousFocusEnabled(true)
                    setAutoFocusEnabled(true)
                }
                getBarcodeView().setPreviewScalingStrategy(CenterCropStrategy())
            }
        }

    BackHandler { onBack() }

    DisposableEffect(lifecycleOwner, scannerView) {
        val observer =
            LifecycleEventObserver { _, event ->
                when (event) {
                    Lifecycle.Event.ON_RESUME -> {
                        runCatching { scannerView.resume() }
                        scannerView.decodeContinuous(callback)
                    }
                    Lifecycle.Event.ON_PAUSE -> {
                        runCatching { scannerView.pause() }
                    }
                    else -> Unit
                }
            }
        lifecycleOwner.lifecycle.addObserver(observer)
        if (lifecycleOwner.lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) {
            runCatching { scannerView.resume() }
            scannerView.decodeContinuous(callback)
        }
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            runCatching { scannerView.pause() }
        }
    }

    val scanLineProgress by rememberInfiniteTransition(label = "qr-scan-line")
        .animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec =
                infiniteRepeatable(
                    animation = tween(durationMillis = 1800, easing = LinearEasing),
                    repeatMode = RepeatMode.Reverse,
                ),
            label = "qr-scan-position",
        )

    Box(modifier = modifier.fillMaxSize().background(Color.Black)) {
        AndroidView(
            factory = { scannerView },
            modifier = Modifier.fillMaxSize(),
        )

        val accent = MaterialTheme.colorScheme.primary
        Canvas(modifier = Modifier.fillMaxSize()) {
            val side = minOf(size.width * 0.76f, size.height * 0.48f)
            val centerX = size.width / 2f
            val centerY = size.height * 0.43f
            val left = centerX - side / 2f
            val top = centerY - side / 2f
            val corner = 30.dp.toPx()

            val scrim =
                Path().apply {
                    fillType = PathFillType.EvenOdd
                    addRect(Rect(Offset.Zero, Size(size.width, size.height)))
                    addRoundRect(
                        RoundRect(
                            left = left,
                            top = top,
                            right = left + side,
                            bottom = top + side,
                            cornerRadius = CornerRadius(corner),
                        )
                    )
                }
            drawPath(scrim, Color.Black.copy(alpha = 0.58f))

            drawRoundRect(
                color = Color.White.copy(alpha = 0.2f),
                topLeft = Offset(left, top),
                size = Size(side, side),
                cornerRadius = CornerRadius(corner),
                style = Stroke(width = 1.dp.toPx()),
            )
            drawRoundRect(
                color = accent.copy(alpha = 0.92f),
                topLeft = Offset(left, top),
                size = Size(side, side),
                cornerRadius = CornerRadius(corner),
                style = Stroke(width = 2.5.dp.toPx()),
            )

            val inset = corner + 10.dp.toPx()
            val lineY = top + inset + (side - inset * 2f) * scanLineProgress
            val lineStart = Offset(left + 24.dp.toPx(), lineY)
            val lineEnd = Offset(left + side - 24.dp.toPx(), lineY)
            drawLine(
                brush =
                    Brush.horizontalGradient(
                        colors =
                            listOf(
                                Color.Transparent,
                                accent.copy(alpha = 0.4f),
                                accent,
                                accent.copy(alpha = 0.4f),
                                Color.Transparent,
                            ),
                        startX = lineStart.x,
                        endX = lineEnd.x,
                    ),
                start = lineStart,
                end = lineEnd,
                strokeWidth = 10.dp.toPx(),
                cap = StrokeCap.Round,
                alpha = 0.22f,
            )
            drawLine(
                brush =
                    Brush.horizontalGradient(
                        colors =
                            listOf(
                                Color.Transparent,
                                accent,
                                Color.White,
                                accent,
                                Color.Transparent,
                            ),
                        startX = lineStart.x,
                        endX = lineEnd.x,
                    ),
                start = lineStart,
                end = lineEnd,
                strokeWidth = 2.5.dp.toPx(),
                cap = StrokeCap.Round,
            )
        }

        Row(
            modifier =
                Modifier.align(Alignment.TopStart)
                    .fillMaxWidth()
                    .statusBarsPadding()
                    .padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Surface(
                onClick = onBack,
                shape = CircleShape,
                color = Color.Black.copy(alpha = 0.42f),
                contentColor = Color.White,
                border = BorderStroke(1.dp, Color.White.copy(alpha = 0.12f)),
                modifier = Modifier.size(48.dp),
            ) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    SymbolIcon("arrow_back", contentDescription = "Geri", size = 22.dp)
                }
            }
            Spacer(Modifier.width(14.dp))
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "QR Kod Tara",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    color = Color.White,
                )
                Text(
                    text = "Cihaz Eşitleme",
                    style = MaterialTheme.typography.bodySmall,
                    color = Color.White.copy(alpha = 0.72f),
                )
            }
        }

        Column(
            modifier =
                Modifier.align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 24.dp, vertical = 26.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (errorMessage != null) {
                Surface(
                    shape = RoundedCornerShape(22.dp),
                    color = MaterialTheme.colorScheme.errorContainer,
                    contentColor = MaterialTheme.colorScheme.onErrorContainer,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        SymbolIcon("error", contentDescription = null, size = 20.dp)
                        Text(
                            text = errorMessage.orEmpty(),
                            style = MaterialTheme.typography.bodyMedium,
                            textAlign = TextAlign.Start,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
            Surface(
                shape = RoundedCornerShape(24.dp),
                color = Color.Black.copy(alpha = 0.46f),
                contentColor = Color.White,
                border = BorderStroke(1.dp, Color.White.copy(alpha = 0.1f)),
            ) {
                Text(
                    text = "Masaüstündeki QR kodu okut",
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
                )
            }
            FilledTonalButton(
                onClick = {
                    val next = !torchOn
                    torchOn = next
                    runCatching {
                        if (next) scannerView.setTorchOn() else scannerView.setTorchOff()
                    }
                },
                shape = CircleShape,
                contentPadding = PaddingValues(horizontal = 22.dp, vertical = 12.dp),
                colors =
                    ButtonDefaults.filledTonalButtonColors(
                        containerColor =
                            if (torchOn) MaterialTheme.colorScheme.primary
                            else Color.White.copy(alpha = 0.16f),
                        contentColor =
                            if (torchOn) MaterialTheme.colorScheme.onPrimary else Color.White,
                    ),
            ) {
                SymbolIcon(
                    name = if (torchOn) "flashlight_on" else "flashlight_off",
                    contentDescription = null,
                    size = 20.dp,
                    filled = torchOn,
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = if (torchOn) "Işığı Kapat" else "Işık",
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }
    }
}
