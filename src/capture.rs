//! Records the game window to an MP4 with what Windows already has: Windows Graphics Capture for
//! the images and Media Foundation for encoding. Frames stay in the graphics card's memory from
//! start to finish, so the processor does almost nothing.

use crate::sound::{self, From, Mixer, Source};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::*;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, LPARAM, POINT, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{ClientToScreen, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, SetEvent, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, WaitForSingleObject,
};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, HSTRING, IInspectable, Interface};

/// One second, in Media Foundation units (100 ns).
const SEC: i64 = 10_000_000;

pub struct Params {
    pub pid: u32,
    pub path: PathBuf,
    /// Gets everything ready, but only records after `go`.
    pub wait: bool,
    /// Records the whole screen the game is on instead of its window.
    pub screen: bool,
    /// Percentage of the original size.
    pub scale: u32,
    pub fps: u32,
    /// Bits per pixel of each frame.
    pub bpp: f64,
    pub hevc: bool,
    pub cursor: bool,
    pub sound: Option<From>,
    /// Microphone volume (1.0 = normal), if it is part of the recording.
    pub mic: Option<f32>,
}

pub fn bitrate(w: u32, h: u32, fps: u32, bpp: f64, hevc: bool) -> u32 {
    // HEVC reaches the same quality with about two thirds of the size.
    let k = if hevc { 0.65 } else { 1.0 };
    (w as f64 * h as f64 * fps as f64 * bpp * k) as u32
}

#[derive(Debug, Clone)]
pub struct Done {
    /// 0 if it stopped before `go`; in that case no file is left behind.
    pub secs: f64,
    /// Frames the graphics card could not encode in time.
    pub dropped: u32,
    /// Why some sound source was left out.
    pub mute: Option<String>,
}

pub struct Capture {
    stop: Arc<AtomicBool>,
    go: Arc<AtomicBool>,
    done: Receiver<Result<Done, String>>,
}

/// Recordings not finished yet, including stopped ones that are still closing the file.
pub static OPEN: AtomicUsize = AtomicUsize::new(0);

impl Capture {
    pub fn start(p: Params) -> Self {
        let (tx, done) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let go = Arc::new(AtomicBool::new(!p.wait));
        let (s, g) = (stop.clone(), go.clone());
        OPEN.fetch_add(1, Relaxed);
        std::thread::spawn(move || {
            let r = unsafe { session(&p, &s, &g) };
            if !matches!(&r, Ok(d) if d.secs > 0.0) {
                // Unless it is closed properly, no program can open the file.
                let _ = std::fs::remove_file(&p.path);
            }
            let _ = tx.send(r);
            OPEN.fetch_sub(1, Relaxed);
        });
        Self { stop, go, done }
    }

    pub fn go(&self) {
        self.go.store(true, Relaxed);
    }

    /// Stops recording now. The file is closed in the background.
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }

    /// The result, once the file is ready.
    pub fn finished(&self) -> Option<Result<Done, String>> {
        match self.done.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(e) => Some(Err(e.to_string())),
        }
    }
}

/// Clock shared by video and sound, in 100 ns.
pub fn now() -> i64 {
    let (mut t, mut f) = (0, 1);
    unsafe {
        let _ = QueryPerformanceCounter(&mut t);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    (t as i128 * SEC as i128 / f as i128) as i64
}

trait At<T> {
    fn at(self, what: &str) -> Result<T, String>;
}
impl<T> At<T> for windows::core::Result<T> {
    fn at(self, what: &str) -> Result<T, String> {
        self.map_err(|e| format!("{what}: {} (0x{:08X})", e.message().trim(), e.code().0))
    }
}

/// The largest visible window of the process, not counting the console.
pub fn window_of(pid: u32) -> Option<HWND> {
    struct Find {
        pid: u32,
        best: Option<(i64, HWND)>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let f = &mut *(l.0 as *mut Find);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == f.pid && IsWindowVisible(h).as_bool() {
                let mut name = [0u16; 64];
                let n = GetClassNameW(h, &mut name) as usize;
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let area = r.right as i64 * r.bottom as i64;
                let console = String::from_utf16_lossy(&name[..n]) == "ConsoleWindowClass";
                if !console && area > f.best.map_or(0, |b| b.0) {
                    f.best = Some((area, h));
                }
            }
        }
        true.into()
    }
    let mut f = Find { pid, best: None };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut f as isize)) };
    f.best.map(|b| b.1)
}

