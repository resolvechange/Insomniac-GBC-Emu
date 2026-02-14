package com.insomniacpanda.gbcemu

import android.content.Context
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.util.zip.CRC32

/**
 * Game type enum - GB, GBC, or GBA.
 */
@Serializable
enum class GameType {
    GameBoy,
    GameBoyColor,
    GameBoyAdvance
}

/**
 * CGB compatibility flag matching core Rust enum.
 */
@Serializable
enum class CgbFlag {
    DmgOnly,
    CgbCompatible,
    CgbOnly
}

/**
 * MBC type matching core Rust enum.
 */
@Serializable
enum class MbcType {
    None,
    Mbc1,
    Mbc2,
    Mbc3,
    Mbc5
}

/**
 * A single game entry in the library.
 */
@Serializable
data class LibraryEntry(
    val id: String,
    val title: String,
    val cgbFlag: CgbFlag,
    val mbcType: MbcType,
    val fileName: String,
    val importDate: Long,
    var lastPlayed: Long? = null,
    val hasBattery: Boolean,
    val romSize: Int,
    val crc32: Long,
    val globalChecksum: Int,
    val gameType: GameType = GameType.GameBoyColor  // Default for backwards compatibility
) {
    /**
     * Get ROM filename for storage.
     */
    fun romFilename(): String {
        val ext = when (gameType) {
            GameType.GameBoyAdvance -> "gba"
            GameType.GameBoyColor -> "gbc"
            GameType.GameBoy -> "gb"
        }
        return "$id.$ext"
    }

    /**
     * Get battery save filename.
     */
    fun saveFilename(): String = "$id.sav"

    /**
     * Get state save filename for a slot.
     */
    fun stateFilename(slot: Int): String = "$id.slot$slot.state"

    /**
     * Get type indicator for display.
     */
    fun typeIndicator(): String = when (gameType) {
        GameType.GameBoyAdvance -> "GBA"
        GameType.GameBoyColor -> when (cgbFlag) {
            CgbFlag.DmgOnly -> "DMG"
            CgbFlag.CgbCompatible -> "DMG/CGB"
            CgbFlag.CgbOnly -> "CGB"
        }
        GameType.GameBoy -> "DMG"
    }

    /**
     * Check if this is a GBA game.
     */
    fun isGba(): Boolean = gameType == GameType.GameBoyAdvance

    companion object {
        /**
         * Detect if ROM data is a GBA ROM.
         * GBA ROMs have a fixed value of 0x96 at offset 0xB2.
         */
        private fun isGbaRom(romData: ByteArray): Boolean {
            return romData.size >= 0xB3 && (romData[0xB2].toInt() and 0xFF) == 0x96
        }

        /**
         * Create a LibraryEntry from ROM data (supports GB, GBC, and GBA).
         */
        fun fromRomData(romData: ByteArray, filename: String): LibraryEntry? {
            // Check for GBA ROM first
            if (isGbaRom(romData)) {
                return fromGbaRomData(romData, filename)
            }

            // GB/GBC ROM parsing
            if (romData.size < 0x150) return null

            // Parse header
            val titleEnd = if ((romData[0x143].toInt() and 0x80) != 0) 0x13F else 0x144
            val titleBytes = romData.slice(0x134 until titleEnd)
                .takeWhile { it != 0.toByte() }
                .toByteArray()
            val title = String(titleBytes, Charsets.US_ASCII)

            val cgbFlag = when (romData[0x143].toInt() and 0xFF) {
                0x80 -> CgbFlag.CgbCompatible
                0xC0 -> CgbFlag.CgbOnly
                else -> CgbFlag.DmgOnly
            }

            val gameType = when (cgbFlag) {
                CgbFlag.CgbOnly -> GameType.GameBoyColor
                CgbFlag.CgbCompatible -> GameType.GameBoyColor
                CgbFlag.DmgOnly -> GameType.GameBoy
            }

            val cartType = romData[0x147].toInt() and 0xFF
            val (mbcType, hasBattery) = parseCartType(cartType)

            val romSize = (32 * 1024) shl (romData[0x148].toInt() and 0xFF)

            val globalChecksum = ((romData[0x14E].toInt() and 0xFF) shl 8) or
                    (romData[0x14F].toInt() and 0xFF)

            // Compute CRC32
            val crc = CRC32()
            crc.update(romData)
            val crc32 = crc.value

            val id = String.format("%08X_%04X", crc32, globalChecksum)

            return LibraryEntry(
                id = id,
                title = title,
                cgbFlag = cgbFlag,
                mbcType = mbcType,
                fileName = filename,
                importDate = System.currentTimeMillis() / 1000,
                lastPlayed = null,
                hasBattery = hasBattery,
                romSize = romSize,
                crc32 = crc32,
                globalChecksum = globalChecksum,
                gameType = gameType
            )
        }

        /**
         * Create a LibraryEntry from GBA ROM data.
         */
        private fun fromGbaRomData(romData: ByteArray, filename: String): LibraryEntry? {
            if (romData.size < 0xC0) return null

            // GBA header: Title at 0xA0-0xAB (12 bytes)
            val titleBytes = romData.slice(0xA0 until 0xAC)
                .takeWhile { it != 0.toByte() }
                .toByteArray()
            val title = String(titleBytes, Charsets.US_ASCII).trim()

            // GBA games typically have battery saves for cartridge backup types
            // We'll assume battery support for now (can be refined based on backup type)
            val hasBattery = true

            // Compute CRC32
            val crc = CRC32()
            crc.update(romData)
            val crc32 = crc.value

            // For GBA, use the game code as part of ID
            val gameCodeBytes = romData.slice(0xAC until 0xB0).toByteArray()
            val gameCode = String(gameCodeBytes, Charsets.US_ASCII)

            val id = String.format("GBA_%s_%08X", gameCode, crc32)

            return LibraryEntry(
                id = id,
                title = title.ifEmpty { filename.substringBeforeLast(".") },
                cgbFlag = CgbFlag.DmgOnly,  // Not applicable for GBA
                mbcType = MbcType.None,      // Not applicable for GBA
                fileName = filename,
                importDate = System.currentTimeMillis() / 1000,
                lastPlayed = null,
                hasBattery = hasBattery,
                romSize = romData.size,
                crc32 = crc32,
                globalChecksum = 0,  // GBA doesn't use this
                gameType = GameType.GameBoyAdvance
            )
        }

        private fun parseCartType(code: Int): Pair<MbcType, Boolean> {
            return when (code) {
                0x00 -> Pair(MbcType.None, false)
                0x01 -> Pair(MbcType.Mbc1, false)
                0x02 -> Pair(MbcType.Mbc1, false)
                0x03 -> Pair(MbcType.Mbc1, true)
                0x05 -> Pair(MbcType.Mbc2, false)
                0x06 -> Pair(MbcType.Mbc2, true)
                0x08 -> Pair(MbcType.None, false)
                0x09 -> Pair(MbcType.None, true)
                0x0F -> Pair(MbcType.Mbc3, true)
                0x10 -> Pair(MbcType.Mbc3, true)
                0x11 -> Pair(MbcType.Mbc3, false)
                0x12 -> Pair(MbcType.Mbc3, false)
                0x13 -> Pair(MbcType.Mbc3, true)
                0x19 -> Pair(MbcType.Mbc5, false)
                0x1A -> Pair(MbcType.Mbc5, false)
                0x1B -> Pair(MbcType.Mbc5, true)
                0x1C -> Pair(MbcType.Mbc5, false)
                0x1D -> Pair(MbcType.Mbc5, false)
                0x1E -> Pair(MbcType.Mbc5, true)
                else -> Pair(MbcType.None, false)
            }
        }

        /**
         * Compute game ID from ROM data without creating full entry.
         */
        fun computeGameId(romData: ByteArray): String? {
            // Check for GBA ROM
            if (isGbaRom(romData)) {
                if (romData.size < 0xB0) return null
                val crc = CRC32()
                crc.update(romData)
                val crc32 = crc.value
                val gameCodeBytes = romData.slice(0xAC until 0xB0).toByteArray()
                val gameCode = String(gameCodeBytes, Charsets.US_ASCII)
                return String.format("GBA_%s_%08X", gameCode, crc32)
            }

            // GB/GBC ROM
            if (romData.size < 0x150) return null
            val crc = CRC32()
            crc.update(romData)
            val crc32 = crc.value
            val globalChecksum = ((romData[0x14E].toInt() and 0xFF) shl 8) or
                    (romData[0x14F].toInt() and 0xFF)
            return String.format("%08X_%04X", crc32, globalChecksum)
        }
    }
}

