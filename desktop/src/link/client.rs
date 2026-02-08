//! TCP Client for Link Cable connections
//!
//! This module implements the client side of the Link Cable connection.
//! The client connects to a host and performs the handshake.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use gbc_core::link::{LinkMessage, PROTOCOL_VERSION};

use super::server::handle_connection;
use super::{NetworkCommand, NetworkEvent};

/// Message framing: 4-byte length prefix (big-endian) followed by message bytes
fn send_message(stream: &mut TcpStream, msg: &LinkMessage) -> Result<(), String> {
    let data = msg.to_bytes()?;
    let len = data.len() as u32;
    let len_bytes = len.to_be_bytes();

    stream.write_all(&len_bytes).map_err(|e| e.to_string())?;
    stream.write_all(&data).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    Ok(())
}

fn recv_message(stream: &mut TcpStream) -> Result<Option<LinkMessage>, String> {
    let mut len_bytes = [0u8; 4];

    match stream.read_exact(&mut len_bytes) {
        Ok(()) => {}
        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
        Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => return Ok(None),
        Err(e) => return Err(e.to_string()),
    }

    let len = u32::from_be_bytes(len_bytes) as usize;
    if len > 1024 * 1024 {
        return Err("Message too large".to_string());
    }

    let mut data = vec![0u8; len];
    stream.read_exact(&mut data).map_err(|e| e.to_string())?;

    LinkMessage::from_bytes(&data).map(Some)
}

/// Run the client
pub fn run_client(
    address: &str,
    cmd_rx: Receiver<NetworkCommand>,
    event_tx: Sender<NetworkEvent>,
    shutdown_flag: Arc<AtomicBool>,
    player_name: String,
    game_hash: u32,
) {
    // Parse address
    let address = if address.contains(':') {
        address.to_string()
    } else {
        format!("{}:{}", address, gbc_core::link::DEFAULT_PORT)
    };

    // Connect to server
    let mut stream = match TcpStream::connect_timeout(
        &address.parse().unwrap_or_else(|_| {
            // Try parsing as a socket address
            format!("{}:{}", address, gbc_core::link::DEFAULT_PORT)
                .parse()
                .unwrap()
        }),
        Duration::from_secs(10),
    ) {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(NetworkEvent::Error(format!("Connection failed: {}", e)));
            return;
        }
    };

    // Set stream options
    let _ = stream.set_read_timeout(Some(Duration::from_millis(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_nodelay(true);

    // Send Hello
    if let Err(e) = send_message(&mut stream, &LinkMessage::Hello {
        version: PROTOCOL_VERSION,
        game_hash,
        player_name: player_name.clone(),
    }) {
        let _ = event_tx.send(NetworkEvent::Error(format!("Failed to send Hello: {}", e)));
        return;
    }

    // Wait for HelloAck
    let peer_name = loop {
        if shutdown_flag.load(Ordering::SeqCst) {
            return;
        }

        match recv_message(&mut stream) {
            Ok(Some(LinkMessage::HelloAck { accepted, player_name: server_name, reason })) => {
                if !accepted {
                    let msg = reason.unwrap_or_else(|| "Connection rejected".to_string());
                    let _ = event_tx.send(NetworkEvent::Error(msg));
                    return;
                }
                break server_name;
            }
            Ok(Some(_)) => {
                let _ = event_tx.send(NetworkEvent::Error("Unexpected message during handshake".to_string()));
                return;
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) => {
                let _ = event_tx.send(NetworkEvent::Error(format!("Handshake failed: {}", e)));
                return;
            }
        }
    };

    // Handshake complete
    let _ = event_tx.send(NetworkEvent::Connected { peer_name: peer_name.clone() });

    // Use shared connection handler (not as server)
    handle_connection(stream, cmd_rx, event_tx, shutdown_flag, player_name, game_hash, false);
}
