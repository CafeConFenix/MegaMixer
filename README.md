<p align="center"><img src="docs/media/banner.png" alt="Mega Mixer: per-app audio router for Windows" width="100%"></p>

<p align="center">
  <a href="../../releases/latest"><img alt="Download" src="https://img.shields.io/badge/download-latest%20release-5aa9ff"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-5aa9ff">
  <img alt="x64 and ARM64" src="https://img.shields.io/badge/arch-x64%20%7C%20ARM64-b48cff">
  <img alt="MIT license" src="https://img.shields.io/badge/license-MIT-5fd6a8">
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

A lightweight per-app audio router and mixer for Windows 11 and Windows 10.

<p align="center"><img src="docs/media/hero.png" alt="Mega Mixer window: a fader for every app and output, and a patch bay with cables from apps to outputs" width="820"></p>

- Send each app or game to the output you want, or to **2 or 3 outputs at once**.
- One fader per app, **with boost up to 200% (about +12 dB)** (handy for Discord when someone talks quietly). The curve follows your ears: 50% sounds about half as loud.
- The **microphone** is just another channel: patch it to an output and press *Listen* to monitor yourself.
- **Microphone noise suppression** (RNNoise) and a **noise gate**, built in and free.
- **Scenes**: save every cable and volume as *Gaming*, *Streaming*… and switch from the tray or a hotkey.
- **Global hotkeys** that work inside games: mute, volume up/down, switch scene, show the window.
- **Compact view** that keeps just the faders, and the real icon of every app.
- **Patch bay**: drag a cable from an app to an output to connect it; click a cable to set its **own level** or remove it.
- Works with **any sound hardware**: onboard audio, USB headsets, Bluetooth, HDMI/TV, audio interfaces, virtual cables. Plug something in and it shows up; unplug it and its apps fall back to the Windows default output until it returns.
- **MIDI controllers** of any brand (nanoKONTROL, X-Touch Mini, MIDImix…) can drive faders and mutes with *Learn*.
- **GoXLR integration** through GoXLR Utility: physical and on-screen faders move together.
- English and Spanish, following your Windows language (changeable in Settings).
- Starts with Windows, hidden in the tray, and uses very little CPU and memory (written in Rust). It tells you when a new version is out.

## See it in action

<p align="center"><b>Patch any app to up to 3 outputs</b><br><img src="docs/media/patch-bay.gif" alt="Dragging a cable from Cyberpunk 2077 to the TV, then clicking a cable to remove it" width="820"></p>

<p align="center"><b>Boost quiet voices past 100%</b><br><img src="docs/media/boost.gif" alt="Raising Discord's fader above 100% into the orange boost zone" width="420"></p>

<p align="center"><b>Map any MIDI controller with Learn</b><br><img src="docs/media/midi-learn.gif" alt="Pressing Learn and assigning a controller fader to Spotify" width="560"></p>

<p align="center"><b>Works with any hardware, even none</b><br><img src="docs/media/laptop.png" alt="Mega Mixer on a regular laptop with speakers and the built-in microphone" width="640"></p>

## Install

1. Download the installer from the repository's **Releases** page:
   - `Mega Mixer_x.y.z_x64-setup.exe` for most PCs (Intel/AMD);
   - `Mega Mixer_x.y.z_arm64-setup.exe` for ARM laptops (Snapdragon / Copilot+ PCs).
2. Run it. It installs for your user only and doesn't need administrator rights.
3. The window opens the first time. After that it starts with Windows in the tray (next to the clock).

Click the tray icon to open it. The window's **X** only hides it; to quit completely, use **Quit** in the tray menu or in Settings.

### Requirements

| Windows | What works |
|---|---|
| Windows 11, Windows 10 2004 (May 2020) or later | Everything. |
| Windows 10 1803 – 1909 | Per-app outputs, volumes and the microphone. Boost and multiple outputs need app capture, which these versions don't have; Mega Mixer tells you instead of failing silently. |
| Older | Volumes and the microphone only. |

