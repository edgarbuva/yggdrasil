//! Graba el micrófono directamente a un archivo de `adjuntos`, con lo que trae cada sistema:
//! AVFoundation en macOS (`.m4a`), `waveIn` en Windows (`.wav`) y, en Linux, el programa de
//! grabar de PipeWire, PulseAudio o ALSA (`.wav`). El sonido nunca está entero en memoria y
//! nada sale del equipo. Solo hay una grabación a la vez.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static BUSY: AtomicBool = AtomicBool::new(false);
/// El archivo que se está grabando.
static LIVE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn live() -> MutexGuard<'static, Option<PathBuf>> {
    LIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Si `path` es la grabación en marcha: aún no se puede oír.
pub fn is_live(path: &Path) -> bool {
    let live = live();
    (live.as_ref()).is_some_and(|l| l == path || same_file::is_same_file(l, path).unwrap_or(false))
}

/// Muestras por segundo: de sobra para voz, y cuatro veces menos espacio que la de un disco.
#[cfg(not(target_os = "macos"))]
const RATE: u32 = 16_000;

/// macOS enseña su propio aviso. Windows y Linux no preguntan a las apps de escritorio, así que
/// la primera vez lo pregunta Drasil y recuerda la respuesta en `ALLOWED`.
#[cfg_attr(target_os = "linux", expect(dead_code))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Permission {
    Yes,
    /// Hay que pedirlo antes de la primera grabación.
    Ask,
    No,
}

/// La preferencia con el permiso que se dio dentro de Drasil.
#[cfg(not(target_os = "macos"))]
pub const ALLOWED: &str = "microphone";

#[cfg(not(target_os = "macos"))]
fn asked() -> Permission {
    match yggdrasil::storage::setting(ALLOWED) {
        Some(serde_json::Value::Bool(true)) => Permission::Yes,
        _ => Permission::Ask,
    }
}

/// La página de los ajustes del sistema donde se permite el micrófono.
#[cfg(target_os = "macos")]
pub const PRIVACY: Option<&str> =
    Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone");
#[cfg(windows)]
pub const PRIVACY: Option<&str> = Some("ms-settings:privacy-microphone");
#[cfg(target_os = "linux")]
pub const PRIVACY: Option<&str> = None;

pub struct Recording {
    /// Se suelta antes que lo demás: cierra el archivo.
    backend: Option<system::Backend>,
    pub path: PathBuf,
    since: Instant,
}

