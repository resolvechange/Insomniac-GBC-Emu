//! JNI Bridge for GBC/GBA Emulator on Android
//!
//! Provides native bindings for both gbc-core and gba-emu emulators to be used from Kotlin/Java.
//! Automatically detects ROM type and uses the appropriate emulator core.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jni::objects::{JByteArray, JClass, JFloatArray, JString};
use jni::sys::{jboolean, jbyteArray, jfloat, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;

/// Stores the last error message for retrieval by the Android UI layer.
static LAST_ERROR: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

use emu_shared::{Button, EmulatorCore, GameType, detect_game_type};
use gbc_core::link::{LinkAdapter, LinkState};
use gbc_core::patcher;
use gba_emu::{GbaLinkAdapter, GbaLinkData};

use serde::{Deserialize, Serialize};

// ============================================================================
// Emulator Wrapper
// ============================================================================

/// Active emulator - either GBC or GBA
enum ActiveEmulator {
    Gbc(gbc_core::Emulator),
    Gba(gba_emu::GbaEmulator),
}

impl ActiveEmulator {
    fn screen_width(&self) -> u32 {
        match self {
            ActiveEmulator::Gbc(_) => gbc_core::SCREEN_WIDTH as u32,
            ActiveEmulator::Gba(_) => gba_emu::SCREEN_WIDTH as u32,
        }
    }

    fn screen_height(&self) -> u32 {
        match self {
            ActiveEmulator::Gbc(_) => gbc_core::SCREEN_HEIGHT as u32,
            ActiveEmulator::Gba(_) => gba_emu::SCREEN_HEIGHT as u32,
        }
    }

    fn game_type(&self) -> GameType {
        match self {
            ActiveEmulator::Gbc(_) => GameType::GameBoyColor,
            ActiveEmulator::Gba(_) => GameType::GameBoyAdvance,
        }
    }

    fn as_gbc(&self) -> Option<&gbc_core::Emulator> {
        match self {
            ActiveEmulator::Gbc(emu) => Some(emu),
            _ => None,
        }
    }

    #[allow(dead_code)]
    fn as_gbc_mut(&mut self) -> Option<&mut gbc_core::Emulator> {
        match self {
            ActiveEmulator::Gbc(emu) => Some(emu),
            _ => None,
        }
    }
}

/// Wrapper that holds the emulator and optional link adapter
/// Uses a Mutex to ensure thread-safe access from multiple threads
/// (render thread for frames, audio thread for samples)
struct EmulatorWrapper {
    inner: Mutex<EmulatorInner>,
}

struct EmulatorInner {
    emulator: ActiveEmulator,
    link: Option<FirebaseRelay>,
}

impl EmulatorWrapper {
    fn new() -> Self {
        Self {
            inner: Mutex::new(EmulatorInner {
                emulator: ActiveEmulator::Gbc(gbc_core::Emulator::new()),
                link: None,
            }),
        }
    }
}

// ============================================================================
// JNI: Core Lifecycle
// ============================================================================

/// Initialize Android logger (call once at startup)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeInit(
    _env: JNIEnv,
    _class: JClass,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Debug)
            .with_tag("GBCEmulator"),
    );
    log::info!("GBC/GBA Emulator native library initialized");
}

/// Create a new emulator instance, returns a pointer
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeCreate(
    _env: JNIEnv,
    _class: JClass,
) -> jlong {
    let wrapper = Box::new(EmulatorWrapper::new());
    Box::into_raw(wrapper) as jlong
}

/// Destroy an emulator instance
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeDestroy(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) {
    if ptr != 0 {
        unsafe {
            let _ = Box::from_raw(ptr as *mut EmulatorWrapper);
        }
    }
}

/// Load a ROM from byte array (auto-detects GBC vs GBA)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeLoadRom<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    rom: JByteArray<'local>,
) -> jboolean {
    if ptr == 0 {
        log::error!("nativeLoadRom: ptr is null");
        if let Ok(mut err) = LAST_ERROR.lock() { *err = Some("Emulator not initialized".into()); }
        return JNI_FALSE;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(e) => {
            let msg = format!("Internal error: emulator lock failed: {}", e);
            log::error!("{}", msg);
            if let Ok(mut err) = LAST_ERROR.lock() { *err = Some(msg); }
            return JNI_FALSE;
        }
    };

    let rom_data = match env.convert_byte_array(rom) {
        Ok(data) => data,
        Err(e) => {
            let msg = format!("Failed to read ROM data: {}", e);
            log::error!("{}", msg);
            if let Ok(mut err) = LAST_ERROR.lock() { *err = Some(msg); }
            return JNI_FALSE;
        }
    };

    // Detect game type and create appropriate emulator
    let game_type = detect_game_type(&rom_data);
    log::info!("Detected game type: {:?}", game_type);

    match game_type {
        GameType::GameBoyAdvance => {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut emu = gba_emu::GbaEmulator::new();
                emu.load_rom(&rom_data).map(|_| emu)
            })) {
                Ok(Ok(emu)) => {
                    log::info!("GBA ROM loaded successfully");
                    inner.emulator = ActiveEmulator::Gba(emu);
                    // Disconnect any existing link (GBA link not supported yet)
                    inner.link = None;
                    JNI_TRUE
                }
                Ok(Err(e)) => {
                    let msg = format!("Failed to load GBA ROM: {}", e);
                    log::error!("{}", msg);
                    if let Ok(mut err) = LAST_ERROR.lock() { *err = Some(msg); }
                    JNI_FALSE
                }
                Err(_) => {
                    let msg = "Failed to load GBA ROM: internal panic".to_string();
                    log::error!("{}", msg);
                    if let Ok(mut err) = LAST_ERROR.lock() { *err = Some(msg); }
                    JNI_FALSE
                }
            }
        }
        GameType::GameBoy | GameType::GameBoyColor => {
            let mut emu = gbc_core::Emulator::new();
            match emu.load_rom(rom_data) {
                Ok(()) => {
                    log::info!("GBC ROM loaded successfully");
                    inner.emulator = ActiveEmulator::Gbc(emu);
                    JNI_TRUE
                }
                Err(e) => {
                    let msg = format!("Failed to load GBC ROM: {}", e);
                    log::error!("{}", msg);
                    if let Ok(mut err) = LAST_ERROR.lock() { *err = Some(msg); }
                    JNI_FALSE
                }
            }
        }
    }
}

