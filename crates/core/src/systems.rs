//! System table using Batocera's naming convention
//! (folder name in `roms/` = short system identifier).
//! Initial subset; it can be extended/overridden from configuration files
//! or from the Retrobox YAML files.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HardwareType {
    Console,
    Handheld,
    Computer,
    Arcade,
}

impl HardwareType {
    pub fn label(self) -> &'static str {
        match self {
            HardwareType::Console => "Console",
            HardwareType::Handheld => "Handheld",
            HardwareType::Computer => "Computer",
            HardwareType::Arcade => "Arcade",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SystemDef {
    pub name: &'static str,
    pub fullname: &'static str,
    pub manufacturer: &'static str,
    pub release_year: u16,
    pub hw: HardwareType,
    /// Valid ROM extensions, lowercase and without dot. `zip` and `7z`
    /// are always accepted (see `scanner`).
    pub extensions: &'static [&'static str],
}

use HardwareType::*;

macro_rules! sys {
    ($n:expr, $f:expr, $m:expr, $y:expr, $h:expr, [$($e:expr),*]) => {
        SystemDef { name: $n, fullname: $f, manufacturer: $m, release_year: $y, hw: $h,
                    extensions: &[$($e),*] }
    };
}

pub static SYSTEMS: &[SystemDef] = &[
    sys!("atari2600", "Atari 2600", "Atari", 1977, Console, ["a26", "bin"]),
    sys!("atari7800", "Atari 7800", "Atari", 1986, Console, ["a78", "bin"]),
    sys!("lynx", "Atari Lynx", "Atari", 1989, Handheld, ["lnx"]),
    sys!("atarist", "Atari ST", "Atari", 1985, Computer, ["st", "stx", "msa", "dim"]),
    sys!("nes", "Nintendo Entertainment System", "Nintendo", 1983, Console, ["nes", "unf", "unif"]),
    sys!("fds", "Famicom Disk System", "Nintendo", 1986, Console, ["fds", "nes"]),
    sys!("snes", "Super Nintendo", "Nintendo", 1990, Console, ["smc", "sfc", "fig", "swc"]),
    sys!("n64", "Nintendo 64", "Nintendo", 1996, Console, ["n64", "v64", "z64"]),
    sys!("gamecube", "GameCube", "Nintendo", 2001, Console, ["iso", "gcm", "gcz", "rvz", "ciso"]),
    sys!("wii", "Wii", "Nintendo", 2006, Console, ["iso", "wbfs", "rvz", "wad"]),
    sys!("gb", "Game Boy", "Nintendo", 1989, Handheld, ["gb"]),
    sys!("gbc", "Game Boy Color", "Nintendo", 1998, Handheld, ["gbc"]),
    sys!("gba", "Game Boy Advance", "Nintendo", 2001, Handheld, ["gba"]),
    sys!("nds", "Nintendo DS", "Nintendo", 2004, Handheld, ["nds", "dsi"]),
    sys!("virtualboy", "Virtual Boy", "Nintendo", 1995, Console, ["vb"]),
    sys!("mastersystem", "Master System", "Sega", 1985, Console, ["sms"]),
    sys!("megadrive", "Mega Drive / Genesis", "Sega", 1988, Console, ["md", "gen", "smd", "bin"]),
    sys!("megacd", "Mega-CD / Sega CD", "Sega", 1991, Console, ["cue", "chd", "iso"]),
    sys!("sega32x", "Sega 32X", "Sega", 1994, Console, ["32x"]),
    sys!("saturn", "Saturn", "Sega", 1994, Console, ["cue", "chd", "iso"]),
    sys!("dreamcast", "Dreamcast", "Sega", 1998, Console, ["cdi", "gdi", "chd", "cue"]),
    sys!("gamegear", "Game Gear", "Sega", 1990, Handheld, ["gg"]),
    sys!("sg1000", "SG-1000", "Sega", 1983, Console, ["sg"]),
    sys!("psx", "PlayStation", "Sony", 1994, Console, ["cue", "chd", "iso", "pbp", "m3u", "img"]),
    sys!("ps2", "PlayStation 2", "Sony", 2000, Console, ["iso", "chd", "cso", "bin"]),
    sys!("psp", "PlayStation Portable", "Sony", 2004, Handheld, ["iso", "cso", "pbp"]),
    sys!("pcengine", "PC Engine / TurboGrafx-16", "NEC", 1987, Console, ["pce", "sgx"]),
    sys!("pcenginecd", "PC Engine CD", "NEC", 1988, Console, ["cue", "chd"]),
    sys!("neogeo", "Neo-Geo", "SNK", 1990, Arcade, []),
    sys!("ngp", "Neo-Geo Pocket", "SNK", 1998, Handheld, ["ngp"]),
    sys!("ngpc", "Neo-Geo Pocket Color", "SNK", 1999, Handheld, ["ngc"]),
    sys!("wswan", "WonderSwan", "Bandai", 1999, Handheld, ["ws"]),
    sys!("wswanc", "WonderSwan Color", "Bandai", 2000, Handheld, ["wsc"]),
    sys!("3do", "3DO", "Panasonic", 1993, Console, ["iso", "chd", "cue"]),
    sys!("colecovision", "ColecoVision", "Coleco", 1982, Console, ["col", "bin"]),
    sys!("intellivision", "Intellivision", "Mattel", 1979, Console, ["int", "bin"]),
    sys!("vectrex", "Vectrex", "GCE", 1982, Console, ["vec", "bin"]),
    sys!("c64", "Commodore 64", "Commodore", 1982, Computer, ["d64", "t64", "prg", "crt", "tap"]),
    sys!("amiga500", "Amiga 500", "Commodore", 1987, Computer, ["adf", "ipf", "lha", "hdf"]),
    sys!("zxspectrum", "ZX Spectrum", "Sinclair", 1982, Computer, ["tzx", "tap", "z80", "sna"]),
    sys!("amstradcpc", "Amstrad CPC", "Amstrad", 1984, Computer, ["dsk", "cdt"]),
    sys!("msx1", "MSX", "Microsoft", 1983, Computer, ["rom", "mx1", "dsk"]),
    sys!("msx2", "MSX2", "Microsoft", 1986, Computer, ["rom", "mx2", "dsk"]),
    sys!("dos", "DOS", "Microsoft", 1981, Computer, ["exe", "com", "bat", "dosz"]),
    sys!("atari5200", "Atari 5200", "Atari", 1982, Console, ["a52", "bin"]),
    sys!("atari800", "Atari 800", "Atari", 1979, Computer, ["atr", "xex", "cas", "bin"]),
    sys!("jaguar", "Atari Jaguar", "Atari", 1993, Console, ["j64", "jag", "rom"]),
    sys!("jaguarcd", "Atari Jaguar CD", "Atari", 1995, Console, ["cue", "chd"]),
    sys!("supergrafx", "PC Engine SuperGrafx", "NEC", 1989, Console, ["pce", "sgx"]),
    sys!("pcfx", "PC-FX", "NEC", 1994, Console, ["cue", "chd"]),
    sys!("neogeocd", "Neo-Geo CD", "SNK", 1994, Console, ["cue", "chd"]),
    sys!("sc3000", "SC-3000", "Sega", 1983, Computer, ["sc"]),
    sys!("naomi", "Naomi", "Sega", 1998, Arcade, ["lst", "bin", "dat"]),
    sys!("naomi2", "Naomi 2", "Sega", 2001, Arcade, ["lst", "bin", "dat"]),
    sys!("atomiswave", "Atomiswave", "Sammy", 2003, Arcade, ["lst", "bin", "dat"]),
    sys!("model2", "Sega Model 2", "Sega", 1993, Arcade, []),
    sys!("model3", "Sega Model 3", "Sega", 1996, Arcade, []),
    sys!("3ds", "Nintendo 3DS", "Nintendo", 2011, Handheld, ["3ds", "cia", "cci", "cxi", "3dsx"]),
    sys!("wiiu", "Wii U", "Nintendo", 2012, Console, ["wua", "wud", "wux", "rpx"]),
    sys!("switch", "Nintendo Switch", "Nintendo", 2017, Console, ["nsp", "xci"]),
    sys!("satellaview", "Satellaview", "Nintendo", 1995, Console, ["bs", "smc", "sfc"]),
    sys!("sufami", "Sufami Turbo", "Nintendo", 1996, Console, ["st", "smc", "sfc"]),
    sys!("sgb", "Super Game Boy", "Nintendo", 1994, Handheld, ["gb", "gbc"]),
    sys!("pokemini", "Pokémon Mini", "Nintendo", 2001, Handheld, ["min"]),
    sys!("gameandwatch", "Game & Watch", "Nintendo", 1980, Handheld, ["mgw"]),
    sys!("ps3", "PlayStation 3", "Sony", 2006, Console, ["pkg", "iso"]),
    sys!("ps4", "PlayStation 4", "Sony", 2013, Console, ["pkg"]),
    sys!("psvita", "PlayStation Vita", "Sony", 2011, Handheld, ["vpk", "zip"]),
    sys!("cdi", "Philips CD-i", "Philips", 1991, Console, ["cue", "chd", "iso"]),
    sys!("odyssey2", "Odyssey 2 / Videopac", "Magnavox", 1978, Console, ["bin"]),
    sys!("channelf", "Channel F", "Fairchild", 1976, Console, ["bin", "chf"]),
    sys!("astrocade", "Astrocade", "Bally", 1977, Console, ["bin"]),
    sys!("advision", "Adventure Vision", "Entex", 1982, Console, ["bin"]),
    sys!("gamate", "Gamate", "Bit Corporation", 1990, Handheld, ["bin"]),
    sys!("gamecom", "Game.com", "Tiger", 1997, Handheld, ["tgc", "bin"]),
    sys!("gmaster", "Game Master", "Hartung", 1990, Handheld, ["bin"]),
    sys!("megaduck", "Mega Duck", "Creatronic", 1993, Handheld, ["bin"]),
    sys!("supervision", "Supervision", "Watara", 1992, Handheld, ["sv", "bin"]),
    sys!("gp32", "GP32", "Gamepark", 2001, Handheld, ["smc", "fxe"]),
    sys!("vsmile", "V.Smile", "VTech", 2004, Console, ["bin"]),
    sys!("apple2", "Apple II", "Apple", 1977, Computer, ["dsk", "do", "po", "nib", "woz"]),
    sys!("apple2gs", "Apple IIGS", "Apple", 1986, Computer, ["2mg", "dsk", "po"]),
    sys!("macintosh", "Macintosh", "Apple", 1984, Computer, ["dsk", "img", "hfv"]),
    sys!("c128", "Commodore 128", "Commodore", 1985, Computer, ["d64", "d71", "d81", "prg", "crt"]),
    sys!("c20", "Commodore VIC-20", "Commodore", 1980, Computer, ["d64", "prg", "crt", "tap"]),
    sys!("cplus4", "Commodore Plus/4", "Commodore", 1984, Computer, ["d64", "prg", "tap"]),
    sys!("pet", "Commodore PET", "Commodore", 1977, Computer, ["d64", "prg", "tap"]),
    sys!("amiga1200", "Amiga 1200", "Commodore", 1992, Computer, ["adf", "ipf", "lha", "hdf"]),
    sys!("amigacd32", "Amiga CD32", "Commodore", 1993, Console, ["cue", "chd", "iso"]),
    sys!("x68000", "Sharp X68000", "Sharp", 1987, Computer, ["dim", "hdf", "xdf", "m3u"]),
    sys!("x1", "Sharp X1", "Sharp", 1982, Computer, ["dx1", "2d", "tap"]),
    sys!("pc88", "NEC PC-8801", "NEC", 1981, Computer, ["d88", "m3u"]),
    sys!("pc98", "NEC PC-9801", "NEC", 1982, Computer, ["d98", "fdi", "hdi", "m3u"]),
    sys!("fmtowns", "FM Towns", "Fujitsu", 1989, Computer, ["cue", "chd", "iso"]),
    sys!("msx2+", "MSX2+", "Microsoft", 1988, Computer, ["rom", "dsk"]),
    sys!("msxturbor", "MSX Turbo R", "Microsoft", 1990, Computer, ["rom", "dsk"]),
    sys!("coco", "TRS-80 Color Computer", "Tandy", 1980, Computer, ["cas", "dsk", "ccc"]),
    sys!("trs80", "TRS-80", "Tandy", 1977, Computer, ["cas", "dsk"]),
    sys!("zx81", "ZX81", "Sinclair", 1981, Computer, ["p", "tzx", "tap"]),
    sys!("bbcmicro", "BBC Micro", "Acorn", 1981, Computer, ["ssd", "dsd", "uef"]),
    sys!("electron", "Acorn Electron", "Acorn", 1983, Computer, ["ssd", "dsd", "uef"]),
    sys!("archimedes", "Acorn Archimedes", "Acorn", 1987, Computer, ["adf"]),
    sys!("atom", "Acorn Atom", "Acorn", 1979, Computer, ["atm", "tap", "uef"]),
    sys!("dragon64", "Dragon 64", "Dragon Data", 1982, Computer, ["cas", "dsk", "vdk"]),
    sys!("oricatmos", "Oric Atmos", "Tangerine", 1984, Computer, ["dsk", "tap"]),
    sys!("thomson", "Thomson MO/TO", "Thomson", 1982, Computer, ["fd", "k7", "rom"]),
    sys!("ti99", "TI-99/4A", "Texas Instruments", 1981, Computer, ["rpk", "bin"]),
    sys!("samcoupe", "SAM Coupé", "MGT", 1989, Computer, ["dsk", "mgt", "sad"]),
    sys!("gx4000", "Amstrad GX4000", "Amstrad", 1990, Console, ["cpr"]),
    sys!("fbalpha", "FinalBurn Alpha", "Arcade", 2004, Arcade, []),
    sys!("mame2003", "MAME 2003", "Arcade", 2003, Arcade, []),
    sys!("mame2010", "MAME 2010", "Arcade", 2010, Arcade, []),
    sys!("lcdgames", "LCD Games", "Varios", 1980, Handheld, []),
    sys!("pico8", "PICO-8", "Lexaloffle", 2015, Computer, ["p8", "png"]),
    sys!("tic80", "TIC-80", "Nesbox", 2017, Computer, ["tic"]),
    sys!("lowresnx", "LowRes NX", "Timo Kloss", 2017, Computer, ["nx"]),
    sys!("uzebox", "Uzebox", "Uze", 2008, Console, ["uze"]),
    sys!("arduboy", "Arduboy", "Arduboy", 2015, Handheld, ["hex", "arduboy"]),
    sys!("steam", "Steam", "Valve", 2003, Computer, []),
    sys!("lutris", "Lutris", "Linux", 2010, Computer, []),
    sys!("ports", "Ports", "Varios", 1993, Computer, ["sh"]),
    sys!("quake", "Quake", "id Software", 1996, Computer, ["pak"]),
    sys!("doom3", "Doom 3", "id Software", 2004, Computer, ["d3"]),
    sys!("mame", "MAME", "Arcade", 1997, Arcade, []),
    sys!("fbneo", "FinalBurn Neo", "Arcade", 2012, Arcade, []),
    sys!("scummvm", "ScummVM", "LucasArts", 1987, Computer, ["scummvm", "svm"]),
];

/// A core selectable inside an emulator (e.g. libretro / snes9x).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreInfo {
    pub name: String,
    pub default: bool,
}

