# Temas

Un tema es una carpeta `<config>/themes/<id>/theme.toml` (+ recursos opcionales). Los temas
`light` y `dark` vienen incluidos (estilo Cocoon). Un tema puede heredar de otro:

```toml
[meta]
name = "Mi tema"
extends = "dark"          # light, dark u otra carpeta; solo hace falta lo que cambie

[colors]
accent = "#ff5d8f"        # #rgb, #rrggbb o #rrggbbaa
surface = "$accent"       # "$nombre" referencia otro color del tema
tile_palette = ["#f26d8a", "#5aa5f0"]   # colores de iconos de sistema (uno por fabricante)

[metrics]                 # unidades de diseño a 720p (se escalan con el alto de ventana)
radius_card = 24
radius_tile = 26

[layout]
systems = "grid"          # grid (3DS, por páginas) | carousel
grid_cols = 6
grid_rows = 3

[background]
kind = "pattern"          # solid | gradient | pattern | image
pattern_size = 130
pattern_skew = 0.5

[fonts]
regular = "builtin"       # o ruta relativa al tema a un .ttf/.otf
bold = "builtin"
```

Colores: `bg_top`, `bg_bottom`, `pattern`, `surface`, `surface_alt`, `text`, `text_dim`,
`on_bg`, `on_bg_dim` (texto directamente sobre el fondo), `accent`, `accent_text`, `overlay`,
`shadow`, `tile_text`, `tile_palette`. El tema activo se elige en Ajustes → Tema o con
`theme = "<id>"` en `config.toml`.

Diseño: el motor (`crates/theme`) es puro y se prueba sin gráficos. Las vistas viven en código
(`crates/app/src/ui`) y el tema las parametriza; no es un árbol de elementos libre como ES.
