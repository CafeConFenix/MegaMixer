'use strict';
/* Mega Mixer: interfaz. Habla con el programa (Rust) mediante Tauri.
   Si se abre en un navegador normal, usa datos de ejemplo para poder probar la interfaz:
   index.html?lang=en  ·  index.html?scenario=empty  ·  index.html?scenario=basic */

const ICONS = {
  sys: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/></svg>',
  mic: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10a7 7 0 0 0 14 0M12 17v4M8 21h8"/></svg>',
  spk: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="5" y="2" width="14" height="20" rx="2"/><circle cx="12" cy="14" r="4"/><circle cx="12" cy="6" r="1" fill="currentColor"/></svg>',
  head: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1v-6h3zM3 19a2 2 0 0 0 2 2h1v-6H3z"/></svg>',
  tv: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="5" width="20" height="13" rx="2"/><path d="M8 21h8"/></svg>',
  bt: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="m7 7 10 10-5 5V2l5 5L7 17"/></svg>',
  usb: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="4" y="6" width="16" height="12" rx="2"/><circle cx="9" cy="12" r="2"/><circle cx="15" cy="12" r="2"/></svg>',
  mixer: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M6 3v18M12 3v18M18 3v18"/><rect x="3.5" y="13" width="5" height="3" rx="1" fill="currentColor"/><rect x="9.5" y="6" width="5" height="3" rx="1" fill="currentColor"/><rect x="15.5" y="10" width="5" height="3" rx="1" fill="currentColor"/></svg>',
  cable: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 12h4l2-4 4 8 2-4h4"/></svg>',
  plus: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 5v14M5 12h14"/></svg>',
  vol: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 5 6 9H2v6h4l5 4z"/><path d="M15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"/></svg>',
  mute: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 5 6 9H2v6h4l5 4z"/><path d="m22 9-6 6M16 9l6 6"/></svg>',
  ear: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1v-6h3zM3 19a2 2 0 0 0 2 2h1v-6H3z"/></svg>',
  trash: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/></svg>'
};
const OUT_COLORS = ['var(--out-a)', 'var(--out-b)', 'var(--out-c)', 'var(--out-d)'];
const MAX_PER_SOURCE = 3;
const METER_STEPS = 18;
const $ = s => document.querySelector(s);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

/* ---------- idiomas ---------- */
let LANG = 'en';
function resolveLang(settings) {
  const want = [settings?.language, settings?.system_language, ...(navigator.languages || [navigator.language])]
    .filter(Boolean).map(l => String(l).toLowerCase().slice(0, 2));
  return want.find(l => I18N[l]) || 'en';
}
function t(key, vars = {}) {
  let s = I18N[LANG][key] ?? I18N.en[key] ?? key;
  if (Array.isArray(s)) s = s[vars.n === 1 ? 0 : 1];
  return s.replace(/\{(\w+)\}/g, (_, k) => vars[k] ?? '');
}
function applyStatic() {
  document.documentElement.lang = LANG;
  document.querySelectorAll('[data-i18n]').forEach(el => { el.textContent = t(el.dataset.i18n); });
  document.querySelectorAll('[data-i18n-title]').forEach(el => { el.title = t(el.dataset.i18nTitle); });
  document.querySelectorAll('[data-i18n-aria]').forEach(el => el.setAttribute('aria-label', t(el.dataset.i18nAria)));
}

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
  const prev = S;
  S = snap;
  const lang = resolveLang(S.settings);
  if (lang !== LANG) { LANG = lang; applyStatic(); }
  // Un control MIDI recién aprendido.
  if (prev?.midi.live.learning && !S.midi.live.learning && S.midi.bindings.length >= prev.midi.bindings.length) {
    const b = S.midi.bindings[S.midi.bindings.length - 1];
    if (b) toast(t('toast.learned', { n: b.label }));
  }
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

function shortDevice(name) { const m = (name || '').match(/\(([^)]+)\)\s*$/); return m ? m[1] : ''; }
function shortName(name) { return (name || '').replace(/\s*\([^)]*\)\s*$/, '') || name || ''; }

function srcName(s) {
  if (!s) return '';
  if (s.kind === 'mic') return t('src.mic');
  if (s.kind === 'system') return t('src.system');
  return s.name;
}
function srcSub(s) {
  if (s.kind === 'system') return t('src.systemSub');
  if (s.kind === 'mic') return s.sub || t('src.noMic');
  return s.sub || '';
}
const srcNameByKey = k => srcName(source(k)) || (k === 'mic' ? t('src.mic') : k.replace(/^app:/, ''));
const outName = o => (o?.name ? shortName(o.name) : t('out.unknown'));
const outNameById = id => outName(output(id) || S.devices.find(d => d.id === id));

function hue(str) { let h = 0; for (const c of str) h = (h * 31 + c.charCodeAt(0)) >>> 0; return h % 360; }
function sourceIcon(s) {
  if (s.kind === 'mic') return { html: ICONS.mic, bg: '#8a6a1c' };
  if (s.kind === 'system') return { html: ICONS.sys, bg: '#4a4d57' };
  if (s.icon) return { html: `<img src="${esc(s.icon)}" alt="">`, bg: 'transparent', img: true };
  return { html: `<span class="letter">${esc((s.name[0] || '?').toUpperCase())}</span>`, bg: `hsl(${hue(s.key)} 45% 38%)` };
}
function outputIcon(o) {
  const n = (o.name || '').toLowerCase();
  if (o.goxlr) return ICONS.mixer;
  if (/auricular|headphone|headset|casco|kopfh|casque|cuffie|fone/.test(n)) return ICONS.head;
  if (/hdmi|\btv\b|display|monitor|nvidia|amd high|intel\(r\) display/.test(n)) return ICONS.tv;
  if (/bluetooth|hands-free|jbl|airpods|bose|sony|buds/.test(n)) return ICONS.bt;
  if (/cable|virtual|voicemeeter|vb-audio/.test(n)) return ICONS.cable;
  if (/usb|focusrite|scarlett|audient|motu|presonus|behringer|steinberg|rode|elgato|wave/.test(n)) return ICONS.usb;
  return ICONS.spk;
}

function throttle(fn, ms) {
  let last = 0, timer = null, lastArgs;
  return (...a) => {
    lastArgs = a;
    const now = Date.now();
    if (now - last >= ms) { last = now; fn(...a); }
    else if (!timer) timer = setTimeout(() => { timer = null; last = Date.now(); fn(...lastArgs); }, ms - (now - last));
  };
}
/* La misma curva que core/src/gain.rs: 50 % ≈ -10 dB, 200 % = +12 dB. */
function faderDb(pct) {
  if (pct <= 0) return null;
  const p = pct / 100;
  const g = p <= 1 ? Math.pow(p, 1.661) : Math.pow(10, (p - 1) * 12 / 20);
  return 20 * Math.log10(g);
}
function dbText(pct) {
  const db = faderDb(pct);
  if (db === null) return '−∞ dB';
  const r = Math.round(db);
  return t('fader.db', { n: (r > 0 ? '+' : r < 0 ? '−' : '') + Math.abs(r) });
}
const sendVolume = {};
function volumeSender(target) {
  return sendVolume[target] ||= throttle(v => api.call('set_volume', { target, value: v }), 40);
}

/* ---------- consola de faders ---------- */
const meterEls = new Map();

function fader(obj, max, color, target, label, onChange) {
  const el = document.createElement('div');
  el.className = 'fader'; el.tabIndex = 0; el.setAttribute('role', 'slider');
  el.setAttribute('aria-valuemin', '0'); el.setAttribute('aria-valuemax', max);
  el.setAttribute('aria-label', label);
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
    if (v > 100) maybeBoostWizard();
  };
  const fromY = y => { const r = el.getBoundingClientRect(); set((r.bottom - 6 - y) / (r.height - 12) * max); };
  let dragging = false;
  el.addEventListener('pointerdown', e => {
    if (e.button > 0) return;
    if (!dragging) { dragging = true; busy++; }
    el.setPointerCapture(e.pointerId); fromY(e.clientY);
  });
  el.addEventListener('pointermove', e => { if (dragging) fromY(e.clientY); });
  const end = () => { if (dragging) { dragging = false; release(); } };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
  el.addEventListener('lostpointercapture', end);
  el.addEventListener('dblclick', () => set(100));
  const hold = () => { busy++; setTimeout(release, 600); };
  el.addEventListener('wheel', e => { e.preventDefault(); hold(); set(obj.vol + (e.deltaY < 0 ? 2 : -2)); }, { passive: false });
  el.addEventListener('keydown', e => {
    const st = e.shiftKey ? 10 : 2;
    const k = e.key;
    if (!['ArrowUp', 'ArrowRight', 'ArrowDown', 'ArrowLeft', 'Home', 'End', 'PageUp', 'PageDown'].includes(k)) return;
    hold(); e.preventDefault();
    if (k === 'ArrowUp' || k === 'ArrowRight') set(obj.vol + st);
    if (k === 'ArrowDown' || k === 'ArrowLeft') set(obj.vol - st);
    if (k === 'PageUp') set(obj.vol + 10);
    if (k === 'PageDown') set(obj.vol - 10);
    if (k === 'Home') set(0);
    if (k === 'End') set(max);
  });
  requestAnimationFrame(paint);
  return el;
}

