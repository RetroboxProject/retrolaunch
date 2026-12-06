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

## Layered configuration

Every text config file can be extended with a drop-in folder next to it, read
after the main file in sorted order (later files win key by key):

| File | Drop-ins |
|---|---|
| `config.toml` | `config.toml.d/*.toml` |
| `es_input.cfg` | `es_input.cfg.d/*.cfg` (read-only: the launcher never rewrites them) |
| `retrobox.ini` | `retrobox.ini.d/*.ini` |

When the launcher saves `config.toml` it writes only the values you changed
in the UI, so hand-written settings and drop-ins are not flattened into it.

## Features, shaders and decorations

With the Retrobox integration on, `Select` on a game list opens
**Features (this system)** / **Features (this game)** and the main menu has
**Features (all systems)**. The pages are built from the `emulator_options`
YAML files of Retrobox (the emulator and core in use pick the entries), with
`< >` to change a value, `A` for the next one, `X` for the default and free text
opening the on-screen keyboard. Values are stored where Retrobox's configgen
reads them (`es_settings.cfg`, keys `global.K`, `<system>.K`, `<system>["<rom>"].K`),
and only the lines being edited are touched.

Shader sets and decorations offer the sets found on disk. Where to look is set
by hand in `config.toml` (there is no GUI for it):

```toml
[paths]
settings_file    = "/home/me/.config/retrobox/frontend/.emulationstation/es_settings.cfg"
shaders_dir      = "/home/me/.local/share/retrobox/shaders"       # <dir>/configs/<set>/rendering-defaults.yml
decorations_dirs = ["/home/me/.local/share/retrobox/decorations", "/usr/share/retrobox/decorations"]
features_dirs    = ["/home/me/my-features"]                       # extra emulator_options YAML
```

Anything left out falls back to Retrobox's folders (or the launcher's own
data directory when the integration is off).

## Game lists

* **Automatic refresh:** the library folders are polled every few seconds; when
  ROMs or a `gamelist.xml` are added, removed or changed the lists are rescanned
  in the background and you stay on the same system and game. Nothing is
  refreshed while a menu is open or a game is running; *Refresh game lists* in
  the options menu does it on demand.
* **Custom lists:** `Select` → *Add to list...* puts the highlighted game in a
  list (`My list` by default). Lists are plain files, `collections/custom-<name>.cfg`
  in the data directory, one ROM path per line (EmulationStation's format);
  create more by adding files. Inside a list, *Remove from this list* takes it out.
* **Console groups:** merge systems into one entry in `config.toml`; the members
  stay visible unless they are in the ignored systems of Retrobox.

  ```toml
  [groups]
  Nintendo = ["nes", "snes", "n64"]
  ```

Games of a list or group launch with the system their file belongs to.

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
