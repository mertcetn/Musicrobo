use crate::dsp::{SpectrumAnalyzer, SpectrumSnapshot};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IMMDeviceEnumerator, MMDeviceEnumerator, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::core::{HRESULT, Interface, Ref, Result as WinResult};

/// Selects whether to capture a single process tree or the default system render output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureSource {
    ProcessTree(u32),
    SystemDefaultRender,
}

/// Background audio capture + FFT worker handle.
pub struct AudioCaptureHandle {
    snapshot: Arc<Mutex<SpectrumSnapshot>>,
    stop_flag: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
    startup_error: Option<String>,
}

impl AudioCaptureHandle {
    pub fn start(source: CaptureSource) -> Result<Self, String> {
        let snapshot = Arc::new(Mutex::new(SpectrumSnapshot::default()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

        let snap_clone = Arc::clone(&snapshot);
        let stop_clone = Arc::clone(&stop_flag);

        let join_handle = thread::Builder::new()
            .name("musicrobo-audio".to_string())
            .spawn(move || {
                capture_thread(source, snap_clone, stop_clone, ready_tx);
            })
            .map_err(|e| format!("Failed to spawn audio thread: {e}"))?;

        let init_res = ready_rx
            .recv_timeout(Duration::from_secs(6))
            .map_err(|_| "Timed out waiting for audio capture initialization".to_string())?;
        if let Err(err) = init_res {
            let _ = join_handle.join();
            return Err(err);
        }

        Ok(Self {
            snapshot,
            stop_flag,
            join_handle: Some(join_handle),
            startup_error: None,
        })
    }

    pub fn snapshot(&self) -> SpectrumSnapshot {
        self.snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn startup_error(&self) -> Option<&str> {
        self.startup_error.as_deref()
    }
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Default)]
struct ActivationSignal {
    done: Mutex<bool>,
    cv: Condvar,
}

#[windows::core::implement(IActivateAudioInterfaceCompletionHandler)]
struct CompletionHandler(Arc<ActivationSignal>);

#[allow(non_snake_case)]
impl IActivateAudioInterfaceCompletionHandler_Impl for CompletionHandler_Impl {
    fn ActivateCompleted(
        &self,
        _operation: Ref<'_, IActivateAudioInterfaceAsyncOperation>,
    ) -> WinResult<()> {
        if let Ok(mut done) = self.0.done.lock() {
            *done = true;
        }
        self.0.cv.notify_all();
        Ok(())
    }
}

fn capture_thread(
    source: CaptureSource,
    snapshot: Arc<Mutex<SpectrumSnapshot>>,
    stop_flag: Arc<AtomicBool>,
    ready_tx: mpsc::Sender<Result<(), String>>,
) {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() {
            let _ = ready_tx.send(Err(format!("CoInitializeEx failed: {hr:?}")));
            return;
        }
    }

    let result = run_capture_loop(source, snapshot, stop_flag, &ready_tx);
    if let Err(err) = result {
        let _ = ready_tx.send(Err(err));
    }

    unsafe {
        CoUninitialize();
    }
}

fn run_capture_loop(
    source: CaptureSource,
    snapshot: Arc<Mutex<SpectrumSnapshot>>,
    stop_flag: Arc<AtomicBool>,
    ready_tx: &mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    let (audio_client, channels, sample_rate, is_process_loopback) = match source {
        CaptureSource::ProcessTree(pid) => {
            let client = activate_process_loopback_client(pid)?;
            (client, 2u16, 48_000u32, true)
        }
        CaptureSource::SystemDefaultRender => activate_default_render_client()?,
    };

    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: channels,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: sample_rate * channels as u32 * 4,
        nBlockAlign: channels * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };

    let mut flags = AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    if is_process_loopback {
        flags |= AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    }

    // 20 ms buffer duration (in 100-ns units).
    let buffer_duration = 200_000i64;
    let event_handle: HANDLE;
    let capture_client: IAudioCaptureClient;

    unsafe {
        audio_client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                buffer_duration,
                0,
                &format,
                None,
            )
            .map_err(|e| format!("IAudioClient::Initialize failed: {e}"))?;

        event_handle = CreateEventW(None, false, false, None)
            .map_err(|e| format!("CreateEventW failed: {e}"))?;
        audio_client
            .SetEventHandle(event_handle)
            .map_err(|e| format!("IAudioClient::SetEventHandle failed: {e}"))?;

        capture_client = audio_client
            .GetService()
            .map_err(|e| format!("IAudioClient::GetService<IAudioCaptureClient> failed: {e}"))?;

