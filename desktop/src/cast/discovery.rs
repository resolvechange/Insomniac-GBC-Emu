//! Device Discovery
//!
//! Discovers both Chromecast (via mDNS) and Miracast (via Windows APIs) devices.

use std::sync::mpsc::Sender;
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent};

use super::{CastDevice, CastEvent, CastProtocol};
use super::miracast;

/// Service type for Chromecast devices
const CHROMECAST_SERVICE: &str = "_googlecast._tcp.local.";

/// Discovery timeout in seconds
const DISCOVERY_TIMEOUT_SECS: u64 = 5;

/// Discover all cast devices (Chromecast + Miracast)
///
/// Runs for `DISCOVERY_TIMEOUT_SECS` and sends discovered devices via the event channel.
pub fn discover_devices(event_tx: &Sender<CastEvent>) -> Result<(), String> {
    let _ = event_tx.send(CastEvent::DiscoveryStarted);

    // Discover Miracast devices first (Windows only, fast)
    if miracast::is_miracast_supported() {
        let _ = miracast::discover_miracast_devices(event_tx);
    }

    // Discover Chromecast devices via mDNS
    discover_chromecast_devices(event_tx)?;

    let _ = event_tx.send(CastEvent::DiscoveryComplete);
    Ok(())
}

/// Discover Chromecast devices via mDNS
fn discover_chromecast_devices(event_tx: &Sender<CastEvent>) -> Result<(), String> {
    // Create mDNS daemon
    let mdns = ServiceDaemon::new()
        .map_err(|e| format!("Failed to create mDNS daemon: {}", e))?;

    // Browse for Chromecast services
    let receiver = mdns.browse(CHROMECAST_SERVICE)
        .map_err(|e| format!("Failed to start mDNS browse: {}", e))?;

    let start_time = std::time::Instant::now();
    let timeout = Duration::from_secs(DISCOVERY_TIMEOUT_SECS);

    // Listen for service events
    while start_time.elapsed() < timeout {
        match receiver.recv_timeout(Duration::from_millis(100)) {
            Ok(event) => {
                if let Some(device) = handle_chromecast_event(event) {
                    let _ = event_tx.send(CastEvent::DeviceFound(device));
                }
            }
            Err(flume::RecvTimeoutError::Timeout) => {
                continue;
            }
            Err(flume::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }

    // Cleanup
    let _ = mdns.stop_browse(CHROMECAST_SERVICE);
    let _ = mdns.shutdown();

    Ok(())
}

/// Handle an mDNS service event and extract Chromecast device info
fn handle_chromecast_event(event: ServiceEvent) -> Option<CastDevice> {
    match event {
        ServiceEvent::ServiceResolved(info) => {
            // Get the first IPv4 address
            let address = info.get_addresses_v4()
                .iter()
                .next()
                .map(|ip| ip.to_string())?;

            let port = info.get_port();

            // Extract friendly name from TXT records or use hostname
            let name = info.get_properties()
                .iter()
                .find(|p| p.key() == "fn")
                .map(|p| p.val_str().to_string())
                .unwrap_or_else(|| {
                    info.get_fullname()
                        .split('.')
                        .next()
                        .unwrap_or("Chromecast")
                        .to_string()
                });

            // Extract model from TXT records
            let model = info.get_properties()
                .iter()
                .find(|p| p.key() == "md")
                .map(|p| p.val_str().to_string())
                .unwrap_or_else(|| "Chromecast".to_string());

            Some(CastDevice {
                name,
                address,
                port,
                model,
                protocol: CastProtocol::Chromecast,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chromecast_service_name() {
        assert!(CHROMECAST_SERVICE.contains("googlecast"));
    }
}
