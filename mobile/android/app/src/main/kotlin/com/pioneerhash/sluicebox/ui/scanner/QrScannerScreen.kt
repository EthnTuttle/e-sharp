package com.pioneerhash.sluicebox.ui.scanner

import android.Manifest
import android.util.Log
import android.util.Size
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.pioneerhash.sluicebox.R
import java.nio.ByteBuffer
import java.util.concurrent.Executors

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QrScannerScreen(
    onQrScanned: (String) -> Unit,
    onNavigateBack: () -> Unit,
) {
    var hasCameraPermission by remember { mutableStateOf(false) }
    var permissionDenied by remember { mutableStateOf(false) }

    val permissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission()
    ) { granted ->
        hasCameraPermission = granted
        permissionDenied = !granted
    }

    // Request camera permission on first composition
    LaunchedEffect(Unit) {
        permissionLauncher.launch(Manifest.permission.CAMERA)
    }

    Scaffold(
        topBar = {
            CenterAlignedTopAppBar(
                title = { Text(stringResource(R.string.scanner_title)) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = stringResource(R.string.back),
                        )
                    }
                }
            )
        }
    ) { padding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
            contentAlignment = Alignment.Center,
        ) {
            when {
                permissionDenied -> {
                    CameraPermissionDenied(
                        onRetry = { permissionLauncher.launch(Manifest.permission.CAMERA) }
                    )
                }
                hasCameraPermission -> {
                    CameraPreviewWithAnalysis(onQrScanned = onQrScanned)
                    // Overlay hint text
                    Text(
                        text = stringResource(R.string.scanner_hint),
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.9f),
                        textAlign = TextAlign.Center,
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .padding(32.dp),
                    )
                }
                else -> {
                    CircularProgressIndicator()
                }
            }
        }
    }
}

@Composable
private fun CameraPermissionDenied(onRetry: () -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
        modifier = Modifier.padding(24.dp),
    ) {
        Text(
            text = stringResource(R.string.camera_permission_denied),
            style = MaterialTheme.typography.bodyLarge,
            textAlign = TextAlign.Center,
        )
        Spacer(modifier = Modifier.height(16.dp))
        Button(onClick = onRetry) {
            Text(stringResource(R.string.grant_permission))
        }
    }
}

@Composable
private fun CameraPreviewWithAnalysis(onQrScanned: (String) -> Unit) {
    val lifecycleOwner = LocalLifecycleOwner.current
    val hasScanned = remember { java.util.concurrent.atomic.AtomicBoolean(false) }
    val mainHandler = remember { android.os.Handler(android.os.Looper.getMainLooper()) }

    AndroidView(
        factory = { ctx ->
            val previewView = PreviewView(ctx)
            val cameraProviderFuture = ProcessCameraProvider.getInstance(ctx)

            cameraProviderFuture.addListener({
                val cameraProvider = cameraProviderFuture.get()

                val preview = Preview.Builder().build().also {
                    it.setSurfaceProvider(previewView.surfaceProvider)
                }

                val reader = MultiFormatReader().apply {
                    setHints(mapOf(
                        DecodeHintType.POSSIBLE_FORMATS to listOf(com.google.zxing.BarcodeFormat.QR_CODE),
                    ))
                }

                var frameCount = 0

                val imageAnalysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_YUV_420_888)
                    .setTargetResolution(Size(1280, 720))
                    .build()
                    .also {
                        it.setAnalyzer(Executors.newSingleThreadExecutor()) { imageProxy ->
                            if (hasScanned.get()) {
                                imageProxy.close()
                                return@setAnalyzer
                            }

                            frameCount++
                            if (frameCount % 60 == 1) {
                                val plane = imageProxy.planes[0]
                                Log.d("QrScanner", "Frame #$frameCount ${imageProxy.width}x${imageProxy.height} rowStride=${plane.rowStride} pixelStride=${plane.pixelStride}")
                            }

                            val result = decodeQrFromProxy(imageProxy, reader)
                            imageProxy.close()

                            if (result != null && hasScanned.compareAndSet(false, true)) {
                                Log.i("QrScanner", "ZXing decoded: ${result.take(60)}")
                                mainHandler.post { onQrScanned(result) }
                            }
                        }
                    }

                val cameraSelector = CameraSelector.DEFAULT_BACK_CAMERA

                try {
                    cameraProvider.unbindAll()
                    cameraProvider.bindToLifecycle(
                        lifecycleOwner,
                        cameraSelector,
                        preview,
                        imageAnalysis,
                    )
                } catch (e: Exception) {
                    Log.e("QrScanner", "Camera binding failed", e)
                }
            }, ContextCompat.getMainExecutor(ctx))

            previewView
        },
        modifier = Modifier.fillMaxSize(),
    )
}

private var decodeFailCount = 0

private fun decodeQrFromProxy(imageProxy: ImageProxy, reader: MultiFormatReader): String? {
    val plane = imageProxy.planes[0]
    val buffer: ByteBuffer = plane.buffer
    buffer.rewind()
    val rowStride = plane.rowStride
    val width = imageProxy.width
    val height = imageProxy.height

    val data: ByteArray
    if (rowStride == width) {
        data = ByteArray(buffer.remaining())
        buffer.get(data)
    } else {
        data = ByteArray(width * height)
        val rowBuffer = ByteArray(rowStride)
        for (row in 0 until height) {
            buffer.get(rowBuffer, 0, minOf(rowStride, buffer.remaining()))
            System.arraycopy(rowBuffer, 0, data, row * width, width)
        }
    }

    // Fast pass: full frame, no TRY_HARDER
    val source = PlanarYUVLuminanceSource(
        data, width, height, 0, 0, width, height, false
    )
    try {
        val result = reader.decodeWithState(BinaryBitmap(HybridBinarizer(source)))
        return result.text
    } catch (_: com.google.zxing.NotFoundException) {
    } finally {
        reader.reset()
    }

    // Second pass: center 50% crop with TRY_HARDER
    val cropX = width / 4
    val cropY = height / 4
    val cropW = width / 2
    val cropH = height / 2
    val cropSource = PlanarYUVLuminanceSource(
        data, width, height, cropX, cropY, cropW, cropH, false
    )
    val hardReader = MultiFormatReader().apply {
        setHints(mapOf(
            DecodeHintType.POSSIBLE_FORMATS to listOf(com.google.zxing.BarcodeFormat.QR_CODE),
            DecodeHintType.TRY_HARDER to true,
        ))
    }
    try {
        val result = hardReader.decodeWithState(BinaryBitmap(HybridBinarizer(cropSource)))
        return result.text
    } catch (_: com.google.zxing.NotFoundException) {
    } catch (e: Exception) {
        decodeFailCount++
        if (decodeFailCount <= 3) {
            Log.w("QrScanner", "Decode error: ${e.javaClass.simpleName}: ${e.message}")
        }
    } finally {
        hardReader.reset()
    }

    decodeFailCount++
    if (decodeFailCount <= 3 || decodeFailCount % 200 == 0) {
        Log.d("QrScanner", "No QR #$decodeFailCount ${width}x${height}")
    }
    return null
}
