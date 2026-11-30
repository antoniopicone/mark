//! Mermaid diagrams in the preview. `merman` lays a diagram out and writes SVG, and `resvg`
//! draws it with the fonts of this computer, both on a thread of their own. Everything
//! happens on this computer: nothing is sent anywhere.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

use merman::{MermaidEngine, OperationControl, RenderOutput, RenderRequest, Renderer, SourcePresentationConfig, SvgRequest};
use resvg::{tiny_skia, usvg};

use crate::theme::Pal;

/// A longer diagram stays source: laying it out could take far too long.
const MAX_SOURCE: usize = 20_000;
/// The longest side of a drawn diagram, in pixels.
const MAX_SIDE: f32 = 4096.0;
/// Drawn diagrams kept for the preview.
const KEPT: usize = 64;

/// The colours a diagram takes from the theme, as `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Colors {
    dark: bool,
    background: String,
    node: String,
    ink: String,
    border: String,
    line: String,
    soft: String,
}

impl Colors {
    pub fn of(p: &Pal) -> Colors {
        // Theme colours can be see-through; the diagram takes what they look like on the sheet.
        // `Color` is linear. `hex` gives it as `#rrggbbaa` in sRGB, where it blends as on screen.
        let channels = |c: rune::Color| {
            let hex = c.hex();
            [1, 3, 5, 7].map(|i| f32::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0)))
        };
        let under = channels(p.bg);
        let flat = |c: rune::Color| {
            let top = channels(c);
            let a = top[3] / 255.0;
            let mix = |i: usize| (top[i] * a + under[i] * (1.0 - a)).round() as u8;
            format!("#{:02x}{:02x}{:02x}", mix(0), mix(1), mix(2))
        };
        Colors { dark: p.dark, background: flat(p.bg), node: flat(p.code), ink: flat(p.ink), border: flat(p.mark), line: flat(p.mute), soft: flat(p.side) }
    }

    fn config(&self) -> serde_json::Value {
        let (node, ink, border, line, soft, bg) = (&self.node, &self.ink, &self.border, &self.line, &self.soft, &self.background);
        serde_json::json!({
            "theme": "base",
            "themeVariables": {
                "darkMode": self.dark,
                "background": bg,
                "primaryColor": node, "primaryTextColor": ink, "primaryBorderColor": border,
                "secondaryColor": soft, "secondaryTextColor": ink, "secondaryBorderColor": border,
                "tertiaryColor": soft, "tertiaryTextColor": ink, "tertiaryBorderColor": border,
                "lineColor": line, "textColor": ink, "titleColor": ink,
                "noteBkgColor": soft, "noteTextColor": ink, "noteBorderColor": border,
                "edgeLabelBackground": bg,
            }
        })
    }
}

/// A drawn diagram: straight-alpha RGBA pixels, their width and height, and its size in
/// points. The pixels go to the image cache as they are, with no PNG to write and read back.
pub struct Drawing {
    pub rgba: Vec<u8>,
    pub px: [u32; 2],
    pub size: [f32; 2],
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        for font in crate::theme::FONTS {
            db.load_font_data(font.to_vec());
        }
        db.load_system_fonts();
        // What a generic family falls back to on a computer without the one it names.
        db.set_sans_serif_family("Instrument Sans");
        db.set_monospace_family("IBM Plex Mono");
        Arc::new(db)
    })
    .clone()
}

fn to_svg(source: &str, colors: &Colors) -> Result<String, String> {
    let engine = MermaidEngine::new().with_site_config(SourcePresentationConfig::from_value(colors.config()));
    let renderer = Renderer::new().with_presentation_engine(engine);
    // `resvg_safe` writes labels as SVG text: resvg draws no HTML.
    let request = SvgRequest { pipeline: Some(merman::svg::SvgPipeline::resvg_safe()), ..Default::default() };
    match renderer.render(RenderRequest::svg(source, OperationControl::new(), request)) {
        Ok(RenderOutput::Svg(Some(svg))) => Ok(svg.svg().to_string()),
        Ok(_) => Err("unknown diagram type".into()),
        Err(e) => Err(e.to_string()),
    }
}

