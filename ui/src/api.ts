import type { Look } from './look';
import type { Snapshot } from './model';
import { Player } from './video';
import type { Place, View } from './view';

const token = location.hash.slice(1) || sessionStorage.getItem('token') || '';
sessionStorage.setItem('token', token);
if (location.hash) history.replaceState(null, '', location.pathname);
const q = `token=${encodeURIComponent(token)}`;

/** Runs an action. Throws an Error with words the user can read. */
export async function send(action: string, body: object = {}): Promise<void> {
  const r = await fetch(`/api/${action}`, { method: 'POST', headers: { 'x-token': token, 'content-type': 'application/json' }, body: JSON.stringify(body) }).catch(() => null);
  if (!r) throw new Error('The app stopped responding. Close it and open it again.');
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error ?? 'Something went wrong in the app.');
}
const bytes = async (r: Response) => r.status === 200 ? new Uint16Array(await r.arrayBuffer()) : null;
/** Changes the colors. Gives back the table to draw with, or null when the colors stay as they are. */
export async function sendLook(l: Look): Promise<Uint16Array | null> {
  const r = await fetch('/api/look', { method: 'POST', headers: { 'x-token': token, 'content-type': 'application/json' }, body: JSON.stringify(l) }).catch(() => null);
  if (!r) throw new Error('The app stopped responding. Close it and open it again.');
  if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error ?? 'Something went wrong in the app.');
  return bytes(r);
}
/** Moves the picture. Gives back the numbers to draw with. */
export async function sendView(v: View): Promise<Place> {
  const r = await fetch('/api/view', { method: 'POST', headers: { 'x-token': token, 'content-type': 'application/json' }, body: JSON.stringify(v) }).catch(() => null);
  if (!r?.ok) throw new Error('The app stopped responding. Close it and open it again.');
  return r.json();
}
export const getTable = async () => bytes(await fetch('/api/look', { headers: { 'x-token': token } }));
/** The table for a thumbnail. Changes nothing. */
export const tryLook = async (l: Look) => bytes(await fetch('/api/look/try', { method: 'POST', headers: { 'x-token': token, 'content-type': 'application/json' }, body: JSON.stringify(l) }));
export async function allowed(setting: number): Promise<number[] | null> {
  const r = await fetch(`/api/allowed?setting=${setting}`, { headers: { 'x-token': token } });
  return r.ok ? r.json() : null;
}
export function onState(f: (s: Snapshot) => void) { new EventSource(`/api/events?${q}`).onmessage = e => f(JSON.parse(e.data)); }
/** Shows the live picture, but only while the window can be seen, so the camera and computer rest otherwise.
 *  The browser decodes the camera's own video, normally on the graphics card. */
export function onPicture(player: Player) {
  if (document.hidden) { document.addEventListener('visibilitychange', () => onPicture(player), { once: true }); return; }
  const ws = new WebSocket(`ws://${location.host}/api/preview?${q}`);
  ws.binaryType = 'arraybuffer';
  const hide = () => ws.close();
  document.addEventListener('visibilitychange', hide, { once: true });
  ws.onmessage = e => { const v = new DataView(e.data); player.push(v.getUint8(0) === 1, v.getFloat64(1, true), new Uint8Array(e.data, 9)); };
  ws.onclose = () => { player.close(); document.removeEventListener('visibilitychange', hide); setTimeout(() => onPicture(player), document.hidden ? 0 : 1000); };
}
