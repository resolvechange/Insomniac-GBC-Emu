package com.insomniacpanda.gbcemu

import android.app.AlertDialog
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.text.InputFilter
import android.text.InputType
import android.view.Gravity
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast

/**
 * Manages Link Cable connections via Firebase relay.
 * Provides UI for creating and joining rooms.
 */
class LinkCableManager(
    private val context: Context,
    private val emulatorCore: EmulatorCore
) {
    interface LinkCableListener {
        fun onRoomCreated(roomCode: String)
        fun onRoomJoined(peerName: String)
        fun onDisconnected()
        fun onError(message: String)
    }

    var listener: LinkCableListener? = null
    var currentRoomCode: String? = null
        private set

    private var playerName: String = "Player"
    private val handler = Handler(Looper.getMainLooper())
    private var connectionCheckRunnable: Runnable? = null
    private var roomDialog: AlertDialog? = null

    /**
     * Set the player name for multiplayer
     */
    fun setPlayerName(name: String) {
        playerName = name
    }

    /**
     * Show dialog to create or join a room
     */
    fun showLinkCableDialog() {
        if (emulatorCore.isLinkConnected()) {
            // Show connected status
            showConnectedDialog()
        } else if (currentRoomCode != null) {
            // Show waiting for connection
            showRoomCodeDialog(currentRoomCode!!)
        } else {
            // Show create/join options
            val options = arrayOf("Create Room", "Join Room")

            AlertDialog.Builder(context)
                .setTitle("Link Cable")
                .setItems(options) { _, which ->
                    when (which) {
                        0 -> createRoom()
                        1 -> showJoinRoomDialog()
                    }
                }
                .setNegativeButton("Cancel", null)
                .show()
        }
    }

    /**
     * Show dialog when connected to a peer
     */
    private fun showConnectedDialog() {
        val peerName = emulatorCore.getLinkPeerName() ?: "Unknown"
        val roomCode = currentRoomCode ?: "N/A"

        val layout = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(48, 32, 48, 32)
        }

        val statusText = TextView(context).apply {
            text = "Connected"
            textSize = 18f
            gravity = Gravity.CENTER
            setTextColor(0xFF4CAF50.toInt()) // Green
        }

        val peerText = TextView(context).apply {
            text = "Playing with: $peerName"
            textSize = 16f
            gravity = Gravity.CENTER
            setPadding(0, 16, 0, 0)
        }

        val roomText = TextView(context).apply {
            text = "Room: $roomCode"
            textSize = 14f
            gravity = Gravity.CENTER
            setPadding(0, 8, 0, 0)
            setTextColor(0xFF888888.toInt()) // Gray
        }

        layout.addView(statusText)
        layout.addView(peerText)
        layout.addView(roomText)

        AlertDialog.Builder(context)
            .setTitle("Link Cable")
            .setView(layout)
            .setPositiveButton("OK", null)
            .setNegativeButton("Disconnect") { _, _ ->
                disconnect()
            }
            .show()
    }

    /**
     * Create a new room and get a room code
     */
    fun createRoom() {
        val roomCode = emulatorCore.createRoom(playerName)
        if (roomCode != null) {
            currentRoomCode = roomCode
            showRoomCodeDialog(roomCode)
            listener?.onRoomCreated(roomCode)
        } else {
            Toast.makeText(context, "Failed to create room", Toast.LENGTH_SHORT).show()
            listener?.onError("Failed to create room")
        }
    }

    /**
     * Show dialog with the room code for sharing
     */
    private fun showRoomCodeDialog(roomCode: String) {
        val layout = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(48, 32, 48, 32)
        }

        val codeText = TextView(context).apply {
            text = roomCode
            textSize = 32f
            gravity = Gravity.CENTER
            setTextIsSelectable(true)
            letterSpacing = 0.3f
        }

        val hintText = TextView(context).apply {
            text = "Share this code with your friend"
            textSize = 14f
            gravity = Gravity.CENTER
            setPadding(0, 16, 0, 0)
        }

        val statusText = TextView(context).apply {
            text = "Waiting for player to join..."
            textSize = 12f
            gravity = Gravity.CENTER
            setPadding(0, 24, 0, 0)
        }

        layout.addView(codeText)
        layout.addView(hintText)
        layout.addView(statusText)

        val dialog = AlertDialog.Builder(context)
            .setTitle("Room Created")
            .setView(layout)
            .setPositiveButton("OK", null)
            .setNegativeButton("Cancel") { _, _ ->
                stopConnectionCheck()
                disconnect()
            }
            .setOnDismissListener {
                stopConnectionCheck()
            }
            .create()

        roomDialog = dialog
        dialog.show()

        // Start polling for connection status
        startConnectionCheck(statusText, dialog)
    }

    /**
     * Start polling for connection status
     */
    private fun startConnectionCheck(statusText: TextView, dialog: AlertDialog) {
        connectionCheckRunnable = object : Runnable {
            override fun run() {
                if (emulatorCore.isLinkConnected()) {
                    val peerName = emulatorCore.getLinkPeerName() ?: "Player"
                    statusText.text = "Connected to $peerName!"
                    statusText.setTextColor(0xFF4CAF50.toInt()) // Green color
                    listener?.onRoomJoined(peerName)
                    // Stop checking once connected
                    stopConnectionCheck()
                } else if (dialog.isShowing) {
                    // Keep checking every 500ms
                    handler.postDelayed(this, 500)
                }
            }
        }
        handler.postDelayed(connectionCheckRunnable!!, 500)
    }

    /**
     * Stop the connection status polling
     */
    private fun stopConnectionCheck() {
        connectionCheckRunnable?.let { handler.removeCallbacks(it) }
        connectionCheckRunnable = null
        roomDialog = null
    }

    /**
     * Show dialog to enter a room code
     */
    private fun showJoinRoomDialog() {
        val editText = EditText(context).apply {
            hint = "Enter 6-character code"
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS
            filters = arrayOf(
                InputFilter.LengthFilter(6),
                InputFilter { source, _, _, _, _, _ ->
                    source.toString().uppercase().filter { it.isLetterOrDigit() }
                }
            )
            gravity = Gravity.CENTER
            textSize = 24f
            letterSpacing = 0.2f
        }

        val layout = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 32, 48, 32)
            addView(editText)
        }

        AlertDialog.Builder(context)
            .setTitle("Join Room")
            .setView(layout)
            .setPositiveButton("Join") { _, _ ->
                val code = editText.text.toString().uppercase()
                if (code.length == 6) {
                    joinRoom(code)
                } else {
                    Toast.makeText(context, "Room code must be 6 characters", Toast.LENGTH_SHORT).show()
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    /**
     * Join an existing room
     */
    fun joinRoom(roomCode: String) {
        if (emulatorCore.joinRoom(roomCode, playerName)) {
            currentRoomCode = roomCode
            Toast.makeText(context, "Joining room $roomCode...", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(context, "Failed to join room", Toast.LENGTH_SHORT).show()
            listener?.onError("Failed to join room")
        }
    }

    /**
     * Disconnect from current room
     */
    fun disconnect() {
        emulatorCore.disconnectLink()
        currentRoomCode = null
        Toast.makeText(context, "Disconnected", Toast.LENGTH_SHORT).show()
        listener?.onDisconnected()
    }

    /**
     * Check connection status and notify if peer joined
     */
    fun checkConnectionStatus() {
        if (emulatorCore.isLinkConnected()) {
            val peerName = emulatorCore.getLinkPeerName()
            if (peerName != null) {
                listener?.onRoomJoined(peerName)
            }
        }
    }

    /**
     * Get connection status string for display
     */
    fun getStatusString(): String {
        return when {
            emulatorCore.isLinkConnected() -> {
                val peer = emulatorCore.getLinkPeerName() ?: "Unknown"
                "Connected to $peer"
            }
            currentRoomCode != null -> "Waiting for player..."
            else -> "Disconnected"
        }
    }
}