fn rasterize(svg: &str, scale: f32) -> Result<Drawing, String> {
    let mut options = usvg::Options { fontdb: fonts(), ..Default::default() };
    // A note can come from anyone. Its diagram must not read files of this computer.
    options.image_href_resolver = usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _| None), resolve_string: Box::new(|_, _| None) };
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| e.to_string())?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    let k = scale.max(1.0).min(MAX_SIDE / w.max(h));
    let mut pixels = tiny_skia::Pixmap::new((w * k).ceil() as u32, (h * k).ceil() as u32).ok_or("the diagram has no size")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pixels.as_mut());
    let px = [pixels.width(), pixels.height()];
    // tiny-skia keeps premultiplied alpha; the cache takes straight alpha.
    let rgba = pixels.pixels().iter().flat_map(|p| {
        let c = p.demultiply();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }).collect();
    Ok(Drawing { rgba, px, size: [w, h] })
}

/// Lays out and draws `source`. An error says what is wrong with it.
pub fn draw(source: &str, colors: &Colors, scale: f32) -> Result<Drawing, String> {
    if source.trim().is_empty() {
        return Err("the diagram is empty".into());
    }
    if source.len() > MAX_SOURCE {
        return Err(format!("the diagram is longer than {MAX_SOURCE} bytes"));
    }
    // A bug in the layout of one diagram must not end the thread that draws them all.
    std::panic::catch_unwind(|| rasterize(&to_svg(source, colors)?, scale)).unwrap_or_else(|_| Err("the diagram could not be drawn".into()))
}

/// A diagram in the preview.
#[derive(Clone)]
pub enum Diagram {
    Drawing,
    Ready(rune::Image, [f32; 2]),
    Failed(String),
}

/// Source, colours and the screen's scale, in hundredths.
type Key = (String, Colors, u32);
type Done = Arc<Mutex<Vec<(Key, Result<Drawing, String>)>>>;

/// The diagrams of the preview, each drawn once.
#[derive(Default)]
pub struct Diagrams {
    jobs: Option<Sender<Key>>,
    done: Done,
    kept: RefCell<HashMap<Key, Diagram>>,
    /// A diagram arrived since the last poll.
    changed: Cell<bool>,
}

impl Diagrams {
    pub fn start(&mut self, waker: rune::Waker) {
        let (tx, rx) = channel::<Key>();
        let done = self.done.clone();
        let spawned = std::thread::Builder::new().name("mark-mermaid".into()).spawn(move || {
            while let Ok(key) = rx.recv() {
                let result = draw(&key.0, &key.1, key.2 as f32 / 100.0);
                done.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((key, result));
                waker();
            }
        });
        self.jobs = spawned.ok().map(|_| tx);
    }

