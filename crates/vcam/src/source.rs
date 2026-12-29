//! What Windows' camera service loads: a camera that shows the pictures from [`crate::share`].

use crate::{share::Reader, SHARE};
use std::sync::{atomic::{AtomicBool, AtomicU32, Ordering::SeqCst}, mpsc, Mutex, RwLock};
use windows::{core::*, Win32::{Foundation::*, Media::{KernelStreaming::*, MediaFoundation::*}, System::Com::{StructuredStorage::*, *}}};

pub const CLSID_CAMERA: GUID = GUID::from_u128(0x7d1c2f0e_5b0a_4c1e_9d4e_2a6b8f3c71e5);
/// Lets tests run beside an installed copy. The camera service always uses [`SHARE`].
pub static TEST_SHARE: RwLock<Option<String>> = RwLock::new(None);
static OBJECTS: AtomicU32 = AtomicU32::new(0);

const SIZES: [(u32, u32); 2] = [(1920, 1080), (1280, 720)];
fn ratio(a: u32, b: u32) -> u64 { (a as u64) << 32 | b as u64 }
fn time() -> PROPVARIANT { unsafe { PROPVARIANT::from(MFGetSystemTime()) } }

unsafe fn nv12((w, h): (u32, u32)) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, ratio(w, h))?;
    t.SetUINT64(&MF_MT_FRAME_RATE, ratio(30, 1))?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, ratio(1, 1))?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
    t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
    t.SetUINT32(&MF_MT_DEFAULT_STRIDE, w)?;
    t.SetUINT32(&MF_MT_SAMPLE_SIZE, w * h * 3 / 2)?;
    t.SetUINT32(&MF_MT_AVG_BITRATE, w * h * 12 * 30)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    Ok(t)
}
unsafe fn stream_attributes(a: &IMFAttributes) -> Result<()> {
    a.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
    a.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, 0)?;
    a.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
    a.SetUINT32(&MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, MFFrameSourceTypes_Color.0 as u32)
}

/// What a running stream needs, moved to its own thread.
struct Job { queue: IMFMediaEventQueue, media_type: IMFMediaType, allocator: Option<IMFVideoSampleAllocator>, tokens: mpsc::Receiver<Option<IUnknown>> }
unsafe impl Send for Job {}
struct Token(mpsc::Sender<Option<IUnknown>>);
unsafe impl Send for Token {}

#[implement(IMFMediaStream2)]
struct Stream { queue: IMFMediaEventQueue, descriptor: IMFStreamDescriptor, attributes: IMFAttributes, parent: Mutex<Option<IMFMediaSource>>, allocator: Mutex<Option<IMFVideoSampleAllocator>>, running: Mutex<Option<(Token, std::thread::JoinHandle<()>)>> }
impl Stream {
    unsafe fn new() -> Result<Self> {
        let types = [Some(nv12(SIZES[0])?), Some(nv12(SIZES[1])?)];
        let descriptor = MFCreateStreamDescriptor(0, &types)?;
        descriptor.GetMediaTypeHandler()?.SetCurrentMediaType(types[0].as_ref())?;
        stream_attributes(&descriptor.cast()?)?;
        let mut a = None;
        MFCreateAttributes(&mut a, 4)?;
        let attributes = a.ok_or(E_FAIL)?;
        stream_attributes(&attributes)?;
        Ok(Self { queue: MFCreateEventQueue()?, descriptor, attributes, parent: Mutex::new(None), allocator: Mutex::new(None), running: Mutex::new(None) })
    }
    unsafe fn begin(&self, media_type: IMFMediaType) -> Result<()> {
        self.end();
        let allocator = self.allocator.lock().unwrap().clone();
        if let Some(a) = &allocator { a.InitializeSampleAllocator(10, &media_type)?; }
        let (tx, tokens) = mpsc::channel();
        let job = Job { queue: self.queue.clone(), media_type, allocator, tokens };
        let thread = std::thread::Builder::new().name("GoCam".into()).spawn(move || { let j = job; let _ = unsafe { deliver(j) }; }).map_err(|_| Error::from(E_FAIL))?;
        *self.running.lock().unwrap() = Some((Token(tx), thread));
        self.queue.QueueEventParamVar(MEStreamStarted.0 as u32, &GUID::zeroed(), S_OK, &time())
    }
    fn end(&self) -> bool {
        let Some((tx, thread)) = self.running.lock().unwrap().take() else { return false };
        drop(tx);
        let _ = thread.join();
        if let Some(a) = &*self.allocator.lock().unwrap() { unsafe { let _ = a.UninitializeSampleAllocator(); } }
        true
    }
}

