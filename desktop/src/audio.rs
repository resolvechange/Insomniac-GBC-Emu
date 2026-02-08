use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::sync::atomic::{AtomicUsize, AtomicBool, Ordering};
use std::sync::Arc;
use std::cell::UnsafeCell;
use std::time::{Duration, Instant};

/// Lock-free single-producer single-consumer ring buffer for audio samples.
///
/// This design avoids mutex contention between the main emulation thread
/// and the SDL audio callback thread, preventing audio glitches.
pub struct RingBuffer {
    /// Storage for stereo samples as (left, right) pairs
    buffer: Box<[UnsafeCell<(f32, f32)>]>,
    /// Capacity (power of 2 for efficient modulo)
    capacity: usize,
    /// Read position - only modified by consumer (audio callback)
    read_pos: AtomicUsize,
    /// Write position - only modified by producer (main thread)
    write_pos: AtomicUsize,
}

// Safety: RingBuffer is designed for single-producer single-consumer access.
// The producer only writes to write_pos and buffer slots ahead of read_pos.
// The consumer only writes to read_pos and reads from buffer slots behind write_pos.
unsafe impl Send for RingBuffer {}
unsafe impl Sync for RingBuffer {}

impl RingBuffer {
    /// Create a new ring buffer with the given capacity.
    /// Capacity should be a power of 2 for efficient modulo operations.
    pub fn new(capacity: usize) -> Self {
        // Round up to next power of 2
        let capacity = capacity.next_power_of_two();

        let mut buffer = Vec::with_capacity(capacity);
        for _ in 0..capacity {
            buffer.push(UnsafeCell::new((0.0, 0.0)));
        }

        Self {
            buffer: buffer.into_boxed_slice(),
            capacity,
            read_pos: AtomicUsize::new(0),
            write_pos: AtomicUsize::new(0),
        }
    }

    /// Push a stereo sample pair. Returns false if buffer is full.
    #[inline]
    pub fn push(&self, sample: (f32, f32)) -> bool {
        let write = self.write_pos.load(Ordering::Relaxed);
        let read = self.read_pos.load(Ordering::Acquire);

        // Check if buffer is full
        if write.wrapping_sub(read) >= self.capacity {
            return false;
        }

        // Write the sample
        // Safety: We're the only writer and we've verified there's space
        unsafe {
            let ptr = self.buffer[write & (self.capacity - 1)].get();
            ptr.write(sample);
        }

        // Publish the write
        self.write_pos.store(write.wrapping_add(1), Ordering::Release);
        true
    }

    /// Pop a stereo sample pair. Returns None if buffer is empty.
    #[inline]
    pub fn pop(&self) -> Option<(f32, f32)> {
        let read = self.read_pos.load(Ordering::Relaxed);
        let write = self.write_pos.load(Ordering::Acquire);

        // Check if buffer is empty
        if read == write {
            return None;
        }

        // Read the sample
        // Safety: We're the only reader and we've verified there's data
        let sample = unsafe {
            let ptr = self.buffer[read & (self.capacity - 1)].get();
            ptr.read()
        };

        // Publish the read
        self.read_pos.store(read.wrapping_add(1), Ordering::Release);
        Some(sample)
    }

    /// Get the current number of samples in the buffer.
    #[inline]
    pub fn len(&self) -> usize {
        let write = self.write_pos.load(Ordering::Relaxed);
        let read = self.read_pos.load(Ordering::Relaxed);
        write.wrapping_sub(read)
    }

    /// Get the buffer capacity.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Check if the buffer is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Audio callback that pulls samples from the ring buffer with smooth underrun handling.
struct GbcAudioCallback {
    ring_buffer: Arc<RingBuffer>,
    /// Last sample for interpolation during underruns
    last_sample: (f32, f32),
    /// Fade multiplier for smooth underrun handling (1.0 = full volume, 0.0 = silent)
    underrun_fade: f32,
    /// Recovery fade for smooth transition back from underrun
    recovery_fade: f32,
}

impl AudioCallback for GbcAudioCallback {
    type Channel = f32;

