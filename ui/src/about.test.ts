import { describe, expect, it } from 'vitest';
import { about, size, updateText, whatsNew, type About, type Update } from './about';

const update: Update = { version: '1.2.0', newer: true, notes: '', body: '', bytes: 3_300_000 };
const s = (over: Partial<About> = {}): About => ({ version: '1.0.0', update, updateError: null, updating: null, installing: false, recording: false, ...over });
describe('about', () => {
  it('says what is happening with updates', () => {
    expect(updateText(s({ update: null }))).toBe('Checking for updates');
    expect(updateText(s({ update: { ...update, newer: false } }))).toBe('You have the newest version');
    expect(updateText(s())).toBe('Version 1.2.0 is here');
    expect(updateText(s({ updating: 0 }))).toBe('Downloading version 1.2.0: 0%');
    expect(updateText(s({ updating: 100 }))).toMatch(/permission/);
    expect(updateText(s({ installing: true }))).toMatch(/^Installing/);
  });
  it("shows what's new: the points above the first heading, as plain text", () => {
    expect(whatsNew('Intro.\r\n\r\n- **`Zoom` in.** Get [more](https://x.y/z) detail.\r\n- No bold here\r\n\r\n## Install\r\n\r\n- Run it'))
      .toEqual([{ title: 'Zoom in.', text: 'Get more detail.' }, { title: '', text: 'No bold here' }]);
    expect(whatsNew('')).toEqual([]);
    expect(whatsNew('Only words.')).toEqual([]);
  });
  it('offers the update only when this copy can install it', () => {
    expect(about(s())).toContain('Update now');
    expect(about(s())).toContain('3.1 MB');
    const other = about(s({ update: { ...update, bytes: null } }));
    expect(other).not.toContain('Update now');
    expect(other).toContain('release page');
    expect(about(s({ update: { ...update, newer: false } }))).not.toContain('Update now');
    expect(about(s({ recording: true }))).toMatch(/data-do="update" disabled/);
  });
  it('never puts text from GitHub into the page as code', () => expect(about(s({ update: { ...update, body: '- <img src=x onerror=alert(1)>' } }))).not.toContain('<img'));
  it('shows sizes', () => expect(size(3_327_561)).toBe('3.2 MB'));
});
