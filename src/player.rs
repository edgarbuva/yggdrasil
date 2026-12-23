//! Reproduce un audio de la rama dentro de la app y saca la forma de su onda. Lo descifra
//! `symphonia`, en Rust puro, por trozos: el sonido nunca está entero en memoria. Lo hacen
//! sonar `waveOut` en Windows, AVFoundation en macOS y, en Linux, el programa de PulseAudio,
//! ALSA o PipeWire. Solo suena uno a la vez.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    time::{Duration, SystemTime},
};
use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions},
    errors::Error,
    formats::{FormatReader, SeekMode, SeekTo, TrackType, probe::Hint},
    io::MediaSourceStream,
    units::{Time, TimeBase},
};
use yggdrasil::storage;

/// Barras con las que se dibuja la onda.
pub const BARS: usize = 96;

/// Los archivos que se enseñan con el reproductor.
pub fn is_audio(path: &str) -> bool {
    const KINDS: &[&str] = &[
        "wav", "mp3", "m4a", "aac", "ogg", "oga", "opus", "flac", "aiff", "aif", "caf",
    ];
    Path::new(path)
        .extension()
        .is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}

/// Un archivo tal como estaba al leerlo: si cambia, la onda se vuelve a sacar.
pub type Stamp = (u64, Option<SystemTime>);

/// `None` si no está, o si un enlace lo lleva a otro equipo: mirarlo ya sería contactar.
pub fn stamp(path: &Path) -> Option<Stamp> {
    if storage::strays(path) {
        return None;
    }
    let data = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
    Some((data.len(), data.modified().ok()))
}

/// La forma de la onda, de 0 a 255 por barra, y lo que dura.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub bars: Vec<u8>,
    pub length: Duration,
}

/// Lee el archivo entero, trozo a trozo. Se deja a medias si nadie guarda ya `wanted`.
pub fn wave(path: &Path, wanted: &Weak<()>) -> io::Result<Wave> {
    let mut source = Source::open(path)?;
    let mut sound = Vec::new();
    let mut frames = 0u64;
    // Un máximo por cada 20 ms: 180 kB por hora.
    let step = u64::from(source.rate / 50).max(1);
    let mut peaks: Vec<u8> = Vec::new();
    let mut peak = 0f32;
    while source.next(&mut sound)? {
        if wanted.strong_count() == 0 {
            return Err(io::Error::other("Ya no hace falta."));
        }
        for frame in sound.chunks_exact(source.channels) {
            peak = frame.iter().fold(peak, |top, s| top.max(s.abs()));
            frames += 1;
            if frames.is_multiple_of(step) {
                peaks.push((peak.min(1.) * 255.) as u8);
                peak = 0.;
            }
        }
    }
    if frames == 0 {
        return Err(io::Error::other("El audio está vacío."));
    }
    if !frames.is_multiple_of(step) {
        peaks.push((peak.min(1.) * 255.) as u8);
    }
    Ok(Wave {
        bars: bars(&peaks),
        length: Duration::from_secs_f64(frames as f64 / f64::from(source.rate)),
    })
}

/// Reparte los máximos en `BARS` barras. Lo más fuerte llega arriba: una voz grabada bajito
/// también se ve.
fn bars(peaks: &[u8]) -> Vec<u8> {
    let top = f32::from(peaks.iter().copied().max().unwrap_or(0)).max(1.);
    (0..BARS)
        .map(|i| {
            let from = i * peaks.len() / BARS;
            let to = ((i + 1) * peaks.len() / BARS).max(from + 1);
            let peak = peaks[from..to.min(peaks.len())].iter().max();
            ((f32::from(peak.copied().unwrap_or(0)) / top).sqrt() * 255.) as u8
        })
        .collect()
}

struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    base: Option<TimeBase>,
    rate: u32,
    channels: usize,
    /// Lo primero que se descifró al abrir, para saber cómo es el sonido.
    first: Option<Vec<f32>>,
}

