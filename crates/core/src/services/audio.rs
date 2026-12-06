//! Audio model, `wpctl` (PipeWire) and `pactl` (PulseAudio) parsers, and the test tone.

/// An output (sink) or input (source) device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    /// Backend identifier: the PipeWire node id, or the PulseAudio name.
    pub id: String,
    pub name: String,
    /// Volume in percent (may exceed 100).
    pub volume: u8,
    pub muted: bool,
    pub default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioState {
    pub sinks: Vec<AudioDevice>,
    pub sources: Vec<AudioDevice>,
}

impl AudioState {
    pub fn default_sink(&self) -> Option<&AudioDevice> {
        self.sinks.iter().find(|d| d.default)
    }
    pub fn default_source(&self) -> Option<&AudioDevice> {
        self.sources.iter().find(|d| d.default)
    }
}

/// Which half of the audio graph a section refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Output,
    Input,
}

fn strip_tree(line: &str) -> &str {
    line.trim_start_matches(|c: char| c.is_whitespace() || "│├└─".contains(c))
}

/// Parses the Sinks/Sources of `wpctl status`.
pub fn parse_wpctl_status(text: &str) -> AudioState {
    let mut st = AudioState::default();
    let mut section: Option<Direction> = None;
    let mut in_audio = false;
    for raw in text.lines() {
        let line = strip_tree(raw);
        if raw.starts_with("Audio") {
            in_audio = true;
            continue;
        }
        if raw.starts_with("Video") || raw.starts_with("Settings") {
            in_audio = false;
            section = None;
            continue;
        }
        if !in_audio {
            continue;
        }
        match line.trim_end() {
            "Sinks:" => section = Some(Direction::Output),
            "Sources:" => section = Some(Direction::Input),
            "Devices:" | "Filters:" | "Streams:" => section = None,
            _ => {
                let Some(dir) = section else { continue };
                if let Some(dev) = parse_wpctl_node(line) {
                    match dir {
                        Direction::Output => st.sinks.push(dev),
                        Direction::Input => st.sources.push(dev),
                    }
                }
            }
        }
    }
    st
}

/// `*  107. Audio HDMI   [vol: 0.41 MUTED]`
fn parse_wpctl_node(line: &str) -> Option<AudioDevice> {
    let (default, rest) = match line.strip_prefix('*') {
        Some(r) => (true, r.trim_start()),
        None => (false, line),
    };
    let (id, rest) = rest.split_once(". ")?;
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let (name, vol) = rest.rsplit_once("[vol:")?;
    let vol = vol.trim_end().trim_end_matches(']');
    let muted = vol.contains("MUTED");
    let value: f32 = vol.split_whitespace().next()?.parse().ok()?;
    Some(AudioDevice { id: id.to_string(), name: name.trim().to_string(), volume: (value * 100.0).round().clamp(0.0, 255.0) as u8, muted, default })
}

/// Parses `pactl list sinks|sources` (C locale) into devices; `default` is the
/// name from `pactl get-default-sink|source`. Monitor sources are skipped.
pub fn parse_pactl_list(text: &str, kind: &str, default: &str) -> Vec<AudioDevice> {
    let header = format!("{kind} #");
    let mut out = Vec::new();
    let mut cur: Option<AudioDevice> = None;
    for line in text.lines() {
        if line.starts_with(&header) {
            out.extend(cur.take());
            cur = Some(AudioDevice { id: String::new(), name: String::new(), volume: 0, muted: false, default: false });
            continue;
        }
        let Some(d) = cur.as_mut() else { continue };
        let t = line.trim();
        if let Some(v) = t.strip_prefix("Name: ") {
            d.id = v.to_string();
            d.default = v == default;
        } else if let Some(v) = t.strip_prefix("Description: ") {
            d.name = v.to_string();
        } else if let Some(v) = t.strip_prefix("Mute: ") {
            d.muted = v == "yes";
        } else if let Some(v) = t.strip_prefix("Volume: ") {
            // `front-left: 22938 /  35% / -27.36 dB, front-right: ...`
            if let Some(pct) = v.split('/').nth(1).and_then(|p| p.trim().trim_end_matches('%').parse::<u32>().ok()) {
                d.volume = pct.min(255) as u8;
            }
        }
    }
    out.extend(cur);
    out.retain(|d| !d.id.is_empty() && !d.id.ends_with(".monitor"));
    out
}

