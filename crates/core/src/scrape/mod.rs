//! Scraping a game's metadata and media, following EmulationStation's scrapers.
//! Only two providers: ScreenScraper (needs the developer login compiled in, as in
//! EmulationStation) and SteamGridDB (artwork, with the user's API key).
//!
//! This module is pure: it builds the requests, reads the answers and decides
//! where the media go. The app does the networking.

pub mod platforms;
pub mod screenscraper;
pub mod steamgriddb;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Which providers a scrape asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    /// ScreenScraper first, SteamGridDB for what it lacks.
    #[default]
    Both,
    ScreenScraper,
    SteamGridDb,
}

/// "Games to scrape for" of EmulationStation's scraper page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaFilter {
    All,
    #[default]
    MissingAny,
    MissingAll,
}

/// What the user sets for scraping (`[scraper]` of `config.toml`), the options of
/// EmulationStation's scraper page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScraperConfig {
    /// ScreenScraper account (optional: more requests per day with one).
    pub screenscraper_user: Option<String>,
    pub screenscraper_password: Option<String>,
    /// SteamGridDB API key, to get covers, logos and heroes from there.
    pub steamgriddb_key: Option<String>,
    pub provider: Provider,
    pub media_filter: MediaFilter,
    /// Skip games scraped in the last N days (0: none).
    pub recent_days: u32,
    /// Systems left out of a bulk scrape.
    pub systems_off: Vec<String>,
    /// ScreenScraper media types for `image`, `thumbnail` and `marquee` (empty: none).
    pub image_source: String,
    pub thumb_source: String,
    pub logo_source: String,
    /// Preferred ScreenScraper region (empty: from the language).
    pub region: String,
    pub overwrite_names: bool,
    pub overwrite_descriptions: bool,
    /// Replace media files that are already there.
    pub overwrite_media: bool,
    pub ratings: bool,
    pub videos: bool,
    pub manuals: bool,
    pub maps: bool,
    pub fanart: bool,
    pub box_back: bool,
    /// Whether this build carries the ScreenScraper developer login (set at start-up, not stored).
    #[serde(skip)]
    pub screenscraper: bool,
}

impl Default for ScraperConfig {
    fn default() -> Self {
        Self {
            screenscraper_user: None,
            screenscraper_password: None,
            steamgriddb_key: None,
            provider: Provider::Both,
            media_filter: MediaFilter::MissingAny,
            recent_days: 0,
            systems_off: Vec::new(),
            image_source: "ss".into(),
            thumb_source: "box-2D".into(),
            logo_source: "wheel".into(),
            region: String::new(),
            overwrite_names: true,
            overwrite_descriptions: true,
            overwrite_media: true,
            ratings: true,
            videos: true,
            manuals: false,
            maps: false,
            fanart: false,
            box_back: false,
            screenscraper: false,
        }
    }
}

impl ScraperConfig {
    /// Does a scrape ask ScreenScraper? Only builds with its login can, whatever the setting says.
    pub fn uses_screenscraper(&self) -> bool {
        self.screenscraper && self.provider != Provider::SteamGridDb
    }

    /// Does a scrape ask SteamGridDB (it needs the user's key)?
    pub fn uses_steamgriddb(&self) -> bool {
        self.steamgriddb_key.as_deref().is_some_and(|k| !k.is_empty()) && (self.provider != Provider::ScreenScraper || !self.screenscraper)
    }

    /// Does the configuration want `media`?
    pub fn wants(&self, media: Media) -> bool {
        match media {
            Media::Image => !self.image_source.is_empty(),
            Media::Thumbnail => !self.thumb_source.is_empty(),
            Media::Marquee => !self.logo_source.is_empty(),
            Media::Video => self.videos,
            Media::Manual => self.manuals,
            Media::Map => self.maps,
            Media::FanArt => self.fanart,
            Media::BoxBack => self.box_back,
            Media::TitleShot => false,
        }
    }

