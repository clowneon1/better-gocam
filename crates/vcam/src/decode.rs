//! Decodes the camera's H.264 with Windows' own decoder.

use crate::{paint::Painter, share::Picture};
use look::{Grade, Place};
use std::{mem::ManuallyDrop, sync::Arc};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D::*, Direct3D10::ID3D10Multithread, Direct3D11::*, Dxgi::Common::*}, Media::MediaFoundation::*, System::Com::*}};

/// Media Foundation and COM on one thread. Keep it alive for as long as anything here is used.
pub struct Media;
impl Media {
    pub fn start() -> Result<Self> { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); MFStartup(MF_VERSION, MFSTARTUP_FULL)?; } Ok(Self) }
}
impl Drop for Media { fn drop(&mut self) { unsafe { let _ = MFShutdown(); CoUninitialize(); } } }

struct Gpu { device: ID3D11Device, context: ID3D11DeviceContext, manager: IMFDXGIDeviceManager, painter: Option<Painter>, copy: Option<(ID3D11Texture2D, u32, u32)> }
impl Gpu {
    unsafe fn new() -> Result<Self> {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
        let device: ID3D11Device = device.ok_or(E_FAIL)?;
        let _ = device.cast::<ID3D10Multithread>()?.SetMultithreadProtected(true);
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.ok_or(E_FAIL)?;
        manager.ResetDevice(&device, token)?;
        Ok(Self { device, context: context.ok_or(E_FAIL)?, manager, painter: None, copy: None })
    }
}

