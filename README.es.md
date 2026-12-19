<p align="center"><img src="docs/media/banner.es.png" alt="Mega Mixer: enrutador de audio por programa para Windows" width="100%"></p>

<p align="center">
  <a href="../../releases/latest"><img alt="Descargar" src="https://img.shields.io/badge/descargar-%C3%BAltima%20versi%C3%B3n-5aa9ff"></a>
  <img alt="Windows 10 y 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-5aa9ff">
  <img alt="x64 y ARM64" src="https://img.shields.io/badge/arch-x64%20%7C%20ARM64-b48cff">
  <img alt="Licencia MIT" src="https://img.shields.io/badge/licencia-MIT-5fd6a8">
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

Enrutador y mezclador de audio por programa, ligero, para Windows 11 y Windows 10.

<p align="center"><img src="docs/media/hero.es.png" alt="Ventana de Mega Mixer: un fader por programa y por salida, y un patch bay con cables de los programas a las salidas" width="820"></p>

- Manda el sonido de cada programa o juego a la salida que quieras, o a **2 o 3 salidas a la vez**.
- Un fader por programa, **con boost hasta el 200 % (unos +12 dB)** (por ejemplo, para Discord cuando alguien habla bajito). La curva sigue a tu oído: 50 % suena más o menos a la mitad.
- El **micrófono** es un canal más: lo conectas a una salida y pulsas *Escuchar* para monitorizarte.
- **Supresión de ruido del micrófono** (RNNoise) y **puerta de ruido**, incluidas y gratis.
- **Escenas**: guarda todos los cables y volúmenes como *Jugando*, *Directo*… y cambia desde la bandeja o con un atajo.
- **Atajos de teclado globales** que funcionan dentro de los juegos: silenciar, subir/bajar volumen, cambiar de escena, mostrar la ventana.
- **Vista compacta** con solo los faders, y el icono real de cada programa.
- **Patch bay**: arrastra un cable de un programa a una salida para conectarlo y pulsa un cable para ajustar su **propio nivel** o quitarlo.
- Funciona con **cualquier tarjeta o dispositivo de sonido**: audio de la placa, cascos USB, Bluetooth, HDMI/TV, interfaces de audio, cables virtuales. Enchufas algo y aparece; lo desenchufas y sus programas pasan a la salida predeterminada de Windows hasta que vuelva.
- **Controladores MIDI** de cualquier marca (nanoKONTROL, X-Touch Mini, MIDImix…) para manejar faders y silencios con *Aprender*.
- **Integración con la GoXLR** a través de GoXLR Utility: los faders físicos y los de la pantalla se mueven a la vez.
- En español e inglés, según el idioma de Windows (se puede cambiar en Ajustes).
- Arranca con Windows, escondido en la bandeja, y gasta muy poco (está hecho en Rust). Te avisa cuando sale una versión nueva.

## Así funciona

<p align="center"><b>Cada programa a hasta 3 salidas</b><br><img src="docs/media/patch-bay.es.gif" alt="Arrastrar un cable de Cyberpunk 2077 a la TV y luego pulsar un cable para quitarlo" width="820"></p>

<p align="center"><b>Boost por encima de 100 %</b><br><img src="docs/media/boost.es.gif" alt="Subir el fader de Discord por encima de 100 %, a la zona naranja de boost" width="420"></p>

<p align="center"><b>Cualquier controlador MIDI con Aprender</b><br><img src="docs/media/midi-learn.es.gif" alt="Pulsar Aprender y asignar un fader del controlador a Spotify" width="560"></p>

<p align="center"><b>Con cualquier hardware, incluso sin nada</b><br><img src="docs/media/laptop.es.png" alt="Mega Mixer en un portátil normal con altavoces y el micrófono integrado" width="640"></p>

## Instalación

1. Descarga el instalador de la página **Releases** del repositorio:
   - `Mega Mixer_x.y.z_x64-setup.exe` para la mayoría de PCs (Intel/AMD);
   - `Mega Mixer_x.y.z_arm64-setup.exe` para portátiles ARM (Snapdragon / Copilot+ PC).
2. Ejecútalo. Se instala solo para tu usuario y no pide permisos de administrador.
3. La primera vez se abre la ventana. A partir de ahí arranca con Windows en la bandeja (junto al reloj).

Para abrirlo, haz clic en el icono de la bandeja. La **X** de la ventana solo la esconde; para cerrarlo del todo, usa **Salir** en el menú de la bandeja o en Ajustes.

### Requisitos

| Windows | Qué funciona |
|---|---|
| Windows 11, Windows 10 2004 (mayo de 2020) o posterior | Todo. |
| Windows 10 1803 – 1909 | Salida por programa, volúmenes y micrófono. El boost y las salidas múltiples necesitan capturar el programa, y estas versiones no pueden; Mega Mixer te lo avisa en vez de fallar en silencio. |
| Anteriores | Solo volúmenes y micrófono. |

¿Sin tarjeta de sonido? Mega Mixer arranca igual: te dice qué conectar y detecta el dispositivo en cuanto aparece.