function strip({ key, target, name, sub, icon, iconBg, iconImg, color, vol, max, mute, master, gx, gone, isMic }) {
  const obj = { vol };
  const s = document.createElement('div');
  s.className = 'strip' + (master ? ' master' : '') + (gone ? ' gone' : '');
  const iconHtml = master
    ? `<span class="appicon" style="color:${color}">${icon}</span>`
    : `<span class="appicon${iconImg ? ' img' : ''}" style="background:${iconBg}">${icon}</span>`;
  s.innerHTML = `<div class="strip-name">${iconHtml}<span title="${esc(name)}">${esc(name)}</span></div>
    <div class="strip-sub" title="${esc(sub)}">${gx ? '<span class="gx">GoXLR</span> ' : ''}${esc(sub)}</div>
    <div class="pct"></div><div class="fwrap"></div><div class="dests"></div>`;
  const pct = s.querySelector('.pct');
  const f = fader(obj, max, color, target, t('fader.volume', { n: name }), v => {
    pct.textContent = v + ' %';
    pct.classList.toggle('boost', v > 100);
    pct.title = max > 100 ? (v > 100 ? t('fader.boost', { n: v - 100 }) + ' · ' : '') + dbText(v) : '';
  });
  const m = document.createElement('div');
  m.className = 'meter'; m.style.setProperty('--c', color);
  m.setAttribute('aria-hidden', 'true');
  m.innerHTML = '<i></i>'.repeat(METER_STEPS);
  s.querySelector('.fwrap').append(f, m);
  meterEls.set(master ? 'out:' + key : key, m);

  const b = document.createElement('button');
  b.className = 'mute';
  let muted = mute;
  const paintMute = () => {
    b.setAttribute('aria-pressed', muted);
    b.innerHTML = muted ? ICONS.mute : ICONS.vol;
    const label = t(muted ? 'mute.off' : 'mute.on', { n: name });
    b.setAttribute('aria-label', label); b.title = label;
  };
  b.onclick = () => { muted = !muted; paintMute(); api.call('set_mute', { target, mute: muted }); };
  paintMute();
  s.insertBefore(b, s.querySelector('.dests'));

  if (isMic) {
    const l = document.createElement('button');
    l.className = 'listen';
    l.setAttribute('aria-pressed', S.monitor);
    l.innerHTML = ICONS.ear + esc(t(S.monitor ? 'listen.on' : 'listen.off'));
    l.title = t('listen.title');
    l.onclick = () => {
      api.call('set_monitor', { on: !S.monitor });
      toast(t(!S.monitor ? 'toast.monitorOn' : 'toast.monitorOff'));
    };
    s.insertBefore(l, s.querySelector('.dests'));
  }
  addGrip(s, key, name, master ? 'out' : 'src', s.querySelector('.strip-name'));
  if (!master) {
    const fb = fxButton(key, name);
    s.insertBefore(fb, s.querySelector('.dests'));
  }
  if (!master) {
    s.querySelector('.dests').innerHTML = outputsOf(key)
      .map(o => `<b style="background:${outColor(o)}" title="${esc(outNameById(o))}"></b>`).join('');
  }
  return s;
}

/* ---------- efectos VST3 ---------- */
let fxTarget = null;   // clave de la fuente o del cable cuya cadena se edita
const fxCount = target => (S.fx?.[target] || []).length;

function fxButton(target, name) {
  const b = document.createElement('button');
  b.className = 'fxbtn';
  const n = fxCount(target);
  b.setAttribute('aria-pressed', n > 0);
  b.innerHTML = 'FX' + (n ? `<span class="fx-badge">${n}</span>` : '');
  // Estado de los plugins de un vistazo: cargando, listos o con problemas.
  const sl = S.fx?.[target] || [];
  const state = !sl.length ? '' : sl.some(s => s.status === 'error' || s.status === 'failed') ? 'bad'
    : sl.some(s => s.status === 'loading') ? 'wait' : sl.every(s => s.bypass) ? 'off' : 'ok';
  if (state) { b.dataset.fx = state; b.title = t('fx.state.' + state); }
  const label = t('fx.open', { n: name });
  b.title = (b.title ? b.title + ' · ' : '') + label; b.setAttribute('aria-label', label);
  b.onclick = () => openFx(target);
  return b;
}

function fxTargetName(target) {
  const [k, o] = target.split('\u001f');
  return o ? `${srcNameByKey(k)} → ${outNameById(o)}` : srcNameByKey(k);
}

function openFx(target) {
  closeMenu();
  fxTarget = target;
  if (!S.fx_scanned && !S.fx_scanning) api.call('fx_scan');
  renderFx();
  if (!$('#fxDialog').open) $('#fxDialog').showModal();
}

function renderFx() {
  if (!fxTarget) return;
  $('#fxTitle').textContent = t('fx.title', { n: fxTargetName(fxTarget) });
  const ul = $('#fxList');
  ul.innerHTML = '';
  const slots = S.fx?.[fxTarget] || [];
  if (!slots.length) {
    const li = document.createElement('li');
    li.className = 'muted';
    li.textContent = t('fx.none');
    ul.append(li);
  }
  slots.forEach((s, i) => {
    const li = document.createElement('li');
    li.className = 'fx-slot' + (s.bypass ? ' off' : '');
    const name = document.createElement('span');
    name.className = 'fx-name';
    name.textContent = s.name;
    const st = document.createElement('small');
    st.className = 'fx-status ' + s.status;
    st.textContent = t('fx.status.' + s.status);
    if (s.error) { st.title = s.error; st.textContent += ': ' + s.error; }
    name.append(st);
    if (s.status === 'ready' && !s.bypass) {
      const au = document.createElement('small');
      au.className = 'fx-audio ' + s.audio;
      au.textContent = t('fx.audio.' + s.audio);
      name.append(au);
    }
    const bp = document.createElement('button');
    bp.className = 'btn small';
    bp.setAttribute('aria-pressed', !s.bypass);
    bp.textContent = s.bypass ? t('fx.off') : t('fx.on');
    bp.title = t('fx.bypass', { n: s.name });
    bp.onclick = () => api.call('fx_bypass', { uid: s.uid, on: !s.bypass });
    const ed = smallBtn(t('fx.edit'), async () => {
      try { await api.call('fx_open', { uid: s.uid }); } catch (e) { toast(t('fx.openFailed', { e: String(e) })); }
    });
    ed.disabled = !s.has_editor || s.status === 'loading';
    const up = smallBtn('↑', () => api.call('fx_move', { uid: s.uid, dir: -1 }));
    up.disabled = i === 0; up.setAttribute('aria-label', t('fx.up', { n: s.name }));
    const dn = smallBtn('↓', () => api.call('fx_move', { uid: s.uid, dir: 1 }));
    dn.disabled = i === slots.length - 1; dn.setAttribute('aria-label', t('fx.down', { n: s.name }));
    const del = document.createElement('button');
    del.className = 'icon-btn';
    del.innerHTML = ICONS.trash;
    del.title = t('fx.remove', { n: s.name }); del.setAttribute('aria-label', del.title);
    del.onclick = () => api.call('fx_remove', { uid: s.uid });
    li.append(name, bp, ed, up, dn, del);
    ul.append(li);
  });
  const src = fxTarget.split('\u001f')[0];
  const nr = $('#fxRoute');
  nr.hidden = !slots.length || (S.fx_routed || []).includes(src);
  nr.textContent = t(src === 'mic' ? 'fx.noRouteMic' : 'fx.noRoute');
  $('#fxSafe').hidden = !S.fx_safe || !slots.some(s => s.bypass);
  $('#fxSearch').placeholder = t('fx.search');
  $('#fxSearch').setAttribute('aria-label', t('fx.search'));
  fillCatalog();
  const cat = S.fx_catalog || [];
  $('#fxScan').disabled = !!S.fx_scanning;
  $('#fxScanInfo').textContent = S.fx_scanning ? t('fx.scanning') : (S.fx_scanned ? t('fx.found', { n: cat.length }) : '');
  const ta = $('#fxFolders');
  if (document.activeElement !== ta) ta.value = (S.fx_folders || []).join('\n');
}
function fillCatalog() {
  const sel = $('#fxAdd');
  const keep = sel.value;
  const cat = S.fx_catalog || [];
  const q = $('#fxSearch').value.trim().toLowerCase();
  const rows = cat.map((c, i) => [c, i])
    .filter(([c]) => !q || c.name.toLowerCase().includes(q) || (c.vendor || '').toLowerCase().includes(q));
  sel.innerHTML = rows.length
    ? rows.map(([c, i]) => `<option value="${i}">${esc(c.name)}${c.vendor ? ' · ' + esc(c.vendor) : ''}</option>`).join('')
    : `<option value="" disabled>${esc(t(S.fx_scanning ? 'fx.scanning' : (cat.length ? 'fx.noMatch' : 'fx.noneFound')))}</option>`;
  if (keep && rows.some(([, i]) => String(i) === keep)) sel.value = keep;
  else if (rows.length) sel.value = String(rows[0][1]);
  $('#fxAddBtn').disabled = !rows.length;
}
$('#fxSearch').addEventListener('input', fillCatalog);
$('#fxSearch').addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); $('#fxAddBtn').click(); } });
$('#fxAdd').addEventListener('dblclick', () => $('#fxAddBtn').click());
$('#fxAddBtn').onclick = () => {
  const c = (S.fx_catalog || [])[+$('#fxAdd').value];
  if (c && fxTarget) api.call('fx_add', { target: fxTarget, path: c.path, classId: c.class_id, name: c.name });
};
$('#fxScan').onclick = () => api.call('fx_scan');
$('#fxFoldersSave').onclick = async () => {
  await api.call('fx_set_folders', { folders: $('#fxFolders').value.split('\n') });
  api.call('fx_scan');
};
$('#fxClose').onclick = () => $('#fxDialog').close();
$('#fxDialog').addEventListener('close', () => { fxTarget = null; });

