import { expect, test } from '@playwright/test';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

// Builds a small installer around the real src-tauri/camera.nsh and looks at its windows. It installs nothing.
test.skip(process.platform !== 'win32', 'The installer is for Windows');
const hooks = resolve(import.meta.dirname, '../../src-tauri/camera.nsh');
// `tauri build` downloads it, and the desktop tests need that build anyway.
// The folder is NSIS-3.13 or later; older versions of tauri called it NSIS, and it may still be there.
const tools = join(process.env.LOCALAPPDATA ?? '', 'tauri');
const nsis = existsSync(tools) ? readdirSync(tools).filter(d => /^NSIS(-[\d.]+)?$/.test(d)).sort((a, b) => a.localeCompare(b, 'en', { numeric: true })).at(-1) : undefined;
const makensis = join(tools, nsis ?? 'NSIS', 'makensis.exe');
let dir = '';
test.beforeAll(() => { dir = mkdtempSync(join(tmpdir(), 'studio-installer-')); });
test.afterAll(() => { try { rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* Windows may hold a closed program a little longer */ } });

/** `oldWindows` asks for a Windows newer than any, so this computer counts as too old. */
function build(name: string, oldWindows: boolean) {
  const exe = join(dir, `${name}.exe`), done = join(dir, `${name}.txt`), script = join(dir, `${name}.nsi`);
  writeFileSync(script, `Unicode true
!include MUI2.nsh
!include FileFunc.nsh
!include "${hooks}"
Name "Installer test"
OutFile "${exe}"
RequestExecutionLevel user
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_LANGUAGE "English"
Section
  FileOpen $0 "${done}" w
  FileClose $0
  SetRebootFlag true ; what deleting a vcam.old still in use does
SectionEnd
`);
  const r = spawnSync(makensis, ['/V2', ...(oldWindows ? ['/DCAMERA_BUILD=999999'] : []), script], { encoding: 'utf8' });
  expect(r.status, `${r.error ?? ''}${r.stdout}${r.stderr}`).toBe(0);
  return { exe, installed: () => existsSync(done) };
}

/** Everything written in the program's windows. With `press`, also presses that button. */
function look(pid: number, press: '' | 'OK' | 'Cancel' = '') {
  const r = spawnSync('powershell', ['-NoProfile', '-Command', `
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    Add-Type -Namespace W -Name M -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr w, uint m, System.IntPtr a, System.IntPtr b);'
    $A = [System.Windows.Automation.AutomationElement]; $T = [System.Windows.Automation.TreeScope]
    $mine = New-Object System.Windows.Automation.PropertyCondition($A::ProcessIdProperty, ${pid})
    foreach ($w in $A::RootElement.FindAll($T::Children, $mine)) { foreach ($e in $w.FindAll($T::Subtree, [System.Windows.Automation.Condition]::TrueCondition)) {
      $e.Current.Name
      if ('${press}' -and $e.Current.Name -eq '${press}') { [void][W.M]::PostMessage($w.Current.NativeWindowHandle, 0x111, ${press === 'OK' ? 1 : 2}, $e.Current.NativeWindowHandle); exit } # WM_COMMAND: a click is ignored while another window is in front
    } }`], { encoding: 'utf8' });
  return r.stdout;
}

const start = (exe: string, ...args: string[]) => {
  const p = spawn(exe, args);
  const exited = new Promise(r => p.once('exit', r));
  return { pid: p.pid!, exited, kill: async () => { p.kill(); await exited; } };
};
/** Answers the warning, again if Windows lost the first press. */
const answer = (pid: number, button: 'OK' | 'Cancel') => expect.poll(() => { look(pid, button); return look(pid); }, { timeout: 20_000 }).not.toContain(warning);
const warning = 'That needs Windows 11', finished = 'Completing Installer test Setup';

test('on Windows 10 the installer warns first, and Cancel installs nothing', async () => {
  const it = build('cancel', true), p = start(it.exe);
  try {
    await expect.poll(() => look(p.pid), { timeout: 20_000 }).toContain(warning);
    expect(it.installed()).toBe(false);
    await answer(p.pid, 'Cancel');
    await p.exited;
    expect(it.installed()).toBe(false);
  } finally { await p.kill(); }
});

test('on Windows 10 OK installs, and the last page does not ask for a restart', async () => {
  const it = build('ok', true), p = start(it.exe);
  try {
    await expect.poll(() => look(p.pid), { timeout: 20_000 }).toContain(warning);
    await answer(p.pid, 'OK');
    await expect.poll(() => look(p.pid), { timeout: 20_000 }).toContain(finished);
    expect(look(p.pid)).not.toMatch(/reboot|restart/i);
    expect(it.installed()).toBe(true);
  } finally { await p.kill(); }
});

test('Windows 11, updates from the app and silent installs get no warning', async () => {
  const old = build('quiet', true);
  for (const [exe, ...args] of [[build('new', false).exe], [old.exe, '/P', '/R', '/UPDATE']]) {
    const p = start(exe, ...args);
    try { await expect.poll(() => look(p.pid), { timeout: 20_000 }).toContain(finished); } finally { await p.kill(); }
  }
  const silent = build('silent', true), p = start(silent.exe, '/S');
  try { expect(await Promise.race([p.exited, new Promise(r => setTimeout(() => r('still running'), 10_000))])).toBe(0); } finally { await p.kill(); }
  expect(silent.installed()).toBe(true);
});
