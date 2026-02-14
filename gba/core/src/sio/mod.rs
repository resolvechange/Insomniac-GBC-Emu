//! GBA Serial I/O (SIO) Emulation
//!
//! Implements GBA link cable functionality for multiplayer games.
//!
//! # Supported Modes
//! - Normal Mode (8-bit and 32-bit): Simple point-to-point transfer
//! - Multiplayer Mode: Up to 4 players, 16-bit data per player
//!
//! # Architecture
//! The SIO module integrates with an external link adapter (trait) that handles
//! the actual networking. This allows different backends (Firebase relay, TCP, etc.)

use serde::{Deserialize, Serialize};

use crate::interrupt::{signal_irq, Interrupt, SharedInterruptFlags};

/// SIO communication modes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SioMode {
    /// 8-bit normal mode
    Normal8,
    /// 32-bit normal mode
    Normal32,
    /// Multiplayer mode (up to 4 players, 16-bit data)
    Multiplayer,
    /// UART mode (not implemented)
    Uart,
    /// JoyBus mode (not implemented)
    JoyBus,
    /// General purpose mode (GPIO)
    GeneralPurpose,
}

/// GBA link data types for network transfer
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GbaLinkData {
    /// Normal mode 8-bit data
    Normal8(u8),
    /// Normal mode 32-bit data
    Normal32(u32),
    /// Multiplayer mode data with player ID
    Multi { player_id: u8, data: u16 },
}

/// Trait for GBA link cable adapters
///
/// Implemented by frontends to provide network connectivity.
/// Similar to GBC's LinkAdapter but with GBA-specific data types.
pub trait GbaLinkAdapter: Send {
    /// Get current connection state
    fn is_connected(&self) -> bool;

    /// Check if we are the parent (master) in multiplayer mode
    fn is_parent(&self) -> bool;

    /// Get assigned player ID (0 = parent, 1-3 = children)
    fn get_player_id(&self) -> u8;

    /// Poll for incoming data from peer
    fn poll_data(&mut self) -> Option<GbaLinkData>;

    /// Send data to peer(s)
    fn send_data(&mut self, data: GbaLinkData);

    /// Perform periodic maintenance (keepalive, event processing)
    fn tick(&mut self);

    /// Disconnect from peer
    fn disconnect(&mut self);

    /// Get peer player name (if connected)
    fn peer_name(&self) -> Option<&str> {
        None
    }
}

/// No-op link adapter for single-player mode
#[derive(Debug, Default, Clone)]
pub struct NoGbaLink;

impl GbaLinkAdapter for NoGbaLink {
    fn is_connected(&self) -> bool {
        false
    }

    fn is_parent(&self) -> bool {
        true
    }

    fn get_player_id(&self) -> u8 {
        0
    }

    fn poll_data(&mut self) -> Option<GbaLinkData> {
        None
    }

    fn send_data(&mut self, _data: GbaLinkData) {
        // No peer to send to
    }

    fn tick(&mut self) {
        // Nothing to do
    }

    fn disconnect(&mut self) {
        // Already disconnected
    }
}

/// SIOCNT register bits for Normal mode
mod siocnt_normal {
    /// SC (bit 0): Shift Clock - 0=External, 1=Internal (master)
    pub const SC_INTERNAL: u16 = 1 << 0;
    /// SI (bit 2): State of SI terminal (directly readable)
    pub const SI: u16 = 1 << 2;
    /// SO (bit 3): State of SO terminal (directly readable/writable)
    pub const SO: u16 = 1 << 3;
    /// Start/Busy (bit 7): Start transfer / Transfer in progress
    pub const START: u16 = 1 << 7;
    /// Transfer length (bit 12): 0=8-bit, 1=32-bit
    pub const LENGTH_32: u16 = 1 << 12;
    /// IRQ Enable (bit 14)
    pub const IRQ_ENABLE: u16 = 1 << 14;
}

/// SIOCNT register bits for Multiplayer mode
mod siocnt_multi {
    /// Baud Rate (bits 0-1): 0=9600, 1=38400, 2=57600, 3=115200
    pub const BAUD_MASK: u16 = 0x3;
    /// SI terminal (bit 2): 0=Parent, 1=Child
    pub const SI_CHILD: u16 = 1 << 2;
    /// SD (bit 3): 1=Data received
    pub const SD: u16 = 1 << 3;
    /// ID (bits 4-5): Player ID (0-3)
    pub const ID_MASK: u16 = 0x3 << 4;
    pub const ID_SHIFT: u16 = 4;
    /// Error (bit 6): 1=Error during transfer
    pub const ERROR: u16 = 1 << 6;
    /// Start/Busy (bit 7): Start transfer (parent only) / Transfer in progress
    pub const START: u16 = 1 << 7;
    /// Multiplayer mode (bits 12-13 = 10)
    pub const MODE_MULTI: u16 = 0x2 << 12;
    /// IRQ Enable (bit 14)
    pub const IRQ_ENABLE: u16 = 1 << 14;
}

