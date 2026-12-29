import '@fontsource-variable/hanken-grotesk';
import './style.css';
import { about } from './about';
import { allowed, getTable, onPicture, onState, send, sendLook, sendView, tryLook } from './api';
import * as color from './color';
import { drawLens, hasPicture } from './lens';
import * as L from './look';
import * as m from './model';
import { Painter } from './paint';
import { Queue } from './queue';
import { Player } from './video';
import * as V from './view';

const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector<T>(s)!;
const { esc } = m;
const dark = matchMedia('(prefers-color-scheme:dark)');
let s: m.Snapshot | null = null;
const ui = {
  open: null as number | string | null, part: 'Picture' as L.Part, picking: false, naming: false, bin: '', drop: '', original: false, can: null as number[] | null, asking: false, pending: false, error: '', marks: 0, panel: localStorage.getItem('panel') !== 'off', shape: 16 / 9, picture: false, seen: '',
  theme: (localStorage.getItem('theme') ?? 'system') as m.Theme, last: {} as Partial<Record<m.Group, number>>,
};

const svg = (p: string) => `<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${p}</svg>`;
const ICON = {
  light: svg('<circle cx="10" cy="10" r="3.4"/><path d="M10 2v1.6M10 16.4V18M2 10h1.6M16.4 10H18M4.3 4.3l1.2 1.2M14.5 14.5l1.2 1.2M15.7 4.3l-1.2 1.2M5.5 14.5l-1.2 1.2"/>'),
  dark: svg('<path d="M16.5 12A7 7 0 0 1 8 3.5a7 7 0 1 0 8.5 8.5Z"/>'),
  system: svg('<rect x="2.5" y="3.5" width="15" height="10.5" rx="2"/><path d="M7 17h6"/>'),
  about: svg('<circle cx="10" cy="10" r="7.5"/><path d="M10 9.2v4.3M10 6.3v.1"/>'),
  panel: svg('<rect x="2.5" y="3.5" width="15" height="13" rx="3"/><path d="M12.5 3.5v13"/>'),
};

const painter = new Painter($<HTMLCanvasElement>('#view'));
/** Replaces a part of the page only when it changed, and keeps keyboard focus and scroll. */
const drawn = new Map<string, string>();
function put(where: string, html: string): boolean {
  if (drawn.get(where) === html) return false;
  drawn.set(where, html);
  const el = $(where), f = document.activeElement as HTMLElement | null, scroll = el.querySelector('.scroll')?.scrollTop ?? 0;
  const key = f && el.contains(f) ? [...f.attributes].filter(a => a.name.startsWith('data-')).map(a => `[${a.name}="${CSS.escape(a.value)}"]`).join('') : '';
  el.innerHTML = html;
  const box = el.querySelector('.scroll');
  if (box) box.scrollTop = scroll;
  if (key) el.querySelector<HTMLElement>(key)?.focus({ preventScroll: true });
  return true;
}

