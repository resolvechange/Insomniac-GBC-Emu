//! Network protocol definitions for Link Cable emulation
//!
//! This module defines the messages exchanged between two emulator instances
//! to emulate Game Boy Link Cable communication over a network.

use serde::{Deserialize, Serialize};

/// Protocol version for compatibility checking
pub const PROTOCOL_VERSION: u8 = 1;

/// Default port for link cable connections
pub const DEFAULT_PORT: u16 = 7777;

/// Connection state of the link adapter
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkState {
    /// No connection established
    #[default]
    Disconnected,
    /// Attempting to connect
    Connecting,
    /// Connected and ready for transfers
    Connected,
    /// Currently performing a serial transfer
    Transferring,
    /// Connection error occurred
    Error,
}

/// Messages exchanged over the network
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LinkMessage {
    /// Initial handshake message
    Hello {
        version: u8,
        game_hash: u32,
        player_name: String,
    },
    /// Response to Hello
    HelloAck {
        accepted: bool,
        player_name: String,
        reason: Option<String>,
    },
    /// Master initiates a serial transfer
    TransferRequest {
        sequence: u32,
        byte: u8,
    },
    /// Slave responds to a transfer
    TransferResponse {
        sequence: u32,
        byte: u8,
    },
    /// Keepalive ping
    Ping {
        timestamp: u64,
    },
    /// Response to ping (for latency measurement)
    Pong {
        timestamp: u64,
    },
    /// Clean disconnect
    Disconnect,
}

impl LinkMessage {
    /// Serialize message to bytes for network transmission
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        bincode::serialize(self).map_err(|e| e.to_string())
    }

    /// Deserialize message from bytes
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        bincode::deserialize(data).map_err(|e| e.to_string())
    }
}

/// Result of a serial transfer
#[derive(Debug, Clone, Copy)]
pub enum TransferResult {
    /// Transfer completed successfully with received byte
    Complete(u8),
    /// Transfer is still pending
    Pending,
    /// Transfer timed out
    Timeout,
    /// Transfer failed due to disconnection
    Disconnected,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_message_serialization() {
        let msg = LinkMessage::Hello {
            version: PROTOCOL_VERSION,
            game_hash: 0x12345678,
            player_name: "Player1".to_string(),
        };

        let bytes = msg.to_bytes().unwrap();
        let decoded = LinkMessage::from_bytes(&bytes).unwrap();

        match decoded {
            LinkMessage::Hello { version, game_hash, player_name } => {
                assert_eq!(version, PROTOCOL_VERSION);
                assert_eq!(game_hash, 0x12345678);
                assert_eq!(player_name, "Player1");
            }
            _ => panic!("Wrong message type"),
        }
    }

    #[test]
    fn test_transfer_messages() {
        let req = LinkMessage::TransferRequest { sequence: 42, byte: 0xAB };
        let bytes = req.to_bytes().unwrap();
        let decoded = LinkMessage::from_bytes(&bytes).unwrap();

        match decoded {
            LinkMessage::TransferRequest { sequence, byte } => {
                assert_eq!(sequence, 42);
                assert_eq!(byte, 0xAB);
            }
            _ => panic!("Wrong message type"),
        }
    }
}
