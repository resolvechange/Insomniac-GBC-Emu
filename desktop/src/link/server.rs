//! TCP Server for Link Cable hosting
//!
//! This module implements the server side of the Link Cable connection.
//! The server listens on a port and accepts a single client connection.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use gbc_core::link::{LinkMessage, PROTOCOL_VERSION};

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

/// Run the server
pub fn run_server(
    port: u16,
    cmd_rx: Receiver<NetworkCommand>,
    event_tx: Sender<NetworkEvent>,
    shutdown_flag: Arc<AtomicBool>,
    player_name: String,
    game_hash: u32,
) {
    // Bind to the port
    let listener = match TcpListener::bind(format!("0.0.0.0:{}", port)) {
        Ok(l) => l,
        Err(e) => {
            let _ = event_tx.send(NetworkEvent::Error(format!("Failed to bind: {}", e)));
            return;
        }
    };

    // Set non-blocking for accept so we can check shutdown flag
    if let Err(e) = listener.set_nonblocking(true) {
        let _ = event_tx.send(NetworkEvent::Error(format!("Failed to set non-blocking: {}", e)));
        return;
    }

    // Wait for a connection
    let stream = loop {
        if shutdown_flag.load(Ordering::SeqCst) {
            return;
        }

        match listener.accept() {
            Ok((stream, addr)) => {
                println!("Client connected from {}", addr);
                break stream;
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => {
                let _ = event_tx.send(NetworkEvent::Error(format!("Accept failed: {}", e)));
                return;
            }
        }
    };

    // Set stream to blocking with timeout for message loop
    if let Err(e) = stream.set_nonblocking(false) {
        let _ = event_tx.send(NetworkEvent::Error(format!("Failed to set blocking: {}", e)));
        return;
    }
    let _ = stream.set_read_timeout(Some(Duration::from_millis(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    // Run the connection handler
    handle_connection(stream, cmd_rx, event_tx, shutdown_flag, player_name, game_hash, true);
}

/// Handle an established connection
pub fn handle_connection(
    mut stream: TcpStream,
    cmd_rx: Receiver<NetworkCommand>,
    event_tx: Sender<NetworkEvent>,
    shutdown_flag: Arc<AtomicBool>,
    player_name: String,
    game_hash: u32,
    is_server: bool,
) {
    // Perform handshake
    if is_server {
        // Wait for Hello from client
        loop {
            if shutdown_flag.load(Ordering::SeqCst) {
                return;
            }

            match recv_message(&mut stream) {
                Ok(Some(LinkMessage::Hello { version, game_hash: client_hash, player_name: client_name })) => {
                    if version != PROTOCOL_VERSION {
                        let _ = send_message(&mut stream, &LinkMessage::HelloAck {
                            accepted: false,
                            player_name: player_name.clone(),
                            reason: Some(format!("Version mismatch: expected {}, got {}", PROTOCOL_VERSION, version)),
                        });
                        let _ = event_tx.send(NetworkEvent::Error("Protocol version mismatch".to_string()));
                        return;
                    }

                    // Warn about game hash mismatch but don't reject
                    if game_hash != 0 && client_hash != 0 && game_hash != client_hash {
                        eprintln!("Warning: Game hash mismatch (may be different ROMs)");
                    }

                    // Accept connection
                    if let Err(e) = send_message(&mut stream, &LinkMessage::HelloAck {
                        accepted: true,
                        player_name: player_name.clone(),
                        reason: None,
                    }) {
                        let _ = event_tx.send(NetworkEvent::Error(format!("Failed to send HelloAck: {}", e)));
                        return;
                    }

                    let _ = event_tx.send(NetworkEvent::Connected { peer_name: client_name });
                    break;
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
        }
    }

    // Message loop
    let mut transfer_sequence: u32 = 0;

    loop {
        if shutdown_flag.load(Ordering::SeqCst) {
            let _ = send_message(&mut stream, &LinkMessage::Disconnect);
            break;
        }

        // Check for commands from main thread
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                NetworkCommand::SendByte(byte) => {
                    transfer_sequence = transfer_sequence.wrapping_add(1);
                    if let Err(e) = send_message(&mut stream, &LinkMessage::TransferRequest {
                        sequence: transfer_sequence,
                        byte,
                    }) {
                        let _ = event_tx.send(NetworkEvent::Error(format!("Send failed: {}", e)));
                        let _ = event_tx.send(NetworkEvent::Disconnected);
                        return;
                    }
                }
                NetworkCommand::SendPing(timestamp) => {
                    let _ = send_message(&mut stream, &LinkMessage::Ping { timestamp });
                }
                NetworkCommand::Disconnect | NetworkCommand::Shutdown => {
                    let _ = send_message(&mut stream, &LinkMessage::Disconnect);
                    let _ = event_tx.send(NetworkEvent::Disconnected);
                    return;
                }
            }
        }

        // Check for incoming messages
        match recv_message(&mut stream) {
            Ok(Some(msg)) => {
                match msg {
                    LinkMessage::TransferRequest { sequence: _, byte } => {
                        // Peer initiated transfer, send our response
                        let _ = event_tx.send(NetworkEvent::ReceivedByte(byte));
                        // Note: The emulator will call send_byte() with our response
                        // after receiving this event, which will send TransferResponse
                    }
                    LinkMessage::TransferResponse { byte, .. } => {
                        // Response to our transfer request
                        let _ = event_tx.send(NetworkEvent::ReceivedByte(byte));
                    }
                    LinkMessage::Ping { timestamp } => {
                        let _ = send_message(&mut stream, &LinkMessage::Pong { timestamp });
                    }
                    LinkMessage::Pong { timestamp } => {
                        let _ = event_tx.send(NetworkEvent::PongReceived(timestamp));
                    }
                    LinkMessage::Disconnect => {
                        let _ = event_tx.send(NetworkEvent::Disconnected);
                        return;
                    }
                    LinkMessage::Hello { .. } | LinkMessage::HelloAck { .. } => {
                        // Ignore handshake messages after connection
                    }
                }
            }
            Ok(None) => {
                // No message available, brief sleep
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(e) => {
                if e.contains("connection") || e.contains("reset") || e.contains("broken") {
                    let _ = event_tx.send(NetworkEvent::Disconnected);
                } else {
                    let _ = event_tx.send(NetworkEvent::Error(e));
                }
                return;
            }
        }
    }

    let _ = event_tx.send(NetworkEvent::Disconnected);
}