/// Get the last error message and clear it
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetLastError<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jstring {
    let null_string = std::ptr::null_mut();
    let msg = match LAST_ERROR.lock() {
        Ok(mut err) => err.take(),
        Err(_) => None,
    };
    match msg {
        Some(s) => match env.new_string(&s) {
            Ok(js) => js.into_raw(),
            Err(_) => null_string,
        },
        None => null_string,
    }
}

/// Apply a patch to ROM data and return the patched ROM
/// This is a static function that doesn't require an emulator instance
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeApplyPatch<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    rom: JByteArray<'local>,
    patch: JByteArray<'local>,
) -> jbyteArray {
    let null_array = std::ptr::null_mut();

    let rom_data = match env.convert_byte_array(&rom) {
        Ok(data) => data,
        Err(e) => {
            log::error!("Failed to convert ROM byte array: {}", e);
            return null_array;
        }
    };

    let patch_data = match env.convert_byte_array(&patch) {
        Ok(data) => data,
        Err(e) => {
            log::error!("Failed to convert patch byte array: {}", e);
            return null_array;
        }
    };

    let mut rom_vec = rom_data;
    match patcher::apply_patch(&mut rom_vec, &patch_data) {
        Ok(()) => {
            log::info!("Patch applied successfully");
            match env.byte_array_from_slice(&rom_vec) {
                Ok(arr) => arr.into_raw(),
                Err(e) => {
                    log::error!("Failed to create result byte array: {}", e);
                    null_array
                }
            }
        }
        Err(e) => {
            log::error!("Failed to apply patch: {}", e);
            null_array
        }
    }
}

/// Run one frame of emulation
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeRunFrame(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(e) => {
            log::warn!("nativeRunFrame: mutex poisoned, recovering");
            e.into_inner()
        }
    };

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Check if we have a link - handle link separately based on emulator type
        let has_link = inner.link.is_some();

        if has_link {
            let mut link = inner.link.take().unwrap();
            match &mut inner.emulator {
                ActiveEmulator::Gbc(emu) => {
                    emu.run_frame_with_link(&mut link);
                }
                ActiveEmulator::Gba(emu) => {
                    emu.run_frame_with_link(&mut link);
                }
            }
            inner.link = Some(link);
        } else {
            match &mut inner.emulator {
                ActiveEmulator::Gbc(emu) => emu.run_frame(),
                ActiveEmulator::Gba(emu) => emu.run_frame(),
            }
        }
    }));
    if let Err(_) = result {
        log::error!("nativeRunFrame: panic caught during frame execution");
    }
}

// ============================================================================
// JNI: Graphics
// ============================================================================

/// Get framebuffer data (RGB888, size depends on emulator type)
/// GBC: 160x144 = 69120 bytes, GBA: 240x160 = 115200 bytes
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetFramebuffer<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    buffer: JByteArray<'local>,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    let fb = match &inner.emulator {
        ActiveEmulator::Gbc(emu) => emu.framebuffer(),
        ActiveEmulator::Gba(emu) => emu.framebuffer(),
    };

    // Convert to i8 slice for JNI
    let fb_i8: &[i8] = unsafe { std::slice::from_raw_parts(fb.as_ptr() as *const i8, fb.len()) };

    if let Err(e) = env.set_byte_array_region(&buffer, 0, fb_i8) {
        log::error!("Failed to copy framebuffer: {}", e);
    }
}

/// Get screen width for current emulator
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetScreenWidth(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) -> jint {
    if ptr == 0 {
        return 160; // Default to GBC
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return 160,
    };

    inner.emulator.screen_width() as jint
}

/// Get screen height for current emulator
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetScreenHeight(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) -> jint {
    if ptr == 0 {
        return 144; // Default to GBC
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return 144,
    };

    inner.emulator.screen_height() as jint
}

/// Get game type (0 = GB, 1 = GBC, 2 = GBA)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetGameType(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) -> jint {
    if ptr == 0 {
        return 1; // Default to GBC
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return 1,
    };

    match inner.emulator.game_type() {
        GameType::GameBoy => 0,
        GameType::GameBoyColor => 1,
        GameType::GameBoyAdvance => 2,
    }
}

