//! Un solo archivo HTML, con los estilos y las imágenes dentro. No carga nada de fuera.
use super::doc::{Align, Block, Document, Formula, Inline, List};
use super::{Place, escape};
use crate::input::visual::Effect;
use std::fmt::Write;

const STYLE: &str = "\
:root{color-scheme:light dark;--text:#1f2328;--muted:#59636e;--line:#d1d9e0;--soft:#f6f8fa;--link:#0969da}\
@media (prefers-color-scheme:dark){:root{--text:#e6e6e6;--muted:#9da5ae;--line:#3d444d;--soft:#1c2128;--link:#4493f8}}\
body{margin:0;background:Canvas;color:var(--text);font:16px/1.6 -apple-system,BlinkMacSystemFont,'Segoe UI',system-ui,sans-serif}\
main{max-width:46rem;margin:0 auto;padding:3rem 1.5rem 5rem}\
h1,h2,h3,h4,h5,h6{line-height:1.25;margin:1.6em 0 .5em}h1.title{font-size:2.3em;margin-top:0}\
p,ul,ol,blockquote,pre,table,figure{margin:0 0 1em}\
a{color:var(--link)}code,pre{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:.9em}\
code{background:var(--soft);border-radius:4px;padding:.1em .3em}\
pre{background:var(--soft);border-radius:8px;padding:.9em 1em;overflow:auto;white-space:pre}pre code{background:none;padding:0}\
blockquote{border-left:3px solid var(--line);padding-left:1em;color:var(--muted)}\
li.task{list-style:none}li.task input{margin:0 .5em 0 -1.4em}\
table{border-collapse:collapse;display:block;overflow:auto}th,td{border:1px solid var(--line);padding:.35em .7em}\
th{background:var(--soft);text-align:left}hr{border:0;border-top:1px solid var(--line);margin:2em 0}\
img{max-width:100%;height:auto}\
.chart svg{display:block;width:100%;height:auto;background:#fff;border-radius:8px;box-sizing:border-box;padding:10px}\
.diagram svg{width:auto;max-width:100%;margin:0 auto}.missing{color:var(--muted);font-style:italic}\
.mml{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%);white-space:nowrap}.math{position:relative;margin:0 0 1em;text-align:center;overflow-x:auto;overflow-y:hidden}.math svg{display:inline-block}\
sup.fnref{line-height:0}sup.fnref a{text-decoration:none}\
.footnotes{font-size:.9em;color:var(--muted);margin-top:3em}.footnotes a.back{text-decoration:none}\
@media print{main{padding:0}a{color:inherit}}";