/// An emulator available for a system, with its cores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorInfo {
    pub name: String,
    pub default: bool,
    pub cores: Vec<CoreInfo>,
}

/// Owned system description. Comes from the builtin table or Retrobox YAML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemInfo {
    pub name: String,
    pub fullname: String,
    pub manufacturer: String,
    pub release_year: u16,
    pub hw: HardwareType,
    /// Lowercase extensions without dot.
    pub extensions: Vec<String>,
    pub emulators: Vec<EmulatorInfo>,
    /// Group the system belongs to (Retrobox YAML `group`).
    pub group: Option<String>,
    /// Folder given by the Retrobox YAML `path` (placeholders unexpanded).
    pub path: Option<String>,
    /// Platform names of the system (Retrobox YAML `platform`), as the scrapers know them.
    pub platform: Vec<String>,
}

impl SystemInfo {
    /// The system's ROMs folder as the launcher's catalog gives it (`~/` expanded).
    pub fn folder(&self) -> Option<std::path::PathBuf> {
        let raw = self.path.as_deref()?;
        match (raw.strip_prefix("~/"), std::env::var_os("HOME")) {
            (Some(rest), Some(home)) => Some(std::path::PathBuf::from(home).join(rest)),
            _ => Some(std::path::PathBuf::from(raw)),
        }
    }

