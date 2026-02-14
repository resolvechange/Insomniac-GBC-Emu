package com.insomniacpanda.gbcemu

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.opengl.GLSurfaceView
import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : AppCompatActivity() {

    companion object {
        private const val PREFS_NAME = "GBCEmuPrefs"
        private const val KEY_PLAYER_NAME = "playerName"
        private const val KEY_LAST_ROM_URI = "lastRomUri"
        private const val KEY_VOLUME = "volume"

        private const val REQUEST_CODE_OPEN_ROM = 1001
    }

    private lateinit var emulatorCore: EmulatorCore
    private lateinit var audioPlayer: AudioPlayer
    private lateinit var linkCableManager: LinkCableManager
    private lateinit var gameLibrary: GameLibrary
    // Chromecast disabled - no credentials configured
    // private lateinit var castManager: CastManager

    private var glSurfaceView: GLSurfaceView? = null
    private var renderer: EmulatorRenderer? = null
    private var inputHandler: InputHandler? = null

    private var isRomLoaded = false
    private var isPaused = false
    private var currentRomUri: Uri? = null
    private var currentRomName: String? = null
    private var currentGameId: String? = null

    private val openRomLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        uri?.let { loadRom(it) }
    }

    private val libraryLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        if (result.resultCode == RESULT_OK) {
            result.data?.getStringExtra(LibraryActivity.RESULT_GAME_ID)?.let { gameId ->
                loadGameFromLibrary(gameId)
            }
        }
    }

    // Patcher state
    private var patcherRomData: ByteArray? = null
    private var patcherRomName: String? = null

    private val patcherRomLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        uri?.let { loadRomForPatcher(it) }
    }

    private val patcherPatchLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        uri?.let { applyPatchFile(it) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Initialize native library
        EmulatorCore.nativeInit()

        // Create emulator core
        emulatorCore = EmulatorCore()
        emulatorCore.create()

        // Create audio player
        audioPlayer = AudioPlayer(emulatorCore)

        // Create game library
        gameLibrary = GameLibrary(this)

        // Create link cable manager
        linkCableManager = LinkCableManager(this, emulatorCore)
        linkCableManager.listener = object : LinkCableManager.LinkCableListener {
            override fun onRoomCreated(roomCode: String) {
                runOnUiThread {
                    Toast.makeText(this@MainActivity, "Room created: $roomCode", Toast.LENGTH_LONG).show()
                }
            }

            override fun onRoomJoined(peerName: String) {
                runOnUiThread {
                    Toast.makeText(this@MainActivity, "Connected to $peerName", Toast.LENGTH_SHORT).show()
                }
            }

            override fun onDisconnected() {
                runOnUiThread {
                    Toast.makeText(this@MainActivity, "Disconnected", Toast.LENGTH_SHORT).show()
                }
            }

            override fun onError(message: String) {
                runOnUiThread {
                    Toast.makeText(this@MainActivity, "Link error: $message", Toast.LENGTH_SHORT).show()
                }
            }
        }

        // Chromecast disabled - no credentials configured
        // castManager = CastManager(this)
        // castManager.initialize()

        // Load player name and volume from preferences
        val prefs = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
        val playerName = prefs.getString(KEY_PLAYER_NAME, "Player") ?: "Player"
        linkCableManager.setPlayerName(playerName)

        val savedVolume = prefs.getFloat(KEY_VOLUME, 1.0f)
        audioPlayer.volume = savedVolume

        // Set up UI
        setupUI()

        // Hide system UI for immersive mode
        hideSystemUI()

        // Handle intent (e.g., opening ROM file directly)
        handleIntent(intent)
    }

    private fun setupUI() {
        // Create main layout
        val rootLayout = FrameLayout(this)
        rootLayout.setBackgroundColor(0xFF000000.toInt())

        // Create GLSurfaceView for emulator rendering
        glSurfaceView = GLSurfaceView(this).apply {
            setEGLContextClientVersion(2)
            renderer = EmulatorRenderer(emulatorCore)
            this@MainActivity.renderer = renderer
            setRenderer(renderer)
            renderMode = GLSurfaceView.RENDERMODE_CONTINUOUSLY
        }
        rootLayout.addView(glSurfaceView, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT
        ))

        // Create input handler overlay
        inputHandler = InputHandler(this).apply {
            emulatorCore = this@MainActivity.emulatorCore
            onMenuButtonClick = { showMainMenu() }
        }
        rootLayout.addView(inputHandler, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT
        ))

        setContentView(rootLayout)
    }

    private fun hideSystemUI() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.let {
                it.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = (
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                or View.SYSTEM_UI_FLAG_FULLSCREEN
                or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                or View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            )
        }

        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    override fun onCreateOptionsMenu(menu: Menu): Boolean {
        menuInflater.inflate(R.menu.main_menu, menu)
        // Chromecast disabled - no credentials configured
        // castManager.setupCastButton(menu, R.id.media_route_menu_item)
        return true
    }

    override fun onOptionsItemSelected(item: MenuItem): Boolean {
        return when (item.itemId) {
            R.id.action_game_library -> {
                openGameLibrary()
                true
            }
            R.id.action_open_rom -> {
                openRom()
                true
            }
            R.id.action_save_state -> {
                saveState()
                true
            }
            R.id.action_load_state -> {
                loadState()
                true
            }
            R.id.action_link_cable -> {
                linkCableManager.showLinkCableDialog()
                true
            }
            R.id.action_settings -> {
                showSettings()
                true
            }
            else -> super.onOptionsItemSelected(item)
        }
    }

    private fun openGameLibrary() {
        val intent = Intent(this, LibraryActivity::class.java)
        libraryLauncher.launch(intent)
    }

    private fun loadGameFromLibrary(gameId: String) {
        val entry = gameLibrary.findById(gameId) ?: return
        val romData = gameLibrary.loadRom(entry) ?: run {
            Toast.makeText(this, "Failed to load ROM: ${EmulatorCore.getLastError() ?: "Unknown error"}", Toast.LENGTH_LONG).show()
            return
        }

        if (emulatorCore.loadRom(romData)) {
            isRomLoaded = true
            currentGameId = entry.id
            currentRomName = entry.title.ifEmpty { entry.fileName }

            // Enable GBA shoulder buttons if needed
            updateInputForGameType()

            // Start audio
            audioPlayer.start()

            // Load battery save from library
            loadBatterySaveFromLibrary(entry)

            // Update last played
            gameLibrary.updateLastPlayed(entry.id)

            Toast.makeText(this, "Loaded: ${entry.title}", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(this, "Failed to load ROM: ${EmulatorCore.getLastError() ?: "Unknown error"}", Toast.LENGTH_LONG).show()
        }
    }

    /**
     * Update input handler based on current game type
     */
    private fun updateInputForGameType() {
        inputHandler?.showShoulderButtons = emulatorCore.isGba()
    }

    private fun loadBatterySaveFromLibrary(entry: LibraryEntry) {
        val saveFile = gameLibrary.getSavePath(entry)
        if (saveFile.exists()) {
            try {
                val data = saveFile.readBytes()
                emulatorCore.loadSaveData(data)
            } catch (e: Exception) {
                // Ignore errors loading save
            }
        }
    }

    private fun openRom() {
        openRomLauncher.launch(arrayOf(
            "application/octet-stream",
            "application/x-gameboy-rom",
            "application/x-gameboy-color-rom",
            "application/x-gba-rom"
        ))
    }

    private fun loadRom(uri: Uri) {
        try {
            contentResolver.openInputStream(uri)?.use { inputStream ->
                val romData = inputStream.readBytes()
                val filename = getFileName(uri)

                // Auto-import to library
                gameLibrary.importOrGetEntry(romData, filename).fold(
                    onSuccess = { entry ->
                        if (emulatorCore.loadRom(romData)) {
                            isRomLoaded = true
                            currentRomUri = uri
                            currentRomName = entry.title.ifEmpty { entry.fileName }
                            currentGameId = entry.id

                            // Enable GBA shoulder buttons if needed
                            updateInputForGameType()

                            // Start audio
                            audioPlayer.start()

                            // Load battery save from library
                            loadBatterySaveFromLibrary(entry)

                            // Update last played
                            gameLibrary.updateLastPlayed(entry.id)

                            Toast.makeText(this, "Loaded: $currentRomName", Toast.LENGTH_SHORT).show()

                            // Save last ROM URI
                            getSharedPreferences(PREFS_NAME, MODE_PRIVATE).edit()
                                .putString(KEY_LAST_ROM_URI, uri.toString())
                                .apply()

                            // Take persistable permission
                            try {
                                contentResolver.takePersistableUriPermission(
                                    uri,
                                    Intent.FLAG_GRANT_READ_URI_PERMISSION
                                )
                            } catch (e: Exception) {
                                // Permission not available, ignore
                            }
                        } else {
                            Toast.makeText(this, "Failed to load ROM: ${EmulatorCore.getLastError() ?: "Unknown error"}", Toast.LENGTH_LONG).show()
                        }
                    },
                    onFailure = { error ->
                        // Fall back to direct load
                        loadRomDirectly(romData, uri)
                    }
                )
            }
        } catch (e: Exception) {
            Toast.makeText(this, "Error loading ROM: ${e.message}", Toast.LENGTH_SHORT).show()
        }
    }

    private fun loadRomDirectly(romData: ByteArray, uri: Uri) {
        if (emulatorCore.loadRom(romData)) {
            isRomLoaded = true
            currentRomUri = uri
            currentRomName = getFileName(uri)
            currentGameId = null

            // Enable GBA shoulder buttons if needed
            updateInputForGameType()

            // Start audio
            audioPlayer.start()

            // Load battery save from original path
            loadBatterySave()

            Toast.makeText(this, "Loaded: $currentRomName", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(this, "Failed to load ROM: ${EmulatorCore.getLastError() ?: "Unknown error"}", Toast.LENGTH_LONG).show()
        }
    }

    private fun getFileName(uri: Uri): String {
        var name = "Unknown"
        contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val nameIndex = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
            if (cursor.moveToFirst() && nameIndex >= 0) {
                name = cursor.getString(nameIndex)
            }
        }
        return name
    }

    private fun getSaveDir(): File {
        val dir = File(filesDir, "saves")
        if (!dir.exists()) dir.mkdirs()
        return dir
    }

    private fun getBatterySaveFile(): File? {
        // Use library path if game is from library
        currentGameId?.let { id ->
            gameLibrary.findById(id)?.let { entry ->
                return gameLibrary.getSavePath(entry)
            }
        }
        // Fall back to original behavior
        val romName = currentRomName?.substringBeforeLast('.') ?: return null
        return File(getSaveDir(), "$romName.sav")
    }

    private fun getStateFile(slot: Int): File? {
        // Use library path if game is from library
        currentGameId?.let { id ->
            gameLibrary.findById(id)?.let { entry ->
                return gameLibrary.getStatePath(entry, slot)
            }
        }
        // Fall back to original behavior
        val romName = currentRomName?.substringBeforeLast('.') ?: return null
        return File(getSaveDir(), "$romName.slot$slot.state")
    }

    private fun getSlotInfo(slot: Int): String {
        val file = getStateFile(slot)
        return if (file?.exists() == true) {
            val date = SimpleDateFormat("MMM d, HH:mm", Locale.getDefault())
                .format(Date(file.lastModified()))
            " - $date"
        } else {
            " (Empty)"
        }
    }

    private fun loadBatterySave() {
        getBatterySaveFile()?.let { file ->
            if (file.exists()) {
                try {
                    val data = file.readBytes()
                    emulatorCore.loadSaveData(data)
                } catch (e: Exception) {
                    // Ignore errors loading save
                }
            }
        }
    }

    private fun saveBatterySave() {
        if (!isRomLoaded) return

        getBatterySaveFile()?.let { file ->
            emulatorCore.getSaveData()?.let { data ->
                try {
                    file.writeBytes(data)
                } catch (e: Exception) {
                    // Ignore errors saving
                }
            }
        }
    }

    private fun saveState() {
        if (!isRomLoaded) {
            Toast.makeText(this, "No ROM loaded", Toast.LENGTH_SHORT).show()
            return
        }
        showSlotDialog("Save State") { slot ->
            saveStateToSlot(slot)
        }
    }

    private fun loadState() {
        if (!isRomLoaded) {
            Toast.makeText(this, "No ROM loaded", Toast.LENGTH_SHORT).show()
            return
        }
        showSlotDialog("Load State") { slot ->
            loadStateFromSlot(slot)
        }
    }

    private fun showSlotDialog(title: String, onSelect: (Int) -> Unit) {
        val slots = (1..5).map { "Slot $it${getSlotInfo(it)}" }.toTypedArray()
        AlertDialog.Builder(this)
            .setTitle(title)
            .setItems(slots) { _, which -> onSelect(which + 1) }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun saveStateToSlot(slot: Int) {
        getStateFile(slot)?.let { file ->
            emulatorCore.saveState()?.let { state ->
                try {
                    file.writeBytes(state)
                    Toast.makeText(this, "Saved to slot $slot", Toast.LENGTH_SHORT).show()
                } catch (e: Exception) {
                    Toast.makeText(this, "Failed to save state", Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    private fun loadStateFromSlot(slot: Int) {
        getStateFile(slot)?.let { file ->
            if (file.exists()) {
                try {
                    val state = file.readBytes()
                    if (emulatorCore.loadState(state)) {
                        Toast.makeText(this, "Loaded slot $slot", Toast.LENGTH_SHORT).show()
                    } else {
                        Toast.makeText(this, "Failed to load state", Toast.LENGTH_SHORT).show()
                    }
                } catch (e: Exception) {
                    Toast.makeText(this, "Failed to load state", Toast.LENGTH_SHORT).show()
                }
            } else {
                Toast.makeText(this, "Slot $slot is empty", Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun showMainMenu() {
        val items = arrayOf(
            "Game Library",
            "Open ROM",
            "Apply Patch",
            "Save State",
            "Load State",
            "Link Cable",
            "Volume",
            "Settings"
        )

        AlertDialog.Builder(this)
            .setTitle("Menu")
            .setItems(items) { _, which ->
                when (which) {
                    0 -> openGameLibrary()
                    1 -> openRom()
                    2 -> showPatcherDialog()
                    3 -> saveState()
                    4 -> loadState()
                    5 -> linkCableManager.showLinkCableDialog()
                    6 -> showVolumeDialog()
                    7 -> showSettings()
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    // ========== Patcher Functions ==========

    private fun showPatcherDialog() {
        AlertDialog.Builder(this)
            .setTitle("ROM Patcher")
            .setMessage("Select a ROM file to patch, then select the patch file (.ips, .ups, or .bps)")
            .setPositiveButton("Select ROM") { _, _ ->
                patcherRomLauncher.launch(arrayOf(
                    "application/octet-stream",
                    "*/*"
                ))
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun loadRomForPatcher(uri: Uri) {
        try {
            contentResolver.openInputStream(uri)?.use { inputStream ->
                patcherRomData = inputStream.readBytes()
                patcherRomName = getFileName(uri)

                // Now prompt for patch file
                AlertDialog.Builder(this)
                    .setTitle("ROM Loaded")
                    .setMessage("ROM: $patcherRomName\n\nNow select the patch file to apply.")
                    .setPositiveButton("Select Patch") { _, _ ->
                        patcherPatchLauncher.launch(arrayOf(
                            "application/octet-stream",
                            "*/*"
                        ))
                    }
                    .setNegativeButton("Cancel") { _, _ ->
                        patcherRomData = null
                        patcherRomName = null
                    }
                    .show()
            }
        } catch (e: Exception) {
            Toast.makeText(this, "Failed to load ROM: ${e.message}", Toast.LENGTH_SHORT).show()
            patcherRomData = null
            patcherRomName = null
        }
    }

    private fun applyPatchFile(uri: Uri) {
        val romData = patcherRomData
        val romName = patcherRomName

        if (romData == null || romName == null) {
            Toast.makeText(this, "No ROM loaded", Toast.LENGTH_SHORT).show()
            return
        }

        try {
            contentResolver.openInputStream(uri)?.use { inputStream ->
                val patchData = inputStream.readBytes()
                val patchName = getFileName(uri)

                // Apply the patch
                val patchedRom = EmulatorCore.applyPatch(romData, patchData)

                if (patchedRom != null) {
                    // Generate output filename
                    val baseName = romName.substringBeforeLast(".")
                    val ext = romName.substringAfterLast(".", "gb")
                    val patchedName = "${baseName}_patched.$ext"

                    // Show options dialog
                    AlertDialog.Builder(this)
                        .setTitle("Patch Applied!")
                        .setMessage("Successfully patched $romName with $patchName\n\nWhat would you like to do?")
                        .setPositiveButton("Import to Library") { _, _ ->
                            importPatchedRom(patchedRom, patchedName)
                        }
                        .setNeutralButton("Play Now") { _, _ ->
                            playPatchedRom(patchedRom, patchedName)
                        }
                        .setNegativeButton("Cancel", null)
                        .show()
                } else {
                    Toast.makeText(this, "Failed to apply patch - invalid format or incompatible", Toast.LENGTH_LONG).show()
                }
            }
        } catch (e: Exception) {
            Toast.makeText(this, "Failed to apply patch: ${e.message}", Toast.LENGTH_LONG).show()
        } finally {
            // Clear patcher state
            patcherRomData = null
            patcherRomName = null
        }
    }

    private fun importPatchedRom(romData: ByteArray, filename: String) {
        gameLibrary.importRom(romData, filename).fold(
            onSuccess = { entry ->
                Toast.makeText(this, "Imported: ${entry.title}", Toast.LENGTH_SHORT).show()
            },
            onFailure = { error ->
                Toast.makeText(this, "Import failed: ${error.message}", Toast.LENGTH_SHORT).show()
            }
        )
    }

    private fun playPatchedRom(romData: ByteArray, filename: String) {
        // Import first then load
        gameLibrary.importOrGetEntry(romData, filename).fold(
            onSuccess = { entry ->
                loadGameFromLibrary(entry.id)
            },
            onFailure = { error ->
                // If import fails, try loading directly
                if (emulatorCore.loadRom(romData)) {
                    currentRomName = filename
                    currentRomUri = null
                    currentGameId = null
                    isRomLoaded = true
                    updateInputForGameType()
                    audioPlayer.start()
                    Toast.makeText(this, "Loaded: $filename", Toast.LENGTH_SHORT).show()
                } else {
                    Toast.makeText(this, "Failed to load ROM: ${EmulatorCore.getLastError() ?: "Unknown error"}", Toast.LENGTH_LONG).show()
                }
            }
        )
    }

    // ========== Volume ==========

    private fun showVolumeDialog() {
        val currentVolume = (audioPlayer.volume * 100).toInt()

        val seekBar = android.widget.SeekBar(this).apply {
            max = 100
            progress = currentVolume
            setPadding(48, 16, 48, 16)
        }

        val label = android.widget.TextView(this).apply {
            text = "$currentVolume%"
            textAlignment = android.view.View.TEXT_ALIGNMENT_CENTER
            setPadding(0, 16, 0, 0)
        }

        seekBar.setOnSeekBarChangeListener(object : android.widget.SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(sb: android.widget.SeekBar?, progress: Int, fromUser: Boolean) {
                label.text = "$progress%"
                audioPlayer.volume = progress / 100f
            }
            override fun onStartTrackingTouch(sb: android.widget.SeekBar?) {}
            override fun onStopTrackingTouch(sb: android.widget.SeekBar?) {}
        })

        val layout = android.widget.LinearLayout(this).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            addView(label)
            addView(seekBar)
        }

        AlertDialog.Builder(this)
            .setTitle("Volume")
            .setView(layout)
            .setPositiveButton("OK") { _, _ ->
                getSharedPreferences(PREFS_NAME, MODE_PRIVATE).edit()
                    .putFloat(KEY_VOLUME, audioPlayer.volume)
                    .apply()
            }
            .setNegativeButton("Cancel") { _, _ ->
                val saved = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
                    .getFloat(KEY_VOLUME, 1.0f)
                audioPlayer.volume = saved
            }
            .show()
    }

    // ========== Settings Functions ==========

    private fun showSettings() {
        val items = arrayOf("Change Player Name", "About")

        AlertDialog.Builder(this)
            .setTitle("Settings")
            .setItems(items) { _, which ->
                when (which) {
                    0 -> showChangeNameDialog()
                    1 -> showAboutDialog()
                }
            }
            .show()
    }

    private fun showChangeNameDialog() {
        val prefs = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
        val currentName = prefs.getString(KEY_PLAYER_NAME, "Player") ?: "Player"

        val editText = android.widget.EditText(this).apply {
            setText(currentName)
            setSelection(currentName.length)
        }

        AlertDialog.Builder(this)
            .setTitle("Player Name")
            .setView(editText)
            .setPositiveButton("Save") { _, _ ->
                val newName = editText.text.toString().trim()
                if (newName.isNotEmpty()) {
                    prefs.edit().putString(KEY_PLAYER_NAME, newName).apply()
                    linkCableManager.setPlayerName(newName)
                    Toast.makeText(this, "Name changed to $newName", Toast.LENGTH_SHORT).show()
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun showAboutDialog() {
        AlertDialog.Builder(this)
            .setTitle("Insomniac Panda Emulator")
            .setMessage("A Game Boy / Game Boy Color / Game Boy Advance emulator\n\nFeatures:\n- GBC Link Cable multiplayer\n- Auto ROM type detection\n- Gamepad support\n- Save states")
            .setPositiveButton("OK", null)
            .show()
    }

    private fun handleIntent(intent: Intent) {
        if (intent.action == Intent.ACTION_VIEW) {
            intent.data?.let { uri ->
                loadRom(uri)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIntent(intent)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (inputHandler?.handleKeyEvent(event) == true) {
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (inputHandler?.handleKeyEvent(event) == true) {
            return true
        }
        return super.onKeyUp(keyCode, event)
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (inputHandler?.handleMotionEvent(event) == true) {
            return true
        }
        return super.onGenericMotionEvent(event)
    }

    override fun onResume() {
        super.onResume()
        glSurfaceView?.onResume()
        renderer?.isRunning = true

        if (isRomLoaded && !isPaused) {
            audioPlayer.resume()
        }
    }

    override fun onPause() {
        super.onPause()
        glSurfaceView?.onPause()
        renderer?.isRunning = false
        audioPlayer.pause()

        // Save battery when pausing
        saveBatterySave()
    }

    override fun onDestroy() {
        super.onDestroy()

        // Save battery before destroying
        saveBatterySave()

        audioPlayer.stop()
        linkCableManager.disconnect()
        // Chromecast disabled
        // castManager.release()
        emulatorCore.destroy()
    }
}
