//! Copias de audio: captura el sonido de un programa (o del micrófono) y lo reproduce en
//! una o varias salidas con ganancia y limitador. Un hilo de captura + un hilo por salida.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use mega_core::drift::DriftReader;
use mega_core::dsp::{FrameChunker, NoiseGate};
use mega_core::fifo::Fifo;
use mega_core::gain::{apply_gain, peak};
use windows::core::{implement, IUnknown, Interface, Result, HRESULT, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, IAudioRenderClient,
    AUDCLNT_SHAREMODE_SHARED, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use super::{devices, ComGuard};

pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
const STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
const STREAMFLAGS_EVENTCALLBACK: u32 = 0x0004_0000;
const STREAMFLAGS_SRC_DEFAULT_QUALITY: u32 = 0x0800_0000;
const STREAMFLAGS_AUTOCONVERTPCM: u32 = 0x8000_0000;
const BUFFER_FLAGS_SILENT: u32 = 0x2;
/// 20 ms en unidades de 100 ns.
const BUFFER_20MS: i64 = 200_000;
/// Retardo objetivo en cada salida (muestras = frames × canales).
const TARGET_SAMPLES: usize = (RATE as usize / 1000) * 30 * CHANNELS;
const MAX_SAMPLES: usize = (RATE as usize / 1000) * 250 * CHANNELS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Audio de un proceso (y sus hijos) mediante "process loopback" (Windows 10 2004+).
    Process(u32),
    /// Micrófono (`None` = el predeterminado) con su procesado.
    Mic(Option<String>, MicFx),
}

/// Procesado opcional del micrófono.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MicFx {
    /// Supresión de ruido con RNNoise (teclado, ventilador, ruido de calle).
    pub denoise: bool,
    /// Puerta de ruido: silencio total cuando no hablas.
    pub gate: bool,
}

/// Aplica el procesado del micrófono. El micro pasa a mono (los micrófonos lo son).
struct MicProcessor {
    denoise: Option<Box<nnnoiseless::DenoiseState<'static>>>,
    gate: Option<NoiseGate>,
    chunker: FrameChunker,
    ready: Vec<f32>,
    frame_out: Vec<f32>,
}

impl MicProcessor {
    fn new(fx: MicFx) -> Option<MicProcessor> {
        if !fx.denoise && !fx.gate {
            return None;
        }
        Some(MicProcessor {
            denoise: fx.denoise.then(nnnoiseless::DenoiseState::new),
            gate: fx.gate.then(|| NoiseGate::new(RATE, 1)),
            chunker: FrameChunker::new(nnnoiseless::DenoiseState::FRAME_SIZE),
            ready: Vec::with_capacity(4800),
            frame_out: vec![0.0; nnnoiseless::DenoiseState::FRAME_SIZE],
        })
    }

    /// Recibe un bloque estéreo intercalado y lo devuelve procesado (puede variar de tamaño
    /// porque el supresor trabaja en bloques de 10 ms).
    fn process(&mut self, block: &mut Vec<f32>) {
        let MicProcessor {
            denoise,
            gate,
            chunker,
            ready,
            frame_out,
        } = self;
        let mono: Vec<f32> = block
            .chunks(CHANNELS)
            .map(|f| f.iter().sum::<f32>() / f.len() as f32)
            .collect();
        match denoise {
            Some(d) => chunker.push(&mono, |frame| {
                // RNNoise espera muestras en la escala de 16 bits.
                for s in frame.iter_mut() {
                    *s *= 32_768.0;
                }
                d.process_frame(frame_out, frame);
                ready.extend(frame_out.iter().map(|s| s / 32_768.0));
            }),
            None => ready.extend_from_slice(&mono),
        }
        if let Some(g) = gate {
            g.process(ready);
        }
        block.clear();
        for s in ready.drain(..) {
            for _ in 0..CHANNELS {
                block.push(s);
            }
        }
    }
}

