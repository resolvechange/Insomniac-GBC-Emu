use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mixer {
    pub master_enable: bool,
    pub left_volume: u8,  // 0-7
    pub right_volume: u8, // 0-7
    pub panning: u8,      // NR51: which channels go to which output

    // Audio output buffer
    #[serde(skip)]
    pub sample_buffer: Vec<(f32, f32)>,
    pub sample_timer: f32,
    pub sample_rate: f32,
    pub cycles_per_sample: f32,
}

impl Mixer {
    pub fn new(sample_rate: f32) -> Self {
        let cpu_clock = 4_194_304.0f32;
        Self {
            master_enable: true,
            left_volume: 7,
            right_volume: 7,
            panning: 0xFF,
            sample_buffer: Vec::with_capacity(1024),
            sample_timer: 0.0,
            sample_rate,
            cycles_per_sample: cpu_clock / sample_rate,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let cpu_clock = 4_194_304.0f32;
        self.sample_rate = sample_rate;
        self.cycles_per_sample = cpu_clock / sample_rate;
    }

    pub fn mix(&mut self, ch1: f32, ch2: f32, ch3: f32, ch4: f32) {
        if !self.master_enable { return; }

        self.sample_timer += 1.0;
        if self.sample_timer < self.cycles_per_sample { return; }
        self.sample_timer -= self.cycles_per_sample;

        let mut left = 0.0f32;
        let mut right = 0.0f32;

        if self.panning & 0x10 != 0 { left += ch1; }
        if self.panning & 0x01 != 0 { right += ch1; }
        if self.panning & 0x20 != 0 { left += ch2; }
        if self.panning & 0x02 != 0 { right += ch2; }
        if self.panning & 0x40 != 0 { left += ch3; }
        if self.panning & 0x04 != 0 { right += ch3; }
        if self.panning & 0x80 != 0 { left += ch4; }
        if self.panning & 0x08 != 0 { right += ch4; }

        left *= (self.left_volume as f32 + 1.0) / 32.0;
        right *= (self.right_volume as f32 + 1.0) / 32.0;

        self.sample_buffer.push((left, right));
    }

    pub fn drain_samples(&mut self) -> Vec<(f32, f32)> {
        std::mem::take(&mut self.sample_buffer)
    }
}