/// RCNT register bits for mode selection
mod rcnt {
    /// General Purpose mode (bit 15 = 1, bit 14 = 0)
    pub const MODE_GP: u16 = 1 << 15;
    /// Multiplayer/Normal/UART mode (bit 15 = 0)
    pub const MODE_SERIAL: u16 = 0;
}

/// Transfer timing in CPU cycles
mod timing {
    /// 8-bit normal mode transfer cycles (~256 cycles at 256 kbit/s)
    pub const NORMAL_8BIT: u32 = 256;
    /// 32-bit normal mode transfer cycles (~2048 cycles)
    pub const NORMAL_32BIT: u32 = 2048;
    /// Multiplayer mode transfer cycles (~560 cycles at 115200 baud)
    pub const MULTIPLAYER: u32 = 560;
}

/// SIO state machine
#[derive(Clone, Serialize, Deserialize)]
pub struct Sio {
    /// SIOCNT register (0x04000128)
    pub siocnt: u16,

    /// RCNT register (0x04000134) - Mode select
    pub rcnt: u16,

    /// 8-bit data register (0x0400012A)
    pub siodata8: u8,

    /// 32-bit data register (0x04000120)
    pub siodata32: u32,

    /// Multiplayer data registers (0x04000120-0x04000126)
    pub siomulti: [u16; 4],

    /// Data to send in multiplayer mode (0x0400012A)
    pub siomlt_send: u16,

    /// Transfer in progress
    pub transfer_active: bool,

    /// Cycles remaining for current transfer
    pub transfer_cycles: u32,

    /// Interrupt flags (shared with other components)
    #[serde(skip)]
    #[serde(default)]
    interrupt_flags: Option<SharedInterruptFlags>,
}

impl Default for Sio {
    fn default() -> Self {
        Self::new()
    }
}

impl Sio {
    /// Create a new SIO instance
    pub fn new() -> Self {
        Self {
            siocnt: 0,
            rcnt: 0,
            siodata8: 0,
            siodata32: 0,
            siomulti: [0xFFFF; 4], // Default to 0xFFFF (no data)
            siomlt_send: 0,
            transfer_active: false,
            transfer_cycles: 0,
            interrupt_flags: None,
        }
    }

    /// Connect interrupt flags for IRQ signaling
    pub fn connect_irq(&mut self, interrupt_flags: SharedInterruptFlags) {
        self.interrupt_flags = Some(interrupt_flags);
    }

    /// Get the current SIO mode based on RCNT and SIOCNT
    pub fn get_mode(&self) -> SioMode {
        // Check RCNT bit 15 for GP mode
        if self.rcnt & rcnt::MODE_GP != 0 {
            return SioMode::GeneralPurpose;
        }

        // Normal/Multiplayer/UART mode selection from SIOCNT bits 12-13
        match (self.siocnt >> 12) & 0x3 {
            0 => {
                // Normal mode - check bit 12 for 8/32-bit
                if self.siocnt & siocnt_normal::LENGTH_32 != 0 {
                    SioMode::Normal32
                } else {
                    SioMode::Normal8
                }
            }
            1 => SioMode::Multiplayer,
            2 => SioMode::Uart,
            3 => SioMode::JoyBus,
            _ => unreachable!(),
        }
    }

    /// Check if this device is the master (using internal clock)
    pub fn is_master(&self) -> bool {
        match self.get_mode() {
            SioMode::Normal8 | SioMode::Normal32 => {
                self.siocnt & siocnt_normal::SC_INTERNAL != 0
            }
            SioMode::Multiplayer => {
                // Parent = SI low
                self.siocnt & siocnt_multi::SI_CHILD == 0
            }
            _ => true,
        }
    }

    /// Get player ID in multiplayer mode
    pub fn get_player_id(&self) -> u8 {
        ((self.siocnt & siocnt_multi::ID_MASK) >> siocnt_multi::ID_SHIFT) as u8
    }