/// Check if a new frame is ready
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeFrameReady(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) -> jboolean {
    if ptr == 0 {
        return JNI_FALSE;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return JNI_FALSE,
    };

    match &mut inner.emulator {
        ActiveEmulator::Gbc(emu) => {
            if emu.frame_ready() { JNI_TRUE } else { JNI_FALSE }
        }
        ActiveEmulator::Gba(_) => {
            // GBA always has a frame ready after run_frame()
            JNI_TRUE
        }
    }
}

// ============================================================================
// JNI: Audio
// ============================================================================

/// Set the audio sample rate for the APU
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeSetSampleRate(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
    sample_rate: jint,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    match &mut inner.emulator {
        ActiveEmulator::Gbc(emu) => {
            emu.bus.apu.mixer.set_sample_rate(sample_rate as f32);
        }
        ActiveEmulator::Gba(emu) => {
            emu.set_sample_rate(sample_rate as u32);
        }
    }
    log::info!("Audio sample rate set to {} Hz", sample_rate);
}

/// Get audio samples (stereo f32, interleaved L/R)
/// Returns the number of sample pairs written
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetAudioSamples<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    buffer: JFloatArray<'local>,
) -> jint {
    if ptr == 0 {
        return 0;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return 0,
    };

    let samples = match &mut inner.emulator {
        ActiveEmulator::Gbc(emu) => emu.drain_audio_samples(),
        ActiveEmulator::Gba(emu) => emu.drain_audio_samples(),
    };

    if samples.is_empty() {
        return 0;
    }

    // Interleave stereo samples
    let interleaved: Vec<jfloat> = samples
        .iter()
        .flat_map(|(l, r)| [*l as jfloat, *r as jfloat])
        .collect();

    // Drop the lock before JNI operations to reduce lock contention
    drop(inner);

    let buffer_len = match env.get_array_length(&buffer) {
        Ok(len) => len as usize,
        Err(_) => return 0,
    };

    let copy_len = interleaved.len().min(buffer_len);

    if let Err(e) = env.set_float_array_region(&buffer, 0, &interleaved[..copy_len]) {
        log::error!("Failed to copy audio samples: {}", e);
        return 0;
    }

    (copy_len / 2) as jint // Return number of sample pairs
}

// ============================================================================
// JNI: Input
// ============================================================================

fn button_from_int(button: jint) -> Option<Button> {
    match button {
        0 => Some(Button::A),
        1 => Some(Button::B),
        2 => Some(Button::Select),
        3 => Some(Button::Start),
        4 => Some(Button::Right),
        5 => Some(Button::Left),
        6 => Some(Button::Up),
        7 => Some(Button::Down),
        8 => Some(Button::L),  // GBA L shoulder button
        9 => Some(Button::R),  // GBA R shoulder button
        _ => None,
    }
}

/// Press a button
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativePressButton(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
    button: jint,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    if let Some(btn) = button_from_int(button) {
        match &mut inner.emulator {
            ActiveEmulator::Gbc(emu) => EmulatorCore::press_button(emu, btn),
            ActiveEmulator::Gba(emu) => EmulatorCore::press_button(emu, btn),
        }
    }
}

/// Release a button
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeReleaseButton(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
    button: jint,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    if let Some(btn) = button_from_int(button) {
        match &mut inner.emulator {
            ActiveEmulator::Gbc(emu) => EmulatorCore::release_button(emu, btn),
            ActiveEmulator::Gba(emu) => EmulatorCore::release_button(emu, btn),
        }
    }
}

// ============================================================================
// JNI: Save States
// ============================================================================

/// Save emulator state to byte array
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeSaveState<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> jbyteArray {
    let null_array = std::ptr::null_mut();

    if ptr == 0 {
        return null_array;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return null_array,
    };

    let result = match &mut inner.emulator {
        ActiveEmulator::Gbc(emu) => {
            // Prepare MBC state before serialization
            emu.bus.prepare_for_save();
            bincode::serialize(emu).map_err(|e| format!("{}", e))
        }
        ActiveEmulator::Gba(emu) => {
            emu.save_state()
        }
    };

    match result {
        Ok(data) => match env.byte_array_from_slice(&data) {
            Ok(arr) => arr.into_raw(),
            Err(e) => {
                log::error!("Failed to create byte array for save state: {}", e);
                null_array
            }
        },
        Err(e) => {
            log::error!("Failed to serialize save state: {}", e);
            null_array
        }
    }
}

