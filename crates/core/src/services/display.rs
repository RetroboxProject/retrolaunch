//! Display model and `xrandr` / `wlr-randr` output parsers.

/// A video mode of an output.
#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// Refresh rate in Hz.
    pub refresh: f32,
    pub current: bool,
    pub preferred: bool,
}

impl Mode {
    /// `1920x1080@60.00`, the form the backends accept back.
    pub fn id(&self) -> String {
        format!("{}x{}@{:.2}", self.width, self.height, self.refresh)
    }
    /// Human label: `1920x1080 (60 Hz)`.
    pub fn label(&self) -> String {
        format!("{}x{} ({} Hz)", self.width, self.height, self.refresh.round() as u32)
    }
}

/// Parses `1920x1080@60.00` into `(w, h, hz)`.
pub fn parse_mode_id(id: &str) -> Option<(u32, u32, f32)> {
    let (res, hz) = id.split_once('@')?;
    let (w, h) = res.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?, hz.parse().ok()?))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub name: String,
    pub primary: bool,
    pub modes: Vec<Mode>,
}

impl Output {
    pub fn current(&self) -> Option<&Mode> {
        self.modes.iter().find(|m| m.current)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayState {
    pub outputs: Vec<Output>,
}

/// Parses `xrandr --query` (connected outputs only).
pub fn parse_xrandr(text: &str) -> Vec<Output> {
    let mut outs: Vec<Output> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if !line.starts_with(' ') {
            open = false;
            let mut it = line.split_whitespace();
            if let (Some(name), Some("connected")) = (it.next(), it.next()) {
                outs.push(Output { name: name.to_string(), primary: it.next() == Some("primary"), modes: vec![] });
                open = true;
            }
            continue;
        }
        if !open {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some((w, h)) = it.next().and_then(|r| r.split_once('x')) else { continue };
        let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.trim_end_matches('i').parse::<u32>()) else { continue };
        // Each remaining token is a rate, optionally marked `*` (current) and `+` (preferred).
        for tok in it {
            let digits: String = tok.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            let Ok(refresh) = digits.parse::<f32>() else { continue };
            let marks = &tok[digits.len()..];
            if let Some(o) = outs.last_mut() {
                o.modes.push(Mode { width: w, height: h, refresh, current: marks.contains('*'), preferred: marks.contains('+') });
            }
        }
    }
    outs
}

/// Parses `wlr-randr`.
pub fn parse_wlr_randr(text: &str) -> Vec<Output> {
    let mut outs: Vec<Output> = Vec::new();
    let mut in_modes = false;
    for line in text.lines() {
        if !line.starts_with(' ') && !line.trim().is_empty() {
            let name = line.split_whitespace().next().unwrap_or_default();
            outs.push(Output { name: name.to_string(), primary: false, modes: vec![] });
            in_modes = false;
            continue;
        }
        let t = line.trim();
        if t == "Modes:" {
            in_modes = true;
        } else if t.ends_with(':') || (t.contains(':') && !t.contains(" px,")) {
            in_modes = false;
        } else if in_modes {
            // `1920x1080 px, 60.000000 Hz (preferred, current)`
            let Some((res, rest)) = t.split_once(" px,") else { continue };
            let Some((w, h)) = res.split_once('x') else { continue };
            let Some((hz, flags)) = rest.trim().split_once(" Hz") else { continue };
            if let (Ok(w), Ok(h), Ok(refresh), Some(o)) = (w.parse(), h.parse(), hz.trim().parse::<f32>(), outs.last_mut()) {
                o.modes.push(Mode { width: w, height: h, refresh, current: flags.contains("current"), preferred: flags.contains("preferred") });
            }
        }
    }
    outs
}

/// Distinct resolutions of an output, largest first, each with its best refresh.
pub fn resolutions(o: &Output) -> Vec<Mode> {
    let mut v: Vec<Mode> = Vec::new();
    for m in &o.modes {
        match v.iter_mut().find(|x| x.width == m.width && x.height == m.height) {
            Some(x) => {
                if m.current || (!x.current && m.refresh > x.refresh) {
                    let (cur, pref) = (x.current || m.current, x.preferred || m.preferred);
                    *x = m.clone();
                    x.current = cur;
                    x.preferred = pref;
                }
            }
            None => v.push(m.clone()),
        }
    }
    v.sort_by(|a, b| (b.width * b.height).cmp(&(a.width * a.height)).then(b.width.cmp(&a.width)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const XRANDR: &str = "Screen 0: minimum 16 x 16, current 1440 x 900, maximum 32767 x 32767\nHDMI-A-1 connected primary 1440x900+0+0 (normal left inverted right x axis y axis) 480mm x 270mm\n   1440x900      59.75*+\n   1152x864      59.78  \n   1024x768      60.00 +  59.93  \nDP-1 disconnected (normal left inverted right x axis y axis)\nDP-2 connected 1920x1080+1440+0 (normal) 520mm x 290mm\n   1920x1080     60.00*+  50.00\n";

    #[test]
    fn xrandr_outputs_and_modes() {
        let o = parse_xrandr(XRANDR);
        assert_eq!(o.len(), 2);
        assert!(o[0].primary && !o[1].primary);
        assert_eq!(o[0].modes.len(), 4);
        let c = o[0].current().unwrap();
        assert_eq!((c.width, c.height), (1440, 900));
        assert!(c.preferred);
        assert_eq!(o[1].modes.len(), 2);
        assert_eq!(o[1].modes[1].refresh, 50.0);
    }

    #[test]
    fn wlr_randr_modes() {
        let t = "HDMI-A-1 \"Make Model (HDMI-A-1)\"\n  Make: X\n  Enabled: yes\n  Modes:\n    1920x1080 px, 60.000000 Hz (preferred, current)\n    1280x720 px, 60.000000 Hz\n  Position: 0,0\nDP-1 \"b\"\n  Modes:\n    800x600 px, 75.000000 Hz\n";
        let o = parse_wlr_randr(t);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].modes.len(), 2);
        assert!(o[0].modes[0].current && o[0].modes[0].preferred);
        assert_eq!(o[1].modes[0].refresh, 75.0);
    }

    #[test]
    fn mode_id_roundtrip() {
        let m = Mode { width: 1920, height: 1080, refresh: 59.94, current: false, preferred: false };
        assert_eq!(m.id(), "1920x1080@59.94");
        assert_eq!(parse_mode_id(&m.id()), Some((1920, 1080, 59.94)));
        assert_eq!(m.label(), "1920x1080 (60 Hz)");
        assert_eq!(parse_mode_id("bad"), None);
    }

    #[test]
    fn resolutions_merge_refresh_rates() {
        let o = parse_xrandr(XRANDR);
        let r = resolutions(&o[0]);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].width, r[0].height), (1440, 900));
        let xga = r.iter().find(|m| m.width == 1024).unwrap();
        assert_eq!(xga.refresh, 60.0);
    }
}
