# retrolaunch

Hybrid launcher (dashboard + gaming frontend) in Rust, designed for gamepad, keyboard and mouse.
See `CLAUDE.md` for the specification.

```
crates/core      pure, testable domain: Button, navigation model (nav), gamelist.xml,
                 Batocera systems, scanner, sorting/jumping, favorites, dashboard, config,
                 Retrobox integration and launch command building
crates/theme     TOML theme engine (inheritance, color references), no graphics
crates/platform  per-OS implementations (Linux/XDG for now; Android pending)
crates/app       SDL2: gfx (shapes, text, images), input (keyboard/gamepad/mouse) and views
```

Principle: the UI decides nothing. Keyboard/gamepad/mouse are translated to `Button` (ES names)
and `core::nav::Model` answers with the new state and `Effect`s.

Themes: see `docs/themes.md`. Bundled font: Noto Sans (SIL OFL), see `crates/app/assets/fonts/NOTICE.txt`.

Run: `cargo run -- [--fullscreen] [roms_path]` (defaults to `/var/penguintb/juegos/roms`,
configurable in `~/.config/retrolaunch/config.toml`).

Controls (gamepads follow `es_input.cfg`, so ES's `a` is the east button): d-pad/stick/arrows · A/Enter · B/Esc · X · Y · Start/F1 · Select/Tab · L1,R1/Q,E or PageUp,PageDown · L2,R2/Home,End · F11 fullscreen · wheel and click.

UI tests without a gamepad (debug builds only): `RL_SCRIPT="PageDown,A,shot=/tmp/a.png,quit" cargo run`.

## Launching games and Retrobox

With `retrobox_integration = true` (Linux desktop, restart required) the launcher
finds Retrobox (`$RETROBOX_ROOT`, `/opt/retrobox`, …), reads its layered
`retrobox.ini` (`roms_dir`, `ignore_systems`) and the system YAML catalog, and
launches with `retrobox-launch -system … -rom … -pNindex/guid/name/devicepath/…
-gameinfoxml …`. Emulator/core can be overridden per system or per game from the
game options menu (stored in `[emulator_overrides]`: `snes = "libretro/snes9x"`,
`"snes:Game.sfc" = "ares/snes"`). Without Retrobox, set `launch_command` in
`config.toml` (placeholders `%ROM%`, `%SYSTEM%`, `%BASENAME%`).

## Controller setup

Gamepads are read through the raw SDL joystick API and mapped with EmulationStation's
`es_input.cfg` (the file of Retrobox's EmulationStation when integrated, otherwise
`<config>/es_input.cfg`), so both frontends share one setup. Unknown devices fall back to
the SDL game controller database. If a joystick has no configuration, pressing a button on it
opens the "hold a button to configure" popup (never triggered by the keyboard), followed by
the input-by-input mapper (hold an input to skip it). Settings → Controllers lets you remap
any gamepad or the keyboard.

Settings → Controllers → Players shows one card per gamepad in player order (the order passed to
`retrobox-launch` as `-p1…`, `-p2…`). Press A to pick a card up, move it with the d-pad to swap
players, X to remap that pad. Pressing a pad's HOTKEY (or SELECT if it has none) highlights its
card. The order is saved in `config.toml` (`player_order`, keyed by GUID so identical pads keep
their relative order). Motion sensors (IMU) are ignored.