/// Load emulator state from byte array
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeLoadState<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    state: JByteArray<'local>,
) -> jboolean {
    if ptr == 0 {
        return JNI_FALSE;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return JNI_FALSE,
    };

    let state_data = match env.convert_byte_array(state) {
        Ok(data) => data,
        Err(e) => {
            log::error!("Failed to convert state byte array: {}", e);
            return JNI_FALSE;
        }
    };

    match &mut inner.emulator {
        ActiveEmulator::Gbc(current_emu) => {
            match bincode::deserialize::<gbc_core::Emulator>(&state_data) {
                Ok(mut loaded_emu) => {
                    // Restore framebuffer
                    loaded_emu.ppu.framebuffer = vec![255; gbc_core::SCREEN_WIDTH * gbc_core::SCREEN_HEIGHT * 3];

                    // Re-create MBC from original ROM and restore saved state
                    if let Some(ref cart) = current_emu.cartridge {
                        let mbc = gbc_core::memory::mbc::create_mbc(cart);
                        loaded_emu.bus.set_mbc(mbc);
                        loaded_emu.bus.restore_from_save();
                        loaded_emu.cartridge = Some(cart.clone());
                    }

                    *current_emu = loaded_emu;
                    log::info!("GBC state loaded successfully");
                    JNI_TRUE
                }
                Err(e) => {
                    log::error!("Failed to deserialize GBC save state: {}", e);
                    JNI_FALSE
                }
            }
        }
        ActiveEmulator::Gba(emu) => {
            match emu.load_state(&state_data) {
                Ok(()) => {
                    log::info!("GBA state loaded successfully");
                    JNI_TRUE
                }
                Err(e) => {
                    log::error!("Failed to load GBA save state: {}", e);
                    JNI_FALSE
                }
            }
        }
    }
}

/// Get battery save data (cartridge RAM)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeGetSaveData<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> jbyteArray {
    let null_array = std::ptr::null_mut();

    if ptr == 0 {
        return null_array;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return null_array,
    };

    let save_data = match &inner.emulator {
        ActiveEmulator::Gbc(emu) => emu.save_data(),
        ActiveEmulator::Gba(emu) => emu.get_save_data(),
    };

    match save_data {
        Some(data) => match env.byte_array_from_slice(&data) {
            Ok(arr) => arr.into_raw(),
            Err(e) => {
                log::error!("Failed to create byte array for save data: {}", e);
                null_array
            }
        },
        None => null_array,
    }
}

/// Load battery save data (cartridge RAM)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeLoadSaveData<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    data: JByteArray<'local>,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    let save_data = match env.convert_byte_array(data) {
        Ok(d) => d,
        Err(e) => {
            log::error!("Failed to convert save data byte array: {}", e);
            return;
        }
    };

    match &mut inner.emulator {
        ActiveEmulator::Gbc(emu) => emu.load_save(&save_data),
        ActiveEmulator::Gba(emu) => emu.load_save_data(&save_data),
    }
    log::info!("Battery save loaded");
}

// ============================================================================
// Firebase Relay Link Adapter (ported from desktop)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RoomData {
    host_name: String,
    guest_name: Option<String>,
    game_hash: u32,
    created_at: u64,
    last_activity: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RelayMessage {
    seq: u32,
    data: u8,
    from: String,
    timestamp: u64,
}

/// GBA-specific message in the relay queue
#[derive(Debug, Clone, Serialize, Deserialize)]
struct GbaRelayMessage {
    seq: u32,
    msg_type: String,
    data: u32,
    #[serde(default)]
    player_id: u8,
    from: String,
    timestamp: u64,
}

#[derive(Debug)]
enum RelayCommand {
    SendByte(u8),
    SendGbaData(GbaLinkData),
    Shutdown,
}

#[derive(Debug)]
enum RelayEvent {
    RoomCreated(String),
    Joined { peer_name: String },
    PeerJoined { peer_name: String },
    ReceivedByte(u8),
    ReceivedGbaData(GbaLinkData),
    PeerDisconnected,
    Error(String),
    LatencyUpdate(u32),
}

struct FirebaseRelay {
    state: LinkState,
    room_code: Option<String>,
    is_host: bool,
    player_name: String,
    peer_name: Option<String>,
    game_hash: u32,
    cmd_tx: Option<Sender<RelayCommand>>,
    event_rx: Option<Receiver<RelayEvent>>,
    thread_handle: Option<JoinHandle<()>>,
    shutdown_flag: Arc<AtomicBool>,
    incoming_bytes: Vec<u8>,
    incoming_gba_data: Vec<GbaLinkData>,
    transfer_pending: bool,
    latency_ms: Option<u32>,
    gba_player_id: u8,
}

impl FirebaseRelay {
    fn new() -> Self {
        Self {
            state: LinkState::Disconnected,
            room_code: None,
            is_host: false,
            player_name: "Player".to_string(),
            peer_name: None,
            game_hash: 0,
            cmd_tx: None,
            event_rx: None,
            thread_handle: None,
            shutdown_flag: Arc::new(AtomicBool::new(false)),
            incoming_bytes: Vec::new(),
            incoming_gba_data: Vec::new(),
            transfer_pending: false,
            latency_ms: None,
            gba_player_id: 0,
        }
    }

    fn set_player_name(&mut self, name: &str) {
        self.player_name = name.to_string();
    }

    fn set_game_hash(&mut self, hash: u32) {
        self.game_hash = hash;
    }

    fn generate_room_code() -> String {
        use rand::Rng;
        let mut rng = rand::thread_rng();
        let chars: Vec<char> = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".chars().collect();
        (0..6)
            .map(|_| chars[rng.gen_range(0..chars.len())])
            .collect()
    }

