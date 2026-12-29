import '@fontsource-variable/hanken-grotesk';
import './style.css';
import { allowed, onPicture, onState, send } from './api';
import { drawLens, hasPicture } from './lens';
import * as m from './model';
import { Queue } from './queue';

const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector<T>(s)!;
const { esc } = m;
const dark = matchMedia('(prefers-color-scheme:dark)');
let s: m.Snapshot | null = null;
const ui = {
  open: null as number | null, can: null as number[] | null, asking: false, pending: false, error: '', marks: 0, panel: true, shape: 16 / 9, picture: false,
  theme: (localStorage.getItem('theme') ?? 'system') as m.Theme, last: {} as Partial<Record<m.Group, number>>,
};

const svg = (p: string) => `<svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${p}</svg>`;
const ICON = {
  light: svg('<circle cx="10" cy="10" r="3.4"/><path d="M10 2v1.6M10 16.4V18M2 10h1.6M16.4 10H18M4.3 4.3l1.2 1.2M14.5 14.5l1.2 1.2M15.7 4.3l-1.2 1.2M5.5 14.5l-1.2 1.2"/>'),
  dark: svg('<path d="M16.5 12A7 7 0 0 1 8 3.5a7 7 0 1 0 8.5 8.5Z"/>'),
  system: svg('<rect x="2.5" y="3.5" width="15" height="10.5" rx="2"/><path d="M7 17h6"/>'),
  panel: svg('<rect x="2.5" y="3.5" width="15" height="13" rx="3"/><path d="M12.5 3.5v13"/>'),
};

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
  $('#stage').hidden = $('#dock').hidden = $('#panel').hidden = off;
  $('#page').hidden = on;
  $('#shell').className = 'shell' + (off || s!.recording || !ui.panel ? ' nopanel' : '') + (on && s!.recording ? ' live' : '');
  $('#shell').toggleAttribute('data-pending', ui.pending);
  put('#top', `<div class="chip">${on ? `<b>${esc(s!.model)}</b><small>${m.power(s!)}</small>` : '<b>No camera</b>'}</div><span></span>
    <div class="tools">${on ? `<span class="left">${m.left(s!)}</span>` : ''}<button class="icon" data-do="theme" aria-label="Theme: ${ui.theme}. Change" title="Theme: ${ui.theme}">${ICON[ui.theme]}</button>
    ${on ? `<button class="icon" data-do="panel" aria-pressed="${ui.panel}" aria-label="Show or hide settings" title="Show or hide settings">${ICON.panel}</button>` : ''}</div>`);
  if (off) { ui.open = null; ui.picture = false; put('#page', offline()); $('#page').className = 'page off'; put('#toast', ''); return; }
  put('#toast', toast(s!));
  if (put('#dock', dock(s!)) && ui.open !== null) place();
  put('#panel', panel(s!));
  $('#nopic').textContent = ui.picture && s!.previewLive ? '' : s!.recording ? 'Recording. The live picture is not available right now.' : 'Waiting for the live picture';
  fit();
}

const offline = () => `<div class="offcard"><h1>Connect your camera</h1><ol><li>Plug it into this computer with a USB-C data cable. Charge-only cables won't work.</li><li>Turn the camera on.</li>
  <li>On the camera, set USB to GoPro Connect, not MTP.</li><li>Close GoPro's own Webcam app.</li></ol><p role="status">Looking for the camera. It connects by itself.</p></div>`;

