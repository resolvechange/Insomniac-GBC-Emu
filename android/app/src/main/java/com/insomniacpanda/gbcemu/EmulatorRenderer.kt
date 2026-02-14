package com.insomniacpanda.gbcemu

import android.opengl.GLES20
import android.opengl.GLSurfaceView
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

/**
 * OpenGL ES 2.0 renderer for the GBC/GBA framebuffer.
 * Renders a texture to a fullscreen quad with integer scaling.
 * Supports both GBC (160x144) and GBA (240x160) resolutions.
 */
class EmulatorRenderer(
    private val emulatorCore: EmulatorCore,
    private val onFrameCallback: (() -> Unit)? = null
) : GLSurfaceView.Renderer {

    companion object {
        private const val VERTEX_SHADER = """
            attribute vec4 aPosition;
            attribute vec2 aTexCoord;
            varying vec2 vTexCoord;
            void main() {
                gl_Position = aPosition;
                vTexCoord = aTexCoord;
            }
        """

        private const val FRAGMENT_SHADER = """
            precision mediump float;
            varying vec2 vTexCoord;
            uniform sampler2D uTexture;
            void main() {
                gl_FragColor = texture2D(uTexture, vTexCoord);
            }
        """
    }

    private var program: Int = 0
    private var textureId: Int = 0
    private var positionHandle: Int = 0
    private var texCoordHandle: Int = 0
    private var textureHandle: Int = 0

    private lateinit var vertexBuffer: FloatBuffer
    private lateinit var texCoordBuffer: FloatBuffer

    // Dynamic screen dimensions
    private var screenWidth: Int = EmulatorCore.GBC_SCREEN_WIDTH
    private var screenHeight: Int = EmulatorCore.GBC_SCREEN_HEIGHT
    private var framebuffer = ByteArray(EmulatorCore.GBC_FRAMEBUFFER_SIZE)
    private lateinit var textureBuffer: ByteBuffer

    private var surfaceWidth: Int = 0
    private var surfaceHeight: Int = 0
    private var needsTextureResize = false

    @Volatile
    var isRunning = true

    // Frame timing for ~59.7 fps (Game Boy native rate)
    private val frameTimeNs = 16_742_706L // 1,000,000,000 / 59.7275
    private var lastFrameTime = System.nanoTime()
    private var accumulatedTime = 0L

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        GLES20.glClearColor(0.0f, 0.0f, 0.0f, 1.0f)

        // Create shader program
        program = createProgram(VERTEX_SHADER, FRAGMENT_SHADER)
        positionHandle = GLES20.glGetAttribLocation(program, "aPosition")
        texCoordHandle = GLES20.glGetAttribLocation(program, "aTexCoord")
        textureHandle = GLES20.glGetUniformLocation(program, "uTexture")

        // Create texture
        val textures = IntArray(1)
        GLES20.glGenTextures(1, textures, 0)
        textureId = textures[0]

        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textureId)
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_NEAREST)
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_NEAREST)
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
        GLES20.glTexParameteri(GLES20.GL_TEXTURE_2D, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)

        // Get current screen dimensions from emulator
        updateScreenDimensions()

        // Allocate texture buffer
        val bufferSize = screenWidth * screenHeight * 3
        textureBuffer = ByteBuffer.allocateDirect(bufferSize)
            .order(ByteOrder.nativeOrder())

        // Initialize texture with black
        GLES20.glTexImage2D(
            GLES20.GL_TEXTURE_2D, 0, GLES20.GL_RGB,
            screenWidth, screenHeight, 0,
            GLES20.GL_RGB, GLES20.GL_UNSIGNED_BYTE, textureBuffer
        )
    }

    /**
     * Update screen dimensions from emulator and resize buffers if needed
     */
    private fun updateScreenDimensions() {
        val newWidth = emulatorCore.getScreenWidth()
        val newHeight = emulatorCore.getScreenHeight()

        if (newWidth != screenWidth || newHeight != screenHeight) {
            screenWidth = newWidth
            screenHeight = newHeight
            framebuffer = ByteArray(screenWidth * screenHeight * 3)
            needsTextureResize = true
        }
    }

    /**
     * Resize texture for new screen dimensions
     */
    private fun resizeTexture() {
        val bufferSize = screenWidth * screenHeight * 3
        textureBuffer = ByteBuffer.allocateDirect(bufferSize)
            .order(ByteOrder.nativeOrder())

        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textureId)
        GLES20.glTexImage2D(
            GLES20.GL_TEXTURE_2D, 0, GLES20.GL_RGB,
            screenWidth, screenHeight, 0,
            GLES20.GL_RGB, GLES20.GL_UNSIGNED_BYTE, textureBuffer
        )

        // Recalculate viewport
        if (surfaceWidth > 0 && surfaceHeight > 0) {
            updateViewport()
        }

        needsTextureResize = false
    }

    /**
     * Update viewport to maintain proper scaling
     */
    private fun updateViewport() {
        // Calculate integer scaling to fit screen while maintaining aspect ratio
        val scaleX = surfaceWidth / screenWidth
        val scaleY = surfaceHeight / screenHeight
        val scale = maxOf(1, minOf(scaleX, scaleY))

        val scaledWidth = screenWidth * scale
        val scaledHeight = screenHeight * scale

        // Center the viewport
        val offsetX = (surfaceWidth - scaledWidth) / 2
        val offsetY = (surfaceHeight - scaledHeight) / 2

        GLES20.glViewport(offsetX, offsetY, scaledWidth, scaledHeight)
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        surfaceWidth = width
        surfaceHeight = height

        updateViewport()

        // Create vertex and texcoord buffers for fullscreen quad
        val vertices = floatArrayOf(
            -1.0f, -1.0f,  // bottom-left
             1.0f, -1.0f,  // bottom-right
            -1.0f,  1.0f,  // top-left
             1.0f,  1.0f   // top-right
        )

        val texCoords = floatArrayOf(
            0.0f, 1.0f,  // bottom-left (flipped Y)
            1.0f, 1.0f,  // bottom-right
            0.0f, 0.0f,  // top-left
            1.0f, 0.0f   // top-right
        )

        vertexBuffer = ByteBuffer.allocateDirect(vertices.size * 4)
            .order(ByteOrder.nativeOrder())
            .asFloatBuffer()
            .put(vertices)
        vertexBuffer.position(0)

        texCoordBuffer = ByteBuffer.allocateDirect(texCoords.size * 4)
            .order(ByteOrder.nativeOrder())
            .asFloatBuffer()
            .put(texCoords)
        texCoordBuffer.position(0)
    }

    override fun onDrawFrame(gl: GL10?) {
        if (!isRunning) {
            return
        }

        // Check if screen dimensions have changed (new ROM loaded)
        updateScreenDimensions()
        if (needsTextureResize) {
            resizeTexture()
        }

        // Frame timing - only run emulator frames at the correct rate
        val currentTime = System.nanoTime()
        accumulatedTime += currentTime - lastFrameTime
        lastFrameTime = currentTime

        // Run emulator frames to catch up, but cap to avoid spiral of death
        var framesRun = 0
        while (accumulatedTime >= frameTimeNs && framesRun < 2) {
            emulatorCore.runFrame()
            accumulatedTime -= frameTimeNs
            framesRun++
        }

        // Prevent accumulator from growing too large if we fall behind
        if (accumulatedTime > frameTimeNs * 2) {
            accumulatedTime = 0
        }

        // Get framebuffer
        emulatorCore.getFramebuffer(framebuffer)

        // Update texture
        textureBuffer.clear()
        textureBuffer.put(framebuffer)
        textureBuffer.position(0)

        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textureId)
        GLES20.glTexSubImage2D(
            GLES20.GL_TEXTURE_2D, 0, 0, 0,
            screenWidth, screenHeight,
            GLES20.GL_RGB, GLES20.GL_UNSIGNED_BYTE, textureBuffer
        )

        // Clear and draw
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)

        GLES20.glUseProgram(program)

        GLES20.glActiveTexture(GLES20.GL_TEXTURE0)
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, textureId)
        GLES20.glUniform1i(textureHandle, 0)

        GLES20.glEnableVertexAttribArray(positionHandle)
        GLES20.glVertexAttribPointer(positionHandle, 2, GLES20.GL_FLOAT, false, 0, vertexBuffer)

        GLES20.glEnableVertexAttribArray(texCoordHandle)
        GLES20.glVertexAttribPointer(texCoordHandle, 2, GLES20.GL_FLOAT, false, 0, texCoordBuffer)

        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)

        GLES20.glDisableVertexAttribArray(positionHandle)
        GLES20.glDisableVertexAttribArray(texCoordHandle)

        onFrameCallback?.invoke()
    }

    private fun createProgram(vertexSource: String, fragmentSource: String): Int {
        val vertexShader = loadShader(GLES20.GL_VERTEX_SHADER, vertexSource)
        val fragmentShader = loadShader(GLES20.GL_FRAGMENT_SHADER, fragmentSource)

        val program = GLES20.glCreateProgram()
        GLES20.glAttachShader(program, vertexShader)
        GLES20.glAttachShader(program, fragmentShader)
        GLES20.glLinkProgram(program)

        return program
    }

    private fun loadShader(type: Int, source: String): Int {
        val shader = GLES20.glCreateShader(type)
        GLES20.glShaderSource(shader, source)
        GLES20.glCompileShader(shader)
        return shader
    }

    fun cleanup() {
        if (textureId != 0) {
            GLES20.glDeleteTextures(1, intArrayOf(textureId), 0)
            textureId = 0
        }
        if (program != 0) {
            GLES20.glDeleteProgram(program)
            program = 0
        }
    }
}
