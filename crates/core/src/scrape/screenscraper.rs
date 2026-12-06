//! ScreenScraper (`jeuInfos.php`), following EmulationStation's `ScreenScraper.cpp`.

use super::{Locale, Media, MediaSource, ScrapeError, Scraped, ScraperConfig};

pub const API: &str = "https://api.screenscraper.fr/api2";

/// What identifies the ROM to the service.
#[derive(Debug, Clone)]
pub struct RomQuery<'a> {
    pub file_name: &'a str,
    pub md5: &'a str,
    pub crc: &'a str,
    pub size: u64,
    pub system_id: u32,
}

/// The compiled-in developer login (`devid=..&devpassword=..`) and the software name.
#[derive(Debug, Clone, Copy)]
pub struct DevLogin<'a> {
    pub login: &'a str,
    pub softname: &'a str,
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The request URL. The developer login is part of it: never log the result.
pub fn request_url(dev: DevLogin, user: Option<(&str, &str)>, q: &RomQuery) -> String {
    let mut url = format!("{API}/jeuInfos.php?{}&softname={}&output=xml", dev.login, encode(dev.softname));
    if let Some((u, p)) = user.filter(|(u, _)| !u.is_empty()) {
        url.push_str(&format!("&ssid={}&sspassword={}", encode(u), encode(p)));
    }
    url.push_str(&format!(
        "&romnom={}&romtype=rom&md5={}&crc={}&romtaille={}&systemeid={}",
        encode(q.file_name),
        q.md5,
        q.crc,
        q.size,
        q.system_id
    ));
    url
}

/// Detects the service's textual errors before parsing.
pub fn classify_error(body: &str) -> Option<ScrapeError> {
    let head = body.trim_start();
    if head.to_lowercase().contains("maximum threads per minute reached") {
        return Some(ScrapeError::Busy);
    }
    if head.starts_with("Erreur : Rom/Iso/Dossier non trouvée") || head.starts_with("Erreur : Jeu non trouvé") || head.contains("non trouv") && !head.starts_with("<?xml") {
        return Some(ScrapeError::NotFound);
    }
    if head.starts_with("<html") || head.starts_with("<!DOCTYPE") {
        return Some(ScrapeError::Service("the service answered with a web page".into()));
    }
    if !head.starts_with('<') {
        return Some(ScrapeError::Service(head.chars().take(120).collect()));
    }
    None
}

fn fix_url(url: &str) -> String {
    url.replace(' ', "%20").replace("#screenscraperserveur#", "https://www.screenscraper.fr/")
}

/// Text with the first region/language of `prefs` that has an entry.
fn pick<'a>(nodes: &[roxmltree::Node<'a, 'a>], attr: &str, prefs: &[String]) -> Option<String> {
    for p in prefs {
        if let Some(n) = nodes.iter().find(|n| n.attribute(attr).unwrap_or("") == p) {
            return n.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        }
    }
    None
}

fn children<'a>(n: roxmltree::Node<'a, 'a>, name: &str) -> Vec<roxmltree::Node<'a, 'a>> {
    n.children().filter(|c| c.has_tag_name(name)).collect()
}

fn region_prefs(loc: &Locale, rom_region: Option<&str>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for r in [rom_region.unwrap_or(""), loc.region.as_str(), "wor", "us", "eu", "jp", "ss", "cus", ""] {
        if !v.iter().any(|x| x == r) {
            v.push(r.to_string());
        }
    }
    v
}

/// Release date as `YYYYMMDDT000000`; a bare year becomes January 1st.
fn release_date(s: &str) -> Option<String> {
    let p: Vec<&str> = s.trim().split('-').collect();
    let y: u32 = p.first()?.parse().ok()?;
    let m: u32 = p.get(1).and_then(|m| m.parse().ok()).unwrap_or(1);
    let d: u32 = p.get(2).and_then(|d| d.parse().ok()).unwrap_or(1);
    (y > 0).then(|| format!("{y:04}{m:02}{d:02}T000000"))
}

/// The medias of one gamelist element: the first type of `types` that exists, by region.
fn find_media(medias: &[roxmltree::Node], types: &[&str], prefs: &[String]) -> Option<MediaSource> {
    for t in types {
        let of_type: Vec<_> = medias.iter().filter(|m| m.attribute("type") == Some(t)).copied().collect();
        if of_type.is_empty() {
            continue;
        }
        let chosen = prefs.iter().find_map(|r| of_type.iter().find(|m| m.attribute("region").unwrap_or("") == r)).or_else(|| of_type.first())?;
        let url = chosen.text()?.trim();
        if url.is_empty() {
            continue;
        }
        let ext = chosen.attribute("format").map(|f| format!(".{f}")).unwrap_or_else(|| ".png".into());
        return Some(MediaSource { url: fix_url(url), ext });
    }
    None
}