/// Answers each request with the next picture as soon as the app has one. Without new pictures it
/// repeats the last one ten times a second, so apps see a slow camera and not a broken one.
unsafe fn deliver(j: Job) -> Result<()> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let size = j.media_type.GetUINT64(&MF_MT_FRAME_SIZE)?;
    let (w, h) = ((size >> 32) as usize, (size & 0xFFFF_FFFF) as usize);
    let reader = match &*TEST_SHARE.read().unwrap() { Some(n) => Reader::create(n), None => Reader::create(SHARE) }.ok();
    while let Ok(token) = j.tokens.recv() {
        match &reader { Some(r) => { r.alive(); r.wait(100); } None => std::thread::sleep(std::time::Duration::from_millis(100)) }
        let sample = match &j.allocator {
            Some(a) => {
                let mut s = a.AllocateSample();
                for _ in 0..50 { if s.is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(2)); s = a.AllocateSample(); }
                s
            }
            None => MFCreate2DMediaBuffer(w as u32, h as u32, MFVideoFormat_NV12.data1, false).and_then(|b| { let s = MFCreateSample()?; s.AddBuffer(&b)?; Ok(s) }),
        };
        let r = sample.and_then(|s| {
            let b = s.GetBufferByIndex(0)?;
            let two: IMF2DBuffer2 = b.cast()?;
            let (mut line, mut pitch, mut start, mut len) = (std::ptr::null_mut(), 0i32, std::ptr::null_mut(), 0u32);
            two.Lock2DSize(MF2DBuffer_LockFlags_Write, &mut line, &mut pitch, &mut start, &mut len)?;
            let p = pitch as usize;
            if pitch > 0 && p >= w && len as usize >= p * h * 3 / 2 && !reader.as_ref().is_some_and(|r| r.copy_to(line, p, w, h)) {
                // No picture yet: plain dark grey.
                std::ptr::write_bytes(line, 40, p * h);
                std::ptr::write_bytes(line.add(p * h), 128, p * h / 2);
            }
            two.Unlock2D()?;
            b.SetCurrentLength((w * h * 3 / 2) as u32)?;
            s.SetSampleTime(MFGetSystemTime())?;
            s.SetSampleDuration(333_333)?;
            if let Some(t) = &token { s.SetUnknown(&MFSampleExtension_Token, t)?; }
            j.queue.QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, &s)
        });
        if let Err(e) = r { let _ = j.queue.QueueEventParamVar(MEError.0 as u32, &GUID::zeroed(), e.code(), &PROPVARIANT::default()); }
    }
    Ok(())
}

macro_rules! events { ($t:ty) => {
    impl IMFMediaEventGenerator_Impl for $t {
        fn GetEvent(&self, f: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> { unsafe { self.queue.GetEvent(f.0) } }
        fn BeginGetEvent(&self, c: Ref<IMFAsyncCallback>, s: Ref<IUnknown>) -> Result<()> { unsafe { self.queue.BeginGetEvent(c.as_ref(), s.as_ref()) } }
        fn EndGetEvent(&self, r: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> { unsafe { self.queue.EndGetEvent(r.as_ref()) } }
        fn QueueEvent(&self, m: u32, g: *const GUID, h: HRESULT, v: *const PROPVARIANT) -> Result<()> { unsafe { self.queue.QueueEventParamVar(m, g, h, v) } }
    }
} }
events!(Stream_Impl);
impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> { self.parent.lock().unwrap().clone().ok_or(MF_E_SHUTDOWN.into()) }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> { Ok(self.descriptor.clone()) }
    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        match &*self.running.lock().unwrap() {
            Some((tx, _)) => tx.0.send(token.cloned()).map_err(|_| MF_E_INVALIDREQUEST.into()),
            None => Err(MF_E_INVALIDREQUEST.into()),
        }
    }
}
impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, s: MF_STREAM_STATE) -> Result<()> {
        match s {
            MF_STREAM_STATE_RUNNING => { let run = self.running.lock().unwrap().is_some(); if run { Ok(()) } else { unsafe { self.begin(self.descriptor.GetMediaTypeHandler()?.GetCurrentMediaType()?) } } }
            MF_STREAM_STATE_STOPPED => { self.end(); Ok(()) }
            _ => Err(MF_E_INVALID_STATE_TRANSITION.into()),
        }
    }
    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> { Ok(if self.running.lock().unwrap().is_some() { MF_STREAM_STATE_RUNNING } else { MF_STREAM_STATE_STOPPED }) }
}