/// Game area inside the captured image, which includes the title bar and the border.
unsafe fn client_area(h: HWND) -> Option<RECT> {
    unsafe {
        let (mut c, mut frame, mut o) = (RECT::default(), RECT::default(), POINT::default());
        GetClientRect(h, &mut c).ok()?;
        ClientToScreen(h, &mut o).ok().ok()?;
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size_of::<RECT>() as u32).ok()?;
        let (x, y) = ((o.x - frame.left).max(0), (o.y - frame.top).max(0));
        (c.right > 0 && c.bottom > 0).then_some(RECT { left: x, top: y, right: x + c.right, bottom: y + c.bottom })
    }
}

struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Undoes this thread's COM and Media Foundation initialization, whichever way it ends.
struct Runtime;
impl Runtime {
    fn new() -> Result<Self, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).at("Media Foundation")?;
        }
        Ok(Self)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

/// Copy of the last frame, already cropped, and the color and size converter set up for it.
struct Still {
    tex: ID3D11Texture2D,
    view: ID3D11VideoProcessorInputView,
    list: ID3D11VideoProcessorEnumerator,
    vp: ID3D11VideoProcessor,
    size: (u32, u32),
}

struct Gpu {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    video: ID3D11VideoDevice,
    vctx: ID3D11VideoContext1,
    out: (u32, u32),
    fps: u32,
    still: Option<Still>,
}

impl Gpu {
    unsafe fn new(fps: u32) -> Result<Self, String> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))
                .at("Direct3D 11")?;
            let (dev, ctx) = (dev.ok_or("Direct3D 11")?, ctx.ok_or("Direct3D 11")?);
            // The encoder uses the same device from other threads.
            let _ = ctx.cast::<ID3D11Multithread>().at("ID3D11Multithread")?.SetMultithreadProtected(true);
            let video = dev.cast().at("ID3D11VideoDevice")?;
            let vctx = ctx.cast().at("ID3D11VideoContext1")?;
            Ok(Self { dev, ctx, video, vctx, out: (0, 0), fps, still: None })
        }
    }

    unsafe fn still(&self, w: u32, h: u32) -> windows::core::Result<Still> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let mut tex = None;
            self.dev.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex: ID3D11Texture2D = tex.ok_or_else(windows::core::Error::empty)?;
            let rate = DXGI_RATIONAL { Numerator: self.fps, Denominator: 1 };
            let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: w,
                InputHeight: h,
                OutputFrameRate: rate,
                OutputWidth: self.out.0,
                OutputHeight: self.out.1,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_QUALITY,
            };
            let list = self.video.CreateVideoProcessorEnumerator(&content)?;
            let vp = self.video.CreateVideoProcessor(&list, 0)?;
            // Without this the driver "improves" the image on its own.
            self.vctx.VideoProcessorSetStreamAutoProcessingMode(&vp, 0, false);
            self.vctx.VideoProcessorSetStreamFrameFormat(&vp, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            self.vctx.VideoProcessorSetStreamColorSpace1(&vp, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            self.vctx.VideoProcessorSetOutputColorSpace1(&vp, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            let desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
            let mut view = None;
            self.video.CreateVideoProcessorInputView(&tex, &list, &desc, Some(&mut view))?;
            let view = view.ok_or_else(windows::core::Error::empty)?;
            Ok(Still { tex, view, list, vp, size: (w, h) })
        }
    }

    /// Keeps the part of the captured frame that matters.
    unsafe fn keep(&mut self, frame: &ID3D11Texture2D, crop: Option<RECT>) -> windows::core::Result<()> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            frame.GetDesc(&mut d);
            let c = crop.unwrap_or(RECT { left: 0, top: 0, right: d.Width as i32, bottom: d.Height as i32 });
            let (x, y) = ((c.left as u32).min(d.Width - 1), (c.top as u32).min(d.Height - 1));
            let (w, h) = ((c.right as u32).min(d.Width) - x, (c.bottom as u32).min(d.Height) - y);
            if self.still.as_ref().is_none_or(|s| s.size != (w, h)) {
                self.still = Some(self.still(w, h)?);
            }
            let s = self.still.as_ref().unwrap();
            let b = D3D11_BOX { left: x, top: y, front: 0, right: x + w, bottom: y + h, back: 1 };
            self.ctx.CopySubresourceRegion(&s.tex, 0, 0, 0, 0, frame, 0, Some(&b));
        }
        Ok(())
    }

    /// Converts the last frame to the encoder's format, at the final size.
    unsafe fn draw(&self, sample: &IMFSample) -> windows::core::Result<()> {
        unsafe {
            let Some(s) = &self.still else { return Ok(()) };
            let buf = sample.GetBufferByIndex(0)?;
            buf.SetCurrentLength(buf.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
            let dxgi: IMFDXGIBuffer = buf.cast()?;
            let mut p = std::ptr::null_mut();
            dxgi.GetResource(&ID3D11Texture2D::IID, &mut p)?;
            let tex = ID3D11Texture2D::from_raw(p);
            let slice = dxgi.GetSubresourceIndex()?;
            let desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2DArray: D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 },
                },
            };
            let mut view = None;
            self.video.CreateVideoProcessorOutputView(&tex, &s.list, &desc, Some(&mut view))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: std::mem::ManuallyDrop::new(Some(s.view.clone())),
                ..Default::default()
            };
            let r = self.vctx.VideoProcessorBlt(&s.vp, view.as_ref(), 0, std::slice::from_ref(&stream));
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            r
        }
    }
}