pub struct Route {
    stop: Arc<AtomicBool>,
    gain: Arc<AtomicU32>,
    /// Nivel de cada salida (ganancia lineal ≤ 1), en el mismo orden que `outputs`.
    levels: Vec<Arc<AtomicU32>>,
    peak: Arc<AtomicU32>,
    failed: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

/// Cadenas de plugins de una ruta: una para toda la fuente y una por cable (en el orden de las salidas).
#[derive(Clone)]
pub struct RouteFx {
    pub source: Arc<mega_fx::Chain>,
    pub cables: Vec<Arc<mega_fx::Chain>>,
}

impl RouteFx {
    pub fn none(outputs: usize) -> RouteFx {
        RouteFx {
            source: mega_fx::Chain::new(),
            cables: (0..outputs).map(|_| mega_fx::Chain::new()).collect(),
        }
    }
}

impl Route {
    pub fn start(source: Source, outputs: Vec<String>, gain: f32, fx: RouteFx) -> Route {
        let stop = Arc::new(AtomicBool::new(false));
        let gain_a = Arc::new(AtomicU32::new(gain.to_bits()));
        let peak_a = Arc::new(AtomicU32::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let levels: Vec<Arc<AtomicU32>> = outputs
            .iter()
            .map(|_| Arc::new(AtomicU32::new(1f32.to_bits())))
            .collect();
        let fifos: Vec<Arc<Mutex<Fifo>>> = outputs
            .iter()
            .map(|_| Arc::new(Mutex::new(Fifo::new(MAX_SAMPLES))))
            .collect();

        let mut threads = Vec::new();
        for (dev, fifo) in outputs.into_iter().zip(fifos.iter().cloned()) {
            let (stop, failed) = (stop.clone(), failed.clone());
            threads.push(std::thread::spawn(move || {
                let _com = ComGuard::init();
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render_loop(&dev, &fifo, &stop)));
                match r {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        crate::log(&format!("salida {dev}: {e}"));
                        failed.store(true, Ordering::Relaxed);
                    }
                    Err(_) => {
                        crate::log(&format!("salida {dev}: fallo interno"));
                        failed.store(true, Ordering::Relaxed);
                    }
                }
            }));
        }
        {
            let (stop, failed, g, p) = (stop.clone(), failed.clone(), gain_a.clone(), peak_a.clone());
            let lv = levels.clone();
            threads.push(std::thread::spawn(move || {
                let _com = ComGuard::init();
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    capture_loop(&source, &fifos, &lv, &fx, &stop, &g, &p)
                }));
                match r {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        crate::log(&format!("captura {source:?}: {e}"));
                        failed.store(true, Ordering::Relaxed);
                    }
                    Err(_) => {
                        crate::log(&format!("captura {source:?}: fallo interno"));
                        failed.store(true, Ordering::Relaxed);
                    }
                }
            }));
        }
        Route {
            stop,
            gain: gain_a,
            levels,
            peak: peak_a,
            failed,
            threads,
        }
    }

    pub fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Pone el nivel de cada salida; las que falten en `levels` se quedan al máximo.
    pub fn set_levels(&self, levels: &[f32]) {
        for (i, a) in self.levels.iter().enumerate() {
            let v = levels.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0);
            a.store(v.to_bits(), Ordering::Relaxed);
        }
    }

    /// Pico del último bloque (ya con ganancia), y lo pone a cero.
    pub fn take_peak(&self) -> f32 {
        f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn float_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
        nChannels: CHANNELS as u16,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 4 * CHANNELS as u32,
        nBlockAlign: (4 * CHANNELS) as u16,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

struct Event(HANDLE);
impl Event {
    fn new() -> Result<Event> {
        Ok(Event(unsafe { CreateEventW(None, false, false, PCWSTR::null())? }))
    }
    fn wait(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

// ---------- captura ----------

fn capture_loop(
    source: &Source,
    fifos: &[Arc<Mutex<Fifo>>],
    levels: &[Arc<AtomicU32>],
    fx: &RouteFx,
    stop: &AtomicBool,
    gain: &AtomicU32,
    peak_out: &AtomicU32,
) -> Result<()> {
    let fmt = float_format();
    let client = match source {
        Source::Process(pid) => {
            let c = activate_process_loopback(*pid)?;
            unsafe {
                c.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    STREAMFLAGS_LOOPBACK | STREAMFLAGS_EVENTCALLBACK | STREAMFLAGS_AUTOCONVERTPCM,
                    BUFFER_20MS,
                    0,
                    &fmt,
                    None,
                )?;
            }
            c
        }
        Source::Mic(id, _) => {
            let en = devices::enumerator()?;
            let dev = match id {
                Some(id) => devices::by_id(&en, id)?,
                None => devices::default_input(&en)?,
            };
            let c: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None)? };
            unsafe {
                c.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    STREAMFLAGS_EVENTCALLBACK | STREAMFLAGS_AUTOCONVERTPCM | STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    BUFFER_20MS,
                    0,
                    &fmt,
                    None,
                )?;
            }
            c
        }
    };
    let event = Event::new()?;
    unsafe { client.SetEventHandle(event.0)? };
    let cap: IAudioCaptureClient = unsafe { client.GetService()? };
    unsafe { client.Start()? };

    let mut block: Vec<f32> = Vec::with_capacity(RATE as usize / 10 * CHANNELS);
    let mut scaled: Vec<f32> = Vec::with_capacity(RATE as usize / 10 * CHANNELS);
    let mut scratch = mega_fx::Scratch::default();
    let mut mic_fx = match source {
        Source::Mic(_, fx) => MicProcessor::new(*fx),
        Source::Process(_) => None,
    };
    while !stop.load(Ordering::Relaxed) {
        if !event.wait(100) {
            continue;
        }
        loop {
            let next = unsafe { cap.GetNextPacketSize()? };
            if next == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            unsafe { cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
            let n = frames as usize * CHANNELS;
            block.clear();
            if flags & BUFFER_FLAGS_SILENT != 0 || data.is_null() {
                block.resize(n, 0.0);
            } else {
                let samples = unsafe { std::slice::from_raw_parts(data as *const f32, n) };
                block.extend_from_slice(samples);
            }
            unsafe { cap.ReleaseBuffer(frames)? };
            if let Some(p) = mic_fx.as_mut() {
                p.process(&mut block);
            }
            // Efectos de la fuente: antes del fader, así el fader actúa después de ellos.
            fx.source.process(&mut scratch, &mut block);

            apply_gain(&mut block, f32::from_bits(gain.load(Ordering::Relaxed)));
            let p = peak(&block);
            let prev = f32::from_bits(peak_out.load(Ordering::Relaxed));
            if p > prev {
                peak_out.store(p.to_bits(), Ordering::Relaxed);
            }
            for (i, (f, lv)) in fifos.iter().zip(levels).enumerate() {
                let l = f32::from_bits(lv.load(Ordering::Relaxed));
                let cable = fx.cables.get(i).filter(|c| !c.is_idle());
                // Los plugins se ejecutan fuera del candado de la cola.
                let out: &[f32] = if l >= 1.0 && cable.is_none() {
                    &block
                } else {
                    scaled.clear();
                    scaled.extend(block.iter().map(|s| s * l));
                    if let Some(c) = cable {
                        c.process(&mut scratch, &mut scaled);
                    }
                    &scaled
                };
                if let Ok(mut f) = f.lock() {
                    f.push(out);
                }
            }
        }
    }
    unsafe {
        let _ = client.Stop();
    }
    Ok(())
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Completion(Mutex<mpsc::Sender<()>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Completion_Impl {
    fn ActivateCompleted(&self, _op: Option<&IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send(());
        }
        Ok(())
    }
}

/// PROPVARIANT con VT_BLOB, con la misma disposición en memoria que la de Windows (x64).
#[repr(C)]
struct BlobVariant {
    vt: u16,
    reserved: [u16; 3],
    size: u32,
    data: *mut u8,
}

fn activate_process_loopback(pid: u32) -> Result<IAudioClient> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let variant = BlobVariant {
        vt: 65, // VT_BLOB
        reserved: [0; 3],
        size: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        data: &params as *const _ as *mut u8,
    };
    let (tx, rx) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Completion(Mutex::new(tx)).into();
    unsafe {
        let op = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some((&variant as *const BlobVariant).cast()),
            &handler,
        )?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| windows::core::Error::from(E_FAIL))?;
        let mut hr = HRESULT(0);
        let mut unk: Option<IUnknown> = None;
        op.GetActivateResult(&mut hr, &mut unk)?;
        hr.ok()?;
        unk.ok_or_else(|| windows::core::Error::from(E_FAIL))?.cast()
    }
}