/* ---------- orden de programas y salidas ---------- */
function byOrder(list, keyOf) {
  const pos = new Map((S.order || []).map((k, i) => [k, i]));
  const at = x => (pos.has(keyOf(x)) ? pos.get(keyOf(x)) : 1e9);
  return list.map((x, i) => [x, i]).sort((a, b) => at(a[0]) - at(b[0]) || a[1] - b[1]).map(p => p[0]);
}
function saveOrder(rowKeys) {
  S.order = [...rowKeys, ...(S.order || []).filter(k => !rowKeys.includes(k))];
  api.call('set_order', { order: S.order });
  render();
}
const rowKeysOf = row => [...row.children].filter(c => c.dataset.ord).map(c => c.dataset.ord);
function moveKey(row, key, to) {
  const keys = rowKeysOf(row).filter(k => k !== key);
  keys.splice(Math.max(0, Math.min(keys.length, to)), 0, key);
  saveOrder(keys);
}
/* Agarradera para reordenar `el` dentro de su fila: arrastrando con el puntero, o con las flechas.
   No usa el arrastrar y soltar de HTML5: dentro de la ventana de Windows no es fiable. */
function addGrip(el, key, name, grp, host) {
  el.dataset.ord = key; el.dataset.grp = grp;
  const g = document.createElement('button');
  g.type = 'button'; g.className = 'grip'; g.textContent = '⋮⋮';
  const label = t('order.grip', { n: name });
  g.title = label; g.setAttribute('aria-label', label);
  g.addEventListener('click', e => e.stopPropagation());
  g.addEventListener('keydown', e => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault(); e.stopPropagation();
    const row = el.parentElement, i = rowKeysOf(row).indexOf(key);
    moveKey(row, key, i + (e.key === 'ArrowLeft' ? -1 : 1));
    requestAnimationFrame(() => document.querySelector(`[data-ord="${CSS.escape(key)}"] .grip`)?.focus());
  });
  g.addEventListener('pointerdown', e => {
    if (e.button !== 0) return;
    e.preventDefault(); e.stopPropagation();
    const row = el.parentElement;
    const sibs = [...row.children].filter(c => c !== el && c.dataset.grp === grp && c.dataset.ord);
    const x0 = e.clientX, y0 = e.clientY;
    let moving = false, target = null, after = false;
    busy++;
    g.setPointerCapture(e.pointerId);
    const clear = () => sibs.forEach(c => c.classList.remove('drop-before', 'drop-after'));
    const move = ev => {
      if (!moving && Math.hypot(ev.clientX - x0, ev.clientY - y0) < 5) return;
      if (!moving) { moving = true; el.classList.add('dragging'); document.body.classList.add('reordering'); }
      let best = null, bd = Infinity;
      for (const c of sibs) {
        const r = c.getBoundingClientRect();
        const d = Math.hypot(ev.clientX - (r.left + r.width / 2), ev.clientY - (r.top + r.height / 2));
        if (d < bd) { bd = d; best = c; }
      }
      clear();
      target = best;
      if (best) {
        const r = best.getBoundingClientRect();
        after = ev.clientX >= r.left + r.width / 2;
        best.classList.add(after ? 'drop-after' : 'drop-before');
      }
    };
    const end = ev => {
      g.removeEventListener('pointermove', move);
      g.removeEventListener('pointerup', end);
      g.removeEventListener('pointercancel', end);
      clear();
      el.classList.remove('dragging'); document.body.classList.remove('reordering');
      const ok = moving && target && ev.type === 'pointerup';
      if (ok) {
        const keys = rowKeysOf(row).filter(k => k !== key);
        keys.splice(keys.indexOf(target.dataset.ord) + (after ? 1 : 0), 0, key);
        release();
        saveOrder(keys);
      } else release();
    };
    g.addEventListener('pointermove', move);
    g.addEventListener('pointerup', end);
    g.addEventListener('pointercancel', end);
  });
  (host || el).prepend(g);
}

