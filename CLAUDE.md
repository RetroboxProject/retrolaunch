# Especificación Fundacional del Proyecto: Launcher Híbrido (Escritorio, Android & Switch)

## 1. Visión y naturaleza del proyecto
Queremos construir un launcher en **Rust** que combine un dashboard de escritorio/aplicaciones con un frontend de videojuegos y emulación, inspirado en **Batocera EmulationStation**, **Retrobox** y **Cocoon**.

El objetivo de esta primera iteración es establecer una base sólida, modular y multiplataforma (nunca un prototipo monolítico difícil de portar) que pueda evolucionar por fases.

### Backend gráfico y de entrada
- **Backend SDL:** Utilizar **SDL** (al estilo de EmulationStation) como backend de ventana, renderizado e input multiplataforma.
- **Navegación por mando:** Toda la interfaz debe ser completamente navegable mediante mando (D-pad, sticks, botones de acción/volver/menú, hotkeys/navegación coherente), de forma análoga a EmulationStation, sin depender exclusivamente de ratón o pantalla táctil.

### Plataformas y arquitecturas objetivo
- **Linux de escritorio:** Debian, Ubuntu, Fedora y tarball genérico (`x86_64` y `arm64`).
- **Android:** (`x86_64` y `arm64`).
- **Nintendo Switch (Horizon OS):** Contemplar soporte para objetivo `arm64` en Horizon OS, manteniendo el resto de la arquitectura preparada para aislar las particularidades del sistema.
- **Regla de portabilidad:** Separar estrictamente el núcleo de dominio/UI de las implementaciones específicas de plataforma (`cfg(target_os = "linux")`, `cfg(target_os = "android")`, objetivo Horizon/Switch, o *traits* bien definidos).

### Repositorios de referencia
Consultar estos repositorios para alinear formatos, convenciones, variables de entorno y comportamiento:
- `https://github.com/RetroboxProject/retrobox-core`
- `https://github.com/RetroboxProject/retrobox-emulationstation`
- `https://github.com/RetroboxProject/retrobox-system-settings`
- `https://github.com/batocera-linux/batocera-emulationstation`

---

## 2. Arquitectura general de la interfaz

### Diseño *ten-foot* y jerarquía visual
- Priorizar una interfaz **ten-foot** (legible a distancia en TV/monitor/pantalla de salón o portátil, con foco visible inequívoco, transiciones claras y navegación predecible con mando).
- Estructurar los widgets y componentes de UI de forma **bien jerarquizada y modular** (contenedores, pestañas, rejillas/carruseles, *tiles*, listas, modales y dock), evitando vistas planas o acopladas.

### Estructura global
La interfaz se divide en dos pestañas principales y un dock inferior persistente (adaptado según las capacidades de cada plataforma):
1. **Dashboard principal:** Tablero horizontal extensible de izquierda a derecha con *tiles* redimensionables al estilo Windows 8 / Metro.
2. **Pestaña Gaming:** Catálogo de sistemas/consolas y colecciones inspirado en EmulationStation.
3. **Dock inferior:** Acceso rápido a las opciones disponibles en cada plataforma:
   - Menú de todas las aplicaciones (no disponible en Switch).
   - Pantalla de ajustes (limitada/adaptada en Switch sin ajustes del sistema).
   - Menú de apagado / energía (adaptado a cada plataforma; no disponible en Switch).

### Widgets iniciales del dashboard
Incluir desde el inicio *tiles*/widgets genéricos, empezando por:
- Reloj digital.
- Reloj analógico.
- Estructura preparada para widgets adicionales (como el tiempo u otros).

### Internacionalización (i18n)
- Diseñar la UI y los textos visibles al usuario desacoplados del código para facilitar la internacionalización (i18n) en el futuro (claves/catálogos de traducción en vez de cadenas literales dispersas en la lógica).

---

## 3. Pestaña Gaming: consolas, listas y emuladores

### Sistemas y configuración
- Mostrar carpetas/sistemas por consola.
- Permitir cargar la información de cada consola desde:
  - Uno o varios archivos propios de configuración en los directorios del launcher, o
  - Archivos YAML de **Retrobox** (cuando la integración con Retrobox esté activa).
- **Integración con Retrobox:**
  - **Solo disponible en Linux de escritorio** (deshabilitada/no aplicable en Android y Switch).
  - Configurable libremente por el usuario; los cambios requieren reiniciar el launcher.
- Soportar ordenación de sistemas al estilo EmulationStation (fabricante, año de lanzamiento, tipo, etc.).
- Soportar **listas personalizadas** y **agrupación de consolas** (igual que en Batocera / Retrobox EmulationStation).

### Gamelists, emuladores y features
- Al entrar en una consola, mostrar su lista de juegos a partir de la carpeta correspondiente.
- **Compatibilidad 1:1 con `gamelist.xml`** de Batocera EmulationStation.
- **Refresco de gamelists:** Mecanismo equivalente al de EmulationStation cuando se añaden o eliminan ROMs/juegos.
- **Configuración por juego y por consola:**
  - Selección de emulador y lanzamiento/reenvío (*forwarding*) a emuladores disponibles en la plataforma (incluyendo emuladores en Switch como RetroArch, Flycast, PPSSPP, etc.).
  - Modificación de *features* al estilo de `retrobox-emulationstation`, leyendo las *features* desde los YAML de Retrobox si la integración está activa.

