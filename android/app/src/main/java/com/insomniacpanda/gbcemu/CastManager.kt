package com.insomniacpanda.gbcemu

import android.content.Context
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.view.Menu
import android.view.MenuItem
import androidx.mediarouter.app.MediaRouteActionProvider
import androidx.mediarouter.media.MediaRouteSelector
import androidx.mediarouter.media.MediaRouter
import com.google.android.gms.cast.CastMediaControlIntent
import com.google.android.gms.cast.CastRemoteDisplayLocalService
import com.google.android.gms.cast.framework.CastButtonFactory
import com.google.android.gms.cast.framework.CastContext
import com.google.android.gms.cast.framework.CastSession
import com.google.android.gms.cast.framework.SessionManagerListener
import java.nio.ByteBuffer

/**
 * Manages Google Cast (Chromecast) integration.
 * Streams emulator video to a Cast device using MediaCodec for H.264 encoding.
 */
class CastManager(private val context: Context) {

    interface CastListener {
        fun onCastSessionStarted()
        fun onCastSessionEnded()
        fun onCastError(message: String)
    }

    var listener: CastListener? = null
    var isCasting: Boolean = false
        private set

    private var castContext: CastContext? = null
    private var castSession: CastSession? = null
    private var mediaRouter: MediaRouter? = null
    private var mediaRouteSelector: MediaRouteSelector? = null

    // Video encoding
    private var encoder: MediaCodec? = null
    private var encoderInputBuffers: Array<ByteBuffer>? = null
    private var isEncoderRunning = false

    private val sessionManagerListener = object : SessionManagerListener<CastSession> {
        override fun onSessionStarting(session: CastSession) {}

        override fun onSessionStarted(session: CastSession, sessionId: String) {
            castSession = session
            isCasting = true
            startEncoder()
            listener?.onCastSessionStarted()
        }

        override fun onSessionStartFailed(session: CastSession, error: Int) {
            isCasting = false
            listener?.onCastError("Failed to start cast session: $error")
        }

        override fun onSessionEnding(session: CastSession) {}

        override fun onSessionEnded(session: CastSession, error: Int) {
            castSession = null
            isCasting = false
            stopEncoder()
            listener?.onCastSessionEnded()
        }

        override fun onSessionResuming(session: CastSession, sessionId: String) {}

        override fun onSessionResumed(session: CastSession, wasSuspended: Boolean) {
            castSession = session
            isCasting = true
        }

        override fun onSessionResumeFailed(session: CastSession, error: Int) {}

        override fun onSessionSuspended(session: CastSession, reason: Int) {}
    }

    /**
     * Initialize the Cast SDK
     */
    fun initialize() {
        try {
            castContext = CastContext.getSharedInstance(context)
            castContext?.sessionManager?.addSessionManagerListener(
                sessionManagerListener,
                CastSession::class.java
            )

            mediaRouter = MediaRouter.getInstance(context)
            mediaRouteSelector = MediaRouteSelector.Builder()
                .addControlCategory(CastMediaControlIntent.categoryForCast(
                    CastMediaControlIntent.DEFAULT_MEDIA_RECEIVER_APPLICATION_ID
                ))
                .build()
        } catch (e: Exception) {
            listener?.onCastError("Cast SDK not available: ${e.message}")
        }
    }

    /**
     * Add Cast button to action bar menu
     */
    fun setupCastButton(menu: Menu, menuItemId: Int) {
        val mediaRouteMenuItem = menu.findItem(menuItemId)
        if (mediaRouteMenuItem != null) {
            CastButtonFactory.setUpMediaRouteButton(context, menu, menuItemId)
        }
    }

    /**
     * Start the H.264 encoder for casting
     */
    private fun startEncoder() {
        if (isEncoderRunning) return

        try {
            val width = EmulatorCore.SCREEN_WIDTH * 4  // Scale up for better quality
            val height = EmulatorCore.SCREEN_HEIGHT * 4

            val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
            format.setInteger(MediaFormat.KEY_COLOR_FORMAT,
                MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible)
            format.setInteger(MediaFormat.KEY_BIT_RATE, 2_000_000)  // 2 Mbps
            format.setInteger(MediaFormat.KEY_FRAME_RATE, 60)
            format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)

            encoder = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            encoder?.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            encoder?.start()

            isEncoderRunning = true
        } catch (e: Exception) {
            listener?.onCastError("Failed to start encoder: ${e.message}")
        }
    }

    /**
     * Stop the encoder
     */
    private fun stopEncoder() {
        isEncoderRunning = false
        try {
            encoder?.stop()
            encoder?.release()
            encoder = null
        } catch (e: Exception) {
            // Ignore cleanup errors
        }
    }

    /**
     * Send a frame to the Cast device
     */
    fun sendFrame(framebuffer: ByteArray) {
        if (!isCasting || !isEncoderRunning || encoder == null) return

        // Note: Full implementation would require:
        // 1. Convert RGB888 to YUV420
        // 2. Encode with MediaCodec
        // 3. Send via Cast RemoteDisplay API
        // This is a simplified placeholder

        try {
            val enc = encoder ?: return

            // Get input buffer
            val inputBufferIndex = enc.dequeueInputBuffer(0)
            if (inputBufferIndex >= 0) {
                val inputBuffer = enc.getInputBuffer(inputBufferIndex)
                inputBuffer?.let {
                    // Would need RGB to YUV conversion here
                    // For now, just demonstrating the API structure
                    it.clear()
                    enc.queueInputBuffer(inputBufferIndex, 0, 0, 0, 0)
                }
            }

            // Get output buffer
            val bufferInfo = MediaCodec.BufferInfo()
            val outputBufferIndex = enc.dequeueOutputBuffer(bufferInfo, 0)
            if (outputBufferIndex >= 0) {
                val outputBuffer = enc.getOutputBuffer(outputBufferIndex)
                outputBuffer?.let {
                    // Would send this encoded data to the Cast device
                    // via RemoteDisplay API
                }
                enc.releaseOutputBuffer(outputBufferIndex, false)
            }
        } catch (e: Exception) {
            // Handle encoding errors
        }
    }

    /**
     * Clean up resources
     */
    fun release() {
        stopEncoder()
        castContext?.sessionManager?.removeSessionManagerListener(
            sessionManagerListener,
            CastSession::class.java
        )
        castSession = null
        castContext = null
    }

    /**
     * Check if a Cast device is available
     */
    fun isCastDeviceAvailable(): Boolean {
        return mediaRouter?.isRouteAvailable(
            mediaRouteSelector ?: return false,
            MediaRouter.AVAILABILITY_FLAG_IGNORE_DEFAULT_ROUTE
        ) == true
    }

    /**
     * Get current Cast device name
     */
    fun getCastDeviceName(): String? {
        return castSession?.castDevice?.friendlyName
    }
}
