import type { Update } from './about';
/** Pure rules for turning camera data into words. No page access here, so all of it is unit tested. */
import type { Look } from './look';
import type { Place, View } from './view';
export interface Choice { id: number; name: string }
/** 'record' records to the memory card, 'computer' saves the webcam picture here. */
export type Mode = 'webcam' | 'record' | 'computer';
export const isCam = (s: Snapshot | null) => s?.mode === 'webcam' || s?.mode === 'computer';
export type Group = 'video' | 'photo' | 'timelapse';
export interface Preset { id: number; group: Group; name: string; captions: [number, number][] }
export interface Copy { name: string; percent: number; done: boolean; error: string | null; files: number }
/** A preset the user saved. */
export interface Own { name: string; look: Look; lens: number; view: View | null }
export interface Snapshot {
  version: string; update: Update | null; updateError: string | null; updating: number | null; installing: boolean;
  view: View; place: Place; frozen: boolean; desktop: boolean; hotkeys: boolean; autostart: boolean; desktopNote: string;
  look: Look; ownPresets: Own[]; filters: string[]; gpu: boolean; gpuName: string;
  mode: Mode; webcam: { lens: number; res: number }; videoError: string | null; output: '' | 'missing' | 'ready' | 'used'; outputError: string | null;
  connected: boolean; model: string; firmware: string; battery: number | null; hot: boolean; busy: boolean;
  recording: boolean; recordSeconds: number; card: 'ok' | 'full' | 'missing' | 'error'; secondsLeft: number; photosLeft: number;
  group: Group; preset: number; presets: Preset[]; settings: Record<string, number>; labels: Record<string, Choice[]>;
  clockWrong: string | null; copy: Copy | null; autoCopy: boolean; saveDir: string; previewLive: boolean;
}
export const ID = { res: 2, fps: 3, shape: 108, lens: 121, hz: 134, camLens: 43, camRes: -1 };
export const TABS: ['webcam' | 'record', string][] = [['webcam', 'Webcam'], ['record', 'Recording']];
export const PLACES: ['computer' | 'record', string, string][] = [
  ['computer', 'This computer', "Saves the 1080p webcam picture and the camera's sound here. Doesn't need a memory card."],
  ['record', 'Memory card', 'Full quality with every camera setting, up to 5.3K.'],
];
export const GROUPS: [Group, string][] = [['video', 'Video'], ['photo', 'Photo'], ['timelapse', 'Time lapse']];

const NAMES: Record<number, string> = {
  [-1]: 'Quality', 43: 'Lens', 2: 'Resolution', 3: 'Frame rate', 5: 'Interval', 30: 'Interval', 32: 'Interval', 108: 'Shape', 111: 'Speed', 121: 'Lens', 122: 'Lens', 123: 'Lens',
  125: 'Photo type', 134: 'Anti-flicker', 135: 'Stabilization', 156: 'Stop after', 157: 'Stop after', 167: 'HindSight', 171: 'Interval', 172: 'Stop interval after',
  179: 'Trail length', 182: 'Bit rate', 183: 'Bit depth', 184: 'Color',
};
export const settingName = (id: number): string | undefined => NAMES[id];
export const isLens = (id: number) => id === 121 || id === 122 || id === 123 || id === 43;

const FIX: Record<string, string> = { '1080': '1080p', '4K 4:3': '4K', Superview: 'SuperView', 'Linear + Horizon Leveling': 'Linear, leveled', 'Linear + Horizon Lock': 'Linear, locked' };
export function pretty(setting: number, name: string): string {
  if (setting === ID.fps) return `${parseFloat(name)} fps`;
  if (setting === ID.res) name = name.replace(/ V2$/, '').replace(/ \d+:\d+$/, '');
  return FIX[name] ?? name.replace(/ (Seconds?|Minutes?|Hours?|Limit)$/, w => w.toLowerCase());
}
export function label(s: Snapshot, setting: number, option = s.settings[setting]): string | undefined {
  const c = s.labels[setting]?.find(o => o.id === option);
  return c && pretty(setting, c.name);
}