/**
 * The main game library data class.
 */
@Serializable
data class GameLibraryData(
    val version: Int = 1,
    val entries: MutableList<LibraryEntry> = mutableListOf()
)

/**
 * Manager class for the game library.
 */
class GameLibrary(private val context: Context) {
    private val json = Json { prettyPrint = true; ignoreUnknownKeys = true }
    private val libraryDir: File = context.filesDir
    private val romsDir: File = File(libraryDir, "roms")
    private val savesDir: File = File(libraryDir, "saves")
    private val libraryFile: File = File(libraryDir, "library.json")

    private var data: GameLibraryData

    init {
        romsDir.mkdirs()
        savesDir.mkdirs()
        data = loadLibrary()
    }

    private fun loadLibrary(): GameLibraryData {
        return try {
            if (libraryFile.exists()) {
                json.decodeFromString(libraryFile.readText())
            } else {
                GameLibraryData()
            }
        } catch (e: Exception) {
            GameLibraryData()
        }
    }

    private fun saveLibrary() {
        try {
            libraryFile.writeText(json.encodeToString(data))
        } catch (e: Exception) {
            // Ignore save errors
        }
    }

    /**
     * Get all library entries.
     */
    fun getEntries(): List<LibraryEntry> = data.entries.toList()

    /**
     * Get entries sorted by last played.
     */
    fun getEntriesSorted(): List<LibraryEntry> {
        return data.entries.sortedWith(compareBy(
            { -(it.lastPlayed ?: 0) },
            { it.title }
        ))
    }