pub fn write(doc: &Document, place: &Place) -> String {
    let mut out = String::new();
    let title = escape(&doc.title);
    let motion = effects_css();
    // La política impide que el archivo pida nada a internet al abrirlo.
    let _ = write!(
        out,
        "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n\
<title>{title}</title>\n<style>{STYLE}{motion}</style>\n</head>\n<body>\n<main>\n<h1 class=\"title\">{title}</h1>\n"
    );
    blocks(&mut out, &doc.blocks, place);
    notes(&mut out, &doc.notes, place);
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

fn blocks(out: &mut String, list: &[Block], place: &Place) {
    for block in list {
        match block {
            Block::Heading(level, line) => {
                // El título de la nota ocupa el h1: los demás bajan un nivel.
                let level = (level + 1).min(6);
                let _ = writeln!(out, "<h{level}>{}</h{level}>", inline(line));
            }
            Block::Paragraph(line) => {
                let _ = writeln!(out, "<p>{}</p>", inline(line));
            }
            Block::List(items) => list_html(out, items, place),
            Block::Quote(inner) => {
                out.push_str("<blockquote>\n");
                blocks(out, inner, place);
                out.push_str("</blockquote>\n");
            }
            Block::Code { language, text } => {
                let class = if language.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", escape(language))
                };
                let _ = writeln!(out, "<pre><code{class}>{}</code></pre>", escape(text));
            }
            Block::Figure(figure) => {
                let class = if figure.is_diagram() {
                    "chart diagram"
                } else {
                    "chart"
                };
                let svg = crate::scene::svg(&figure.scene(720.));
                let _ = writeln!(out, "<figure class=\"{class}\">{svg}</figure>");
            }
            Block::Table(table) => {
                out.push_str("<table>\n");
                for (r, row) in table.rows.iter().enumerate() {
                    let tag = if r == 0 { "th" } else { "td" };
                    out.push_str("<tr>");
                    for (c, cell) in row.iter().enumerate() {
                        let align = match table.aligns.get(c).copied().unwrap_or_default() {
                            Align::Left => "",
                            Align::Center => " style=\"text-align:center\"",
                            Align::Right => " style=\"text-align:right\"",
                        };
                        let _ = write!(out, "<{tag}{align}>{}</{tag}>", inline(cell));
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</table>\n");
            }
            Block::Image(picture) => {
                let alt = escape(&picture.alt);
                match place.read(&picture.src) {
                    Some(found) => {
                        let _ = writeln!(
                            out,
                            "<figure><img alt=\"{alt}\" width=\"{}\" src=\"data:{};base64,{}\"></figure>",
                            found.size.0,
                            found.kind.mime(),
                            base64(&found.bytes)
                        );
                    }
                    None => {
                        let shown = if alt.is_empty() {
                            escape(&picture.src)
                        } else {
                            alt
                        };
                        let _ = writeln!(out, "<p class=\"missing\">Imagen: {shown}</p>");
                    }
                }
            }
            Block::Math(formula) => {
                let _ = writeln!(out, "<div class=\"math\">{}</div>", math(formula));
            }
            Block::Rule => out.push_str("<hr>\n"),
        }
    }
}

/// Las notas al pie al final, cada una con un enlace de vuelta a su marca.
fn notes(out: &mut String, list: &List, place: &Place) {
    if list.items.is_empty() {
        return;
    }
    out.push_str("<section class=\"footnotes\">\n<hr>\n<ol>\n");
    for (i, item) in list.items.iter().enumerate() {
        let n = i + 1;
        let _ = write!(out, "<li id=\"fn-{n}\">");
        let back =
            format!(" <a class=\"back\" href=\"#fnref-{n}\" aria-label=\"Volver al texto\">↩</a>");
        match item.blocks.as_slice() {
            [Block::Paragraph(line)] => {
                out.push_str(&inline(line));
                out.push_str(&back);
            }
            all => {
                out.push('\n');
                blocks(out, all, place);
                out.push_str(&back);
            }
        }
        out.push_str("</li>\n");
    }
    out.push_str("</ol>\n</section>\n");
}

fn list_html(out: &mut String, list: &List, place: &Place) {
    match list.start {
        Some(1) => out.push_str("<ol>\n"),
        Some(start) => {
            let _ = writeln!(out, "<ol start=\"{start}\">");
        }
        None => out.push_str("<ul>\n"),
    }
    for item in &list.items {
        // Las tareas pueden ir mezcladas con viñetas en la misma lista.
        out.push_str(if item.task.is_some() {
            "<li class=\"task\">"
        } else {
            "<li>"
        });
        if let Some(done) = item.task {
            let checked = if done { " checked" } else { "" };
            let _ = write!(out, "<input type=\"checkbox\" disabled{checked}>");
        }
        // Un elemento con un solo párrafo se escribe sin <p>, como lo haría Markdown.
        match item.blocks.as_slice() {
            [Block::Paragraph(line)] => out.push_str(&inline(line)),
            [Block::Paragraph(line), rest @ ..] => {
                out.push_str(&inline(line));
                out.push('\n');
                blocks(out, rest, place);
            }
            all => {
                out.push('\n');
                blocks(out, all, place);
            }
        }
        out.push_str("</li>\n");
    }
    out.push_str(if list.start.is_some() {
        "</ol>\n"
    } else {
        "</ul>\n"
    });
}

/// Una fórmula como SVG dentro del texto, medida en `em` para que crezca con la letra y
/// pintada con el color del texto, también en el tema oscuro. Quien no la ve lee su LaTeX.
fn math(formula: &Formula) -> String {
    let made = &formula.made;
    let em = |pt: f32| pt * crate::math::MATCH / crate::math::SIZE as f32;
    let svg = &made.svg;
    let (Some(open), Some(view)) = (svg.find("<svg"), svg.find("viewBox=\"")) else {
        return escape(&formula.latex);
    };
    let view = &svg[view + 9..];
    let view = &view[..view.find('"').unwrap_or(0)];
    let body = &svg[open..];
    let body = &body[body.find('>').map_or(body.len(), |i| i + 1)..];
    // El dibujo es lo que se ve, igual en todos los navegadores. El MathML va escondido a la
    // vista: lo lee un lector de pantalla y lo copian los programas que lo entienden.
    let spoken = crate::math::mathml(&formula.applied, &formula.latex, formula.display);
    let label = match &spoken {
        Some(_) => "aria-hidden=\"true\"".to_owned(),
        None => format!("role=\"img\" aria-label=\"{}\"", escape(&formula.latex)),
    };
    let spoken = spoken.map_or(String::new(), |math| {
        format!("<span class=\"mml\">{math}</span>")
    });
    format!(
        "{spoken}<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{view}\" width=\"{:.3}em\" \
height=\"{:.3}em\" style=\"vertical-align:-{:.3}em\" {label}>{}",
        em(made.width),
        em(made.height),
        em(made.height - made.baseline),
        body.trim().replace(
            &format!("fill=\"{}\"", super::doc::INK_SVG),
            "fill=\"currentColor\""
        )
    )
}

fn inline(line: &Inline) -> String {
    let mut out = String::new();
    for span in line {
        let style = &span.style;
        if let Some(formula) = &style.math {
            out.push_str(&math(formula));
            continue;
        }
        if let Some(n) = &style.note {
            let n = escape(n);
            let _ = write!(
                out,
                "<sup class=\"fnref\" id=\"fnref-{n}\"><a href=\"#fn-{n}\">{n}</a></sup>"
            );
            continue;
        }
        // Los efectos que van letra por letra necesitan cada una en su caja.
        let mut text = match style.effect {
            Some(effect) if by_letter(effect) => span
                .text
                .chars()
                .enumerate()
                .map(|(i, c)| match c {
                    '\n' => "<br>".to_owned(),
                    c if c.is_whitespace() => c.to_string(),
                    c => format!(
                        "<span class=\"fx-l\" style=\"--i:{i}\">{}</span>",
                        escape(&c.to_string())
                    ),
                })
                .collect(),
            _ => escape(&span.text).replace('\n', "<br>"),
        };
        if style.code {
            text = format!("<code>{text}</code>");
        }
        if style.strike {
            text = format!("<del>{text}</del>");
        }
        if style.italic {
            text = format!("<em>{text}</em>");
        }
        if style.bold {
            text = format!("<strong>{text}</strong>");
        }
        if let Some(link) = &style.link {
            text = format!("<a href=\"{}\">{text}</a>", escape(link));
        }
        if let Some(effect) = style.effect {
            text = format!("<span class=\"fx fx-{}\">{text}</span>", effect.class());
        }
        out.push_str(&text);
    }
    out
}

/// Si el efecto mueve cada letra por su lado en vez de todo el tramo junto.
fn by_letter(effect: Effect) -> bool {
    matches!(effect, Effect::Jitter | Effect::Ripple | Effect::Bloom)
}

/// Las animaciones de los efectos. Cada una va dos veces con distinto nombre: al pasar el
/// puntero se cambia a la otra y así vuelve a empezar.
fn effects_css() -> String {
    let mut css = String::from(".fx,.fx-l{display:inline-block}");
    for effect in Effect::ALL {
        let name = effect.class();
        let (frames, time) = match effect {
            Effect::Shake => (
                "0%,100%{transform:none}10%{transform:translateX(-4px)}20%{transform:translateX(3.5px)}\
30%{transform:translateX(-3px)}40%{transform:translateX(2.4px)}50%{transform:translateX(-1.8px)}\
60%{transform:translateX(1.2px)}70%{transform:translateX(-.7px)}80%{transform:translateX(.3px)}",
                "1.1s ease-out",
            ),
            Effect::Nod => (
                "0%,100%{transform:none}15%{transform:translateY(3.5px)}35%{transform:translateY(-3px)}\
55%{transform:translateY(2px)}75%{transform:translateY(-1px)}",
                "1.1s ease-out",
            ),
            Effect::Jitter => (
                "0%,100%{transform:none}10%{transform:translate(1.5px,-1px)}20%{transform:translate(-1.5px,1.5px)}\
30%{transform:translate(1px,1px)}40%{transform:translate(-1px,-1.5px)}50%{transform:translate(1.2px,.5px)}\
60%{transform:translate(-.8px,1px)}70%{transform:translate(.5px,-.6px)}80%{transform:translate(-.3px,.3px)}",
                "1.1s linear",
            ),
            Effect::Ripple => (
                "0%,100%{transform:none}50%{transform:translateY(-5px)}",
                ".45s ease-in-out",
            ),
            Effect::Bloom => (
                "0%,100%{transform:none}50%{transform:scale(1.45)}",
                ".45s ease-in-out",
            ),
        };
        let target = if by_letter(effect) {
            format!(".fx-{name} .fx-l")
        } else {
            format!(".fx-{name}")
        };
        let hover = if by_letter(effect) {
            format!(".fx-{name}:hover .fx-l")
        } else {
            format!(".fx-{name}:hover")
        };
        // Las letras salen una tras otra; en el temblor, cada una en otro punto del ciclo.
        let delay = match effect {
            Effect::Ripple | Effect::Bloom => "animation-delay:calc(var(--i) * 40ms)",
            Effect::Jitter => "animation-delay:calc(var(--i) * -90ms)",
            _ => "",
        };
        let _ = write!(
            css,
            "@keyframes fx-{name}{{{frames}}}@keyframes fx-{name}-again{{{frames}}}\
{target}{{animation:fx-{name} {time} both;{delay}}}{hover}{{animation-name:fx-{name}-again}}"
        );
    }
    css.push_str("@media (prefers-reduced-motion:reduce){.fx,.fx-l{animation:none!important}}");
    css
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::doc::parse;
    use super::*;

    fn place() -> Place {
        Place {
            note: "/no/existe/Nota.md".into(),
            root: "/no/existe".into(),
        }
    }

    #[test]
    fn footnotes_link_there_and_back() {
        let html = write(&parse("N", "Dato[^1].\n\n[^1]: Fuente.\n"), &place());
        assert!(html.contains("<sup class=\"fnref\" id=\"fnref-1\"><a href=\"#fn-1\">1</a></sup>"));
        assert!(html.contains("<li id=\"fn-1\">Fuente. <a class=\"back\" href=\"#fnref-1\""));
    }

    #[test]
    fn the_note_html_is_escaped_and_nothing_is_fetched() {
        let note = "Uno <script>x</script> & [web](https://a.b?x=\"1\")\n\n![logo](https://a.b/l.png)\n\n- [x] hecha\n";
        let html = write(&parse("A < B", note), &place());
        assert!(html.contains("<title>A &lt; B</title>"));
        assert!(html.contains("Uno &lt;script&gt;x&lt;/script&gt; &amp; "));
        assert!(html.contains("href=\"https://a.b?x=&quot;1&quot;\""));
        assert!(!html.contains("src=\"https"));
        assert!(html.contains("Imagen: logo"));
        assert!(html.contains("<input type=\"checkbox\" disabled checked>hecha"));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn effects_animate_in_html_and_vanish_elsewhere() {
        let note = "di <span class=\"shake\">**hola**</span> ya\n";
        let html = write(&parse("Nota", note), &place());
        assert!(html.contains("di <span class=\"fx fx-shake\"><strong>hola</strong></span> ya"));
        assert!(html.contains("prefers-reduced-motion"));
        let wave = write(
            &parse("Nota", "<span class=\"ripple\">a b&</span>\n"),
            &place(),
        );
        assert!(wave.contains(
            "<span class=\"fx fx-ripple\"><span class=\"fx-l\" style=\"--i:0\">a</span> \
<span class=\"fx-l\" style=\"--i:2\">b</span><span class=\"fx-l\" style=\"--i:3\">&amp;</span></span>"
        ));
        for effect in Effect::ALL {
            assert!(wave.contains(&format!("@keyframes fx-{}-again", effect.class())));
        }
        assert!(!html.contains("&lt;span"));
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn formulas_are_svg_in_the_text_color() {
        let html = write(&parse("N", "Masa $E=mc^2$.\n\n$$x^2$$\n"), &place());
        assert!(html.contains("<div class=\"math\"><span class=\"mml\"><math"));
        assert!(html.contains("application/x-tex\">E=mc^2</annotation>"));
        assert!(html.contains("aria-hidden=\"true\"") && !html.contains("aria-label=\"E"));
        // Sin traducción fiel, el dibujo dice su LaTeX.
        let html = write(&parse("N", "Rojo $\\color{red}{x}$."), &place());
        assert!(html.contains("role=\"img\" aria-label=") && !html.contains("<math"));
        assert!(html.contains("fill=\"currentColor\""));
        assert!(!html.contains(super::super::doc::INK_SVG));
    }
}
