# README screenshots and GIFs

These scripts regenerate everything in `docs/media/` from the interface's demo mode, so the images always match the real UI.

Requirements: Node.js, Playwright with Chromium (`npm i -D playwright && npx playwright install chromium`) and `ffmpeg` on the PATH.

```bash
node tools/screenshots/shots.js en   # screenshots and GIFs in English
node tools/screenshots/shots.js es   # the same in Spanish (*.es.png / *.es.gif)
node tools/screenshots/banner.js     # banner.png / banner.es.png (also the GitHub social preview)
```

Run `banner.js` after `shots.js`, since the banner uses `hero.png`.
