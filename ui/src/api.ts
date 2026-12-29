import type { Snapshot } from './model';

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
export async function allowed(setting: number): Promise<number[] | null> {
  const r = await fetch(`/api/allowed?setting=${setting}`, { headers: { 'x-token': token } });
  return r.ok ? r.json() : null;
}
export function onState(f: (s: Snapshot) => void) { new EventSource(`/api/events?${q}`).onmessage = e => f(JSON.parse(e.data)); }
export function onPicture(f: (b: ImageBitmap) => void) {
  const ws = new WebSocket(`ws://${location.host}/api/preview?${q}`);
  ws.binaryType = 'blob';
  let busy = false;
  ws.onmessage = async e => {
    if (busy) return; // skip pictures rather than fall behind
    busy = true;
    try { f(await createImageBitmap(e.data)); } catch { /* a damaged picture: wait for the next */ } finally { busy = false; }
  };
  ws.onclose = () => setTimeout(() => onPicture(f), 1000);
}
