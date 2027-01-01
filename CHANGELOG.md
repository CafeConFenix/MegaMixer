# Changelog

## 0.3.9

- New: Mega Mixer now reads the mute button of each GoXLR fader. If a GoXLR channel that has apps routed to it (Game, Music...) is muted on the mixer, a warning says so. Before, it could look perfectly routed and be silent because the channel was muted on the hardware.
- The log now records the routing (plan, output Windows really uses, session volume and mute, and whether the app is making sound) every time it changes, including when sound starts or stops. Useful when you can't open the window while a game is running.

## 0.3.8

- Fix: volume and mute are now checked against the real state of each audio session in Windows instead of a remembered value. A session that appears on a new device (for example when an app is moved to a GoXLR channel) used to keep an old muted or low state because Mega Mixer thought it had already set it.
- Fix: if Windows forgets which output an app was sent to (the app reopens its sound, the GoXLR reconnects), Mega Mixer notices within a few seconds and sets it again.
- Fix: Windows refused to change the output of the "System sounds" session (pid 0) and Mega Mixer retried it hundreds of times per second, filling the log. It is now skipped, and any app Windows refuses is left alone for 30 seconds before trying again.
- The diagnostics report now has a "Routing" section: for every app, the plan, the output Mega Mixer asked for, the output Windows actually uses, and the session volume and mute, plus the GoXLR fader values.

## 0.3.7

- Fix: Mega Mixer closed itself while loading the saved plugins at startup (amber dot), and then came back with them switched off. All plugins were loading at the same time; several at once (especially Waves plugins, which share one shell) can crash. They now load strictly one after another with a short pause between them, the same way as when you add them by hand.

## 0.3.6

- Fix: an app with VST effects and a single output (for example Spotify → a GoXLR channel) could end up silent. Without a parking device chosen, Mega Mixer now uses a virtual cable it finds (VB-Cable, Voicemeeter...) to park the original, which is reliable; muting the original session is only the last resort.
- Plugins at startup: plugins that an old safe mode left switched off are switched on once, so every saved plugin loads in the background by itself and becomes active as soon as it is ready. The FX button shows a small dot: green = loaded and active, amber = loading, red = a plugin failed, grey = switched off.

## 0.3.5

- Start with Windows, second route: besides the registry entry, a shortcut is kept in your Startup folder (and removed if you turn "Start with Windows" off), so if one of the two is blocked the other still launches the app. The startup launch no longer opens the window if both fire at once. The log now records how the app was launched, to help find out if it ever fails again.

## 0.3.4

- Start with Windows, made robust: the startup entry is registered again at every launch (it survives updates and folder changes), and if Windows has it marked as disabled in Task Manager → Startup, it is switched back on.
- VST plugins at startup: saved plugins load by themselves a few seconds after the app starts (so Windows and the Waves/iZotope licence services are up) and a plugin that fails to load is retried automatically (after 20 s, 40 s, 80 s, then every 2 min) instead of staying broken. Plugins you left active are active as soon as they finish loading.
- After an abrupt close, plugins are held off for that session only; your saved on/off choices are no longer overwritten, so the next normal start loads them again. Plugins that an earlier version left switched off need to be turned on once.

## 0.3.3

- Fix: VST plugins were switched off at every PC start. Shutting down or restarting Windows kills the app without a clean exit, and the safe mode took that for a crash. It now only counts when the previous run ended abruptly during the same Windows session. If your plugins are still switched off from before, turn them on once and they will stay on.
- Fix: an unexpected internal error while routing audio no longer closes the app or leaves the routing dead. The failing capture or output is retried, the audio engine restarts itself, and a poisoned lock can no longer take the whole app down.
- Internal errors are now written to the log (Settings → Diagnostics) with file and line, to make problems easy to report.

## 0.3.2

- Fix: the "Effects on this cable…" button in the cable menu showed a missing-text key.
- Cleanup: less work in the audio engine when no plugins are configured, plugin chains for a route are only built when it starts, and small code tidy-ups.

## 0.3.1

- Fix: dragging apps and outputs to reorder them showed a "not allowed" cursor and did nothing in the installed app. Reordering now uses plain pointer dragging instead of the browser's drag and drop.

## 0.3.0

- Reorder apps and outputs: drag the grip (⋮⋮) on a strip or a patch bay node, or focus it and press the left/right arrow keys. The order is saved and is the same in the faders and in the patch bay.
- Search by name (and vendor) in the VST3 plugin list; press Enter or double-click to add.