function renderMixer() {
  meterEls.clear();
  const mx = $('#mixer');
  mx.innerHTML = '';
  for (const s of byOrder(S.sources, x => x.key)) {
    const ic = sourceIcon(s);
    mx.append(strip({
      key: s.key, target: s.key, name: srcName(s), sub: srcSub(s), icon: ic.html, iconBg: ic.bg, iconImg: ic.img,
      color: s.kind === 'mic' ? 'var(--mic)' : 'var(--out-a)', vol: s.vol, max: s.max, mute: s.mute, isMic: s.kind === 'mic'
    }));
  }
  for (const o of byOrder(S.outputs, x => x.id)) {
    mx.append(strip({
      key: o.id, target: 'out:' + o.id, name: outName(o),
      sub: o.goxlr ? '' : (o.present ? shortDevice(o.name) || t('out.output') : t('out.disconnected')),
      icon: outputIcon(o), color: outColor(o.id), vol: o.vol, max: 100, mute: o.mute, master: true,
      gx: !!o.goxlr, gone: !o.present
    }));
  }
  mx.hidden = !S.sources.length && !S.outputs.length; // el patch bay ya explica qué hacer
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
  for (const s of byOrder(S.sources, x => x.key)) {
    const ic = sourceIcon(s);
    const name = srcName(s);
    const isMic = s.kind === 'mic';
    const n = node(`${isMic ? `<span class="badge">${esc(t('src.input'))}</span>` : ''}<span class="big${ic.img ? ' img' : ''}" style="background:${ic.bg};color:#fff">${ic.html}</span><span class="nm">${esc(name)}</span><span class="port bottom"></span>`,
      'app' + (isMic ? ' input' : '') + (selected === s.key ? ' sel' : ''));
    n.dataset.src = s.key;
    n.setAttribute('role', 'button');
    n.setAttribute('aria-pressed', selected === s.key);
    n.setAttribute('aria-label', t(isMic ? 'node.input' : 'node.app', { n: name }));
    n.addEventListener('pointerdown', e => startDrag(e, s.key));
    n.addEventListener('keydown', e => {
      if (e.key === 'Enter' || e.key === ' ') { selected = selected === s.key ? null : s.key; renderBay(); focusNode('src', s.key); e.preventDefault(); }
      if (e.key === 'Escape' && selected) { selected = null; renderBay(); focusNode('src', s.key); }
    });
    addGrip(n, s.key, name, 'src');
    ra.append(n);
  }
  if (!S.sources.some(s => s.kind !== 'mic')) {
    const p = document.createElement('p');
    p.className = 'empty';
    p.textContent = t('bay.emptyApps');
    ra.prepend(p);
  }
  for (const o of byOrder(S.outputs, x => x.id)) {
    const name = outName(o);
    const dv = o.goxlr ? 'GoXLR · ' + esc(o.goxlr) : esc(shortDevice(o.name) || (o.present ? '' : t('out.disconnected')));
    const n = node(`<button class="x" aria-label="${esc(t('node.remove', { n: name }))}" title="${esc(t('node.remove', { n: name }))}">×</button><span class="port top"></span><span class="big" style="color:${outColor(o.id)}">${outputIcon(o)}</span><span class="nm">${esc(name)}</span><span class="dv">${dv}</span>`,
      'out' + (o.present ? '' : ' gone'));
    n.style.setProperty('--c', outColor(o.id));
    n.dataset.out = o.id;
    const pick = () => { if (selected) { const k = selected; selected = null; toggle(k, o.id); renderBay(); } };
    n.addEventListener('click', e => { if (!e.target.closest('.x')) pick(); });
    n.addEventListener('keydown', e => { if ((e.key === 'Enter' || e.key === ' ') && selected && !e.target.closest('.x')) { pick(); e.preventDefault(); } });
    n.querySelector('.x').onclick = e => { e.stopPropagation(); removeOutput(o.id); };
    addGrip(n, o.id, name, 'out');
    ro.append(n);
  }
  const hidden = S.devices.filter(d => !S.outputs.some(o => o.id === d.id));
  if (hidden.length) {
    const n = node(`<span class="big">${ICONS.plus}</span><span class="nm">${esc(t('node.add'))}</span>`, 'add');
    n.setAttribute('role', 'button');
    n.setAttribute('aria-haspopup', 'menu');
    n.onclick = () => addOutputMenu(n, hidden);
    n.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); addOutputMenu(n, hidden); } };
    ro.append(n);
  }
  if (!S.devices.length && !S.outputs.some(o => o.present)) {
    const p = document.createElement('p');
    p.className = 'empty';
    p.textContent = t('bay.noOutputs');
    ro.prepend(p);
  }
  $('#legend').innerHTML = S.outputs.map(o => `<span style="--c:${outColor(o.id)}"><i></i>${esc(outName(o))}</span>`).join('') +
    (S.sources.some(s => s.kind === 'mic') ? `<span><i class="dash"></i>${esc(t('legend.mic'))}</span>` : '');
  const apps = S.sources.filter(s => s.kind !== 'mic').length;
  $('#summary').textContent = t('summary', {
    a: t('count.apps', { n: apps }), o: t('count.outputs', { n: S.outputs.length }), l: t('count.cables', { n: S.links.length })
  });
  $('#stage').classList.toggle('no-links', !S.links.length);
  requestAnimationFrame(drawCables);
}
function focusNode(kind, id) {
  requestAnimationFrame(() => document.querySelector(`.node[data-${kind}="${CSS.escape(id)}"]`)?.focus());
}

function portXY(el) {
  const st = $('#stage').getBoundingClientRect(), p = el.querySelector('.port').getBoundingClientRect();
  return [p.left + p.width / 2 - st.left, p.top + p.height / 2 - st.top];
}
const curve = ([x1, y1], [x2, y2]) => {
  const dy = Math.max(60, (y2 - y1) * .55);
  return `M${x1},${y1} C${x1},${y1 + dy} ${x2},${y2 - dy} ${x2},${y2}`;
};

const levelOf = (k, o) => ((S.levels || []).find(l => l[0] === k && l[1] === o) || [0, 0, 100])[2];
const midpoint = ([x1, y1], [x2, y2]) => {
  const dy = Math.max(60, (y2 - y1) * .55);
  return [(x1 + 3 * x1 + 3 * x2 + x2) / 8, (y1 + 3 * (y1 + dy) + 3 * (y2 - dy) + y2) / 8];
};

function cableMenu(k, o, ev) {
  closeMenu();
  const m = document.createElement('div');
  m.className = 'menu cable-menu'; m.id = 'menu'; m.setAttribute('role', 'dialog');
  m.setAttribute('aria-label', t('cable.menuTitle', { s: srcNameByKey(k), o: outNameById(o) }));
  const lv = levelOf(k, o);
  m.innerHTML = `<p class="cm-title">${esc(srcNameByKey(k))} → ${esc(outNameById(o))}</p>
    <label class="cm-row"><span>${esc(t('cable.level'))}</span><output>${lv} %</output></label>
    <input type="range" min="0" max="100" step="1" value="${lv}" aria-label="${esc(t('cable.level'))}">
    <p class="cm-help">${esc(t('cable.levelHelp'))}</p>
    <hr><button data-fx="1" class="cm-fx">${esc(t('cable.fx'))}${fxCount(k + '\u001f' + o) ? ' (' + fxCount(k + '\u001f' + o) + ')' : ''}</button>
    <button data-remove="1">${esc(t('cable.remove'))}</button>`;
  m.style.position = 'fixed';
  m.style.top = Math.min(ev.clientY + 10, innerHeight - 230) + 'px';
  m.style.left = Math.max(8, Math.min(ev.clientX - 120, innerWidth - 268)) + 'px';
  const rng = m.querySelector('input'), out = m.querySelector('output');
  rng.oninput = () => {
    out.textContent = rng.value + ' %';
    api.call('set_link_level', { source: k, output: o, value: +rng.value });
  };
  rng.ondblclick = () => { rng.value = 100; rng.oninput(); };
  m.querySelector('[data-fx]').onclick = () => openFx(k + '\u001f' + o);
  m.querySelector('[data-remove]').onclick = () => { closeMenu(); toggle(k, o); };
  m.onkeydown = e => { if (e.key === 'Escape') closeMenu(); };
  document.body.append(m);
  rng.focus();
  setTimeout(() => addEventListener('pointerdown', outside), 0);
}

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
    const label = t(isMic && !S.monitor ? 'cable.monitorOff' : 'cable.title', { s: srcNameByKey(k), o: outNameById(o) });
    g.innerHTML = `<title>${esc(label)}</title><path class="vis${isMic ? ' mic' : ''}${isLive(k) ? '' : ' off'}" d="${d}" stroke="${outColor(o)}"/><path class="hit" d="${d}"/>`;
    g.querySelector('.hit').addEventListener('click', ev => cableMenu(k, o, ev));
    const lvl = levelOf(k, o);
    if (lvl < 100) {
      const [mx, my] = midpoint(p1, p2);
      const b = document.createElementNS('http://www.w3.org/2000/svg', 'g');
      b.setAttribute('class', 'badge');
      b.innerHTML = `<rect x="${mx - 19}" y="${my - 10}" width="38" height="20" rx="10"/><text x="${mx}" y="${my + 4}" text-anchor="middle">${lvl}%</text>`;
      g.append(b);
    }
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
  if (e.button > 0) return;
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
  const s = srcNameByKey(k), on = outNameById(o);
  if (has(k, o)) {
    await api.call('disconnect', { source: k, output: o });
    lastRemoved = { links: [[k, o]] };
    toast(t('toast.disconnected', { s, o: on }), true);
    return;
  }
  if (outputsOf(k).length >= MAX_PER_SOURCE) { toast(t('err.too_many_outputs', { s })); return; }
  try {
    await api.call('connect', { source: k, output: o });
    toast(t('toast.connected', { s, o: on }));
  } catch (err) {
    const code = String(err);
    toast(I18N.en['err.' + code] ? t('err.' + code, { s }) : code);
  }
}

function addOutputMenu(anchor, devices) {
  closeMenu();
  const m = document.createElement('div');
  m.className = 'menu'; m.id = 'menu'; m.setAttribute('role', 'menu');
  m.innerHTML = devices.map(d => `<button role="menuitem" data-id="${esc(d.id)}">${esc(d.name)}</button>`).join('');
  const r = anchor.getBoundingClientRect();
  m.style.position = 'fixed';
  m.style.left = Math.max(8, Math.min(r.left, innerWidth - 268)) + 'px';
  m.style.top = Math.max(8, r.top - 8 - devices.length * 38) + 'px';
  m.onclick = e => {
    const b = e.target.closest('button'); if (!b) return;
    api.call('add_output', { id: b.dataset.id });
    toast(t('toast.added', { n: shortName(devices.find(d => d.id === b.dataset.id).name) }));
    closeMenu(); anchor.focus?.();
  };
  m.onkeydown = e => {
    const items = [...m.querySelectorAll('button')], i = items.indexOf(document.activeElement);
    if (e.key === 'ArrowDown') { items[(i + 1) % items.length].focus(); e.preventDefault(); }
    if (e.key === 'ArrowUp') { items[(i - 1 + items.length) % items.length].focus(); e.preventDefault(); }
    if (e.key === 'Escape') { closeMenu(); anchor.focus?.(); }
  };
  document.body.append(m);
  m.querySelector('button')?.focus();
  setTimeout(() => addEventListener('pointerdown', outside), 0);
}
function outside(e) { if (!e.target.closest('#menu')) closeMenu(); }
function closeMenu() { $('#menu')?.remove(); removeEventListener('pointerdown', outside); }

