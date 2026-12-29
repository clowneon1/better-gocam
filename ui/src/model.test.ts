import { describe, expect, it } from 'vitest';
import { plain } from './look';
import * as m from './model';
import { flat, WHOLE } from './view';

const C = (o: Record<string, string>) => Object.entries(o).map(([id, name]) => ({ id: +id, name }));
const snap = (over: Partial<m.Snapshot> = {}): m.Snapshot => ({
  version: '0.1.0', update: null, updateError: null, updating: null, installing: false,
  output: '', outputError: null, look: plain(), view: flat(), place: WHOLE, frozen: false, desktop: false, hotkeys: false, autostart: false, desktopNote: '', ownPresets: [], filters: [], gpu: true, gpuName: '',
  mode: 'record', webcam: { lens: 4, res: 12 }, videoError: null, connected: true, model: 'HERO12 Black', firmware: '', battery: null, hot: false, busy: false, recording: false, recordSeconds: 0, card: 'ok', secondsLeft: 47377, photosLeft: 15034,
  group: 'video', preset: 7, clockWrong: null, copy: null, autoCopy: true, saveDir: '', previewLive: false,
  presets: [{ id: 7, group: 'video', name: 'Custom 1', captions: [[184, 2], [108, 1], [2, 1], [3, 9], [121, 0]] }],
  settings: { 2: 1, 3: 9, 108: 1, 121: 0, 134: 3, 135: 1, 184: 2 },
  labels: { 2: C({ 1: '4K', 9: '1080', 100: '5.3K', 108: '4K 8:7 V2' }), 3: C({ 0: '240', 2: '100', 5: '60', 6: '50', 8: '30', 9: '25', 10: '24' }), 108: C({ 1: '16:9', 3: '8:7' }),
    121: C({ 0: 'Wide', 3: 'Superview', 7: 'Max SuperView', 8: 'Linear + Horizon Leveling' }), 135: C({ 0: 'Off', 1: 'On' }), 184: C({ 0: 'Standard', 2: 'Log' }), 777: C({ 1: 'x' }) },
  ...over,
});

describe('names', () => {
  it('reads like a person would say it', () => {
    expect(m.pretty(2, '1080')).toBe('1080p');
    expect(m.pretty(2, '4K 9:16 V2')).toBe('4K');
    expect(m.pretty(3, '240.0')).toBe('240 fps');
    expect(m.pretty(121, 'Linear + Horizon Lock')).toBe('Linear, locked');
  });
  it('summarises a preset without repeating the shape', () => expect(m.summary(snap(), snap().presets[0])).toBe('Log, 4K, 25 fps, Wide'));
});
describe('webcam', () => {
  it('shows what the webcam is set to', () => {
    expect(m.camTiles.map(i => m.camLabel(snap(), i))).toEqual(['Linear', '1080p', '50 Hz']);
    expect(m.camLabel(snap({ settings: {} }), m.ID.hz)).toBe('Unknown');
  });
  it('sends only the thing that changed', () => {
    expect(m.camChange(m.ID.camLens, 2)).toEqual({ lens: 2 });
    expect(m.camChange(m.ID.camRes, 7)).toEqual({ res: 7 });
    expect(m.camChange(m.ID.hz, 2)).toEqual({ hz: 2 });
  });
  it('explains the frame rate that comes with each frequency', () => expect(m.camOptions(m.ID.hz).map(o => o.note)).toEqual(['25 fps', '30 fps']));
});
describe('layout', () => {
  it('puts the video headline settings in the dock and the rest in the panel', () => {
    expect(m.tiles(snap())).toEqual([108, 2, 3, 121]);
    expect(m.extras(snap())).toEqual([135, 184]);
  });
  it('follows the camera for other modes and hides unknown settings', () => {
    const s = snap({ group: 'photo', preset: 1, presets: [{ id: 1, group: 'photo', name: 'Burst', captions: [[126, 0], [125, 2], [122, 101]] }], settings: { 125: 2, 122: 101 }, labels: { 125: C({ 2: 'HDR' }), 122: C({ 101: 'Wide' }), 126: C({ 0: '?' }) } });
    expect(m.tiles(s)).toEqual([125, 122]);
  });
});
describe('options', () => {
  it('shows only frame rates that fit 50 Hz, slowest first', () => expect(m.options(snap(), 3, null).map(o => o.name)).toEqual(['24 fps', '25 fps', '50 fps', '100 fps']));
  it('switches to the 60 Hz family', () => expect(m.options(snap({ settings: { ...snap().settings, 134: 2 } }), 3, null).map(o => o.name)).toEqual(['24 fps', '30 fps', '60 fps', '240 fps']));
  it('dims what the camera refuses, never the current choice', () => expect(m.options(snap(), 3, [10]).filter(o => o.off).map(o => o.name)).toEqual(['50 fps', '100 fps']));
  it('hides sizes that belong to another shape, largest first', () => expect(m.options(snap(), 2, [100, 1, 9]).map(o => o.name)).toEqual(['5.3K', '4K', '1080p']));
  it('offers Max lenses only with the lens mod', () => {
    expect(m.options(snap(), 121, [0, 3, 8]).some(o => /Max/.test(o.name))).toBe(false);
    expect(m.options(snap(), 121, [7]).some(o => o.name === 'Max SuperView')).toBe(true);
  });
  it('puts reversed camera lists in order', () => expect(m.options(snap({ labels: { 156: C({ 100: 'No Limit', 2: '30 Seconds', 1: '15 Seconds' }).reverse() } }), 156, null).map(o => o.name)).toEqual(['15 seconds', '30 seconds', 'No limit']));
  it('explains frame rates', () => { expect(m.fpsNote(100, true)).toBe('4× slow motion'); expect(m.fpsNote(60, false)).toBe('2× slow motion'); expect(m.fpsNote(24, true)).toBe('Film look'); });
});
describe('status text', () => {
  it('formats time', () => { expect(m.span(47377)).toBe('13 h 9 min'); expect(m.span(42)).toBe('42 s'); expect(m.timer(65)).toBe('1:05'); expect(m.timer(3661)).toBe('1:01:01'); });
  it('never calls a missing battery 0%', () => { expect(m.power(snap())).toBe('USB power, no battery'); expect(m.power(snap({ battery: 0 }))).toBe('Battery 0%'); expect(m.power(snap({ hot: true }))).toBe('Too hot'); });
  it('reports the card', () => { expect(m.left(snap({ card: 'missing' }))).toBe('No memory card'); expect(m.left(snap({ group: 'photo' }))).toBe('15,034 photos left'); });
  it('shows the camera date', () => { expect(m.day('2016-01-01T00:04')).toBe('1 January 2016'); expect(m.day('nope')).toBe('nope'); });
  it('cycles themes', () => expect(m.nextTheme(m.nextTheme(m.nextTheme('system')))).toBe('system'));
  it('escapes names from the camera', () => expect(m.esc('<img src=x onerror="a">')).not.toMatch(/[<>"]/));
});

it('says whether other apps can use the camera', () => {
  expect(m.output(snap({ output: 'ready' }))).toBe('Ready for Zoom and OBS');
  expect(m.output(snap({ output: 'used' }))).toBe('In use by another app');
  expect(m.output(snap({ output: 'missing' }))).toContain('Install the app');
  expect(m.output(snap({ output: 'missing', outputError: 'Blocked' }))).toBe('Not in Zoom or OBS');
});