// ---------- reproducción ----------

fn render_loop(device_id: &str, fifo: &Mutex<Fifo>, stop: &AtomicBool) -> Result<()> {
    let en = devices::enumerator()?;
    let dev = devices::by_id(&en, device_id)?;
    let client: IAudioClient = unsafe { dev.Activate(CLSCTX_ALL, None)? };
    let fmt = float_format();
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            STREAMFLAGS_EVENTCALLBACK | STREAMFLAGS_AUTOCONVERTPCM | STREAMFLAGS_SRC_DEFAULT_QUALITY,
            BUFFER_20MS,
            0,
            &fmt,
            None,
        )?;
    }
    let event = Event::new()?;
    unsafe { client.SetEventHandle(event.0)? };
    let size = unsafe { client.GetBufferSize()? };
    let render: IAudioRenderClient = unsafe { client.GetService()? };
    let mut tmp = vec![0.0f32; size as usize * CHANNELS];
    // Lee un pelín más deprisa o más despacio para compensar relojes distintos (sin chasquidos).
    let mut reader = DriftReader::new(CHANNELS, TARGET_SAMPLES);
    unsafe { client.Start()? };

    while !stop.load(Ordering::Relaxed) {
        if !event.wait(100) {
            continue;
        }
        let padding = unsafe { client.GetCurrentPadding()? };
        let frames = size.saturating_sub(padding);
        if frames == 0 {
            continue;
        }
        let n = frames as usize * CHANNELS;
        if let Ok(mut f) = fifo.lock() {
            // Solo si hay un salto grande (el PC se ha atascado) se recorta de golpe.
            if f.len() > TARGET_SAMPLES * 6 {
                f.trim_to(TARGET_SAMPLES);
            }
            reader.read(&mut f, &mut tmp[..n]);
        }
        unsafe {
            let buf = render.GetBuffer(frames)?;
            std::ptr::copy_nonoverlapping(tmp.as_ptr(), buf as *mut f32, n);
            render.ReleaseBuffer(frames, 0)?;
        }
    }
    unsafe {
        let _ = client.Stop();
    }
    Ok(())
}
