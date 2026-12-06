# Themes

A theme is a folder `<config>/themes/<id>/theme.toml` (+ optional resources). The `light` and
`dark` themes are bundled (Cocoon style). A theme can inherit from another:

```toml
[meta]
name = "My theme"
extends = "dark"          # light, dark or another folder; only what changes is needed

[colors]
accent = "#ff5d8f"        # #rgb, #rrggbb o #rrggbbaa
surface = "$accent"       # "$name" references another color of the theme
tile_palette = ["#f26d8a", "#5aa5f0"]   # system icon colors (one per manufacturer)

[metrics]                 # design units at 720p (scaled with the window height)
radius_card = 24
radius_tile = 26

[layout]
systems = "grid"          # grid (3DS, paged) | carousel
grid_cols = 6
grid_rows = 3

[background]
kind = "pattern"          # solid | gradient | pattern | image
pattern_size = 130
pattern_skew = 0.5

[fonts]
regular = "builtin"       # or a path relative to the theme to a .ttf/.otf
bold = "builtin"
```

Colors: `bg_top`, `bg_bottom`, `pattern`, `surface`, `surface_alt`, `text`, `text_dim`,
`on_bg`, `on_bg_dim` (text directly on the background), `accent`, `accent_text`, `overlay`,
`shadow`, `tile_text`, `tile_palette`. The active theme is chosen in Settings → Theme or with
`theme = "<id>"` in `config.toml`.

Design: the engine (`crates/theme`) is pure and tested without graphics. Views live in code
(`crates/app/src/ui`) and the theme parameterizes them; it is not a free element tree like ES.