    /// Default emulator/core: the one flagged `default`, else the first.
    pub fn default_choice(&self) -> Option<(&str, &str)> {
        let emu = self.emulators.iter().find(|e| e.default).or_else(|| self.emulators.first())?;
        let core = emu.cores.iter().find(|c| c.default).or_else(|| emu.cores.first())?;
        Some((emu.name.as_str(), core.name.as_str()))
    }
}

impl From<&SystemDef> for SystemInfo {
    fn from(d: &SystemDef) -> Self {
        Self {
            name: d.name.into(),
            fullname: d.fullname.into(),
            manufacturer: d.manufacturer.into(),
            release_year: d.release_year,
            hw: d.hw,
            extensions: d.extensions.iter().map(|e| (*e).into()).collect(),
            emulators: Vec::new(),
            group: None,
            path: None,
            platform: Vec::new(),
        }
    }
}

/// Lookup table of known systems keyed by ROM folder name.
#[derive(Debug, Clone, Default)]
pub struct SystemCatalog {
    map: std::collections::HashMap<String, std::sync::Arc<SystemInfo>>,
}

impl SystemCatalog {
    /// Catalog from the builtin static table only.
    pub fn builtin() -> Self {
        let mut c = Self::default();
        for d in SYSTEMS {
            c.insert(SystemInfo::from(d));
        }
        c
    }