pub struct Decoder { skip: bool, grade: Option<Arc<Grade>>, place: Place, buffers: (Vec<u8>, Vec<u8>), moved: (Vec<u8>, Vec<u8>), mft: IMFTransform, gpu: Option<Gpu>, own: Option<IMFSample>, w: usize, h: usize, rows: usize, pitch: usize, full_range: bool }
impl Decoder {
    /// Uses the graphics card's separate video decoder if `gpu`, otherwise the processor.
    pub fn new(gpu: bool) -> Result<Self> {
        unsafe {
            let mft: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            mft.GetAttributes()?.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let gpu = if gpu { Some(Gpu::new()?) } else { None };
            if let Some(g) = &gpu { mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, g.manager.as_raw() as usize)?; }
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            mft.SetInputType(0, &t, 0)?;
            let mut d = Self { skip: false, grade: None, place: look::WHOLE, buffers: Default::default(), moved: Default::default(), mft, gpu, own: None, w: 0, h: 0, rows: 0, pitch: 0, full_range: false };
            d.choose_output()?;
            d.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            Ok(d)
        }
    }
    /// Changes the colors of every picture from now on. None passes them on as they are.
    pub fn set_grade(&mut self, g: Option<Arc<Grade>>) { self.grade = g; }
    /// Zooms, turns or mirrors every picture from now on. Works only together with a grade.
    pub fn set_place(&mut self, p: Place) { self.place = p; }
    /// Decodes without handing the pictures over, to catch up.
    pub fn skip(&mut self, on: bool) { self.skip = on; }
    pub fn uses_gpu(&self) -> bool { self.gpu.is_some() }

    unsafe fn choose_output(&mut self) -> Result<()> {
        for i in 0.. {
            let t = self.mft.GetOutputAvailableType(0, i)?;
            if t.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12 { continue; }
            self.mft.SetOutputType(0, &t, 0)?;
            let size = t.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0);
            (self.w, self.h, self.rows) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize, (size & 0xFFFF_FFFF) as usize);
            self.pitch = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(self.w, |v| v as usize);
            // 1080 lines are stored as 1088, so cut to what is meant to be seen.
            let mut a = MFVideoArea::default();
            let bytes = std::slice::from_raw_parts_mut(&mut a as *mut _ as *mut u8, size_of::<MFVideoArea>());
            if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok() && a.Area.cx > 0 { (self.w, self.h) = (a.Area.cx as usize, a.Area.cy as usize); }
            self.full_range = t.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).is_ok_and(|r| r == MFNominalRange_0_255.0 as u32);
            self.own = None;
            return Ok(());
        }
        Err(MF_E_INVALIDMEDIATYPE.into())
    }

    /// Feeds one complete frame. `out` gets every picture that is ready.
    pub fn push(&mut self, data: &[u8], micros: i64, mut out: impl FnMut(&Picture)) -> Result<()> {
        unsafe {
            let b = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            b.Unlock()?;
            b.SetCurrentLength(data.len() as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&b)?;
            s.SetSampleTime(micros * 10)?;
            match self.mft.ProcessInput(0, &s, 0) {
                Err(e) if e.code() == MF_E_NOTACCEPTING => { self.pull(&mut out)?; self.mft.ProcessInput(0, &s, 0)?; }
                r => r?,
            }
            self.pull(&mut out)
        }
    }

    unsafe fn pull(&mut self, out: &mut impl FnMut(&Picture)) -> Result<()> {
        loop {
            let info = self.mft.GetOutputStreamInfo(0)?;
            let theirs = info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0;
            if !theirs && self.own.is_none() {
                let s = MFCreateSample()?;
                s.AddBuffer(&MFCreateMemoryBuffer(info.cbSize)?)?;
                self.own = Some(s);
            }
            // The decoder refuses a used buffer unless it is marked empty again.
            if let Some(s) = self.own.as_ref().filter(|_| !theirs) { s.GetBufferByIndex(0)?.SetCurrentLength(0)?; }
            let mut b = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(if theirs { None } else { self.own.clone() }), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
            let mut status = 0;
            let r = self.mft.ProcessOutput(0, &mut b, &mut status);
            let sample = ManuallyDrop::take(&mut b[0].pSample);
            drop(ManuallyDrop::take(&mut b[0].pEvents));
            match r {
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => { self.choose_output()?; continue; }
                r => r?,
            }
            if let Some(s) = sample { if self.gpu.is_some() && theirs { self.read_texture(&s, out)? } else { self.read_memory(&s, out)? } }
        }
    }
    /// Hands over a picture that is in normal memory.
    unsafe fn give(&mut self, p: *const u8, pitch: usize, rows: usize, out: &mut impl FnMut(&Picture)) {
        let (w, h) = (self.w, self.h);
        let (y, uv) = (std::slice::from_raw_parts(p, pitch * (h - 1) + w), std::slice::from_raw_parts(p.add(pitch * rows), pitch * (h / 2 - 1) + w));
        if self.skip { return; }
        let Some(g) = &self.grade else { return out(&Picture { y, uv, pitch, uv_pitch: pitch, w, h, full_range: self.full_range }) };
        let (oy, ouv) = &mut self.buffers;
        oy.resize(w * h, 0);
        ouv.resize(w * h / 2, 0);
        let (y, uv, pitch) = if self.place == look::WHOLE { (y, uv, pitch) } else {
            let (my, muv) = &mut self.moved;
            my.resize(w * h, 0);
            muv.resize(w * h / 2, 0);
            look::move_nv12(self.place, y, uv, pitch, pitch, (w, h), my, muv);
            (&my[..], &muv[..], w)
        };
        look::grade_nv12(g, y, uv, pitch, pitch, (w, h), self.full_range, oy, ouv);
        out(&Picture { y: oy, uv: ouv, pitch: w, uv_pitch: w, w, h, full_range: false });
    }
    unsafe fn read_memory(&mut self, s: &IMFSample, out: &mut impl FnMut(&Picture)) -> Result<()> {
        let b = s.GetBufferByIndex(0)?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0);
        b.Lock(&mut p, None, Some(&mut len))?;
        if self.h >= 2 && len as usize >= self.pitch * self.rows * 3 / 2 { self.give(p, self.pitch, self.rows, out); }
        b.Unlock()
    }
    unsafe fn read_texture(&mut self, s: &IMFSample, out: &mut impl FnMut(&Picture)) -> Result<()> {
        let b: IMFDXGIBuffer = s.GetBufferByIndex(0)?.cast()?;
        let mut t: Option<ID3D11Texture2D> = None;
        b.GetResource(&ID3D11Texture2D::IID, &mut t as *mut _ as _)?;
        let (t, index) = (t.ok_or(E_FAIL)?, b.GetSubresourceIndex()?);
        let mut d = D3D11_TEXTURE2D_DESC::default();
        t.GetDesc(&mut d);
        if self.h < 2 || self.skip { return Ok(()); }
        let g = self.gpu.as_mut().ok_or(E_FAIL)?;
        if let Some(grade) = &self.grade {
            if g.painter.is_none() { g.painter = Some(Painter::new(&g.device, &g.context)?); }
            let [ty, tuv] = g.painter.as_mut().ok_or(E_FAIL)?.paint(grade, self.place, &t, index, (d.Width, d.Height), (self.w, self.h), self.full_range)?;
            let (y, uv) = (Mapped::new(&g.context, &ty)?, Mapped::new(&g.context, &tuv)?);
            let (w, h) = (self.w, self.h);
            out(&Picture { y: y.bytes(h, w), uv: uv.bytes(h / 2, w), pitch: y.pitch(), uv_pitch: uv.pitch(), w, h, full_range: false });
            return Ok(());
        }
        if !g.copy.as_ref().is_some_and(|c| (c.1, c.2) == (d.Width, d.Height)) {
            let mut c = None;
            let plain = D3D11_TEXTURE2D_DESC { MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_NV12, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d };
            g.device.CreateTexture2D(&plain, None, Some(&mut c))?;
            g.copy = Some((c.ok_or(E_FAIL)?, d.Width, d.Height));
        }
        let (copy, context) = (g.copy.as_ref().unwrap().0.clone(), g.context.clone());
        context.CopySubresourceRegion(&copy, 0, 0, 0, 0, &t, index, None);
        let m = Mapped::new(&context, &copy)?;
        self.give(m.at.pData as *const u8, m.pitch(), d.Height as usize, out);
        Ok(())
    }
}