async function removeOutput(id) {
  const name = outNameById(id);
  const links = await api.call('remove_output', { id });
  lastRemoved = { links, output: id };
  toast(t('toast.removed', { n: name }), true);
}

let toastT;
function toast(msg, undo = false) {
  $('#toastMsg').textContent = msg;
  $('#toastUndo').hidden = !undo;
  $('#toast').hidden = false;
  clearTimeout(toastT);
  toastT = setTimeout(() => { $('#toast').hidden = true; }, undo ? 5000 : 3500);
}
$('#toastUndo').onclick = async () => {
  if (!lastRemoved) return;
  const r = lastRemoved; lastRemoved = null;
  $('#toast').hidden = true;
  if (r.output) await api.call('add_output', { id: r.output });
  for (const [k, o] of r.links) { try { await api.call('connect', { source: k, output: o }); } catch (_) { /* ya estaba */ } }
};

/* ---------- avisos ---------- */
function renderWarnings() {
  const box = $('#warnings');
  box.innerHTML = '';
  for (const w of S.warnings) {
    const p = document.createElement('p');
    const name = w.name === '' ? t('src.mic') : (w.name || '');
    const span = document.createElement('span');
    span.textContent = t('warn.' + w.code, { n: name });
    p.append(span);
    if (w.code === 'parking_suggest' && w.id) {
      p.append(smallBtn(t('warn.parking_use'), () => api.call('use_parking_device', { id: w.id })));
    }
    if (w.code === 'needs_parking' || w.code === 'parking_missing') {
      p.append(smallBtn(t('warn.how'), openBoostWizard));
    }
    box.append(p);
  }
  if (update) {
    const p = document.createElement('p');
    p.className = 'update';
    const span = document.createElement('span');
    span.textContent = t('update.available', { v: update.version });
    const acts = document.createElement('span');
    acts.className = 'acts';
    acts.append(
      smallBtn(t('update.download'), () => api.call('open_url', { url: update.download })),
      smallBtn(t('update.notes'), () => api.call('open_url', { url: update.page })),
      smallBtn(t('update.later'), () => { update = null; renderWarnings(); })
    );
    p.append(span, acts);
    box.append(p);
  }
}
function smallBtn(text, onclick) {
  const b = document.createElement('button');
  b.className = 'btn small';
  b.textContent = text;
  b.onclick = onclick;
  return b;
}

/* ---------- versión nueva (GitHub Releases) ---------- */
const REPO = 'CafeConFenix/MegaMixer';
let update = null;
const semver = v => String(v).replace(/^v/, '').split('.').map(n => parseInt(n, 10) || 0);
function newer(a, b) {
  const x = semver(a), y = semver(b);
  for (let i = 0; i < 3; i++) { if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0); }
  return false;
}
async function checkUpdates() {
  if (!S?.settings.check_updates || !T) return;
  try {
    // La ventana se crea cada vez que se abre desde la bandeja: la respuesta se guarda 6 horas.
    let rel = null;
    try {
      const c = JSON.parse(localStorage.getItem('mm.update') || 'null');
      if (c && Date.now() - c.t < 6 * 3600e3) rel = c.rel;
    } catch (_) { /* sin almacenamiento: se pregunta siempre */ }
    if (!rel) {
      const r = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, { headers: { Accept: 'application/vnd.github+json' } });
      if (!r.ok) return;
      const full = await r.json();
      rel = { tag_name: full.tag_name, html_url: full.html_url, assets: (full.assets || []).map(a => ({ name: a.name, browser_download_url: a.browser_download_url })) };
      try { localStorage.setItem('mm.update', JSON.stringify({ t: Date.now(), rel })); } catch (_) { /* da igual */ }
    }
    if (!newer(rel.tag_name, S.settings.version)) return;
    const arch = S.settings.arch === 'aarch64' ? 'arm64' : 'x64';
    const asset = (rel.assets || []).find(a => a.name.includes(`_${arch}`) && a.name.endsWith('.exe'));
    update = { version: rel.tag_name.replace(/^v/, ''), page: rel.html_url, download: asset ? asset.browser_download_url : rel.html_url };
    renderWarnings();
  } catch (_) { /* sin internet: ya avisará otro día */ }
}

/* ---------- asistente de boost (VB-Cable) ---------- */
function openBoostWizard() { if (!$('#boostWizard').open) $('#boostWizard').showModal(); }
function maybeBoostWizard() {
  if (S?.settings.parking.kind !== 'none') return;
  let shown = false;
  try { shown = localStorage.getItem('mm.boostWizard') === '1'; } catch (_) { }
  if (shown) return;
  try { localStorage.setItem('mm.boostWizard', '1'); } catch (_) { }
  setTimeout(openBoostWizard, 400); // después de soltar el fader
}
$('#bwDownload').onclick = () => api.call('open_url', { url: 'https://vb-audio.com/Cable/' });
$('#bwTryMute').onclick = () => {
  api.call('set_settings', { startMinimized: S.settings.start_minimized, autostart: S.settings.autostart, parking: { kind: 'mute_session' } });
  $('#boostWizard').close();
};
$('#bwClose').onclick = () => $('#boostWizard').close();
$('#btnBoostHelp').onclick = openBoostWizard;

/* ---------- escenas ---------- */
function scenesMenu(anchor) {
  closeMenu();
  const m = document.createElement('div');
  m.className = 'menu'; m.id = 'menu'; m.setAttribute('role', 'menu');
  const items = S.scenes.map(n => `<button role="menuitem" data-scene="${esc(n)}">${esc(n)}</button>`).join('') ||
    `<p class="menu-empty">${esc(t('scene.none'))}</p>`;
  m.innerHTML = items + `<hr><button role="menuitem" data-save="1">${esc(t('scene.saveCurrent'))}</button>`;
  const r = anchor.getBoundingClientRect();
  m.style.position = 'fixed';
  m.style.top = (r.bottom + 6) + 'px';
  m.style.left = Math.max(8, Math.min(r.left, innerWidth - 268)) + 'px';
  m.onclick = e => {
    const b = e.target.closest('button'); if (!b) return;
    closeMenu();
    if (b.dataset.save) return openSceneDialog();
    api.call('apply_scene', { name: b.dataset.scene });
    toast(t('scene.applied', { n: b.dataset.scene }));
  };
  m.onkeydown = e => {
    const list = [...m.querySelectorAll('button')], i = list.indexOf(document.activeElement);
    if (e.key === 'ArrowDown') { list[(i + 1) % list.length].focus(); e.preventDefault(); }
    if (e.key === 'ArrowUp') { list[(i - 1 + list.length) % list.length].focus(); e.preventDefault(); }
    if (e.key === 'Escape') { closeMenu(); anchor.focus(); }
  };
  document.body.append(m);
  m.querySelector('button')?.focus();
  setTimeout(() => addEventListener('pointerdown', outside), 0);
}
function openSceneDialog() {
  const i = $('#sceneName');
  i.value = '';
  i.placeholder = t('scene.placeholder');
  $('#sceneDialog').showModal();
  i.focus();
}
$('#btnScenes').onclick = e => scenesMenu(e.currentTarget);
$('#btnSceneSave2').onclick = openSceneDialog;
$('#sceneCancel').onclick = () => $('#sceneDialog').close();
$('#sceneForm').onsubmit = e => {
  const name = $('#sceneName').value.trim();
  if (!name) { e.preventDefault(); return; }
  api.call('save_scene', { name });
  toast(t('scene.saved', { n: name }));
};

/* ---------- vista compacta ---------- */
$('#btnCompact').onclick = () => api.call('set_compact', { on: !S.settings.compact });