    fn create_room(&mut self) -> Result<String, String> {
        // Auto-clear error state
        if self.state == LinkState::Error {
            self.disconnect_internal();
        }

        if self.state != LinkState::Disconnected {
            let state_desc = match self.state {
                LinkState::Connecting => "currently connecting",
                LinkState::Connected => "already connected",
                LinkState::Transferring => "currently transferring",
                LinkState::Error | LinkState::Disconnected => unreachable!(),
            };
            return Err(format!("Cannot create room: {}", state_desc));
        }

        let room_code = Self::generate_room_code();
        self.room_code = Some(room_code.clone());
        self.is_host = true;
        self.state = LinkState::Connecting;

        self.start_worker(true, room_code.clone())?;

        Ok(room_code)
    }

    fn join_room(&mut self, room_code: &str) -> Result<(), String> {
        // Auto-clear error state
        if self.state == LinkState::Error {
            self.disconnect_internal();
        }

        if self.state != LinkState::Disconnected {
            let state_desc = match self.state {
                LinkState::Connecting => "currently connecting",
                LinkState::Connected => "already connected",
                LinkState::Transferring => "currently transferring",
                LinkState::Error | LinkState::Disconnected => unreachable!(),
            };
            return Err(format!("Cannot join room: {}", state_desc));
        }

        let room_code = room_code.to_uppercase().trim().to_string();
        if room_code.len() != 6 {
            return Err("Room code must be 6 characters".to_string());
        }

        self.room_code = Some(room_code.clone());
        self.is_host = false;
        self.state = LinkState::Connecting;

        self.start_worker(false, room_code)?;

        Ok(())
    }

    fn start_worker(&mut self, is_host: bool, room_code: String) -> Result<(), String> {
        log::info!("Starting relay worker thread for room: {}", room_code);
        self.shutdown_flag.store(false, Ordering::SeqCst);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let player_name = self.player_name.clone();
        let game_hash = self.game_hash;
        let shutdown_flag = Arc::clone(&self.shutdown_flag);

        log::debug!("Spawning worker thread...");
        let handle = thread::spawn(move || {
            log::info!("Worker thread started");
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_relay_worker(
                    room_code,
                    is_host,
                    player_name,
                    game_hash,
                    cmd_rx,
                    event_tx,
                    shutdown_flag,
                );
            }));
            match result {
                Ok(()) => log::info!("Worker thread exiting normally"),
                Err(e) => log::error!("Worker thread panicked: {:?}", e),
            }
        });

        self.cmd_tx = Some(cmd_tx);
        self.event_rx = Some(event_rx);
        self.thread_handle = Some(handle);

        log::info!("Worker thread spawned successfully");
        Ok(())
    }

    fn process_events(&mut self) {
        let events: Vec<RelayEvent> = if let Some(ref rx) = self.event_rx {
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
                RelayEvent::RoomCreated(code) => {
                    log::info!("Event: Room created - {}", code);
                    self.room_code = Some(code);
                    self.gba_player_id = 0; // Host is player 0
                }
                RelayEvent::Joined { peer_name } => {
                    log::info!("Event: Joined room, peer: {}", peer_name);
                    self.state = LinkState::Connected;
                    self.peer_name = Some(peer_name.clone());
                    self.gba_player_id = 1; // Guest is player 1
                }
                RelayEvent::PeerJoined { peer_name } => {
                    log::info!("Event: Peer joined - {}", peer_name);
                    self.state = LinkState::Connected;
                    self.peer_name = Some(peer_name.clone());
                }
                RelayEvent::ReceivedByte(byte) => {
                    self.incoming_bytes.push(byte);
                    self.transfer_pending = false;
                }
                RelayEvent::ReceivedGbaData(data) => {
                    self.incoming_gba_data.push(data);
                    self.transfer_pending = false;
                }
                RelayEvent::PeerDisconnected => {
                    log::info!("Event: Peer disconnected");
                    self.state = LinkState::Disconnected;
                    self.peer_name = None;
                    self.cleanup();
                }
                RelayEvent::Error(msg) => {
                    log::error!("Event: Relay error: {}", msg);
                    self.state = LinkState::Error;
                    self.cleanup();
                }
                RelayEvent::LatencyUpdate(ms) => {
                    self.latency_ms = Some(ms);
                }
            }
        }
    }

    fn cleanup(&mut self) {
        self.cmd_tx = None;
        self.event_rx = None;
        self.incoming_bytes.clear();
        self.incoming_gba_data.clear();
        self.transfer_pending = false;
    }

    /// Internal disconnect implementation (avoids trait ambiguity)
    fn disconnect_internal(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(RelayCommand::Shutdown);
        }
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.state = LinkState::Disconnected;
        self.cleanup();

        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }

        self.room_code = None;
        self.peer_name = None;
    }
}

/// GBA Link Adapter implementation for FirebaseRelay
impl GbaLinkAdapter for FirebaseRelay {
    fn is_connected(&self) -> bool {
        self.state == LinkState::Connected
    }

    fn is_parent(&self) -> bool {
        self.is_host
    }

    fn get_player_id(&self) -> u8 {
        self.gba_player_id
    }

    fn poll_data(&mut self) -> Option<GbaLinkData> {
        if self.incoming_gba_data.is_empty() {
            None
        } else {
            Some(self.incoming_gba_data.remove(0))
        }
    }

