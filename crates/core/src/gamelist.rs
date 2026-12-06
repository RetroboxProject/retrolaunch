//! Parser de `gamelist.xml` compatible con Batocera EmulationStation.
//! Los campos desconocidos se conservan en `extra` para no perder información.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameEntry {
    /// Ruta tal cual aparece en el XML (normalmente `./juego.zip`).
    pub path: String,
    pub name: Option<String>,
    pub desc: Option<String>,
    pub image: Option<String>,
    pub thumbnail: Option<String>,
    pub video: Option<String>,
    pub marquee: Option<String>,
    pub rating: Option<f32>,
    pub releasedate: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub genre: Option<String>,
    pub players: Option<String>,
    pub playcount: Option<u32>,
    pub lastplayed: Option<String>,
    pub favorite: bool,
    pub hidden: bool,
    pub emulator: Option<String>,
    pub core: Option<String>,
    pub extra: BTreeMap<String, String>,
}

impl GameEntry {
    /// Año extraído de `releasedate` (formato `YYYYMMDDTHHMMSS`).
    pub fn year(&self) -> Option<u16> {
        self.releasedate.as_deref()?.get(..4)?.parse().ok()
    }
}

fn truthy(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes")
}

pub fn parse_gamelist(xml: &str) -> Result<Vec<GameEntry>, roxmltree::Error> {
    let doc = roxmltree::Document::parse(xml)?;
    let mut out = Vec::new();
    for node in doc.root_element().children().filter(|n| n.has_tag_name("game")) {
        let mut g = GameEntry::default();
        for child in node.children().filter(|n| n.is_element()) {
            let tag = child.tag_name().name();
            let text = child.text().unwrap_or("").trim().to_string();
            match tag {
                "path" => g.path = text,
                "name" => g.name = Some(text),
                "desc" => g.desc = Some(text),
                "image" => g.image = Some(text),
                "thumbnail" => g.thumbnail = Some(text),
                "video" => g.video = Some(text),
                "marquee" => g.marquee = Some(text),
                "rating" => g.rating = text.parse().ok(),
                "releasedate" => g.releasedate = Some(text),
                "developer" => g.developer = Some(text),
                "publisher" => g.publisher = Some(text),
                "genre" => g.genre = Some(text),
                "players" => g.players = Some(text),
                "playcount" => g.playcount = text.parse().ok(),
                "lastplayed" => g.lastplayed = Some(text),
                "favorite" => g.favorite = truthy(&text),
                "hidden" => g.hidden = truthy(&text),
                "emulator" => g.emulator = Some(text),
                "core" => g.core = Some(text),
                _ => {
                    g.extra.insert(tag.to_string(), text);
                }
            }
        }
        if !g.path.is_empty() {
            out.push(g);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?>
<gameList>
  <provider><System>Nintendo</System></provider>
  <game id="1" source="x">
    <path>./Super Mario Bros.zip</path>
    <name>Super Mario Bros.</name>
    <rating>0.8</rating>
    <releasedate>19850913T000000</releasedate>
    <favorite>true</favorite>
    <emulator>libretro</emulator>
    <core>fceumm</core>
    <md5>abc</md5>
  </game>
  <game><path>./b.nes</path><hidden>true</hidden></game>
  <game><name>sin path</name></game>
</gameList>"#;

    #[test]
    fn parses_known_and_extra_fields() {
        let g = parse_gamelist(XML).unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].name.as_deref(), Some("Super Mario Bros."));
        assert_eq!(g[0].rating, Some(0.8));
        assert_eq!(g[0].year(), Some(1985));
        assert!(g[0].favorite);
        assert_eq!(g[0].core.as_deref(), Some("fceumm"));
        assert_eq!(g[0].extra.get("md5").map(String::as_str), Some("abc"));
        assert!(g[1].hidden);
    }

    #[test]
    fn rejects_malformed() {
        assert!(parse_gamelist("<gameList><game>").is_err());
    }
}