function render() {
  document.documentElement.dataset.theme = ui.theme === 'system' ? (dark.matches ? 'dark' : 'light') : ui.theme;
  const on = !!s?.connected, off = !on;
  const web = on && s!.mode === 'webcam', cam = on && m.isCam(s);
  $('#stage').hidden = $('#dock').hidden = $('#panel').hidden = off;
  $('#page').hidden = on;
  $('#stage').classList.toggle('open', ui.open !== null);
  $('#shell').className = 'shell' + (off || s!.recording || !ui.panel ? ' nopanel' : '') + (on && s!.recording ? ' live' : '');
  $('#shell').toggleAttribute('data-pending', ui.pending);
  put('#top', `<div class="chip">${on ? `<b>${esc(s!.model)}</b><small>${m.power(s!)}</small>` : '<b>No camera</b>'}</div>${on ? `<div class="seg" role="group" aria-label="Tabs">${m.TABS.map(([t, n]) => `<button data-mode="${t}" aria-pressed="${web === (t === 'webcam')}" ${s!.recording ? 'disabled' : ''}>${n}</button>`).join('')}</div>` : '<span></span>'}
    <div class="tools">${on ? `<span class="left">${web ? m.output(s!) : cam ? '' : m.left(s!)}</span>` : ''}<button class="icon" data-do="theme" aria-label="Theme: ${ui.theme}. Change" title="Theme: ${ui.theme}">${ICON[ui.theme]}</button>
    <button class="icon ${s?.update?.newer ? 'new' : ''}" data-do="about" aria-label="About${s?.update?.newer ? `. Version ${esc(s.update.version)} is here` : ''}" title="${s?.update?.newer ? `Version ${esc(s.update.version)} is here` : 'About'}">${s?.update?.newer ? 'Update' : ICON.about}</button>
    ${on ? `<button class="icon" data-do="panel" aria-pressed="${ui.panel}" aria-label="Show or hide settings" title="Show or hide settings">${ICON.panel}</button>` : ''}</div>`);
  if (s && $<HTMLDialogElement>('#about').open) put('#about', about(s));
  if (off) { ui.open = null; ui.picture = false; put('#page', offline()); $('#page').className = 'page off'; put('#toast', ''); return; }
  put('#toast', toast(s!));
  if (put('#dock', cam && !s!.recording ? camDock(s!) : dock(s!)) && ui.open !== null) putPop();
  if (put('#panel', web ? webPanel(s!) : panel(s!)) && web) styles();
  color.sync($('#shell'), look);
  V.sync($('#shell'), view);
  document.querySelectorAll<HTMLElement>('[data-own]').forEach(e => { const p = mine(e.dataset.own!); e.setAttribute('aria-pressed', String(!!p && L.same(p.look, look) && (!p.view || JSON.stringify(p.view) === JSON.stringify(view)) && p.lens === s!.webcam.lens)); });
  $('#cmp').hidden = !web || !painter.colors || !L.changed(look) || !ui.picture || s!.frozen;
  $('#frz').hidden = !web || !ui.picture;
  $('#frz').textContent = on && s!.frozen ? 'Frozen. Click to go on' : 'Freeze';
  $('#pic').classList.toggle('still', web && s!.frozen);
  $('#pic').classList.toggle('room', web && place.some((v, i) => Math.abs(v - V.WHOLE[i]) > .01));
  $('#pic').classList.toggle('picking', ui.picking);
  $('#nopic').textContent = ui.picture && (s!.previewLive || web && s!.frozen) ? '' : s!.videoError ? s!.videoError : s!.recording ? 'Recording. The live picture is not available right now.' : 'Waiting for the live picture';
  fit();
}

const offline = () => `<div class="offcard"><h1>Connect your camera</h1><ol><li>Plug it into this computer with a USB-C data cable. Charge-only cables won't work.</li><li>Turn the camera on.</li>
  <li>On the camera, set USB to GoPro Connect, not MTP.</li><li>Close GoPro's own Webcam app.</li></ol><p role="status">Looking for the camera. It connects by itself.</p></div>`;