    fn send_data(&mut self, data: GbaLinkData) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(RelayCommand::SendGbaData(data));
            self.transfer_pending = true;
        }
    }

    fn tick(&mut self) {
        self.process_events();
    }

    fn disconnect(&mut self) {
        self.disconnect_internal();
    }

    fn peer_name(&self) -> Option<&str> {
        self.peer_name.as_deref()
    }
}

impl LinkAdapter for FirebaseRelay {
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
            let _ = tx.send(RelayCommand::SendByte(byte));
            self.transfer_pending = true;
        }
    }

    fn is_transfer_pending(&self) -> bool {
        self.transfer_pending
    }

    fn tick(&mut self) {
        self.process_events();
    }

    fn disconnect(&mut self) {
        self.disconnect_internal();
    }

    fn latency_ms(&self) -> Option<u32> {
        self.latency_ms
    }

    fn peer_name(&self) -> Option<&str> {
        self.peer_name.as_deref()
    }
}

impl Drop for FirebaseRelay {
    fn drop(&mut self) {
        self.disconnect_internal();
    }
}

fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn run_relay_worker(
    room_code: String,
    is_host: bool,
    player_name: String,
    game_hash: u32,
    cmd_rx: Receiver<RelayCommand>,
    event_tx: Sender<RelayEvent>,
    shutdown_flag: Arc<AtomicBool>,
) {
    log::info!("Link relay worker starting - room: {}, is_host: {}, player: {}",
               room_code, is_host, player_name);

    let database_url = "https://gbc-emu-default-rtdb.firebaseio.com";

    // Use ureq's built-in TLS support (rustls with webpki-roots)
    log::debug!("Building HTTP client...");
    let client = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();
    log::debug!("HTTP client built successfully");

    log::info!("HTTP client configured, connecting to Firebase RTDB");

    let base_url = format!("{}/rooms/{}", database_url, room_code);

    let mut send_seq: u32 = 0;
    let mut recv_seq: u32 = 0;
    let mut last_poll = Instant::now();
    let mut last_heartbeat = Instant::now();
    let mut connected = false;

    let role = if is_host { "host" } else { "guest" };
    let peer_role = if is_host { "guest" } else { "host" };

    if is_host {
        log::info!("Creating room as host...");
        let room_data = RoomData {
            host_name: player_name.clone(),
            guest_name: None,
            game_hash,
            created_at: current_timestamp(),
            last_activity: current_timestamp(),
        };

        let url = format!("{}/info.json", base_url);
        log::debug!("PUT request to: {}", url);
        match client.put(&url).send_json(&room_data) {
            Ok(_) => {
                log::info!("Room created successfully: {}", room_code);
                let _ = event_tx.send(RelayEvent::RoomCreated(room_code.clone()));
            }
            Err(e) => {
                log::error!("Failed to create room: {}", e);
                let _ = event_tx.send(RelayEvent::Error(format!("Failed to create room: {}", e)));
                return;
            }
        }
    } else {
        log::info!("Joining room as guest...");
        let url = format!("{}/info.json", base_url);
        log::debug!("GET request to: {}", url);
        match client.get(&url).call() {
            Ok(response) => {
                log::debug!("Got response, parsing JSON...");
                match response.into_json::<Option<RoomData>>() {
                    Ok(Some(room_data)) => {
                        log::info!("Found room with host: {}", room_data.host_name);
                        if room_data.game_hash != game_hash
                            && game_hash != 0
                            && room_data.game_hash != 0
                        {
                            log::warn!("Game hash mismatch: host={}, guest={}", room_data.game_hash, game_hash);
                            let _ = event_tx.send(RelayEvent::Error(
                                "Game mismatch - both players must load the same game".to_string(),
                            ));
                            return;
                        }

                        let updated = RoomData {
                            guest_name: Some(player_name.clone()),
                            last_activity: current_timestamp(),
                            ..room_data.clone()
                        };

                        let url = format!("{}/info.json", base_url);
                        log::debug!("Updating room with guest name...");
                        if let Err(e) = client.put(&url).send_json(&updated) {
                            log::error!("Failed to update room with guest: {}", e);
                            let _ =
                                event_tx.send(RelayEvent::Error(format!("Failed to join room: {}", e)));
                            return;
                        }

                        log::info!("Successfully joined room, connected to: {}", room_data.host_name);
                        connected = true;
                        let _ = event_tx.send(RelayEvent::Joined {
                            peer_name: room_data.host_name,
                        });
                    }
                    Ok(None) => {
                        log::warn!("Room not found: {}", room_code);
                        let _ = event_tx.send(RelayEvent::Error("Room not found".to_string()));
                        return;
                    }
                    Err(e) => {
                        log::error!("Invalid room data: {}", e);
                        let _ =
                            event_tx.send(RelayEvent::Error(format!("Invalid room data: {}", e)));
                        return;
                    }
                }
            }
            Err(e) => {
                log::error!("Failed to find room - HTTP error: {}", e);
                let _ = event_tx.send(RelayEvent::Error(format!("Failed to find room: {}", e)));
                return;
            }
        }
    }

    log::info!("Entering main relay loop");
    let mut loop_count: u64 = 0;

    loop {
        loop_count += 1;
        if loop_count == 1 || loop_count % 1000 == 0 {
            log::debug!("Relay loop iteration {}, connected={}", loop_count, connected);
        }

        if shutdown_flag.load(Ordering::SeqCst) {
            log::info!("Shutdown flag set, exiting loop");
            break;
        }

        match cmd_rx.recv_timeout(Duration::from_millis(10)) {
            Ok(RelayCommand::SendByte(byte)) => {
                send_seq += 1;
                let msg = RelayMessage {
                    seq: send_seq,
                    data: byte,
                    from: role.to_string(),
                    timestamp: current_timestamp(),
                };

                let url = format!("{}/messages/{}/{}.json", base_url, role, send_seq);
                if let Err(e) = client.put(&url).send_json(&msg) {
                    log::warn!("Failed to send byte: {}", e);
                }
            }
            Ok(RelayCommand::SendGbaData(gba_data)) => {
                send_seq += 1;
                let (msg_type, data, player_id) = match gba_data {
                    GbaLinkData::Normal8(byte) => ("normal8".to_string(), byte as u32, 0),
                    GbaLinkData::Normal32(word) => ("normal32".to_string(), word, 0),
                    GbaLinkData::Multi { player_id, data } => {
                        ("multi".to_string(), data as u32, player_id)
                    }
                };

                let msg = GbaRelayMessage {
                    seq: send_seq,
                    msg_type,
                    data,
                    player_id,
                    from: role.to_string(),
                    timestamp: current_timestamp(),
                };

                let url = format!("{}/gba_messages/{}/{}.json", base_url, role, send_seq);
                if let Err(e) = client.put(&url).send_json(&msg) {
                    log::warn!("Failed to send GBA data: {}", e);
                }
            }
            Ok(RelayCommand::Shutdown) => {
                log::info!("Received Shutdown command");
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                log::info!("Command channel disconnected");
                break;
            }
        }

        if last_poll.elapsed() >= Duration::from_millis(16) {
            last_poll = Instant::now();

            if is_host && !connected {
                let url = format!("{}/info.json", base_url);
                match client.get(&url).call() {
                    Ok(response) => {
                        if let Ok(Some(room_data)) = response.into_json::<Option<RoomData>>() {
                            if let Some(guest_name) = room_data.guest_name {
                                log::info!("Guest joined: {}", guest_name);
                                connected = true;
                                let _ = event_tx.send(RelayEvent::PeerJoined { peer_name: guest_name });
                            }
                        }
                    }
                    Err(e) => {
                        if loop_count % 100 == 0 {
                            log::warn!("Failed to poll room info: {}", e);
                        }
                    }
                }
            }

            if connected {
                // Check for incoming GBC messages
                let url = format!(
                    "{}/messages/{}.json?orderBy=\"seq\"&startAt={}",
                    base_url,
                    peer_role,
                    recv_seq + 1
                );

                if let Ok(response) = client.get(&url).call() {
                    if let Ok(Some(messages)) =
                        response.into_json::<Option<HashMap<String, RelayMessage>>>()
                    {
                        let mut sorted: Vec<_> = messages.values().collect();
                        sorted.sort_by_key(|m| m.seq);

                        for msg in sorted {
                            if msg.seq > recv_seq {
                                recv_seq = msg.seq;
                                let _ = event_tx.send(RelayEvent::ReceivedByte(msg.data));
                            }
                        }
                    }
                }

                // Check for incoming GBA messages
                let url = format!(
                    "{}/gba_messages/{}.json?orderBy=\"seq\"&startAt={}",
                    base_url,
                    peer_role,
                    recv_seq + 1
                );

                if let Ok(response) = client.get(&url).call() {
                    if let Ok(Some(messages)) =
                        response.into_json::<Option<HashMap<String, GbaRelayMessage>>>()
                    {
                        let mut sorted: Vec<_> = messages.values().collect();
                        sorted.sort_by_key(|m| m.seq);

                        for msg in sorted {
                            if msg.seq > recv_seq {
                                recv_seq = msg.seq;
                                let gba_data = match msg.msg_type.as_str() {
                                    "normal8" => GbaLinkData::Normal8(msg.data as u8),
                                    "normal32" => GbaLinkData::Normal32(msg.data),
                                    "multi" => GbaLinkData::Multi {
                                        player_id: msg.player_id,
                                        data: msg.data as u16,
                                    },
                                    _ => continue,
                                };
                                let _ = event_tx.send(RelayEvent::ReceivedGbaData(gba_data));
                            }
                        }
                    }
                }
            }
        }

        if last_heartbeat.elapsed() >= Duration::from_secs(5) {
            last_heartbeat = Instant::now();

            let url = format!("{}/heartbeat/{}.json", base_url, role);
            let timestamp = current_timestamp();
            let _ = client.put(&url).send_json(&timestamp);

            if connected {
                let url = format!("{}/heartbeat/{}.json", base_url, peer_role);
                if let Ok(response) = client.get(&url).call() {
                    if let Ok(Some(peer_timestamp)) = response.into_json::<Option<u64>>() {
                        let now = current_timestamp();
                        if now.saturating_sub(peer_timestamp) > 15000 {
                            let _ = event_tx.send(RelayEvent::PeerDisconnected);
                            break;
                        }
                        let latency = ((now.saturating_sub(peer_timestamp)) / 2) as u32;
                        let _ = event_tx.send(RelayEvent::LatencyUpdate(latency.min(999)));
                    }
                }
            }
        }
    }

    if is_host {
        let url = format!("{}.json", base_url);
        let _ = client.delete(&url).call();
    } else {
        let url = format!("{}/info/guest_name.json", base_url);
        let _ = client.delete(&url).call();
    }
}

