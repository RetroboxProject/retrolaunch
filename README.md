# retrolaunch

Hybrid launcher (dashboard + gaming frontend) in Rust, designed for gamepad, keyboard and mouse.
See `CLAUDE.md` for the specification.

```
crates/core      pure, testable domain: Button, navigation model (nav), settings pages, services
                 (traits + parsers), on-screen keyboard, gamelist.xml,
                 Batocera systems, scanner, sorting/jumping, favorites, dashboard, config,
                 Retrobox integration and launch command building
crates/theme     TOML theme engine (inheritance, color references), no graphics
crates/platform  per-OS implementations (Linux: XDG, NetworkManager, BlueZ, PipeWire; Android pending)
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
the input-by-input mapper (hold an input to skip it). Dock → Controllers lets you remap
any gamepad or the keyboard.

Dock → Controllers opens one card per gamepad in player order (the order passed to
`retrobox-launch` as `-p1…`, `-p2…`). A remaps the pad under the cursor, Y picks a card up and the
d-pad moves it (swapping players), X configures the keyboard (also a button under the cards).
Cards can also be dragged with the mouse or a finger. Pressing a pad's HOTKEY (or SELECT if it has
none) highlights its card. The order is saved in `config.toml` (`player_order`, keyed by GUID so
identical pads keep their relative order). Motion sensors (IMU) are ignored.

## System settings (network, Bluetooth, audio, display)

Dock → Settings lists the pages whose service the platform provides (a missing tool hides its
entry). The pages follow Batocera EmulationStation's layout and use the same tools Batocera and
Retrobox use, behind traits in `core::services` so Android/Switch can plug in their own:

| Page | Linux backend | Notes |
| --- | --- | --- |
| Network | NetworkManager (`nmcli`) | status, IP, hostname, Wi-Fi on/off, scan/connect/forget; passwords go through stdin, never argv |
| Bluetooth | BlueZ (`bluetoothctl`) | power, scan, pair+trust+connect, disconnect, remove |
| Audio | PipeWire (`wpctl`), else PulseAudio (`pactl`) | output/input device, volume, mute, test tone |
| Display | `wlr-randr` (wlroots), else `xrandr` | screen and resolution; the new mode is on trial for 15 s and reverts unless confirmed |

Audio, Bluetooth and Network use the same focusable cards as the Players screen (shared
`core::cards` navigation and `ui/card.rs` drawing); on/off switches sit in rows under the cards
(↓). Button prompts are never drawn inside a modal: the global footer shows them
(`Screen::hints()`). Network: Ethernet card and switch appear only while a cable is plugged in and
come first, then the Wi-Fi status card, the *Available Wi-Fi* card (A opens the list) and the Wi-Fi
switch. Bluetooth: one card per paired device (A connect/disconnect, Select forget), a final
*Available* card opening the list of new devices (A pairs), and the Bluetooth switch. Audio: X mute ·
Y test sound (↓ for device and volume). The lists and Display stay as lists (A activates, ←/→
changes a value). Wi-Fi passwords are typed on an on-screen keyboard (gamepad) or the physical keyboard.
The service calls run one at a time on a worker thread; the UI never blocks.

## Top bar status

The right pill shows connectivity (Ethernet / Wi-Fi / none), the machine's battery when it has one
(`/sys/class/power_supply`, peripherals excluded) and a gauge under each gamepad icon (SDL battery
level; wired pads show none). Both refresh every 10 s on the service worker, never blocking the UI.

## Applications

Dock → Applications (or Main menu) opens a card over the dashboard with every `.desktop` app found in
the XDG data dirs (icon and name, as a grid or a list; X switches and the choice is saved as
`apps_view`). Only PNG/JPEG icons are drawn for now (others get a coloured initial).

Window handling is meant for Openbox and labwc with no desktop behind: `wmctrl` (X11) or `wlrctl`
(wlroots) list, raise and close windows. Asking for an app that is already open brings its window
forward (matched through `StartupWMClass`, the desktop id or the program name); asking for a
different one while another is open offers to close it first. Without either tool the launcher just
avoids starting the same app twice.

## Configuration files

| File (config dir) | Holds | Drop-ins |
|---|---|---|
| `config.toml` | launcher-wide options (theme, ROMs folder, `[paths]`…) | `config.toml.d/*.toml` |
| `systems.ini` | per-system and per-console settings, groups, collections | `systems.ini.d/*.ini` |
| `game_settings.ini` | feature values: shaders, decorations… per scope | `game_settings.ini.d/*.ini` |
| `es_input.cfg` | controllers | `es_input.cfg.d/*.cfg` (read-only) |
| `retrobox.ini` (Retrobox's) | | `retrobox.ini.d/*.ini` |

Drop-ins are read after the main file in name order; later files win key by key.
Saving writes only what you changed into the main file, so values that come from
drop-ins are never copied into it. Settings that used to live in `config.toml`
(`[system_views]`, `[emulator_overrides]`) move to `systems.ini` on first start.

### `systems.ini`

```ini
[snes]                          ; one system
view = grid                     ; basic | detailed | grid
emulator = libretro/snes9x      ; emulator[/core]
group = nintendo                ; merge into a group (see below)
ungroup = true                  ; never merge this system

[snes:Super Mario World.sfc]    ; one game
emulator = libretro/bsnes

[group.nintendo]
fullname = Nintendo

[collections]                   ; same names as EmulationStation's settings
auto = favorites, recent
custom = My list
```

### `game_settings.ini`

```ini
[global]
shaderset = crt

[snes]
bezel = none

[snes:Super Mario World.sfc]
smooth = 1
```

## Features, shaders and decorations

With the Retrobox integration on, `Select` on a game list opens
**Features (this system)** / **Features (this game)** and the main menu has
**Features (all systems)**. The pages are built from the `emulator_options`
YAML files of Retrobox (the emulator and core in use pick the entries), with
`< >` to change a value, `A` for the next one, `X` for the default and free text
opening the on-screen keyboard. Values go to `game_settings.ini` (Retrobox's
configgen will read them from there once adapted); `es_settings.cfg` is never written.

Shader sets and decorations offer the sets found on disk. Where to look is set
by hand in `config.toml` (there is no GUI for it):

```toml
[paths]
settings_file    = "/home/me/.config/retrolaunch/game_settings.ini"
collections_dir  = "/home/me/.config/retrobox/frontend/.emulationstation/collections"
shaders_dir      = "/home/me/.local/share/retrobox/shaders"       # <dir>/configs/<set>/rendering-defaults.yml
decorations_dirs = ["/home/me/.local/share/retrobox/decorations", "/usr/share/retrobox/decorations"]
features_dirs    = ["/home/me/my-features"]                       # extra emulator_options YAML
```

Anything left out falls back to Retrobox's folders (or the launcher's own
data directory when the integration is off).

## Game lists, collections and groups

* **Refreshing:** the library is scanned once at startup and never in the
  background. After adding or removing ROMs or editing a `gamelist.xml`, use
  *Main menu → Collections and game lists → Refresh game lists*.
* **Collections and game lists** (*Main menu*), as EmulationStation's collection settings: automatic and custom collections, *Create new collection* (on-screen keyboard), *Systems displayed*, *Grouped systems*, sort, *Start on system* / *Start on gamelist*, and the yes/no options *Show empty systems*, *Show groups with only one system*, *Show games of hidden systems* and *Show system name in collections*. They are stored in `[collections]` of `systems.ini`. Not implemented: bundling custom collections into one system and `.xcc` dynamic collections.
* **Game list options** (Select): reset filters, filter by text, other filters (favorites, genre, players), random game, *Jump to letter*, sort, view style, add to / remove from a collection, *Delete collection* (asks with a Yes/No box), and *Advanced system options* (emulator and features of the system). Options that pick from a list (sort, view style, genre, players, theme) open a submenu on A; ←/→ still cycle them. Sorting has an ascending and a descending order (←/→ on *Sort games by* flips the direction first, then moves to the next key); favorites stay first. Per-game settings are in the game menu (hold A) → *Advanced game options*: an *Emulator* row with every feature below it on the same page. Short Y is a quick search and holding Select toggles the favorites filter; short X (save states) says it is not available yet.
* **Game menu** (hold A): launch, manuals/magazines/maps, *Find similar games* (filters the list by the game's genre and players), *Edit this game's metadata* (name, description, developer, publisher, genre, players, rating, release date, … written back to `gamelist.xml` in place) and *Advanced game options*.
* **Launching**: input is blocked and a "Launching …" box stays up until the launcher loses focus or the command exits. As in EmulationStation only exit code 0 counts as a play; codes 200–300 show an error box with the matching message from Retrobox (250 and 299 read `/tmp/launch_error.log`).
* **Icons**: menu rows use SVG icons from [Remix Icon](https://remixicon.com) 4.5.0 (Apache-2.0) and Lucide (ISC), rasterized with nanosvg (`nsvg`); licenses are in `crates/app/assets/icons/`.
* **Genre-based collections:** `vertical`, `lightgun`, `wheel`, `trackball` and `spinner` use the gamelist `genre` (EmulationStation uses MAME data files, which are not read), and `retroachievements` uses `<cheevosId>`.
* **`gamelist.xml` writes:** favorites, play counts and last-played times are
  written to the system's `gamelist.xml` the way EmulationStation does
  (`<favorite>`, `<playcount>`, `<lastplayed>`), editing only the touched `<game>`
  in place (other games, folders, attributes and unknown tags stay byte for byte;
  a game that is not listed yet is appended; the file is replaced atomically).
* **Automatic collections**, as in EmulationStation: `all`, `recent`
  (last played, the latest 25), `favorites`, `2players`, `4players`, `neverplayed` and `arcade`. Show or
  hide them from *Main menu → Collections and game lists* (or `[collections] auto`).
* **Custom collections:** `custom-<name>.cfg` files with one ROM path per line, the
  format EmulationStation uses (`%ROMPATH%/…` and `~/…` also work). With Retrobox
  they live in EmulationStation's own `collections` folder, so both frontends share
  them. *Select → Add to collection...* toggles the highlighted game in each
  collection (`My list` exists by default) and a new collection is shown at once;
  inside a collection, *Remove from this collection* takes it out. Creating a
  collection with a different name means adding the file by hand for now, and
  Retrobox's `.xcc` filter collections are not read.
* **Groups:** systems with the same group appear as one system (members are
  hidden), unless a system sets `ungroup = true`. With the Retrobox integration the
  group is the `group` of each system's YAML and `systems.ini` groups are ignored;
  without it, set `group =` in the system's section.

Games of a collection or group launch with the system their file belongs to.

## Game list buttons and the game menu

Buttons on the game list work like EmulationStation's: **A** launches on release,
and **holding A** opens the game menu (a panel on the right with *Game media*,
*Game*, *Collections* and *Options*; entries follow EmulationStation's rules and the
ones not implemented yet say so). **Hold X** toggles the favorite, **hold Y** jumps
to a random game, **Select** opens the list options, L2/R2 jump by letter.

*View game manual* (and magazine) open the PDF viewer, which renders pages with
poppler (`pdftoppm`, `pdfinfo`; install `poppler-utils`): `< >` change page,
L2/R2 move ten pages, `B` closes. The renderer is the Retrobox overlay's.

## Launching with another application open

When the launcher can manage windows (Openbox via `wmctrl`, labwc via `wlrctl`),
choosing a game or an application while a different application is open asks
whether to close the open one first. Choosing the application that is already open
brings its window to the front instead of starting a second copy.

## Interface widgets

Games, applications and feature pages share one set of list and grid widgets
(`ui/widgets.rs`): the game list/grid, the Applications card and the feature
pages are all drawn from the same `Item` description, so new screens can reuse them.

## Development

```
cargo test                  # unit tests
scripts/clippy.sh           # clippy with -D warnings (uses rustup's rustc; see the script)
cargo test -p retrolaunch-platform -- --ignored --nocapture   # read-only look at the real system
```

`RL_SCRIPT` also accepts `wait=SECONDS` for slow steps (e.g. a Wi-Fi scan).
