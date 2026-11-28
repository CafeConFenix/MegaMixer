const { chromium } = require('playwright');
const fs = require('fs'), { execSync } = require('child_process');
const OUT = require('path').resolve(__dirname, '../../docs/media') + '/';
const TMP = require('os').tmpdir() + '/mega-mixer-frames/';
const URL = 'file://' + require('path').resolve(__dirname, '../../ui/index.html');
const lang = process.argv[2] || 'en';
const sfx = lang === 'en' ? '' : '.' + lang;

const CURSOR = `
  const c=document.createElement('div');c.id='fakecur';
  c.innerHTML='<svg width="22" height="22" viewBox="0 0 24 24"><path d="M4 2l16 10-7 1.5L9.5 21z" fill="#fff" stroke="#000" stroke-width="1.5" stroke-linejoin="round"/></svg>';
  Object.assign(c.style,{position:'fixed',left:'-50px',top:'-50px',zIndex:99999,pointerEvents:'none',filter:'drop-shadow(0 2px 3px #0008)'});
  document.body.append(c);
  addEventListener('pointermove',e=>{c.style.left=e.clientX-3+'px';c.style.top=e.clientY-2+'px'},true);
  addEventListener('pointerdown',()=>c.style.transform='scale(.85)',true);
  addEventListener('pointerup',()=>c.style.transform='',true);`;

async function page(b, q, vp = { width: 1180, height: 1180 }, scale = 2) {
  const p = await b.newPage({ viewport: vp, deviceScaleFactor: scale });
  await p.goto(`${URL}?lang=${lang}${q ? '&' + q : ''}`);
  await p.addStyleTag({ content: '.toast{transition:none}' });
  await p.evaluate(CURSOR);
  await p.waitForTimeout(300);
  if (await p.locator('.warn .btn').count()) { await p.click('.warn .btn'); await p.evaluate(() => { const c = document.getElementById('fakecur'); c.style.left = c.style.top = '-50px'; }); }
  await p.waitForTimeout(500);
  return p;
}

// Graba fotogramas de una zona mientras se ejecuta una acción y los convierte en GIF.
async function gif(p, clip, name, action, fps = 15) {
  fs.rmSync(TMP, { recursive: true, force: true }); fs.mkdirSync(TMP, { recursive: true });
  let i = 0, run = true;
  const rec = (async () => {
    while (run) {
      const t0 = Date.now();
      await p.screenshot({ path: `${TMP}${String(i++).padStart(4, '0')}.png`, clip });
      const wait = 1000 / fps - (Date.now() - t0);
      if (wait > 0) await p.waitForTimeout(wait);
    }
  })();
  await action();
  run = false; await rec;
  const w = Math.round(Math.min(clip.width, 900));
  execSync(`ffmpeg -y -loglevel error -framerate ${fps} -i ${TMP}%04d.png -vf "scale=${w}:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=192:stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle" -loop 0 ${OUT}${name}${sfx}.gif`);
  console.log(name, i, 'frames', (fs.statSync(`${OUT}${name}${sfx}.gif`).size / 1024 | 0) + 'KB');
}
const box = async (p, sel) => p.locator(sel).first().boundingBox();
const center = b => [b.x + b.width / 2, b.y + b.height / 2];
async function glide(p, from, to, steps = 18, pause = 40) {
  for (let k = 1; k <= steps; k++) {
    const t = k / steps, e = t < .5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
    await p.mouse.move(from[0] + (to[0] - from[0]) * e, from[1] + (to[1] - from[1]) * e);
    await p.waitForTimeout(pause);
  }
}

