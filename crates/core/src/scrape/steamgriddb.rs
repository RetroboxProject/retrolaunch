//! SteamGridDB (API v2): covers, logos and heroes.

use super::{Media, MediaSource, ScrapeError, Scraped};
use serde_json::Value;

pub const API: &str = "https://www.steamgriddb.com/api/v2";

/// Search URL for a game title.
pub fn search_url(title: &str) -> String {
    let enc: String = title
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("{API}/search/autocomplete/{enc}")
}

/// Artwork URL: `kind` is `grids`, `logos` or `heroes`.
pub fn art_url(kind: &str, id: u64) -> String {
    format!("{API}/{kind}/game/{id}")
}

fn check(v: &Value) -> Result<&Value, ScrapeError> {
    if v.get("success").and_then(Value::as_bool) == Some(false) {
        let msg = v.pointer("/errors/0").and_then(Value::as_str).unwrap_or("request failed");
        return Err(ScrapeError::Service(msg.to_string()));
    }
    v.get("data").ok_or(ScrapeError::NotFound)
}

/// Id of the first search result.
pub fn parse_search(body: &str) -> Result<u64, ScrapeError> {
    let v: Value = serde_json::from_str(body).map_err(|e| ScrapeError::Service(e.to_string()))?;
    check(&v)?.get(0).and_then(|g| g.get("id")).and_then(Value::as_u64).ok_or(ScrapeError::NotFound)
}

/// First image of an artwork answer.
pub fn parse_art(body: &str) -> Result<MediaSource, ScrapeError> {
    let v: Value = serde_json::from_str(body).map_err(|e| ScrapeError::Service(e.to_string()))?;
    let url = check(&v)?.get(0).and_then(|a| a.get("url")).and_then(Value::as_str).ok_or(ScrapeError::NotFound)?;
    let ext = url.rsplit('.').next().filter(|e| e.len() <= 4 && e.chars().all(|c| c.is_ascii_alphanumeric())).map_or(".png".to_string(), |e| format!(".{e}"));
    Ok(MediaSource { url: url.to_string(), ext })
}

/// Maps the kinds to gamelist media: grids → thumbnail, logos → marquee, heroes → fanart.
pub fn kinds() -> [(&'static str, Media); 3] {
    [("grids", Media::Thumbnail), ("logos", Media::Marquee), ("heroes", Media::FanArt)]
}

/// Builds the result from found artwork.
pub fn result(found: Vec<(Media, MediaSource)>) -> Scraped {
    Scraped { provider: "SteamGridDB", fields: Vec::new(), media: found }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_answers() {
        assert_eq!(parse_search(r#"{"success":true,"data":[{"id":42,"name":"x"}]}"#), Ok(42));
        assert_eq!(parse_search(r#"{"success":true,"data":[]}"#), Err(ScrapeError::NotFound));
        assert!(matches!(parse_search(r#"{"success":false,"errors":["Unauthorized"]}"#), Err(ScrapeError::Service(m)) if m == "Unauthorized"));
        let a = parse_art(r#"{"success":true,"data":[{"url":"https://cdn/x/a.jpg"}]}"#).unwrap();
        assert_eq!(a.ext, ".jpg");
        assert_eq!(search_url("Super Game"), "https://www.steamgriddb.com/api/v2/search/autocomplete/Super%20Game");
    }
}
