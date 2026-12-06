//! The scraper menu, laid out like EmulationStation's `GuiScraperStart`: three tabs
//! (SCRAPE, OPTIONS, ACCOUNTS) of grouped rows, changed with the shared features
//! page, and a "scrape now" button. Pure state: settings changes come out as
//! [`Outcome::Set`] for the model to store in the configuration.

use crate::features::{Choice, Feature, Locations};
use crate::featuresview::FeaturesView;
use crate::game_settings::Scope;
use crate::scrape::{Provider, ScraperConfig};

/// Names of the tabs, in order.
pub const TABS: [&str; 3] = ["SCRAPE", "OPTIONS", "ACCOUNTS"];

/// The tabs that are not on screen: the shown tab's page lives in the model's features page,
/// so everything a features page does (value lists, text entry, submenus) works on it unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScraperMenu {
    pub tab: usize,
    tabs: Vec<Option<FeaturesView>>,
}

fn choice(name: &str, value: &str) -> Choice {
    Choice { name: name.into(), value: value.into() }
}

fn yes_no() -> Vec<Choice> {
    vec![choice("Yes", "true"), choice("No", "false")]
}

/// One row: a list of choices, or free text when `choices` is empty.
fn feature(key: &str, name: &str, group: &str, choices: Vec<Choice>, description: &str) -> Feature {
    Feature { key: key.into(), name: name.into(), description: description.into(), choices, preset: None, group: group.into(), submenu: None, order: None }
}

fn page(title: &str, features: Vec<Feature>, current: impl Fn(&str) -> Option<String>) -> FeaturesView {
    let mut view = FeaturesView::new(title, Scope::Global, features, &Locations::default(), current);
    for row in &mut view.rows {
        row.nullable = row.is_text();
        row.empty = "—";
    }
    view
}

fn flag(on: bool) -> Option<String> {
    Some(on.to_string())
}

impl ScraperMenu {
    /// Builds the pages from the settings: the menu, and the first tab's page to show.
    /// `systems` are the `(id, full name)` that can be scraped.
    pub fn open(cfg: &ScraperConfig, systems: &[(String, String)]) -> (Self, FeaturesView) {
        // SCRAPE: without the ScreenScraper login in the build, SteamGridDB is the only source.
        let providers = if cfg.screenscraper {
            vec![choice("ScreenScraper + SteamGridDB", "both"), choice("ScreenScraper", "screenscraper"), choice("SteamGridDB", "steamgriddb")]
        } else {
            vec![choice("SteamGridDB", "steamgriddb")]
        };
        let provider = match cfg.provider {
            _ if !cfg.screenscraper => "steamgriddb",
            Provider::Both => "both",
            Provider::ScreenScraper => "screenscraper",
            Provider::SteamGridDb => "steamgriddb",
        };
        let days = |d: u32| (if d == 0 { "NO".to_string() } else { format!("LAST {d} DAYS") }, d.to_string());
        let recent: Vec<Choice> = [0, 1, 7, 15, 31, 90, 365].into_iter().map(days).map(|(n, v)| Choice { name: if v == "1" { "LAST DAY".into() } else { n }, value: v }).collect();
        let mut scrape = vec![
            feature("provider", "SCRAPE FROM", "SOURCE", providers, "Where the data comes from"),
            feature("media_filter", "GAMES TO SCRAPE FOR", "FILTERS", vec![choice("ALL", "all"), choice("GAMES MISSING ANY MEDIA", "missing_any"), choice("GAMES MISSING ALL MEDIA", "missing_all")], "Which games are visited"),
            feature("recent_days", "IGNORE RECENTLY SCRAPED GAMES", "FILTERS", recent, "Skip games scraped lately"),
        ];
        for (id, name) in systems {
            let mut f = feature(&format!("sys:{id}"), name, "FILTERS", yes_no(), "Include this system in the scrape");
            f.submenu = Some("SYSTEMS INCLUDED".into());
            scrape.push(f);
        }
        let media_filter = match cfg.media_filter {
            crate::scrape::MediaFilter::All => "all",
            crate::scrape::MediaFilter::MissingAny => "missing_any",
            crate::scrape::MediaFilter::MissingAll => "missing_all",
        };
        let scrape_view = page("SCRAPER", scrape, |k| match k {
            "provider" => Some(provider.into()),
            "media_filter" => Some(media_filter.into()),
            "recent_days" => Some(cfg.recent_days.to_string()),
            _ => k.strip_prefix("sys:").and_then(|id| flag(cfg.includes(id))),
        });

        // OPTIONS
        let sources = |extra: Vec<Choice>| {
            let mut v = vec![choice("NONE", "")];
            v.extend(extra);
            v
        };
        let options = vec![
            feature("image_source", "IMAGE SOURCE", "SETTINGS", sources(vec![choice("SCREENSHOT", "ss"), choice("TITLE SCREENSHOT", "sstitle"), choice("BOX 2D", "box-2D"), choice("BOX 3D", "box-3D"), choice("FAN ART", "fanart")]), "Media saved as the game's image"),
            feature("thumb_source", "BOX SOURCE", "SETTINGS", sources(vec![choice("BOX 2D", "box-2D"), choice("BOX 3D", "box-3D")]), "Media saved as the game's thumbnail"),
            feature("logo_source", "LOGO SOURCE", "SETTINGS", sources(vec![choice("HD WHEEL", "wheel-hd"), choice("WHEEL", "wheel")]), "Media saved as the game's logo"),
            feature("region", "PREFERRED REGION", "SETTINGS", vec![choice("AUTO", ""), choice("EUROPE", "eu"), choice("USA", "us"), choice("JAPAN", "jp"), choice("WORLD", "wor")], "Region of names, dates and media"),
            feature("overwrite_names", "OVERWRITE NAMES", "SETTINGS", yes_no(), "Replace the names already set"),
            feature("overwrite_descriptions", "OVERWRITE DESCRIPTIONS", "SETTINGS", yes_no(), "Replace the descriptions already set"),
            feature("overwrite_media", "OVERWRITE MEDIAS", "SETTINGS", yes_no(), "Download media again when it exists"),
            feature("ratings", "COMMUNITY RATING", "SCRAPE FOR", yes_no(), "Get the community rating"),
            feature("videos", "VIDEO", "SCRAPE FOR", yes_no(), "Download videos"),
            feature("fanart", "FAN ART", "SCRAPE FOR", yes_no(), "Download fan art"),
            feature("box_back", "BOX BACKSIDE", "SCRAPE FOR", yes_no(), "Download the back of the box"),
            feature("maps", "MAP", "SCRAPE FOR", yes_no(), "Download maps"),
            feature("manuals", "MANUAL", "SCRAPE FOR", yes_no(), "Download manuals"),
        ];
        let options_view = page("SCRAPER", options, |k| match k {
            "image_source" => Some(cfg.image_source.clone()),
            "thumb_source" => Some(cfg.thumb_source.clone()),
            "logo_source" => Some(cfg.logo_source.clone()),
            "region" => Some(cfg.region.clone()),
            "overwrite_names" => flag(cfg.overwrite_names),
            "overwrite_descriptions" => flag(cfg.overwrite_descriptions),
            "overwrite_media" => flag(cfg.overwrite_media),
            "ratings" => flag(cfg.ratings),
            "videos" => flag(cfg.videos),
            "fanart" => flag(cfg.fanart),
            "box_back" => flag(cfg.box_back),
            "maps" => flag(cfg.maps),
            "manuals" => flag(cfg.manuals),
            _ => None,
        });

        // ACCOUNTS
        let mut accounts = Vec::new();
        if cfg.screenscraper {
            accounts.push(feature("screenscraper_user", "USERNAME", "SCREENSCRAPER", Vec::new(), "ScreenScraper account (optional)"));
            accounts.push(feature("screenscraper_password", "PASSWORD", "SCREENSCRAPER", Vec::new(), "ScreenScraper password"));
        }
        accounts.push(feature("steamgriddb_key", "API KEY", "STEAMGRIDDB", Vec::new(), "SteamGridDB API key"));
        let accounts_view = page("SCRAPER", accounts, |k| match k {
            "screenscraper_user" => cfg.screenscraper_user.clone(),
            "screenscraper_password" => cfg.screenscraper_password.clone(),
            "steamgriddb_key" => cfg.steamgriddb_key.clone(),
            _ => None,
        });
        (Self { tab: 0, tabs: vec![None, Some(options_view), Some(accounts_view)] }, scrape_view)
    }

