'use strict';
/* Mega Mixer: interfaz. Habla con el programa (Rust) mediante Tauri.
   Si se abre en un navegador normal, usa datos de ejemplo para poder probar la interfaz. */

const ICONS = {
  sys: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/></svg>',
  mic: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10a7 7 0 0 0 14 0M12 17v4M8 21h8"/></svg>',
  spk: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="5" y="2" width="14" height="20" rx="2"/><circle cx="12" cy="14" r="4"/><circle cx="12" cy="6" r="1" fill="currentColor"/></svg>',
  head: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1v-6h3zM3 19a2 2 0 0 0 2 2h1v-6H3z"/></svg>',
  tv: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="5" width="20" height="13" rx="2"/><path d="M8 21h8"/></svg>',
  bt: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="m7 7 10 10-5 5V2l5 5L7 17"/></svg>',
  mixer: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M6 3v18M12 3v18M18 3v18"/><rect x="3.5" y="13" width="5" height="3" rx="1" fill="currentColor"/><rect x="9.5" y="6" width="5" height="3" rx="1" fill="currentColor"/><rect x="15.5" y="10" width="5" height="3" rx="1" fill="currentColor"/></svg>',
  cable: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 12h4l2-4 4 8 2-4h4"/></svg>',
  plus: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 5v14M5 12h14"/></svg>',
  vol: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 5 6 9H2v6h4l5 4z"/><path d="M15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"/></svg>',
  mute: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 5 6 9H2v6h4l5 4z"/><path d="m22 9-6 6M16 9l6 6"/></svg>',
  ear: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1v-6h3zM3 19a2 2 0 0 0 2 2h1v-6H3z"/></svg>'
};
const OUT_COLORS = ['var(--out-a)', 'var(--out-b)', 'var(--out-c)', 'var(--out-d)'];
const MAX_PER_SOURCE = 3;
const METER_STEPS = 18;
const $ = s => document.querySelector(s);
const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

/* ---------- conexión con el programa ---------- */
const T = window.__TAURI__;
const api = T ? {
  call: (cmd, args) => T.core.invoke(cmd, args),
  on: (ev, fn) => T.event.listen(ev, e => fn(e.payload)),
  win: () => T.window.getCurrentWindow()
} : demoApi();

let S = null;          // última foto del estado
let busy = 0;          // >0 mientras se arrastra algo: no repintar
let pending = false;   // llegó un estado mientras se arrastraba

function setState(snap) {
  S = snap;
  if (busy) { pending = true; return; }
  render();
}
function release() {
  busy = Math.max(0, busy - 1);
  if (!busy && pending) { pending = false; render(); }
}

/* ---------- utilidades ---------- */
const outIndex = id => S.outputs.findIndex(o => o.id === id);
const outColor = id => OUT_COLORS[Math.max(0, outIndex(id)) % OUT_COLORS.length];
const source = key => S.sources.find(s => s.key === key);
const output = id => S.outputs.find(o => o.id === id);
const has = (k, o) => S.links.some(l => l[0] === k && l[1] === o);
const outputsOf = k => S.links.filter(l => l[0] === k).map(l => l[1]);
const isLive = k => !(k === 'mic' && !S.monitor);

function hue(str) { let h = 0; for (const c of str) h = (h * 31 + c.charCodeAt(0)) >>> 0; return h % 360; }
function sourceIcon(s, big) {
  if (s.kind === 'mic') return { html: ICONS.mic, bg: '#8a6a1c' };
  if (s.kind === 'system') return { html: ICONS.sys, bg: '#4a4d57' };
  return { html: `<span class="letter">${esc((s.name[0] || '?').toUpperCase())}</span>`, bg: `hsl(${hue(s.key)} 45% 38%)` };
}
function outputIcon(o) {
  const n = o.name.toLowerCase();
  if (o.goxlr) return ICONS.mixer;
  if (/auricular|headphone|headset|cascos/.test(n)) return ICONS.head;
  if (/hdmi|tv|display|monitor|nvidia|amd high/.test(n)) return ICONS.tv;
  if (/bluetooth|jbl|airpods|bose|sony/.test(n)) return ICONS.bt;
  if (/cable|virtual|voicemeeter/.test(n)) return ICONS.cable;
  return ICONS.spk;
}
function shortDevice(name) { const m = name.match(/\(([^)]+)\)\s*$/); return m ? m[1] : ''; }
function shortName(name) { return name.replace(/\s*\([^)]*\)\s*$/, '') || name; }

