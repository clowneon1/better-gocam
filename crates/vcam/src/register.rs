//! Shows the camera to Windows. It stays there when the app closes, showing plain grey, because OBS
//! gives up on a camera that disappears and does not find it again. The uninstaller takes it away.

use crate::{decode::Media, source::CLSID_CAMERA, NAME};
use std::sync::mpsc;
use windows::{core::*, Win32::{Foundation::*, Media::MediaFoundation::*, System::{LibraryLoader::*, Registry::*}}};

fn class() -> String { format!("{{{CLSID_CAMERA:?}}}") }

/// True when the installer has put the camera part in place.
pub fn installed() -> bool {
    let key = HSTRING::from(format!("SOFTWARE\\Classes\\CLSID\\{}\\InprocServer32", class()));
    let (mut buf, mut len) = ([0u16; 1024], 2048u32);
    let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, None, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut len)) };
    r == ERROR_SUCCESS && std::path::Path::new(&String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)])).exists()
}

/// Our hold on the camera while the app runs. The camera itself stays when this is dropped.
pub struct VirtualCamera { stop: Option<mpsc::Sender<()>>, thread: Option<std::thread::JoinHandle<()>> }
impl VirtualCamera {
    pub fn start() -> std::result::Result<Self, String> {
        let (stop, stopped) = mpsc::channel::<()>();
        let (tell, told) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let r = Media::start().and_then(|m| Ok((unsafe { let c = create()?; c.Start(None)?; c }, m)));
            match r {
                Ok((camera, _media)) => {
                    let _ = tell.send(Ok(()));
                    let _ = stopped.recv();
                    unsafe { let _ = camera.Shutdown(); }
                }
                Err(e) => { let _ = tell.send(Err(e)); }
            }
        });
        match told.recv() {
            Ok(Ok(())) => Ok(Self { stop: Some(stop), thread: Some(thread) }),
            Ok(Err(e)) if e.code() == E_ACCESSDENIED => Err("Windows blocked the camera. In Settings, Privacy, Camera, allow desktop apps to use the camera.".into()),
            Ok(Err(e)) if e.code() == HRESULT::from_win32(ERROR_PROC_NOT_FOUND.0) => Err("Other apps can only use this camera on Windows 11.".into()),
            Ok(Err(e)) => Err(format!("Windows did not add the camera: {e}")),
            Err(_) => Err("Windows did not add the camera.".into()),
        }
    }
}
impl Drop for VirtualCamera {
    fn drop(&mut self) { drop(self.stop.take()); if let Some(t) = self.thread.take() { let _ = t.join(); } }
}

type Create = unsafe extern "system" fn(MFVirtualCameraType, MFVirtualCameraLifetime, MFVirtualCameraAccess, PCWSTR, PCWSTR, *const GUID, u32, *mut *mut core::ffi::c_void) -> HRESULT;
unsafe fn create() -> Result<IMFVirtualCamera> {
    // Looked up by hand: Windows 10 does not have it, and the app must still start there.
    let dll = LoadLibraryExW(w!("mfsensorgroup.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let f = GetProcAddress(dll, s!("MFCreateVirtualCamera")).ok_or_else(|| Error::from(ERROR_PROC_NOT_FOUND))?;
    let f: Create = std::mem::transmute(f);
    let (name, id, mut p) = (HSTRING::from(NAME), HSTRING::from(class()), std::ptr::null_mut());
    f(MFVirtualCameraType_SoftwareCameraSource, MFVirtualCameraLifetime_System, MFVirtualCameraAccess_CurrentUser, PCWSTR(name.as_ptr()), PCWSTR(id.as_ptr()), std::ptr::null(), 0, &mut p).ok()?;
    Ok(IMFVirtualCamera::from_raw(p))
}

/// Takes the camera out of Windows, for the uninstaller.
pub fn remove() -> std::result::Result<(), String> {
    let r = Media::start().and_then(|_media| unsafe { let c = create()?; let r = c.Remove(); let _ = c.Shutdown(); r });
    r.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_installer_registers_this_camera() {
        let nsh = include_str!("../../../src-tauri/camera.nsh");
        assert!(nsh.contains(&class()), "{} is not in camera.nsh", class());
        let (away, key) = (nsh.find("--remove-camera").unwrap(), nsh.find("DeleteRegKey").unwrap());
        assert!(away < key, "the camera must go while Windows can still load it");
    }
}