    /// Read a SIO register
    pub fn read_register(&self, addr: u32) -> u16 {
        match addr {
            // SIODATA32 low / SIOMULTI0
            0x0400_0120 => self.siomulti[0],
            // SIODATA32 high / SIOMULTI1
            0x0400_0122 => self.siomulti[1],
            // SIOMULTI2
            0x0400_0124 => self.siomulti[2],
            // SIOMULTI3
            0x0400_0126 => self.siomulti[3],
            // SIOCNT
            0x0400_0128 => self.siocnt,
            // SIODATA8 / SIOMLT_SEND (lower byte is SIODATA8)
            0x0400_012A => self.siomlt_send,
            // RCNT
            0x0400_0134 => self.rcnt,
            _ => {
                trace!("SIO: Unhandled read from {:08X}", addr);
                0
            }
        }
    }

    /// Write a SIO register without link adapter (for BusIO)
    /// Transfer initiation is deferred to when tick() is called with a link adapter
    pub fn write_register_simple(&mut self, addr: u32, value: u16) {
        match addr {
            // SIODATA32 low / SIOMULTI0 (read-only in multi mode)
            0x0400_0120 => {
                match self.get_mode() {
                    SioMode::Normal32 => {
                        self.siodata32 = (self.siodata32 & 0xFFFF_0000) | (value as u32);
                    }
                    _ => {
                        // Multi mode: slots are read-only during transfer
                    }
                }
            }
            // SIODATA32 high / SIOMULTI1
            0x0400_0122 => {
                match self.get_mode() {
                    SioMode::Normal32 => {
                        self.siodata32 = (self.siodata32 & 0x0000_FFFF) | ((value as u32) << 16);
                    }
                    _ => {}
                }
            }
            // SIOCNT
            0x0400_0128 => {
                self.siocnt = value;
                // Note: Transfer initiation is handled in tick() when link adapter is available
            }
            // SIODATA8 / SIOMLT_SEND
            0x0400_012A => {
                self.siomlt_send = value;
                self.siodata8 = value as u8;
            }
            // RCNT
            0x0400_0134 => {
                self.rcnt = value;
            }
            _ => {
                trace!("SIO: Unhandled write to {:08X} = {:04X}", addr, value);
            }
        }
    }

    /// Write a SIO register with link adapter (for network-aware writes)
    pub fn write_register(&mut self, addr: u32, value: u16, link: &mut dyn GbaLinkAdapter) {
        let old_siocnt = self.siocnt;
        self.write_register_simple(addr, value);

        // Handle transfer initiation for SIOCNT writes
        if addr == 0x0400_0128 {
            let start_bit = match self.get_mode() {
                SioMode::Normal8 | SioMode::Normal32 => siocnt_normal::START,
                SioMode::Multiplayer => siocnt_multi::START,
                _ => 0,
            };

            if start_bit != 0
                && (value & start_bit) != 0
                && (old_siocnt & start_bit) == 0
                && !self.transfer_active
            {
                self.start_transfer(link);
            }
        }
    }

    /// Check if a transfer should be started (called from tick with link adapter)
    pub fn check_pending_transfer(&mut self, link: &mut dyn GbaLinkAdapter) {
        if self.transfer_active {
            return;
        }

        let start_bit = match self.get_mode() {
            SioMode::Normal8 | SioMode::Normal32 => siocnt_normal::START,
            SioMode::Multiplayer => siocnt_multi::START,
            _ => return,
        };

        if (self.siocnt & start_bit) != 0 {
            self.start_transfer(link);
        }
    }

    /// Start a serial transfer
    fn start_transfer(&mut self, link: &mut dyn GbaLinkAdapter) {
        if self.transfer_active {
            return;
        }

        self.transfer_active = true;

        match self.get_mode() {
            SioMode::Normal8 => {
                self.transfer_cycles = timing::NORMAL_8BIT;
                if link.is_connected() && self.is_master() {
                    link.send_data(GbaLinkData::Normal8(self.siodata8));
                }
            }
            SioMode::Normal32 => {
                self.transfer_cycles = timing::NORMAL_32BIT;
                if link.is_connected() && self.is_master() {
                    link.send_data(GbaLinkData::Normal32(self.siodata32));
                }
            }
            SioMode::Multiplayer => {
                self.transfer_cycles = timing::MULTIPLAYER;

                // In multiplayer, update player ID from link adapter
                if link.is_connected() {
                    let player_id = link.get_player_id();
                    self.siocnt = (self.siocnt & !siocnt_multi::ID_MASK)
                        | ((player_id as u16) << siocnt_multi::ID_SHIFT);

                    // Set SI bit based on whether we're parent or child
                    if link.is_parent() {
                        self.siocnt &= !siocnt_multi::SI_CHILD;
                    } else {
                        self.siocnt |= siocnt_multi::SI_CHILD;
                    }

                    // Send our data
                    link.send_data(GbaLinkData::Multi {
                        player_id,
                        data: self.siomlt_send,
                    });
                }
            }
            _ => {
                // Unsupported modes complete immediately
                self.transfer_active = false;
                self.siocnt &= !siocnt_normal::START;
            }
        }
    }

