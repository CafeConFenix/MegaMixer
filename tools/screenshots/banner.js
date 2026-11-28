const { chromium } = require('playwright');
const M = require('path').resolve(__dirname, '../../docs/media') + '/';
const T = {
  en: { tag: 'Per-app audio router for Windows', h: 'Send every app to<br>the outputs you want.', chips: ['Drag-and-drop patch bay', 'Boost up to 200%', 'Mic monitoring', 'MIDI · GoXLR'] },
  es: { tag: 'Enrutador de audio por programa para Windows', h: 'Cada programa a<br>las salidas que quieras.', chips: ['Patch bay arrastrando', 'Boost hasta 200 %', 'Monitor de micro', 'MIDI · GoXLR'] }
};
(async () => {
  const b = await chromium.launch();
  for (const [lang, t] of Object.entries(T)) {
    const sfx = lang === 'en' ? '' : '.es';
    const p = await b.newPage({ viewport: { width: 1280, height: 640 }, deviceScaleFactor: 1 });
    require('fs').writeFileSync(require('os').tmpdir() + '/mega-mixer-banner.html', `<html><body style="margin:0">
    <div id="c" style="width:1280px;height:640px;position:relative;overflow:hidden;background:#111215;font-family:'Segoe UI',system-ui,sans-serif;color:#e9eaee">
      <div style="position:absolute;inset:0;background:radial-gradient(600px 400px at 85% 20%,#5aa9ff33,transparent 70%),radial-gradient(500px 380px at 70% 95%,#ff7eb62e,transparent 70%),radial-gradient(420px 300px at 10% 100%,#b48cff26,transparent 70%)"></div>
      <svg style="position:absolute;left:0;top:0" width="1280" height="640"><g fill="none" stroke-width="3" opacity=".22">
        <path d="M-20 560 C 220 560, 380 500, 640 500" stroke="#5aa9ff"/><path d="M-20 590 C 240 590, 400 550, 640 550" stroke="#b48cff"/><path d="M-20 620 C 260 620, 420 600, 640 600" stroke="#ff7eb6"/></g></svg>
      <div style="position:absolute;left:72px;top:92px;width:520px">
        <div style="display:flex;align-items:center;gap:16px">
          <img src="file://${require('path').resolve(__dirname, '../../src-tauri/icons/128x128.png')}" width="64" height="64" style="border-radius:14px">
          <div style="font-size:52px;font-weight:800;font-style:italic;letter-spacing:.03em">MEGA MIXER</div>
        </div>
        <div style="margin-top:14px;font-size:20px;color:#8d909b">${t.tag}</div>
        <div style="margin-top:34px;font-size:40px;font-weight:700;line-height:1.15">${t.h}</div>
        <div style="margin-top:34px;display:flex;flex-wrap:wrap;gap:10px">${t.chips.map((c, i) => `<span style="padding:8px 14px;border-radius:999px;font-size:16px;border:1px solid ${['#5aa9ff', '#ff9d4d', '#e0b04a', '#5fd6a8'][i]}66;background:${['#5aa9ff', '#ff9d4d', '#e0b04a', '#5fd6a8'][i]}1a">${c}</span>`).join('')}</div>
      </div>
      <img src="file://${M}hero${sfx}.png" style="position:absolute;left:660px;top:70px;width:760px;border-radius:16px;border:1px solid #30323a;box-shadow:0 30px 80px #000c,0 0 0 8px #ffffff08">
    </div></body></html>`);
    await p.goto('file://' + require('os').tmpdir() + '/mega-mixer-banner.html');
    await p.waitForTimeout(400);
    await p.locator('#c').screenshot({ path: `${M}banner${sfx}.png` });
    await p.close();
  }
  await b.close();
})();