function throttle(fn, ms) {
  let last = 0, timer = null, lastArgs;
  return (...a) => {
    lastArgs = a;
    const now = Date.now();
    if (now - last >= ms) { last = now; fn(...a); }
    else if (!timer) timer = setTimeout(() => { timer = null; last = Date.now(); fn(...lastArgs); }, ms - (now - last));
  };
}
const sendVolume = {};
function volumeSender(target) {
  return sendVolume[target] ||= throttle(v => api.call('set_volume', { target, value: v }), 40);
}

/* ---------- consola de faders ---------- */
const meterEls = new Map();

function fader(obj, max, color, target, onChange) {
  const el = document.createElement('div');
  el.className = 'fader'; el.tabIndex = 0; el.setAttribute('role', 'slider');
  el.setAttribute('aria-valuemin', '0'); el.setAttribute('aria-valuemax', max);
  el.setAttribute('aria-label', 'Volumen');
  el.style.setProperty('--c', color);
  el.innerHTML = '<div class="ticks"></div><div class="track"><div class="fill"></div></div>' +
    (max > 100 ? `<div class="detent" style="bottom:calc(6px + (100% - 12px) * ${100 / max})"><span>100</span></div>` : '') +
    '<div class="thumb"></div>';
  const paint = () => {
    el.querySelector('.thumb').style.bottom = `calc(6px + (100% - 12px) * ${obj.vol / max})`;
    const fl = el.querySelector('.fill');
    fl.style.height = (obj.vol / max * 100) + '%';
    fl.classList.toggle('boost', obj.vol > 100);
    if (obj.vol > 100) fl.style.setProperty('--split', (100 / obj.vol * 100) + '%');
    el.setAttribute('aria-valuenow', obj.vol);
    el.setAttribute('aria-valuetext', obj.vol + ' %');
    onChange(obj.vol);
  };
  const set = v => {
    v = Math.round(v);
    if (max > 100 && Math.abs(v - 100) <= 3) v = 100; // enganche en 100 %
    v = Math.max(0, Math.min(max, v));
    if (v === obj.vol) return;
    obj.vol = v; paint(); volumeSender(target)(v);
  };
  const fromY = y => { const r = el.getBoundingClientRect(); set((r.bottom - 6 - y) / (r.height - 12) * max); };
  el.addEventListener('pointerdown', e => { busy++; el.setPointerCapture(e.pointerId); fromY(e.clientY); });
  el.addEventListener('pointermove', e => { if (el.hasPointerCapture(e.pointerId)) fromY(e.clientY); });
  const end = e => { if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId); release(); };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('dblclick', () => set(100));
  const hold = () => { busy++; setTimeout(release, 600); };
  el.addEventListener('wheel', e => { e.preventDefault(); hold(); set(obj.vol + (e.deltaY < 0 ? 2 : -2)); }, { passive: false });
  el.addEventListener('keydown', e => {
    if (e.key.startsWith('Arrow') || e.key === 'Home' || e.key === 'End') hold();
    const st = e.shiftKey ? 10 : 2;
    if (e.key === 'ArrowUp' || e.key === 'ArrowRight') { set(obj.vol + st); e.preventDefault(); }
    if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') { set(obj.vol - st); e.preventDefault(); }
    if (e.key === 'Home') { set(0); e.preventDefault(); }
    if (e.key === 'End') { set(max); e.preventDefault(); }
  });
  requestAnimationFrame(paint);
  return el;
}

