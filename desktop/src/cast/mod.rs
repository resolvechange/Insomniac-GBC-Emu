//! Screen Casting Support (Chromecast & Miracast)
//!
//! This module provides screen casting functionality to TVs, allowing gameplay
//! to be displayed on external screens while input stays on the source device.
//!
//! Supported protocols:
//! - **Chromecast** - Universal compatibility (100-250ms latency)
//! - **Miracast** - Windows-only, lower latency (~50-100ms)

pub mod discovery;
pub mod connection;
pub mod encoder;
pub mod audio_encoder;
pub mod scaler;
pub mod ui;
pub mod miracast;

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Casting protocol type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastProtocol {
    /// Google Chromecast - universal, higher latency
    Chromecast,
    /// Microsoft Miracast - Windows only, lower latency
    Miracast,
}

impl CastProtocol {
    /// Get the display name for this protocol
    pub fn display_name(&self) -> &'static str {
        match self {
            CastProtocol::Chromecast => "Chromecast",
            CastProtocol::Miracast => "Miracast",
        }
    }

    /// Get expected latency range
    pub fn latency_range(&self) -> &'static str {
        match self {
            CastProtocol::Chromecast => "100-250ms",
            CastProtocol::Miracast => "50-100ms",
        }
    }
}

/// Represents a discovered cast device (Chromecast or Miracast)
#[derive(Debug, Clone, PartialEq)]
pub struct CastDevice {
    /// Friendly device name (e.g., "Living Room TV")
    pub name: String,
    /// IP address or device ID
    pub address: String,
    /// Port (8009 for Chromecast, 0 for Miracast)
    pub port: u16,
    /// Device model (e.g., "Chromecast", "Miracast")
    pub model: String,
    /// Protocol used by this device
    pub protocol: CastProtocol,
}

impl CastDevice {
    /// Create a new Chromecast device
    #[allow(dead_code)]
    pub fn chromecast(name: String, address: String, port: u16, model: String) -> Self {
        Self {
            name,
            address,
            port,
            model,
            protocol: CastProtocol::Chromecast,
        }
    }

    /// Create a new Miracast device
    pub fn miracast(name: String, device_id: String) -> Self {
        Self {
            name,
            address: device_id,
            port: 0,
            model: "Miracast".to_string(),
            protocol: CastProtocol::Miracast,
        }
    }
}

/// Current state of the casting system
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastState {
    /// Not connected, not discovering
    Idle,
    /// Searching for devices
    Discovering,
    /// Connecting to a device
    Connecting,
    /// Actively casting frames
    Casting,
    /// An error occurred
    Error,
}

/// Commands sent to the cast worker thread
#[derive(Debug)]
#[allow(dead_code)]
pub enum CastCommand {
    /// Start discovery (both Chromecast and Miracast)
    StartDiscovery,
    /// Stop discovery
    StopDiscovery,
    /// Connect to a specific device
    Connect(CastDevice),
    /// Send a video frame (RGB888 160x144)
    SendFrame(Vec<u8>),
    /// Send audio samples (stereo f32)
    SendAudio(Vec<(f32, f32)>),
    /// Disconnect from the current device
    Disconnect,
    /// Shutdown the worker thread
    Shutdown,
}

/// Events received from the cast worker thread
#[derive(Debug)]
#[allow(dead_code)]
pub enum CastEvent {
    /// Discovery started
    DiscoveryStarted,
    /// A device was found
    DeviceFound(CastDevice),
    /// Discovery completed
    DiscoveryComplete,
    /// Successfully connected to a device
    Connected(String),
    /// A frame was sent successfully
    FrameSent,
    /// Disconnected from the device
    Disconnected,
    /// An error occurred
    Error(String),
    /// Latency measurement update (in ms)
    LatencyUpdate(u32),
}

/// Main cast manager that coordinates discovery, connection, and streaming
pub struct CastManager {
    /// Current state
    state: CastState,
    /// List of discovered devices
    devices: Vec<CastDevice>,
    /// Channel to send commands to the worker thread
    cmd_tx: Option<Sender<CastCommand>>,
    /// Channel to receive events from the worker thread
    event_rx: Option<Receiver<CastEvent>>,
    /// Handle to the worker thread
    thread_handle: Option<JoinHandle<()>>,
    /// Flag to signal thread shutdown
    shutdown_flag: Arc<AtomicBool>,
    /// Connected device name
    connected_device: Option<String>,
    /// Protocol of connected device
    connected_protocol: Option<CastProtocol>,
    /// Last measured latency in milliseconds
    latency_ms: Option<u32>,
    /// Time of last frame sent (for rate limiting)
    last_frame_time: Option<Instant>,
    /// Error message if in error state
    error_message: Option<String>,
    /// Whether Miracast is supported on this system
    miracast_supported: bool,
}

impl Default for CastManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CastManager {
    /// Create a new CastManager
    pub fn new() -> Self {
        let miracast_supported = miracast::is_miracast_supported();

        Self {
            state: CastState::Idle,
            devices: Vec::new(),
            cmd_tx: None,
            event_rx: None,
            thread_handle: None,
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            connected_device: None,
            connected_protocol: None,
            latency_ms: None,
            last_frame_time: None,
            error_message: None,
            miracast_supported,
        }
    }

