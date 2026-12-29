import { esc } from './model';

/** What the app knows about the newest version. */
export interface Update {
  version: string; newer: boolean;
  /** The release's page, and the start of its text in Markdown. */
  notes: string; body: string;
  /** The installer's size. Null if this copy cannot update itself. */
  bytes: number | null;
}
export interface About { version: string; update: Update | null; updateError: string | null; updating: number | null; installing: boolean; recording: boolean }

export function updateText(s: About): string {
  const u = s.update;
  if (s.installing) return 'Installing. Better GoCam closes and opens again.';
  if (!u) return 'Checking for updates';
  if (s.updating === 100) return 'Starting the installer. Windows asks for your permission.';
  if (s.updating !== null) return `Downloading version ${u.version}: ${s.updating}%`;
  return u.newer ? `Version ${u.version} is here` : 'You have the newest version';
}
/** The points at the top of a release's text, before the first heading: the bold start, and the rest. Other Markdown is taken out. */
export function whatsNew(body: string): { title: string; text: string }[] {
  const plain = (t: string) => t.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\*\*|`/g, '').trim();
  return body.split(/^#+ /m)[0].split(/\r?\n/).filter(l => /^[-*] /.test(l)).slice(0, 8).map(l => {
    const [, title = '', text] = l.slice(2).match(/^(?:\*\*(.+?)\*\*)?(.*)$/)!;
    return { title: plain(title), text: plain(text) };
  });
}
export const size = (bytes: number) => `${(bytes / 1048576).toFixed(1)} MB`;

const link = (page: string, text: string) => `<button class="link" data-page="${page}">${text}</button>`;
function updates(s: About): string {
  const u = s.update, busy = s.updating !== null || s.installing, offer = !!u?.newer && u.bytes !== null, points = u?.newer ? whatsNew(u.body) : [];
  const hint = !u?.newer || busy ? '' : u.bytes === null ? 'Get the installer from the release page.'
    : s.recording ? 'Stop recording first.' : `${size(u.bytes)}. The app closes for a moment and opens again, and other apps get no picture until then. Your presets and settings stay.`;
  return `<section class="update ${u?.newer ? 'new' : ''}" aria-label="Updates"><div role="status">${s.updateError ? `<b class="bad">${esc(s.updateError)}</b>` : `<b>${esc(updateText(s))}</b>`}</div>
    ${hint ? `<p class="tip">${hint}</p>` : ''}${s.updating !== null ? `<div class="track" role="progressbar" aria-label="Download" aria-valuenow="${s.updating}"><i style="width:${s.updating}%"></i></div>` : ''}
    ${points.length ? `<h3>What's new</h3><ul>${points.map(p => `<li>${p.title ? `<b>${esc(p.title)}</b> ` : ''}${esc(p.text)}</li>`).join('')}</ul>` : ''}
    <div class="acts">${offer ? `<button class="soft main" data-do="update" ${busy || s.recording ? 'disabled' : ''}>Update now</button>` : ''}${s.updateError && !u ? '<button class="soft" data-do="check">Try again</button>' : ''}${u ? '<button class="soft" data-page="release">Release notes</button>' : ''}</div></section>`;
}
export const about = (s: About) => `<div class="scroll"><button class="icon shut" data-do="about" aria-label="Close" title="Close"><svg width="20" height="20" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" aria-hidden="true"><path d="m5 5 10 10M15 5 5 15"/></svg></button>
  <h1 id="about-name">Better GoCam</h1><p class="ver">Version ${esc(s.version)}</p>${updates(s)}
  <p>Use your GoPro as a webcam, with your own colors, zoom and presets. Free and open source, under the ${link('licence', 'MIT licence')}.</p>
  <div class="links">${link('website', 'Website')}${link('source', 'Source code')}${link('problem', 'Report a problem')}</div>
  <p class="tip">To look for a new version, the app asks GitHub when you open it. Nothing about you or your camera is sent. Not made or endorsed by GoPro.</p></div>`;