impl Source {
    fn open(path: &Path) -> io::Result<Self> {
        // Otra vez al abrirlo: el enlace puede haber cambiado desde que se pintó.
        if storage::strays(path) {
            return Err(io::Error::other("El audio está en otro equipo."));
        }
        let unknown = || io::Error::other("Drasil no entiende este formato de audio.");
        let file = MediaSourceStream::new(Box::new(fs::File::open(path)?), Default::default());
        let mut hint = Hint::new();
        if let Some(kind) = path.extension() {
            hint.with_extension(&kind.to_string_lossy().to_lowercase());
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, file, Default::default(), Default::default())
            .map_err(|_| unknown())?;
        let track = (format.default_track(TrackType::Audio)).ok_or_else(unknown)?;
        let codec = (track.codec_params.as_ref())
            .and_then(|codec| codec.audio())
            .ok_or_else(unknown)?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(codec, &AudioDecoderOptions::default())
            .map_err(|_| unknown())?;
        let (track, base) = (track.id, track.time_base);
        let mut source = Self {
            format,
            decoder,
            track,
            base,
            rate: 0,
            channels: 0,
            first: None,
        };
        let mut sound = Vec::new();
        if !source.next(&mut sound)? {
            return Err(io::Error::other("El audio está vacío."));
        }
        source.first = Some(sound);
        Ok(source)
    }

    /// Pone en `out` el trozo siguiente, con los canales intercalados. `false` al acabar.
    fn next(&mut self, out: &mut Vec<f32>) -> io::Result<bool> {
        if let Some(first) = self.first.take() {
            *out = first;
            return Ok(true);
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(false),
                // Un archivo cortado suena hasta donde llega.
                Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(e) => return Err(io::Error::other(e.to_string())),
            };
            if packet.track_id != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(sound) if sound.frames() > 0 => {
                    let spec = sound.spec();
                    let (rate, channels) = (spec.rate(), sound.num_planes());
                    if self.rate == 0 {
                        (self.rate, self.channels) = (rate, channels);
                    }
                    if (rate, channels) != (self.rate, self.channels) {
                        continue;
                    }
                    out.resize(sound.samples_interleaved(), 0.);
                    sound.copy_to_slice_interleaved(&mut out[..]);
                    return Ok(true);
                }
                Ok(_) | Err(Error::DecodeError(_)) => {}
                Err(e) => return Err(io::Error::other(e.to_string())),
            }
        }
    }

    /// Salta a `to` y dice dónde cayó.
    #[cfg_attr(target_os = "macos", expect(dead_code))]
    fn seek(&mut self, to: Duration) -> Option<Duration> {
        let time = Time::try_from_secs_f64(to.as_secs_f64())?;
        let to = SeekTo::Time {
            time,
            track_id: Some(self.track),
        };
        let landed = self.format.seek(SeekMode::Accurate, to).ok()?;
        self.decoder.reset();
        self.first = None;
        let at = match self.base {
            Some(base) => base.calc_time(landed.actual_ts)?,
            None => time,
        };
        Some(Duration::from_secs_f64(at.as_secs_f64().max(0.)))
    }
}

const NONE: u64 = u64::MAX;

/// Lo que se dicen la interfaz y el hilo que suena. Los tiempos, en milisegundos.
struct Shared {
    stop: AtomicBool,
    paused: AtomicBool,
    over: AtomicBool,
    at: AtomicU64,
    seek: AtomicU64,
    error: Mutex<Option<String>>,
}

/// Un audio que suena o está en pausa. Al soltarlo se calla y cierra el archivo.
pub struct Player {
    pub path: PathBuf,
    shared: Arc<Shared>,
}

/// El que suena ahora, en cualquier ventana.
static NOW: Mutex<Weak<Shared>> = Mutex::new(Weak::new());