const camDock = (s: m.Snapshot) => `<div class="dock">${s.mode === 'webcam' ? `<div class="seg modes" role="group" aria-label="Controls">${L.PARTS.map(p => `<button data-part="${p}" aria-pressed="${ui.part === p}">${p}</button>`).join('')}</div>` : ''}<div class="tiles">${s.mode === 'webcam' && ui.part !== 'Picture' ? color.tiles(ui.part, ui.open) : m.camTiles.map(i => `<button class="tile" data-open="${i}" aria-expanded="${ui.open === i}"><span>${m.settingName(i)}</span><b>${m.camLabel(s, i)}</b></button>`).join('') + (s.mode === 'webcam' ? V.tiles(ui.open) : '')}</div>${s.mode === 'computer' ? '<button class="shutter" data-do="record" aria-label="Record"><i></i></button>' : ''}</div>${ui.open === null ? '' : typeof ui.open === 'string' ? V.isPop(ui.open) ? V.pop(ui.open) : color.pop(ui.open, s.filters) : pop(s, ui.open)}`;
function dock(s: m.Snapshot): string {
  const t = m.tiles(s);
  if (s.recording) return `<div class="dock"><div class="clock" role="timer">${m.timer(s.recordSeconds)}</div><div class="sum"><b>Recording</b>${m.isCam(s) ? m.camTiles.map(i => m.camLabel(s, i)).join(', ') : t.filter(i => i !== m.ID.shape).map(i => m.label(s, i)).join(', ')}</div>
    ${m.isCam(s) ? '' : `<button class="soft" data-do="mark">Mark highlight${ui.marks ? ` (${ui.marks})` : ''}</button>`}<button class="shutter on" data-do="stop" aria-label="Stop recording"><i></i></button></div>`;
  const photo = s.group === 'photo', no = s.hot || s.card !== 'ok';
  return `<div class="dock"><div class="seg modes" role="group" aria-label="Capture mode">${m.GROUPS.map(([g, n]) => `<button data-group="${g}" aria-pressed="${s.group === g}">${n}</button>`).join('')}</div>
    <div class="tiles">${t.map(i => `<button class="tile" data-open="${i}" aria-expanded="${ui.open === i}"><span>${m.settingName(i)}</span><b>${esc(m.label(s, i))}</b></button>`).join('')}</div>
    <button class="shutter ${photo ? 'photo' : ''}" data-do="record" aria-label="${photo ? 'Take photo' : 'Record'}" ${no ? 'disabled' : ''}><i></i></button></div>${typeof ui.open === 'number' ? pop(s, ui.open) : ''}`;
}
function pop(s: m.Snapshot, id: number): string {
  const cam = m.isCam(s), o = cam ? m.camOptions(id) : m.options(s, id, ui.can), now = cam ? m.camValue(s, id) : s.settings[id], lens = m.isLens(id);
  const body = ui.asking && id === m.ID.res ? '<p class="note">Asking the camera what fits.</p>'
    : lens ? `<div class="lenses ${cam ? 'four' : ''}">${o.map(x => `<button class="lens ${hasPicture(x.name) ? '' : 'plain'}" data-option="${x.id}" aria-pressed="${x.id === now}" ${x.off ? 'disabled' : ''}>${hasPicture(x.name) ? `<canvas data-lens="${esc(x.name)}"></canvas>` : ''}<span>${esc(x.name)}</span></button>`).join('')}</div>`
    : `<div class="row">${o.map(x => `<button class="opt" data-option="${x.id}" aria-pressed="${x.id === now}" ${x.off ? 'disabled' : ''}>${esc(x.name)}${x.note ? `<small>${x.note}</small>` : ''}</button>`).join('')}</div>`;
  return `<div class="pop" role="group" aria-label="${m.settingName(id)}">${body}${o.some(x => x.off) ? "<p class=\"note\">Your camera doesn't allow the dimmed options with the current settings.</p>" : ''}</div>`;
}
const tileOf = (id: number | string | null) => typeof id === 'string' ? `[data-color="${id}"]` : `[data-open="${id}"]`;
/** Puts the open list above the setting it belongs to. */
function putPop() {
  const p = document.querySelector<HTMLElement>('.pop'), tile = document.querySelector(tileOf(ui.open));
  if (!p || !tile) return;
  const d = $('#dock').getBoundingClientRect();
  p.style.left = Math.max(16, Math.min(tile.getBoundingClientRect().left - d.left, d.width - p.offsetWidth - 16)) + 'px';
  p.querySelectorAll<HTMLCanvasElement>('[data-lens]').forEach(c => drawLens(c, c.dataset.lens!));
  if (ui.open === 'filter') void thumbs();
}

