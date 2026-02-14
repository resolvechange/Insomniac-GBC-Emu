package com.insomniacpanda.gbcemu

/**
 * JNI wrapper for the native GBC/GBA emulator core.
 * All native methods are implemented in the rust-bridge crate.
 * Automatically detects ROM type and uses appropriate emulator.
 */
class EmulatorCore {
    companion object {
        init {
            System.loadLibrary("gbc_android")
        }

        // Button constants matching the Rust Button enum
        const val BUTTON_A = 0
        const val BUTTON_B = 1
        const val BUTTON_SELECT = 2
        const val BUTTON_START = 3
        const val BUTTON_RIGHT = 4
        const val BUTTON_LEFT = 5
        const val BUTTON_UP = 6
        const val BUTTON_DOWN = 7
        const val BUTTON_L = 8      // GBA L shoulder
        const val BUTTON_R = 9      // GBA R shoulder

        // Game type constants
        const val GAME_TYPE_GB = 0
        const val GAME_TYPE_GBC = 1
        const val GAME_TYPE_GBA = 2

        // Default screen dimensions (GBC)
        const val GBC_SCREEN_WIDTH = 160
        const val GBC_SCREEN_HEIGHT = 144
        const val GBC_FRAMEBUFFER_SIZE = GBC_SCREEN_WIDTH * GBC_SCREEN_HEIGHT * 3 // RGB888

        // GBA screen dimensions
        const val GBA_SCREEN_WIDTH = 240
        const val GBA_SCREEN_HEIGHT = 160
        const val GBA_FRAMEBUFFER_SIZE = GBA_SCREEN_WIDTH * GBA_SCREEN_HEIGHT * 3 // RGB888

        // Legacy constants for backwards compatibility
        const val SCREEN_WIDTH = GBC_SCREEN_WIDTH
        const val SCREEN_HEIGHT = GBC_SCREEN_HEIGHT
        const val FRAMEBUFFER_SIZE = GBC_FRAMEBUFFER_SIZE

        // Audio settings
        const val SAMPLE_RATE = 44100
        const val AUDIO_BUFFER_SIZE = 2048

        @JvmStatic
        external fun nativeInit()

        /**
         * Apply a patch (IPS/UPS/BPS) to ROM data
         * Returns the patched ROM data, or null on failure
         */
        @JvmStatic
        fun applyPatch(romData: ByteArray, patchData: ByteArray): ByteArray? {
            return nativeApplyPatch(romData, patchData)
        }

        @JvmStatic
        private external fun nativeApplyPatch(rom: ByteArray, patch: ByteArray): ByteArray?

        /**
         * Get the last error message from the native layer (clears it)
         */
        @JvmStatic
        fun getLastError(): String? = nativeGetLastError()

        @JvmStatic
        private external fun nativeGetLastError(): String?
    }

    private var nativePtr: Long = 0

    /**
     * Create the emulator instance
     */
    fun create() {
        if (nativePtr == 0L) {
            nativePtr = nativeCreate()
        }
    }

    /**
     * Destroy the emulator instance
     */
    fun destroy() {
        if (nativePtr != 0L) {
            nativeDestroy(nativePtr)
            nativePtr = 0
        }
    }

    /**
     * Check if emulator is initialized
     */
    fun isInitialized(): Boolean = nativePtr != 0L

    /**
     * Load a ROM from byte array
     */
    fun loadRom(romData: ByteArray): Boolean {
        return if (nativePtr != 0L) {
            nativeLoadRom(nativePtr, romData)
        } else {
            false
        }
    }

    /**
     * Run one frame of emulation
     */
    fun runFrame() {
        if (nativePtr != 0L) {
            nativeRunFrame(nativePtr)
        }
    }

    /**
     * Get framebuffer data (RGB888)
     */
    fun getFramebuffer(buffer: ByteArray) {
        if (nativePtr != 0L) {
            nativeGetFramebuffer(nativePtr, buffer)
        }
    }

    /**
     * Check if a new frame is ready
     */
    fun frameReady(): Boolean {
        return if (nativePtr != 0L) {
            nativeFrameReady(nativePtr)
        } else {
            false
        }
    }

    /**
     * Get current screen width (depends on loaded ROM type)
     */
    fun getScreenWidth(): Int {
        return if (nativePtr != 0L) {
            nativeGetScreenWidth(nativePtr)
        } else {
            GBC_SCREEN_WIDTH
        }
    }

    /**
     * Get current screen height (depends on loaded ROM type)
     */
    fun getScreenHeight(): Int {
        return if (nativePtr != 0L) {
            nativeGetScreenHeight(nativePtr)
        } else {
            GBC_SCREEN_HEIGHT
        }
    }

    /**
     * Get current game type (GAME_TYPE_GB, GAME_TYPE_GBC, or GAME_TYPE_GBA)
     */
    fun getGameType(): Int {
        return if (nativePtr != 0L) {
            nativeGetGameType(nativePtr)
        } else {
            GAME_TYPE_GBC
        }
    }

