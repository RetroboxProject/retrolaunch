//! Network side of scraping: hashes the ROM, asks ScreenScraper and SteamGridDB,
//! downloads the media. Runs on a worker thread and reports through a channel.
//! The request building and parsing live in `retrolaunch_core::scrape`.

use md5::{Digest, Md5};
use retrolaunch_core::scrape::screenscraper::{self, DevLogin, RomQuery};
use retrolaunch_core::scrape::{steamgriddb, Locale, Media, MediaSource, Provider, ScrapeError, Scraped, ScraperConfig};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

/// Developer login of the build (`devid=..&devpassword=..`); without it ScreenScraper is unavailable.
const DEV_LOGIN: Option<&str> = option_env!("RETROLAUNCH_SCREENSCRAPER_DEV");
const SOFT_NAME: &str = match option_env!("RETROLAUNCH_SCREENSCRAPER_SOFTNAME") {
    Some(n) => n,
    None => "retrolaunch",
};

/// Whether at least one provider can be used with this build and configuration.
pub fn available(cfg: &ScraperConfig) -> bool {
    let grid = cfg.steamgriddb_key.as_deref().is_some_and(|k| !k.is_empty());
    match cfg.provider {
        Provider::Both => DEV_LOGIN.is_some() || grid,
        Provider::ScreenScraper => DEV_LOGIN.is_some(),
        Provider::SteamGridDb => grid,
    }
}

/// What to scrape.
pub struct Job {
    pub rom: PathBuf,
    /// Folder of the system (the one with `gamelist.xml`).
    pub system_dir: PathBuf,
    /// ScreenScraper platform ids of the system.
    pub system_ids: Vec<u32>,
    pub game_name: String,
    pub config: ScraperConfig,
    pub locale: Locale,
}

pub enum Event {
    Progress(String),
    Done(Result<Found, String>),
}

/// The result: gamelist elements to write and media saved on disk.
pub struct Found {
    pub providers: Vec<&'static str>,
    pub fields: Vec<(&'static str, String)>,
    /// Media file paths, relative to the system folder (`./images/x-image.png`), with the file.
    pub media: Vec<(Media, String, PathBuf)>,
}

/// Starts the job in the background.
pub fn spawn(job: Job) -> Receiver<Event> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = run(&job, &tx);
        let _ = tx.send(Event::Done(r));
    });
    rx
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(40))).http_status_as_error(false).build().into()
}

fn get_text(agent: &ureq::Agent, url: &str, bearer: Option<&str>) -> Result<String, ScrapeError> {
    let mut req = agent.get(url);
    if let Some(b) = bearer {
        req = req.header("Authorization", &format!("Bearer {b}"));
    }
    // The URL may carry the developer login: do not report it.
    let mut resp = req.call().map_err(|_| ScrapeError::Service("network error".into()))?;
    resp.body_mut().read_to_string().map_err(|_| ScrapeError::Service("unreadable answer".into()))
}

