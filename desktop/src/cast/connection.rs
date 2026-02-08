//! Cast Protocol Connection
//!
//! Manages connections to both Chromecast and Miracast devices.
//! Uses rust_cast for Chromecast and Windows APIs for Miracast.

use std::sync::mpsc::{Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rust_cast::CastDevice as RustCastDevice;

use super::{CastCommand, CastDevice, CastEvent, CastProtocol};
use super::discovery;
use super::encoder::VideoEncoder;
use super::audio_encoder::AudioEncoder;
use super::scaler;
use super::miracast::MiracastConnection;

/// Default Media Receiver app ID (for testing)
const DEFAULT_MEDIA_RECEIVER: &str = "CC1AD845";

/// Worker thread that handles Cast protocol communication
pub fn run_cast_worker(
    cmd_rx: Receiver<CastCommand>,
    event_tx: Sender<CastEvent>,
    shutdown_flag: Arc<AtomicBool>,
) {
    let mut state = WorkerState::new(event_tx.clone());

    loop {
        if shutdown_flag.load(Ordering::SeqCst) {
            break;
        }

        // Process incoming commands (non-blocking with timeout)
        match cmd_rx.recv_timeout(Duration::from_millis(10)) {
            Ok(cmd) => {
                if !state.handle_command(cmd, &event_tx) {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // No command, continue
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }

        // Keep connection alive with heartbeat
        state.maybe_heartbeat();
    }

    state.cleanup();
}

/// Active connection type
enum ActiveConnection {
    Chromecast {
        device: RustCastDevice<'static>,
        #[allow(dead_code)]
        transport_id: String,
        session_id: String,
    },
    Miracast {
        #[allow(dead_code)]
        connection: MiracastConnection,
    },
}

/// Internal worker state
struct WorkerState {
    /// Active connection (if any)
    connection: Option<ActiveConnection>,
    /// Video encoder
    video_encoder: Option<VideoEncoder>,
    /// Audio encoder
    audio_encoder: Option<AudioEncoder>,
    /// Last heartbeat time
    last_heartbeat: Instant,
    /// Frame buffer for encoded video
    frame_buffer: Vec<u8>,
    /// Audio buffer for encoded audio
    audio_buffer: Vec<u8>,
    /// Event sender
    event_tx: Sender<CastEvent>,
    /// Connected device name
    connected_name: Option<String>,
    /// Connected protocol
    connected_protocol: Option<CastProtocol>,
}

impl WorkerState {
    fn new(event_tx: Sender<CastEvent>) -> Self {
        Self {
            connection: None,
            video_encoder: None,
            audio_encoder: None,
            last_heartbeat: Instant::now(),
            frame_buffer: Vec::new(),
            audio_buffer: Vec::new(),
            event_tx,
            connected_name: None,
            connected_protocol: None,
        }
    }

    /// Handle a command, returns false if should shutdown
    fn handle_command(&mut self, cmd: CastCommand, event_tx: &Sender<CastEvent>) -> bool {
        match cmd {
            CastCommand::StartDiscovery => {
                // Run discovery in a blocking manner
                if let Err(e) = discovery::discover_devices(event_tx) {
                    let _ = event_tx.send(CastEvent::Error(e));
                }
            }
            CastCommand::StopDiscovery => {
                // Discovery auto-stops after timeout
            }
            CastCommand::Connect(device) => {
                match device.protocol {
                    CastProtocol::Chromecast => self.connect_chromecast(device, event_tx),
                    CastProtocol::Miracast => self.connect_miracast(device, event_tx),
                }
            }
            CastCommand::SendFrame(framebuffer) => {
                self.encode_and_send_frame(&framebuffer);
            }
            CastCommand::SendAudio(samples) => {
                self.encode_and_send_audio(&samples);
            }
            CastCommand::Disconnect => {
                self.disconnect(event_tx);
            }
            CastCommand::Shutdown => {
                return false;
            }
        }
        true
    }

    /// Connect to a Chromecast device
    fn connect_chromecast(&mut self, device: CastDevice, event_tx: &Sender<CastEvent>) {
        // Clean up any existing connection
        self.cleanup();

        // Clone address to satisfy lifetime requirements
        let address = device.address.clone();
        let address_static: &'static str = Box::leak(address.into_boxed_str());

        // Connect to the device
        let cast_device = match RustCastDevice::connect_without_host_verification(
            address_static,
            device.port,
        ) {
            Ok(d) => d,
            Err(e) => {
                let _ = event_tx.send(CastEvent::Error(format!("Failed to connect: {}", e)));
                return;
            }
        };

        // Get device status to check for existing apps
        let status = match cast_device.receiver.get_status() {
            Ok(s) => s,
            Err(e) => {
                let _ = event_tx.send(CastEvent::Error(format!("Failed to get status: {}", e)));
                return;
            }
        };

        // Check if Default Media Receiver is already running
        let app = status.applications.iter()
            .find(|a| a.app_id == DEFAULT_MEDIA_RECEIVER);

        let (transport_id, session_id) = if let Some(app) = app {
            (app.transport_id.clone(), app.session_id.clone())
        } else {
            // Launch the Default Media Receiver
            match cast_device.receiver.launch_app(&rust_cast::channels::receiver::CastDeviceApp::DefaultMediaReceiver) {
                Ok(app) => (app.transport_id.clone(), app.session_id.clone()),
                Err(e) => {
                    let _ = event_tx.send(CastEvent::Error(
                        format!("Failed to launch app: {}", e)
                    ));
                    return;
                }
            }
        };

        // Connect to the app's transport
        if let Err(e) = cast_device.connection.connect(&transport_id) {
            let _ = event_tx.send(CastEvent::Error(
                format!("Failed to connect to app: {}", e)
            ));
            return;
        }

        // Initialize encoders
        if !self.init_encoders(event_tx) {
            return;
        }

        self.connection = Some(ActiveConnection::Chromecast {
            device: cast_device,
            transport_id,
            session_id,
        });
        self.connected_name = Some(device.name.clone());
        self.connected_protocol = Some(CastProtocol::Chromecast);
        self.last_heartbeat = Instant::now();

        let _ = event_tx.send(CastEvent::Connected(device.name));
    }

    /// Connect to a Miracast device
    fn connect_miracast(&mut self, device: CastDevice, event_tx: &Sender<CastEvent>) {
        // Clean up any existing connection
        self.cleanup();

        let mut miracast = MiracastConnection::new();

        if !miracast.is_available() {
            let _ = event_tx.send(CastEvent::Error(
                "Miracast is not available on this system".to_string()
            ));
            return;
        }

        if let Err(e) = miracast.connect(&device.address) {
            let _ = event_tx.send(CastEvent::Error(format!("Miracast connection failed: {}", e)));
            return;
        }

        // Initialize encoders
        if !self.init_encoders(event_tx) {
            return;
        }

        self.connection = Some(ActiveConnection::Miracast {
            connection: miracast,
        });
        self.connected_name = Some(device.name.clone());
        self.connected_protocol = Some(CastProtocol::Miracast);
        self.last_heartbeat = Instant::now();

        let _ = event_tx.send(CastEvent::Connected(device.name));
    }

    /// Initialize video and audio encoders
    fn init_encoders(&mut self, event_tx: &Sender<CastEvent>) -> bool {
        let video_encoder = match VideoEncoder::new() {
            Ok(e) => e,
            Err(e) => {
                let _ = event_tx.send(CastEvent::Error(
                    format!("Failed to create video encoder: {}", e)
                ));
                return false;
            }
        };

        let audio_encoder = match AudioEncoder::new() {
            Ok(e) => e,
            Err(e) => {
                let _ = event_tx.send(CastEvent::Error(
                    format!("Failed to create audio encoder: {}", e)
                ));
                return false;
            }
        };

        self.video_encoder = Some(video_encoder);
        self.audio_encoder = Some(audio_encoder);
        true
    }

    /// Encode and send a video frame
    fn encode_and_send_frame(&mut self, framebuffer: &[u8]) {
        // Scale the frame from 160x144 to 640x576
        let scaled = scaler::scale_4x(framebuffer);

        // Encode to H.264
        if let Some(ref mut encoder) = self.video_encoder {
            match encoder.encode(&scaled) {
                Ok(encoded) => {
                    if !encoded.is_empty() {
                        self.frame_buffer = encoded;
                        self.send_media_data();
                    }
                }
                Err(e) => {
                    log::warn!("Video encode error: {}", e);
                }
            }
        }
    }

    /// Encode and send audio samples
    fn encode_and_send_audio(&mut self, samples: &[(f32, f32)]) {
        if let Some(ref mut encoder) = self.audio_encoder {
            match encoder.encode(samples) {
                Ok(encoded) => {
                    if !encoded.is_empty() {
                        self.audio_buffer.extend_from_slice(&encoded);
                    }
                }
                Err(e) => {
                    log::warn!("Audio encode error: {}", e);
                }
            }
        }
    }

    /// Send encoded media data to the connected device
    fn send_media_data(&mut self) {
        match &self.connection {
            Some(ActiveConnection::Chromecast { device, .. }) => {
                // For Chromecast, keep the connection alive and track frame sends
                // Full implementation would use a media server + LOAD command
                let _ = device.heartbeat.ping();
                let _ = self.event_tx.send(CastEvent::FrameSent);
            }
            Some(ActiveConnection::Miracast { .. }) => {
                // Miracast streaming is handled by the Windows projection APIs
                // The encoded frames would be sent through the RTSP/RTP stream
                let _ = self.event_tx.send(CastEvent::FrameSent);
            }
            None => {}
        }
    }

    /// Send heartbeat if needed
    fn maybe_heartbeat(&mut self) {
        if self.last_heartbeat.elapsed() < Duration::from_secs(5) {
            return;
        }

        if let Some(ActiveConnection::Chromecast { device, .. }) = &self.connection {
            let _ = device.heartbeat.ping();
            self.last_heartbeat = Instant::now();
        }
    }

    /// Disconnect from the current device
    fn disconnect(&mut self, event_tx: &Sender<CastEvent>) {
        if let Some(conn) = &self.connection {
            match conn {
                ActiveConnection::Chromecast { device, session_id, .. } => {
                    let _ = device.receiver.stop_app(session_id);
                }
                ActiveConnection::Miracast { connection: _ } => {
                    // Miracast cleanup handled by drop
                }
            }
        }
        self.cleanup();
        let _ = event_tx.send(CastEvent::Disconnected);
    }

    /// Cleanup resources
    fn cleanup(&mut self) {
        self.connection = None;
        self.video_encoder = None;
        self.audio_encoder = None;
        self.connected_name = None;
        self.connected_protocol = None;
        self.frame_buffer.clear();
        self.audio_buffer.clear();
    }
}