(async () => {
  const b = await chromium.launch();

  // 1. Portada: ventana completa.
  let p = await page(b, '');
  const hgt = await p.evaluate(() => document.querySelector('.win').scrollHeight);
  await p.setViewportSize({ width: 1180, height: hgt });
  await p.waitForTimeout(800);
  await p.screenshot({ path: `${OUT}hero${sfx}.png` });
  await p.close();

  // 2. Patch bay: arrastrar un cable y quitar otro.
  p = await page(b, '', { width: 1180, height: 1180 }, 1);
  {
    const bay = await box(p, '.bay');
    const clip = { x: bay.x, y: bay.y, width: bay.width, height: bay.height };
    await gif(p, clip, 'patch-bay', async () => {
      const src = await box(p, '.node[data-src="app:cyberpunk2077.exe"]');
      const dst = await box(p, '.node[data-out="tv"]');
      const start = [src.x + src.width / 2, src.y + src.height - 6];
      await p.mouse.move(start[0] - 120, start[1] - 60); await p.waitForTimeout(500);
      await glide(p, [start[0] - 120, start[1] - 60], start, 12);
      await p.mouse.down(); await p.waitForTimeout(150);
      await glide(p, start, center(dst), 26, 45);
      await p.waitForTimeout(250); await p.mouse.up();
      await p.waitForTimeout(1300);
      // Pasar por encima de un cable (se pone rojo) y quitarlo.
      const pt = await p.evaluate(() => {
        const g = [...document.querySelectorAll('#cables g')].find(g => g.querySelector('title').textContent.startsWith('Chrome'));
        const path = g.querySelector('.hit'), L = path.getTotalLength(), q = path.getPointAtLength(L * .5);
        const r = document.querySelector('#stage').getBoundingClientRect();
        return [q.x + r.left, q.y + r.top];
      });
      await glide(p, center(dst), pt, 22);
      await p.waitForTimeout(900);
      await p.mouse.down(); await p.mouse.up();
      await p.waitForTimeout(1500);
    });
  }
  await p.close();

  // 3. Boost: subir Discord por encima de 100 %.
  p = await page(b, '', { width: 1180, height: 1180 }, 1);
  {
    const mx = await box(p, '.mixer');
    const clip = { x: mx.x, y: mx.y, width: 560, height: mx.height };
    await gif(p, clip, 'boost', async () => {
      const f = await box(p, '.strip:nth-child(2) .fader');
      const yFor = v => f.y + f.height - 6 - (f.height - 12) * v / 200;
      const x = f.x + f.width / 2;
      await p.mouse.move(x + 150, yFor(60)); await p.waitForTimeout(400);
      await glide(p, [x + 150, yFor(60)], [x, yFor(140)], 14);
      await p.mouse.down();
      await glide(p, [x, yFor(140)], [x, yFor(90)], 16, 45);
      await p.waitForTimeout(300);
      await glide(p, [x, yFor(90)], [x, yFor(185)], 28, 45);
      await p.waitForTimeout(500); await p.mouse.up();
      await p.waitForTimeout(1200);
    });
  }
  await p.close();

  // 4. MIDI: Learn.
  p = await page(b, '', { width: 1120, height: 1000 }, 1);
  {
    await p.click('#btnSettings'); await p.waitForTimeout(300);
    await p.evaluate(() => document.querySelector('#optMidi').closest('section').scrollIntoView({ block: 'start' }));
    await p.waitForTimeout(200);
    const sec = await p.locator('#optMidi').locator('xpath=ancestor::section').boundingBox();
    const clip = { x: sec.x - 22, y: sec.y - 10, width: sec.width + 44, height: 300 };
    await gif(p, clip, 'midi-learn', async () => {
      await p.selectOption('#midiTarget', 'app:spotify.exe'); await p.waitForTimeout(500);
      const l = await box(p, '#midiLearn');
      await glide(p, [l.x - 200, l.y + 80], center(l), 16);
      await p.waitForTimeout(300);
      await p.mouse.down(); await p.mouse.up();
      await p.waitForTimeout(2600);
    });
  }
  await p.close();

  // 5. Sin tarjeta de sonido.
  p = await page(b, 'scenario=empty', { width: 1120, height: 720 });
  await p.screenshot({ path: `${OUT}no-sound-card${sfx}.png` });
  await p.close();

  // 6. Portátil normal.
  p = await page(b, 'scenario=basic', { width: 1120, height: 1100 });
  await p.screenshot({ path: `${OUT}laptop${sfx}.png` });
  await p.close();

  // 7. Ajustes.
  p = await page(b, '', { width: 1120, height: 1000 });
  await p.click('#btnSettings'); await p.waitForTimeout(300);
  const dlg = await box(p, '#settings');
  await p.screenshot({ path: `${OUT}settings${sfx}.png`, clip: dlg });
  await p.close();

  await b.close();
})();
