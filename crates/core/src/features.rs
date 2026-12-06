//! Emulator *features* (shader set, bezel, integer scaling, controller types…)
//! as Retrobox describes them in its `emulator_options/*.yaml` files, which is
//! also what its EmulationStation offers in the per-system and per-game menus.
//!
//! One YAML file describes an emulator (`emulator_name`), one of its cores
//! (`emulator_name` + `core_name`) or the features every emulator can share
//! (`emulator_name: _global_config`). A shared feature is *defined* once in the
//! global file and *referenced* by name (`sharedFeatures`) from the emulators,
//! cores and systems that offer it. This module reads those files and answers
//! "which features does this system / emulator / core offer".

use serde_yaml_ng::{Mapping, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const GLOBAL: &str = "_global_config";
const GENERAL: &str = "GENERAL";

/// One selectable value of a feature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    pub value: String,
}

/// How a feature without a fixed list of choices is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preset {
    /// One of the installed shader sets (`auto`, `none`, a set name).
    ShaderSet,
    /// One of the installed decoration (bezel) sets.
    Bezel,
    /// Free text.
    Input,
    /// Path of an image.
    Image,
    /// `auto` / `on` / `off`.
    SwitchAuto,
    /// `on` / `off`.
    SwitchOn,
    Other(String),
}

impl Preset {
    fn parse(s: &str) -> Self {
        match s {
            "shaderset" => Preset::ShaderSet,
            "bezel" => Preset::Bezel,
            "input" => Preset::Input,
            "image" => Preset::Image,
            "switchauto" => Preset::SwitchAuto,
            "switchon" => Preset::SwitchOn,
            other => Preset::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature {
    /// Settings key (`shaderset`, `integerscale`…): the YAML's `value`.
    pub key: String,
    pub name: String,
    pub description: String,
    pub choices: Vec<Choice>,
    pub preset: Option<Preset>,
    /// Menu group (`GENERAL`, `CONTROLS`…).
    pub group: String,
    pub submenu: Option<String>,
    pub order: Option<i32>,
}

impl Feature {
    /// `GROUP › SUBMENU` heading the feature sits under.
    pub fn section(&self) -> String {
        match &self.submenu {
            Some(s) => format!("{} › {s}", self.group),
            None => self.group.clone(),
        }
    }
}

/// A pointer to a shared feature, with the placement this emulator gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Reference {
    value: String,
    group: Option<String>,
    submenu: Option<String>,
    order: Option<i32>,
}

/// What one scope (emulator, core, or a system of either) adds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Block {
    /// Capability flags (`cheevos`, `netplay`…).
    flags: Vec<String>,
    shared: Vec<Reference>,
    own: Vec<Feature>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Scope {
    block: Block,
    systems: BTreeMap<String, Block>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Emulator {
    scope: Scope,
    cores: BTreeMap<String, Scope>,
}

/// All features known to the launcher.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeatureCatalog {
    shared: BTreeMap<String, Feature>,
    /// Offered by every emulator.
    every: Vec<Reference>,
    /// Offered in the global (all systems) menu.
    global: Vec<Reference>,
    emulators: BTreeMap<String, Emulator>,
}

fn text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn names(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Sequence(s)) => s.iter().filter_map(|x| text(Some(x))).collect(),
        Some(Value::String(s)) => s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
        _ => Vec::new(),
    }
}

fn int(v: Option<&Value>) -> Option<i32> {
    text(v)?.parse().ok()
}

fn references(v: Option<&Value>) -> Vec<Reference> {
    let Some(Value::Sequence(seq)) = v else { return Vec::new() };
    seq.iter()
        .filter_map(|e| match e {
            Value::Mapping(m) => Some(Reference {
                value: text(m.get("value"))?,
                group: text(m.get("group")),
                submenu: text(m.get("submenu")),
                order: int(m.get("order")),
            }),
            other => text(Some(other)).map(|value| Reference { value, ..Reference::default() }),
        })
        .collect()
}