#[implement(IMFMediaSourceEx, IMFGetService, IKsControl, IMFSampleAllocatorControl)]
struct Source { queue: IMFMediaEventQueue, attributes: IMFAttributes, presentation: IMFPresentationDescriptor, stream: ComObject<Stream>, seen: AtomicBool, closed: AtomicBool }
impl Source {
    unsafe fn new(from: &IMFAttributes) -> Result<IMFMediaSourceEx> {
        let stream = ComObject::new(Stream::new()?);
        let mut a = None;
        MFCreateAttributes(&mut a, 8)?;
        let attributes = a.ok_or(E_FAIL)?;
        from.CopyAllItems(&attributes)?;
        if let Ok(list) = MFCreateSensorProfileCollection() {
            let p = MFCreateSensorProfile(&KSCAMERAPROFILE_Legacy, 0, None)?;
            p.AddProfileFilter(0, w!("((RES==;FRT<=30,1;SUT==))"))?;
            list.AddProfile(&p)?;
            attributes.SetUnknown(&MF_DEVICEMFT_SENSORPROFILE_COLLECTION, &list)?;
        }
        let presentation = MFCreatePresentationDescriptor(Some(&[Some(stream.descriptor.clone())]))?;
        presentation.SelectStream(0)?;
        OBJECTS.fetch_add(1, SeqCst);
        let s = ComObject::new(Self { queue: MFCreateEventQueue()?, attributes, presentation, stream, seen: AtomicBool::new(false), closed: AtomicBool::new(false) });
        *s.stream.parent.lock().unwrap() = Some(s.to_interface::<IMFMediaSourceEx>().cast()?);
        Ok(s.to_interface())
    }
    fn open(&self) -> Result<()> { if self.closed.load(SeqCst) { Err(MF_E_SHUTDOWN.into()) } else { Ok(()) } }
}
impl Drop for Source { fn drop(&mut self) { OBJECTS.fetch_sub(1, SeqCst); } }
events!(Source_Impl);
impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> { self.open()?; Ok(MFMEDIASOURCE_IS_LIVE.0 as u32) }
    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> { self.open()?; unsafe { self.presentation.Clone() } }
    fn Start(&self, pd: Ref<IMFPresentationDescriptor>, format: *const GUID, _: *const PROPVARIANT) -> Result<()> {
        self.open()?;
        unsafe {
            if !format.is_null() && *format != GUID::zeroed() { return Err(MF_E_UNSUPPORTED_TIME_FORMAT.into()); }
            let (mut selected, mut d) = (FALSE, None);
            pd.ok()?.GetStreamDescriptorByIndex(0, &mut selected, &mut d)?;
            self.stream.end();
            if selected.as_bool() {
                let t = d.ok_or(E_FAIL)?.GetMediaTypeHandler()?.GetCurrentMediaType()?;
                self.stream.descriptor.GetMediaTypeHandler()?.SetCurrentMediaType(&t)?;
                let kind = if self.seen.swap(true, SeqCst) { MEUpdatedStream } else { MENewStream };
                self.queue.QueueEventParamUnk(kind.0 as u32, &GUID::zeroed(), S_OK, &self.stream.to_interface::<IUnknown>())?;
                self.stream.begin(t)?;
            }
            self.queue.QueueEventParamVar(MESourceStarted.0 as u32, &GUID::zeroed(), S_OK, &time())
        }
    }
    fn Stop(&self) -> Result<()> {
        self.open()?;
        unsafe {
            if self.stream.end() { self.stream.queue.QueueEventParamVar(MEStreamStopped.0 as u32, &GUID::zeroed(), S_OK, &time())?; }
            self.queue.QueueEventParamVar(MESourceStopped.0 as u32, &GUID::zeroed(), S_OK, &time())
        }
    }
    fn Pause(&self) -> Result<()> { Err(MF_E_INVALID_STATE_TRANSITION.into()) }
    fn Shutdown(&self) -> Result<()> {
        if self.closed.swap(true, SeqCst) { return Err(MF_E_SHUTDOWN.into()); }
        self.stream.end();
        unsafe { let _ = self.stream.queue.Shutdown(); let _ = self.queue.Shutdown(); }
        *self.stream.allocator.lock().unwrap() = None;
        let parent = self.stream.parent.lock().unwrap().take();
        drop(parent);
        Ok(())
    }
}
impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> { self.open()?; Ok(self.attributes.clone()) }
    fn GetStreamAttributes(&self, id: u32) -> Result<IMFAttributes> { self.open()?; if id == 0 { Ok(self.stream.attributes.clone()) } else { Err(MF_E_INVALIDSTREAMNUMBER.into()) } }
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> { Ok(()) } // pictures are already in normal memory
}
impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, p: *mut *mut core::ffi::c_void) -> Result<()> { if !p.is_null() { unsafe { *p = std::ptr::null_mut() } } Err(MF_E_UNSUPPORTED_SERVICE.into()) }
}
impl IMFSampleAllocatorControl_Impl for Source_Impl {
    fn SetDefaultAllocator(&self, id: u32, a: Ref<IUnknown>) -> Result<()> {
        if id != 0 { return Err(MF_E_INVALIDSTREAMNUMBER.into()); }
        *self.stream.allocator.lock().unwrap() = a.as_ref().map(|a| a.cast()).transpose()?;
        Ok(())
    }
    fn GetAllocatorUsage(&self, id: u32, input: *mut u32, usage: *mut MFSampleAllocatorUsage) -> Result<()> {
        if id != 0 { return Err(MF_E_INVALIDSTREAMNUMBER.into()); }
        if input.is_null() || usage.is_null() { return Err(E_POINTER.into()); }
        unsafe { *input = 0; *usage = MFSampleAllocatorUsage_UsesProvidedAllocator; }
        Ok(())
    }
}
/// "This camera has no such control", which is what Windows expects to hear.
fn no_control() -> Result<()> { Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into()) }
impl IKsControl_Impl for Source_Impl {
    fn KsProperty(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> { no_control() }
    fn KsMethod(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> { no_control() }
    fn KsEvent(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> { no_control() }
}

#[implement(IMFActivate)]
struct Activate { inner: IMFAttributes, made: Mutex<Option<IMFMediaSourceEx>> }
impl IMFActivate_Impl for Activate_Impl {
    fn ActivateObject(&self, iid: *const GUID, p: *mut *mut core::ffi::c_void) -> Result<()> {
        unsafe {
            if p.is_null() { return Err(E_POINTER.into()); }
            *p = std::ptr::null_mut();
            let mut m = self.made.lock().unwrap();
            if m.is_none() { *m = Some(Source::new(&self.inner)?); }
            m.as_ref().unwrap().query(iid, p).ok()
        }
    }
    fn ShutdownObject(&self) -> Result<()> { if let Some(s) = self.made.lock().unwrap().take() { unsafe { let _ = s.Shutdown(); } } Ok(()) }
    fn DetachObject(&self) -> Result<()> { *self.made.lock().unwrap() = None; Ok(()) }
}
/// Hands a call straight to the inner attribute store, exactly as it came in.
macro_rules! pass { ($s:ident . $f:ident ( $($a:expr),* )) => { unsafe { (Interface::vtable(&$s.inner).$f)(Interface::as_raw(&$s.inner), $($a),*).ok() } } }
macro_rules! read { ($s:ident . $f:ident ( $($a:expr),* ) -> $t:ty) => { unsafe { let mut v = std::mem::zeroed::<$t>(); (Interface::vtable(&$s.inner).$f)(Interface::as_raw(&$s.inner), $($a,)* &mut v as *mut $t as _).ok()?; Ok(v) } } }
use core::ffi::c_void;
impl IMFAttributes_Impl for Activate_Impl {
    fn GetItem(&self, k: *const GUID, v: *mut PROPVARIANT) -> Result<()> { pass!(self.GetItem(k, v as _)) }
    fn GetItemType(&self, k: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> { read!(self.GetItemType(k) -> MF_ATTRIBUTE_TYPE) }
    fn CompareItem(&self, k: *const GUID, v: *const PROPVARIANT) -> Result<BOOL> { read!(self.CompareItem(k, v as _) -> BOOL) }
    fn Compare(&self, o: Ref<IMFAttributes>, t: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> { unsafe { self.inner.Compare(o.as_ref(), t) } }
    fn GetUINT32(&self, k: *const GUID) -> Result<u32> { read!(self.GetUINT32(k) -> u32) }
    fn GetUINT64(&self, k: *const GUID) -> Result<u64> { read!(self.GetUINT64(k) -> u64) }
    fn GetDouble(&self, k: *const GUID) -> Result<f64> { read!(self.GetDouble(k) -> f64) }
    fn GetGUID(&self, k: *const GUID) -> Result<GUID> { read!(self.GetGUID(k) -> GUID) }
    fn GetStringLength(&self, k: *const GUID) -> Result<u32> { read!(self.GetStringLength(k) -> u32) }
    fn GetString(&self, k: *const GUID, p: PWSTR, n: u32, l: *mut u32) -> Result<()> { pass!(self.GetString(k, p, n, l)) }
    fn GetAllocatedString(&self, k: *const GUID, p: *mut PWSTR, l: *mut u32) -> Result<()> { pass!(self.GetAllocatedString(k, p, l)) }
    fn GetBlobSize(&self, k: *const GUID) -> Result<u32> { read!(self.GetBlobSize(k) -> u32) }
    fn GetBlob(&self, k: *const GUID, p: *mut u8, n: u32, l: *mut u32) -> Result<()> { pass!(self.GetBlob(k, p, n, l)) }
    fn GetAllocatedBlob(&self, k: *const GUID, p: *mut *mut u8, l: *mut u32) -> Result<()> { pass!(self.GetAllocatedBlob(k, p, l)) }
    fn GetUnknown(&self, k: *const GUID, i: *const GUID, p: *mut *mut c_void) -> Result<()> { pass!(self.GetUnknown(k, i, p)) }
    fn SetItem(&self, k: *const GUID, v: *const PROPVARIANT) -> Result<()> { pass!(self.SetItem(k, v as _)) }
    fn DeleteItem(&self, k: *const GUID) -> Result<()> { pass!(self.DeleteItem(k)) }
    fn DeleteAllItems(&self) -> Result<()> { pass!(self.DeleteAllItems()) }
    fn SetUINT32(&self, k: *const GUID, v: u32) -> Result<()> { pass!(self.SetUINT32(k, v)) }
    fn SetUINT64(&self, k: *const GUID, v: u64) -> Result<()> { pass!(self.SetUINT64(k, v)) }
    fn SetDouble(&self, k: *const GUID, v: f64) -> Result<()> { pass!(self.SetDouble(k, v)) }
    fn SetGUID(&self, k: *const GUID, v: *const GUID) -> Result<()> { pass!(self.SetGUID(k, v)) }
    fn SetString(&self, k: *const GUID, v: &PCWSTR) -> Result<()> { pass!(self.SetString(k, *v)) }
    fn SetBlob(&self, k: *const GUID, p: *const u8, n: u32) -> Result<()> { pass!(self.SetBlob(k, p, n)) }
    fn SetUnknown(&self, k: *const GUID, v: Ref<IUnknown>) -> Result<()> { unsafe { self.inner.SetUnknown(k, v.as_ref()) } }
    fn LockStore(&self) -> Result<()> { pass!(self.LockStore()) }
    fn UnlockStore(&self) -> Result<()> { pass!(self.UnlockStore()) }
    fn GetCount(&self) -> Result<u32> { read!(self.GetCount() -> u32) }
    fn GetItemByIndex(&self, i: u32, k: *mut GUID, v: *mut PROPVARIANT) -> Result<()> { pass!(self.GetItemByIndex(i, k, v as _)) }
    fn CopyAllItems(&self, d: Ref<IMFAttributes>) -> Result<()> { unsafe { self.inner.CopyAllItems(d.as_ref()) } }
}

#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, p: *mut *mut c_void) -> Result<()> {
        unsafe {
            if p.is_null() { return Err(E_POINTER.into()); }
            *p = std::ptr::null_mut();
            if outer.is_some() { return Err(CLASS_E_NOAGGREGATION.into()); }
            let mut a = None;
            MFCreateAttributes(&mut a, 4)?;
            let a: IMFActivate = Activate { inner: a.ok_or(E_FAIL)?, made: Mutex::new(None) }.into();
            a.query(iid, p).ok()
        }
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> { if lock.as_bool() { OBJECTS.fetch_add(1, SeqCst); } else { OBJECTS.fetch_sub(1, SeqCst); } Ok(()) }
}

/// # Safety
/// Called by COM.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(class: *const GUID, iid: *const GUID, p: *mut *mut c_void) -> HRESULT {
    if class.is_null() || iid.is_null() || p.is_null() { return E_POINTER; }
    *p = std::ptr::null_mut();
    if *class != CLSID_CAMERA { return CLASS_E_CLASSNOTAVAILABLE; }
    let f: IClassFactory = Factory.into();
    f.query(iid, p)
}
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT { if OBJECTS.load(SeqCst) == 0 { S_OK } else { S_FALSE } }
