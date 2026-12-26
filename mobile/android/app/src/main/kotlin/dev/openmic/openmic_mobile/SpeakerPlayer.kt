package dev.openmic.openmic_mobile

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Build
import android.os.Process
import java.util.concurrent.LinkedBlockingQueue

/**
 * Plays the computer's sound, on whatever the phone is using: its speaker or
 * headphones. How much sound to keep waiting is decided in Dart, by
 * PlayoutPacer, from the position each [write] returns.
 */
class SpeakerPlayer(private val sampleRate: Int) {
    companion object {
        private const val FRAME_BYTES = 4 // two channels of 16 bits
        private const val START_MS = 20
    }

    private val queue = LinkedBlockingQueue<ByteArray>()
    private val minBytes = AudioTrack.getMinBufferSize(
        sampleRate, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT
    ).coerceAtLeast(sampleRate / 50 * FRAME_BYTES)

    @Volatile private var track = build()
    // Where the current track started: Android may make us use a new one.
    @Volatile private var before = 0L
    @Volatile private var lastPlayed = 0L
    private var handedOver = 0L
    @Volatile private var stopped = false

    /** Old versions only start playing once their whole buffer is full. */
    val floorMs: Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) 2 * START_MS
        else minBytes / FRAME_BYTES * 1000 / sampleRate

    private val thread = Thread({
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        try {
            while (!stopped) play(queue.take())
        } catch (_: InterruptedException) {
        } finally {
            track.release()
        }
    }, "openmic-speaker").apply { start() }

    private fun build(): AudioTrack {
        val roomy = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
        val builder = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setSampleRate(sampleRate)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .build()
            )
            .setBufferSizeInBytes(if (roomy) minBytes * 2 else minBytes)
            .setTransferMode(AudioTrack.MODE_STREAM)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            builder.setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
        }
        val track = builder.build()
        if (roomy) track.startThresholdInFrames = sampleRate / 1000 * START_MS
        track.play()
        return track
    }

    private fun play(pcm: ByteArray) {
        var at = 0
        while (at < pcm.size && !stopped) {
            val written = track.write(pcm, at, pcm.size - at)
            if (written > 0) {
                at += written
                handedOver += written / FRAME_BYTES
            } else if (written == AudioTrack.ERROR_DEAD_OBJECT) {
                // The phone's audio restarted, as when headphones change.
                // What was still waiting in there is lost: count it as played.
                track.release()
                before = handedOver
                track = build()
            } else {
                return
            }
        }
    }

    /** The position is a 32-bit counter, good for a day. */
    private fun played(): Long {
        try {
            lastPlayed = before + (track.playbackHeadPosition.toLong() and 0xFFFFFFFFL)
        } catch (_: IllegalStateException) {
            // Just now being replaced.
        }
        return lastPlayed
    }

    /** Never waits. Returns the samples per channel played so far. */
    fun write(pcm: ByteArray): Long {
        queue.offer(pcm)
        return played()
    }

    fun stop() {
        stopped = true
        // Unblocks a write in progress; the thread then lets the track go.
        try {
            track.pause()
            track.flush()
        } catch (_: IllegalStateException) {
        }
        thread.interrupt()
    }
}
