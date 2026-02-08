//! Link Cable Emulation
//!
//! This module provides the infrastructure for Game Boy Link Cable emulation.
//! The core defines a `LinkAdapter` trait that frontends implement for networking.
//!
//! # Architecture
//!
//! The Game Boy Link Cable is a synchronous serial protocol where two devices
//! exchange one byte simultaneously per transfer. One device acts as "master"
//! (uses internal clock) and one as "slave" (uses external clock).
//!
//! # Usage
//!
//! Frontends implement `LinkAdapter` to provide networking (TCP, WebSocket, etc.).
//! The emulator core uses this trait to exchange bytes during serial transfers.

pub mod protocol;

pub use protocol::{LinkMessage, LinkState, TransferResult, PROTOCOL_VERSION, DEFAULT_PORT};

/// Trait for link cable adapters
///
/// This trait is implemented by frontends to provide network connectivity.
/// The core emulator calls these methods during serial port emulation.
pub trait LinkAdapter: Send {
    /// Get the current connection state
    fn state(&self) -> LinkState;

    /// Check for and retrieve an incoming byte from the peer
    ///
    /// Returns `Some(byte)` if a byte has been received, `None` otherwise.
    /// This is non-blocking and should be called every tick.
    fn poll_incoming(&mut self) -> Option<u8>;

    /// Send a byte to the peer
    ///
    /// This initiates or responds to a serial transfer depending on master/slave role.
    fn send_byte(&mut self, byte: u8);

    /// Check if we're waiting for a peer response
    fn is_transfer_pending(&self) -> bool;

    /// Perform periodic maintenance (keepalive, etc.)
    ///
    /// Called every emulator tick. Implementations should handle:
    /// - Sending periodic pings
    /// - Checking for timeouts
    /// - Processing incoming network data
    fn tick(&mut self);

    /// Disconnect from the peer
    fn disconnect(&mut self);

    /// Get the current latency in milliseconds (if known)
    fn latency_ms(&self) -> Option<u32> {
        None
    }

    /// Get peer player name (if connected)
    fn peer_name(&self) -> Option<&str> {
        None
    }
}

/// No-op implementation for single-player mode
///
/// This is used when no network connection is active.
/// All operations are no-ops, allowing the emulator to run normally.
#[derive(Debug, Default, Clone)]
pub struct NoLink;

impl LinkAdapter for NoLink {
    fn state(&self) -> LinkState {
        LinkState::Disconnected
    }

    fn poll_incoming(&mut self) -> Option<u8> {
        None
    }

    fn send_byte(&mut self, _byte: u8) {
        // No peer to send to
    }

    fn is_transfer_pending(&self) -> bool {
        false
    }

    fn tick(&mut self) {
        // Nothing to do
    }

    fn disconnect(&mut self) {
        // Already disconnected
    }
}

impl NoLink {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_link_adapter() {
        let mut adapter = NoLink::new();

        assert_eq!(adapter.state(), LinkState::Disconnected);
        assert!(adapter.poll_incoming().is_none());
        assert!(!adapter.is_transfer_pending());

        adapter.send_byte(0x42);
        adapter.tick();
        adapter.disconnect();

        // All operations should be no-ops
        assert_eq!(adapter.state(), LinkState::Disconnected);
    }
}