function strip({ key, target, name, sub, icon, iconBg, color, vol, max, mute, master, gx, gone, isMic }) {
  const obj = { vol };
  const s = document.createElement('div');
  s.className = 'strip' + (master ? ' master' : '') + (gone ? ' gone' : '');
  const iconHtml = master
    ? `<span class="appicon" style="color:${color}">${icon}</span>`
    : `<span class="appicon" style="background:${iconBg}">${icon}</span>`;
  s.innerHTML = `<div class="strip-name">${iconHtml}<span title="${esc(name)}">${esc(name)}</span></div>
    <div class="strip-sub" title="${esc(sub)}">${gx ? `<span class="gx">GoXLR</span> ` : ''}${esc(sub)}</div>
    <div class="pct"></div><div class="fwrap"></div><div class="dests"></div>`;
  const pct = s.querySelector('.pct');
  const f = fader(obj, max, color, target, v => {
    pct.textContent = v + ' %';
    pct.classList.toggle('boost', v > 100);
    pct.title = v > 100 ? `Boost: +${v - 100} %` : '';
  });
  const m = document.createElement('div');
  m.className = 'meter'; m.style.setProperty('--c', color);
  m.innerHTML = '<i></i>'.repeat(METER_STEPS);
  s.querySelector('.fwrap').append(f, m);
  meterEls.set(master ? 'out:' + key : key, m);

  const b = document.createElement('button');
  b.className = 'mute';
  let muted = mute;
  const paintMute = () => {
    b.setAttribute('aria-pressed', muted);
    b.innerHTML = muted ? ICONS.mute : ICONS.vol;
    b.setAttribute('aria-label', (muted ? 'Activar ' : 'Silenciar ') + name);
  };
  b.onclick = () => { muted = !muted; paintMute(); api.call('set_mute', { target, mute: muted }); };
  paintMute();
  s.insertBefore(b, s.querySelector('.dests'));

  if (isMic) {
    const l = document.createElement('button');
    l.className = 'listen';
    l.setAttribute('aria-pressed', S.monitor);
    l.innerHTML = ICONS.ear + (S.monitor ? 'Escuchando' : 'Escuchar');
    l.title = 'Escuchar tu micrófono por las salidas conectadas';
    l.onclick = () => {
      api.call('set_monitor', { on: !S.monitor });
      toast(!S.monitor ? 'Monitor del micrófono activado' : 'Monitor del micrófono apagado. Los cables se guardan.');
    };
    s.insertBefore(l, s.querySelector('.dests'));
  }
  if (!master) {
    s.querySelector('.dests').innerHTML = outputsOf(key)
      .map(o => `<b style="background:${outColor(o)}" title="${esc(output(o)?.name || '')}"></b>`).join('');
  }
  return s;
}

function renderMixer() {
  meterEls.clear();
  const mx = $('#mixer');
  mx.innerHTML = '';
  for (const s of S.sources) {
    const ic = sourceIcon(s);
    mx.append(strip({
      key: s.key, target: s.key, name: s.name, sub: s.sub, icon: ic.html, iconBg: ic.bg,
      color: s.kind === 'mic' ? 'var(--mic)' : 'var(--out-a)', vol: s.vol, max: s.max, mute: s.mute, isMic: s.kind === 'mic'
    }));
  }
  for (const o of S.outputs) {
    mx.append(strip({
      key: o.id, target: 'out:' + o.id, name: shortName(o.name),
      sub: o.goxlr ? '' : (o.present ? shortDevice(o.name) || 'Salida' : 'Desconectada'),
      icon: outputIcon(o), color: outColor(o.id), vol: o.vol, max: 100, mute: o.mute, master: true,
      gx: !!o.goxlr, gone: !o.present
    }));
  }
}

function onMeters(levels) {
  for (const [key, el] of meterEls) {
    const p = Math.min(1, levels[key] || 0);
    const n = Math.round(p * METER_STEPS);
    const cells = el.children;
    for (let k = 0; k < cells.length; k++) {
      const cls = k < n ? ('on' + (k >= METER_STEPS - 2 ? ' clip' : k >= METER_STEPS - 5 ? ' hot' : '')) : '';
      if (cells[k].className !== cls) cells[k].className = cls;
    }
  }
}

/* ---------- patch bay ---------- */
let selected = null, drag = null, lastRemoved = null;

