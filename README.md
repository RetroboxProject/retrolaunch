# retrolaunch

Launcher híbrido (dashboard + gaming) en Rust, pensado para mando, teclado y ratón.
Ver `CLAUDE.md` para la especificación.

```
crates/core      dominio puro y testeable: Button, modelo de navegación (nav), gamelist.xml,
                 sistemas Batocera, scanner, orden/saltos, favoritos, dashboard, config
crates/theme     motor de temas TOML (herencia, referencias de color), sin gráficos
crates/platform  implementaciones por SO (Linux/XDG ahora; Android pendiente)
crates/app       SDL2: gfx (formas, texto, imágenes), input (teclado/mando/ratón) y vistas
```

Principio: la UI no decide nada. Teclado/mando/ratón se traducen a `Button` (nombres de ES) y
`core::nav::Model` responde con el nuevo estado y `Effect`s.

Temas: ver `docs/themes.md`. Fuente incluida: Noto Sans (SIL OFL), ver `crates/app/assets/fonts/NOTICE.txt`.

Ejecutar: `cargo run -- [--fullscreen] [ruta_roms]` (por defecto `/var/penguintb/juegos/roms`,
configurable en `~/.config/retrolaunch/config.toml`).

Controles: d-pad/stick/flechas · A/Enter · B/Esc · X · Y · Start/F1 · Select/Tab · L1,R1/Q,E o RePág,AvPág · L2,R2/Inicio,Fin · F11 pantalla completa · rueda y clic.

Pruebas de UI sin mando (solo builds debug): `RL_SCRIPT="PageDown,A,shot=/tmp/a.png,quit" cargo run`.