    /// ScreenScraper media types to try for `media`, best first.
    pub fn media_types(&self, media: Media) -> Vec<&str> {
        let pair = |first: &'static str, second: &'static str| vec![first, second];
        match media {
            Media::Image => match self.image_source.as_str() {
                "ss" => pair("ss", "sstitle"),
                "" => Vec::new(),
                other => vec![other],
            },
            Media::Thumbnail => match self.thumb_source.as_str() {
                "box-2D" => pair("box-2D", "box-3D"),
                "box-3D" => pair("box-3D", "box-2D"),
                "" => Vec::new(),
                other => vec![other],
            },
            Media::Marquee => match self.logo_source.as_str() {
                "wheel-hd" => pair("wheel-hd", "wheel"),
                "wheel" => pair("wheel", "wheel-hd"),
                "" => Vec::new(),
                other => vec![other],
            },
            Media::Video => pair("video-normalized", "video"),
            Media::Manual => vec!["manuel"],
            Media::Map => vec!["maps"],
            Media::FanArt => vec!["fanart"],
            Media::BoxBack => vec!["box-2D-back"],
            Media::TitleShot => vec!["sstitle"],
        }
    }

    /// Whether `system` takes part in a bulk scrape.
    pub fn includes(&self, system: &str) -> bool {
        !self.systems_off.iter().any(|s| s == system)
    }

    /// Changes one setting by the key the scraper page uses; `false` for an unknown key.
    pub fn set(&mut self, key: &str, value: Option<&str>) -> bool {
        let text = || value.unwrap_or_default().to_string();
        let opt = || value.filter(|v| !v.is_empty()).map(str::to_string);
        let flag = || value == Some("true");
        match key {
            "provider" => {
                self.provider = match value {
                    Some("screenscraper") => Provider::ScreenScraper,
                    Some("steamgriddb") => Provider::SteamGridDb,
                    _ => Provider::Both,
                }
            }
            "media_filter" => {
                self.media_filter = match value {
                    Some("all") => MediaFilter::All,
                    Some("missing_all") => MediaFilter::MissingAll,
                    _ => MediaFilter::MissingAny,
                }
            }
            "recent_days" => self.recent_days = value.and_then(|v| v.parse().ok()).unwrap_or(0),
            "image_source" => self.image_source = text(),
            "thumb_source" => self.thumb_source = text(),
            "logo_source" => self.logo_source = text(),
            "region" => self.region = text(),
            "overwrite_names" => self.overwrite_names = flag(),
            "overwrite_descriptions" => self.overwrite_descriptions = flag(),
            "overwrite_media" => self.overwrite_media = flag(),
            "ratings" => self.ratings = flag(),
            "videos" => self.videos = flag(),
            "manuals" => self.manuals = flag(),
            "maps" => self.maps = flag(),
            "fanart" => self.fanart = flag(),
            "box_back" => self.box_back = flag(),
            "screenscraper_user" => self.screenscraper_user = opt(),
            "screenscraper_password" => self.screenscraper_password = opt(),
            "steamgriddb_key" => self.steamgriddb_key = opt(),
            k => {
                let Some(id) = k.strip_prefix("sys:") else { return false };
                self.systems_off.retain(|s| s != id);
                if !flag() {
                    self.systems_off.push(id.to_string());
                }
            }
        }
        true
    }
}

/// The kinds of media, named as the gamelist's elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Media {
    Image,
    Thumbnail,
    Marquee,
    Video,
    Manual,
    Map,
    FanArt,
    BoxBack,
    TitleShot,
}

impl Media {
    /// Element of `gamelist.xml`.
    pub fn tag(self) -> &'static str {
        match self {
            Media::Image => "image",
            Media::Thumbnail => "thumbnail",
            Media::Marquee => "marquee",
            Media::Video => "video",
            Media::Manual => "manual",
            Media::Map => "map",
            Media::FanArt => "fanart",
            Media::BoxBack => "boxback",
            Media::TitleShot => "titleshot",
        }
    }

    /// Folder (in the system's folder) and file suffix, as EmulationStation's `getSaveAsPath`.
    fn folder_and_suffix(self) -> (&'static str, &'static str) {
        match self {
            Media::Image => ("images", "image"),
            Media::Thumbnail => ("images", "thumb"),
            Media::Marquee => ("images", "marquee"),
            Media::Video => ("videos", "video"),
            Media::Manual => ("manuals", "manual"),
            Media::Map => ("images", "map"),
            Media::FanArt => ("images", "fanart"),
            Media::BoxBack => ("images", "boxback"),
            Media::TitleShot => ("images", "titleshot"),
        }
    }

    /// Where a download of `rom` goes: `<system dir>/<folder>/<rom stem>-<suffix><ext>`.
    pub fn save_path(self, system_dir: &Path, rom: &Path, ext: &str) -> PathBuf {
        let (folder, suffix) = self.folder_and_suffix();
        let stem = rom.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = if ext.is_empty() || ext.starts_with('.') { ext.to_string() } else { format!(".{ext}") };
        system_dir.join(folder).join(format!("{stem}-{suffix}{ext}"))
    }
}

