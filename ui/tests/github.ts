import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';

/** Stands in for GitHub: answers with one release and its installer, and counts how often it was asked. */
export async function github() {
  const setup = Buffer.alloc(3 << 20, 'an installer');
  const g = { version: '9.1.0', evil: false, down: false, asked: 0, url: '', close: () => server.close() };
  const server = createServer((q, r) => {
    if (g.down) return void r.writeHead(500).end();
    if (q.url !== '/latest') return void r.end(g.evil ? Buffer.alloc(setup.length, 'something else') : setup);
    g.asked++;
    const name = `better-gocam_${g.version}_x64-setup.exe`;
    r.end(JSON.stringify({
      tag_name: `v${g.version}`, body: '- **Sharper zoom.** The picture stays clear.\n\n## Install\n\n- Run it',
      assets: [{ name, size: setup.length, digest: `sha256:${createHash('sha256').update(setup).digest('hex')}`, browser_download_url: `${g.url}/download/v${g.version}/${name}` }],
    }));
  });
  await new Promise<void>(ok => server.listen(0, '127.0.0.1', ok));
  g.url = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  return g;
}
