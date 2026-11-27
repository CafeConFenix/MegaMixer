# Contributing to Mega Mixer

Thanks for helping! Bug reports, translations and pull requests are all welcome, in English or Spanish.

## Project layout

- `core/` — pure Rust logic with no Windows dependencies (patch bay, routing plans, gain, GoXLR and MIDI parsing). Runs and tests on any OS.
- `src-tauri/` — the Windows app: WASAPI audio, per-app output, GoXLR and MIDI clients, tray and settings.
- `ui/` — the interface in plain HTML, CSS and JavaScript, no build step.

## Workflow

1. Fork the repository and create a branch.
2. For logic changes, add or update a test in `core/tests/` first, then make it pass:
   ```bash
   cargo test --manifest-path core/Cargo.toml
   ```
3. For interface changes, open `ui/index.html` in a browser; it runs with sample data. Check the scenarios `?scenario=basic`, `?scenario=empty` and both languages (`?lang=en`, `?lang=es`).
4. Format Rust code with `cargo fmt` (see `rustfmt.toml`).
5. Open a pull request. GitHub Actions runs the tests and builds the x64 and ARM64 installers.

## Adding a language

1. In `ui/i18n.js`, copy the `en` block, change its key to the language code (e.g. `fr`) and translate every value. Keep the `{n}`, `{s}`, `{o}` placeholders.
2. Add the tray menu texts to `tray_texts` in `src-tauri/src/main.rs`, and map the Windows language in `windows_language` so it's picked automatically.
3. Optionally add the language to `bundle.windows.nsis.languages` in `src-tauri/tauri.conf.json` so the installer speaks it too.

## Reporting audio problems

Please include your Windows version (`winver`), the audio devices involved and the end of `%APPDATA%\MegaMixer\mega-mixer.log`.