/// A file to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSource {
    pub url: String,
    /// With the dot (`.png`).
    pub ext: String,
}

/// What a provider found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scraped {
    pub provider: &'static str,
    /// Gamelist elements and their values (`name`, `desc`, `releasedate`, `rating`…).
    pub fields: Vec<(&'static str, String)>,
    pub media: Vec<(Media, MediaSource)>,
}

impl Scraped {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.media.is_empty()
    }

    /// Adds what `other` has that this does not.
    pub fn fill_from(&mut self, other: Scraped) {
        for (k, v) in other.fields {
            if !self.fields.iter().any(|(key, _)| *key == k) {
                self.fields.push((k, v));
            }
        }
        for (m, s) in other.media {
            if !self.media.iter().any(|(kind, _)| *kind == m) {
                self.media.push((m, s));
            }
        }
    }
}

/// Why a provider gave nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScrapeError {
    #[error("game not found")]
    NotFound,
    /// Too many requests: try again in a moment.
    #[error("the service is busy")]
    Busy,
    #[error("{0}")]
    Service(String),
    #[error("scraping is not available in this build")]
    NotConfigured,
}

/// Language and region used to pick names, texts and media.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locale {
    /// `en`, `es`…
    pub language: String,
    /// ScreenScraper region code: `eu`, `us`, `jp`, `wor`…
    pub region: String,
}

impl Locale {
    /// From a `LANG`-style value (`es_ES.UTF-8`), applying EmulationStation's region fix.
    pub fn from_env(lang: &str) -> Locale {
        let base = lang.split(['.', '@']).next().unwrap_or_default().to_lowercase();
        let (language, territory) = base.split_once('_').map_or((base.as_str(), ""), |(l, t)| (l, t));
        let language = if language.is_empty() || language == "c" || language == "posix" { "en" } else { language };
        let europe = ["fr", "es", "ca", "el", "hu", "it", "sv", "uk", "gr", "no", "sw", "nl", "de", "pl"];
        let region = match (language, territory) {
            ("es", "mx") => "mx",
            ("pt", "br") => "br",
            (l, _) if europe.contains(&l) => "eu",
            (_, "us") | ("en", "") => "us",
            (_, "jp") | ("ja", _) => "jp",
            _ => "wor",
        };
        Locale { language: language.to_string(), region: region.to_string() }
    }
}

/// Region the file name declares (`Game (Europe).zip` → `eu`), as No-Intro/TOSEC names do.
pub fn rom_region(file_name: &str) -> Option<&'static str> {
    let lower = file_name.to_lowercase();
    [("(europe", "eu"), ("(usa", "us"), ("(japan", "jp"), ("(world", "wor"), ("(spain", "eu"), ("(france", "eu"), ("(germany", "eu"), ("(italy", "eu"), ("(brazil", "br"), ("(korea", "kr")]
        .iter()
        .find(|(tag, _)| lower.contains(tag))
        .map(|(_, r)| *r)
}

/// ScreenScraper platform ids of a system: from its platform names when it has them, else from its id.
pub fn system_ids(system: &crate::scanner::System) -> Vec<u32> {
    match system.def.as_ref().map(|d| d.platform.as_slice()).filter(|p| !p.is_empty()) {
        Some(platforms) => platforms::screenscraper_ids(platforms),
        None => platforms::screenscraper_ids(std::slice::from_ref(&system.id)),
    }
}

/// Gamelist element that records when a game was scraped (`YYYYMMDDTHHMMSS`).
pub const SCRAPE_DATE: &str = "scrapedate";

