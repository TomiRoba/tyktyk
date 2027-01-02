//! Settings, stored as a plain `key=value` file in %APPDATA%\TykTyk.

use std::{fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hotkey {
    /// RegisterHotKey modifier bits: 1 Alt, 2 Ctrl, 4 Shift, 8 Win.
    pub mods: u32,
    pub key: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub style: usize,
    pub color: u32,
    pub size: usize,
    pub mood: f32,
    pub flashes: bool,
    /// 0 knock, 1 pop, 2 the user's own file.
    pub sound: usize,
    pub volume: f32,
    pub muted: bool,
    pub toggle_key: Hotkey,
    pub present_key: Hotkey,
    pub auto_update: bool,
    /// Holding the right button and pressing the left one opens the drawing canvas.
    pub draw: bool,
    pub pen: u32,
    /// Thickness of the drawn line in pixels at 100% scale.
    pub thick: u32,
    /// Seconds without the mouse before the hand leaves the screen; 0 keeps it there.
    pub away: u32,
    /// How many more times the canvas explains its two buttons.
    pub hints: u8,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            style: 0,
            color: 0xFFFFFF,
            size: 2,
            mood: 0.5,
            flashes: true,
            sound: 0,
            volume: 0.6,
            muted: false,
            toggle_key: Hotkey { mods: 3, key: b'P' as u32 },
            present_key: Hotkey { mods: 3, key: b'T' as u32 },
            auto_update: true,
            draw: true,
            pen: 0xFF2B2B,
            thick: 6,
            away: 6,
            hints: 2,
        }
    }
}

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("TykTyk")
}

pub fn custom_sound_path() -> PathBuf {
    dir().join("custom-sound.wav")
}

/// Uninstall: removes our files only, and the folder if nothing else is in it.
pub fn remove() {
    for f in ["config.ini", "config.tmp", "custom-sound.wav"] {
        let _ = fs::remove_file(dir().join(f));
    }
    let _ = fs::remove_dir(dir());
}

impl Config {
    pub fn load() -> (Config, bool) {
        match fs::read_to_string(dir().join("config.ini")) {
            Ok(text) => (Config::parse(&text), false),
            Err(_) => (Config::default(), true),
        }
    }

    pub fn save(&self) {
        let _ = fs::create_dir_all(dir());
        let tmp = dir().join("config.tmp");
        if fs::write(&tmp, self.render()).is_ok() {
            let _ = fs::rename(tmp, dir().join("config.ini"));
        }
    }

    fn render(&self) -> String {
        format!(
            "style={}\ncolor={:06X}\nsize={}\nmood={}\nflashes={}\ntone={}\nvolume={}\nmuted={}\ntoggle_key={},{}\npresent_key={},{}\nauto_update={}\ndraw={}\npen={:06X}\nthick={}\naway={}\nhints={}\n",
            self.style, self.color, self.size, self.mood, self.flashes, self.sound, self.volume, self.muted,
            self.toggle_key.mods, self.toggle_key.key, self.present_key.mods, self.present_key.key, self.auto_update,
            self.draw, self.pen, self.thick, self.away, self.hints
        )
    }

    fn parse(text: &str) -> Config {
        fn set<T: std::str::FromStr>(slot: &mut T, v: &str) {
            if let Ok(x) = v.parse() {
                *slot = x;
            }
        }
        fn set_key(slot: &mut Hotkey, v: &str) {
            if let Some((m, k)) = v.split_once(',') {
                if let (Ok(mods), Ok(key)) = (m.parse(), k.parse()) {
                    *slot = Hotkey { mods, key };
                }
            }
        }
        let mut c = Config::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            match k.trim() {
                "style" => set(&mut c.style, v),
                "color" => c.color = u32::from_str_radix(v, 16).unwrap_or(c.color) & 0xFFFFFF,
                "size" => set(&mut c.size, v),
                "mood" => set(&mut c.mood, v),
                "flashes" => set(&mut c.flashes, v),
                // Before 0.2.2: knock, slap, pop, squeak, own file.
                "sound" => c.sound = match v { "2" => 1, "4" => 2, _ => 0 },
                "tone" => set(&mut c.sound, v),
                "volume" => set(&mut c.volume, v),
                "muted" => set(&mut c.muted, v),
                "toggle_key" => set_key(&mut c.toggle_key, v),
                "present_key" => set_key(&mut c.present_key, v),
                "auto_update" => set(&mut c.auto_update, v),
                "draw" => set(&mut c.draw, v),
                "pen" => c.pen = u32::from_str_radix(v, 16).unwrap_or(c.pen) & 0xFFFFFF,
                "thick" => set(&mut c.thick, v),
                "away" => set(&mut c.away, v),
                "hints" => set(&mut c.hints, v),
                _ => {}
            }
        }
        c.style = c.style.min(crate::art::STYLES - 1);
        c.size = c.size.min(crate::art::SIZES.len() - 1);
        c.thick = c.thick.clamp(*crate::canvas::THICK.start(), *crate::canvas::THICK.end());
        c.sound = c.sound.min(crate::sound::CUSTOM);
        c.mood = if c.mood.is_finite() { c.mood.clamp(0.0, 1.0) } else { 0.5 };
        c.volume = if c.volume.is_finite() { c.volume.clamp(0.0, 1.0) } else { 0.6 };
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_bad_values() {
        let c = Config { style: 3, color: 0x12AB34, mood: 0.25, muted: true, sound: 2, away: 0, thick: 17, hints: 0, ..Config::default() };
        assert_eq!(Config::parse(&c.render()), c);
        let bad = Config::parse("style=99\nsize=-1\nmood=NaN\nvolume=7\ntone=77\nthick=900\njunk");
        assert_eq!(bad.thick, 24);
        assert_eq!(bad.sound, crate::sound::CUSTOM);
        let old = |v| Config::parse(v).sound;
        assert_eq!([old("sound=0"), old("sound=1"), old("sound=2"), old("sound=3"), old("sound=4")], [0, 0, 1, 0, 2]);
        assert_eq!((bad.style, bad.size, bad.mood, bad.volume), (4, 2, 0.5, 1.0));
    }
}
