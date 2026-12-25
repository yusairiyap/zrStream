//! What all programs play, taken before it gets to a speaker.
//!
//! Listening at the speaker itself brings along what is done for that speaker: THX, Dolby and the
//! tuning of a laptop's small ones. On another device that sounds wrong. Here Windows mixes what the
//! programs give it, without us, so that the sound of the other device does not go back to it.

use anyhow::{Context, Result, anyhow, ensure};
use std::mem::{ManuallyDrop, size_of};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
};
use windows::Win32::System::Com::{BLOB, CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{IUnknown, Interface, Owned, Ref, implement};
use zrstream_core::host::{Listen, MakeListen};

pub struct Apps {
    stop: Arc<AtomicBool>,
    pub lost: Arc<AtomicBool>,
    /// How often Windows had sound for us that we did not fetch in time.
    pub holes: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Apps {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// How many samples a second the speaker plays that programs play on by default.
///
/// Sound has to be asked for just like that. Windows gives it at any other rate too, but then its way
/// of changing it adds a crackle: soft, but there all the time, and quiet music does not hide it.
/// Ours does not, see resample.rs.
pub fn rate() -> u32 {
    let ask = || -> windows::core::Result<Option<u32>> {
        // SAFETY: COM calls. The property is kept until the end, and only read when it is a whole
        // WAVEFORMATEX.
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let d = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let v = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_AudioEngine_DeviceFormat)?;
            let v = &v.Anonymous.Anonymous;
            let b = &v.Anonymous.blob;
            let whole = v.vt == VT_BLOB && b.cbSize as usize >= size_of::<WAVEFORMATEX>();
            Ok(whole.then(|| b.pBlobData.cast::<WAVEFORMATEX>().read_unaligned().nSamplesPerSec))
        }
    };
    crate::win::com();
    ask().ok().flatten().filter(|r| (8_000..=384_000).contains(r)).unwrap_or(48_000)
}

/// Needs Windows 11, or a late Windows 10. Before that it says no.
pub fn listen(rate: u32, make: MakeListen) -> Result<Apps> {
    let (stop, lost) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let holes = Arc::new(AtomicU64::new(0));
    let (tell, told) = mpsc::channel();
    let (give, given) = mpsc::channel();
    let thread = {
        let (stop, lost, missed) = (stop.clone(), lost.clone(), holes.clone());
        std::thread::Builder::new().name("programs".into()).spawn(move || {
            let open = match Open::new(rate) {
                Ok(o) => {
                    let _ = tell.send(Ok(()));
                    o
                }
                Err(e) => return drop(tell.send(Err(e))),
            };
            let Ok(to) = given.recv() else { return };
            zrstream_core::rt::urgent();
            if open.run(to, &stop, &missed).is_err() {
                lost.store(true, Relaxed);
            }
        })?
    };
    let apps = Apps { stop, lost, holes, thread: Some(thread) };
    // Only asked for once it is sure to work: there is one of it, and the other way needs it too.
    told.recv_timeout(Duration::from_secs(4)).context("Windows does not answer")??;
    let _ = give.send(make(rate));
    Ok(apps)
}

/// Told by Windows when it is ready.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

struct Open {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    event: Owned<windows::Win32::Foundation::HANDLE>,
}

impl Open {
    fn new(rate: u32) -> Result<Self> {
        crate::win::com();
        let mut p = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: std::process::id(),
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let blob = BLOB { cbSize: size_of_val(&p) as u32, pBlobData: (&raw mut p).cast() };
        // Never dropped: that would free `p`, which is on the stack.
        let v = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    Anonymous: PROPVARIANT_0_0_0 { blob },
                    ..Default::default()
                }),
            },
        });
        let (tell, told) = mpsc::channel();
        let ready: IActivateAudioInterfaceCompletionHandler = Ready(tell).into();
        // SAFETY: `p` and `v` outlive the call, which copies them.
        let doing = unsafe {
            ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(&*v),
                &ready,
            )?
        };
        told.recv_timeout(Duration::from_secs(3)).map_err(|_| anyhow!("Windows does not answer"))?;
        let (mut how, mut what) = (Default::default(), None::<IUnknown>);
        let format = WAVEFORMATEX {
            wFormatTag: 3, // Float.
            nChannels: 2,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        const _: () = assert!(size_of::<[f32; 2]>() == 8);
        // SAFETY: COM calls on objects that live as long as this function, and valid places to write.
        unsafe {
            doing.GetActivateResult(&mut how, &mut what)?;
            how.ok()?;
            let client: IAudioClient = what.context("nothing came")?.cast()?;
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            // In units of 100 ns: room for 200 ms, in case the computer is busy. It does not wait
            // for that to be full.
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
            let event = Owned::new(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(*event)?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok(Self { client, capture, event })
        }
    }

    fn run(&self, mut to: Listen, stop: &AtomicBool, holes: &AtomicU64) -> Result<()> {
        let silence = [0f32; 960];
        // The first one always counts as one after a hole.
        let mut first = true;
        while !stop.load(Relaxed) {
            // SAFETY: the event lives as long as `self`.
            unsafe { WaitForSingleObject(*self.event, 100) };
            loop {
                let (mut at, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                // SAFETY: what it gives is read before it is given back.
                unsafe {
                    if self.capture.GetNextPacketSize()? == 0 {
                        break;
                    }
                    self.capture.GetBuffer(&mut at, &mut frames, &mut flags, None, None)?;
                    if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 && !first {
                        holes.fetch_add(1, Relaxed);
                    }
                    first = false;
                    ensure!(!at.is_null() || frames == 0, "no sound in it");
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                        let mut left = frames as usize * 2;
                        while left > 0 {
                            let n = left.min(silence.len());
                            to(&silence[..n]);
                            left -= n;
                        }
                    } else if frames > 0 {
                        to(std::slice::from_raw_parts(at.cast::<f32>(), frames as usize * 2));
                    }
                    self.capture.ReleaseBuffer(frames)?;
                }
            }
        }
        Ok(())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: a plain call.
        let _ = unsafe { self.client.Stop() };
    }
}