fn pair(a: u32, b: u32) -> u64 {
    (a as u64) << 32 | b as u64
}

struct Writer {
    sink: IMFSinkWriter,
    frames: IMFVideoSampleAllocatorEx,
    video: u32,
    audio: Option<u32>,
    _manager: IMFDXGIDeviceManager,
}

impl Writer {
    unsafe fn open(p: &Params, gpu: &Gpu, sound: bool, hardware: bool) -> windows::core::Result<Self> {
        unsafe {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager: IMFDXGIDeviceManager = manager.ok_or_else(windows::core::Error::empty)?;
            manager.ResetDevice(&gpu.dev, token)?;

            let attrs = |n| -> windows::core::Result<IMFAttributes> {
                let mut a = None;
                MFCreateAttributes(&mut a, n)?;
                a.ok_or_else(windows::core::Error::empty)
            };
            let a = attrs(4)?;
            a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware as u32)?;
            // Without this the writer blocks this thread when it gets too far ahead, and frames are lost.
            a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
            let sink = MFCreateSinkWriterFromURL(&HSTRING::from(p.path.as_path()), None, &a)?;

            let (w, h) = gpu.out;
            let kind = |sub: &GUID| -> windows::core::Result<IMFMediaType> {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
                t.SetUINT64(&MF_MT_FRAME_RATE, pair(p.fps, 1))?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(t)
            };
            let bits = bitrate(w, h, p.fps, p.bpp, p.hevc);
            let out = kind(if p.hevc { &MFVideoFormat_HEVC } else { &MFVideoFormat_H264 })?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, bits)?;
            if !p.hevc {
                out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            }
            let video = sink.AddStream(&out)?;
            let input = kind(&MFVideoFormat_NV12)?;
            let enc = attrs(4)?;
            enc.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32)?;
            enc.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, bits)?;
            enc.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, bits / 2 * 3)?;
            enc.SetUINT32(&CODECAPI_AVEncMPVGOPSize, p.fps * 2)?;
            // Not every encoder accepts these fine adjustments.
            sink.SetInputMediaType(video, &input, &enc).or_else(|_| sink.SetInputMediaType(video, &input, None))?;

            let mut audio = None;
            if sound {
                let kind = |sub: &GUID, bytes: u32| -> windows::core::Result<IMFMediaType> {
                    let t = MFCreateMediaType()?;
                    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
                    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, sound::RATE as u32)?;
                    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
                    Ok(t)
                };
                let i = sink.AddStream(&kind(&MFAudioFormat_AAC, 24_000)?)?;
                let pcm = kind(&MFAudioFormat_PCM, sound::RATE as u32 * 4)?;
                pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                sink.SetInputMediaType(i, &pcm, None)?;
                audio = Some(i);
            }

            let mut raw = std::ptr::null_mut();
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)?;
            let frames = IMFVideoSampleAllocatorEx::from_raw(raw);
            frames.SetDirectXManager(&manager)?;
            let a = attrs(2)?;
            a.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32)?;
            a.SetUINT32(&MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT.0 as u32)?;
            frames.InitializeSampleAllocatorEx(4, 24, &a, &input)?;

            sink.BeginWriting()?;
            Ok(Self { sink, frames, video, audio, _manager: manager })
        }
    }

    /// Writes the last frame at position `i`. Returns `false` if the graphics card could not keep up.
    unsafe fn frame(&self, gpu: &Gpu, i: i64, fps: u32) -> windows::core::Result<bool> {
        unsafe {
            let sample = match self.frames.AllocateSample() {
                Ok(s) => s,
                Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(false),
                Err(e) => return Err(e),
            };
            gpu.draw(&sample)?;
            let at = |i: i64| i * SEC / fps as i64;
            sample.SetSampleTime(at(i))?;
            sample.SetSampleDuration(at(i + 1) - at(i))?;
            self.sink.WriteSample(self.video, &sample)?;
        }
        Ok(true)
    }

    unsafe fn sound(&self, mix: &mut Mixer, until: i64) -> windows::core::Result<()> {
        let Some(stream) = self.audio else { return Ok(()) };
        let Some((at, pcm)) = mix.take(until) else { return Ok(()) };
        unsafe {
            let bytes = pcm.len() as u32 * 2;
            let buf = MFCreateMemoryBuffer(bytes)?;
            let mut p = std::ptr::null_mut();
            buf.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(pcm.as_ptr().cast::<u8>(), p, bytes as usize);
            buf.Unlock()?;
            buf.SetCurrentLength(bytes)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&buf)?;
            s.SetSampleTime(at * SEC / sound::RATE)?;
            s.SetSampleDuration(pcm.len() as i64 / 2 * SEC / sound::RATE)?;
            self.sink.WriteSample(stream, &s)
        }
    }
}

