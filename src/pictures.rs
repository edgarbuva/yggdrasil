//! Imágenes de las notas. Descomprimida, una captura de pantalla ocupa varios megas aunque
//! el archivo pese unos kilobytes, así que solo se guardan las que se están viendo, y al
//! tamaño con el que se ven. Lo único que se recuerda de las demás es su proporción.
use crate::storage;
use gpui::{App, EntityId, RenderImage, SvgRenderer, Task};
use image::{DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Rgba, imageops};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::File,
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

/// El mismo tope que pone GPUI a los archivos locales.
const MAX_BYTES: u64 = 128 * 1024 * 1024;

/// Ancho y alto originales, en píxeles.
pub type Extent = (u32, u32);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Load,
    /// No se pide, pero tampoco se suelta si ya estaba.
    Keep,
    Drop,
}

pub enum Look {
    Waiting,
    Missing,
    /// Se sabe cuánto ocupa; los píxeles pueden no haber llegado.
    Ready(Extent, Option<Arc<RenderImage>>),
}

enum Info {
    Reading(#[expect(dead_code, reason = "al soltarla se cancela")] Task<()>),
    /// Imagen fija: se puede reducir al cargarla.
    Still(Extent),
    /// Animación, SVG o archivo ilegible. Lo carga GPUI entero y el tamaño se sabe después.
    Whole(Option<Extent>),
}

#[derive(Default)]
struct Held {
    /// Ancho con el que se pidió.
    width: u32,
    shown: Option<Result<Arc<RenderImage>, ()>>,
    loading: Option<Task<()>>,
    used: bool,
}

#[derive(Default)]
struct Store {
    info: HashMap<PathBuf, Info>,
    held: HashMap<PathBuf, Held>,
}

/// Las imágenes de una vista. Al soltarla se libera todo lo que tenía.
#[derive(Clone, Default)]
pub struct Pictures(Rc<RefCell<Store>>);

impl Pictures {
    /// `fit` recibe el tamaño original y dice con cuántos píxeles de ancho se va a ver.
    pub fn look(
        &self,
        path: &Path,
        want: Want,
        fit: impl Fn(Extent) -> f32,
        view: EntityId,
        cx: &mut App,
    ) -> Look {
        let mut store = self.0.borrow_mut();
        let store = &mut *store;
        let (extent, still) = match store.info.get(path) {
            None => {
                let task = self.measure(path, view, cx);
                store.info.insert(path.to_owned(), Info::Reading(task));
                return Look::Waiting;
            }
            Some(Info::Reading(_)) => return Look::Waiting,
            Some(Info::Still(extent)) => (Some(*extent), true),
            Some(Info::Whole(extent)) => (*extent, false),
        };
        // Sin tamaño no se le puede guardar el sitio: hay que cargarla para saberlo.
        let want = if extent.is_none() { Want::Load } else { want };
        if want == Want::Load {
            let width = extent.filter(|_| still).map_or(0, |extent| {
                (fit(extent).ceil() as u32).clamp(1, extent.0.max(1))
            });
            let held = store.held.entry(path.to_owned()).or_default();
            // La misma imagen puede verse en la nota y, algo menor, en una tarjeta incrustada:
            // vale la grande para las dos. Si no, cada una pediría su tamaño sin parar.
            let fits = width <= held.width && width * 7 >= held.width * 4;
            if !fits || held.shown.is_none() && held.loading.is_none() {
                // Mientras llega el tamaño nuevo se sigue viendo el anterior.
                held.width = width;
                held.loading = Some(self.load(path, still.then_some(width), view, cx));
            }
        }
        let shown = match store.held.get_mut(path) {
            Some(held) => {
                held.used |= want != Want::Drop;
                held.shown.clone()
            }
            None => None,
        };
        match (shown, extent) {
            (Some(Err(())), _) => Look::Missing,
            (shown, Some(extent)) => Look::Ready(extent, shown.and_then(Result::ok)),
            (_, None) => Look::Waiting,
        }
    }