    /// Takes in the diagrams drawn since the last call. True when there are some, so the view
    /// runs again.
    pub fn poll(&self, cache: Option<&Arc<rune::ImageCache>>) -> bool {
        let done = std::mem::take(&mut *self.done.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for (key, result) in done {
            let diagram = match (result, cache) {
                (Ok(d), Some(cache)) => Diagram::Ready(cache.rgba(d.px[0], d.px[1], d.rgba), d.size),
                (Ok(_), None) => Diagram::Failed("no image cache".into()),
                (Err(e), _) => Diagram::Failed(e),
            };
            self.kept.borrow_mut().insert(key, diagram);
            self.changed.set(true);
        }
        self.changed.take()
    }

    /// The diagram of `source`, asked for on the first call.
    pub fn get(&self, source: &str, colors: Colors, scale: f32) -> Diagram {
        let key = (source.to_string(), colors, (scale * 100.0).round() as u32);
        let mut kept = self.kept.borrow_mut();
        if let Some(d) = kept.get(&key) {
            return d.clone();
        }
        // Each edit of a diagram and each theme makes another. Old ones go, but not the ones
        // still being drawn, which would be asked for again.
        if kept.len() >= KEPT {
            kept.retain(|_, d| matches!(d, Diagram::Drawing));
        }
        kept.insert(key.clone(), Diagram::Drawing);
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(key);
        }
        Diagram::Drawing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors() -> Colors {
        Colors::of(crate::theme::pal(false))
    }

    #[test]
    fn common_diagrams_draw_with_their_labels() {
        for source in [
            "flowchart TD\n  A[Start] --> B{Ready?}\n  B -- Yes --> C[(Store)]",
            "sequenceDiagram\n  A->>B: Hello\n  B-->>A: Hi",
            "classDiagram\n  class Note { +String name }",
            "stateDiagram-v2\n  [*] --> Idle",
            "erDiagram\n  A ||--o{ B : has",
            "gantt\n  dateFormat YYYY-MM-DD\n  Work :2026-01-01, 3d",
            "pie\n  \"A\" : 60\n  \"B\" : 40",
        ] {
            let svg = to_svg(source, &colors()).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert!(svg.contains("<text") && !svg.contains("<foreignObject"), "{source}: labels are SVG text");
            let d = draw(source, &colors(), 2.0).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert!(d.size[0] > 20.0 && d.size[1] > 20.0, "{source}");
            assert_eq!(d.rgba.len(), (d.px[0] * d.px[1] * 4) as usize, "{source}");
            assert!(d.rgba.chunks(4).any(|p| p[3] > 0), "{source}: something is drawn");
        }
    }

    #[test]
    fn a_broken_or_huge_diagram_says_why() {
        assert!(draw("flowchart TD\n  A[open --> B", &colors(), 1.0).err().unwrap().contains(']'));
        assert!(draw("not a diagram", &colors(), 1.0).is_err());
        assert!(draw("", &colors(), 1.0).is_err());
        assert!(draw(&"x".repeat(MAX_SOURCE + 1), &colors(), 1.0).is_err());
    }

    /// An SVG can name a file to show. A diagram's must not read it.
    #[test]
    fn a_drawing_reads_no_files() {
        let other = std::env::temp_dir().join(format!("mark-mermaid-{}.svg", std::process::id()));
        std::fs::write(&other, r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>"#).unwrap();
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="{}" width="10" height="10"/></svg>"#, other.display());
        let drawn = rasterize(&svg, 1.0).unwrap();
        assert!(drawn.rgba.chunks(4).all(|p| p[3] == 0), "the file stays unread");
        let _ = std::fs::remove_file(other);
    }

    /// The PNG round trip that the RGBA hand-off replaces: `cargo test --release bench_ -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bench_diagram_hand_off() {
        let source = "flowchart TD\n".to_string() + &(0..40).map(|i| format!("  N{i}[Step {i}] --> N{}[Step {}]\n", i + 1, i + 1)).collect::<String>();
        let svg = to_svg(&source, &colors()).unwrap();
        let t = std::time::Instant::now();
        let d = rasterize(&svg, 2.0).unwrap();
        let rgba_ms = t.elapsed().as_secs_f64() * 1e3;
        let pixmap = tiny_skia::Pixmap::from_vec(
            d.rgba.clone(),
            tiny_skia::IntSize::from_wh(d.px[0], d.px[1]).unwrap(),
        )
        .unwrap();
        let t = std::time::Instant::now();
        let png = pixmap.encode_png().unwrap();
        let encode_ms = t.elapsed().as_secs_f64() * 1e3;
        let t = std::time::Instant::now();
        let _ = tiny_skia::Pixmap::decode_png(&png).unwrap();
        let decode_ms = t.elapsed().as_secs_f64() * 1e3;
        println!("diagram {}x{} px: raster+RGBA {rgba_ms:.1} ms; PNG encode {encode_ms:.1} ms + decode {decode_ms:.1} ms saved", d.px[0], d.px[1]);
    }

    #[test]
    fn the_theme_colours_the_diagram() {
        let dark = Colors::of(crate::theme::pal(true));
        assert_ne!(dark, colors());
        let svg = to_svg("flowchart LR\n  A --> B", &dark).unwrap();
        assert!(svg.to_lowercase().contains(&dark.node), "nodes take the theme's fill");
    }
}