/// Is `game` one a bulk scrape with `cfg` should visit? `today` is days since 1970-01-01.
pub fn selected(game: &crate::scanner::Game, cfg: &ScraperConfig, today: i64) -> bool {
    let media = [(Media::Image, game.image.is_some()), (Media::Thumbnail, game.thumbnail.is_some()), (Media::Marquee, game.marquee.is_some())];
    let wanted: Vec<bool> = media.iter().filter(|(m, _)| cfg.wants(*m)).map(|(_, has)| *has).collect();
    let pass = match cfg.media_filter {
        MediaFilter::All => true,
        MediaFilter::MissingAny => wanted.iter().any(|has| !has),
        MediaFilter::MissingAll => wanted.iter().all(|has| !has),
    };
    if !pass {
        return false;
    }
    if cfg.recent_days == 0 {
        return true;
    }
    let last = game.meta.as_ref().and_then(|m| m.extra.get(SCRAPE_DATE)).and_then(|d| {
        let (y, m, d) = (d.get(..4)?.parse().ok()?, d.get(4..6)?.parse().ok()?, d.get(6..8)?.parse().ok()?);
        Some(crate::calendar::to_days(crate::calendar::Date { year: y, month: m, day: d }))
    });
    last.is_none_or(|l| l <= today - i64::from(cfg.recent_days))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_paths_follow_emulationstation() {
        let p = Media::Thumbnail.save_path(Path::new("/roms/snes"), Path::new("/roms/snes/Super Game.sfc"), ".png");
        assert_eq!(p, Path::new("/roms/snes/images/Super Game-thumb.png"));
        assert_eq!(Media::Video.save_path(Path::new("/r/n"), Path::new("/r/n/a.zip"), "mp4"), Path::new("/r/n/videos/a-video.mp4"));
        assert_eq!(Media::Manual.tag(), "manual");
    }

    #[test]
    fn locale_and_rom_region() {
        assert_eq!(Locale::from_env("es_ES.UTF-8"), Locale { language: "es".into(), region: "eu".into() });
        assert_eq!(Locale::from_env("en_US.UTF-8").region, "us");
        assert_eq!(Locale::from_env("C").language, "en");
        assert_eq!(rom_region("Zelda (Europe) (En,Fr).zip"), Some("eu"));
        assert_eq!(rom_region("Zelda.zip"), None);
    }

    #[test]
    fn bulk_selection_follows_the_filters() {
        let mut game = crate::scanner::Game { name: "A".into(), path: "/r/a.zip".into(), image: None, thumbnail: None, marquee: None, favorite: false, meta: None, origin: None };
        let mut cfg = ScraperConfig::default();
        assert!(selected(&game, &cfg, 20_000), "missing media");
        game.image = Some("i.png".into());
        game.thumbnail = Some("t.png".into());
        game.marquee = Some("m.png".into());
        assert!(!selected(&game, &cfg, 20_000), "nothing missing");
        cfg.media_filter = MediaFilter::All;
        assert!(selected(&game, &cfg, 20_000));
        cfg.recent_days = 7;
        let meta = crate::gamelist::GameEntry { extra: [(SCRAPE_DATE.to_string(), "19700101T000000".to_string())].into(), ..Default::default() };
        game.meta = Some(meta);
        assert!(selected(&game, &cfg, 20_000), "scraped long ago");
        assert!(!selected(&game, &cfg, 3), "scraped within the week");
    }

    #[test]
    fn settings_by_key() {
        let mut c = ScraperConfig::default();
        assert!(c.set("videos", Some("false")) && !c.videos);
        assert!(c.set("provider", Some("steamgriddb")) && c.provider == Provider::SteamGridDb);
        assert!(c.set("sys:snes", Some("false")) && !c.includes("snes"));
        assert!(c.set("sys:snes", Some("true")) && c.includes("snes"));
        assert!(!c.set("nope", None));
        assert_eq!(c.media_types(Media::Image), ["ss", "sstitle"]);
    }

    #[test]
    fn fill_from_keeps_what_is_there() {
        let mut a = Scraped { provider: "a", fields: vec![("name", "A".into())], media: vec![] };
        let src = MediaSource { url: "u".into(), ext: ".png".into() };
        a.fill_from(Scraped { provider: "b", fields: vec![("name", "B".into()), ("desc", "D".into())], media: vec![(Media::Image, src)] });
        assert_eq!(a.fields, vec![("name", "A".to_string()), ("desc", "D".to_string())]);
        assert_eq!(a.media.len(), 1);
    }
}
