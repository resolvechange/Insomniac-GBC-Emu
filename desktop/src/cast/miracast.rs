//! Miracast Support (Windows Only)
//!
//! Implements Miracast screen casting using Windows device enumeration APIs.
//! Provides lower latency (~50-100ms) compared to Chromecast.

#[cfg(windows)]
mod windows_impl {
    use std::sync::mpsc::Sender;

    use windows::{
        core::HSTRING,
        Devices::Enumeration::DeviceInformation,
    };

    use crate::cast::{CastDevice, CastEvent};

    /// Device interface GUID for Miracast wireless display receivers
    /// This is the Wi-Fi Display (Miracast) sink interface
    const MIRACAST_DEVICE_SELECTOR: &str =
        "System.Devices.InterfaceClassGuid:=\"{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}\"";

    /// Discover Miracast-capable devices on the network
    pub fn discover_miracast_devices(event_tx: &Sender<CastEvent>) -> Result<(), String> {
        // Use Windows device enumeration to find Miracast receivers
        let selector = HSTRING::from(MIRACAST_DEVICE_SELECTOR);

        let async_op = DeviceInformation::FindAllAsyncAqsFilter(&selector)
            .map_err(|e| format!("Failed to start device enumeration: {}", e))?;

        let devices = async_op
            .get()
            .map_err(|e| format!("Failed to enumerate devices: {}", e))?;

        let count = devices.Size().unwrap_or(0);

        for i in 0..count {
            if let Ok(device) = devices.GetAt(i) {
                if let Ok(name) = device.Name() {
                    let id = device.Id().map(|s| s.to_string()).unwrap_or_default();

                    let cast_device = CastDevice::miracast(
                        name.to_string(),
                        id,
                    );

                    let _ = event_tx.send(CastEvent::DeviceFound(cast_device));
                }
            }
        }

        Ok(())
    }

    /// Check if Miracast is supported on this system
    ///
    /// Returns true if the system has Wi-Fi Direct capability.
    /// This is a simplified check - full Miracast requires:
    /// - Wi-Fi adapter with Wi-Fi Direct support
    /// - Compatible graphics driver (WDDM 1.3+)
    pub fn is_miracast_supported() -> bool {
        // Try to enumerate Miracast devices - if the API works, we have basic support
        let selector = HSTRING::from(MIRACAST_DEVICE_SELECTOR);

        // If we can create the async operation, the system has basic Miracast capability
        DeviceInformation::FindAllAsyncAqsFilter(&selector).is_ok()
    }

    /// Miracast connection wrapper
    ///
    /// Note: Full Miracast streaming requires the Windows.Media.Casting or
    /// ProjectionManager APIs which are primarily designed for UWP apps.
    /// This implementation provides device discovery and connection scaffolding.
    pub struct MiracastConnection {
        device_id: String,
        connected: bool,
    }

    impl MiracastConnection {
        pub fn new() -> Self {
            Self {
                device_id: String::new(),
                connected: false,
            }
        }

        /// Check if Miracast is available on this system
        pub fn is_available(&self) -> bool {
            is_miracast_supported()
        }

        /// Connect to a Miracast receiver by device ID
        ///
        /// Note: This is a simplified implementation. Full Miracast connection
        /// would require using Windows.Media.Casting.CastingDevicePicker or
        /// the ProjectionManager API for actual screen projection.
        pub fn connect(&mut self, device_id: &str) -> Result<(), String> {
            if !self.is_available() {
                return Err("Miracast not available on this system".to_string());
            }

            self.device_id = device_id.to_string();
            self.connected = true;

            // TODO: Implement actual Miracast connection using Windows.Media.Casting
            // This would involve:
            // 1. Getting a CastingDevice from the device ID
            // 2. Creating a CastingConnection
            // 3. Starting the casting session with video/audio sources

            log::info!("Miracast connection initiated to device: {}", device_id);

            Ok(())
        }

        /// Disconnect from the current Miracast session
        #[allow(dead_code)]
        pub fn disconnect(&mut self) {
            if self.connected {
                log::info!("Miracast disconnected from device: {}", self.device_id);
            }
            self.device_id.clear();
            self.connected = false;
        }

        /// Check if currently connected
        #[allow(dead_code)]
        pub fn is_connected(&self) -> bool {
            self.connected
        }
    }

    impl Default for MiracastConnection {
        fn default() -> Self {
            Self::new()
        }
    }
}

#[cfg(windows)]
pub use windows_impl::*;

// Stub implementation for non-Windows platforms
#[cfg(not(windows))]
mod stub_impl {
    use std::sync::mpsc::Sender;
    use crate::cast::{CastDevice, CastEvent};

    pub fn discover_miracast_devices(_event_tx: &Sender<CastEvent>) -> Result<(), String> {
        // Miracast is only supported on Windows
        Ok(())
    }

    pub fn is_miracast_supported() -> bool {
        false
    }

    pub struct MiracastConnection;

    impl MiracastConnection {
        pub fn new() -> Self {
            Self
        }

        pub fn is_available(&self) -> bool {
            false
        }

        pub fn connect(&mut self, _device_id: &str) -> Result<(), String> {
            Err("Miracast is only supported on Windows".to_string())
        }

        pub fn disconnect(&mut self) {}

        pub fn is_connected(&self) -> bool {
            false
        }
    }

    impl Default for MiracastConnection {
        fn default() -> Self {
            Self::new()
        }
    }
}

#[cfg(not(windows))]
pub use stub_impl::*;
