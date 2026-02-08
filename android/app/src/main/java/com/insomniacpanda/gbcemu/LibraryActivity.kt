package com.insomniacpanda.gbcemu

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.view.LayoutInflater
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.TextView
import android.widget.Toast
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.google.android.material.floatingactionbutton.FloatingActionButton

class LibraryActivity : AppCompatActivity() {

    companion object {
        const val RESULT_GAME_ID = "game_id"
    }

    private lateinit var gameLibrary: GameLibrary
    private lateinit var adapter: GameAdapter
    private lateinit var recyclerView: RecyclerView
    private lateinit var emptyView: TextView

    private val importRomLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        uri?.let { importRom(it) }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_library)

        supportActionBar?.apply {
            title = "Game Library"
            setDisplayHomeAsUpEnabled(true)
        }

        gameLibrary = GameLibrary(this)

        recyclerView = findViewById(R.id.recyclerView)
        emptyView = findViewById(R.id.emptyView)

        adapter = GameAdapter(
            entries = gameLibrary.getEntriesSorted(),
            onPlay = { entry -> playGame(entry) },
            onDelete = { entry -> showDeleteDialog(entry) },
            hasSave = { entry -> gameLibrary.hasSave(entry) }
        )

        recyclerView.layoutManager = LinearLayoutManager(this)
        recyclerView.adapter = adapter

        findViewById<FloatingActionButton>(R.id.fabImport).setOnClickListener {
            importRomLauncher.launch(arrayOf(
                "application/octet-stream",
                "application/x-gameboy-rom",
                "application/x-gameboy-color-rom",
                "*/*"
            ))
        }

        updateEmptyState()
    }

    override fun onCreateOptionsMenu(menu: Menu): Boolean {
        menuInflater.inflate(R.menu.library_menu, menu)
        return true
    }

    override fun onOptionsItemSelected(item: MenuItem): Boolean {
        return when (item.itemId) {
            android.R.id.home -> {
                finish()
                true
            }
            R.id.action_import -> {
                importRomLauncher.launch(arrayOf(
                    "application/octet-stream",
                    "application/x-gameboy-rom",
                    "application/x-gameboy-color-rom",
                    "*/*"
                ))
                true
            }
            else -> super.onOptionsItemSelected(item)
        }
    }

    private fun importRom(uri: Uri) {
        try {
            contentResolver.openInputStream(uri)?.use { inputStream ->
                val romData = inputStream.readBytes()
                val filename = getFileName(uri)

                gameLibrary.importRom(romData, filename).fold(
                    onSuccess = { entry ->
                        Toast.makeText(this, "Imported: ${entry.title}", Toast.LENGTH_SHORT).show()
                        refreshList()
                    },
                    onFailure = { error ->
                        Toast.makeText(this, error.message, Toast.LENGTH_SHORT).show()
                    }
                )
            }
        } catch (e: Exception) {
            Toast.makeText(this, "Failed to import: ${e.message}", Toast.LENGTH_SHORT).show()
        }
    }

    private fun getFileName(uri: Uri): String {
        var name = "Unknown.gb"
        contentResolver.query(uri, null, null, null, null)?.use { cursor ->
            val nameIndex = cursor.getColumnIndex(android.provider.OpenableColumns.DISPLAY_NAME)
            if (cursor.moveToFirst() && nameIndex >= 0) {
                name = cursor.getString(nameIndex)
            }
        }
        return name
    }

    private fun playGame(entry: LibraryEntry) {
        val resultIntent = Intent().apply {
            putExtra(RESULT_GAME_ID, entry.id)
        }
        setResult(Activity.RESULT_OK, resultIntent)
        finish()
    }

    private fun showDeleteDialog(entry: LibraryEntry) {
        val items = arrayOf("Delete ROM only", "Delete ROM and saves")

        AlertDialog.Builder(this)
            .setTitle("Delete ${entry.title}?")
            .setItems(items) { _, which ->
                when (which) {
                    0 -> {
                        gameLibrary.deleteGame(entry.id)
                        Toast.makeText(this, "Deleted ROM", Toast.LENGTH_SHORT).show()
                        refreshList()
                    }
                    1 -> {
                        gameLibrary.deleteGameWithSaves(entry.id)
                        Toast.makeText(this, "Deleted ROM and saves", Toast.LENGTH_SHORT).show()
                        refreshList()
                    }
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun refreshList() {
        adapter.updateEntries(gameLibrary.getEntriesSorted())
        updateEmptyState()
    }

    private fun updateEmptyState() {
        if (gameLibrary.isEmpty()) {
            recyclerView.visibility = View.GONE
            emptyView.visibility = View.VISIBLE
        } else {
            recyclerView.visibility = View.VISIBLE
            emptyView.visibility = View.GONE
        }
    }
}

/**
 * RecyclerView adapter for game entries.
 */
class GameAdapter(
    private var entries: List<LibraryEntry>,
    private val onPlay: (LibraryEntry) -> Unit,
    private val onDelete: (LibraryEntry) -> Unit,
    private val hasSave: (LibraryEntry) -> Boolean
) : RecyclerView.Adapter<GameAdapter.ViewHolder>() {

    class ViewHolder(view: View) : RecyclerView.ViewHolder(view) {
        val typeText: TextView = view.findViewById(R.id.typeText)
        val titleText: TextView = view.findViewById(R.id.titleText)
        val saveIndicator: ImageView = view.findViewById(R.id.saveIndicator)
        val playButton: View = view.findViewById(R.id.playButton)
        val deleteButton: View = view.findViewById(R.id.deleteButton)
    }

    override fun onCreateViewHolder(parent: ViewGroup, viewType: Int): ViewHolder {
        val view = LayoutInflater.from(parent.context)
            .inflate(R.layout.item_game, parent, false)
        return ViewHolder(view)
    }

    override fun onBindViewHolder(holder: ViewHolder, position: Int) {
        val entry = entries[position]

        holder.typeText.text = entry.typeIndicator()
        holder.typeText.setTextColor(when (entry.cgbFlag) {
            CgbFlag.CgbOnly -> 0xFF64B4FF.toInt()
            CgbFlag.CgbCompatible -> 0xFFB4B464.toInt()
            CgbFlag.DmgOnly -> 0xFF969696.toInt()
        })

        // Use filename without extension as display title (more descriptive than ROM header)
        val displayTitle = entry.fileName
            .substringBeforeLast(".")  // Remove extension
            .ifEmpty { entry.title }   // Fall back to ROM header title
        holder.titleText.text = displayTitle

        holder.saveIndicator.visibility = if (hasSave(entry)) View.VISIBLE else View.INVISIBLE

        holder.playButton.setOnClickListener { onPlay(entry) }
        holder.deleteButton.setOnClickListener { onDelete(entry) }

        holder.itemView.setOnClickListener { onPlay(entry) }
    }

    override fun getItemCount(): Int = entries.size

    fun updateEntries(newEntries: List<LibraryEntry>) {
        entries = newEntries
        notifyDataSetChanged()
    }
}