/** The large settings in the dock: the ones the camera itself headlines for this preset. */
export function tiles(s: Snapshot): number[] {
  const now = s.presets.find(p => p.id === s.preset)?.captions.map(c => c[0]) ?? [];
  const ids = s.group === 'video' ? [ID.shape, ID.res, ID.fps, ID.lens] : now;
  return [...new Set(ids)].filter(id => settingName(id) && label(s, id));
}
/** The webcam's own short list. The camera offers nothing else here. */
const CAM: Record<number, [number, string, string][]> = {
  [ID.camLens]: [[0, 'Wide', ''], [4, 'Linear', ''], [2, 'Narrow', ''], [3, 'SuperView', '']],
  [ID.camRes]: [[12, '1080p', ''], [7, '720p', '']],
  [ID.hz]: [[3, '50 Hz', '25 fps'], [2, '60 Hz', '30 fps']],
};
export const camTiles = [ID.camLens, ID.camRes, ID.hz];
export const camValue = (s: Snapshot, id: number): number => id === ID.camLens ? s.webcam.lens : id === ID.camRes ? s.webcam.res : s.settings[id];
export const camOptions = (id: number): Option[] => CAM[id].map(([i, name, note]) => ({ id: i, name, note, off: false }));
export const camLabel = (s: Snapshot, id: number) => CAM[id].find(o => o[0] === camValue(s, id))?.[1] ?? 'Unknown';
export const camChange = (id: number, option: number) => ({ [id === ID.camLens ? 'lens' : id === ID.camRes ? 'res' : 'hz']: option });

/** Everything else the camera offers here goes in the side panel. */
export function extras(s: Snapshot): number[] {
  const t = tiles(s);
  return Object.keys(s.labels).map(Number).filter(id => settingName(id) && !t.includes(id) && s.settings[id] !== undefined && !t.some(x => isLens(x) && isLens(id)))
    .sort((a, b) => ORDER.indexOf(a) - ORDER.indexOf(b));
}
const ORDER = [108, 2, 3, 121, 125, 122, 123, 111, 5, 30, 32, 135, 184, 183, 182, 179, 167, 134, 171, 172, 156, 157];

export interface Option { id: number; name: string; note: string; off: boolean }
/** `allowed` is what the camera accepts right now, or null when it has not said. */
export function options(s: Snapshot, setting: number, allowed: number[] | null): Option[] {
  let list = [...(s.labels[setting] ?? [])].sort((a, b) => a.id - b.id); // the camera's own order is mostly reversed
  const at50 = s.settings[ID.hz] === 3;
  if (setting === ID.fps) list = list.filter(o => parseFloat(o.name) === 24 || parseFloat(o.name) % (at50 ? 25 : 30) === 0).sort((a, b) => parseFloat(a.name) - parseFloat(b.name));
  // The camera lists the same size once per shape, so only the usable ones make sense.
  if (setting === ID.res && allowed) list = list.filter(o => allowed.includes(o.id));
  if (setting === ID.res) { const size = (n: string) => /K/.test(n) ? parseFloat(n) * 1000 : parseFloat(n); list = [...list].sort((a, b) => size(b.name) - size(a.name)); }
  // These need the Max Lens Mod. Offer them only when the camera says they work.
  if (setting === ID.lens) list = list.filter(o => !/^Max /.test(o.name) || allowed?.includes(o.id));
  return list.map(o => ({ id: o.id, name: pretty(setting, o.name), note: setting === ID.fps ? fpsNote(parseFloat(o.name), at50) : '', off: !!allowed && !allowed.includes(o.id) && o.id !== s.settings[setting] }));
}
export function fpsNote(fps: number, at50: boolean): string {
  const base = at50 ? 25 : 30;
  return fps === 24 ? 'Film look' : fps === base ? 'Normal' : `${fps / base}× slow motion`;
}
export function summary(s: Snapshot, p: Preset): string {
  return p.captions.filter(([id]) => id !== ID.shape && settingName(id)).map(([id, v]) => label(s, id, v)).filter(Boolean).join(', ');
}
export function span(sec: number): string {
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60);
  return h ? `${h} h ${m} min` : m ? `${m} min` : `${Math.max(0, Math.floor(sec))} s`;
}
export function timer(sec: number): string {
  const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60), p = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${p(m)}:${p(sec % 60)}` : `${m}:${p(sec % 60)}`;
}
export function power(s: Snapshot): string { return s.hot ? 'Too hot' : s.battery === null ? 'USB power, no battery' : `Battery ${s.battery}%`; }
export function left(s: Snapshot): string {
  if (s.card === 'missing') return 'No memory card';
  if (s.card === 'full') return 'Memory card full';
  if (s.card === 'error') return 'Memory card problem';
  return s.group === 'photo' ? `${s.photosLeft.toLocaleString('en')} photos left` : `${span(s.secondsLeft)} left`;
}
export function day(iso: string): string {
  const d = new Date(iso);
  return isNaN(+d) ? iso : d.toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
}
export type Theme = 'system' | 'light' | 'dark';
export const nextTheme = (t: Theme): Theme => ({ system: 'light', light: 'dark', dark: 'system' } as const)[t];
export const esc = (s: unknown) => String(s).replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
/** Whether Zoom, OBS and others can use the picture right now. */
export const output = (s: Snapshot) => ({ '': 'Not in Zoom or OBS on this system', missing: s.outputError ? 'Not in Zoom or OBS' : 'Install the app to use it in Zoom and OBS', ready: 'Ready for Zoom and OBS', used: 'In use by another app' })[s.output];