const webPanel = (s: m.Snapshot) => `<div class="scroll"><section><h2>Your presets</h2>${color.own(s.ownPresets, ui.naming, s.desktop && s.hotkeys)}</section><section><h2>Presets</h2>${color.presets()}<button class="soft wide" data-do="reset">Reset all colors</button><p class="tip">Zoom, OBS and other apps get these colors. Recordings keep the camera's own.</p></section>
  <section><h2>Settings</h2><label class="line check"><input type="checkbox" data-do="gpu" ${s.gpu ? 'checked' : ''}><span>Use graphics card</span></label><p class="tip">${s.gpuName ? `${esc(s.gpuName)}<br>` : ''}${s.gpu ? 'Keeps the load on the processor low.' : 'The processor does the video work now.'}</p>${s.desktop ? `
  <label class="line check"><input type="checkbox" data-do="hotkeys" ${s.hotkeys ? 'checked' : ''}><span>Hotkeys</span></label><p class="tip">Ctrl+Alt+1 to 9 for your presets and Ctrl+Alt+F to freeze, also inside games and other apps.</p>
  <label class="line check"><input type="checkbox" data-do="autostart" ${s.autostart ? 'checked' : ''}><span>Start with the computer</span></label><p class="tip">Opens in the tray, ready for other apps.${s.desktopNote ? `<br><b>${esc(s.desktopNote)}</b>` : ''}</p>` : ''}</section></div>`;