// ============================================================================
// JNI: Link Cable
// ============================================================================

/// Create a room for Link Cable, returns room code string (GBC and GBA)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeCreateRoom<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    player_name: JString<'local>,
) -> jstring {
    log::info!("nativeCreateRoom called");
    let null_string = std::ptr::null_mut();

    if ptr == 0 {
        log::error!("nativeCreateRoom: ptr is null");
        return null_string;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(e) => {
            log::error!("nativeCreateRoom: failed to lock mutex: {}", e);
            return null_string;
        }
    };

    let name: String = match env.get_string(&player_name) {
        Ok(s) => s.into(),
        Err(_) => "Player".to_string(),
    };
    log::info!("Creating room for player: {}", name);

    let mut relay = FirebaseRelay::new();
    relay.set_player_name(&name);

    // Get game hash based on emulator type
    match &inner.emulator {
        ActiveEmulator::Gbc(emu) => {
            if let Some(ref cart) = emu.cartridge {
                relay.set_game_hash(cart.header.global_checksum as u32);
                log::debug!("GBC game hash set to: {}", cart.header.global_checksum);
            }
        }
        ActiveEmulator::Gba(emu) => {
            let hash = emu.game_hash();
            relay.set_game_hash(hash);
            log::debug!("GBA game hash set to: {}", hash);
        }
    }

    match relay.create_room() {
        Ok(room_code) => {
            log::info!("Room created with code: {}", room_code);
            let code_clone = room_code.clone();
            inner.link = Some(relay);

            match env.new_string(&code_clone) {
                Ok(s) => s.into_raw(),
                Err(e) => {
                    log::error!("Failed to create JNI string: {}", e);
                    null_string
                }
            }
        }
        Err(e) => {
            log::error!("Failed to create room: {}", e);
            null_string
        }
    }
}