function node(html, cls) {
  const d = document.createElement('div');
  d.className = 'node ' + cls; d.innerHTML = html; d.tabIndex = 0;
  return d;
}

function renderBay() {
  const ra = $('#rowApps'), ro = $('#rowOuts');
  ra.innerHTML = ''; ro.innerHTML = '';
  for (const s of S.sources) {
    const ic = sourceIcon(s, true);
    const n = node(`${s.kind === 'mic' ? '<span class="badge">ENTRADA</span>' : ''}<span class="big" style="background:${ic.bg};color:#fff">${ic.html}</span><span class="nm">${esc(s.name)}</span><span class="port bottom"></span>`,
      'app' + (s.kind === 'mic' ? ' input' : '') + (selected === s.key ? ' sel' : ''));
    n.dataset.src = s.key;
    n.setAttribute('aria-label', (s.kind === 'mic' ? 'Entrada ' : 'Programa ') + s.name + '. Pulsa Intro y luego una salida para conectar.');
    n.addEventListener('pointerdown', e => startDrag(e, s.key));
    n.addEventListener('keydown', e => {
      if (e.key === 'Enter' || e.key === ' ') { selected = selected === s.key ? null : s.key; renderBay(); e.preventDefault(); }
    });
    ra.append(n);
  }
  if (S.sources.length <= 1) {
    const p = document.createElement('p');
    p.className = 'empty'; p.textContent = 'Pon algo a sonar (música, un juego, Discord) y aparecerá aquí.';
    ra.prepend(p);
  }
  for (const o of S.outputs) {
    const n = node(`<button class="x" aria-label="Quitar salida ${esc(o.name)}" title="Quitar salida">×</button><span class="port top"></span><span class="big" style="color:${outColor(o.id)}">${outputIcon(o)}</span><span class="nm">${esc(shortName(o.name))}</span><span class="dv">${o.goxlr ? 'GoXLR · ' + esc(o.goxlr) : esc(shortDevice(o.name) || (o.present ? '' : 'Desconectada'))}</span>`, 'out');
    n.style.setProperty('--c', outColor(o.id));
    if (!o.present) n.style.opacity = .5;
    n.dataset.out = o.id;
    const pick = () => { if (selected) { toggle(selected, o.id); selected = null; renderBay(); } };
    n.addEventListener('click', e => { if (!e.target.closest('.x')) pick(); });
    n.addEventListener('keydown', e => { if ((e.key === 'Enter' || e.key === ' ') && selected) { pick(); e.preventDefault(); } });
    n.querySelector('.x').onclick = e => { e.stopPropagation(); removeOutput(o.id); };
    ro.append(n);
  }
  const hidden = S.devices.filter(d => !S.outputs.some(o => o.id === d.id));
  if (hidden.length) {
    const n = node(`<span class="big">${ICONS.plus}</span><span class="nm">Añadir salida</span>`, 'add');
    n.setAttribute('role', 'button');
    n.onclick = () => addOutputMenu(n, hidden);
    n.onkeydown = e => { if (e.key === 'Enter') addOutputMenu(n, hidden); };
    ro.append(n);
  }
  $('#legend').innerHTML = S.outputs.map(o => `<span style="--c:${outColor(o.id)}"><i></i>${esc(shortName(o.name))}</span>`).join('') +
    '<span><i class="dash"></i>Micrófono</span>';
  const apps = S.sources.filter(s => s.kind !== 'mic').length;
  $('#summary').textContent = `${apps} ${apps === 1 ? 'programa' : 'programas'} → ${S.outputs.length} ${S.outputs.length === 1 ? 'salida' : 'salidas'} · ${S.links.length} cables`;
  requestAnimationFrame(drawCables);
}

function portXY(el) {
  const st = $('#stage').getBoundingClientRect(), p = el.querySelector('.port').getBoundingClientRect();
  return [p.left + p.width / 2 - st.left, p.top + p.height / 2 - st.top];
}
const curve = ([x1, y1], [x2, y2]) => {
  const dy = Math.max(60, (y2 - y1) * .55);
  return `M${x1},${y1} C${x1},${y1 + dy} ${x2},${y2 - dy} ${x2},${y2}`;
};