unsafe fn session(p: &Params, stop: &AtomicBool, go: &AtomicBool) -> Result<Done, String> {
    let _rt = Runtime::new()?;
    let dropped = AtomicU32::new(0);
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        let hwnd = window_of(p.pid).ok_or_else(|| crate::i18n::t("A janela do jogo não foi encontrada.", "The game window was not found.", "ゲームウィンドウが見つかりません。").to_owned())?;
        let mut gpu = Gpu::new(p.fps)?;

        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().at("Windows Graphics Capture")?;
        let item: GraphicsCaptureItem = if p.screen {
            interop.CreateForMonitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))
        } else {
            interop.CreateForWindow(hwnd)
        }
        .at("Windows Graphics Capture")?;
        let mut full = item.Size().at("Windows Graphics Capture")?;
        let mut crop = if p.screen { None } else { client_area(hwnd) };
        let (w, h) = crop.map_or((full.Width, full.Height), |c| (c.right - c.left, c.bottom - c.top));
        // The encoder only accepts even dimensions.
        let even = |v: i32| ((v.max(1) as u32 * p.scale / 100) & !1).max(128);
        gpu.out = (even(w), even(h));

        let mut sources: Vec<Source> = vec![];
        let mut mute = None;
        for (from, gain) in p.sound.map(|s| (s, 1.0)).into_iter().chain(p.mic.map(|g| (From::Mic, g))) {
            match Source::open(from, gain) {
                Ok(s) => sources.push(s),
                // A video without sound is still worth more than no video.
                Err(e) => mute = Some(e.message()),
            }
        }
        let sound = p.sound.is_some() || p.mic.is_some();
        let out = Writer::open(p, &gpu, sound, true)
            .or_else(|_| {
                let _ = std::fs::remove_file(&p.path);
                Writer::open(p, &gpu, sound, false)
            })
            .at(crate::i18n::t("Não consegui iniciar o vídeo", "Could not start the video", "動画を開始できません"))?;

        let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&gpu.dev.cast::<IDXGIDevice>().at("DXGI")?)
            .and_then(|d: IInspectable| d.cast())
            .at("Direct3D 11")?;
        let format = DirectXPixelFormat::B8G8R8A8UIntNormalized;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, format, 3, full).at("Windows Graphics Capture")?;
        let signal = Arc::new(Event(CreateEventW(None, false, false, None).at("CreateEvent")?));
        let ring = signal.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = SetEvent(ring.0);
            Ok(())
        }))
        .at("Windows Graphics Capture")?;
        let session = pool.CreateCaptureSession(&item).at("Windows Graphics Capture")?;
        let _ = session.SetIsCursorCaptureEnabled(p.cursor);
        // The yellow Windows border would show around the game; old versions do not allow removing it.
        let _ = GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless).and_then(|a| a.join());
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan { Duration: SEC / 250 });
        session.StartCapture().at("Windows Graphics Capture")?;

        let fps = p.fps as i64;
        let mut mix = Mixer::default();
        let mut origin: Option<i64> = None;
        let mut next = 0i64;
        // Writes the stored frame up to position `end`. Repeating it keeps the video rate constant.
        let fill = |gpu: &Gpu, next: &mut i64, end: i64| -> Result<(), String> {
            while *next < end {
                if !out.frame(gpu, *next, p.fps).at("Vídeo")? {
                    dropped.fetch_add(1, Relaxed);
                }
                *next += 1;
            }
            Ok(())
        };
        let mut began = now();
        let result = (|| -> Result<(), String> {
            while !stop.load(Relaxed) {
                let woke = WaitForSingleObject(signal.0, 20) == WAIT_OBJECT_0;
                let mut frame = None;
                while woke && let Ok(f) = pool.TryGetNextFrame() {
                    frame = Some(f);
                }
                if !go.load(Relaxed) {
                    // Only keeps the queues empty, so that the first recorded frame is the current one.
                    sources.retain_mut(|s| s.pump(None, &mut mix).is_ok());
                    began = now();
                    if !IsWindow(Some(hwnd)).as_bool() {
                        break;
                    }
                    continue;
                }
                if let Some(f) = frame {
                    let when = f.SystemRelativeTime().at("Quadro")?.Duration;
                    let o = *origin.get_or_insert(when);
                    let i = ((when - o) * fps + SEC / 2) / SEC;
                    fill(&gpu, &mut next, i)?;
                    let size = f.ContentSize().at("Quadro")?;
                    if size != full {
                        full = size;
                        crop = if p.screen { None } else { client_area(hwnd) };
                        if size.Width > 0 && size.Height > 0 {
                            pool.Recreate(&device, format, 3, size).at("Quadro")?;
                        }
                    } else if i >= next {
                        let tex: ID3D11Texture2D =
                            f.Surface().and_then(|s| s.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()).at("Quadro")?;
                        gpu.keep(&tex, crop).at("Quadro")?;
                        fill(&gpu, &mut next, i + 1)?;
                    }
                    let _ = f.Close();
                } else if let Some(o) = origin {
                    // Still screen: Windows does not send repeated frames.
                    fill(&gpu, &mut next, (now() - o) * fps / SEC - fps / 10)?;
                    if !IsWindow(Some(hwnd)).as_bool() {
                        break;
                    }
                } else if now() - began > 10 * SEC {
                    return Err(crate::i18n::t("O jogo não enviou nenhuma imagem.", "The game sent no image.", "ゲームの映像を取得できません。").into());
                }
                sources.retain_mut(|s| s.pump(origin, &mut mix).is_ok());
                if let Some(o) = origin {
                    // Waits a little to gather all sources, and writes in blocks of 0.1 s.
                    let end = sound::samples(now() - o - SEC / 4) / 4800 * 4800;
                    out.sound(&mut mix, end).at("Áudio")?;
                }
            }
            Ok(())
        })();
        let _ = session.Close();
        let _ = pool.Close();
        result?;
        if next == 0 && !go.load(Relaxed) {
            return Ok(Done { secs: 0.0, dropped: 0, mute: None });
        }
        if next == 0 {
            return Err(crate::i18n::t("A gravação parou antes da primeira imagem.", "The recording stopped before the first image.", "映像が届く前に録画が停止しました。").into());
        }
        let length = next * SEC / fps;
        sources.retain_mut(|s| s.pump(origin, &mut mix).is_ok());
        out.sound(&mut mix, sound::samples(length)).at("Áudio")?;
        out.sink.Finalize().at(crate::i18n::t("Não consegui fechar o vídeo", "Could not finish the video", "動画を保存できません"))?;
        let _ = out.frames.UninitializeSampleAllocator();
        Ok(Done { secs: length as f64 / SEC as f64, dropped: dropped.load(Relaxed), mute })
    }
}

/// Free space on this folder's disk, in bytes.
pub fn free_space(dir: &Path) -> Option<u64> {
    let mut n = 0;
    unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut n), None, None) }.ok()?;
    Some(n)
}