fn feature(item: &Mapping, group: &str, submenu: Option<&str>) -> Option<Feature> {
    let key = text(item.get("value"))?;
    let choices = match item.get("choices") {
        Some(Value::Sequence(seq)) => seq
            .iter()
            .filter_map(|c| {
                let c = c.as_mapping()?;
                let value = text(c.get("value"))?;
                Some(Choice { name: text(c.get("name")).unwrap_or_else(|| value.clone()), value })
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(Feature {
        name: text(item.get("name")).unwrap_or_else(|| key.clone()),
        key,
        description: text(item.get("description")).unwrap_or_default(),
        choices,
        preset: text(item.get("preset")).map(|p| Preset::parse(&p)),
        group: group.to_string(),
        submenu: submenu.map(str::to_string),
        order: int(item.get("order")),
    })
}

/// The `groups:` section: submenu items first, then the group's plain items.
fn groups(v: Option<&Value>) -> Vec<Feature> {
    let Some(Value::Mapping(groups)) = v else { return Vec::new() };
    let mut out = Vec::new();
    for (gname, body) in groups {
        let (Some(gname), Some(body)) = (gname.as_str(), body.as_mapping()) else { continue };
        if let Some(Value::Mapping(subs)) = body.get("submenus") {
            for (sname, items) in subs {
                let (Some(sname), Value::Sequence(items)) = (sname.as_str(), items) else { continue };
                let sub = (sname != "NONE").then_some(sname);
                out.extend(items.iter().filter_map(|i| feature(i.as_mapping()?, gname, sub)));
            }
        }
        if let Some(Value::Sequence(items)) = body.get("items") {
            out.extend(items.iter().filter_map(|i| feature(i.as_mapping()?, gname, None)));
        }
    }
    out
}

fn block(m: &Mapping) -> Block {
    Block { flags: names(m.get("features")), shared: references(m.get("sharedFeatures")), own: groups(m.get("groups")) }
}

fn scope(m: &Mapping) -> Scope {
    let mut s = Scope { block: block(m), systems: BTreeMap::new() };
    if let Some(Value::Sequence(list)) = m.get("systems") {
        for sys in list.iter().filter_map(Value::as_mapping) {
            if let Some(name) = text(sys.get("name")) {
                s.systems.insert(name, block(sys));
            }
        }
    }
    s
}

fn append(into: &mut Block, from: Block) {
    into.flags.extend(from.flags);
    into.shared.extend(from.shared);
    into.own.extend(from.own);
}

impl FeatureCatalog {
    /// Reads one YAML file. Several files may be read into one catalog.
    pub fn add_yaml(&mut self, yaml: &str) -> Result<(), serde_yaml_ng::Error> {
        let root: Value = serde_yaml_ng::from_str(yaml)?;
        let Some(m) = root.as_mapping() else { return Ok(()) };
        let Some(name) = text(m.get("emulator_name")) else { return Ok(()) };
        if name == GLOBAL {
            for f in groups(m.get("groups")) {
                self.shared.insert(f.key.clone(), f);
            }
            self.every = references(m.get("everyEmulator"));
            self.global = references(m.get("sharedFeatures"));
            return Ok(());
        }
        let emu = self.emulators.entry(name).or_default();
        match text(m.get("core_name")) {
            Some(core) => {
                let incoming = scope(m);
                let slot = emu.cores.entry(core).or_default();
                append(&mut slot.block, incoming.block);
                slot.systems.extend(incoming.systems);
            }
            None => {
                let incoming = scope(m);
                append(&mut emu.scope.block, incoming.block);
                emu.scope.systems.extend(incoming.systems);
                // `core_features: {flag: [core, …]}` gives flags to cores without a file of their own.
                if let Some(Value::Mapping(cf)) = m.get("core_features") {
                    for (flag, cores) in cf {
                        let Some(flag) = flag.as_str() else { continue };
                        for core in names(Some(cores)) {
                            emu.cores.entry(core).or_default().block.flags.push(flag.to_string());
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Reads every `*.yaml` of each layer directory in order: a later layer's file
    /// replaces the one with the same name, extra files add features.
    pub fn load(layers: &[PathBuf]) -> Self {
        let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
        for dir in layers {
            let Ok(rd) = std::fs::read_dir(dir) else { continue };
            for p in rd.flatten().map(|e| e.path()) {
                if p.extension().is_some_and(|e| e == "yaml") {
                    if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
                        files.insert(n.to_string(), p);
                    }
                }
            }
        }
        let mut cat = Self::default();
        // The global file first, so shared definitions exist whatever the file order.
        let mut ordered: Vec<&PathBuf> = files.values().collect();
        ordered.sort_by_key(|p| p.file_stem().is_none_or(|s| s != GLOBAL));
        for p in ordered {
            match std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|t| cat.add_yaml(&t).map_err(|e| e.to_string())) {
                Ok(()) => {}
                Err(e) => eprintln!("invalid features file {}: {e}", p.display()),
            }
        }
        cat
    }

    pub fn is_empty(&self) -> bool {
        self.emulators.is_empty() && self.shared.is_empty()
    }

    fn pick(&self, r: &Reference) -> Option<Feature> {
        let mut f = self.shared.get(&r.value)?.clone();
        if let Some(g) = &r.group {
            f.group = g.clone();
        }
        if r.submenu.is_some() {
            f.submenu = r.submenu.clone();
        }
        if r.order.is_some() {
            f.order = r.order;
        }
        Some(f)
    }

    /// The scopes that apply to a game, general to specific.
    fn blocks<'a>(&'a self, emulator: &str, core: &str, system: &str) -> Vec<&'a Block> {
        let mut v = Vec::new();
        if let Some(e) = self.emulators.get(emulator) {
            v.push(&e.scope.block);
            v.extend(e.scope.systems.get(system));
            if let Some(c) = e.cores.get(core) {
                v.push(&c.block);
                v.extend(c.systems.get(system));
            }
        }
        v
    }

    /// Features offered for `system` played with `emulator` (and `core`, `""` for none).
    /// Shared ones the emulator lists or that every emulator offers, then its own.
    pub fn features_for(&self, emulator: &str, core: &str, system: &str) -> Vec<Feature> {
        let blocks = self.blocks(emulator, core, system);
        let mut out: Vec<Feature> = Vec::new();
        let listed: Vec<&str> = blocks.iter().flat_map(|b| b.shared.iter()).map(|r| r.value.as_str()).collect();
        let every = self.every.iter().filter(|r| !listed.contains(&r.value.as_str()));
        let shared = blocks.iter().flat_map(|b| b.shared.iter()).chain(every);
        for f in shared.filter_map(|r| self.pick(r)).chain(blocks.iter().flat_map(|b| b.own.iter().cloned())) {
            // A later definition of the same key (a more specific scope) replaces the earlier.
            out.retain(|x| x.key != f.key);
            out.push(f);
        }
        sort_features(&mut out);
        out
    }

    /// Features of the global (all systems) menu.
    pub fn global_features(&self) -> Vec<Feature> {
        let mut out: Vec<Feature> = self.global.iter().filter_map(|r| self.pick(r)).collect();
        sort_features(&mut out);
        out
    }

    /// Does this emulator / core offer capability `flag` (`cheevos`, `netplay`…) for `system`?
    pub fn has_flag(&self, emulator: &str, core: &str, system: &str, flag: &str) -> bool {
        self.blocks(emulator, core, system).iter().any(|b| b.flags.iter().any(|f| f == flag))
    }
}

/// `GENERAL` first, then by group and submenu name; `order` inside a section, then YAML order.
fn sort_features(v: &mut [Feature]) {
    v.sort_by(|a, b| {
        let rank = |f: &Feature| (f.group != GENERAL, f.group.clone(), f.submenu.is_some(), f.submenu.clone());
        rank(a).cmp(&rank(b)).then(a.order.unwrap_or(i32::MAX).cmp(&b.order.unwrap_or(i32::MAX)))
    });
}

/// Where shader sets and decoration (bezel) sets live. Both are chosen in the
/// launcher's config file, not in the GUI.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locations {
    /// Shader sets are the folders of `<shaders>/configs` that hold a `rendering-defaults.yml`.
    pub shaders: Option<PathBuf>,
    /// Decoration sets are the sub-folders of these directories (the first one wins on a repeated name).
    pub decorations: Vec<PathBuf>,
}

fn subdirs(dir: &Path, wanted: impl Fn(&Path) -> bool) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<String> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && wanted(p))
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()).map(str::to_string))
        .filter(|n| !n.starts_with('.'))
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

impl Locations {
    /// Applies the `[paths]` overrides over Retrobox's data directory (when
    /// integrated) or the launcher's own.
    pub fn resolve(paths: &crate::Paths, retrobox_data: Option<&Path>, own_data: &Path) -> Self {
        let base = retrobox_data.unwrap_or(own_data);
        let decorations = if !paths.decorations_dirs.is_empty() {
            paths.decorations_dirs.clone()
        } else if retrobox_data.is_some() {
            vec![base.join("decorations"), base.join("decorations-default")]
        } else {
            vec![base.join("decorations")]
        };
        Self { shaders: Some(paths.shaders_dir.clone().unwrap_or_else(|| base.join("shaders"))), decorations }
    }

    /// Installed shader sets, by name.
    pub fn shader_sets(&self) -> Vec<String> {
        self.shaders.as_ref().map(|d| subdirs(&d.join("configs"), |p| p.join("rendering-defaults.yml").is_file())).unwrap_or_default()
    }

    /// Installed decoration sets, by name, without repeats.
    pub fn decoration_sets(&self) -> Vec<String> {
        let mut all: Vec<String> = self.decorations.iter().flat_map(|d| subdirs(d, |_| true)).collect();
        all.sort_by_key(|n| n.to_lowercase());
        all.dedup();
        all
    }

    /// The values a feature can take: its own choices, or those its preset implies.
    /// Empty means free text. The unset ("Default") value is not included.
    pub fn choices(&self, f: &Feature) -> Vec<Choice> {
        let ch = |name: &str, value: &str| Choice { name: name.to_string(), value: value.to_string() };
        if !f.choices.is_empty() {
            return f.choices.clone();
        }
        let named = |v: Vec<String>| v.into_iter().map(|n| Choice { name: n.clone(), value: n });
        match &f.preset {
            Some(Preset::ShaderSet) => std::iter::once(ch("None", "none")).chain(named(self.shader_sets())).collect(),
            Some(Preset::Bezel) => std::iter::once(ch("None", "none")).chain(named(self.decoration_sets())).collect(),
            Some(Preset::SwitchAuto | Preset::SwitchOn) => vec![ch("On", "1"), ch("Off", "0")],
            _ => Vec::new(),
        }
    }
}

/// File holding the feature values: `[paths] settings_file`, else Retrobox's
/// `es_settings.cfg` when integrated, else `features.conf` in the launcher's config directory.
pub fn settings_file_path(paths: &crate::Paths, retrobox_es_dir: Option<&Path>, own_config: &Path) -> PathBuf {
    paths.settings_file.clone().unwrap_or_else(|| match retrobox_es_dir {
        Some(d) => d.join("es_settings.cfg"),
        None => own_config.join("features.conf"),
    })
}

/// Directories of feature YAML files: the configured ones last, so they win.
pub fn feature_layers(paths: &crate::Paths, retrobox_root: Option<&Path>, user_config: &Path) -> Vec<PathBuf> {
    let mut v = match retrobox_root {
        Some(root) => default_layers(root, user_config),
        None => vec![user_config.join("emulator_options")],
    };
    v.extend(paths.features_dirs.iter().cloned());
    v
}

/// `<root>/share/emulator_options`, `/etc/retrobox/emulator_options`, then the user's.
pub fn default_layers(retrobox_root: &Path, user_config: &Path) -> Vec<PathBuf> {
    vec![retrobox_root.join("share/emulator_options"), "/etc/retrobox/emulator_options".into(), user_config.join("emulator_options")]
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBAL_YAML: &str = "emulator_name: _global_config
everyEmulator: [smooth]
sharedFeatures: [shaderset]
groups:
  GENERAL:
    submenus:
      SHADERS:
        - name: SHADER SET
          value: shaderset
          preset: shaderset
        - name: SMOOTH
          value: smooth
          choices:
            - {name: 'On', value: 1}
            - {name: 'Off', value: 0}
      SCREEN:
        - name: INTEGER SCALING
          value: integerscale
          choices:
            - {name: 'On', value: 1}
            - {name: 'Off', value: 0}
      DECORATIONS:
        - {name: DECORATION SET, value: bezel, preset: bezel}
    items:
      - {name: DISCORD, value: discordrpc, preset: switchauto}
";
    const FLYCAST: &str = "emulator_name: flycast
features: [cheevos]
sharedFeatures:
  - bezel
  - value: integerscale
    group: ADVANCED OPTIONS
    submenu: PERFORMANCE
systems:
  - name: dreamcast
    groups:
      GENERAL:
        items:
          - name: REGION
            value: flycast_region
            choices:
              - {name: Japan, value: 0}
              - {name: USA, value: 1}
";
    const SNES9X: &str = "emulator_name: libretro
core_name: snes9x
groups:
  CONTROLS:
    submenus:
      PORT 1:
        - name: CONTROLLER TYPE
          value: controller1_snes9x
          choices:
            - {name: Gamepad, value: auto}
            - {name: Mouse, value: '2'}
";
    const LIBRETRO: &str = "emulator_name: libretro
core_features:
  netplay: [snes9x, fceumm]
";

    fn catalog() -> FeatureCatalog {
        let mut c = FeatureCatalog::default();
        for y in [GLOBAL_YAML, FLYCAST, SNES9X, LIBRETRO] {
            c.add_yaml(y).unwrap();
        }
        c
    }

    fn keys(v: &[Feature]) -> Vec<&str> {
        v.iter().map(|f| f.key.as_str()).collect()
    }

    #[test]
    fn an_emulator_gets_its_shared_every_and_system_features() {
        let f = catalog().features_for("flycast", "", "dreamcast");
        assert_eq!(keys(&f), ["flycast_region", "bezel", "smooth", "integerscale"], "GENERAL first (plain items, then submenus), then other groups");
        let region = f.iter().find(|x| x.key == "flycast_region").unwrap();
        assert_eq!(region.choices[1], Choice { name: "USA".into(), value: "1".into() });
        assert!(f.iter().any(|x| x.key == "smooth"), "everyEmulator applies without being listed");
    }

    #[test]
    fn system_features_only_show_for_their_system() {
        assert!(!keys(&catalog().features_for("flycast", "", "naomi")).contains(&"flycast_region"));
    }

    #[test]
    fn a_shared_feature_takes_the_placement_the_emulator_gives_it() {
        let f = catalog().features_for("flycast", "", "dreamcast");
        let i = f.iter().find(|x| x.key == "integerscale").unwrap();
        assert_eq!((i.group.as_str(), i.submenu.as_deref()), ("ADVANCED OPTIONS", Some("PERFORMANCE")));
        assert_eq!(i.section(), "ADVANCED OPTIONS › PERFORMANCE");
    }

    #[test]
    fn cores_add_their_own_and_inherit_the_emulator_ones() {
        let c = catalog();
        let f = c.features_for("libretro", "snes9x", "snes");
        assert!(keys(&f).contains(&"controller1_snes9x"));
        assert!(!keys(&c.features_for("libretro", "fceumm", "nes")).contains(&"controller1_snes9x"));
    }

    #[test]
    fn flags_come_from_features_and_core_features() {
        let c = catalog();
        assert!(c.has_flag("flycast", "", "dreamcast", "cheevos"));
        assert!(c.has_flag("libretro", "fceumm", "nes", "netplay"));
        assert!(!c.has_flag("libretro", "bsnes", "snes", "netplay"));
    }

    #[test]
    fn presets_and_global_list() {
        let c = catalog();
        let g = c.global_features();
        assert_eq!(keys(&g), ["shaderset"]);
        assert_eq!(g[0].preset, Some(Preset::ShaderSet));
        assert_eq!(c.shared["discordrpc"].preset, Some(Preset::SwitchAuto));
        assert_eq!(c.shared["bezel"].preset, Some(Preset::Bezel));
    }

    #[test]
    fn on_and_off_stay_text_not_booleans() {
        let c = catalog();
        assert_eq!(c.shared["smooth"].choices[0].name, "On");
        assert_eq!(c.shared["smooth"].choices[1].value, "0");
    }

    #[test]
    fn an_unknown_emulator_still_gets_the_features_every_emulator_offers() {
        assert_eq!(keys(&catalog().features_for("nothing", "", "x")), ["smooth"]);
    }

    /// Reads an installed Retrobox: `cargo test -p retrolaunch-core -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs /opt/retrobox"]
    fn real_retrobox_files_parse() {
        let c = FeatureCatalog::load(&["/opt/retrobox/share/emulator_options".into()]);
        let f = c.features_for("flycast", "", "dreamcast");
        println!("{} shared, flycast/dreamcast: {:?}", c.shared.len(), keys(&f));
        assert!(!c.is_empty() && f.iter().any(|x| x.key == "bezel"));
        println!("snes9x: {:?}", keys(&c.features_for("libretro", "snes9x", "snes")));
    }

    #[test]
    fn presets_list_what_is_installed() {
        let dir = std::env::temp_dir().join(format!("rl-loc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (shaders, deco_a, deco_b) = (dir.join("shaders"), dir.join("deco-a"), dir.join("deco-b"));
        for p in ["shaders/configs/retro", "shaders/configs/crt", "shaders/configs/empty", "deco-a/wires", "deco-b/wires", "deco-b/Ambiance"] {
            std::fs::create_dir_all(dir.join(p)).unwrap();
        }
        std::fs::write(shaders.join("configs/retro/rendering-defaults.yml"), "").unwrap();
        std::fs::write(shaders.join("configs/crt/rendering-defaults.yml"), "").unwrap();
        let loc = Locations { shaders: Some(shaders), decorations: vec![deco_a, deco_b] };
        let c = catalog();
        let pick = |k: &str| c.shared[k].clone();
        let sets = loc.choices(&pick("shaderset"));
        let beze = loc.choices(&pick("bezel"));
        let both = (loc.shader_sets(), loc.decoration_sets());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(sets.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(), ["none", "crt", "retro"], "folders without rendering-defaults.yml are not sets");
        assert_eq!(beze.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(), ["none", "Ambiance", "wires"]);
        assert_eq!(both.0.len(), 2);
        assert_eq!(Locations::default().choices(&pick("bezel")).len(), 1, "no directory: only None");
        assert_eq!(loc.choices(&pick("smooth"))[0].name, "On", "a feature's own choices win");
        assert!(loc.choices(&pick("discordrpc")).len() == 2, "switch presets are On/Off");
    }

    #[test]
    fn locations_follow_the_config_then_retrobox_then_own_data() {
        use crate::Paths;
        let own = Path::new("/own");
        let rb = Path::new("/rb");
        let none = Paths::default();
        assert_eq!(Locations::resolve(&none, Some(rb), own).decorations, [PathBuf::from("/rb/decorations"), "/rb/decorations-default".into()]);
        assert_eq!(Locations::resolve(&none, None, own).shaders, Some("/own/shaders".into()));
        let set = Paths { shaders_dir: Some("/x/shaders".into()), decorations_dirs: vec!["/x/bezels".into()], ..Paths::default() };
        let l = Locations::resolve(&set, Some(rb), own);
        assert_eq!((l.shaders, l.decorations), (Some("/x/shaders".into()), vec![PathBuf::from("/x/bezels")]));
        assert_eq!(settings_file_path(&none, Some(Path::new("/es")), Path::new("/cfg")), PathBuf::from("/es/es_settings.cfg"));
        assert_eq!(settings_file_path(&none, None, Path::new("/cfg")), PathBuf::from("/cfg/features.conf"));
        let custom = Paths { settings_file: Some("/my.cfg".into()), features_dirs: vec!["/extra".into()], ..Paths::default() };
        assert_eq!(settings_file_path(&custom, None, Path::new("/cfg")), PathBuf::from("/my.cfg"));
        assert_eq!(feature_layers(&custom, None, Path::new("/cfg")), [PathBuf::from("/cfg/emulator_options"), "/extra".into()]);
    }
}