function drawCables() {
  const svg = $('#cables');
  svg.innerHTML = '';
  for (const [k, o] of S.links) {
    const an = document.querySelector(`.node[data-src="${CSS.escape(k)}"]`);
    const on = document.querySelector(`.node[data-out="${CSS.escape(o)}"]`);
    if (!an || !on) continue;
    const same = S.links.filter(l => l[1] === o && document.querySelector(`.node[data-src="${CSS.escape(l[0])}"]`));
    const off = (same.findIndex(l => l[0] === k) - (same.length - 1) / 2) * 7;
    const p1 = portXY(an), p2 = portXY(on);
    p2[0] += off;
    const d = curve(p1, p2);
    const g = document.createElementNS('http://www.w3.org/2000/svg', 'g');
    const isMic = k === 'mic';
    const label = `${source(k)?.name} → ${output(o)?.name}${isMic && !S.monitor ? ' (monitor apagado)' : ''}. Pulsa para quitar.`;
    g.innerHTML = `<title>${esc(label)}</title><path class="vis${isMic ? ' mic' : ''}${isLive(k) ? '' : ' off'}" d="${d}" stroke="${outColor(o)}"/><path class="hit" d="${d}"/>`;
    g.querySelector('.hit').addEventListener('click', () => toggle(k, o));
    svg.append(g);
  }
  if (drag && drag.moved) {
    const tp = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    tp.setAttribute('class', 'temp');
    tp.setAttribute('d', curve(drag.from, drag.to));
    tp.setAttribute('stroke', drag.over ? outColor(drag.over) : '#c9cbd2');
    svg.append(tp);
  }
}

function startDrag(e, key) {
  const n = e.currentTarget;
  n.setPointerCapture(e.pointerId);
  busy++;
  drag = { key, from: portXY(n), to: null, moved: false, x: e.clientX, y: e.clientY, over: null };
  const move = ev => {
    if (!drag) return;
    if (Math.hypot(ev.clientX - drag.x, ev.clientY - drag.y) > 6) drag.moved = true;
    if (!drag.moved) return;
    const r = $('#stage').getBoundingClientRect();
    drag.to = [ev.clientX - r.left, ev.clientY - r.top];
    const hit = document.elementsFromPoint(ev.clientX, ev.clientY).find(x => x.classList && x.classList.contains('out'));
    document.querySelectorAll('.node.out').forEach(x => x.classList.toggle('drop', x === hit));
    drag.over = hit ? hit.dataset.out : null;
    drawCables();
  };
  const up = () => {
    n.removeEventListener('pointermove', move);
    n.removeEventListener('pointerup', up);
    n.removeEventListener('pointercancel', up);
    const d = drag; drag = null;
    document.querySelectorAll('.node.out').forEach(x => x.classList.remove('drop'));
    if (d.moved) { if (d.over && !has(d.key, d.over)) toggle(d.key, d.over); else drawCables(); }
    else { selected = selected === d.key ? null : d.key; renderBay(); }
    release();
  };
  n.addEventListener('pointermove', move);
  n.addEventListener('pointerup', up);
  n.addEventListener('pointercancel', up);
}

async function toggle(k, o) {
  const sn = source(k)?.name || 'Fuente', on = shortName(output(o)?.name || 'la salida');
  if (has(k, o)) {
    await api.call('disconnect', { source: k, output: o });
    lastRemoved = { links: [[k, o]] };
    toast(`${sn} desconectado de ${on}`, true);
  } else {
    if (outputsOf(k).length >= MAX_PER_SOURCE) {
      toast(`${sn} ya suena en ${MAX_PER_SOURCE} salidas. Quita un cable antes de añadir otro.`);
      return;
    }
    try {
      await api.call('connect', { source: k, output: o });
      toast(`${sn} ahora suena en ${on}`);
    } catch (err) { toast(String(err)); }
  }
}