    /// Catalog from an INI file (one section per system, named after its ROM folder):
    /// `fullname`, `manufacturer`, `release`, `type` (console, handheld, computer, arcade),
    /// `extensions` (separated by spaces or commas), `group`, `platform` and `path`.
    pub fn from_ini(map: &crate::ini::IniMap) -> Self {
        let mut c = Self::default();
        for name in map.sections() {
            let get = |key: &str| map.get(name, key).map(str::trim).filter(|v| !v.is_empty());
            let words = |key: &str| -> Vec<String> {
                get(key).map(|v| v.split([',', ' ']).map(|w| w.trim().trim_start_matches('.').to_lowercase()).filter(|w| !w.is_empty()).collect()).unwrap_or_default()
            };
            let hw = match get("type").map(str::to_lowercase).as_deref() {
                Some("handheld") => HardwareType::Handheld,
                Some("computer") => HardwareType::Computer,
                Some("arcade") => HardwareType::Arcade,
                _ => HardwareType::Console,
            };
            c.insert(SystemInfo {
                name: name.to_string(),
                fullname: get("fullname").unwrap_or(name).to_string(),
                manufacturer: get("manufacturer").unwrap_or_default().to_string(),
                release_year: get("release").and_then(|v| v.parse().ok()).unwrap_or(0),
                hw,
                extensions: words("extensions"),
                emulators: Vec::new(),
                group: get("group").map(str::to_string),
                path: get("path").map(str::to_string),
                platform: get("platform").map(|v| v.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()).unwrap_or_default(),
            });
        }
        c
    }