/* ---------- ajustes ---------- */
const options = (list, cur) => list.map(([v, n]) => `<option value="${esc(v)}"${v === cur ? ' selected' : ''}>${esc(n)}</option>`).join('');
function targetList() {
  return S.sources.map(s => [s.key, srcName(s)])
    .concat(S.outputs.map(o => ['out:' + o.id, t('set.outputPrefix', { n: outName(o) })]));
}
function targetLabel(key) {
  if (key.startsWith('out:')) return t('set.outputPrefix', { n: outNameById(key.slice(4)) });
  return srcNameByKey(key);
}

function renderSettings() {
  const st = S.settings;

  $('#optLang').innerHTML = options([['', t('set.langAuto')], ...Object.keys(I18N).map(l => [l, I18N[l]['lang.name']])], st.language || '');

  $('#optAutostart').checked = st.autostart;
  $('#optMinimized').checked = st.start_minimized;

  const mic = $('#optMic');
  mic.innerHTML = S.inputs.length
    ? options([['', t('set.micDefault')], ...S.inputs.map(d => [d.id, d.name])], st.mic_device || '')
    : options([['', t('set.micNone')]], '');
  mic.disabled = !S.inputs.length;
  $('#optDenoise').checked = st.mic_denoise;
  $('#optGate').checked = st.mic_gate;

  const p = st.parking;
  $('#optParking').innerHTML = options([['none', t('set.parkNone')], ['mute_session', t('set.parkMute')],
    ...S.devices.map(d => ['dev:' + d.id, d.name])], p.kind === 'device' ? 'dev:' + p.device : p.kind);

  renderMidi();
  renderScenes();
  renderHotkeys();
  $('#optUpdates').checked = st.check_updates;
  $('#versionInfo').textContent = t('set.version', { v: st.version });

  const g = S.goxlr;
  $('#optGoxlr').checked = g.enabled;
  const status = $('#gxStatus');
  status.classList.toggle('on', g.live.connected);
  status.querySelector('span').textContent = g.live.connected
    ? t('set.goxlrOn', { n: g.live.serial ? ` (${g.live.serial})` : '' })
    : t('set.goxlrOff');
  const targets = [['', t('set.nothing')], ...targetList()];
  const bind = $('#gxBind');
  bind.innerHTML = '';
  bind.hidden = !g.enabled;
  for (const ch of g.channels) {
    const cur = g.bindings.find(b => b.channel === ch)?.target || '';
    const row = document.createElement('div');
    row.style.display = 'contents';
    const v = g.live.volumes[ch];
    row.innerHTML = `<span>${esc(ch)}</span><select aria-label="GoXLR ${esc(ch)}">${options(targets, cur)}</select><em>${v == null ? '–' : v + ' %'}</em>`;
    row.querySelector('select').onchange = e => api.call('set_goxlr_binding', { channel: ch, target: e.target.value || null });
    bind.append(row);
  }
}

function renderMidi() {
  const md = S.midi;
  $('#optMidi').checked = md.enabled;
  const ports = md.live.ports;
  $('#midiPorts').textContent = ports.length ? t('set.midiPorts', { n: ports.join(', ') }) : t('set.midiPortsNone');
  $('#midiPorts').hidden = !md.enabled;

  const learning = md.live.learning;
  $('#midiAdd').hidden = !md.enabled || !!learning;
  $('#midiLearning').hidden = !md.enabled || !learning;
  if (!learning) {
    const tgt = $('#midiTarget'), act = $('#midiAction');
    const keepT = tgt.value, keepA = act.value || 'volume';
    const list = targetList();
    tgt.innerHTML = options(list, list.some(([k]) => k === keepT) ? keepT : list[0]?.[0]);
    act.innerHTML = options([['volume', t('set.midiVolume')], ['mute', t('set.midiMute')]], keepA);
    $('#midiLearn').disabled = !list.length;
  }

  const ul = $('#midiList');
  ul.hidden = !md.enabled;
  ul.innerHTML = '';
  if (!md.bindings.length) {
    const li = document.createElement('li');
    li.className = 'muted';
    li.textContent = t('set.midiEmpty');
    ul.append(li);
  }
  md.bindings.forEach((b, i) => {
    const li = document.createElement('li');
    li.innerHTML = `<code>${esc(b.label)}</code><span>${esc(targetLabel(b.target))}</span><em>${esc(t(b.action === 'mute' ? 'set.midiMute' : 'set.midiVolume'))}</em>`;
    const del = document.createElement('button');
    del.className = 'icon-btn';
    del.innerHTML = ICONS.trash;
    del.setAttribute('aria-label', t('set.midiRemove'));
    del.title = t('set.midiRemove');
    del.onclick = () => api.call('midi_remove_binding', { index: i });
    li.append(del);
    ul.append(li);
  });
}

function renderScenes() {
  const ul = $('#sceneList');
  ul.innerHTML = '';
  if (!S.scenes.length) {
    const li = document.createElement('li');
    li.className = 'muted';
    li.textContent = t('scene.none');
    ul.append(li);
  }
  for (const n of S.scenes) {
    const li = document.createElement('li');
    li.className = 'scene';
    const name = document.createElement('span');
    name.textContent = n;
    const go = smallBtn(t('scene.apply'), () => { api.call('apply_scene', { name: n }); toast(t('scene.applied', { n })); });
    const del = document.createElement('button');
    del.className = 'icon-btn';
    del.innerHTML = ICONS.trash;
    del.setAttribute('aria-label', t('scene.delete', { n }));
    del.title = t('scene.delete', { n });
    del.onclick = () => { api.call('delete_scene', { name: n }); toast(t('scene.deleted', { n })); };
    li.append(name, go, del);
    ul.append(li);
  }
}

/* ---------- atajos de teclado ---------- */
const HK_ACTIONS = ['toggle_mute', 'volume_up', 'volume_down', 'scene', 'toggle_window'];
let recording = false;

function hkTargets(kind) {
  if (kind === 'scene') return S.scenes.map(n => [n, n]);
  if (kind === 'toggle_window') return [];
  return targetList();
}
function hkDescribe(a) {
  const what = t('hk.' + a.kind);
  if (a.kind === 'toggle_window') return what;
  if (a.kind === 'scene') return `${what}: ${a.name}`;
  return `${what}: ${targetLabel(a.target)}`;
}
const keyLabel = k => k.split('+').map(p => p.replace(/^Key/, '').replace(/^Digit/, '').replace(/^Arrow/, '')
  .replace('Super', 'Win').replace('Shift', LANG === 'es' ? 'Mayús' : 'Shift'))
  .map(p => `<kbd>${esc(p)}</kbd>`).join(' + ');

function renderHotkeys() {
  const act = $('#hkAction'), tgt = $('#hkTarget');
  const keepA = act.value || 'toggle_mute';
  act.innerHTML = options(HK_ACTIONS.map(k => [k, t('hk.' + k)]), keepA);
  const list = hkTargets(act.value);
  const keepT = tgt.value;
  tgt.innerHTML = options(list, list.some(([k]) => k === keepT) ? keepT : list[0]?.[0]);
  tgt.hidden = act.value === 'toggle_window';
  $('#hkRecord').disabled = act.value !== 'toggle_window' && !list.length;
  $('#hkAdd').hidden = recording;
  $('#hkRecording').hidden = !recording;

  const ul = $('#hkList');
  ul.innerHTML = '';
  if (!S.hotkeys.length) {
    const li = document.createElement('li');
    li.className = 'muted';
    li.textContent = t('set.hkEmpty');
    ul.append(li);
  }
  S.hotkeys.forEach((h, i) => {
    const li = document.createElement('li');
    const bad = S.hotkey_errors.includes(h.keys);
    li.className = bad ? 'err' : '';
    li.innerHTML = `<code>${keyLabel(h.keys)}</code><span>${esc(hkDescribe(h.action))}</span><em></em>`;
    const del = document.createElement('button');
    del.className = 'icon-btn';
    del.innerHTML = ICONS.trash;
    del.setAttribute('aria-label', t('set.hkRemove'));
    del.title = t('set.hkRemove');
    del.onclick = () => api.call('set_hotkeys', { hotkeys: S.hotkeys.filter((_, j) => j !== i) });
    li.append(del);
    if (bad) {
      const why = document.createElement('em');
      why.className = 'why';
      why.textContent = t('set.hkTaken');
      li.append(why);
    }
    ul.append(li);
  });
}
$('#hkAction').onchange = renderHotkeys;
$('#hkRecord').onclick = () => { recording = true; renderHotkeys(); };
$('#hkCancel').onclick = () => { recording = false; renderHotkeys(); };