/// Parses a `jeuInfos` answer.
pub fn parse(body: &str, loc: &Locale, rom_file: &str, cfg: &ScraperConfig) -> Result<Scraped, ScrapeError> {
    if let Some(e) = classify_error(body) {
        return Err(e);
    }
    let doc = roxmltree::Document::parse(body).map_err(|e| ScrapeError::Service(e.to_string()))?;
    let jeu = doc.descendants().find(|n| n.has_tag_name("jeu")).ok_or(ScrapeError::NotFound)?;
    let rr = super::rom_region(rom_file);
    let prefs = region_prefs(loc, rr);
    let langs: Vec<String> = [loc.language.as_str(), "en", "fr", ""].iter().map(|s| s.to_string()).collect();
    let mut out = Scraped { provider: "ScreenScraper", ..Scraped::default() };

    if let Some(noms) = jeu.children().find(|c| c.has_tag_name("noms")) {
        if let Some(n) = pick(&children(noms, "nom"), "region", &prefs) {
            out.fields.push(("name", n));
        }
    }
    if let Some(s) = pick(&children(jeu, "synopsis").into_iter().chain(jeu.children().find(|c| c.has_tag_name("synopsis")).into_iter().flat_map(|s| children(s, "synopsis"))).collect::<Vec<_>>(), "langue", &langs) {
        out.fields.push(("desc", s));
    }
    if let Some(d) = jeu.children().find(|c| c.has_tag_name("dates")) {
        if let Some(date) = pick(&children(d, "date"), "region", &prefs).and_then(|s| release_date(&s)) {
            out.fields.push(("releasedate", date));
        }
    }
    let text_of = |tag: &str| jeu.children().find(|c| c.has_tag_name(tag)).and_then(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    if let Some(v) = text_of("developpeur") {
        out.fields.push(("developer", v));
    }
    if let Some(v) = text_of("editeur") {
        out.fields.push(("publisher", v));
    }
    if let Some(v) = text_of("joueurs") {
        out.fields.push(("players", v));
    }
    if let Some(note) = text_of("note").filter(|_| cfg.ratings).and_then(|n| n.parse::<f32>().ok()) {
        out.fields.push(("rating", format!("{:.2}", (note / 20.0).clamp(0.0, 1.0))));
    }
    if let Some(genres) = jeu.children().find(|c| c.has_tag_name("genres")) {
        let list = children(genres, "genre");
        if let Some(g) = pick(&list, "langue", &langs) {
            out.fields.push(("genre", g));
        }
    }

    let medias: Vec<_> = jeu.children().find(|c| c.has_tag_name("medias")).map(|m| children(m, "media")).unwrap_or_default();
    for kind in [Media::Image, Media::Thumbnail, Media::Marquee, Media::Video, Media::Manual, Media::Map, Media::FanArt, Media::BoxBack] {
        if cfg.wants(kind) {
            if let Some(src) = find_media(&medias, &cfg.media_types(kind), &prefs) {
                out.media.push((kind, src));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r##"<?xml version="1.0"?><Data><jeu id="1">
<noms><nom region="us">Zelda US</nom><nom region="eu">Zelda EU</nom></noms>
<synopsis><synopsis langue="en">English text</synopsis><synopsis langue="es">Texto</synopsis></synopsis>
<dates><date region="eu">1992-04-13</date><date region="us">1992</date></dates>
<developpeur>Nintendo</developpeur><editeur>Nintendo</editeur><joueurs>1-2</joueurs><note>16</note>
<genres><genre langue="en">Action</genre></genres>
<medias>
<media type="ss" region="us" format="png">#screenscraperserveur#a b.png</media>
<media type="box-2D" region="eu" format="jpg">https://x/box.jpg</media>
<media type="video" region="wor" format="mp4">https://x/v.mp4</media>
</medias></jeu></Data>"##;

    fn loc() -> Locale {
        Locale { language: "es".into(), region: "eu".into() }
    }

    #[test]
    fn parses_fields_and_media() {
        let s = parse(BODY, &loc(), "Zelda.zip", &ScraperConfig::default()).unwrap();
        let f = |k: &str| s.fields.iter().find(|(key, _)| *key == k).map(|(_, v)| v.clone());
        assert_eq!(f("name").as_deref(), Some("Zelda EU"));
        assert_eq!(f("desc").as_deref(), Some("Texto"));
        assert_eq!(f("releasedate").as_deref(), Some("19920413T000000"));
        assert_eq!(f("rating").as_deref(), Some("0.80"));
        assert_eq!(f("genre").as_deref(), Some("Action"));
        let img = s.media.iter().find(|(m, _)| *m == Media::Image).unwrap();
        assert_eq!(img.1.url, "https://www.screenscraper.fr/a%20b.png");
        assert!(s.media.iter().any(|(m, _)| *m == Media::Thumbnail));
        assert!(s.media.iter().any(|(m, _)| *m == Media::Video));
    }

    #[test]
    fn media_toggles_apply() {
        let s = parse(BODY, &loc(), "Zelda.zip", &ScraperConfig { videos: false, ..ScraperConfig::default() }).unwrap();
        assert!(!s.media.iter().any(|(m, _)| *m == Media::Video));
    }

    #[test]
    fn errors_are_classified() {
        assert_eq!(classify_error("API closed: maximum threads per minute reached"), Some(ScrapeError::Busy));
        assert!(matches!(classify_error("<html><body>x"), Some(ScrapeError::Service(_))));
        assert_eq!(classify_error("Erreur : Rom/Iso/Dossier non trouvée !"), Some(ScrapeError::NotFound));
        assert_eq!(classify_error("<?xml version=\"1.0\"?><Data/>"), None);
    }

    #[test]
    fn url_has_login_and_rom() {
        let q = RomQuery { file_name: "a b.zip", md5: "AA", crc: "BB", size: 3, system_id: 4 };
        let u = request_url(DevLogin { login: "devid=x&devpassword=y", softname: "retro launch" }, Some(("me", "pw")), &q);
        assert!(u.contains("devid=x&devpassword=y&softname=retro%20launch&output=xml&ssid=me&sspassword=pw&romnom=a%20b.zip"));
        assert!(u.ends_with("&systemeid=4"));
    }

    #[test]
    fn year_only_dates() {
        assert_eq!(release_date("1992").as_deref(), Some("19920101T000000"));
        assert_eq!(release_date("x"), None);
    }
}