    /// Advance the SIO state by the given number of CPU cycles
    ///
    /// Returns true if an interrupt should be triggered
    pub fn tick(&mut self, cycles: u32, link: &mut dyn GbaLinkAdapter) -> bool {
        // Always tick the link adapter for event processing
        link.tick();

        if !self.transfer_active {
            // Check for incoming data even when not transferring
            self.check_incoming_data(link);
            return false;
        }

        // Decrement transfer cycles
        self.transfer_cycles = self.transfer_cycles.saturating_sub(cycles);

        if self.transfer_cycles == 0 {
            self.complete_transfer(link)
        } else {
            false
        }
    }

    /// Check for incoming data from link adapter
    fn check_incoming_data(&mut self, link: &mut dyn GbaLinkAdapter) {
        while let Some(data) = link.poll_data() {
            match data {
                GbaLinkData::Normal8(byte) => {
                    self.siodata8 = byte;
                }
                GbaLinkData::Normal32(word) => {
                    self.siodata32 = word;
                }
                GbaLinkData::Multi { player_id, data } => {
                    if player_id < 4 {
                        self.siomulti[player_id as usize] = data;
                    }
                }
            }
        }
    }

    /// Complete a serial transfer
    fn complete_transfer(&mut self, link: &mut dyn GbaLinkAdapter) -> bool {
        self.transfer_active = false;

        // Clear start/busy bit
        match self.get_mode() {
            SioMode::Normal8 | SioMode::Normal32 => {
                self.siocnt &= !siocnt_normal::START;

                // Receive data from peer
                if let Some(data) = link.poll_data() {
                    match data {
                        GbaLinkData::Normal8(byte) => self.siodata8 = byte,
                        GbaLinkData::Normal32(word) => self.siodata32 = word,
                        _ => {}
                    }
                }
            }
            SioMode::Multiplayer => {
                self.siocnt &= !siocnt_multi::START;

                // Receive all player data
                while let Some(data) = link.poll_data() {
                    if let GbaLinkData::Multi { player_id, data } = data {
                        if player_id < 4 {
                            self.siomulti[player_id as usize] = data;
                        }
                    }
                }

                // Set SD (data received) bit
                self.siocnt |= siocnt_multi::SD;
            }
            _ => {}
        }

        // Check if IRQ is enabled and signal it
        let irq_enabled = match self.get_mode() {
            SioMode::Normal8 | SioMode::Normal32 => {
                self.siocnt & siocnt_normal::IRQ_ENABLE != 0
            }
            SioMode::Multiplayer => {
                self.siocnt & siocnt_multi::IRQ_ENABLE != 0
            }
            _ => false,
        };

        if irq_enabled {
            if let Some(ref irq_flags) = self.interrupt_flags {
                signal_irq(irq_flags, Interrupt::SerialCommunication);
            }
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sio_mode_detection() {
        let mut sio = Sio::new();

        // Default should be Normal8
        assert_eq!(sio.get_mode(), SioMode::Normal8);

        // Set to Normal32
        sio.siocnt = siocnt_normal::LENGTH_32;
        assert_eq!(sio.get_mode(), SioMode::Normal32);

        // Set to Multiplayer (bits 12-13 = 01)
        sio.siocnt = 0x2000;
        assert_eq!(sio.get_mode(), SioMode::Multiplayer);

        // Set to General Purpose via RCNT
        sio.rcnt = rcnt::MODE_GP;
        assert_eq!(sio.get_mode(), SioMode::GeneralPurpose);
    }

    #[test]
    fn test_no_link_adapter() {
        let mut adapter = NoGbaLink;

        assert!(!adapter.is_connected());
        assert!(adapter.is_parent());
        assert_eq!(adapter.get_player_id(), 0);
        assert!(adapter.poll_data().is_none());

        adapter.send_data(GbaLinkData::Normal8(0x42));
        adapter.tick();
        adapter.disconnect();

        // All operations should be no-ops
        assert!(!adapter.is_connected());
    }
}