/* Convierte una pulsación en "Ctrl+Alt+KeyM" (el formato que entiende Windows en Mega Mixer). */
function comboFrom(e) {
  if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph'].includes(e.key)) return null; // aún solo modificadores
  const mods = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Super');
  const fkey = /^F\d{1,2}$/.test(e.code);
  if (!mods.length && !fkey) return { error: t('set.hkNeedMod') };
  return { keys: [...mods, e.code].join('+') };
}
document.addEventListener('keydown', e => {
  if (!recording) return;
  e.preventDefault(); e.stopPropagation();
  if (e.key === 'Escape') { recording = false; renderHotkeys(); return; }
  const c = comboFrom(e);
  if (!c) return;
  if (c.error) { toast(c.error); return; }
  const kind = $('#hkAction').value, target = $('#hkTarget').value;
  const action = kind === 'toggle_window' ? { kind } : kind === 'scene' ? { kind, name: target } : { kind, target };
  const hotkeys = S.hotkeys.filter(h => h.keys !== c.keys).concat([{ keys: c.keys, action }]);
  recording = false;
  api.call('set_hotkeys', { hotkeys });
}, true);

function saveSettings() {
  const v = $('#optParking').value;
  const parking = v === 'none' ? { kind: 'none' } : v === 'mute_session' ? { kind: 'mute_session' } : { kind: 'device', device: v.slice(4) };
  api.call('set_settings', { startMinimized: $('#optMinimized').checked, autostart: $('#optAutostart').checked, parking });
}
$('#optLang').onchange = e => api.call('set_language', { lang: e.target.value || null });
$('#optAutostart').onchange = saveSettings;
$('#optMinimized').onchange = saveSettings;
$('#optParking').onchange = saveSettings;
$('#optMic').onchange = e => api.call('set_mic_device', { id: e.target.value || null });
$('#optDenoise').onchange = $('#optGate').onchange = () =>
  api.call('set_mic_fx', { denoise: $('#optDenoise').checked, gate: $('#optGate').checked });
$('#optUpdates').onchange = e => { api.call('set_check_updates', { on: e.target.checked }); if (!e.target.checked) { update = null; renderWarnings(); } };
$('#btnDiag').onclick = async () => {
  try {
    const text = await api.call('get_diagnostics');
    await navigator.clipboard.writeText(text);
    toast(t('toast.diagCopied'));
  } catch (_) { toast(t('toast.diagFail')); }
};
$('#btnIssue').onclick = () => api.call('open_url', { url: `https://github.com/${REPO}/issues/new/choose` });
$('#optMidi').onchange = e => api.call('set_midi_enabled', { on: e.target.checked });
$('#midiLearn').onclick = () => {
  const target = $('#midiTarget').value;
  if (target) api.call('midi_learn', { target, action: $('#midiAction').value || 'volume' });
};
$('#midiCancel').onclick = () => api.call('midi_cancel_learn');
$('#optGoxlr').onchange = e => api.call('set_goxlr_enabled', { on: e.target.checked });
$('#btnResetWin').onclick = () => { api.call('reset_windows_routing'); toast(t('toast.reset')); };
$('#btnQuit').onclick = () => api.call('quit');
$('#btnSettings').onclick = () => { renderSettings(); $('#settings').showModal(); };
$('#btnSetDone').onclick = () => $('#settings').close();
$('#settings').addEventListener('close', () => {
  if (S?.midi.live.learning) api.call('midi_cancel_learn');
  recording = false;
});
$('#btnMin').onclick = () => api.win().minimize();
$('#btnClose').onclick = () => api.win().close();

/* ---------- arranque ---------- */
function render() {
  if (!S) return;
  document.body.classList.toggle('compact', S.settings.compact);
  $('#btnCompact').setAttribute('aria-pressed', S.settings.compact);
  renderWarnings();
  renderMixer();
  if ($('#fxDialog').open) renderFx();
  renderBay();
  if ($('#settings').open && !document.activeElement?.closest('#settings select')) renderSettings();
}
addEventListener('resize', () => S && drawCables());
document.addEventListener('contextmenu', e => { if (T) e.preventDefault(); });

LANG = resolveLang(null);
applyStatic();
(async () => {
  api.on('state', setState);
  api.on('meters', onMeters);
  setState(await api.call('get_state'));
  setTimeout(checkUpdates, 5000);
})();