    /// Get current state
    pub fn state(&self) -> CastState {
        self.state
    }

    /// Get list of discovered devices
    pub fn devices(&self) -> &[CastDevice] {
        &self.devices
    }

    /// Get connected device name
    pub fn connected_device(&self) -> Option<&str> {
        self.connected_device.as_deref()
    }

    /// Get connected device protocol
    pub fn connected_protocol(&self) -> Option<CastProtocol> {
        self.connected_protocol
    }

    /// Get current latency in milliseconds
    pub fn latency_ms(&self) -> Option<u32> {
        self.latency_ms
    }

    /// Get error message if in error state
    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    /// Check if currently casting
    pub fn is_casting(&self) -> bool {
        self.state == CastState::Casting
    }

    /// Check if Miracast is supported on this system
    pub fn is_miracast_supported(&self) -> bool {
        self.miracast_supported
    }

    /// Start the worker thread if not already running
    fn ensure_worker_running(&mut self) {
        if self.cmd_tx.is_some() {
            return;
        }

        self.shutdown_flag.store(false, Ordering::SeqCst);
        let shutdown_flag = Arc::clone(&self.shutdown_flag);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let handle = thread::spawn(move || {
            connection::run_cast_worker(cmd_rx, event_tx, shutdown_flag);
        });

        self.cmd_tx = Some(cmd_tx);
        self.event_rx = Some(event_rx);
        self.thread_handle = Some(handle);
    }

    /// Start discovering devices (both Chromecast and Miracast)
    pub fn start_discovery(&mut self) {
        self.ensure_worker_running();
        self.devices.clear();
        self.state = CastState::Discovering;
        self.error_message = None;

        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::StartDiscovery);
        }
    }

    /// Stop device discovery
    #[allow(dead_code)]
    pub fn stop_discovery(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::StopDiscovery);
        }
        if self.state == CastState::Discovering {
            self.state = CastState::Idle;
        }
    }

    /// Connect to a specific device
    pub fn connect(&mut self, device: CastDevice) {
        self.ensure_worker_running();
        self.state = CastState::Connecting;
        self.error_message = None;
        self.connected_protocol = Some(device.protocol);

        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::Connect(device));
        }
    }

    /// Send a video frame (RGB888, 160x144)
    pub fn send_frame(&mut self, framebuffer: &[u8]) {
        if self.state != CastState::Casting {
            return;
        }

        // Rate limit to ~60 FPS
        if let Some(last_time) = self.last_frame_time {
            if last_time.elapsed() < Duration::from_micros(16_666) {
                return;
            }
        }
        self.last_frame_time = Some(Instant::now());

        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::SendFrame(framebuffer.to_vec()));
        }
    }

    /// Send audio samples
    pub fn send_audio(&mut self, samples: &[(f32, f32)]) {
        if self.state != CastState::Casting || samples.is_empty() {
            return;
        }

        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::SendAudio(samples.to_vec()));
        }
    }

    /// Disconnect from the current device
    pub fn disconnect(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::Disconnect);
        }
        self.state = CastState::Idle;
        self.connected_device = None;
        self.connected_protocol = None;
        self.latency_ms = None;
    }

    /// Shutdown the worker thread
    pub fn shutdown(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(CastCommand::Shutdown);
        }
        self.shutdown_flag.store(true, Ordering::SeqCst);

        // Wait for thread to finish
        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }

        self.cmd_tx = None;
        self.event_rx = None;
        self.state = CastState::Idle;
        self.connected_device = None;
        self.connected_protocol = None;
        self.devices.clear();
    }

    /// Process pending events from the worker thread
    pub fn poll_events(&mut self) {
        let events: Vec<CastEvent> = if let Some(ref rx) = self.event_rx {
            let mut collected = Vec::new();
            while let Ok(event) = rx.try_recv() {
                collected.push(event);
            }
            collected
        } else {
            return;
        };

        for event in events {
            match event {
                CastEvent::DiscoveryStarted => {
                    self.state = CastState::Discovering;
                }
                CastEvent::DeviceFound(device) => {
                    // Avoid duplicates
                    if !self.devices.iter().any(|d| d.address == device.address) {
                        self.devices.push(device);
                    }
                }
                CastEvent::DiscoveryComplete => {
                    if self.state == CastState::Discovering {
                        self.state = CastState::Idle;
                    }
                }
                CastEvent::Connected(device_name) => {
                    self.state = CastState::Casting;
                    self.connected_device = Some(device_name);
                }
                CastEvent::FrameSent => {
                    // Could track frame stats here
                }
                CastEvent::Disconnected => {
                    self.state = CastState::Idle;
                    self.connected_device = None;
                    self.connected_protocol = None;
                    self.latency_ms = None;
                }
                CastEvent::Error(msg) => {
                    self.state = CastState::Error;
                    self.error_message = Some(msg);
                    self.connected_device = None;
                    self.connected_protocol = None;
                }
                CastEvent::LatencyUpdate(latency) => {
                    self.latency_ms = Some(latency);
                }
            }
        }
    }
}

impl Drop for CastManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}