<p align="center"><img src="docs/media/no-sound-card.es.png" alt="Mega Mixer sin dispositivos de audio, explicando qué conectar" width="640"></p>

## Uso

- **Conectar:** arrastra desde el punto de abajo de un programa hasta una salida. También puedes pulsar el programa y luego la salida (con teclado: Intro en el programa y luego Intro en la salida).
- **Nivel del cable:** pulsa un cable para ajustar cuánto de ese programa va a esa salida (por ejemplo, Spotify al 100 % en el cable del stream y al 30 % en tus cascos). Doble clic en el deslizador lo devuelve a 100 %. El fader del programa sigue mandando sobre todas sus salidas.
- **Desconectar:** pulsa el cable y luego *Quitar cable* (o la × de la salida para quitarla con todos sus cables). Si te equivocas, pulsa *Deshacer*.
- **Volumen:** arrastra el fader, usa la rueda del ratón o las flechas del teclado (con Mayús va de 10 en 10). Doble clic lo devuelve a 100 %.
- **Boost:** por encima de la marca de 100, el fader se pone naranja. Hay un limitador para que no distorsione.
- **Añadir salidas:** con el recuadro *Añadir salida*. La × de cada salida la quita junto con sus cables.
- **Programas nuevos:** la primera vez que suena un programa, se conecta a la salida predeterminada de Windows (donde ya sonaba).

## Boost y varias salidas: el dispositivo de aparcamiento

Windows deja elegir **una** salida por programa. Para el boost por encima de 100 % y para mandar un programa a varias salidas sin desfase, Mega Mixer captura el audio del programa y reproduce copias procesadas. El sonido original tiene que ir a algún sitio que no escuches: el **dispositivo de aparcamiento**.

1. Instala **VB-Cable** (gratis): <https://vb-audio.com/Cable/>
2. En Mega Mixer, abre Ajustes → *Boost y varias salidas* y elige **CABLE Input**. Si Mega Mixer detecta un cable virtual, te ofrece un botón *Usarlo*.

Sin dispositivo de aparcamiento, Mega Mixer funciona en modo limitado: la primera salida suena directa (sin boost) y las demás reciben copias. La opción *Silenciar el original (experimental)* no necesita VB-Cable, pero depende de la versión de Windows. Si con ella no oyes nada, vuelve a VB-Cable.

Las copias tienen unos 20–30 ms de retardo. No se nota en música, juegos ni vídeo, pero si escuchas la misma fuente por dos salidas a la vez en la misma habitación, puede notarse un pequeño eco.

## Controladores MIDI

<img src="docs/media/settings.es.png" alt="Ajustes: idioma, arranque, micrófono, boost, controladores MIDI y GoXLR" width="380" align="right">

1. Ajustes → *Controladores MIDI* → activa *Usar controladores MIDI*.
2. Elige qué controlar (un programa, el micrófono o una salida) y qué hace (*Volumen* para faders y potenciómetros, *Silenciar* para botones).
3. Pulsa **Aprender** y mueve el fader o pulsa el botón. Listo.

Un fader al máximo equivale a 100 % (para el boost, usa el fader de la pantalla). En Windows un puerto MIDI solo lo puede tener abierto un programa a la vez, así que Mega Mixer solo abre tus controladores cuando tienes asignaciones o estás aprendiendo una; si no, quedan libres para tu DAW.

## Escenas y atajos

- **Escenas:** déjalo todo como te guste y pulsa *Escenas* → *Guardar la actual como escena…*. Una escena guarda cables, volúmenes, silencios y la escucha del micro. Actívala desde el botón *Escenas*, el menú de la bandeja o un atajo.
- **Atajos:** Ajustes → *Atajos de teclado*. Elige la acción y el destino, pulsa **Grabar** y pulsa la combinación (necesita Ctrl, Alt, Mayús o Win, o una tecla F). Funcionan en todo Windows, también en juegos a pantalla completa.

## Ordenar

Arrastra la agarradera (⋮⋮) de cualquier programa o salida, en los faders o en el patch bay, para ponerlos en el orden que quieras (con teclado: enfoca la agarradera y usa las flechas izquierda y derecha). El orden se guarda.

## Efectos VST3

Pulsa **FX** bajo cualquier programa o el micrófono para añadir efectos VST3 (ecualizador, compresor, reverb…), o pulsa un cable y elige *Efectos de este cable…* para afectar solo a ese camino programa → salida. Los plugins actúan de arriba abajo antes del fader; *Abrir mandos* abre la ventana del plugin. Los ajustes se guardan.

- Los programas con efectos funcionan mejor con un dispositivo de aparcamiento; sin él, Mega Mixer silencia la sesión original del programa y reproduce la copia con efectos. El micrófono solo se oye con *Escuchar* activado.
- Solo efectos VST3 (sin VST2 ni instrumentos). Se buscan las carpetas estándar y puedes añadir más.
- Windows ARM no carga plugins x64. Los plugins corren dentro de Mega Mixer: uno que se cuelgue puede cerrar la app (si da errores repetidos se desactiva solo).
- No hay cadena maestra por salida: pon el efecto en cada cable.

