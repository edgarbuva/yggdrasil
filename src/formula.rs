//! Fórmulas en pantalla. Cada fórmula se compone una vez por texto, estilo y color, y se
//! pinta una vez en una imagen por tamaño y escala de la pantalla. Desplazarse solo mueve
//! esa imagen. `forget` suelta todo al cerrar notas o pasar a otro programa.
use crate::math::{self, Formula};
use gpui::{
    App, Bounds, Corners, IntoElement, Pixels, RenderImage, Rgba, Styled, Window, canvas, point,
    px, size as size2,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

type Made = Rc<Result<Formula, String>>;
/// Reloj de uso y, por imagen, cuándo se vio por última vez.
type Pictures = (u64, HashMap<Picture, (Arc<RenderImage>, u64)>);

/// Composiciones guardadas: las más recientes primero.
const KEEP_MADE: usize = 96;
/// Imágenes que se pueden ver a la vez sin rehacerlas.
const KEEP_PICTURES: usize = 64;
/// Computer Modern tiene la x más baja que la letra de la interfaz: a igual tamaño, las
/// fórmulas se verían pequeñas junto al texto. Es el mismo ajuste que hace KaTeX.
const MATCH: f32 = 1.21;

thread_local! {
    static MADE: RefCell<Vec<(u64, Made)>> = const { RefCell::new(Vec::new()) };
    static PICTURES: RefCell<Pictures> = RefCell::new((0, HashMap::new()));
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Picture {
    key: u64,
    window: u64,
    width: u32,
    height: u32,
}

/// La fórmula compuesta con el color de la tinta del tema, guardada por su huella.
pub fn made(latex: &str, display: bool, cx: &App) -> Made {
    let ink = ink(cx);
    let key = key(latex, display, ink);
    MADE.with(|made| {
        let mut made = made.borrow_mut();
        if let Some(at) = made.iter().position(|(k, _)| *k == key) {
            let found = made.remove(at);
            made.insert(0, found.clone());
            return found.1;
        }
        let fresh = Rc::new(math::compose(latex, display, ink));
        made.insert(0, (key, fresh.clone()));
        made.truncate(KEEP_MADE);
        fresh
    })
}

/// La fórmula para un texto de `size` píxeles, el de la letra que la rodea.
pub fn view(latex: &str, display: bool, size: f32, cx: &App) -> Result<impl IntoElement, String> {
    let made = made(latex, display, cx);
    let formula = made.as_ref().as_ref().map_err(Clone::clone)?;
    let zoom = zoom(size);
    let key = key(latex, display, ink(cx));
    let svg = made.clone();
    let element = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let Ok(formula) = svg.as_ref() else {
                return;
            };
            let scale = window.scale_factor();
            let id = Picture {
                key,
                window: window.window_handle().window_id().as_u64(),
                width: (f32::from(bounds.size.width) * scale).ceil() as u32,
                height: (f32::from(bounds.size.height) * scale).ceil() as u32,
            };
            if let Some(image) = picture(id, &formula.svg, window) {
                let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
            }
        },
    )
    .flex_none()
    .w(px(formula.width * zoom))
    .h(px(formula.height * zoom));
    Ok(element)
}

/// Cuánto se agranda una fórmula, compuesta a `math::SIZE`, para un texto de `size`.
pub fn zoom(size: f32) -> f32 {
    size * MATCH / math::SIZE as f32
}

/// Pinta una fórmula en línea centrada entre `left` y `right`, con su línea base en
/// `base`: así se sienta en el renglón como una palabra más.
pub fn paint_inline(
    latex: &str,
    display: bool,
    size: f32,
    (left, right): (Pixels, Pixels),
    base: Pixels,
    window: &mut Window,
    cx: &App,
) {
    let made = made(latex, display, cx);
    let Ok(formula) = made.as_ref() else {
        return;
    };
    let zoom = zoom(size);
    let (width, height) = (px(formula.width * zoom), px(formula.height * zoom));
    let origin = point(
        left + (right - left - width) / 2.,
        base - px(formula.baseline * zoom),
    );
    let bounds = Bounds::new(origin, size2(width, height));
    let scale = window.scale_factor();
    let id = Picture {
        key: key(latex, display, ink(cx)),
        window: window.window_handle().window_id().as_u64(),
        width: (f32::from(width) * scale).ceil() as u32,
        height: (f32::from(height) * scale).ceil() as u32,
    };
    if let Some(image) = picture(id, &formula.svg, window) {
        let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false);
    }
}

/// Suelta las composiciones, las imágenes de esta ventana y la fuente leída.
pub fn forget(window: &mut Window) {
    MADE.with(|made| made.borrow_mut().clear());
    let me = window.window_handle().window_id().as_u64();
    let images: Vec<_> = PICTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        let mine: Vec<_> = cache.1.keys().filter(|k| k.window == me).copied().collect();
        mine.into_iter()
            .filter_map(|k| cache.1.remove(&k))
            .map(|(image, _)| image)
            .collect()
    });
    for image in images {
        let _ = window.drop_image(image);
    }
    math::forget();
}

fn ink(cx: &App) -> u32 {
    let c = Rgba::from(crate::theme::of(cx).text);
    let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    byte(c.r) << 16 | byte(c.g) << 8 | byte(c.b)
}

fn key(latex: &str, display: bool, ink: u32) -> u64 {
    crate::drawing::key(&[latex, if display { "d" } else { "t" }, &ink.to_string()])
}

fn picture(id: Picture, svg: &str, window: &mut Window) -> Option<Arc<RenderImage>> {
    PICTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        let (clock, pictures) = &mut *cache;
        *clock += 1;
        if let Some((image, used)) = pictures.get_mut(&id) {
            *used = *clock;
            return Some(image.clone());
        }
        let image = rasterize(svg, id.width, id.height)?;
        pictures.insert(id, (image.clone(), *clock));
        let mine: Vec<_> = pictures
            .iter()
            .filter(|(k, _)| k.window == id.window)
            .map(|(k, (_, used))| (*used, *k))
            .collect();
        if mine.len() > KEEP_PICTURES
            && let Some((_, oldest)) = mine.iter().min_by_key(|(used, _)| *used)
            && let Some((image, _)) = pictures.remove(oldest)
        {
            let _ = window.drop_image(image);
        }
        Some(image)
    })
}

/// El SVG de la fórmula en una imagen de `width × height` píxeles. Los glifos ya son
/// trazos, así que no hace falta cargar fuentes.
fn rasterize(svg: &str, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    use resvg::{tiny_skia as sk, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = sk::Pixmap::new(width.max(1), height.max(1))?;
    let size = tree.size();
    let zoom =
        sk::Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
    resvg::render(&tree, zoom, &mut pixmap.as_mut());
    let mut px = pixmap.take();
    crate::raster::unpremultiply(&mut px);
    let frame = image::RgbaImage::from_raw(width.max(1), height.max(1), px)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(frame)])))
}
