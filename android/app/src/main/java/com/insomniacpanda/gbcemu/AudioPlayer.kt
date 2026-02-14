package com.insomniacpanda.gbcemu

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.Build
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/**
 * Audio player using AudioTrack for low-latency stereo PCM output.
 * Runs on a separate thread to avoid blocking the emulation.
 */
class AudioPlayer(private val emulatorCore: EmulatorCore) {

    companion object {
        private const val SAMPLE_RATE = 44100
        private const val BUFFER_SIZE = 2048 // Sample pairs per buffer
    }

    private var audioTrack: AudioTrack? = null
    private var audioThread: Thread? = null
    private val isRunning = AtomicBoolean(false)

    @Volatile
    var volume: Float = 1.0f

    // Buffer for audio samples (interleaved stereo float)
    private val sampleBuffer = FloatArray(BUFFER_SIZE * 2)

    fun start() {
        if (isRunning.get()) return

        // Set the APU sample rate to match our output
        emulatorCore.setSampleRate(SAMPLE_RATE)

        // Calculate buffer size
        val minBufferSize = AudioTrack.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_OUT_STEREO,
            AudioFormat.ENCODING_PCM_FLOAT
        )

        val bufferSize = maxOf(minBufferSize, BUFFER_SIZE * 2 * 4) // * 2 for stereo, * 4 for float

        // Create AudioTrack
        audioTrack = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build()
                )
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                        .setSampleRate(SAMPLE_RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                        .build()
                )
                .setBufferSizeInBytes(bufferSize)
                .setTransferMode(AudioTrack.MODE_STREAM)
                .apply {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                    }
                }
                .build()
        } else {
            @Suppress("DEPRECATION")
            AudioTrack(
                AudioManager.STREAM_MUSIC,
                SAMPLE_RATE,
                AudioFormat.CHANNEL_OUT_STEREO,
                AudioFormat.ENCODING_PCM_FLOAT,
                bufferSize,
                AudioTrack.MODE_STREAM
            )
        }

        isRunning.set(true)
        audioTrack?.play()

        // Start audio thread
        audioThread = thread(name = "GBC-Audio") {
            audioLoop()
        }
    }

    fun stop() {
        isRunning.set(false)
        audioThread?.join(1000)
        audioThread = null

        audioTrack?.stop()
        audioTrack?.release()
        audioTrack = null
    }

    fun pause() {
        audioTrack?.pause()
    }

    fun resume() {
        audioTrack?.play()
    }

    private fun audioLoop() {
        while (isRunning.get()) {
            val track = audioTrack ?: break

            // Get samples from emulator
            val samplePairs = emulatorCore.getAudioSamples(sampleBuffer)

            if (samplePairs > 0) {
                // Write interleaved stereo samples
                val samplesToWrite = samplePairs * 2
                val vol = volume
                if (vol < 1.0f) {
                    for (i in 0 until samplesToWrite) {
                        sampleBuffer[i] *= vol
                    }
                }
                track.write(sampleBuffer, 0, samplesToWrite, AudioTrack.WRITE_BLOCKING)
            } else {
                // No samples available, sleep briefly
                Thread.sleep(1)
            }
        }
    }
}