## Micrófono: supresión de ruido y puerta

Ajustes → *Micrófono* → *Supresión de ruido* quita teclado, ventilador y ruido de fondo con RNNoise; *Puerta de ruido* silencia el micro entre palabras. Se aplican al micro tal como lo enruta Mega Mixer: a tu escucha y a la salida a la que lo conectes. Para usar el micro limpio en Discord u OBS, conecta el micrófono a un cable virtual **distinto del de aparcamiento** (por ejemplo *CABLE-A* de VB-Audio, o VoiceMeeter) y elige la salida de ese cable como micrófono en Discord.

## GoXLR

Necesitas **GoXLR Utility** abierta (<https://github.com/GoXLR-on-Linux/goxlr-utility>). Mega Mixer se conecta sola a ella (`localhost:14564`) y reintenta cada 5 segundos. Sin GoXLR, esta parte simplemente no hace nada.

- Las salidas de la GoXLR (System, Game, Chat, Music, Sample) llevan la etiqueta **GoXLR**. Su fader en Mega Mixer **es** el fader de la GoXLR: si mueves uno, se mueve el otro.
- En Ajustes → GoXLR puedes asignar cualquier canal a un programa o salida. Por ejemplo, *Sample → Discord* hace que el fader físico de Sample controle el volumen de Discord.

## Problemas

- **Un programa se ha quedado sin sonido** después de cerrar Mega Mixer a la fuerza o desinstalarlo: menú de la bandeja → *Restablecer salidas de Windows*, o Configuración de Windows → Sistema → Sonido → Mezclador de volumen → *Restablecer*.
- **"No se pudo copiar el audio"**: puede que otro programa use esa salida en modo exclusivo (algunos juegos y DAW lo hacen). Desactiva *Permitir que las aplicaciones tomen el control exclusivo* en las propiedades de sonido de ese dispositivo en Windows.
- **Avisar de un fallo:** Ajustes → *Copiar diagnóstico*, luego *Avisar de un problema* y pégalo. Incluye versión, compilación de Windows, dispositivos y las últimas líneas del registro, nada personal.
- **SmartScreen dice "Windows protegió su PC"**: el instalador aún no está firmado. Pulsa *Más información* → *Ejecutar de todas formas*. Más en [docs/code-signing.md](docs/code-signing.md).
- **Registro de errores:** `%APPDATA%\MegaMixer\mega-mixer.log`
- **Ajustes guardados:** `%APPDATA%\MegaMixer\config.json` (si lo borras, Mega Mixer empieza de cero).

## Cómo funciona

| Parte | Qué hace |
|---|---|
| `core/` | Lógica pura con pruebas: patch bay, reglas de ruta, ganancia y limitador, cola de audio, GoXLR y MIDI. |
| `src-tauri/src/win/` | Audio de Windows: dispositivos, sesiones por programa, salida por programa (lo mismo que el Mezclador de volumen de Windows) y captura por proceso (*process loopback*). |
| `src-tauri/src/engine.rs` | Aplica el patch bay unas dos veces por segundo, lee los medidores unas 15 veces por segundo y vuelve a detectar dispositivos cada 3 segundos. |
| `src-tauri/src/goxlr.rs`, `midi.rs` | Cliente WebSocket de GoXLR Utility y entrada MIDI. |
| `ui/` | La interfaz (HTML, CSS y JavaScript sin librerías). Si abres `ui/index.html` en un navegador, funciona con datos de ejemplo: añade `?scenario=basic` (un portátil), `?scenario=empty` (sin tarjeta de sonido) o `?lang=en` / `?lang=es`. |

Para cada programa, el motor elige la forma más barata:

- **Directo:** una salida y volumen ≤ 100 %. Windows hace todo y Mega Mixer no gasta CPU.
- **Motor:** boost o varias salidas con dispositivo de aparcamiento. Se captura el programa y se reproduce en cada salida con ganancia y limitador.
- **Híbrido:** varias salidas sin aparcamiento. La primera salida suena directa y el resto son copias.
- **Respaldo:** las salidas del programa están desenchufadas, así que suena en la predeterminada de Windows hasta que vuelvan.

## Traducir

Todos los textos de la interfaz están en `ui/i18n.js`. Copia el bloque `en`, cambia la clave (por ejemplo `fr`) y traduce los valores; aparecerá en Ajustes → Idioma. Los textos del menú de la bandeja están en `tray_texts`, en `src-tauri/src/main.rs`.

## Compilar

Lo hace GitHub Actions solo en cada subida a `main` (`.github/workflows/build.yml`) y genera instaladores x64 y ARM64. Para publicar una versión, crea una etiqueta:

```bash
git tag v0.3.3
git push origin v0.3.3
```

En tu PC (necesitas Rust y Node.js):

```bash
npm install
npx tauri dev      # modo desarrollo
npx tauri build    # instalador en src-tauri/target/release/bundle/nsis/
cargo test --manifest-path core/Cargo.toml   # pruebas del núcleo
```

## Licencia

MIT