    /// Suelta lo que nadie ha pedido desde la última vez.
    pub fn sweep(&self) {
        self.0
            .borrow_mut()
            .held
            .retain(|_, held| std::mem::take(&mut held.used));
    }

    /// Suelta todos los píxeles: la vista ya no está en pantalla.
    pub fn rest(&self) {
        self.0.borrow_mut().held.clear();
    }

    fn measure(&self, path: &Path, view: EntityId, cx: &App) -> Task<()> {
        let store = Rc::downgrade(&self.0);
        let path = path.to_owned();
        let file = path.clone();
        let job = cx
            .background_executor()
            .spawn(async move { measure(&file) });
        cx.spawn(async move |cx| {
            let info = job.await.map_or(Info::Whole(None), Info::Still);
            if let Some(store) = store.upgrade() {
                let old = store.borrow_mut().info.insert(path, info);
                cx.update(|cx| cx.notify(view));
                // La tarea anterior es esta misma: se suelta cuando ya ha terminado.
                drop(old);
            }
        })
    }

    /// Con `width` la imagen se reduce a ese ancho. Sin él se carga tal cual.
    fn load(&self, path: &Path, width: Option<u32>, view: EntityId, cx: &mut App) -> Task<()> {
        let store = Rc::downgrade(&self.0);
        let path = path.to_owned();
        let file = path.clone();
        let job = match width {
            Some(width) => cx
                .background_executor()
                .spawn(async move { shrink(&file, width).map_err(|_| ()) }),
            None => {
                let svg = cx.svg_renderer();
                cx.background_executor().spawn(async move {
                    let image = whole(&file, svg).ok_or(())?;
                    let size = image.size(0);
                    Ok((image, (size.width.0 as u32, size.height.0 as u32)))
                })
            }
        };
        cx.spawn(async move |cx| {
            let result = job.await;
            let Some(store) = store.upgrade() else {
                return;
            };
            {
                let mut store = store.borrow_mut();
                let Some(held) = store.held.get_mut(&path) else {
                    return;
                };
                let found = result.as_ref().ok().map(|(_, extent)| *extent);
                held.shown = Some(result.map(|(image, _)| image));
                if let Some(extent) = found {
                    // El archivo puede haber cambiado desde que se midió.
                    let info = match width {
                        Some(_) => Info::Still(extent),
                        None => Info::Whole(Some(extent)),
                    };
                    store.info.insert(path, info);
                }
            }
            cx.update(|cx| cx.notify(view));
        })
    }
}

type Reader = ImageReader<BufReader<File>>;

fn open(path: &Path) -> io::Result<Reader> {
    if storage::strays(path) {
        return Err(io::Error::other("La imagen está en otro equipo."));
    }
    // Abrir una tubería con nombre puede bloquear para siempre.
    let data = std::fs::metadata(path)?;
    if !data.is_file() || data.len() > MAX_BYTES {
        return Err(io::Error::other("No es una imagen que se pueda abrir."));
    }
    ImageReader::open(path)?.with_guessed_format()
}

/// Carga el archivo entero. Se lee una sola vez: lo que se dibuja es lo que se ha revisado.
fn whole(path: &Path, svg: SvgRenderer) -> Option<Arc<RenderImage>> {
    let mut bytes = Vec::new();
    let file = open(path).ok()?.into_inner();
    file.take(MAX_BYTES).read_to_end(&mut bytes).ok()?;
    // Por el contenido: el nombre puede decir otra cosa.
    let format = match image::guess_format(&bytes) {
        Ok(ImageFormat::Gif) => gpui::ImageFormat::Gif,
        Ok(ImageFormat::WebP) => gpui::ImageFormat::Webp,
        Ok(ImageFormat::Png) => gpui::ImageFormat::Png,
        Ok(ImageFormat::Jpeg) => gpui::ImageFormat::Jpeg,
        Ok(ImageFormat::Bmp) => gpui::ImageFormat::Bmp,
        Ok(ImageFormat::Tiff) => gpui::ImageFormat::Tiff,
        Ok(_) => return None,
        Err(_) => {
            // Comprimido no se puede revisar, y tampoco es texto.
            let text = std::str::from_utf8(&bytes).ok()?;
            return enclosed(text)
                .then(|| svg.render_single_frame(&bytes, 1.).ok())
                .flatten();
        }
    };
    gpui::Image::from_bytes(format, bytes)
        .to_image_data(svg)
        .ok()
}

/// Un dibujo SVG puede pedir otros archivos, también de otro equipo, con solo dibujarlo.
/// Se admite si todo lo que lleva dentro va incluido en él.
fn enclosed(svg: &str) -> bool {
    // Una entidad puede esconder cualquier cosa.
    if svg.contains("<!ENTITY") {
        return false;
    }
    if !["<image", ":image", "<feImage", ":feImage"]
        .iter()
        .any(|tag| svg.contains(tag))
    {
        return true;
    }
    svg.split("href").skip(1).all(|rest| {
        let Some(value) = rest.trim_start().strip_prefix('=') else {
            return true;
        };
        let value = value.trim_start().trim_start_matches(['"', '\'']);
        value.starts_with('#')
            || ["png", "jpeg", "jpg", "gif", "webp"]
                .iter()
                .any(|kind| value.starts_with(&format!("data:image/{kind};")))
    })
}

/// Lee solo el principio del archivo.
fn measure(path: &Path) -> Option<Extent> {
    let reader = open(path).ok()?;
    if matches!(
        reader.format(),
        None | Some(ImageFormat::Gif | ImageFormat::WebP)
    ) {
        return None;
    }
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    use image::metadata::Orientation::*;
    let turned = matches!(
        decoder.orientation().ok()?,
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH
    );
    Some(if turned {
        (height, width)
    } else {
        (width, height)
    })
}

fn shrink(path: &Path, width: u32) -> image::ImageResult<(Arc<RenderImage>, Extent)> {
    let mut decoder = open(path)?.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let extent = (image.width(), image.height());
    let mut frame = reduce(image, width);
    // GPUI espera los canales en orden BGRA.
    for pixel in frame.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok((Arc::new(RenderImage::new(vec![Frame::new(frame)])), extent))
}

fn reduce(image: DynamicImage, width: u32) -> image::RgbaImage {
    let clear = image.color().has_alpha();
    let (from, tall) = (image.width(), image.height());
    let mut image = image.into_rgba8();
    if width >= from {
        return image;
    }
    let height = (u64::from(tall) * u64::from(width)).div_ceil(u64::from(from)) as u32;
    // El color de lo transparente no debe teñir los bordes al promediar.
    if clear {
        for Rgba(pixel) in image.pixels_mut() {
            let alpha = u16::from(pixel[3]);
            for color in &mut pixel[..3] {
                *color = ((u16::from(*color) * alpha + 127) / 255) as u8;
            }
        }
    }
    let mut small = imageops::resize(
        &image,
        width,
        height.max(1),
        imageops::FilterType::CatmullRom,
    );
    if clear {
        for Rgba(pixel) in small.pixels_mut() {
            let alpha = u16::from(pixel[3]);
            for color in &mut pixel[..3] {
                let whole = (u16::from(*color) * 255 + alpha / 2).checked_div(alpha);
                *color = whole.unwrap_or(0).min(255) as u8;
            }
        }
    }
    small
}

#[cfg(test)]
mod tests {
    use super::{enclosed, measure, reduce, shrink, whole};
    use image::{DynamicImage, Rgba, RgbaImage};