function panel(s: m.Snapshot): string {
  if (s.recording) return drawn.get('#panel') ?? '';
  const here = s.mode === 'computer', to = `<section><h2>Record to</h2><div class="seg" role="group" aria-label="Record to">${m.PLACES.map(([p, n]) => `<button data-mode="${p}" aria-pressed="${s.mode === p}">${n}</button>`).join('')}</div><p class="tip">${m.PLACES.find(p => p[0] === s.mode)?.[2] ?? ''}</p>${here ? '' : `<label class="line"><span>Transfer to this computer</span><input class="switch" type="checkbox" role="switch" data-do="auto" ${s.autoCopy ? 'checked' : ''}></label><p class="tip">${s.autoCopy ? `Each recording is copied to ${esc(s.saveDir)}. The camera keeps its copy.` : 'Recordings stay on the camera.'}</p>`}</section>`;
  if (here) return `<div class="scroll">${to}<section><h2>Saved in</h2><p class="tip path">${esc(s.saveDir)}</p><button class="soft wide" data-do="folder">Open folder</button></section></div>`;
  const row = (id: number) => {
    const o = m.options(s, id, null), now = s.settings[id], name = m.settingName(id)!;
    return o.length > 3 ? `<label class="line"><span>${name}</span><select data-setting="${id}">${o.map(x => `<option value="${x.id}" ${x.id === now ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}</select></label>`
      : `<div class="f"><span>${name}</span><div class="seg" role="group" aria-label="${name}">${o.map(x => `<button data-setting="${id}" data-value="${x.id}" aria-pressed="${x.id === now}">${esc(x.name)}</button>`).join('')}</div></div>`;
  };
  return `<div class="scroll">${to}${s.clockWrong ? `<section class="warn"><h2>Camera clock is wrong</h2><p>It says ${esc(m.day(s.clockWrong))}, so new files will get the wrong date.</p><button data-do="clock">Set to this computer's time</button></section>` : ''}
    <section><h2>Presets</h2><div class="presets">${s.presets.filter(p => p.group === s.group).map(p => `<button class="preset" data-preset="${p.id}" aria-pressed="${p.id === s.preset}"><b>${esc(p.name)}</b><span>${esc(m.summary(s, p))}</span></button>`).join('')}</div></section>
    <section><h2>Settings</h2>${m.extras(s).map(row).join('')}</section></div>`;
}

function toast(s: m.Snapshot): string {
  const box = (title: string, text = '', button = '', bad = false) => `<div class="toast ${bad ? 'bad' : ''}" ${bad ? 'role="alert"' : ''}><div><b>${title}</b>${text}</div>${button}</div>`;
  const b = (act: string, text: string) => `<button class="soft" data-do="${act}">${text}</button>`;
  if (ui.picking) return box('Click something white or grey in the picture', '', b('unpick', 'Cancel'));
  if (ui.bin) return box(`Delete ${esc(ui.bin)}?`, '<br>This preset cannot be brought back.', b('bin', 'Delete') + b('keep', 'Keep'));
  if (ui.drop) { const n = s.ownPresets.filter(p => p.look.filter === `file:${ui.drop}`).length; return box(`Delete the filter ${esc(ui.drop)}?`, `<br>${n ? `${n === 1 ? 'One of your presets uses' : `${n} of your presets use`} it and will go on without a filter.` : 'You can add the file again later.'}`, b('drop', 'Delete') + b('keep', 'Keep')); }
  if (ui.error) return box(esc(ui.error), '', b('ok', 'OK'), true);
  const cam = m.isCam(s);
  if (s.mode === 'webcam' && s.outputError && s.outputError !== ui.seen) return box('Other apps cannot use this camera', `<br>${esc(s.outputError)}`, b('seen', 'OK'), true);
  if (s.hot && cam) return box('The camera is too hot', '<br>It may turn the picture off until it cools down.');
  if (s.hot) return box('The camera is too hot to record', '<br>Let it cool down. Recording comes back on its own.');
  if (!cam && s.card === 'missing') return box('There is no memory card in the camera', '<br>Put one in to record.');
  if (!cam && s.card === 'full') return box('The memory card is full', '<br>Move files off the card to record more.');
  const c = s.copy;
  if (!c || s.recording) return '';
  if (c.error) return box(c.files ? 'Copying did not finish' : 'Nothing was saved', `<br>${esc(c.error)}`, (c.files ? b('retry', 'Try again') : '') + b('dismiss', 'Close'), true);
  if (c.done) return box('Saved to this computer', `<br>${c.files > 1 ? `${c.files} files` : esc(c.name)}`, b('folder', 'Show in folder') + b('dismiss', 'Close'));
  return box(`Copying ${esc(c.name)}`, `<div class="track" role="progressbar" aria-valuenow="${c.percent}"><i style="width:${c.percent}%"></i></div>`);
}

/** Sizes the live picture to the space, keeping its own shape. */
function fit() {
  const st = $('#stage'), w = Math.min(st.clientWidth - 32, (st.clientHeight - 8) * ui.shape);
  if (w > 20) Object.assign($('#pic').style, { width: `${w}px`, height: `${w / ui.shape}px` });
}

const queue = new Queue(busy => { ui.pending = busy; render(); });
function run(action: string, body?: object) {
  queue.add(action + JSON.stringify(body ?? ''), async () => {
    ui.error = '';
    try { await send(action, body); } catch (e) { ui.error = (e as Error).message; }
  });
}
async function open(id: number | string | null) {
  Object.assign(ui, { open: id, can: null, asking: id !== null && !m.isCam(s) });
  render();
  if (id === null || typeof id === 'string' || m.isCam(s)) { ui.asking = false; return; }
  const can = await allowed(id).catch(() => null);
  if (ui.open === id) { Object.assign(ui, { can, asking: false }); render(); }
}

const mine = (name: string) => s?.ownPresets.find(p => p.name === name);
let look = L.plain(), sending = false, waiting = false;
/** Applies new colors at once in the controls, and sends only the newest to the app. */
function setLook(l: L.Look) {
  if ((['exp', 'warm', 'tint'] as const).some(k => l[k] !== look[k])) styles();
  look = l; waiting = true; ui.error = ''; render(); void push();
}
async function push() {
  if (sending) return;
  sending = true;
  while (waiting) {
    waiting = false;
    try { painter.setTable(await sendLook(look)); }
    catch (e) { ui.error = (e as Error).message; if (!waiting && s) look = s.look; }
  }
  sending = false;
  render();
}
let view = V.flat(), place = V.WHOLE, shown = V.WHOLE, moving = false, moved = false;
/** Moves the picture at once in the controls, and sends only the newest place to the app. */
function setView(v: V.View) { view = v; moved = true; render(); void move(); }
async function move() {
  if (moving) return;
  moving = true;
  while (moved) {
    moved = false;
    try { place = await sendView(view); } catch (e) { ui.error = (e as Error).message; if (!moved && s) view = s.view; }
  }
  moving = false;
  render();
  styles();
}
/** The next picture, small, with the camera's colors. */
let grabs: { w: number; h: number; done: (p: ImageData) => void }[] = [];
const grab = (w: number, h: number) => new Promise<ImageData>((done, no) => {
  const g = { w, h, done }; grabs.push(g);
  setTimeout(() => { if (grabs.includes(g)) { grabs = grabs.filter(x => x !== g); no(new Error('Wait for the live picture, then try again.')); } }, 3000);
});
const failed = (e: Error) => { ui.error = e.message; render(); };
/** Draws every small picture that `find` matches, each with its own look. */
async function samples(find: string, to: (e: HTMLElement) => L.Look) {
  const all = [...document.querySelectorAll<HTMLElement>(find)], p = await grab(160, 90).catch(() => null);
  if (p) await Promise.all(all.map(async e => {
    const t = await tryLook(to(e)).catch(() => null), q = t ? L.applyTable(p, t) : p;
    e.querySelector('canvas')!.getContext('2d')!.putImageData(new ImageData(q.data as Uint8ClampedArray<ArrayBuffer>, q.width, q.height), 0, 0);
  }));
}
const thumbs = () => samples('[data-filter]', e => ({ ...look, filter: e.dataset.filter!, mix: 1 }));
let later: ReturnType<typeof setTimeout>;
/** Refreshes the preset pictures once things are quiet, and only while they can be seen. */
function styles() {
  clearTimeout(later);
  later = setTimeout(() => { if (ui.picture && ui.panel && s?.mode === 'webcam') void samples('[data-look],[data-own]', e => e.dataset.look ? L.preset(look, e.dataset.look) : mine(e.dataset.own!)?.look ?? look); }, 400);
}
async function pick(e: MouseEvent) {
  const b = $('#view').getBoundingClientRect(), x = (e.clientX - b.left) / b.width, y = (e.clientY - b.top) / b.height;
  ui.picking = false;
  try {
    const c = L.colorAt(await grab(320, 180), x, y);
    if (Math.max(...c) < .08) throw new Error('That spot is too dark. Click something brighter.');
    if (Math.min(...c) > .98) throw new Error('That spot is too bright to judge. Click something less bright.');
    setLook({ ...look, ...L.white(c) });
  } catch (x) { failed(x as Error); }
}

/** Asks for the newest version. The answer comes with the app's state, and the app itself asks GitHub only now and then. */
const check = () => void send('update/check').catch(() => {});
const actions: Record<string, () => void> = {
  about: () => { const d = $<HTMLDialogElement>('#about'); if (d.open) return d.close(); void open(null); d.showModal(); render(); check(); },
  check,
  update: () => void send('update/install').catch(() => {}), // what went wrong is in the state too
  theme: () => { ui.theme = m.nextTheme(ui.theme); localStorage.setItem('theme', ui.theme); render(); },
  panel: () => { ui.panel = !ui.panel; localStorage.setItem('panel', ui.panel ? 'on' : 'off'); render(); styles(); },
  auto: () => void grab(160, 90).then(p => setLook(L.auto(p, look)), failed),
  white: () => { ui.picking = true; void open(null); },
  name: () => { ui.naming = true; render(); $<HTMLInputElement>('.naming input').focus(); },
  bin: () => { const name = ui.bin; ui.bin = ''; run('look/delete', { name }); },
  drop: () => { const name = ui.drop; ui.drop = ''; run('look/filter/delete', { name }); },
  keep: () => { ui.bin = ui.drop = ''; render(); },
  unpick: () => { ui.picking = false; render(); },
  quarter: () => setView({ ...view, turn: (view.turn + 1) % 4 }),
  mirror: () => setView({ ...view, mirror: !view.mirror }),
  'reset-view': () => setView(ui.open === 'zoom' ? { ...view, zoom: 1, x: 0, y: 0 } : { ...view, turn: 0, tilt: 0, mirror: false }),
  freeze: () => run('freeze', { on: !s?.frozen }),
  reset: () => setLook(L.plain()),
  'reset-curve': () => setLook({ ...look, c: L.plain().c }),
  'reset-wheel': () => { const n = structuredClone(look); if (typeof ui.open === 'string') n.w[+ui.open[1]] = [0, 0, 0]; setLook(n); },
  seen: () => { ui.seen = s?.outputError ?? ''; render(); },
  ok: () => { ui.error = ''; render(); },
  record: () => { ui.open = null; ui.marks = 0; run('record'); },
  stop: () => run('stop'),
  mark: () => void send('highlight').then(() => { ui.marks++; render(); }, e => { ui.error = e.message; render(); }),
  clock: () => run('clock'), folder: () => run('folder'), dismiss: () => run('copy/dismiss'), retry: () => run('copy/retry'),
};
document.addEventListener('click', e => {
  const t = e.target as HTMLElement, b = t.closest('button');
  if (ui.picking && t.id === 'view') return void pick(e);
  if (t.id === 'about') return $<HTMLDialogElement>('#about').close(); // beside the window
  if (!b) { if (ui.open !== null && !t.closest('.pop')) void open(null); return; }
  const d = b.dataset;
  if (d.part) { ui.part = d.part as L.Part; return void open(null); }
  if (d.bin) { ui.bin = d.bin; ui.drop = ''; return render(); }
  if (d.drop) { ui.drop = d.drop; ui.bin = ''; return render(); }
  if (d.own) return run('look/use', { name: d.own });
  if (d.look) return setLook(L.preset(look, d.look));
  if (d.color) return void open(ui.open === d.color ? null : d.color);
  if (d.filter) return setLook({ ...look, filter: d.filter, mix: look.filter === 'none' ? 1 : look.mix });
  if (d.mode) {
    ui.picking = false;
    void open(null); 
    // The Recording tab opens on the place used last.
    const recording = !b.closest('.panel') && d.mode === 'record', mode = recording ? localStorage.getItem('record-to') ?? 'record' : d.mode;
    if (mode !== 'webcam') localStorage.setItem('record-to', mode);
    if (recording && s?.mode !== 'webcam') return;
    return run('mode', { mode });
  }
  if (d.open) return void open(ui.open === +d.open ? null : +d.open);
  if (d.option && typeof ui.open === 'number') { const setting = ui.open; void open(null); return m.isCam(s) ? run('webcam', m.camChange(setting, +d.option)) : run('setting', { setting, option: +d.option }); }
  if (d.value) return run('setting', { setting: +d.setting!, option: +d.value });
  if (d.preset || d.group) {
    void open(null);
    if (d.preset) return run('preset', { id: +d.preset });
    const g = d.group as m.Group, id = ui.last[g] ?? s?.presets.find(p => p.group === g)?.id;
    if (id !== undefined && g !== s?.group) run('preset', { id });
    return;
  }
  if (d.page) return void send('open', { name: d.page }).catch(failed);
  if (d.do) actions[d.do]?.();
});
document.addEventListener('change', e => {
  const t = e.target as HTMLInputElement;
  if (t.matches('select[data-setting]')) run('setting', { setting: +t.dataset.setting!, option: +t.value });
  if (t.dataset.do === 'auto') run('auto-copy', { on: t.checked });
  if (['gpu', 'hotkeys', 'autostart'].includes(t.dataset.do!)) run(t.dataset.do!, { on: t.checked });
  const file = t.dataset.do === 'cube' && t.files?.[0];
  if (file) { t.value = ''; void file.text().then(text => run('look/filter', { name: file.name, text })); }
});
document.addEventListener('submit', e => {
  e.preventDefault();
  const name = String(new FormData(e.target as HTMLFormElement).get('name')).trim();
  if (!name) return;
  ui.naming = false;
  // The newest colors first, then the name for them.
  void push().then(async () => { while (sending || waiting || moving) await new Promise(r => setTimeout(r, 20)); run('look/save', { name }); });
  render();
});
document.addEventListener('input', e => { const t = e.target as HTMLInputElement; if (t.dataset.k) setLook(color.set(look, t.dataset.k, +t.value)); if (t.dataset.v) setView(V.set(view, t.dataset.v, +t.value)); });
// The picture itself: scroll to zoom, drag to move.
$('#view').addEventListener('wheel', e => { if (s?.mode === 'webcam' && !ui.picking) { e.preventDefault(); setView(V.wheel(view, e.deltaY)); } }, { passive: false });
$('#view').addEventListener('pointerdown', e => {
  if (s?.mode !== 'webcam' || ui.picking || e.button) return;
  const b = $('#view').getBoundingClientRect(), from = view, at = place;
  const go = (x: PointerEvent) => { const n = V.drag(from, at, (x.clientX - e.clientX) / b.width, (x.clientY - e.clientY) / b.height); if (n.x !== view.x || n.y !== view.y) setView({ ...view, x: n.x, y: n.y }); };
  const up = () => { removeEventListener('pointermove', go); removeEventListener('pointerup', up); removeEventListener('pointercancel', up); };
  addEventListener('pointermove', go); addEventListener('pointerup', up); addEventListener('pointercancel', up);
});
document.addEventListener('pointerdown', e => { if (color.press(e, () => look, setLook)) e.preventDefault(); });
// Hold to compare: with the mouse, a finger, or the space bar.
const hold = (on: boolean) => () => { ui.original = on; };
$('#cmp').addEventListener('pointerdown', hold(true));
$('#cmp').addEventListener('keydown', e => { if (e.key === ' ' || e.key === 'Enter') ui.original = true; });
for (const n of ['pointerup', 'pointercancel', 'keyup', 'blur']) addEventListener(n, hold(false));
document.addEventListener('keydown', e => {
  const n = color.key(e, look);
  if (n) { e.preventDefault(); return setLook(n); }
  if (e.key === 'Escape' && ui.naming) { ui.naming = false; return render(); }
  if (e.key === 'Escape' && ui.picking) return actions.unpick();
  if (e.key !== 'Escape' || ui.open === null) return;
  const id = ui.open;
  void open(null);
  document.querySelector<HTMLElement>(tileOf(id))?.focus();
});
dark.addEventListener('change', render);
new ResizeObserver(fit).observe($('#stage'));

onState(n => { if (s && s.mode !== n.mode) { if (m.isCam(s) !== m.isCam(n)) ui.picture = false; ui.open = null; } s = n; player.useCard(n.gpu); if (!sending && !waiting) follow(n.look); if (!moving) { view = n.view; place = n.place; } if (n.connected) ui.last[n.group] = n.preset; render(); });
/** Colors that came from the app: the ones remembered from last time, or a filter file just added. */
function follow(l: L.Look) {
  if (JSON.stringify(l) === JSON.stringify(look)) return;
  look = l;
  styles();
  void getTable().then(t => { if (!sending) painter.setTable(t); }, () => {});
}
let glow = 0;
const player = new Player(b => {
  const shape = b.displayWidth / b.displayHeight, v = $<HTMLCanvasElement>('#view');
  if (shape !== ui.shape) { ui.shape = shape; fit(); }
  for (const g of grabs.splice(0)) {
    const c = new OffscreenCanvas(g.w, g.h).getContext('2d', { willReadFrequently: true })!;
    // As it is shown: moved and turned, but without the color changes.
    const [k, l, x, q, r, y] = place;
    c.setTransform(new DOMMatrix().scale(g.w, g.h).multiply(new DOMMatrix([k, q, l, r, x, y]).inverse()));
    c.drawImage(b, 0, 0, 1, 1);
    g.done(c.getImageData(0, 0, g.w, g.h));
  }
  if (s?.mode === 'webcam' && s.frozen && ui.picture) return;
  shown = V.glide(shown, s?.mode === 'webcam' ? place : V.WHOLE);
  painter.draw(b, b.displayWidth, b.displayHeight, ui.original || s?.mode !== 'webcam', look.sharp, shown);
  // The blurred glow is the costly part, and nobody sees it change more often than this.
  if (performance.now() - glow > 500) { glow = performance.now(); $<HTMLCanvasElement>('#ambient').getContext('2d', { alpha: false })!.drawImage(v, 0, 0, 64, 36); }
  if (!ui.picture) { ui.picture = true; render(); styles(); }
});
onPicture(player);
render();
check();