function addOutputMenu(anchor, devices) {
  closeMenu();
  const m = document.createElement('div');
  m.className = 'menu'; m.id = 'menu';
  m.innerHTML = devices.map(d => `<button data-id="${esc(d.id)}">${esc(d.name)}</button>`).join('');
  const r = anchor.getBoundingClientRect();
  m.style.left = Math.min(r.left, innerWidth - 260) + 'px';
  m.style.top = Math.max(8, r.top - 8 - devices.length * 38) + 'px';
  m.style.position = 'fixed';
  m.onclick = e => {
    const b = e.target.closest('button'); if (!b) return;
    api.call('add_output', { id: b.dataset.id });
    toast(`${shortName(devices.find(d => d.id === b.dataset.id).name)} añadida como salida`);
    closeMenu();
  };
  document.body.append(m);
  m.querySelector('button')?.focus();
  setTimeout(() => addEventListener('pointerdown', outside), 0);
}
function outside(e) { if (!e.target.closest('#menu')) closeMenu(); }
function closeMenu() { $('#menu')?.remove(); removeEventListener('pointerdown', outside); }

async function removeOutput(id) {
  const name = shortName(output(id)?.name || 'Salida');
  const links = await api.call('remove_output', { id });
  lastRemoved = { links, output: id };
  toast(`${name} quitada`, true);
}

let toastT;
function toast(msg, undo = false) {
  $('#toastMsg').textContent = msg;
  $('#toastUndo').hidden = !undo;
  $('#toast').hidden = false;
  clearTimeout(toastT);
  toastT = setTimeout(() => $('#toast').hidden = true, 3500);
}
$('#toastUndo').onclick = async () => {
  if (!lastRemoved) return;
  const r = lastRemoved; lastRemoved = null;
  $('#toast').hidden = true;
  if (r.output) await api.call('add_output', { id: r.output });
  for (const [k, o] of r.links) { try { await api.call('connect', { source: k, output: o }); } catch (_) { } }
};

/* ---------- avisos ---------- */
function renderWarnings() {
  $('#warnings').innerHTML = S.warnings.map(w => `<p>${esc(w)}</p>`).join('');
}

/* ---------- ajustes ---------- */
function renderSettings() {
  const st = S.settings;
  $('#optAutostart').checked = st.autostart;
  $('#optMinimized').checked = st.start_minimized;

  $('#optMic').innerHTML = `<option value="">Micrófono predeterminado de Windows</option>` +
    S.inputs.map(d => `<option value="${esc(d.id)}">${esc(d.name)}</option>`).join('');
  $('#optMic').value = st.mic_device || '';

  const p = st.parking;
  $('#optParking').innerHTML = `<option value="none">Ninguno (boost limitado a 100 %)</option>
    <option value="mute_session">Silenciar el original (experimental)</option>` +
    S.devices.map(d => `<option value="dev:${esc(d.id)}">${esc(d.name)}</option>`).join('');
  $('#optParking').value = p.kind === 'device' ? 'dev:' + p.device : p.kind;

  const g = S.goxlr;
  $('#optGoxlr').checked = g.enabled;
  const status = $('#gxStatus');
  status.classList.toggle('on', g.live.connected);
  status.querySelector('span').textContent = g.live.connected
    ? `Conectada a GoXLR Utility${g.live.serial ? ' (' + g.live.serial + ')' : ''}`
    : 'No encontrada. Abre GoXLR Utility y se conectará sola.';

  const targets = [['', 'Nada']]
    .concat(S.sources.map(s => [s.key, s.name]))
    .concat(S.outputs.map(o => ['out:' + o.id, 'Salida: ' + shortName(o.name)]));
  const bind = $('#gxBind');
  bind.innerHTML = '';
  for (const ch of g.channels) {
    const cur = g.bindings.find(b => b.channel === ch)?.target || '';
    const row = document.createElement('div');
    row.style.display = 'contents';
    const v = g.live.volumes[ch];
    row.innerHTML = `<span>${esc(ch)}</span><select aria-label="El fader ${esc(ch)} controla">${targets.map(([k, n]) => `<option value="${esc(k)}"${k === cur ? ' selected' : ''}>${esc(n)}</option>`).join('')}</select><em>${v == null ? '–' : v + ' %'}</em>`;
    row.querySelector('select').onchange = e => api.call('set_goxlr_binding', { channel: ch, target: e.target.value || null });
    bind.append(row);
  }
}