/// MD5 and CRC32 (upper-case hex) and size of a file; `None` for folders.
fn hashes(path: &Path) -> Option<(String, String, u64)> {
    let mut f = std::fs::File::open(path).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let (mut md5, mut crc, mut size) = (Md5::new(), 0xFFFF_FFFFu32, 0u64);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        md5.update(&buf[..n]);
        for b in &buf[..n] {
            crc ^= u32::from(*b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        size += n as u64;
    }
    let md5: String = md5.finalize().iter().map(|b| format!("{b:02X}")).collect();
    Some((md5, format!("{:08X}", !crc), size))
}

fn screenscraper_pass(agent: &ureq::Agent, job: &Job, tx: &Sender<Event>) -> Result<Scraped, ScrapeError> {
    let login = DEV_LOGIN.ok_or(ScrapeError::NotConfigured)?;
    let system_id = *job.system_ids.first().ok_or_else(|| ScrapeError::Service("this system is not supported by ScreenScraper".into()))?;
    let _ = tx.send(Event::Progress("Reading the ROM…".into()));
    let (md5, crc, size) = hashes(&job.rom).unwrap_or_default();
    let file_name = job.rom.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let q = RomQuery { file_name: &file_name, md5: &md5, crc: &crc, size, system_id };
    let user = job.config.screenscraper_user.as_deref().zip(job.config.screenscraper_password.as_deref());
    let url = screenscraper::request_url(DevLogin { login, softname: SOFT_NAME }, user, &q);
    let _ = tx.send(Event::Progress("Asking ScreenScraper…".into()));
    for attempt in 0..4 {
        let body = get_text(agent, &url, None)?;
        match screenscraper::parse(&body, &job.locale, &file_name, &job.config) {
            Err(ScrapeError::Busy) if attempt < 3 => std::thread::sleep(Duration::from_secs(4)),
            other => return other,
        }
    }
    Err(ScrapeError::Busy)
}

fn steamgriddb_pass(agent: &ureq::Agent, job: &Job, key: &str, title: &str, missing: &dyn Fn(Media) -> bool) -> Result<Scraped, ScrapeError> {
    let id = steamgriddb::parse_search(&get_text(agent, &steamgriddb::search_url(title), Some(key))?)?;
    let mut found = Vec::new();
    for (kind, media) in steamgriddb::kinds() {
        if !missing(media) || !job.config.wants(media) {
            continue;
        }
        if let Ok(src) = get_text(agent, &steamgriddb::art_url(kind, id), Some(key)).and_then(|b| steamgriddb::parse_art(&b)) {
            found.push((media, src));
        }
    }
    Ok(steamgriddb::result(found))
}

fn download(agent: &ureq::Agent, src: &MediaSource, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut resp = agent.get(&src.url).call().map_err(|_| "download failed".to_string())?;
    if !resp.status().is_success() {
        return Err(format!("download failed ({})", resp.status().as_u16()));
    }
    let tmp = to.with_extension("part");
    let mut out = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.body_mut().as_reader(), &mut out).map_err(|e| e.to_string())?;
    drop(out);
    std::fs::rename(&tmp, to).map_err(|e| e.to_string())
}

fn run(job: &Job, tx: &Sender<Event>) -> Result<Found, String> {
    let agent = agent();
    let mut all = Scraped::default();
    let mut providers = Vec::new();
    let mut last_error: Option<ScrapeError> = None;
    if DEV_LOGIN.is_some() && job.config.provider != Provider::SteamGridDb {
        match screenscraper_pass(&agent, job, tx) {
            Ok(s) => {
                providers.push(s.provider);
                all.fill_from(s);
            }
            Err(e) => last_error = Some(e),
        }
    }
    if let Some(key) = job.config.steamgriddb_key.as_deref().filter(|k| !k.is_empty() && job.config.provider != Provider::ScreenScraper) {
        let _ = tx.send(Event::Progress("Asking SteamGridDB…".into()));
        let title = all.fields.iter().find(|(k, _)| *k == "name").map_or(job.game_name.clone(), |(_, v)| v.clone());
        let have: Vec<Media> = all.media.iter().map(|(m, _)| *m).collect();
        match steamgriddb_pass(&agent, job, key, &title, &|m| !have.contains(&m)) {
            Ok(s) if !s.is_empty() => {
                providers.push(s.provider);
                all.fill_from(s);
            }
            Ok(_) => {}
            Err(e) => last_error = last_error.or(Some(e)),
        }
    }
    if all.is_empty() {
        return Err(last_error.map_or_else(|| ScrapeError::NotConfigured.to_string(), |e| e.to_string()));
    }
    let total = all.media.len().max(1);
    let mut media = Vec::new();
    for (i, (kind, src)) in all.media.iter().enumerate() {
        let _ = tx.send(Event::Progress(format!("Downloading media {}/{total}…", i + 1)));
        let to = kind.save_path(&job.system_dir, &job.rom, &src.ext);
        if job.config.overwrite_media || !to.exists() {
            if let Err(e) = download(&agent, src, &to) {
                eprintln!("scrape: {e}");
                continue;
            }
        }
        if let Ok(rel) = to.strip_prefix(&job.system_dir) {
            media.push((*kind, format!("./{}", rel.to_string_lossy()), to.clone()));
        }
    }
    Ok(Found { providers, fields: all.fields, media })
}