    /**
     * Check if current game is GBA
     */
    fun isGba(): Boolean = getGameType() == GAME_TYPE_GBA

    /**
     * Get framebuffer size for current game type
     */
    fun getFramebufferSize(): Int = getScreenWidth() * getScreenHeight() * 3

    /**
     * Set the audio sample rate for the APU
     */
    fun setSampleRate(sampleRate: Int) {
        if (nativePtr != 0L) {
            nativeSetSampleRate(nativePtr, sampleRate)
        }
    }

    /**
     * Get audio samples (interleaved stereo float)
     * Returns number of sample pairs written
     */
    fun getAudioSamples(buffer: FloatArray): Int {
        return if (nativePtr != 0L) {
            nativeGetAudioSamples(nativePtr, buffer)
        } else {
            0
        }
    }

    /**
     * Press a button
     */
    fun pressButton(button: Int) {
        if (nativePtr != 0L) {
            nativePressButton(nativePtr, button)
        }
    }

    /**
     * Release a button
     */
    fun releaseButton(button: Int) {
        if (nativePtr != 0L) {
            nativeReleaseButton(nativePtr, button)
        }
    }

    /**
     * Save emulator state
     */
    fun saveState(): ByteArray? {
        return if (nativePtr != 0L) {
            nativeSaveState(nativePtr)
        } else {
            null
        }
    }

    /**
     * Load emulator state
     */
    fun loadState(state: ByteArray): Boolean {
        return if (nativePtr != 0L) {
            nativeLoadState(nativePtr, state)
        } else {
            false
        }
    }

    /**
     * Get battery save data (cartridge RAM)
     */
    fun getSaveData(): ByteArray? {
        return if (nativePtr != 0L) {
            nativeGetSaveData(nativePtr)
        } else {
            null
        }
    }

    /**
     * Load battery save data
     */
    fun loadSaveData(data: ByteArray) {
        if (nativePtr != 0L) {
            nativeLoadSaveData(nativePtr, data)
        }
    }

    // Link Cable functions
    /**
     * Create a room for multiplayer, returns room code
     */
    fun createRoom(playerName: String): String? {
        return if (nativePtr != 0L) {
            nativeCreateRoom(nativePtr, playerName)
        } else {
            null
        }
    }

    /**
     * Join a room for multiplayer
     */
    fun joinRoom(roomCode: String, playerName: String): Boolean {
        return if (nativePtr != 0L) {
            nativeJoinRoom(nativePtr, roomCode, playerName)
        } else {
            false
        }
    }

    /**
     * Disconnect from multiplayer
     */
    fun disconnectLink() {
        if (nativePtr != 0L) {
            nativeDisconnectLink(nativePtr)
        }
    }

    /**
     * Check if link is connected
     */
    fun isLinkConnected(): Boolean {
        return if (nativePtr != 0L) {
            nativeLinkIsConnected(nativePtr)
        } else {
            false
        }
    }

    /**
     * Get peer name
     */
    fun getLinkPeerName(): String? {
        return if (nativePtr != 0L) {
            nativeLinkGetPeerName(nativePtr)
        } else {
            null
        }
    }

    // Native methods
    private external fun nativeCreate(): Long
    private external fun nativeDestroy(ptr: Long)
    private external fun nativeLoadRom(ptr: Long, rom: ByteArray): Boolean
    private external fun nativeRunFrame(ptr: Long)
    private external fun nativeGetFramebuffer(ptr: Long, buffer: ByteArray)
    private external fun nativeFrameReady(ptr: Long): Boolean
    private external fun nativeGetScreenWidth(ptr: Long): Int
    private external fun nativeGetScreenHeight(ptr: Long): Int
    private external fun nativeGetGameType(ptr: Long): Int
    private external fun nativeSetSampleRate(ptr: Long, sampleRate: Int)
    private external fun nativeGetAudioSamples(ptr: Long, buffer: FloatArray): Int
    private external fun nativePressButton(ptr: Long, button: Int)
    private external fun nativeReleaseButton(ptr: Long, button: Int)
    private external fun nativeSaveState(ptr: Long): ByteArray?
    private external fun nativeLoadState(ptr: Long, state: ByteArray): Boolean
    private external fun nativeGetSaveData(ptr: Long): ByteArray?
    private external fun nativeLoadSaveData(ptr: Long, data: ByteArray)
    private external fun nativeCreateRoom(ptr: Long, playerName: String): String?
    private external fun nativeJoinRoom(ptr: Long, roomCode: String, playerName: String): Boolean
    private external fun nativeDisconnectLink(ptr: Long)
    private external fun nativeLinkIsConnected(ptr: Long): Boolean
    private external fun nativeLinkGetPeerName(ptr: Long): String?
}
