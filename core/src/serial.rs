use serde::{Deserialize, Serialize};

use crate::link::{LinkAdapter, LinkState};

/// Serial link cable interface
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Serial {
    pub transfer_active: bool,
    pub transfer_clock: u32,
    pub incoming_byte: Option<u8>,
    /// Whether we're waiting for a peer response in network mode
    #[serde(skip, default)]
    pub waiting_for_peer: bool,
}

impl Serial {
    pub fn new() -> Self {
        Self {
            transfer_active: false,
            transfer_clock: 0,
            incoming_byte: None,
            waiting_for_peer: false,
        }
    }

    /// Tick the serial port. Returns true if transfer complete (interrupt should fire).
    pub fn tick(&mut self, io: &mut crate::memory::io_registers::IoRegisters, cycles: u32) -> bool {
        if io.sc & 0x80 == 0 {
            return false;
        }

        if io.sc & 0x01 != 0 {
            // Internal clock (master)
            self.transfer_clock += cycles;
            let threshold = if io.sc & 0x02 != 0 { 16 } else { 512 }; // CGB fast vs normal
            if self.transfer_clock >= threshold {
                self.transfer_clock = 0;
                io.sc &= !0x80; // clear transfer flag
                // No connected device: receive 0xFF
                io.sb = self.incoming_byte.take().unwrap_or(0xFF);
                return true;
            }
        }
        false
    }

    /// Send a byte from the other end (for link cable emulation)
    pub fn receive(&mut self, byte: u8) {
        self.incoming_byte = Some(byte);
    }

    /// Network-aware serial tick
    ///
    /// This method handles serial transfers when connected to a network peer.
    /// It coordinates byte exchange over the network and falls back to local
    /// behavior when disconnected.
    ///
    /// Returns true if transfer complete (interrupt should fire).
    pub fn tick_with_link<L: LinkAdapter>(
        &mut self,
        io: &mut crate::memory::io_registers::IoRegisters,
        cycles: u32,
        link: &mut L,
    ) -> bool {
        // Perform periodic link maintenance
        link.tick();

        // If no transfer is active, nothing to do
        if io.sc & 0x80 == 0 {
            self.waiting_for_peer = false;
            return false;
        }

        let is_master = io.sc & 0x01 != 0;
        let is_connected = link.state() == LinkState::Connected;

        // Check for incoming byte from peer
        if let Some(peer_byte) = link.poll_incoming() {
            if is_master {
                // We initiated transfer, peer responded
                self.waiting_for_peer = false;
            } else {
                // Peer initiated (we're slave), send our response
                link.send_byte(io.sb);
            }

            // Complete the transfer
            io.sc &= !0x80; // Clear transfer flag
            io.sb = peer_byte; // Store received byte
            self.transfer_clock = 0;
            return true; // Fire serial interrupt
        }

        // If connected and we're master, initiate network transfer
        if is_master && is_connected && !self.waiting_for_peer {
            link.send_byte(io.sb);
            self.waiting_for_peer = true;
            // Don't complete transfer yet - wait for peer response
            return false;
        }

        // If waiting for peer, check for timeout
        if self.waiting_for_peer {
            self.transfer_clock += cycles;
            // Timeout after ~1 second (at 4MHz, this is 4M cycles)
            // Using a more reasonable timeout for network latency
            let timeout_cycles = 4_000_000; // ~1 second
            if self.transfer_clock >= timeout_cycles {
                // Timeout: complete with 0xFF (no response)
                self.waiting_for_peer = false;
                self.transfer_clock = 0;
                io.sc &= !0x80;
                io.sb = 0xFF;
                return true;
            }
            return false;
        }

        // Fall back to local behavior when not connected
        if !is_connected {
            return self.tick(io, cycles);
        }

        false
    }
}
