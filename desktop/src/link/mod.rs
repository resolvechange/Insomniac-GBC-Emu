//! Desktop Network Link Cable Implementation
//!
//! This module provides networking for Game Boy Link Cable emulation.
//! Supports two connection modes:
//! - **Firebase Relay** (recommended): Uses room codes, works through firewalls
//! - **Direct TCP**: Traditional IP:port connection for LAN play

pub mod server;
pub mod client;
pub mod ui;
pub mod relay;
pub mod settings;

pub use relay::{FirebaseRelay, FirebaseConfig};
pub use settings::ConnectionSettings;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use gbc_core::link::{LinkAdapter, LinkState};

/// Commands sent from the main thread to the network thread
#[derive(Debug)]
#[allow(dead_code)]
pub enum NetworkCommand {
    /// Send a byte to the peer
    SendByte(u8),
    /// Send a ping for latency measurement
    SendPing(u64),
    /// Disconnect from the peer
    Disconnect,
    /// Shutdown the network thread
    Shutdown,
}

/// Events received from the network thread
#[derive(Debug)]
pub enum NetworkEvent {
    /// Connected to peer
    Connected { peer_name: String },
    /// Received a byte from peer
    ReceivedByte(u8),
    /// Ping response received (original timestamp)
    PongReceived(u64),
    /// Disconnected from peer
    Disconnected,
    /// Error occurred
    Error(String),
}

/// Network Link Cable adapter for desktop
///
/// This struct implements `LinkAdapter` and provides TCP networking
/// for multiplayer Game Boy emulation.
pub struct NetworkLink {
    /// Current connection state
    state: LinkState,
    /// Channel to send commands to network thread
    cmd_tx: Option<Sender<NetworkCommand>>,
    /// Channel to receive events from network thread
    event_rx: Option<Receiver<NetworkEvent>>,
    /// Handle to the network thread
    thread_handle: Option<JoinHandle<()>>,
    /// Flag to signal thread shutdown
    shutdown_flag: Arc<AtomicBool>,
    /// Queue of received bytes
    incoming_bytes: Vec<u8>,
    /// Whether we're waiting for a transfer response
    transfer_pending: bool,
    /// Current transfer sequence number
    transfer_sequence: u32,
    /// Last measured latency in milliseconds
    latency: Option<u32>,
    /// Time of last ping sent
    last_ping_time: Option<Instant>,
    /// Name of connected peer
    peer_name: Option<String>,
    /// Our player name
    pub player_name: String,
    /// Hash of loaded ROM (for compatibility check)
    pub game_hash: u32,
}

impl Default for NetworkLink {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkLink {
    /// Create a new NetworkLink (not connected)
    pub fn new() -> Self {
        Self {
            state: LinkState::Disconnected,
            cmd_tx: None,
            event_rx: None,
            thread_handle: None,
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            incoming_bytes: Vec::new(),
            transfer_pending: false,
            transfer_sequence: 0,
            latency: None,
            last_ping_time: None,
            peer_name: None,
            player_name: "Player".to_string(),
            game_hash: 0,
        }
    }

    /// Set player name
    pub fn set_player_name(&mut self, name: String) {
        self.player_name = name;
    }

    /// Set game hash for compatibility checking
    pub fn set_game_hash(&mut self, hash: u32) {
        self.game_hash = hash;
    }

    /// Host a game on the specified port
    pub fn host(&mut self, port: u16) -> Result<(), String> {
        // Auto-clear error state
        if self.state == LinkState::Error {
            self.disconnect();
        }

        if self.state != LinkState::Disconnected {
            let state_desc = match self.state {
                LinkState::Connecting => "currently connecting",
                LinkState::Connected => "already connected",
                LinkState::Transferring => "currently transferring",
                LinkState::Error | LinkState::Disconnected => unreachable!(),
            };
            return Err(format!("Cannot host: {}", state_desc));
        }

        self.shutdown_flag.store(false, Ordering::SeqCst);
        let shutdown_flag = Arc::clone(&self.shutdown_flag);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let player_name = self.player_name.clone();
        let game_hash = self.game_hash;

        let handle = thread::spawn(move || {
            server::run_server(port, cmd_rx, event_tx, shutdown_flag, player_name, game_hash);
        });

        self.cmd_tx = Some(cmd_tx);
        self.event_rx = Some(event_rx);
        self.thread_handle = Some(handle);
        self.state = LinkState::Connecting;

        Ok(())
    }