    fn callback(&mut self, out: &mut [f32]) {
        // Process in stereo pairs
        for chunk in out.chunks_exact_mut(2) {
            if let Some((l, r)) = self.ring_buffer.pop() {
                // Got a sample - store it and handle recovery from underrun
                self.last_sample = (l, r);

                if self.underrun_fade < 1.0 {
                    // Recovering from underrun - fade back in smoothly
                    self.recovery_fade = (self.recovery_fade + 0.01).min(1.0);
                    self.underrun_fade = self.recovery_fade;
                } else {
                    self.recovery_fade = 1.0;
                }

                chunk[0] = l * self.underrun_fade;
                chunk[1] = r * self.underrun_fade;
            } else {
                // UNDERRUN: Fade out smoothly instead of clicking to silence
                // Decay factor of 0.995 gives ~150ms fade at 44100Hz
                self.underrun_fade *= 0.995;
                self.recovery_fade = self.underrun_fade;

                // Output faded last sample to avoid clicks
                chunk[0] = self.last_sample.0 * self.underrun_fade;
                chunk[1] = self.last_sample.1 * self.underrun_fade;
            }
        }
    }
}

/// Audio output system using a lock-free ring buffer.
///
/// This architecture matches the Android implementation:
/// - Main thread pushes samples to ring buffer (non-blocking)
/// - SDL audio callback pulls samples (lock-free)
/// - Smooth underrun handling prevents clicks
pub struct AudioOutput {
    _device: AudioDevice<GbcAudioCallback>,
    ring_buffer: Arc<RingBuffer>,
    running: Arc<AtomicBool>,
    pub sample_rate: u32,
}

impl AudioOutput {
    /// Create a new audio output with lock-free ring buffer.
    pub fn new() -> Result<Self, String> {
        let sdl_context = sdl2::init().map_err(|e| e.to_string())?;
        let audio_subsystem = sdl_context.audio().map_err(|e| e.to_string())?;

        // Use smaller callback buffer for lower latency
        // 512 samples at 44100Hz = ~11.6ms latency
        let desired_spec = AudioSpecDesired {
            freq: Some(44100),
            channels: Some(2),
            samples: Some(512),
        };

        // Ring buffer sized for ~185ms of audio (8192 stereo samples)
        // This provides enough buffer to handle timing jitter
        let ring_buffer = Arc::new(RingBuffer::new(8192));
        let ring_buffer_clone = ring_buffer.clone();
        let running = Arc::new(AtomicBool::new(true));

        let device = audio_subsystem.open_playback(None, &desired_spec, |spec| {
            println!("Audio: {} Hz, {} ch, {} samples/callback",
                     spec.freq, spec.channels, spec.samples);
            GbcAudioCallback {
                ring_buffer: ring_buffer_clone,
                last_sample: (0.0, 0.0),
                underrun_fade: 1.0,
                recovery_fade: 1.0,
            }
        }).map_err(|e| e.to_string())?;

        device.resume();

        Ok(Self {
            _device: device,
            ring_buffer,
            running,
            sample_rate: 44100,
        })
    }

    /// Push a single stereo sample to the audio buffer.
    /// Returns true if the sample was queued, false if the buffer is full.
    #[inline]
    pub fn push_sample(&self, sample: (f32, f32)) -> bool {
        self.ring_buffer.push(sample)
    }

    /// Queue multiple samples from a slice (for compatibility with existing code).
    /// Samples that don't fit are dropped.
    pub fn queue_samples(&self, samples: &[(f32, f32)]) {
        for &sample in samples {
            // Try to push, ignore if buffer is full
            // This provides natural backpressure - if we're producing faster
            // than consuming, we drop the excess rather than accumulating
            let _ = self.ring_buffer.push(sample);
        }
    }

    /// Push samples with blocking wait. Returns number of samples successfully queued.
    /// Spin-waits for buffer space with a timeout to prevent deadlock.
    /// This creates natural backpressure like Android's AudioTrack.WRITE_BLOCKING.
    pub fn queue_samples_blocking(&self, samples: &[(f32, f32)], timeout: Duration) -> usize {
        let deadline = Instant::now() + timeout;
        let mut queued = 0;

        for &sample in samples {
            // Try to push, spin-wait if full
            while !self.ring_buffer.push(sample) {
                if Instant::now() >= deadline {
                    // Timeout - return partial success
                    return queued;
                }
                std::hint::spin_loop();
            }
            queued += 1;
        }
        queued
    }

    /// Get the current buffer fill level as a ratio (0.0 = empty, 1.0 = full).
    pub fn buffer_level(&self) -> f32 {
        self.ring_buffer.len() as f32 / self.ring_buffer.capacity() as f32
    }

    /// Check if we should throttle emulation (buffer getting too full).
    /// Returns true if buffer is more than 50% full for earlier backpressure.
    pub fn should_throttle(&self) -> bool {
        self.buffer_level() > 0.5
    }

    /// Check if buffer is critically full (risk of overflow).
    /// Returns true if buffer is more than 90% full.
    pub fn is_critically_full(&self) -> bool {
        self.buffer_level() > 0.9
    }

    /// Check if we're running low on samples (potential underrun).
    /// Returns true if buffer is less than 20% full.
    pub fn running_low(&self) -> bool {
        self.buffer_level() < 0.2
    }

    /// Get the number of samples currently buffered.
    pub fn buffered_samples(&self) -> usize {
        self.ring_buffer.len()
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}