/// A texture open for reading, until this is dropped.
struct Mapped { context: ID3D11DeviceContext, texture: ID3D11Texture2D, at: D3D11_MAPPED_SUBRESOURCE }
impl Mapped {
    unsafe fn new(context: &ID3D11DeviceContext, texture: &ID3D11Texture2D) -> Result<Self> {
        let mut at = D3D11_MAPPED_SUBRESOURCE::default();
        context.Flush();
        // Sleep while the card works, so waiting costs the processor nothing.
        for _ in 0..200 {
            if context.Map(texture, 0, D3D11_MAP_READ, D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32, Some(&mut at)).is_ok() { break; }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if at.pData.is_null() { context.Map(texture, 0, D3D11_MAP_READ, 0, Some(&mut at))?; }
        Ok(Self { context: context.clone(), texture: texture.clone(), at })
    }
    fn pitch(&self) -> usize { self.at.RowPitch as usize }
    unsafe fn bytes(&self, rows: usize, w: usize) -> &[u8] { std::slice::from_raw_parts(self.at.pData as *const u8, self.pitch() * (rows - 1) + w) }
}
impl Drop for Mapped { fn drop(&mut self) { unsafe { self.context.Unmap(&self.texture, 0) } } }

/// The name of the graphics card that `Decoder` uses, such as "NVIDIA GeForce RTX 3070".
pub fn graphics_card() -> Option<String> {
    use windows::Win32::Graphics::Dxgi::*;
    unsafe {
        let d = CreateDXGIFactory1::<IDXGIFactory1>().ok()?.EnumAdapters1(0).ok()?.GetDesc1().ok()?;
        if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 { return None; } // Windows' stand-in, not a card
        let n = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len());
        Some(String::from_utf16_lossy(&d.Description[..n]).trim().to_string()).filter(|n| !n.is_empty())
    }
}