    /**
     * Find an entry by ID.
     */
    fun findById(id: String): LibraryEntry? {
        return data.entries.find { it.id == id }
    }

    /**
     * Import a ROM into the library.
     */
    fun importRom(romData: ByteArray, filename: String): Result<LibraryEntry> {
        val entry = LibraryEntry.fromRomData(romData, filename)
            ?: return Result.failure(Exception("Failed to parse ROM"))

        if (findById(entry.id) != null) {
            return Result.failure(Exception("Game already in library"))
        }

        // Save ROM file
        val romFile = File(romsDir, entry.romFilename())
        try {
            romFile.writeBytes(romData)
        } catch (e: Exception) {
            return Result.failure(Exception("Failed to save ROM: ${e.message}"))
        }

        data.entries.add(entry)
        saveLibrary()

        return Result.success(entry)
    }

    /**
     * Import or get existing entry for a ROM.
     */
    fun importOrGetEntry(romData: ByteArray, filename: String): Result<LibraryEntry> {
        val gameId = LibraryEntry.computeGameId(romData)
            ?: return Result.failure(Exception("ROM too small"))

        // Check if already exists
        findById(gameId)?.let { return Result.success(it) }

        // Import new
        return importRom(romData, filename)
    }

    /**
     * Load ROM data for an entry.
     */
    fun loadRom(entry: LibraryEntry): ByteArray? {
        val romFile = File(romsDir, entry.romFilename())
        return try {
            romFile.readBytes()
        } catch (e: Exception) {
            null
        }
    }

    /**
     * Get save file path for an entry.
     */
    fun getSavePath(entry: LibraryEntry): File {
        return File(savesDir, entry.saveFilename())
    }

    /**
     * Get state file path for an entry and slot.
     */
    fun getStatePath(entry: LibraryEntry, slot: Int): File {
        return File(savesDir, entry.stateFilename(slot))
    }

    /**
     * Check if a game has a battery save.
     */
    fun hasSave(entry: LibraryEntry): Boolean {
        return getSavePath(entry).exists()
    }

    /**
     * Update last played timestamp.
     */
    fun updateLastPlayed(id: String) {
        findById(id)?.let {
            it.lastPlayed = System.currentTimeMillis() / 1000
            saveLibrary()
        }
    }

    /**
     * Delete a game from the library (ROM only).
     */
    fun deleteGame(id: String) {
        findById(id)?.let { entry ->
            File(romsDir, entry.romFilename()).delete()
            data.entries.removeIf { it.id == id }
            saveLibrary()
        }
    }

    /**
     * Delete a game and all its saves.
     */
    fun deleteGameWithSaves(id: String) {
        findById(id)?.let { entry ->
            // Delete ROM
            File(romsDir, entry.romFilename()).delete()
            // Delete battery save
            getSavePath(entry).delete()
            // Delete state saves
            for (slot in 1..5) {
                getStatePath(entry, slot).delete()
            }
            data.entries.removeIf { it.id == id }
            saveLibrary()
        }
    }

    /**
     * Search entries by title.
     */
    fun search(query: String): List<LibraryEntry> {
        val lowerQuery = query.lowercase()
        return data.entries.filter { it.title.lowercase().contains(lowerQuery) }
    }

    /**
     * Get number of games in library.
     */
    fun size(): Int = data.entries.size

    /**
     * Check if library is empty.
     */
    fun isEmpty(): Boolean = data.entries.isEmpty()
}