/// Join a room for Link Cable (GBC and GBA)
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeJoinRoom<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    room_code: JString<'local>,
    player_name: JString<'local>,
) -> jboolean {
    log::info!("nativeJoinRoom called");
    if ptr == 0 {
        log::error!("nativeJoinRoom: ptr is null");
        return JNI_FALSE;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(e) => {
            log::error!("nativeJoinRoom: failed to lock mutex: {}", e);
            return JNI_FALSE;
        }
    };

    let code: String = match env.get_string(&room_code) {
        Ok(s) => s.into(),
        Err(_) => {
            log::error!("nativeJoinRoom: failed to get room code string");
            return JNI_FALSE;
        }
    };

    let name: String = match env.get_string(&player_name) {
        Ok(s) => s.into(),
        Err(_) => "Player".to_string(),
    };

    log::info!("Joining room {} as player: {}", code, name);

    let mut relay = FirebaseRelay::new();
    relay.set_player_name(&name);

    // Get game hash based on emulator type
    match &inner.emulator {
        ActiveEmulator::Gbc(emu) => {
            if let Some(ref cart) = emu.cartridge {
                relay.set_game_hash(cart.header.global_checksum as u32);
                log::debug!("GBC game hash set to: {}", cart.header.global_checksum);
            }
        }
        ActiveEmulator::Gba(emu) => {
            let hash = emu.game_hash();
            relay.set_game_hash(hash);
            log::debug!("GBA game hash set to: {}", hash);
        }
    }

    match relay.join_room(&code) {
        Ok(()) => {
            log::info!("Successfully initiated join for room: {}", code);
            inner.link = Some(relay);
            JNI_TRUE
        }
        Err(e) => {
            log::error!("Failed to join room: {}", e);
            JNI_FALSE
        }
    }
}

/// Disconnect Link Cable
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeDisconnectLink(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) {
    if ptr == 0 {
        return;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let mut inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    if let Some(ref mut link) = inner.link {
        link.disconnect_internal();
    }
    inner.link = None;
}

/// Check if Link is connected
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeLinkIsConnected(
    _env: JNIEnv,
    _class: JClass,
    ptr: jlong,
) -> jboolean {
    if ptr == 0 {
        return JNI_FALSE;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return JNI_FALSE,
    };

    match &inner.link {
        Some(link) if link.state == LinkState::Connected => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

/// Get Link peer name
#[no_mangle]
pub extern "system" fn Java_com_insomniacpanda_gbcemu_EmulatorCore_nativeLinkGetPeerName<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> jstring {
    let null_string = std::ptr::null_mut();

    if ptr == 0 {
        return null_string;
    }

    let wrapper = unsafe { &*(ptr as *mut EmulatorWrapper) };
    let inner = match wrapper.inner.lock() {
        Ok(guard) => guard,
        Err(_) => return null_string,
    };

    match &inner.link {
        Some(link) => match link.peer_name.as_ref() {
            Some(name) => match env.new_string(name) {
                Ok(s) => s.into_raw(),
                Err(_) => null_string,
            },
            None => null_string,
        },
        None => null_string,
    }
}