impl Player {
    pub fn start(path: &Path, from: Duration) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            over: AtomicBool::new(false),
            at: AtomicU64::new(from.as_millis() as u64),
            seek: AtomicU64::new(match from.is_zero() {
                true => NONE,
                false => from.as_millis() as u64,
            }),
            error: Mutex::new(None),
        });
        let player = Self {
            path: path.to_owned(),
            shared: shared.clone(),
        };
        player.alone();
        let path = path.to_owned();
        std::thread::Builder::new()
            .name("reproductor".into())
            .spawn(move || {
                if let Err(e) = system::play(&path, &shared) {
                    *shared.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
                }
                shared.over.store(true, SeqCst);
            })?;
        Ok(player)
    }

    /// Pone en pausa cualquier otro.
    fn alone(&self) {
        let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(other) = now.upgrade()
            && !Arc::ptr_eq(&other, &self.shared)
        {
            other.paused.store(true, SeqCst);
        }
        *now = Arc::downgrade(&self.shared);
    }

    pub fn pause(&self, on: bool) {
        self.shared.paused.store(on, SeqCst);
        if !on {
            self.alone();
        }
    }

    pub fn paused(&self) -> bool {
        self.shared.paused.load(SeqCst)
    }

    /// Ya terminó, o no pudo sonar.
    pub fn over(&self) -> bool {
        self.shared.over.load(SeqCst)
    }

    pub fn at(&self) -> Duration {
        let waiting = self.shared.seek.load(SeqCst);
        Duration::from_millis(match waiting {
            NONE => self.shared.at.load(SeqCst),
            to => to,
        })
    }

    pub fn seek(&self, to: Duration) {
        self.shared.seek.store(to.as_millis() as u64, SeqCst);
    }

    pub fn error(&self) -> Option<String> {
        (self.shared.error.lock().unwrap_or_else(|e| e.into_inner())).clone()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, SeqCst);
    }
}

/// De los canales que haya a uno o dos, en enteros de 16 bits.
#[cfg(not(target_os = "macos"))]
fn mix(sound: &[f32], channels: usize, out: &mut Vec<i16>) {
    let whole = |s: f32| (s.clamp(-1., 1.) * 32767.) as i16;
    match channels {
        1 | 2 => out.extend(sound.iter().map(|s| whole(*s))),
        n => {
            for frame in sound.chunks_exact(n) {
                let all = whole(frame.iter().sum::<f32>() / n as f32);
                out.extend([all, all]);
            }
        }
    }
}