    /// Connect to a host at the specified address
    pub fn connect(&mut self, address: &str) -> Result<(), String> {
        // Auto-clear error state
        if self.state == LinkState::Error {
            self.disconnect();
        }

        if self.state != LinkState::Disconnected {
            let state_desc = match self.state {
                LinkState::Connecting => "currently connecting",
                LinkState::Connected => "already connected",
                LinkState::Transferring => "currently transferring",
                LinkState::Error | LinkState::Disconnected => unreachable!(),
            };
            return Err(format!("Cannot connect: {}", state_desc));
        }

        self.shutdown_flag.store(false, Ordering::SeqCst);
        let shutdown_flag = Arc::clone(&self.shutdown_flag);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let address = address.to_string();
        let player_name = self.player_name.clone();
        let game_hash = self.game_hash;

        let handle = thread::spawn(move || {
            client::run_client(&address, cmd_rx, event_tx, shutdown_flag, player_name, game_hash);
        });

        self.cmd_tx = Some(cmd_tx);
        self.event_rx = Some(event_rx);
        self.thread_handle = Some(handle);
        self.state = LinkState::Connecting;

        Ok(())
    }

    /// Process pending network events
    fn process_events(&mut self) {
        // Collect events first to avoid borrow conflicts
        let events: Vec<NetworkEvent> = if let Some(ref rx) = self.event_rx {
            let mut collected = Vec::new();
            while let Ok(event) = rx.try_recv() {
                collected.push(event);
            }
            collected
        } else {
            return;
        };

        // Track what actions need to be taken
        let mut need_ping = false;
        let mut need_cleanup = false;

        for event in events {
            match event {
                NetworkEvent::Connected { peer_name } => {
                    self.state = LinkState::Connected;
                    self.peer_name = Some(peer_name);
                    need_ping = true;
                }
                NetworkEvent::ReceivedByte(byte) => {
                    self.incoming_bytes.push(byte);
                    self.transfer_pending = false;
                }
                NetworkEvent::PongReceived(timestamp) => {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_millis() as u64;
                    self.latency = Some((now.saturating_sub(timestamp)) as u32);
                }
                NetworkEvent::Disconnected => {
                    self.state = LinkState::Disconnected;
                    self.peer_name = None;
                    need_cleanup = true;
                }
                NetworkEvent::Error(msg) => {
                    eprintln!("Network error: {}", msg);
                    self.state = LinkState::Error;
                    need_cleanup = true;
                }
            }
        }

        // Perform deferred actions after releasing the borrow
        if need_cleanup {
            self.cleanup();
        }
        if need_ping {
            self.send_ping();
        }
    }

    /// Send a ping for latency measurement
    fn send_ping(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64;
            let _ = tx.send(NetworkCommand::SendPing(timestamp));
            self.last_ping_time = Some(Instant::now());
        }
    }

    /// Clean up network resources
    fn cleanup(&mut self) {
        self.cmd_tx = None;
        self.event_rx = None;
        self.transfer_pending = false;
        self.incoming_bytes.clear();
        // Note: we don't join the thread here to avoid blocking
    }

    /// Check if we should send a periodic ping
    fn maybe_send_ping(&mut self) {
        if self.state == LinkState::Connected {
            if let Some(last_ping) = self.last_ping_time {
                if last_ping.elapsed() > Duration::from_secs(5) {
                    self.send_ping();
                }
            } else {
                self.send_ping();
            }
        }
    }
}

impl LinkAdapter for NetworkLink {
    fn state(&self) -> LinkState {
        self.state
    }

    fn poll_incoming(&mut self) -> Option<u8> {
        if self.incoming_bytes.is_empty() {
            None
        } else {
            Some(self.incoming_bytes.remove(0))
        }
    }

    fn send_byte(&mut self, byte: u8) {
        if let Some(ref tx) = self.cmd_tx {
            self.transfer_sequence = self.transfer_sequence.wrapping_add(1);
            let _ = tx.send(NetworkCommand::SendByte(byte));
            self.transfer_pending = true;
        }
    }

    fn is_transfer_pending(&self) -> bool {
        self.transfer_pending
    }

    fn tick(&mut self) {
        self.process_events();
        self.maybe_send_ping();
    }

    fn disconnect(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(NetworkCommand::Shutdown);
        }
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.state = LinkState::Disconnected;
        self.cleanup();

        // Wait for thread to finish
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }

    fn latency_ms(&self) -> Option<u32> {
        self.latency
    }

    fn peer_name(&self) -> Option<&str> {
        self.peer_name.as_deref()
    }
}

impl Drop for NetworkLink {
    fn drop(&mut self) {
        self.disconnect();
    }
}