function dock(s: m.Snapshot): string {
  const t = m.tiles(s);
  if (s.recording) return `<div class="dock"><div class="clock" role="timer">${m.timer(s.recordSeconds)}</div><div class="sum"><b>Recording</b>${t.filter(i => i !== m.ID.shape).map(i => m.label(s, i)).join(', ')}</div>
    <button class="soft" data-do="mark">Mark highlight${ui.marks ? ` (${ui.marks})` : ''}</button><button class="shutter on" data-do="stop" aria-label="Stop recording"><i></i></button></div>`;
  const photo = s.group === 'photo', no = s.hot || s.card !== 'ok';
  return `<div class="dock"><div class="seg modes" role="group" aria-label="Capture mode">${m.GROUPS.map(([g, n]) => `<button data-group="${g}" aria-pressed="${s.group === g}">${n}</button>`).join('')}</div>
    <div class="tiles">${t.map(i => `<button class="tile" data-open="${i}" aria-expanded="${ui.open === i}"><span>${m.settingName(i)}</span><b>${esc(m.label(s, i))}</b></button>`).join('')}</div>
    <button class="shutter ${photo ? 'photo' : ''}" data-do="record" aria-label="${photo ? 'Take photo' : 'Record'}" ${no ? 'disabled' : ''}><i></i></button></div>${ui.open === null ? '' : pop(s, ui.open)}`;
}
function pop(s: m.Snapshot, id: number): string {
  const o = m.options(s, id, ui.can), now = s.settings[id], lens = m.isLens(id);
  const body = ui.asking && id === m.ID.res ? '<p class="note">Asking the camera what fits.</p>'
    : lens ? `<div class="lenses">${o.map(x => `<button class="lens ${hasPicture(x.name) ? '' : 'plain'}" data-option="${x.id}" aria-pressed="${x.id === now}" ${x.off ? 'disabled' : ''}>${hasPicture(x.name) ? `<canvas data-lens="${esc(x.name)}"></canvas>` : ''}<span>${esc(x.name)}</span></button>`).join('')}</div>`
    : `<div class="row">${o.map(x => `<button class="opt" data-option="${x.id}" aria-pressed="${x.id === now}" ${x.off ? 'disabled' : ''}>${esc(x.name)}${x.note ? `<small>${x.note}</small>` : ''}</button>`).join('')}</div>`;
  return `<div class="pop" role="group" aria-label="${m.settingName(id)}">${body}${o.some(x => x.off) ? "<p class=\"note\">Your camera doesn't allow the dimmed options with the current settings.</p>" : ''}</div>`;
}
/** Puts the open list above the setting it belongs to. */
function place() {
  const p = document.querySelector<HTMLElement>('.pop'), tile = document.querySelector(`[data-open="${ui.open}"]`);
  if (!p || !tile) return;
  const d = $('#dock').getBoundingClientRect();
  p.style.left = Math.max(16, Math.min(tile.getBoundingClientRect().left - d.left, d.width - p.offsetWidth - 16)) + 'px';
  p.querySelectorAll<HTMLCanvasElement>('[data-lens]').forEach(c => drawLens(c, c.dataset.lens!));
}

