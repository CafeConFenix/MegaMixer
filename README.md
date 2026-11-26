# Mega Mixer

Enrutador de audio por programa para Windows 11 (y Windows 10 2004 o posterior).

- Manda el sonido de cada programa o juego a la salida que quieras, o a **2 o 3 salidas a la vez**.
- Un fader por programa, **con boost hasta el 200 %** (por ejemplo, para Discord cuando alguien habla bajito).
- El **micrófono** es un canal más: lo conectas a una salida y pulsas *Escuchar* para monitorizarte.
- **Patch bay**: arrastra un cable de un programa a una salida para conectarlo y pulsa el cable para quitarlo.
- **Integración con la GoXLR** a través de GoXLR Utility: los faders físicos y los de Mega Mixer se mueven a la vez, y puedes hacer que un fader de la GoXLR controle cualquier programa o salida.
- Arranca con Windows, escondido en la bandeja, y gasta muy poco (está hecho en Rust).

## Instalación

1. Descarga `Mega Mixer_x.y.z_x64-setup.exe` de la página **Releases** del repositorio.
2. Ejecútalo. Se instala solo para tu usuario y no pide permisos de administrador.
3. La primera vez se abre la ventana. A partir de ahí arranca con Windows en la bandeja (junto al reloj).

Para abrirlo, haz clic en el icono de la bandeja. La **X** de la ventana solo la esconde; para cerrarlo del todo, usa **Salir** en el menú de la bandeja o en Ajustes.

## Uso

- **Conectar:** arrastra desde el punto de abajo de un programa hasta una salida. También puedes pulsar el programa y luego la salida.
- **Desconectar:** pulsa el cable (se pone rojo al pasar el ratón por encima). Si te equivocas, pulsa *Deshacer*.
- **Volumen:** arrastra el fader, usa la rueda del ratón o las flechas del teclado. Doble clic lo devuelve a 100 %.
- **Boost:** por encima de la marca de 100, el fader se pone naranja. Hay un limitador para que no distorsione.
- **Añadir salidas:** con el recuadro *Añadir salida*. La × de cada salida la quita junto con sus cables.
- **Programas nuevos:** la primera vez que suena un programa, se conecta a la salida predeterminada de Windows (donde ya sonaba).

## Boost y varias salidas: el dispositivo de aparcamiento

Windows deja elegir **una** salida por programa. Para el boost por encima de 100 % y para mandar un programa a varias salidas sin desfase, Mega Mixer captura el audio del programa y reproduce copias procesadas. El sonido original tiene que ir a algún sitio que no escuches: el **dispositivo de aparcamiento**.

1. Instala **VB-Cable** (gratis): <https://vb-audio.com/Cable/>
2. En Mega Mixer, abre Ajustes → *Boost y varias salidas* y elige **CABLE Input**.

Sin dispositivo de aparcamiento, Mega Mixer funciona en modo limitado: la primera salida suena directa (sin boost) y las demás reciben copias. La opción *Silenciar el original (experimental)* no necesita VB-Cable, pero depende de la versión de Windows. Si con ella no oyes nada, vuelve a VB-Cable.

Las copias tienen unos 20–30 ms de retardo. No se nota en música, juegos ni vídeo, pero si escuchas la misma fuente por dos salidas a la vez en la misma habitación, puede notarse un pequeño eco.

## GoXLR

Necesitas **GoXLR Utility** abierta (<https://github.com/GoXLR-on-Linux/goxlr-utility>). Mega Mixer se conecta sola a ella (`localhost:14564`) y reintenta cada 5 segundos si no la encuentra.

- Las salidas de la GoXLR (System, Game, Chat, Music, Sample) llevan la etiqueta **GoXLR**. Su fader en Mega Mixer **es** el fader de la GoXLR: si mueves uno, se mueve el otro.
- En Ajustes → GoXLR puedes asignar cualquier canal a un programa o salida. Por ejemplo, *Sample → Discord* hace que el fader físico de Sample controle el volumen de Discord.

## Problemas

- **Un programa se ha quedado sin sonido** después de cerrar Mega Mixer a la fuerza o desinstalarlo: abre el menú de la bandeja → *Restablecer salidas de Windows*, o ve a Configuración de Windows → Sistema → Sonido → Mezclador de volumen → *Restablecer*.
- **Registro de errores:** `%APPDATA%\MegaMixer\mega-mixer.log`
- **Ajustes guardados:** `%APPDATA%\MegaMixer\config.json` (si lo borras, Mega Mixer empieza de cero).

## Cómo funciona

| Parte | Qué hace |
|---|---|
| `core/` | Lógica pura con pruebas: patch bay, reglas de ruta, ganancia y limitador, cola de audio, utilidades de la GoXLR. |
| `src-tauri/src/win/` | Audio de Windows: dispositivos, sesiones por programa, salida por programa (la misma función que el Mezclador de volumen de Windows) y captura por proceso (*process loopback*). |
| `src-tauri/src/engine.rs` | Cada medio segundo aplica el patch bay; unas 15 veces por segundo lee los medidores. |
| `src-tauri/src/goxlr.rs` | Cliente WebSocket de GoXLR Utility. |
| `ui/` | La interfaz (HTML, CSS y JavaScript sin librerías). Si abres `ui/index.html` en un navegador, funciona con datos de ejemplo. |

Para cada programa, el motor elige la forma más barata:

- **Directo:** una salida y volumen ≤ 100 %. Windows hace todo y Mega Mixer no gasta CPU.
- **Motor:** boost o varias salidas con dispositivo de aparcamiento. Se captura el programa y se reproduce en cada salida con ganancia y limitador.
- **Híbrido:** varias salidas sin aparcamiento. La primera salida suena directa y el resto son copias.

## Compilar

Lo hace GitHub Actions solo (`.github/workflows/build.yml`) en cada subida a `main`. Para publicar una versión, crea una etiqueta:

```bash
git tag v0.1.0
git push origin v0.1.0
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