## 0.2.9

- Safe mode for VST: if Mega Mixer did not close cleanly last time (a plugin crashed it), every plugin starts switched off and is not loaded; turn them back on one by one. The first start after this update also starts with plugins off. Plugins that are switched off are no longer loaded, which also saves memory.

## 0.2.8

- Fix: "plugin not loaded" when opening a plugin's controls after changing its chain (bypass, adding or reordering plugins). Only plugins that are really removed are retired now.

## 0.2.7

- Fix: Mega Mixer froze and closed when removing a VST plugin. Third-party plugins often hang or crash when they are destroyed, so a removed plugin is now closed, stopped and left parked in the background (a little memory is kept until you quit) instead of being unloaded.

## 0.2.6

- Fix: effects added to an app that was already being copied by Mega Mixer (several outputs, boost) never received audio ("No audio reaching it"), because the running copy kept its own empty plugin chain. Chains are now shared from the start.

## 0.2.5

- Fix: plugins failed with "plugin takes too long to load". All plugins used to share one control thread, so one slow or stuck plugin (Waves shells, Ozone, licence checks) blocked every other one. Each plugin now has its own thread, and the load timeout is 120 s.

## 0.2.4

- VST diagnostics: each plugin now shows whether audio reaches it, whether it changes it, or whether its window is holding up the audio, and the dialog warns when the app/mic is not going through Mega Mixer.

## 0.2.3

- Fix: Mega Mixer closed when removing a VST plugin. Plugins are now destroyed on the thread that created them.

## 0.2.2

- Fix: effects on an app were not audible unless a parking device was set. Without one, Mega Mixer now mutes the app's own session and plays the processed copy, so VST effects work without VB-Cable.

## 0.2.1

- Fix: adding a VST3 effect did nothing in the installed app (the plugin id was sent with the wrong name). Errors opening or loading a plugin are now shown instead of staying silent.

## 0.2.0

- VST3 effects: add plugins to any app, to the microphone, or to a single cable (app → output). Press **FX** on a strip, or click a cable and choose "Effects on this cable…". Plugins run in order, open their own window to tweak, keep their settings, can be bypassed, and are switched off automatically if they keep failing.
- Apps with effects need a parking device (like boost); the microphone does not. Effects on every source feeding one output (a master chain per output) are not included: use the cable chains.
- Limits: VST3 only (no VST2, no instruments); on Windows ARM, x64 plugins cannot be loaded; a plugin that crashes natively can close Mega Mixer.

## 0.1.2

- Lower resource use: the window is destroyed when closed (the WebView2 no longer stays in memory while the app sits in the tray) and created again on demand; with the window hidden the engine stops metering and checks apps every 0.5 s; device and process lookups are cached; meters are only sent when they change; the GoXLR and MIDI threads wake up far less often; the update check is cached for 6 hours.

- Per-cable level: click a cable to set how much of an app goes to each output (e.g. loud on the stream cable, quiet in your headphones). Saved in scenes too.

## 0.1.1

- Scenes: save cables, volumes, mutes and mic monitor, and switch from the window, the tray or a hotkey.
- Global hotkeys (work inside games): mute, volume up/down, switch scene, show/hide the window.
- Microphone noise suppression (RNNoise) and noise gate.
- Compact view with just the faders.
- Real app icons taken from each program's .exe.
- Volume curve that matches hearing: 50% ≈ half as loud (−10 dB); boost tops out at +12 dB. The fader tooltip shows dB.
- Clock-drift compensation for copies to other outputs: no more occasional clicks on long sessions.
- VB-Cable setup assistant the first time you push a fader past 100%, and a one-click "try without VB-Cable".
- Update notice when a new release is out (can be turned off in Settings).
- "Copy diagnostics" and "Report a problem" in Settings.

## 0.1.0

- Per-app routing to 1, 2 or 3 outputs with a drag-and-drop patch bay.
- Faders per app with boost up to 200% and a soft limiter.
- Microphone as a patchable channel with on-demand monitoring.
- Works with any sound hardware, including none: devices appear and disappear live, and apps fall back to the Windows default output while their outputs are unplugged.
- MIDI controller support with Learn.
- GoXLR Utility integration.
- English and Spanish interface and installer.
- x64 and ARM64 installers.