function saveSettings() {
  const v = $('#optParking').value;
  const parking = v === 'none' ? { kind: 'none' } : v === 'mute_session' ? { kind: 'mute_session' } : { kind: 'device', device: v.slice(4) };
  api.call('set_settings', { startMinimized: $('#optMinimized').checked, autostart: $('#optAutostart').checked, parking });
}
$('#optAutostart').onchange = saveSettings;
$('#optMinimized').onchange = saveSettings;
$('#optParking').onchange = saveSettings;
$('#optMic').onchange = e => api.call('set_mic_device', { id: e.target.value || null });
$('#optGoxlr').onchange = e => api.call('set_goxlr_enabled', { on: e.target.checked });
$('#btnResetWin').onclick = () => { api.call('reset_windows_routing'); toast('Salidas de Windows restablecidas'); };
$('#btnQuit').onclick = () => api.call('quit');
$('#btnSettings').onclick = () => { renderSettings(); $('#settings').showModal(); };
$('#btnSetDone').onclick = () => $('#settings').close();
$('#btnMin').onclick = () => api.win().minimize();
$('#btnClose').onclick = () => api.win().hide();

/* ---------- arranque ---------- */
function render() {
  if (!S) return;
  renderWarnings();
  renderMixer();
  renderBay();
  if ($('#settings').open && !document.activeElement?.closest('#settings select')) renderSettings();
}
addEventListener('resize', () => S && drawCables());
document.addEventListener('contextmenu', e => { if (T) e.preventDefault(); });

(async () => {
  api.on('state', setState);
  api.on('meters', onMeters);
  setState(await api.call('get_state'));
})();