    #[test]
    fn a_large_picture_is_kept_at_the_size_it_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("captura.png");
        RgbaImage::from_pixel(1366, 768, Rgba([200, 100, 50, 255]))
            .save(&file)
            .unwrap();
        assert_eq!(measure(&file), Some((1366, 768)));
        let (small, extent) = shrink(&file, 660).unwrap();
        assert_eq!(extent, (1366, 768));
        let bytes = small.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), 660 * 372 * 4);
        assert_eq!(bytes[..4], [50, 100, 200, 255]);
        // Nunca se amplía.
        let (whole, _) = shrink(&file, 5000).unwrap();
        assert_eq!(whole.as_bytes(0).unwrap().len(), 1366 * 768 * 4);
    }

    #[test]
    fn transparent_pixels_do_not_stain_the_edges() {
        let image = RgbaImage::from_fn(64, 64, |x, _| {
            if x < 31 {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0, 255, 0, 0])
            }
        });
        let small = reduce(DynamicImage::ImageRgba8(image), 16);
        assert!(small.pixels().all(|p| p[3] < 8 || p[1] < 8), "{small:?}");
    }

    #[test]
    fn drawings_cannot_ask_for_other_files() {
        for svg in [
            r#"<svg><image href="\\equipo\c\a.png"/></svg>"#,
            r#"<svg><s:image x=">" xlink:href = '//equipo/c/a.png'/></svg>"#,
            r#"<svg><image href="&#92;&#92;equipo/c/a.png"/></svg>"#,
            r#"<svg><feImage href="C:/a.png"/></svg>"#,
            r#"<svg><image href="data:image/svg+xml;base64,AA"/></svg>"#,
            r#"<!DOCTYPE svg [<!ENTITY a "x">]><svg>&a;</svg>"#,
        ] {
            assert!(!enclosed(svg), "{svg}");
        }
        for svg in [
            r##"<svg><a href="https://x.y"/><use href="#a"/></svg>"##,
            r##"<svg><image href="data:image/png;base64,AA"/><use href="#a"/></svg>"##,
        ] {
            assert!(enclosed(svg), "{svg}");
        }
    }

    #[test]
    fn files_are_drawn_by_what_they_hold() {
        let dir = tempfile::tempdir().unwrap();
        let draw = |name: &str, bytes: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, bytes).unwrap();
            whole(&file, gpui::SvgRenderer::new(std::sync::Arc::new(())))
        };
        let open = r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9">"#;
        let good = format!("{open}<rect width='9' height='9'/></svg>");
        let bad = format!("{open}<image href='//equipo/c/a.png'/></svg>");
        assert!(draw("dibujo.svg", good.as_bytes()).is_some());
        assert!(draw("dibujo.svg", bad.as_bytes()).is_none());
        assert!(draw("foto.webp", bad.as_bytes()).is_none());
        assert!(draw("comprimido.svg", &[0x1f, 0x8b, 8, 0, 0xff]).is_none());
        let image = DynamicImage::ImageRgba8(RgbaImage::new(5, 4));
        for format in [image::ImageFormat::Gif, image::ImageFormat::WebP] {
            let mut bytes = std::io::Cursor::new(vec![]);
            image.write_to(&mut bytes, format).unwrap();
            let drawn = draw("animada", bytes.get_ref()).unwrap();
            assert_eq!(drawn.size(0).width.0, 5);
        }
    }

    #[cfg(windows)]
    #[test]
    fn links_are_followed_only_within_this_computer() {
        use crate::storage::strays;
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("aqui");
        std::fs::create_dir(&here).unwrap();
        RgbaImage::new(5, 4).save(here.join("a.png")).unwrap();
        let link = |name: &str, kind: &str, to: &str| {
            let from = dir.path().join(name);
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", kind, from.to_str().unwrap(), to])
                .output()
                .unwrap();
            made.status.success().then_some(from)
        };
        let near = link("cerca", "/J", here.to_str().unwrap()).unwrap();
        assert_eq!(measure(&near.join("a.png")), Some((5, 4)));
        assert!(!strays(&near.join("../aqui/a.png")));
    }

    #[test]
    fn what_cannot_be_measured_is_left_to_gpui() {
        let dir = tempfile::tempdir().unwrap();
        let drawing = dir.path().join("dibujo.svg");
        std::fs::write(&drawing, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        assert_eq!(measure(&drawing), None);
        assert_eq!(measure(&dir.path().join("no-existe.png")), None);
        assert_eq!(measure(dir.path()), None);
    }
}