function panel(s: m.Snapshot): string {
  if (s.recording) return drawn.get('#panel') ?? '';
  const row = (id: number) => {
    const o = m.options(s, id, null), now = s.settings[id], name = m.settingName(id)!;
    return o.length > 3 ? `<label class="line"><span>${name}</span><select data-setting="${id}">${o.map(x => `<option value="${x.id}" ${x.id === now ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}</select></label>`
      : `<div class="f"><span>${name}</span><div class="seg" role="group" aria-label="${name}">${o.map(x => `<button data-setting="${id}" data-value="${x.id}" aria-pressed="${x.id === now}">${esc(x.name)}</button>`).join('')}</div></div>`;
  };
  return `<div class="scroll">${s.clockWrong ? `<section class="warn"><h2>Camera clock is wrong</h2><p>It says ${esc(m.day(s.clockWrong))}, so new files will get the wrong date.</p><button data-do="clock">Set to this computer's time</button></section>` : ''}
    <section><h2>Presets</h2><div class="presets">${s.presets.filter(p => p.group === s.group).map(p => `<button class="preset" data-preset="${p.id}" aria-pressed="${p.id === s.preset}"><b>${esc(p.name)}</b><span>${esc(m.summary(s, p))}</span></button>`).join('')}</div></section>
    <section><h2>Settings</h2>${m.extras(s).map(row).join('')}</section>
    <section><h2>After recording</h2><label class="line"><span>Copy the original to this computer</span><input class="switch" type="checkbox" role="switch" data-do="auto" ${s.autoCopy ? 'checked' : ''}></label><p class="tip">Saved in ${esc(s.saveDir)}. The camera keeps its copy.</p></section></div>`;
}

function toast(s: m.Snapshot): string {
  const box = (title: string, text = '', button = '', bad = false) => `<div class="toast ${bad ? 'bad' : ''}" ${bad ? 'role="alert"' : ''}><div><b>${title}</b>${text}</div>${button}</div>`;
  const b = (act: string, text: string) => `<button class="soft" data-do="${act}">${text}</button>`;
  if (ui.error) return box(esc(ui.error), '', b('ok', 'OK'), true);
  if (s.hot) return box('The camera is too hot to record', '<br>Let it cool down. Recording comes back on its own.');
  if (s.card === 'missing') return box('There is no memory card in the camera', '<br>Put one in to record.');
  if (s.card === 'full') return box('The memory card is full', '<br>Move files off the card to record more.');
  const c = s.copy;
  if (!c || s.recording) return '';
  if (c.error) return box('Copying did not finish', `<br>${esc(c.error)}`, b('retry', 'Try again') + b('dismiss', 'Close'), true);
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
async function open(id: number | null) {
  Object.assign(ui, { open: id, can: null, asking: id !== null });
  render();
  if (id === null) return;
  const can = await allowed(id).catch(() => null);
  if (ui.open === id) { Object.assign(ui, { can, asking: false }); render(); }
}

const actions: Record<string, () => void> = {
  theme: () => { ui.theme = m.nextTheme(ui.theme); localStorage.setItem('theme', ui.theme); render(); },
  panel: () => { ui.panel = !ui.panel; render(); },
  ok: () => { ui.error = ''; render(); },
  record: () => { ui.open = null; ui.marks = 0; run('record'); },
  stop: () => run('stop'),
  mark: () => void send('highlight').then(() => { ui.marks++; render(); }, e => { ui.error = e.message; render(); }),
  clock: () => run('clock'), folder: () => run('folder'), dismiss: () => run('copy/dismiss'), retry: () => run('copy/retry'),
};
document.addEventListener('click', e => {
  const t = e.target as HTMLElement, b = t.closest('button');
  if (!b) { if (ui.open !== null && !t.closest('.pop')) void open(null); return; }
  const d = b.dataset;
  if (d.open) return void open(ui.open === +d.open ? null : +d.open);
  if (d.option && ui.open !== null) { const setting = ui.open; void open(null); return run('setting', { setting, option: +d.option }); }
  if (d.value) return run('setting', { setting: +d.setting!, option: +d.value });
  if (d.preset || d.group) {
    void open(null);
    if (d.preset) return run('preset', { id: +d.preset });
    const g = d.group as m.Group, id = ui.last[g] ?? s?.presets.find(p => p.group === g)?.id;
    if (id !== undefined && g !== s?.group) run('preset', { id });
    return;
  }
  if (d.do) actions[d.do]?.();
});
document.addEventListener('change', e => {
  const t = e.target as HTMLInputElement;
  if (t.matches('select[data-setting]')) run('setting', { setting: +t.dataset.setting!, option: +t.value });
  if (t.dataset.do === 'auto') run('auto-copy', { on: t.checked });
});
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || ui.open === null) return;
  const id = ui.open;
  void open(null);
  document.querySelector<HTMLElement>(`[data-open="${id}"]`)?.focus();
});
dark.addEventListener('change', render);
new ResizeObserver(fit).observe($('#stage'));

onState(n => { s = n; if (n.connected) ui.last[n.group] = n.preset; render(); });
onPicture(b => {
  const v = $<HTMLCanvasElement>('#view');
  if (v.width !== b.width || v.height !== b.height) { v.width = b.width; v.height = b.height; ui.shape = b.width / b.height; fit(); }
  v.getContext('2d')!.drawImage(b, 0, 0);
  $<HTMLCanvasElement>('#ambient').getContext('2d')!.drawImage(b, 0, 0, 64, 36);
  b.close();
  if (!ui.picture) { ui.picture = true; render(); }
});
render();