/* ---------- datos de ejemplo (solo en navegador, sin el programa) ---------- */
function demoApi() {
  const dev = (id, name, def = false) => ({ id, name, is_default: def });
  const st = {
    sources: [
      { key: 'app:chrome.exe', name: 'Chrome', sub: 'chrome.exe', kind: 'app', vol: 72, max: 200, mute: false },
      { key: 'app:discord.exe', name: 'Discord', sub: 'discord.exe', kind: 'app', vol: 140, max: 200, mute: false },
      { key: 'app:spotify.exe', name: 'Spotify', sub: 'spotify.exe', kind: 'app', vol: 55, max: 200, mute: false },
      { key: 'app:cyberpunk2077.exe', name: 'Cyberpunk2077', sub: 'cyberpunk2077.exe', kind: 'app', vol: 80, max: 200, mute: false },
      { key: 'app:#system', name: 'Sistema', sub: 'Sonidos de Windows', kind: 'system', vol: 40, max: 200, mute: false },
      { key: 'mic', name: 'Micrófono', sub: 'Mic (TC-HELICON GoXLR)', kind: 'mic', vol: 100, max: 200, mute: false }
    ],
    outputs: [
      { id: 'g-sys', name: 'System (TC-HELICON GoXLR)', vol: 78, mute: false, goxlr: 'System', present: true },
      { id: 'g-game', name: 'Game (TC-HELICON GoXLR)', vol: 90, mute: false, goxlr: 'Game', present: true },
      { id: 'g-chat', name: 'Chat (TC-HELICON GoXLR)', vol: 85, mute: false, goxlr: 'Chat', present: true },
      { id: 'tv', name: 'LG TV (NVIDIA High Definition Audio)', vol: 70, mute: false, goxlr: null, present: true }
    ],
    devices: [dev('g-sys', 'System (TC-HELICON GoXLR)', true), dev('g-game', 'Game (TC-HELICON GoXLR)'), dev('g-chat', 'Chat (TC-HELICON GoXLR)'),
      dev('g-music', 'Music (TC-HELICON GoXLR)'), dev('tv', 'LG TV (NVIDIA High Definition Audio)'), dev('cable', 'CABLE Input (VB-Audio Virtual Cable)')],
    inputs: [dev('mic', 'Mic (TC-HELICON GoXLR)', true)],
    links: [['app:chrome.exe', 'g-sys'], ['app:discord.exe', 'g-chat'], ['app:spotify.exe', 'g-sys'], ['app:spotify.exe', 'tv'],
      ['app:cyberpunk2077.exe', 'g-game'], ['app:#system', 'g-sys'], ['mic', 'g-chat']],
    monitor: false,
    settings: { autostart: true, start_minimized: true, parking: { kind: 'device', device: 'cable' }, mic_device: null },
    goxlr: { enabled: true, live: { connected: true, serial: 'S220202153DI7', volumes: { System: 78, Game: 90, Chat: 85, Music: 60, Sample: 40, Mic: 100 } },
      bindings: [{ channel: 'Sample', target: 'out:tv' }], channels: ['Mic', 'LineIn', 'Console', 'System', 'Game', 'Chat', 'Sample', 'Music', 'Headphones', 'MicMonitor', 'LineOut'] },
    warnings: []
  };
  const subs = {};
  const emit = (ev, p) => (subs[ev] || []).forEach(f => f(p));
  const push = () => emit('state', JSON.parse(JSON.stringify(st)));
  const handlers = {
    get_state: () => JSON.parse(JSON.stringify(st)),
    connect: ({ source, output }) => { if (st.links.filter(l => l[0] === source).length >= 3) throw 'Cada fuente puede sonar en 3 salidas como máximo'; st.links.push([source, output]); },
    disconnect: ({ source, output }) => { st.links = st.links.filter(l => !(l[0] === source && l[1] === output)); },
    set_volume: ({ target, value }) => { const t = target.startsWith('out:') ? st.outputs.find(o => 'out:' + o.id === target) : st.sources.find(s => s.key === target); if (t) t.vol = value; },
    set_mute: ({ target, mute }) => { const t = target.startsWith('out:') ? st.outputs.find(o => 'out:' + o.id === target) : st.sources.find(s => s.key === target); if (t) t.mute = mute; },
    set_monitor: ({ on }) => { st.monitor = on; },
    add_output: ({ id }) => { const d = st.devices.find(x => x.id === id); if (d && !st.outputs.some(o => o.id === id)) st.outputs.push({ id, name: d.name, vol: 80, mute: false, goxlr: (d.name.match(/^(System|Game|Chat|Music|Sample) \(.*GoXLR/) || [])[1] || null, present: true }); },
    remove_output: ({ id }) => { const gone = st.links.filter(l => l[1] === id); st.links = st.links.filter(l => l[1] !== id); st.outputs = st.outputs.filter(o => o.id !== id); return gone; },
    set_settings: ({ startMinimized, autostart, parking }) => { Object.assign(st.settings, { start_minimized: startMinimized, autostart, parking }); },
    set_mic_device: ({ id }) => { st.settings.mic_device = id; },
    set_goxlr_enabled: ({ on }) => { st.goxlr.enabled = on; },
    set_goxlr_binding: ({ channel, target }) => { st.goxlr.bindings = st.goxlr.bindings.filter(b => b.channel !== channel); if (target) st.goxlr.bindings.push({ channel, target }); },
    reset_windows_routing: () => { }, quit: () => { }
  };
  let t = 0;
  setInterval(() => {
    t++;
    const lv = {};
    st.sources.forEach((s, i) => {
      const live = st.links.some(l => l[0] === s.key) && (s.key !== 'mic' || st.monitor) && !s.mute;
      lv[s.key] = live ? Math.min(1, s.vol / 125 * (.55 + .45 * Math.abs(Math.sin(t * .09 + i * 1.7)))) : 0;
    });
    st.outputs.forEach((o, i) => {
      const srcs = st.links.filter(l => l[1] === o.id).map(l => lv[l[0]] || 0);
      lv['out:' + o.id] = o.mute ? 0 : Math.min(1, Math.max(0, ...srcs, 0) * o.vol / 100);
    });
    emit('meters', lv);
  }, 70);
  return {
    call: async (cmd, args = {}) => { const r = handlers[cmd](args); if (cmd !== 'get_state') setTimeout(push, 0); return r; },
    on: (ev, fn) => { (subs[ev] ||= []).push(fn); },
    win: () => ({ minimize() { }, hide() { } })
  };
}