    /// The catalog as INI text, the format [`SystemCatalog::from_ini`] reads; with `base`, each
    /// system gets `path = <base>/<name>`.
    pub fn to_ini(&self, base: Option<&std::path::Path>) -> String {
        let mut infos: Vec<_> = self.systems().collect();
        infos.sort_by(|a, b| a.name.cmp(&b.name));
        let mut out = String::from("; Systems of the launcher: one section per ROMs folder name.\n; `path` is the folder of the system's ROMs (`~/` is the home folder): only the systems listed\n; here, whose folder exists, are shown. Drop-ins go in catalog.ini.d/*.ini.\n");
        for i in infos {
            let kind = match i.hw {
                HardwareType::Console => "console",
                HardwareType::Handheld => "handheld",
                HardwareType::Computer => "computer",
                HardwareType::Arcade => "arcade",
            };
            out.push_str(&format!("\n[{}]\nfullname = {}\nmanufacturer = {}\nrelease = {}\ntype = {}\nextensions = {}\n", i.name, i.fullname, i.manufacturer, i.release_year, kind, i.extensions.join(" ")));
            if let Some(base) = base {
                out.push_str(&format!("path = {}\n", base.join(&i.name).display()));
            }
        }
        out
    }

    /// The launcher's own catalog: `path` (and its `.d/*.ini` drop-ins). The first time, when
    /// there is none, the file is written from the builtin table (the ROMs of each system under
    /// `roms_base`, when it is known) so it can be edited; what the files say is then the whole catalog.
    pub fn load_or_seed(path: &std::path::Path, roms_base: Option<&std::path::Path>) -> Self {
        if !path.exists() && crate::layers::dropins(path, "ini").is_empty() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(path, Self::builtin().to_ini(roms_base)) {
                eprintln!("could not write {}: {e}", path.display());
                return Self::builtin();
            }
        }
        Self::from_ini(&crate::ini::IniMap::load_layered(path))
    }

    pub fn insert(&mut self, info: SystemInfo) {
        self.map.insert(info.name.clone(), std::sync::Arc::new(info));
    }

    pub fn get(&self, name: &str) -> Option<std::sync::Arc<SystemInfo>> {
        self.map.get(name).cloned()
    }

    /// Every system of the catalog.
    pub fn systems(&self) -> impl Iterator<Item = &std::sync::Arc<SystemInfo>> {
        self.map.values()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

    #[test]
    fn the_catalog_round_trips_through_its_ini_file() {
        let builtin = SystemCatalog::builtin();
        let back = SystemCatalog::from_ini(&crate::ini::IniMap::from_text(&builtin.to_ini(Some(std::path::Path::new("/roms")))));
        assert_eq!(back.len(), builtin.len());
        let snes = back.get("snes").expect("snes");
        assert_eq!(snes.fullname, "Super Nintendo");
        assert_eq!(snes.hw, HardwareType::Console);
        assert!(snes.extensions.iter().any(|e| e == "sfc"));
        assert_eq!(snes.folder(), Some(std::path::PathBuf::from("/roms/snes")));
    }

    #[test]
    fn only_what_the_file_declares_exists() {
        let c = SystemCatalog::from_ini(&crate::ini::IniMap::from_text("[mine]\nfullname = My box\ntype = handheld\nextensions = .AB, cd\n"));
        assert_eq!(c.len(), 1);
        let m = c.get("mine").expect("mine");
        assert_eq!((m.fullname.as_str(), m.hw), ("My box", HardwareType::Handheld));
        assert_eq!(m.extensions, ["ab", "cd"]);
        assert!(c.get("snes").is_none());
    }
}

pub fn lookup(name: &str) -> Option<&'static SystemDef> {
    SYSTEMS.iter().find(|s| s.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique() {
        let mut names: Vec<_> = SYSTEMS.iter().map(|s| s.name).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(n, names.len());
    }

    #[test]
    fn lookup_batocera_names() {
        assert_eq!(lookup("megadrive").unwrap().manufacturer, "Sega");
        assert!(lookup("inexistente").is_none());
    }
}