/// Descifra y va llenando la cola del sistema, atento a las órdenes.
#[cfg(not(target_os = "macos"))]
fn run(path: &Path, shared: &Shared) -> io::Result<()> {
    let mut source = Source::open(path)?;
    let channels = source.channels.min(2);
    let mut out = system::Output::open(source.rate, channels)?;
    // Un décimo de segundo por trozo.
    let chunk = (source.rate as usize / 10).max(1) * channels;
    let mut base = Duration::ZERO;
    let (mut sound, mut ready) = (Vec::new(), Vec::<i16>::with_capacity(chunk * 2));
    let (mut ended, mut held) = (false, false);
    while !shared.stop.load(SeqCst) {
        let paused = shared.paused.load(SeqCst);
        if paused != held {
            held = paused;
            // Hay sistemas que pierden lo que tenían en cola: se vuelve a donde iba.
            if out.hold(held)? {
                let at = shared.at.load(SeqCst);
                shared.seek.compare_exchange(NONE, at, SeqCst, SeqCst).ok();
            }
        }
        let to = shared.seek.load(SeqCst);
        if to != NONE {
            if let Some(at) = source.seek(Duration::from_millis(to)) {
                out.clear()?;
                ready.clear();
                (base, ended) = (at, false);
            }
            shared
                .at
                .store((base + out.played()).as_millis() as u64, SeqCst);
            // Otro salto pedido mientras tanto se queda.
            shared.seek.compare_exchange(to, NONE, SeqCst, SeqCst).ok();
        }
        shared
            .at
            .store((base + out.played()).as_millis() as u64, SeqCst);
        if held {
            std::thread::sleep(Duration::from_millis(40));
            continue;
        }
        if ended && ready.is_empty() {
            if out.finished() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        if !out.room() {
            std::thread::sleep(Duration::from_millis(15));
            continue;
        }
        while !ended && ready.len() < chunk {
            if source.next(&mut sound)? {
                mix(&sound, source.channels, &mut ready);
            } else {
                ended = true;
            }
        }
        let len = ready.len().min(chunk);
        out.write(&ready[..len])?;
        ready.drain(..len);
    }
    Ok(())
}

#[cfg(windows)]
mod system {
    use std::{collections::VecDeque, io, path::Path, time::Duration};
    use windows_sys::Win32::Media::{Audio::*, MMTIME, TIME_SAMPLES};

    pub fn play(path: &Path, shared: &super::Shared) -> io::Result<()> {
        super::run(path, shared)
    }

    /// Trozos en cola: cuatro décimas de segundo.
    const QUEUE: usize = 4;
    const SIZE: u32 = size_of::<WAVEHDR>() as u32;

    struct Piece {
        head: Box<WAVEHDR>,
        /// Windows lo lee hasta que marca la cabecera; no se mueve ni se suelta antes.
        _sound: Box<[i16]>,
    }

    pub struct Output {
        device: HWAVEOUT,
        rate: u32,
        queue: VecDeque<Piece>,
    }

    impl Output {
        pub fn open(rate: u32, channels: usize) -> io::Result<Self> {
            let align = channels as u16 * 2;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: channels as u16,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * u32::from(align),
                nBlockAlign: align,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let mut device: HWAVEOUT = std::ptr::null_mut();
            // SAFETY: `device` y `format` viven lo que dura la llamada.
            if unsafe { waveOutOpen(&mut device, WAVE_MAPPER, &format, 0, 0, 0) } != 0 {
                return Err(io::Error::other(
                    "Windows no pudo abrir los altavoces. Mira que haya una salida de sonido.",
                ));
            }
            Ok(Self {
                device,
                rate,
                queue: VecDeque::with_capacity(QUEUE),
            })
        }

        /// Suelta los trozos que ya sonaron.
        fn sweep(&mut self) {
            while let Some(piece) = self.queue.front_mut() {
                let head = &raw mut *piece.head;
                // SAFETY: la cabecera sigue viva; la cambia otro hilo y va sin alinear.
                unsafe {
                    if (&raw const (*head).dwFlags).read_unaligned() & WHDR_DONE == 0 {
                        return;
                    }
                    waveOutUnprepareHeader(self.device, head, SIZE);
                }
                self.queue.pop_front();
            }
        }

        pub fn room(&mut self) -> bool {
            self.sweep();
            self.queue.len() < QUEUE
        }

        pub fn write(&mut self, sound: &[i16]) -> io::Result<()> {
            if sound.is_empty() {
                return Ok(());
            }
            let mut sound: Box<[i16]> = sound.into();
            let mut head = Box::new(WAVEHDR {
                lpData: sound.as_mut_ptr().cast(),
                dwBufferLength: size_of_val(&*sound) as u32,
                ..Default::default()
            });
            // SAFETY: los dos están en el montón y se guardan en la cola hasta que suenan.
            let failed = unsafe {
                waveOutPrepareHeader(self.device, &mut *head, SIZE) != 0
                    || waveOutWrite(self.device, &mut *head, SIZE) != 0
            };
            if failed {
                return Err(io::Error::other("Se perdió la salida de sonido."));
            }
            self.queue.push_back(Piece {
                head,
                _sound: sound,
            });
            Ok(())
        }

        pub fn hold(&mut self, on: bool) -> io::Result<bool> {
            // SAFETY: `device` está abierto.
            unsafe {
                if on {
                    waveOutPause(self.device);
                } else {
                    waveOutRestart(self.device);
                }
            }
            Ok(false)
        }

        /// Vacía la cola y pone la cuenta a cero.
        pub fn clear(&mut self) -> io::Result<()> {
            // SAFETY: al volver, Windows ya no lee ningún trozo y todos están marcados.
            unsafe { waveOutReset(self.device) };
            self.sweep();
            Ok(())
        }

        pub fn played(&self) -> Duration {
            let mut time = MMTIME {
                wType: TIME_SAMPLES,
                ..Default::default()
            };
            // SAFETY: con `TIME_SAMPLES`, lo que rellena es `sample`.
            let frames = unsafe {
                waveOutGetPosition(self.device, &mut time, size_of::<MMTIME>() as u32);
                if time.wType == TIME_SAMPLES {
                    time.u.sample
                } else {
                    0
                }
            };
            Duration::from_secs_f64(f64::from(frames) / f64::from(self.rate))
        }

        pub fn finished(&mut self) -> bool {
            self.sweep();
            self.queue.is_empty()
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            self.clear().ok();
            // SAFETY: ya no queda nada en cola.
            unsafe { waveOutClose(self.device) };
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::{
        io::{self, Write},
        path::Path,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };

    pub fn play(path: &Path, shared: &super::Shared) -> io::Result<()> {
        super::run(path, shared)
    }

    /// El programa que suena recibe el audio por su entrada. No dice por dónde va, así que se
    /// cuenta el tiempo desde que recibió lo primero.
    pub struct Output {
        rate: u32,
        channels: usize,
        child: Option<Child>,
        since: Option<Instant>,
        sent: Duration,
    }

    impl Output {
        pub fn open(rate: u32, channels: usize) -> io::Result<Self> {
            let mut output = Self {
                rate,
                channels,
                child: None,
                since: None,
                sent: Duration::ZERO,
            };
            output.child = Some(output.spawn()?);
            Ok(output)
        }

        fn spawn(&self) -> io::Result<Child> {
            let (rate, channels) = (self.rate.to_string(), self.channels.to_string());
            let programs: [(&str, Vec<String>); 3] = [
                (
                    "pacat",
                    vec![
                        "--playback".into(),
                        format!("--rate={rate}"),
                        format!("--channels={channels}"),
                        "--format=s16le".into(),
                        "--latency-msec=100".into(),
                    ],
                ),
                (
                    "aplay",
                    [
                        "-q", "-t", "raw", "-f", "S16_LE", "-c", &channels, "-r", &rate, "-",
                    ]
                    .map(String::from)
                    .to_vec(),
                ),
                (
                    "pw-cat",
                    vec![
                        "--playback".into(),
                        "--raw".into(),
                        format!("--rate={rate}"),
                        format!("--channels={channels}"),
                        "--format=s16".into(),
                        "-".into(),
                    ],
                ),
            ];
            for (name, args) in programs {
                let child = Command::new(name)
                    .args(args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                match child {
                    Ok(child) => return Ok(child),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            Err(io::Error::other(
                "No se pudo reproducir. Hace falta uno de estos programas: pacat (PulseAudio), \
                 aplay (alsa-utils) o pw-cat (PipeWire).",
            ))
        }

        fn quit(&mut self) {
            if let Some(mut child) = self.child.take() {
                child.kill().ok();
                child.wait().ok();
            }
            self.since = None;
            self.sent = Duration::ZERO;
        }

        pub fn room(&mut self) -> bool {
            self.sent < self.played() + Duration::from_millis(400)
        }

        pub fn write(&mut self, sound: &[i16]) -> io::Result<()> {
            if sound.is_empty() {
                return Ok(());
            }
            let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
            if self.child.is_none() {
                self.child = Some(self.spawn()?);
            }
            let pipe = self.child.as_mut().and_then(|child| child.stdin.as_mut());
            let pipe = pipe.ok_or_else(|| io::Error::other("Se perdió la salida de sonido."))?;
            pipe.write_all(&bytes)?;
            self.since.get_or_insert_with(Instant::now);
            let frames = sound.len() / self.channels;
            self.sent += Duration::from_secs_f64(frames as f64 / f64::from(self.rate));
            Ok(())
        }

        /// En pausa no se deja abierto el programa; al seguir hay que volver a donde iba.
        pub fn hold(&mut self, on: bool) -> io::Result<bool> {
            if on {
                self.quit();
            }
            Ok(true)
        }

        pub fn clear(&mut self) -> io::Result<()> {
            self.quit();
            Ok(())
        }

        pub fn played(&self) -> Duration {
            (self.since).map_or(Duration::ZERO, |since| since.elapsed().min(self.sent))
        }

        /// Sin nada más que darle, el programa acaba lo que tiene y sale.
        pub fn finished(&mut self) -> bool {
            let Some(child) = self.child.as_mut() else {
                return true;
            };
            child.stdin.take();
            !matches!(child.try_wait(), Ok(None))
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            self.quit();
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{NONE, Shared};
    use objc2::{
        class, msg_send,
        rc::{Allocated, Retained, autoreleasepool},
        runtime::AnyObject,
    };
    use std::{io, path::Path, sync::atomic::Ordering::SeqCst, time::Duration};

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}

    /// AVAudioPlayer descifra y suena por su cuenta: aquí solo se le pasan las órdenes.
    pub fn play(path: &Path, shared: &Shared) -> io::Result<()> {
        let failed = || io::Error::other("macOS no pudo reproducir este audio.");
        let path = path
            .to_str()
            .and_then(|path| std::ffi::CString::new(path).ok())
            .ok_or_else(failed)?;
        // SAFETY: los selectores son públicos y el objeto no sale de este hilo.
        let player: Retained<AnyObject> = autoreleasepool(|_| unsafe {
            let path: Option<Retained<AnyObject>> =
                msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
            let path = path.ok_or_else(failed)?;
            let url: Option<Retained<AnyObject>> =
                msg_send![class!(NSURL), fileURLWithPath: &*path];
            let url = url.ok_or_else(failed)?;
            let new: Allocated<AnyObject> = msg_send![class!(AVAudioPlayer), alloc];
            let none: *mut *mut AnyObject = std::ptr::null_mut();
            let player: Option<Retained<AnyObject>> =
                msg_send![new, initWithContentsOfURL: &*url, error: none];
            player.ok_or_else(failed)
        })?;
        let mut held = true;
        while !shared.stop.load(SeqCst) {
            let to = shared.seek.load(SeqCst);
            // SAFETY: igual que arriba.
            let on = autoreleasepool(|_| unsafe {
                if to != NONE {
                    let _: () = msg_send![&*player, setCurrentTime: to as f64 / 1000.];
                }
                let paused = shared.paused.load(SeqCst);
                if paused != held {
                    held = paused;
                    if held {
                        let _: () = msg_send![&*player, pause];
                    } else {
                        let _: bool = msg_send![&*player, play];
                    }
                }
                let on: bool = msg_send![&*player, isPlaying];
                if on || held {
                    let at: f64 = msg_send![&*player, currentTime];
                    shared.at.store((at.max(0.) * 1000.) as u64, SeqCst);
                }
                on
            });
            if to != NONE {
                shared.seek.compare_exchange(to, NONE, SeqCst, SeqCst).ok();
            }
            if !on && !held {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        // SAFETY: igual que arriba.
        unsafe {
            let _: () = msg_send![&*player, stop];
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un WAV de 16 kHz: la primera mitad en silencio y la segunda con un tono.
    fn tone(path: &Path, seconds: u32) {
        let samples: Vec<i16> = (0..16_000 * seconds)
            .map(|i| match i < 8_000 * seconds {
                true => 0,
                false => ((i as f32 * 0.17).sin() * 1_600.) as i16,
            })
            .collect();
        let size = samples.len() as u32 * 2;
        let mut out = Vec::new();
        out.extend(b"RIFF");
        out.extend((36 + size).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        out.extend(16_000u32.to_le_bytes());
        out.extend(32_000u32.to_le_bytes());
        out.extend(b"\x02\0\x10\0data");
        out.extend(size.to_le_bytes());
        out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        fs::write(path, out).unwrap();
    }

    #[test]
    fn a_wave_shows_where_the_sound_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("voz.wav");
        tone(&path, 2);
        let keep = Arc::new(());
        let wave = wave(&path, &Arc::downgrade(&keep)).unwrap();
        assert_eq!(wave.length, Duration::from_secs(2));
        assert_eq!(wave.bars.len(), BARS);
        assert!(wave.bars[..BARS / 2 - 2].iter().all(|b| *b == 0));
        // Aunque esté grabado bajito, lo más fuerte llega arriba.
        assert!(wave.bars[BARS / 2 + 2..].iter().all(|b| *b > 200));
        // Si ya nadie la espera, no se lee entera.
        assert!(super::wave(&path, &Weak::new()).is_err());
    }

    #[test]
    fn what_is_not_sound_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("roto.mp3");
        fs::write(&path, "esto no es un audio").unwrap();
        let keep = Arc::new(());
        assert!(wave(&path, &Arc::downgrade(&keep)).is_err());
        assert!(wave(&dir.path().join("falta.wav"), &Arc::downgrade(&keep)).is_err());
        assert!(is_audio("adjuntos/Voz 1.M4A") && !is_audio("a.pdf") && !is_audio("mp3"));
    }

    #[test]
    #[cfg(windows)]
    fn a_link_to_another_computer_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("voz.wav");
        // Crear enlaces pide permiso en Windows: sin él no hay nada que probar.
        if std::os::windows::fs::symlink_file(r"\\equipo.invalid\voz\voz.wav", &path).is_err() {
            eprintln!("sin permiso para crear enlaces");
            return;
        }
        assert!(stamp(&path).is_none());
        let error = Source::open(&path).err().unwrap();
        assert!(error.to_string().contains("otro equipo"));
    }

    #[test]
    fn seeking_lands_where_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("voz.wav");
        tone(&path, 2);
        let mut source = Source::open(&path).unwrap();
        let at = source.seek(Duration::from_millis(1500)).unwrap();
        assert!(at <= Duration::from_millis(1500) && at > Duration::from_millis(1300));
        let (mut sound, mut frames) = (Vec::new(), 0);
        while source.next(&mut sound).unwrap() {
            frames += sound.len();
        }
        let left = Duration::from_secs_f64(frames as f64 / 16_000.);
        assert!((at + left).abs_diff(Duration::from_secs(2)) < Duration::from_millis(5));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn many_channels_become_two() {
        let mut out = Vec::new();
        mix(&[1., 0., 0.5, 0.5, 0., 0.], 3, &mut out);
        assert_eq!(out, [16383, 16383, 5461, 5461]);
        out.clear();
        mix(&[2., -2.], 2, &mut out);
        assert_eq!(out, [32767, -32767]);
    }

    /// Suena por los altavoces: `cargo test -- --ignored plays_out_loud`.
    #[test]
    #[ignore = "suena por los altavoces"]
    fn plays_out_loud() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("voz.wav");
        tone(&path, 2);
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        let player = Player::start(&path, Duration::ZERO).unwrap();
        wait(700);
        let at = player.at();
        assert!(
            at > Duration::from_millis(300) && at < Duration::from_millis(900),
            "{at:?}"
        );
        player.pause(true);
        wait(200);
        let held = player.at();
        wait(300);
        assert_eq!(player.at(), held);
        player.seek(Duration::from_millis(1600));
        player.pause(false);
        wait(200);
        assert!(player.at() >= Duration::from_millis(1500) && !player.over());
        // Otro lo deja en pausa.
        let other = Player::start(&path, Duration::from_millis(1700)).unwrap();
        assert!(player.paused());
        wait(1200);
        assert!(
            other.over() && other.error().is_none(),
            "{:?}",
            other.error()
        );
    }
}