    /// Number of tabs.
    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Shows tab `to`: `current` (the page on screen) is kept and the page of `to` comes back.
    pub fn switch(&mut self, current: FeaturesView, to: usize) -> FeaturesView {
        let to = to.min(self.tabs.len() - 1);
        if to == self.tab {
            return current;
        }
        self.tabs[self.tab] = Some(current);
        self.tab = to;
        self.tabs[to].take().expect("the other tabs hold their pages")
    }

    /// Tab after (`+1`) or before (`-1`) the shown one, wrapping.
    pub fn neighbour(&self, step: isize) -> usize {
        (self.tab as isize + step).rem_euclid(self.tabs.len() as isize) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> (ScraperMenu, FeaturesView) {
        ScraperMenu::open(&ScraperConfig { screenscraper: true, ..ScraperConfig::default() }, &[("snes".into(), "Super Nintendo".into()), ("nes".into(), "NES".into())])
    }

    #[test]
    fn tabs_swap_their_pages() {
        let (mut m, mut view) = menu();
        assert_eq!((m.tab, m.len()), (0, 3));
        assert!(view.rows.iter().any(|r| r.feature.key == "provider"));
        view = m.switch(view, 1);
        assert!(view.rows.iter().any(|r| r.feature.key == "image_source"));
        view = m.switch(view, 2);
        assert!(view.rows.iter().any(|r| r.feature.key == "steamgriddb_key"));
        assert_eq!(m.neighbour(1), 0, "wraps around");
        view = m.switch(view, 0);
        assert!(view.rows.iter().any(|r| r.feature.key == "provider"), "the first page is back as it was");
    }

    #[test]
    fn systems_are_a_submenu_of_switches() {
        let (_, v) = menu();
        assert!(v.rows.iter().any(|r| r.submenu.as_deref() == Some("SYSTEMS INCLUDED")));
        let sys = v.rows.iter().find(|r| r.feature.key == "sys:snes").expect("system row");
        assert_eq!(sys.switch(), Some(Some(true)));
    }
}
