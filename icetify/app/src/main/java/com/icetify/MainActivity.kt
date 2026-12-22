package com.icetify

import android.Manifest
import android.content.ComponentName
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme(colorScheme = darkColorScheme(primary = Color(0xFF9BD8FF), secondary = Color(0xFFB39CFF))) {
                Root()
            }
        }
    }
}

@Composable
fun Root() {
    val context = LocalContext.current
    val audio = if (Build.VERSION.SDK_INT >= 33) Manifest.permission.READ_MEDIA_AUDIO
        else Manifest.permission.READ_EXTERNAL_STORAGE
    var granted by remember {
        mutableStateOf(context.checkSelfPermission(audio) == PackageManager.PERMISSION_GRANTED)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        granted = context.checkSelfPermission(audio) == PackageManager.PERMISSION_GRANTED
    }
    LaunchedEffect(Unit) {
        if (!granted) ask.launch(
            if (Build.VERSION.SDK_INT >= 33) arrayOf(audio, Manifest.permission.POST_NOTIFICATIONS) else arrayOf(audio)
        )
    }
    var tracks by remember { mutableStateOf(emptyList<Track>()) }
    LaunchedEffect(granted) {
        if (granted) tracks = withContext(Dispatchers.IO) { scan(context) }
    }
    var player by remember { mutableStateOf<MediaController?>(null) }
    DisposableEffect(Unit) {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener({ if (!future.isCancelled) player = future.get() }, context.mainExecutor)
        onDispose { MediaController.releaseFuture(future) }
    }
    Home(tracks, player, granted)
}
