package com.icetify

import android.app.Activity
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.media3.common.Player
import kotlinx.coroutines.delay

/** "Listening to Icetify" on the Discord app installed on this phone. No login or token needed. */
object Discord {
    /** True once the SDK is in this build and has started. */
    var ready = false
        private set
    /** Set by the playback service; run after the settings change. */
    private var refresh: (() -> Unit)? = null
    private var release: (() -> Unit)? = null

    private external fun nativeUpdate(app: Long, title: ByteArray, artist: ByteArray, art: ByteArray, start: Long, end: Long)
    private external fun nativeClear()
    private external fun nativeRun()
    private external fun nativeStatus(): String

    fun init(activity: Activity) {
        if (ready) return
        try {
            System.loadLibrary("discord_partner_sdk")
            Class.forName("com.discord.socialsdk.DiscordSocialSdkInit")
                .getMethod("setEngineActivity", Activity::class.java).invoke(null, activity)
            System.loadLibrary("icetify_discord")
            ready = true
            refresh?.invoke()
        } catch (e: Throwable) {
            Log.i("Icetify", "Discord presence unavailable: $e")
        }
    }

    fun status() = if (ready) nativeStatus() else ""
    fun settingsChanged() { refresh?.invoke() }

    fun attach(context: Context, player: Player) {
        val prefs = context.getSharedPreferences("icetify", Context.MODE_PRIVATE)
        val main = Handler(Looper.getMainLooper())
        var shown = false
        val pump = object : Runnable {
            override fun run() {
                if (ready) nativeRun()
                main.postDelayed(this, 200)
            }
        }
        val update = Runnable {
            if (!ready) return@Runnable
            val app = prefs.getString("discordApp", "")!!.toLongOrNull()
            val item = player.currentMediaItem
            val active = player.playWhenReady && player.playbackState != Player.STATE_IDLE &&
                player.playbackState != Player.STATE_ENDED
            if (prefs.getBoolean("discordOn", false) && app != null && item != null && active) {
                val track = item.toTrack()
                // Discord needs 2 to 128 characters
                fun field(value: String) = value.take(128).padEnd(2).toByteArray()
                val start = System.currentTimeMillis() - player.currentPosition.coerceAtLeast(0)
                val end = if (player.duration > 0) start + player.duration else 0L
                // Timestamps are in seconds
                nativeUpdate(app, field(track.title), field(track.artist.removeSuffix(" - Topic")),
                    track.art.toByteArray(), start / 1000, end / 1000)
                shown = true
            } else if (shown) {
                nativeClear()
                shown = false
            }
        }
        // Wait a moment so skipping through songs sends one update
        fun schedule() {
            main.removeCallbacks(update)
            main.postDelayed(update, 800)
        }
        val listener = object : Player.Listener {
            override fun onEvents(player: Player, events: Player.Events) {
                if (events.containsAny(Player.EVENT_MEDIA_ITEM_TRANSITION, Player.EVENT_PLAY_WHEN_READY_CHANGED,
                        Player.EVENT_PLAYBACK_STATE_CHANGED, Player.EVENT_POSITION_DISCONTINUITY)) schedule()
            }
        }
        player.addListener(listener)
        refresh = ::schedule
        release = {
            player.removeListener(listener)
            main.removeCallbacks(update)
            main.removeCallbacks(pump)
            if (ready && shown) { nativeClear(); nativeRun() }
        }
        main.post(pump)
    }

    fun detach() {
        release?.invoke()
        release = null
        refresh = null
    }
}

@Composable
fun DiscordDialog(onClose: () -> Unit) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("icetify", Context.MODE_PRIVATE) }
    var on by remember { mutableStateOf(prefs.getBoolean("discordOn", false)) }
    var app by remember { mutableStateOf(prefs.getString("discordApp", "")!!) }
    var status by remember { mutableStateOf("") }
    LaunchedEffect(Unit) { while (true) { status = Discord.status(); delay(500) } }
    fun save() {
        prefs.edit().putBoolean("discordOn", on).putString("discordApp", app).apply()
        Discord.settingsChanged()
    }
    AlertDialog(onClose,
        title = { Text("Discord status") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (!Discord.ready) Text("This build doesn't include the Discord SDK.")
                else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Show what I'm listening to", Modifier.weight(1f))
                        Switch(on, { on = it; save() })
                    }
                    OutlinedTextField(app, { app = it.filter(Char::isDigit); save() }, singleLine = true,
                        label = { Text("Application ID") },
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number))
                    Text(if (!on) "Off" else if (app.isEmpty()) "Enter your application ID" else status)
                }
            }
        },
        confirmButton = { TextButton(onClose) { Text("Done") } })
}