No sound card? Mega Mixer still runs: it shows what to plug in and picks the device up the moment it appears.

<p align="center"><img src="docs/media/no-sound-card.png" alt="Mega Mixer with no audio devices, explaining what to plug in" width="640"></p>

## Usage

- **Connect:** drag from the dot under an app to an output. Or click the app, then the output (keyboard: Enter on the app, then Enter on the output).
- **Cable level:** click a cable to set how much of that app goes to that output (for example Spotify at 100% in the stream cable but 30% in your headphones). Double-click the slider to reset it. The app's fader still controls all of its outputs.
- **Disconnect:** click the cable, then *Remove cable* (or the output's × to remove it with all its cables). Made a mistake? Press *Undo*.
- **Volume:** drag the fader, use the mouse wheel or the arrow keys (Shift for bigger steps). Double-click returns it to 100%.
- **Boost:** above the 100 mark the fader turns orange. A limiter keeps it from distorting.
- **Add outputs:** with the *Add output* box. The × on an output removes it along with its cables.
- **New apps:** the first time an app plays, it is connected to the Windows default output (where it was already playing).

## Boost and multiple outputs: the parking device

Windows lets each app choose **one** output. To boost above 100% or send an app to several outputs in sync, Mega Mixer captures the app and plays processed copies. The original sound has to go somewhere you don't listen to: the **parking device**.

1. Install **VB-Cable** (free): <https://vb-audio.com/Cable/>
2. In Mega Mixer, open Settings → *Boost and multiple outputs* and pick **CABLE Input**. If Mega Mixer detects a virtual cable, it offers a one-click *Use it* button.

Without a parking device Mega Mixer runs in limited mode: the first output plays directly (no boost) and the others get copies. *Mute the original (experimental)* needs no VB-Cable but depends on your Windows version; if you hear nothing, switch back to VB-Cable.

Copies have about 20–30 ms of delay. You won't notice it in music, games or video, but hearing the same source from two outputs in the same room may give a slight echo.

## MIDI controllers

<img src="docs/media/settings.png" alt="Settings: language, startup, microphone, boost, MIDI controllers and GoXLR" width="380" align="right">

1. Settings → *MIDI controllers* → turn on *Use MIDI controllers*.
2. Choose what to control (an app, the microphone or an output) and what it does (*Volume* for faders/knobs, *Mute* for buttons).
3. Press **Learn** and move the fader or press the button. Done.

A fader at the top equals 100% (use the on-screen fader for boost). On Windows a MIDI port can only be open in one program at a time, so Mega Mixer only opens your controllers while you have assignments or are learning one; otherwise they stay free for your DAW.

## Scenes and hotkeys

- **Scenes:** set things up the way you like, then *Scenes* → *Save current as scene…*. A scene stores cables, volumes, mutes and the mic monitor. Apply it from the *Scenes* button, the tray menu or a hotkey.
- **Hotkeys:** Settings → *Hotkeys*. Choose the action and the target, press **Record** and press the combination (it needs Ctrl, Alt, Shift or Win, or an F key). They work in all of Windows, including fullscreen games.

## Reordering

Drag the grip (⋮⋮) on any app or output, in the faders or in the patch bay, to put them in the order you like (keyboard: focus the grip and press the left/right arrows). The order is saved.

## VST3 effects

Press **FX** under any app or the microphone to add VST3 effects (EQ, compressor, reverb…), or click a cable and choose *Effects on this cable…* to affect only that app → output path. Plugins run top to bottom before the fader (type in the search box to find one by name); use *Open controls* to tweak a plugin in its own window. Settings are saved and restored.

- Apps with effects work best with a [parking device](#boost-and-multiple-outputs-the-parking-device); without one, Mega Mixer mutes the app's own session and plays the processed copy. The microphone is only heard with *Listen* on.
- Only VST3 effects (no VST2, no instruments). Standard VST3 folders are scanned; you can add more.
- Windows on ARM cannot load x64 plugins. Plugins run inside Mega Mixer, so a plugin that crashes natively can take the app down (one that keeps erroring is switched off automatically).
- There is no master chain per output: put the effect on each cable instead.

## Microphone: noise suppression and gate

Settings → *Microphone* → *Noise suppression* removes keyboard, fan and background noise with RNNoise; *Noise gate* silences the mic between words. They apply to the mic as Mega Mixer routes it: to your monitor and to whatever output you patch it to. To use the clean mic in Discord or OBS, patch the microphone to a virtual cable **other than the parking one** (for example VB-Cable's *CABLE-A*, or VoiceMeeter) and pick that cable's output as the microphone in Discord.

## GoXLR

You need **GoXLR Utility** running (<https://github.com/GoXLR-on-Linux/goxlr-utility>). Mega Mixer connects to it automatically (`localhost:14564`) and retries every 5 seconds. Without a GoXLR this section simply does nothing.

- GoXLR outputs (System, Game, Chat, Music, Sample) are tagged **GoXLR**. Their fader in Mega Mixer **is** the GoXLR fader: move one and the other follows.
- In Settings → GoXLR you can assign any channel to an app or output. For example, *Sample → Discord* makes the physical Sample fader control Discord.

## Troubleshooting

- **An app has no sound** after force-closing or uninstalling Mega Mixer: tray menu → *Reset Windows outputs*, or Windows Settings → System → Sound → Volume mixer → *Reset*.
- **"Couldn't copy audio"**: another app may be using that output in exclusive mode (some games and DAWs do). Turn off *Allow applications to take exclusive control* in the device's Windows sound properties.
- **Reporting a bug:** Settings → *Copy diagnostics*, then *Report a problem* and paste it. It includes the version, Windows build, devices and recent log lines, and nothing personal.
- **Windows SmartScreen** says "Windows protected your PC": the installer isn't code-signed yet. Click *More info* → *Run anyway*. See [docs/code-signing.md](docs/code-signing.md).
- **Log:** `%APPDATA%\MegaMixer\mega-mixer.log`
- **Saved settings:** `%APPDATA%\MegaMixer\config.json` (delete it to start from scratch).

## How it works

| Part | What it does |
|---|---|
| `core/` | Pure logic with tests: patch bay, routing rules, gain and limiter, audio queue, GoXLR and MIDI parsing. |
| `src-tauri/src/win/` | Windows audio: devices, per-app sessions, per-app output (the same mechanism as the Windows volume mixer) and per-process capture (*process loopback*). |
| `src-tauri/src/engine.rs` | Applies the patch bay about twice a second and reads the meters about 15 times a second; re-detects devices every 3 seconds. |
| `src-tauri/src/goxlr.rs`, `midi.rs` | GoXLR Utility WebSocket client and MIDI input. |
| `ui/` | The interface (plain HTML, CSS and JavaScript). Open `ui/index.html` in a browser to try it with sample data: add `?scenario=basic` (a laptop), `?scenario=empty` (no sound card) or `?lang=en` / `?lang=es`. |

For each app the engine picks the cheapest way:

- **Direct:** one output and volume ≤ 100%. Windows does everything; Mega Mixer uses no CPU.
- **Engine:** boost or several outputs with a parking device. The app is captured and played on each output with gain and a limiter.
- **Hybrid:** several outputs without parking. The first output plays directly; the rest are copies.
- **Fallback:** the app's outputs are unplugged, so it plays on the Windows default output until they come back.

## Translating

All interface text lives in `ui/i18n.js`. Copy the `en` block, change its key (for example `fr`) and translate the values; it will appear in Settings → Language. The tray menu items are in `tray_texts` in `src-tauri/src/main.rs`.

## Building

GitHub Actions does it on every push to `main` (`.github/workflows/build.yml`), producing x64 and ARM64 installers. To publish a release, push a tag:

```bash
git tag v0.3.7
git push origin v0.3.7
```

Locally (you need Rust and Node.js):

```bash
npm install
npx tauri dev      # development mode
npx tauri build    # installer in src-tauri/target/release/bundle/nsis/
cargo test --manifest-path core/Cargo.toml   # core tests
```

## License

MIT