/// Formats a percentage for `wpctl set-volume` (`0.35`).
pub fn wpctl_volume(percent: u8) -> String {
    format!("{:.2}", f32::from(percent) / 100.0)
}

/// A short 16-bit mono WAV sine beep (for the audio test), 44.1 kHz, with fades.
pub fn test_tone_wav(freq_hz: f32, millis: u32) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let n = (RATE as u64 * u64::from(millis) / 1000) as usize;
    let fade = (RATE as usize / 50).min(n / 2).max(1);
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let env = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
        let s = (std::f32::consts::TAU * freq_hz * i as f32 / RATE as f32).sin() * 0.4 * env;
        data.extend_from_slice(&((s * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    const WPCTL: &str = "PipeWire 'pipewire-0' [1.6.9]\n └─ Clients:\n        33. pipewire   [1.6.9]\n\nAudio\n ├─ Devices:\n │      50. AD107 High Definition Audio Controller [alsa]\n │  \n ├─ Sinks:\n │      34. Audio interno/JACK                  [vol: 0.35]\n │      83. Easy Effects Sink                   [vol: 1.00 MUTED]\n │  *  107. Audio HDMI                          [vol: 0.41]\n │  \n ├─ Sources:\n │  *   46. Micrófono interno/JACK             [vol: 0.20]\n │  \n ├─ Filters:\n │  \n └─ Streams:\n        49. PipeWire ALSA [fluidsynth]                                  \n             59. output_FL       > Easy Effects Sink:playback_FL\t[active]\n\nVideo\n ├─ Devices:\n │      60. Webcam  [v4l2]\n";

    #[test]
    fn wpctl_sinks_and_sources() {
        let s = parse_wpctl_status(WPCTL);
        assert_eq!(s.sinks.len(), 3);
        assert_eq!(s.sources.len(), 1);
        let d = s.default_sink().unwrap();
        assert_eq!((d.id.as_str(), d.name.as_str(), d.volume, d.muted), ("107", "Audio HDMI", 41, false));
        assert!(s.sinks[1].muted);
        assert_eq!(s.default_source().unwrap().name, "Micrófono interno/JACK");
    }

    #[test]
    fn wpctl_ignores_video_and_streams() {
        let s = parse_wpctl_status(WPCTL);
        assert!(s.sinks.iter().chain(&s.sources).all(|d| !d.name.contains("Webcam") && !d.name.contains("output_FL")));
    }

    const PACTL: &str = "Sink #66\n\tState: IDLE\n\tName: alsa_output.analog\n\tDescription: Analog\n\tMute: no\n\tVolume: front-left: 22938 /  35% / -27.36 dB,   front-right: 22938 /  35% / -27.36 dB\n\nSink #67\n\tName: hdmi\n\tDescription: HDMI\n\tMute: yes\n\tVolume: front-left: 65536 / 100% / 0.00 dB\n";

    #[test]
    fn pactl_sinks() {
        let s = parse_pactl_list(PACTL, "Sink", "hdmi");
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].volume, s[0].muted, s[0].default), (35, false, false));
        assert_eq!((s[1].volume, s[1].muted, s[1].default), (100, true, true));
        assert_eq!(s[1].name, "HDMI");
    }

    #[test]
    fn pactl_skips_monitors() {
        let t = "Source #1\n\tName: alsa_output.x.monitor\n\tDescription: Monitor\n\tMute: no\n\tVolume: front-left: 1 / 50% / 0 dB\n\nSource #2\n\tName: mic\n\tDescription: Mic\n\tMute: no\n\tVolume: mono: 1 / 50% / 0 dB\n";
        let s = parse_pactl_list(t, "Source", "mic");
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id, "mic");
    }

    #[test]
    fn volume_format() {
        assert_eq!(wpctl_volume(35), "0.35");
        assert_eq!(wpctl_volume(100), "1.00");
    }

    #[test]
    fn tone_is_valid_wav() {
        let w = test_tone_wav(440.0, 100);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        let data_len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
        assert_eq!(data_len, w.len() - 44);
        assert_eq!(data_len, 4410 * 2);
    }
}