impl Recording {
    /// Empieza a grabar en un archivo nuevo de `dir`.
    pub fn start(dir: &Path) -> io::Result<Self> {
        if BUSY.swap(true, Ordering::SeqCst) {
            return Err(io::Error::other("Ya hay una grabación en marcha."));
        }
        let started = fs::create_dir_all(dir)
            .and_then(|()| reserve(dir, &stamp()))
            .and_then(|path| match system::Backend::start(&path) {
                Ok(backend) => Ok((path, backend)),
                Err(e) => {
                    // La acaba de crear `reserve` y está vacía.
                    fs::remove_file(&path).ok();
                    Err(e)
                }
            });
        match started {
            Ok((path, backend)) => {
                *live() = Some(path.clone());
                Ok(Self {
                    backend: Some(backend),
                    path,
                    since: Instant::now(),
                })
            }
            Err(e) => {
                BUSY.store(false, Ordering::SeqCst);
                Err(e)
            }
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.since.elapsed()
    }

    /// Si sigue entrando sonido: se puede desenchufar el micrófono o llenar el disco.
    pub fn alive(&mut self) -> bool {
        self.backend.as_mut().is_some_and(system::Backend::alive)
    }

    /// Cierra el archivo. Si no llegó a grabarse nada, lo quita y lo dice.
    pub fn stop(mut self) -> io::Result<PathBuf> {
        self.backend.take();
        let path = self.path.clone();
        // La cabecera de un WAV vacío ocupa 44 bytes.
        if fs::metadata(&path)?.len() > 44 {
            return Ok(path);
        }
        fs::remove_file(&path).ok();
        Err(io::Error::other(
            "No entró ningún sonido. Mira que el micrófono esté conectado y permitido.",
        ))
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        self.backend.take();
        *live() = None;
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn stamp() -> String {
    let now = jiff::Zoned::now();
    format!("Grabación {}", now.strftime("%Y-%m-%d %H.%M"))
}

/// Un archivo nuevo y vacío, sin pisar ninguno.
fn reserve(dir: &Path, stem: &str) -> io::Result<PathBuf> {
    for n in 1..1000 {
        let name = match n {
            1 => format!("{stem}.{}", system::EXTENSION),
            n => format!("{stem} {n}.{}", system::EXTENSION),
        };
        let path = dir.join(name);
        match fs::File::create_new(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(
        "Ya hay demasiadas grabaciones de este minuto.",
    ))
}

/// `1:05` o `1:02:05`.
pub fn clock(time: Duration) -> String {
    let s = time.as_secs();
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

#[cfg(target_os = "macos")]
pub use system::ask;
pub use system::permission;

#[cfg(target_os = "macos")]
mod system {
    use super::Permission;
    use objc2::{
        class, msg_send,
        rc::{Retained, autoreleasepool},
        runtime::{AnyObject, Bool},
    };
    use std::{io, path::Path};

    pub const EXTENSION: &str = "m4a";
    /// «aac », como lo escribe CoreAudio.
    const AAC: u32 = u32::from_be_bytes(*b"aac ");

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {
        static AVMediaTypeAudio: *const AnyObject;
        static AVFormatIDKey: *const AnyObject;
        static AVSampleRateKey: *const AnyObject;
        static AVNumberOfChannelsKey: *const AnyObject;
        static AVEncoderBitRateKey: *const AnyObject;
    }

    fn text(text: &str) -> Option<Retained<AnyObject>> {
        let text = std::ffi::CString::new(text).ok()?;
        unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
    }

    /// macOS cierra la app que pide el micrófono sin decir para qué en su `Info.plist`.
    fn explained() -> bool {
        autoreleasepool(|_| unsafe {
            let bundle: Option<Retained<AnyObject>> = msg_send![class!(NSBundle), mainBundle];
            let Some(bundle) = bundle else { return true };
            let id: Option<Retained<AnyObject>> = msg_send![&*bundle, bundleIdentifier];
            // Lanzada desde una terminal, el permiso es el de la terminal.
            if id.is_none() {
                return true;
            }
            let Some(key) = text("NSMicrophoneUsageDescription") else {
                return false;
            };
            let why: Option<Retained<AnyObject>> =
                msg_send![&*bundle, objectForInfoDictionaryKey: &*key];
            why.is_some()
        })
    }

    pub fn permission() -> Permission {
        if !explained() {
            return Permission::No;
        }
        let status: isize = unsafe {
            msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeAudio]
        };
        match status {
            0 => Permission::Ask,
            3 => Permission::Yes,
            _ => Permission::No,
        }
    }

    /// Enseña el aviso del sistema y da la respuesta, en otro hilo.
    pub fn ask(done: impl Fn(bool) + Send + 'static) {
        let block = block2::RcBlock::new(move |granted: Bool| done(granted.as_bool()));
        unsafe {
            let _: () = msg_send![
                class!(AVCaptureDevice),
                requestAccessForMediaType: AVMediaTypeAudio,
                completionHandler: &*block
            ];
        }
    }

    pub struct Backend(Retained<AnyObject>);

    impl Backend {
        pub fn start(path: &Path) -> io::Result<Self> {
            let failed = || io::Error::other("macOS no pudo empezar a grabar.");
            autoreleasepool(|_| unsafe {
                let path = path.to_str().and_then(text).ok_or_else(failed)?;
                let url: Option<Retained<AnyObject>> =
                    msg_send![class!(NSURL), fileURLWithPath: &*path];
                let url = url.ok_or_else(failed)?;
                let settings: Option<Retained<AnyObject>> =
                    msg_send![class!(NSMutableDictionary), dictionary];
                let settings = settings.ok_or_else(failed)?;
                for (key, value) in [
                    (AVFormatIDKey, AAC as f64),
                    (AVSampleRateKey, 44_100.),
                    (AVNumberOfChannelsKey, 1.),
                    (AVEncoderBitRateKey, 64_000.),
                ] {
                    let number: Option<Retained<AnyObject>> =
                        msg_send![class!(NSNumber), numberWithDouble: value];
                    let number = number.ok_or_else(failed)?;
                    let _: () = msg_send![&*settings, setObject: &*number, forKey: key];
                }
                let new: objc2::rc::Allocated<AnyObject> =
                    msg_send![class!(AVAudioRecorder), alloc];
                let none: *mut *mut AnyObject = std::ptr::null_mut();
                let recorder: Option<Retained<AnyObject>> =
                    msg_send![new, initWithURL: &*url, settings: &*settings, error: none];
                let recorder = recorder.ok_or_else(failed)?;
                let started: bool = msg_send![&*recorder, record];
                if started {
                    Ok(Self(recorder))
                } else {
                    Err(failed())
                }
            })
        }

        pub fn alive(&mut self) -> bool {
            unsafe { msg_send![&*self.0, isRecording] }
        }
    }

    impl Drop for Backend {
        fn drop(&mut self) {
            unsafe {
                let _: () = msg_send![&*self.0, stop];
            }
        }
    }
}

/// Un WAV cuya cabecera se pone al día cada poco: si la app se cierra de golpe, lo grabado
/// se puede oír.
#[cfg(any(windows, test))]
struct Wav {
    file: fs::File,
    bytes: u32,
}

#[cfg(any(windows, test))]
impl Wav {
    fn new(path: &Path, rate: u32) -> io::Result<Self> {
        let mut head = Vec::with_capacity(44);
        head.extend(b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0");
        head.extend(rate.to_le_bytes());
        head.extend((rate * 2).to_le_bytes());
        head.extend(b"\x02\0\x10\0data\0\0\0\0");
        let mut file = fs::File::create(path)?;
        io::Write::write_all(&mut file, &head)?;
        Ok(Self { file, bytes: 0 })
    }

    fn push(&mut self, sound: &[u8]) -> io::Result<()> {
        use io::{Seek, SeekFrom, Write};
        // El tamaño va en 32 bits: 37 horas de esta calidad.
        let total = (sound.len() as u32)
            .checked_add(self.bytes)
            .filter(|n| *n < u32::MAX - 36)
            .ok_or_else(|| io::Error::other("La grabación es demasiado larga."))?;
        self.file.write_all(sound)?;
        self.bytes = total;
        self.file.seek(SeekFrom::Start(4))?;
        self.file.write_all(&(total + 36).to_le_bytes())?;
        self.file.seek(SeekFrom::Start(40))?;
        self.file.write_all(&total.to_le_bytes())?;
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }
}

#[cfg(windows)]
mod system {
    use super::{Permission, RATE, Wav};
    use std::{
        io,
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread::JoinHandle,
        time::Duration,
    };
    use windows_sys::Win32::{
        Media::Audio::*,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
        },
    };

    pub const EXTENSION: &str = "wav";
    /// Medio segundo por trozo, y cuatro en la cola.
    const CHUNK: usize = RATE as usize;
    const QUEUE: usize = 4;

    /// Windows no pregunta a las apps de escritorio, pero sus ajustes de privacidad mandan.
    pub fn permission() -> Permission {
        if denied() {
            Permission::No
        } else {
            super::asked()
        }
    }

    /// Si el micrófono está apagado en Configuración › Privacidad, para todos o para las apps
    /// de escritorio.
    fn denied() -> bool {
        const STORE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\\
                             CapabilityAccessManager\\ConsentStore\\microphone";
        let desktop = format!("{STORE}\\NonPackaged");
        [
            (HKEY_LOCAL_MACHINE, STORE),
            (HKEY_CURRENT_USER, STORE),
            (HKEY_CURRENT_USER, desktop.as_str()),
        ]
        .into_iter()
        .any(|(root, key)| read(root, key, "Value").is_some_and(|v| v == "Deny"))
    }

    /// Un texto corto del registro.
    fn read(root: HKEY, key: &str, name: &str) -> Option<String> {
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (key, name) = (wide(key), wide(name));
        let mut value = [0u16; 32];
        let mut size = size_of_val(&value) as u32;
        // SAFETY: las dos cadenas acaban en cero y `size` es lo que cabe en `value`.
        let failed = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut size,
            )
        };
        let len = value.iter().position(|c| *c == 0)?;
        (failed == 0).then(|| String::from_utf16_lossy(&value[..len]))
    }

    pub struct Backend {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Backend {
        pub fn start(path: &Path) -> io::Result<Self> {
            let wav = Wav::new(path, RATE)?;
            let stop = Arc::new(AtomicBool::new(false));
            let (ready, opened) = mpsc::channel();
            let thread = std::thread::Builder::new()
                .name("grabadora".into())
                .spawn({
                    let stop = stop.clone();
                    move || record(wav, &stop, &ready)
                })?;
            let mut backend = Self {
                stop,
                thread: Some(thread),
            };
            match opened.recv() {
                Ok(Ok(())) => Ok(backend),
                Ok(Err(e)) => {
                    backend.finish();
                    Err(e)
                }
                Err(_) => Err(io::Error::other("Windows no pudo empezar a grabar.")),
            }
        }

        pub fn alive(&mut self) -> bool {
            self.thread.as_ref().is_some_and(|t| !t.is_finished())
        }

        fn finish(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                thread.join().ok();
            }
        }
    }

    impl Drop for Backend {
        fn drop(&mut self) {
            self.finish();
        }
    }

    fn record(mut wav: Wav, stop: &AtomicBool, ready: &mpsc::Sender<io::Result<()>>) {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let size = size_of::<WAVEHDR>() as u32;
        // Los trozos no se mueven de sitio hasta `waveInReset`: Windows escribe en ellos.
        let mut sound = vec![[0u8; CHUNK]; QUEUE];
        let mut heads: Vec<WAVEHDR> = sound
            .iter_mut()
            .map(|chunk| WAVEHDR {
                lpData: chunk.as_mut_ptr(),
                dwBufferLength: CHUNK as u32,
                ..Default::default()
            })
            .collect();
        let mut device: HWAVEIN = std::ptr::null_mut();
        unsafe {
            if waveInOpen(&mut device, WAVE_MAPPER, &format, 0, 0, 0) != 0 {
                let why = "Windows no dejó usar el micrófono. Mira que esté conectado y, en \
                           Configuración › Privacidad › Micrófono, permitido para las apps de \
                           escritorio.";
                ready.send(Err(io::Error::other(why))).ok();
                return;
            }
            for head in &mut heads {
                waveInPrepareHeader(device, head, size);
                waveInAddBuffer(device, head, size);
            }
            let started = waveInStart(device) == 0;
            let answer = if started {
                Ok(())
            } else {
                Err(io::Error::other("Windows no pudo empezar a grabar."))
            };
            ready.send(answer).ok();
            let mut next = 0;
            let mut quiet = 0;
            let mut good = started;
            while good && !stop.load(Ordering::SeqCst) {
                let head = &raw mut heads[next];
                // La estructura va sin alinear y la cambia otro hilo.
                let flags = (&raw const (*head).dwFlags).read_unaligned();
                if flags & WHDR_DONE == 0 {
                    std::thread::sleep(Duration::from_millis(50));
                    quiet += 1;
                    // Tres segundos sin nada: el micrófono ya no está.
                    good = quiet < 60;
                    continue;
                }
                quiet = 0;
                let len = (&raw const (*head).dwBytesRecorded).read_unaligned() as usize;
                good = wav.push(&sound[next][..len.min(CHUNK)]).is_ok()
                    && waveInAddBuffer(device, head, size) == 0;
                next = (next + 1) % QUEUE;
            }
            // Devuelve lo que quedaba a medias, que también es grabación.
            waveInReset(device);
            for i in 0..QUEUE {
                let at = (next + i) % QUEUE;
                let head = &raw mut heads[at];
                let len = (&raw const (*head).dwBytesRecorded).read_unaligned() as usize;
                if good && len > 0 {
                    wav.push(&sound[at][..len.min(CHUNK)]).ok();
                }
                waveInUnprepareHeader(device, head, size);
            }
            waveInClose(device);
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::{Permission, RATE};
    use std::{
        io,
        path::Path,
        process::{Child, Command, Stdio},
        time::Duration,
    };

    pub const EXTENSION: &str = "wav";

    pub fn permission() -> Permission {
        super::asked()
    }

    pub struct Backend(Child);

    impl Backend {
        pub fn start(path: &Path) -> io::Result<Self> {
            let rate = RATE.to_string();
            let programs: [(&str, Vec<String>); 3] = [
                (
                    "pw-record",
                    vec![
                        format!("--rate={rate}"),
                        "--channels=1".into(),
                        "--format=s16".into(),
                    ],
                ),
                (
                    "parecord",
                    vec![
                        format!("--rate={rate}"),
                        "--channels=1".into(),
                        "--format=s16le".into(),
                        "--file-format=wav".into(),
                    ],
                ),
                (
                    "arecord",
                    ["-q", "-f", "S16_LE", "-c", "1", "-r", &rate]
                        .map(String::from)
                        .to_vec(),
                ),
            ];
            for (name, args) in programs {
                let child = Command::new(name)
                    .args(args)
                    .arg(path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                match child {
                    Ok(child) => {
                        let mut backend = Self(child);
                        // Si no encuentra el micrófono o su servidor, sale enseguida.
                        std::thread::sleep(Duration::from_millis(250));
                        if backend.alive() {
                            return Ok(backend);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            Err(io::Error::other(
                "No se pudo grabar. Hace falta un micrófono y uno de estos programas: \
                 pw-record (PipeWire), parecord (PulseAudio) o arecord (alsa-utils).",
            ))
        }

        pub fn alive(&mut self) -> bool {
            matches!(self.0.try_wait(), Ok(None))
        }
    }

    impl Drop for Backend {
        /// Con SIGINT cierran bien el archivo; si no salen en dos segundos, a la fuerza.
        fn drop(&mut self) {
            let pid = rustix::process::Pid::from_child(&self.0);
            if self.alive() {
                rustix::process::kill_process(pid, rustix::process::Signal::INT).ok();
            }
            for _ in 0..40 {
                if !self.alive() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            self.0.kill().ok();
            self.0.wait().ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_can_be_heard_at_any_moment() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let mut wav = Wav::new(&path, 16_000).unwrap();
        for chunk in [&[1u8, 0, 2, 0][..], &[3, 0]] {
            wav.push(chunk).unwrap();
            let bytes = fs::read(&path).unwrap();
            let n = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(&bytes[8..16], b"WAVEfmt ");
            assert_eq!(&bytes[36..40], b"data");
            assert_eq!((n(16), n(24), n(28)), (16, 16_000, 32_000));
            assert_eq!(n(4) as usize, bytes.len() - 8);
            assert_eq!(n(40) as usize, bytes.len() - 44);
        }
        assert_eq!(&fs::read(&path).unwrap()[44..], [1, 0, 2, 0, 3, 0]);
    }

    #[test]
    fn recordings_never_share_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = reserve(dir.path(), "Grabación 2026-01-01 10.00").unwrap();
        let second = reserve(dir.path(), "Grabación 2026-01-01 10.00").unwrap();
        assert_ne!(first, second);
        assert!(second.to_string_lossy().contains("10.00 2."));
    }

    #[test]
    fn the_clock_shows_hours_only_when_there_are() {
        assert_eq!(clock(Duration::from_secs(65)), "1:05");
        assert_eq!(clock(Duration::from_secs(3725)), "1:02:05");
    }
}