/* ---------- datos de ejemplo (solo en navegador, sin el programa) ---------- */
function demoApi() {
  const q = new URLSearchParams(location.search);
  const scenario = q.get('scenario') || 'goxlr';
  const dev = (id, name, def = false) => ({ id, name, is_default: def });
  const app = (exe, name, vol) => ({ key: 'app:' + exe, name, sub: exe, kind: 'app', vol, max: 200, mute: false });
  const sys = { key: 'app:#system', name: '', sub: null, kind: 'system', vol: 40, max: 200, mute: false };
  const out = (id, name, vol, goxlr = null) => ({ id, name, vol, mute: false, goxlr, present: true });
  const gxChannels = ['Mic', 'LineIn', 'Console', 'System', 'Game', 'Chat', 'Sample', 'Music', 'Headphones', 'MicMonitor', 'LineOut'];
  const base = {
    monitor: false,
    levels: [],
    settings: { autostart: true, start_minimized: true, parking: { kind: 'none' }, mic_device: null, language: null, system_language: q.get('lang') || navigator.language.slice(0, 2),
      mic_denoise: false, mic_gate: false, compact: q.get('compact') === '1', check_updates: true, version: '0.3.7', arch: 'x86_64' },
    goxlr: { enabled: true, live: { connected: false, serial: null, volumes: {} }, bindings: [], channels: gxChannels },
    midi: { enabled: true, live: { ports: [], learning: null }, bindings: [] },
    warnings: [],
    scenes: scenario === 'goxlr' ? ['Gaming', 'Streaming'] : [],
    hotkeys: scenario === 'goxlr' ? [{ keys: 'Ctrl+Alt+KeyM', action: { kind: 'toggle_mute', target: 'mic' } }] : [],
    hotkey_errors: []
  };
  let st;
  if (scenario === 'empty') {
    // Un PC sin tarjeta de sonido ni nada conectado.
    st = { ...base, sources: [], outputs: [], devices: [], inputs: [], links: [], warnings: [{ code: 'no_outputs', name: null, id: null }] };
  } else if (scenario === 'basic') {
    // Un portátil normal: altavoces, auriculares Bluetooth y el micrófono integrado.
    st = {
      ...base,
      sources: [app('chrome.exe', 'Chrome', 80), app('spotify.exe', 'Spotify', 60), sys, { key: 'mic', name: '', sub: 'Microphone Array (Realtek(R) Audio)', kind: 'mic', vol: 100, max: 200, mute: false }],
      outputs: [out('spk', 'Speakers (Realtek(R) Audio)', 70)],
      devices: [dev('spk', 'Speakers (Realtek(R) Audio)', true), dev('bt', 'Headphones (WH-1000XM4 Stereo)')],
      inputs: [dev('mic', 'Microphone Array (Realtek(R) Audio)', true)],
      links: [['app:chrome.exe', 'spk'], ['app:spotify.exe', 'spk'], ['app:#system', 'spk']]
    };
  } else {
    st = {
      ...base,
      sources: [app('chrome.exe', 'Chrome', 72), app('discord.exe', 'Discord', 140), app('spotify.exe', 'Spotify', 55), app('cyberpunk2077.exe', 'Cyberpunk2077', 80),
        sys, { key: 'mic', name: '', sub: 'Mic (TC-HELICON GoXLR)', kind: 'mic', vol: 100, max: 200, mute: false }],
      outputs: [out('g-sys', 'System (TC-HELICON GoXLR)', 78, 'System'), out('g-game', 'Game (TC-HELICON GoXLR)', 90, 'Game'),
        out('g-chat', 'Chat (TC-HELICON GoXLR)', 85, 'Chat'), out('tv', 'LG TV (NVIDIA High Definition Audio)', 70)],
      devices: [dev('g-sys', 'System (TC-HELICON GoXLR)', true), dev('g-game', 'Game (TC-HELICON GoXLR)'), dev('g-chat', 'Chat (TC-HELICON GoXLR)'),
        dev('g-music', 'Music (TC-HELICON GoXLR)'), dev('tv', 'LG TV (NVIDIA High Definition Audio)'), dev('cable', 'CABLE Input (VB-Audio Virtual Cable)')],
      inputs: [dev('mic', 'Mic (TC-HELICON GoXLR)', true)],
      links: [['app:chrome.exe', 'g-sys'], ['app:discord.exe', 'g-chat'], ['app:spotify.exe', 'g-sys'], ['app:spotify.exe', 'tv'],
        ['app:cyberpunk2077.exe', 'g-game'], ['app:#system', 'g-sys'], ['mic', 'g-chat']],
      goxlr: { enabled: true, live: { connected: true, serial: 'S220202153DI7', volumes: { System: 78, Game: 90, Chat: 85, Music: 60, Sample: 40, Mic: 100 } },
        bindings: [{ channel: 'Sample', target: 'out:tv' }], channels: gxChannels },
      midi: { enabled: true, live: { ports: ['nanoKONTROL2'], learning: null },
        bindings: [{ kind: 'cc', channel: 0, number: 0, action: 'volume', target: 'app:discord.exe', label: 'CC 0 · ch 1' }] },
      warnings: [{ code: 'parking_suggest', name: 'CABLE Input (VB-Audio Virtual Cable)', id: 'cable' }]
    };
  }
  st.order = []; st.fx_routed = ['app:chrome.exe', 'mic']; st.fx = {}; st.fx_scanned = false; st.fx_scanning = false; st.fx_folders = [];
  st.fx_catalog = [
    { path: 'C:\\Program Files\\Common Files\\VST3\\ReaEQ.vst3', class_id: 'A1', name: 'ReaEQ', vendor: 'Cockos' },
    { path: 'C:\\Program Files\\Common Files\\VST3\\TDR Nova.vst3', class_id: 'B2', name: 'TDR Nova', vendor: 'Tokyo Dawn Labs' },
    { path: 'C:\\Program Files\\Common Files\\VST3\\ValhallaSupermassive.vst3', class_id: 'C3', name: 'ValhallaSupermassive', vendor: 'Valhalla DSP' }
  ];
  const subs = {};
  const emit = (ev, p) => (subs[ev] || []).forEach(f => f(p));
  const clone = () => JSON.parse(JSON.stringify(st));
  const findTarget = target => target.startsWith('out:') ? st.outputs.find(o => 'out:' + o.id === target) : st.sources.find(s => s.key === target);
  let nextCc = 1, nextFx = 1;
  const handlers = {
    get_state: clone,
    connect: ({ source, output }) => {
      if (st.links.some(l => l[0] === source && l[1] === output)) throw 'already_linked';
      if (st.links.filter(l => l[0] === source).length >= 3) throw 'too_many_outputs';
      st.links.push([source, output]);
    },
    disconnect: ({ source, output }) => {
      st.links = st.links.filter(l => !(l[0] === source && l[1] === output));
      st.levels = st.levels.filter(l => !(l[0] === source && l[1] === output));
    },
    set_order: ({ order }) => { st.order = order; },
    set_link_level: ({ source, output, value }) => {
      st.levels = st.levels.filter(l => !(l[0] === source && l[1] === output));
      if (value < 100) st.levels.push([source, output, value]);
    },
    set_volume: ({ target, value }) => { const x = findTarget(target); if (x) x.vol = value; },
    set_mute: ({ target, mute }) => { const x = findTarget(target); if (x) x.mute = mute; },
    set_monitor: ({ on }) => { st.monitor = on; },
    add_output: ({ id }) => {
      const d = st.devices.find(x => x.id === id);
      if (d && !st.outputs.some(o => o.id === id)) st.outputs.push(out(id, d.name, 80, (d.name.match(/^(System|Game|Chat|Music|Sample) \(.*GoXLR/) || [])[1] || null));
    },
    remove_output: ({ id }) => { const gone = st.links.filter(l => l[1] === id); st.links = st.links.filter(l => l[1] !== id); st.outputs = st.outputs.filter(o => o.id !== id); return gone; },
    set_settings: ({ startMinimized, autostart, parking }) => {
      Object.assign(st.settings, { start_minimized: startMinimized, autostart, parking });
      if (parking.kind === 'device') st.warnings = st.warnings.filter(w => w.code !== 'parking_suggest');
    },
    use_parking_device: ({ id }) => { st.settings.parking = { kind: 'device', device: id }; st.warnings = st.warnings.filter(w => w.code !== 'parking_suggest'); },
    set_mic_device: ({ id }) => { st.settings.mic_device = id; },
    set_language: ({ lang }) => { st.settings.language = lang; },
    set_goxlr_enabled: ({ on }) => { st.goxlr.enabled = on; },
    set_goxlr_binding: ({ channel, target }) => { st.goxlr.bindings = st.goxlr.bindings.filter(b => b.channel !== channel); if (target) st.goxlr.bindings.push({ channel, target }); },
    set_midi_enabled: ({ on }) => { st.midi.enabled = on; if (!on) st.midi.live.learning = null; },
    midi_learn: ({ target, action }) => {
      st.midi.live.learning = { target, action };
      // Simula que el usuario mueve un fader al cabo de un momento.
      setTimeout(() => {
        if (!st.midi.live.learning) return;
        const n = nextCc++;
        const kind = action === 'mute' ? 'note' : 'cc';
        st.midi.bindings.push({ kind, channel: 0, number: n, action, target, label: `${kind === 'cc' ? 'CC' : 'Note'} ${n} · ch 1` });
        st.midi.live.learning = null;
        emit('state', clone());
      }, 1500);
    },
    midi_cancel_learn: () => { st.midi.live.learning = null; },
    midi_remove_binding: ({ index }) => { st.midi.bindings.splice(index, 1); },
    save_scene: ({ name }) => { if (!st.scenes.includes(name)) st.scenes.push(name); },
    apply_scene: () => { },
    delete_scene: ({ name }) => { st.scenes = st.scenes.filter(n => n !== name); },
    set_hotkeys: ({ hotkeys }) => { st.hotkeys = hotkeys; },
    set_mic_fx: ({ denoise, gate }) => { Object.assign(st.settings, { mic_denoise: denoise, mic_gate: gate }); },
    fx_scan: () => {
      st.fx_scanning = true;
      setTimeout(() => { st.fx_scanning = false; st.fx_scanned = true; emit('state', clone()); }, 700);
    },
    fx_add: ({ target, name }) => { (st.fx[target] ||= []).push({ uid: nextFx++, name, bypass: false, status: 'ready', has_editor: true, error: null, audio: 'changed' }); },
    fx_remove: ({ uid }) => { for (const k of Object.keys(st.fx)) { st.fx[k] = st.fx[k].filter(s => s.uid !== uid); if (!st.fx[k].length) delete st.fx[k]; } },
    fx_move: ({ uid, dir }) => { for (const l of Object.values(st.fx)) { const i = l.findIndex(s => s.uid === uid); if (i >= 0 && l[i + dir]) [l[i], l[i + dir]] = [l[i + dir], l[i]]; } },
    fx_bypass: ({ uid, on }) => { for (const l of Object.values(st.fx)) for (const s of l) if (s.uid === uid) s.bypass = on; },
    fx_open: () => { },
    fx_set_folders: ({ folders }) => { st.fx_folders = folders.map(f => f.trim()).filter(Boolean); },
    set_compact: ({ on }) => { st.settings.compact = on; },
    set_check_updates: ({ on }) => { st.settings.check_updates = on; },
    open_url: ({ url }) => { window.open(url, '_blank', 'noopener'); },
    get_diagnostics: () => 'Mega Mixer 0.1.1 (demo)',
    reset_windows_routing: () => { }, quit: () => { }
  };
  let tick = 0;
  setInterval(() => {
    tick++;
    const lv = {};
    st.sources.forEach((s, i) => {
      const live = st.links.some(l => l[0] === s.key) && (s.key !== 'mic' || st.monitor) && !s.mute;
      lv[s.key] = live ? Math.min(1, s.vol / 125 * (.55 + .45 * Math.abs(Math.sin(tick * .09 + i * 1.7)))) : 0;
    });
    st.outputs.forEach(o => {
      const srcs = st.links.filter(l => l[1] === o.id).map(l => lv[l[0]] || 0);
      lv['out:' + o.id] = o.mute ? 0 : Math.min(1, Math.max(0, ...srcs) * o.vol / 100);
    });
    emit('meters', lv);
  }, 70);
  return {
    call: async (cmd, args = {}) => { const r = handlers[cmd](args); if (cmd !== 'get_state') setTimeout(() => emit('state', clone()), 0); return r; },
    on: (ev, fn) => { (subs[ev] ||= []).push(fn); },
    win: () => ({ minimize() { }, hide() { }, close() { } })
  };
}