        audio_client
            .Start()
            .map_err(|e| format!("IAudioClient::Start failed: {e}"))?;
    }

    let _ = ready_tx.send(Ok(()));

    let mut analyzer = SpectrumAnalyzer::new(sample_rate);
    let mut mono_buf = Vec::with_capacity(2048);
    let mut total_frames = 0u64;

    while !stop_flag.load(Ordering::Relaxed) {
        let wait_res = unsafe { WaitForSingleObject(event_handle, 50) };
        if wait_res != WAIT_OBJECT_0 {
            // Update snapshot on timeout so silence decay stays smooth even when packets stop.
            let mut snap = analyzer.push_mono(&[]);
            snap.frames_captured = total_frames;
            if let Ok(mut guard) = snapshot.lock() {
                *guard = snap;
            }
            continue;
        }

        loop {
            let packet_frames = unsafe {
                match capture_client.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(_) => break,
                }
            };
            if packet_frames == 0 {
                break;
            }

            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut frames_read = 0u32;
            let mut buf_flags = 0u32;

            let get_res = unsafe {
                capture_client.GetBuffer(
                    &mut data_ptr,
                    &mut frames_read,
                    &mut buf_flags,
                    None,
                    None,
                )
            };
            if get_res.is_err() {
                break;
            }

            mono_buf.clear();
            let ch = channels as usize;
            if (buf_flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0 || data_ptr.is_null() {
                mono_buf.resize(frames_read as usize, 0.0);
            } else {
                let float_count = frames_read as usize * ch;
                let floats =
                    unsafe { std::slice::from_raw_parts(data_ptr as *const f32, float_count) };
                for frame in floats.chunks_exact(ch) {
                    let sum: f32 = frame.iter().copied().sum();
                    mono_buf.push(sum / ch as f32);
                }
            }

            unsafe {
                let _ = capture_client.ReleaseBuffer(frames_read);
            }

            total_frames += frames_read as u64;
            let mut snap = analyzer.push_mono(&mono_buf);
            snap.frames_captured = total_frames;
            if let Ok(mut guard) = snapshot.lock() {
                *guard = snap;
            }
        }
    }

    unsafe {
        let _ = audio_client.Stop();
        let _ = windows::Win32::Foundation::CloseHandle(event_handle);
    }

    Ok(())
}

fn activate_process_loopback_client(target_pid: u32) -> Result<IAudioClient, String> {
    unsafe {
        let process_params = AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
            TargetProcessId: target_pid,
            ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
        };
        let mut activation_params = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: process_params,
            },
        };

        let mut pv = PROPVARIANT::default();
        // Manually pack VT_BLOB pointing at `activation_params` for the sync wait below.
        let raw_pv = &mut pv as *mut PROPVARIANT as *mut RawPropVariantBlob;
        (*raw_pv).vt = VT_BLOB.0;
        (*raw_pv).cb_size = std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32;
        (*raw_pv).blob_data = &mut activation_params as *mut _ as *mut u8;

        let signal = Arc::new(ActivationSignal::default());
        let handler: IActivateAudioInterfaceCompletionHandler =
            CompletionHandler(Arc::clone(&signal)).into();

        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&pv as *const PROPVARIANT),
            &handler,
        )
        .map_err(|e| format!("ActivateAudioInterfaceAsync failed: {e}"))?;

        let guard = signal
            .done
            .lock()
            .map_err(|_| "Activation mutex poisoned".to_string())?;
        let (done_guard, timeout_res) = signal
            .cv
            .wait_timeout_while(guard, Duration::from_secs(5), |done| !*done)
            .map_err(|_| "Activation condvar poisoned".to_string())?;
        if !*done_guard || timeout_res.timed_out() {
            return Err("Process loopback activation timed out".to_string());
        }

        // Prevent `PropVariantClear` from freeing stack-owned `activation_params`.
        std::mem::forget(pv);

        let mut activate_hr = HRESULT(0);
        let mut unknown = None;
        op.GetActivateResult(&mut activate_hr, &mut unknown)
            .map_err(|e| format!("GetActivateResult failed: {e}"))?;
        activate_hr
            .ok()
            .map_err(|e| format!("Process loopback activation HRESULT failed: {e}"))?;

        let unknown = unknown.ok_or_else(|| {
            "ActivateAudioInterfaceAsync returned None for IAudioClient".to_string()
        })?;

        unknown
            .cast::<IAudioClient>()
            .map_err(|e| format!("Cast to IAudioClient failed: {e}"))
    }
}

#[repr(C)]
struct RawPropVariantBlob {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    cb_size: u32,
    #[cfg(target_pointer_width = "64")]
    _pad: u32,
    blob_data: *mut u8,
}

fn activate_default_render_client() -> Result<(IAudioClient, u16, u32, bool), String> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("CoCreateInstance(MMDeviceEnumerator) failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let audio_client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("IMMDevice::Activate(IAudioClient) failed: {e}"))?;
        let mix_ptr = audio_client
            .GetMixFormat()
            .map_err(|e| format!("GetMixFormat failed: {e}"))?;
        let channels = (*mix_ptr).nChannels;
        let sample_rate = (*mix_ptr).nSamplesPerSec;
        CoTaskMemFree(Some(mix_ptr as *const _));
        Ok((audio_client, channels, sample_rate, false))
    }
}