---

## 4. Gestión de ventanas, procesos y ciclo de vida

### Comportamiento del launcher
- **Android:** Puede actuar como launcher principal del sistema y listar todas las aplicaciones instaladas en el menú de apps.
- **Linux de escritorio:** Se mantiene por debajo de otras ventanas (comportamiento de escritorio/fondo).
- **Nintendo Switch (Horizon):** Enfocada en la experiencia frontend de juegos/emuladores, sin menú de aplicaciones del sistema ni gestión de apagado desde el launcher.

### Integración con aplicaciones (`StartupWMClass` en Linux)
En Linux, si el launcher vuelve a activarse mientras ya hay una aplicación lanzada:
- Detectar qué aplicación está abierta mediante `StartupWMClass` / metadatos de ventana.
- Si se vuelve a invocar la misma app, traerla a primer plano en lugar de abrir otra instancia.
- Si se intenta abrir otra app distinta, ofrecer al usuario la opción de **cerrar la actual y abrir la nueva**.

### Detección de juegos y emuladores
Para juegos y emuladores no basta con `StartupWMClass`:
- Detectar el proceso/estado de ejecución, el nombre del juego y la plataforma.
- Tener en cuenta que EmulationStation suele escribir información en `/tmp/game.xml` como referencia de integración/estado (en entornos compatibles).

---

## 5. Pantalla de ajustes

- **Red:**
  - Linux: Integración con NetworkManager.
  - Android: Acceso directo a la configuración Wi-Fi del sistema.
  - Switch: No aplica ajustes de red del sistema desde el launcher.
- **Bluetooth:**
  - Linux: Integración con BlueZ.
  - Android: Acceso directo a la configuración de Bluetooth y dispositivos.
  - Switch: No aplica ajustes de Bluetooth del sistema desde el launcher.
- **Mandos:**
  - En Linux/Android: Comportamiento idéntico al de Batocera EmulationStation; al lanzar emuladores, deben exponerse las mismas variables (`%...%`) y elementos de configuración de mandos que expone EmulationStation.
  - En **Switch (Horizon)**: Configuración **prefijada** según los botones de Switch, **no editable/modificable** desde el launcher al depender del sistema Horizon.
- **Pantalla (solo Linux de escritorio; no en Android ni Switch):**
  - En esta primera etapa, configurar una única pantalla: seleccionar qué pantalla usar y su resolución.
- **Audio (solo Linux de escritorio; no en Android ni Switch):**
  - Seleccionar entradas y salidas, y probar audio.
  - Integración con **PipeWire** o **PulseAudio**, **priorizando PipeWire**.
- **Apariencia:**
  - Temas: empezar con **claro** y **oscuro** (dejando la puerta abierta a futuros temas como *synthwave* o *retro*).
  - Fondo de pantalla: soportar un fondo estático seleccionable desde el principio.

---

## 6. Persistencia y configuración propia del launcher

- Toda la configuración específica del launcher (ajena a ajustes del sistema operativo) se guarda en **archivos de texto**.
- **Linux:** Seguir los directorios estándar **XDG** (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, etc.).
- **Android:** Resolver rutas de forma limpia y nativa en la plataforma.
- **Switch (Horizon):** Resolver rutas de configuración/datos/gamelists acordes a las rutas de almacenamiento accesibles en Horizon y la estructura de carpetas del frontend.

---

## 7. Estándares de calidad y forma de trabajar con Claude

- **Idioma del código:** Todo el código fuente (identificadores, módulos, tipos, comentarios, documentación técnica y tests) debe escribirse en **inglés**.
- **Estándares de calidad:** Cumplir los estándares más estrictos de Rust: código idiomático, sin `unwrap()`/`expect()` inseguros en rutas de producción, manejo explícito de errores (`Result`/`thiserror`/`anyhow`), tipado fuerte, documentación clara en APIs públicas y aviso cero de `clippy` / `rustc`.
- **Preparación para i18n:** Evitar textos de interfaz codificados a fuego en la lógica de negocio o componentes; centralizar etiquetas/cadenas para facilitar la futura internacionalización.
- **Arquitectura previa:** Antes de escribir código complejo, proponer la **estructura de carpetas y crates/módulos en Rust** y el diseño de los *traits* multiplataforma.
- **Testabilidad:** Mantener los módulos desacoplados para probar la lógica (`gamelist.xml`, YAML de Retrobox, ordenación, rutas XDG, mapeo de variables de mandos, navegación/foco con mando, resolución de i18n) con tests unitarios.
- **Decisiones técnicas:** Ante dos enfoques válidos, exponer pros y contras de forma directa y concisa antes de implementar, evitando abstracciones prematuras.
