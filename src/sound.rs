//! Recording sound: from the game, the whole PC and the microphone, aligned by the video's clock.

use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{Interface, Ref, Result, implement};

pub const RATE: i64 = 48_000;
/// Difference (50 ms) up to which a packet is considered a continuation of the previous one.
const SLACK: i64 = RATE / 20;

/// Converts 100 ns into samples.
pub fn samples(t: i64) -> i64 {
    t * RATE / 10_000_000
}

/// Adds the sources on a single timeline. What nobody filled in is silence.
#[derive(Default)]
pub struct Mixer {
    base: i64,
    buf: VecDeque<[f32; 2]>,
}

impl Mixer {
    fn add(&mut self, at: i64, data: &[[f32; 2]], gain: f32) {
        for (i, s) in data.iter().enumerate() {
            let k = at + i as i64 - self.base;
            if k < 0 {
                continue;
            }
            let k = k as usize;
            if k >= self.buf.len() {
                self.buf.resize(k + 1, [0.0; 2]);
            }
            self.buf[k][0] += s[0] * gain;
            self.buf[k][1] += s[1] * gain;
        }
    }

    /// Takes everything up to `end`. Returns the start position and the sound in 16 bits.
    pub fn take(&mut self, end: i64) -> Option<(i64, Vec<i16>)> {
        let n = end - self.base;
        if n <= 0 {
            return None;
        }
        let at = std::mem::replace(&mut self.base, end);
        let mut out = Vec::with_capacity(n as usize * 2);
        for _ in 0..n {
            let s = self.buf.pop_front().unwrap_or_default();
            out.extend(s.map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16));
        }
        Some((at, out))
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Client that only hears what this process plays.
fn process_client(pid: u32) -> Result<IAudioClient> {
    let mut args = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // The blob points to the stack: the PROPVARIANT must not try to free it.
    let mut var = ManuallyDrop::new(PROPVARIANT::default());
    unsafe {
        let v = &mut *var.Anonymous.Anonymous;
        v.vt = VT_BLOB;
        v.Anonymous.blob = BLOB { cbSize: size_of_val(&args) as u32, pBlobData: (&raw mut args).cast() };
        let (tx, rx) = channel();
        let done: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*var), &done)?;
        let _ = rx.recv_timeout(Duration::from_secs(3));
        let (mut hr, mut out) = (Default::default(), None);
        op.GetActivateResult(&mut hr, &mut out)?;
        hr.ok()?;
        out.ok_or_else(windows::core::Error::empty)?.cast()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum From {
    Process(u32),
    Speakers,
    Mic,
}

pub struct Source {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    gain: f32,
    next: Option<i64>,
}

impl Source {
    pub fn open(from: From, gain: f32) -> Result<Self> {
        unsafe {
            let default = |flow| -> Result<IAudioClient> {
                let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                all.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None)
            };
            let (client, flags) = match from {
                From::Process(pid) => (process_client(pid)?, AUDCLNT_STREAMFLAGS_LOOPBACK),
                From::Speakers => (default(eRender)?, AUDCLNT_STREAMFLAGS_LOOPBACK),
                From::Mic => (default(eCapture)?, 0),
            };
            let align = 8;
            let fmt = WAVEFORMATEX {
                wFormatTag: 3, // floating point
                nChannels: 2,
                nSamplesPerSec: RATE as u32,
                nAvgBytesPerSec: RATE as u32 * align,
                nBlockAlign: align as u16,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let convert = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags | convert, 10_000_000, 0, &fmt, None)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, gain, next: None })
        }
    }

    /// Passes what arrived to the mixer. `origin` is the time of the video's first frame.
    pub fn pump(&mut self, origin: Option<i64>, mix: &mut Mixer) -> Result<()> {
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags, mut when) = (std::ptr::null_mut(), 0, 0, 0u64);
                self.capture.GetBuffer(&mut p, &mut n, &mut flags, None, Some(&mut when))?;
                if let Some(o) = origin
                    && !p.is_null()
                {
                    let clock = if when == 0 { crate::capture::now() } else { when as i64 };
                    let real = samples(clock - o);
                    let at = self.next.filter(|x| (x - real).abs() <= SLACK).unwrap_or(real);
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                        let data = std::slice::from_raw_parts(p.cast::<[f32; 2]>(), n as usize);
                        mix.add(at, data, self.gain);
                    }
                    self.next = Some(at + n as i64);
                }
                self.capture.ReleaseBuffer(n)?;
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_fills_gaps_sums_and_clips() {
        let mut m = Mixer::default();
        m.add(-1, &[[1.0, 1.0], [0.5, 0.0]], 1.0); // the first sample is from before the video
        m.add(0, &[[0.75, 0.0]], 1.0);
        m.add(3, &[[0.5, -0.5]], 0.5);
        assert_eq!(m.take(2), Some((0, vec![32767, 0, 0, 0])));
        assert_eq!(m.take(5), Some((2, vec![0, 0, 8191, -8191, 0, 0])));
        assert_eq!(m.take(5), None);
        // Too late: that part was already written.
        m.add(4, &[[1.0, 1.0], [0.25, 0.25]], 1.0);
        assert_eq!(m.take(6), Some((5, vec![8191, 8191])));
        assert_eq!(samples(10_000_000), RATE);
    }
}
