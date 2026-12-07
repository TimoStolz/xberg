//! Experiment switch: `XBERG_RASTER_PDFIUM=1` takes the page rasters of the three native raster
//! producers (the layout page raster, the OCR page raster and the PNG page render) from pdfium
//! instead of `xberg_native_pdf`.
//!
//! The native renderer draws some embedded Type-1 LaTeX fonts with the wrong glyphs; pdfium
//! renders the same pages correctly. This module lets the rest of the pipeline run unchanged
//! on pdfium's pixels so the two rasterizers can be A/B tested end to end.
//!
//! Render budget: before pdfium allocates anything, the page is admitted by
//! [`xberg_native_pdf::rendering::admit_png_render_dpi`], the same decision the native render
//! makes under `security_limits.max_content_size`. The page renders at the admitted DPI, which
//! is returned so the callers' clamp reporting stays in force, or is refused with the native
//! error. The native charge (12 bytes per pixel plus sidecar planes) covers this path's peak of
//! pdfium's 4-byte bitmap, its copy and the RGB raster (11 bytes per pixel).
//!
//! Pixel geometry mirrors `xberg_native_pdf`: the page is the normalised MediaBox in display
//! orientation (`/Rotate` applied), `width_px = ceil(w_pt * dpi / 72)`, `height_px` likewise. The
//! bitmap is requested at exactly those dimensions so layout boxes project back to points
//! identically. Pdfium's own page size is the CropBox, so the CropBox is reset to the MediaBox
//! before rendering when the two differ.
//!
//! Glyph evidence is unavailable on this path: pdfium substitutes missing or broken fonts itself
//! and its public API reports neither the substitution nor a missing glyph. Pdfium rasters
//! therefore carry no glyph-drop warnings and report no Type0 ink loss.
//!
//! Fallbacks to the native renderer, each announced with one deduplicated processing warning per
//! extraction: the pdfium library cannot be bound (the bind outcome is cached for the process),
//! or the document needs a password. The passwords the native document was authenticated with
//! are not reachable from the raster producers, so pdfium cannot open such a document; it fails
//! the same way on every page, at the cost of the document load every page pays anyway.
//!
//! Pdfium is process-global and single-threaded: the document load, the render and the drop
//! all happen under the pdfium engine's operation lock. The document is loaded once per page
//! and producer, because the engine keeps the lock for a document's whole lifetime and a
//! document held across pages would serialise every other pdfium user behind one extraction.
//! The lock wait is not cancellable: the raster producers carry no cancellation token.

use std::sync::{Once, OnceLock, PoisonError};

use pdfium_render::prelude::*;
use xberg_native_pdf::rendering::{ImageFormat, RenderedImage, Rgb8Raster};

use crate::core::diagnostics::warning;
use crate::extractors::pdf::pdfium_engine::{PDFIUM_OPERATION_LOCK, bind_once, is_password_error};
use crate::pdf::render::{PDF_RENDER_WARNING_SOURCE, record_render_warning};

/// Whether `XBERG_RASTER_PDFIUM` is set to anything but `0`. Read once per process.
pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("XBERG_RASTER_PDFIUM").is_some_and(|value| value != "0"))
}

/// A page raster type the pdfium bridge can produce from RGB8 pixels.
pub(crate) trait FromPdfiumPixels: Sized {
    /// Build the raster from `raster`'s row-major RGB8 pixels, top-left origin, encoding if needed.
    fn from_rgb8(raster: Rgb8Raster) -> Result<Self, xberg_native_pdf::Error>;
}

impl FromPdfiumPixels for Rgb8Raster {
    fn from_rgb8(raster: Rgb8Raster) -> Result<Self, xberg_native_pdf::Error> {
        Ok(raster)
    }
}

impl FromPdfiumPixels for RenderedImage {
    fn from_rgb8(raster: Rgb8Raster) -> Result<Self, xberg_native_pdf::Error> {
        let (width, height) = (raster.width, raster.height);
        let image = image::RgbImage::from_raw(width, height, raster.data).ok_or_else(|| {
            xberg_native_pdf::Error::InvalidPdf(format!("pdfium raster does not hold {width}x{height} RGB pixels"))
        })?;
        let mut data = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut data), image::ImageFormat::Png)
            .map_err(|error| {
                xberg_native_pdf::Error::InvalidPdf(format!("pdfium raster PNG encode failed: {error}"))
            })?;
        Ok(RenderedImage {
            data,
            width,
            height,
            format: ImageFormat::Png,
        })
    }
}

/// Render `page_index` of `doc` with pdfium into `T`, returning the raster and its DPI.
///
/// With `max_working_bytes`, the page is first admitted against the native render budget: the
/// DPI drops from `dpi` towards `minimum_dpi` until the working set fits, and a page that does
/// not fit even at the floor is refused with the native error. Without it, `dpi` is used as is
/// and `minimum_dpi` is ignored, like the unbudgeted native render.
///
/// `Ok(None)` means the page must be rendered natively: pdfium is not loadable, or the document
/// needs a password. Both are announced through one processing warning per extraction. Every
/// other failure maps to [`xberg_native_pdf::Error::InvalidPdf`], the variant the native render
/// guards already use, so callers keep their render-failure handling.
pub(crate) fn render_page<T: FromPdfiumPixels>(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    dpi: u32,
    minimum_dpi: u32,
    max_working_bytes: Option<usize>,
) -> Result<Option<(T, u32)>, xberg_native_pdf::Error> {
    announce();
    if !pdfium_bound() {
        return Ok(None);
    }
    let dpi = match max_working_bytes {
        Some(limit) => xberg_native_pdf::rendering::admit_png_render_dpi(doc, page_index, dpi, minimum_dpi, limit)?.0,
        None => dpi,
    };
    let canvas = native_canvas(doc, page_index, dpi)?;
    let Some(raster) = render_rgb8(doc, page_index, &canvas)? else {
        record_render_warning(warning(
            PDF_RENDER_WARNING_SOURCE,
            "XBERG_RASTER_PDFIUM is set but pdfium cannot open this password-protected PDF without its \
             password; page rasters were rendered by the native renderer",
        ));
        return Ok(None);
    };
    tracing::debug!(
        page = page_index + 1,
        dpi,
        width = raster.width,
        height = raster.height,
        "pdfium page raster"
    );
    T::from_rgb8(raster).map(|raster| Some((raster, dpi)))
}

fn invalid(page_index: usize, message: impl std::fmt::Display) -> xberg_native_pdf::Error {
    xberg_native_pdf::Error::InvalidPdf(format!("pdfium raster for page {}: {message}", page_index + 1))
}

fn announce() {
    static ANNOUNCED: Once = Once::new();
    ANNOUNCED.call_once(|| {
        tracing::info!(
            "XBERG_RASTER_PDFIUM set: layout, OCR and PNG page rasters come from pdfium; \
             they carry no glyph-drop evidence"
        );
    });
}

/// Whether the pdfium library is bound. A bind failure is cached for the process by
/// [`bind_once`]; it is logged once and recorded once per extraction, and the caller falls back
/// to the native renderer instead of failing every page as a bad document.
fn pdfium_bound() -> bool {
    let Err(error) = bind_once() else {
        return true;
    };
    static WARNED: Once = Once::new();
    WARNED.call_once(|| {
        tracing::warn!(
            %error,
            "XBERG_RASTER_PDFIUM set but pdfium could not be bound; page rasters come from the native renderer"
        );
    });
    // The bind error names library paths, so it stays in the log. ~keep
    record_render_warning(warning(
        PDF_RENDER_WARNING_SOURCE,
        "XBERG_RASTER_PDFIUM is set but the pdfium library could not be loaded; page rasters were \
         rendered by the native renderer",
    ));
    false
}

/// A box as `(llx, lly, urx, ury)` with `ll <= ur`, whichever corners the PDF wrote. The
/// native `Rect` constructors normalise already; this keeps the canvas independent of that.
fn normalised(rect: xberg_native_pdf::geometry::Rect) -> (f32, f32, f32, f32) {
    let (x0, x1) = (rect.x, rect.x + rect.width);
    let (y0, y1) = (rect.y, rect.y + rect.height);
    (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1))
}

/// The native renderer's canvas for this page: the normalised MediaBox in display orientation,
/// ceil'd, plus the CropBox reset pdfium needs to render that box.
fn native_canvas(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    dpi: u32,
) -> Result<Canvas, xberg_native_pdf::Error> {
    let info = doc.get_page_info(page_index)?;
    let media = normalised(info.media_box);
    let (llx, lly, urx, ury) = media;
    let rotated = matches!(info.rotation.rem_euclid(360), 90 | 270);
    let (w_pt, h_pt) = if rotated {
        (ury - lly, urx - llx)
    } else {
        (urx - llx, ury - lly)
    };
    let (width, height) = canvas_px(w_pt, h_pt, dpi);
    let pixels = |extent: u32| Pixels::try_from(extent).ok().filter(|&extent| extent > 0);
    let (Some(width_px), Some(height_px)) = (pixels(width), pixels(height)) else {
        return Err(invalid(
            page_index,
            format!("degenerate canvas {width}x{height} at {dpi} dpi"),
        ));
    };
    // Pdfium's page box is the CropBox; reset it to the MediaBox when the two differ.
    let reset = info.crop_box.is_some_and(|crop| {
        let (c0, c1, c2, c3) = normalised(crop);
        [c0 - llx, c1 - lly, c2 - urx, c3 - ury]
            .iter()
            .any(|delta| delta.abs() > 0.01)
    });
    Ok(Canvas {
        width,
        height,
        width_px,
        height_px,
        crop_reset: reset.then_some(media),
    })
}

/// `xberg_native_pdf`'s raster size for `w_pt` x `h_pt` points at `dpi` without a scale override
/// (`raster_budget::raster_dimensions`): `ceil(pt * dpi / 72)` per axis, in `f32` like the native
/// path, with the same saturating float-to-integer conversion.
fn canvas_px(w_pt: f32, h_pt: f32, dpi: u32) -> (u32, u32) {
    let scale = dpi as f32 / 72.0;
    ((w_pt * scale).ceil() as u32, (h_pt * scale).ceil() as u32)
}

/// The bitmap pdfium is asked to render for one page: the native raster size, and the CropBox to
/// force first so pdfium's page box equals the native one.
struct Canvas {
    width: u32,
    height: u32,
    /// `width` as pdfium's pixel type, checked non-zero and in range.
    width_px: Pixels,
    /// `height` as pdfium's pixel type, checked non-zero and in range.
    height_px: Pixels,
    /// `(llx, lly, urx, ury)` to force as CropBox, when pdfium's page box would differ from the
    /// normalised MediaBox.
    crop_reset: Option<(f32, f32, f32, f32)>,
}

/// Render the page with pdfium and pack it as RGB8. `Ok(None)` when pdfium needs a password to
/// open the document.
fn render_rgb8(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    canvas: &Canvas,
) -> Result<Option<Rgb8Raster>, xberg_native_pdf::Error> {
    let rgbx = {
        let _guard = PDFIUM_OPERATION_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        render_rgbx(doc, page_index, canvas)?
    };
    let Some(rgbx) = rgbx else {
        return Ok(None);
    };
    let pixels = (canvas.width as usize) * (canvas.height as usize);
    if rgbx.len() != pixels * 4 {
        return Err(invalid(
            page_index,
            format!(
                "bitmap holds {} bytes, wanted {}x{} RGBx pixels",
                rgbx.len(),
                canvas.width,
                canvas.height
            ),
        ));
    }
    let mut data = Vec::with_capacity(pixels * 3);
    for &[red, green, blue, _] in rgbx.as_chunks::<4>().0 {
        data.extend_from_slice(&[red, green, blue]);
    }
    Ok(Some(Rgb8Raster {
        width: canvas.width,
        height: canvas.height,
        data,
    }))
}

/// The pdfium calls of one page render: load, CropBox reset, render, copy out the bitmap. The
/// bitmap is BGRx with pdfium's reverse-byte-order flag, so its bytes are R, G, B, unused. The
/// caller holds the operation lock; every pdfium handle is dropped before this returns.
fn render_rgbx(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    canvas: &Canvas,
) -> Result<Option<Vec<u8>>, xberg_native_pdf::Error> {
    let pdfium = Pdfium;
    let document = match pdfium.load_pdf_from_byte_slice(doc.source_bytes.as_ref(), None) {
        Ok(document) => document,
        Err(error) if is_password_error(&error) => return Ok(None),
        Err(error) => return Err(invalid(page_index, format!("load failed: {error:?}"))),
    };
    let index = PdfPageIndex::try_from(page_index).map_err(|_| invalid(page_index, "page index out of range"))?;
    let mut page = document
        .pages()
        .get(index)
        .map_err(|error| invalid(page_index, format!("page load failed: {error:?}")))?;
    if let Some((llx, lly, urx, ury)) = canvas.crop_reset
        && let Err(error) = page.boundaries_mut().set_crop(PdfRect::new(
            PdfPoints::new(lly),
            PdfPoints::new(llx),
            PdfPoints::new(ury),
            PdfPoints::new(urx),
        ))
    {
        tracing::warn!(
            page = page_index + 1,
            ?error,
            "pdfium raster: could not reset the CropBox to the MediaBox"
        );
    }
    let config = PdfRenderConfig::new()
        .set_fixed_size(canvas.width_px, canvas.height_px)
        .set_format(PdfBitmapFormat::BGRx)
        .set_reverse_byte_order(true)
        .clear_before_rendering(true)
        .set_clear_color(PdfColor::WHITE)
        .render_annotations(true)
        .render_form_data(true);
    let bitmap = page
        .render_with_config(&config)
        .map_err(|error| invalid(page_index, format!("render failed: {error:?}")))?;
    let size = (bitmap.width(), bitmap.height());
    if size != (canvas.width_px, canvas.height_px) {
        return Err(invalid(
            page_index,
            format!(
                "unexpected bitmap {}x{}, wanted {}x{}",
                size.0, size.1, canvas.width, canvas.height
            ),
        ));
    }
    Ok(Some(bitmap.as_raw_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF with the given `/MediaBox`, `/Rotate`, optional `/CropBox` and content.
    fn one_page_pdf(media_box: [f32; 4], rotate: i32, crop: Option<[f32; 4]>, content: &str) -> Vec<u8> {
        let [llx, lly, urx, ury] = media_box;
        let crop = crop
            .map(|[llx, lly, urx, ury]| format!(" /CropBox [{llx} {lly} {urx} {ury}]"))
            .unwrap_or_default();
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [{llx} {lly} {urx} {ury}]{crop} /Rotate {rotate} /Resources << >> /Contents 4 0 R >>"
            ),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        ];
        assemble(&objects)
    }

    /// A PDF file of `objects`, numbered from 1, with object 1 as the catalog.
    fn assemble(objects: &[String]) -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, body) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", index + 1).as_bytes());
        }
        let xref = pdf.len();
        let size = objects.len() + 1;
        pdf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
        );
        pdf
    }

    /// A black rectangle filled over (20, 20)-(80, 60) in user space.
    const BLACK_RECT: &str = "0 0 0 rg 20 20 60 40 re f\n";

    fn open(pdf: Vec<u8>) -> xberg_native_pdf::PdfDocument {
        xberg_native_pdf::PdfDocument::from_bytes(pdf).expect("fixture must open")
    }

    fn pixel(raster: &Rgb8Raster, x: u32, y: u32) -> [u8; 3] {
        let at = ((y * raster.width + x) * 3) as usize;
        [raster.data[at], raster.data[at + 1], raster.data[at + 2]]
    }

    /// The native raster of the page, unbudgeted in practice, for cross-checking pdfium's pixels.
    fn native_raster(doc: &xberg_native_pdf::PdfDocument, dpi: u32) -> Rgb8Raster {
        xberg_native_pdf::rendering::render_rgb8_page_with_dpi_budget(doc, 0, dpi, dpi, 1 << 32)
            .expect("native render")
            .0
    }

    /// Whether the pdfium tests can run. A missing library skips them, unless
    /// `XBERG_REQUIRE_PDFIUM` is set (the convention of `extractors/pdf/tests.rs`): then a
    /// missing library fails the test instead of letting it pass without running.
    fn pdfium_or_skip() -> bool {
        let require_pdfium = matches!(
            std::env::var("XBERG_REQUIRE_PDFIUM").as_deref(),
            Ok("1" | "true" | "yes")
        );
        match bind_once() {
            Ok(()) => true,
            Err(error) => {
                assert!(
                    !require_pdfium,
                    "XBERG_REQUIRE_PDFIUM is set, so libpdfium must be loadable, but binding failed: {error:?}"
                );
                eprintln!("skipped: libpdfium not loadable; set PDFIUM_DYNAMIC_LIB_PATH to its directory");
                false
            }
        }
    }

    fn render_unbudgeted<T: FromPdfiumPixels>(doc: &xberg_native_pdf::PdfDocument, dpi: u32) -> T {
        let (raster, rendered_dpi) = render_page::<T>(doc, 0, dpi, dpi, None)
            .expect("pdfium render")
            .expect("pdfium must render, not fall back");
        assert_eq!(rendered_dpi, dpi);
        raster
    }

    /// The per-input page limit (`open_page_prefix`) bounds the pdfium path too: a page past the
    /// limit is refused by the native document before pdfium is touched, and pdfium's own page
    /// count is never consulted.
    #[test]
    fn pages_past_the_page_limit_are_not_rendered() {
        let content = BLACK_RECT;
        let page = |contents: u32| {
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 80] /Resources << >> /Contents {contents} 0 R >>")
        };
        let stream = format!("<< /Length {} >>\nstream\n{content}endstream", content.len());
        let pdf = assemble(&[
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
            page(5),
            page(5),
            stream,
        ]);
        // What `crate::pdf::native::open_page_prefix(pdf, Some(1))` does; that helper is
        // compiled only with the OCR and layout features. ~keep
        let mut doc = open(pdf);
        doc.limit_pages(1).expect("fixture has two pages");
        for budget in [None, Some(1 << 28)] {
            let error = render_page::<Rgb8Raster>(&doc, 1, 72, 72, budget).expect_err("page 2 is past the limit");
            assert!(error.to_string().contains("exceeds extraction range"), "{error}");
        }
        if !pdfium_or_skip() {
            return;
        }
        let (raster, _) = render_page::<Rgb8Raster>(&doc, 0, 72, 72, Some(1 << 28))
            .expect("page 1 is inside the limit")
            .expect("pdfium renders");
        assert_eq!((raster.width, raster.height), (100, 80));
    }

    #[test]
    fn canvas_px_rounds_fractional_points_up_like_the_native_renderer() {
        assert_eq!(canvas_px(612.0, 792.0, 72), (612, 792));
        assert_eq!(canvas_px(612.0, 792.0, 150), (1275, 1650));
        // 595.28 * 150 / 72 = 1240.17, 841.89 * 150 / 72 = 1753.94
        assert_eq!(canvas_px(595.28, 841.89, 150), (1241, 1754));
        // 100.4 * 96 / 72 = 133.87, 50.6 * 96 / 72 = 67.47
        assert_eq!(canvas_px(100.4, 50.6, 96), (134, 68));
    }

    /// The canvas the pdfium bridge requests equals the raster the native path renders, for
    /// fractional MediaBoxes, quarter turns, an inverted MediaBox and a CropBox the native renderer
    /// ignores.
    #[test]
    fn native_canvas_equals_the_native_raster_size() {
        // (MediaBox, /Rotate, /CropBox, dpi, CropBox reset expected)
        let cases = [
            ([0.0, 0.0, 612.0, 792.0], 0, None, 72, false),
            ([0.0, 0.0, 595.28, 841.89], 0, None, 150, false),
            ([0.0, 0.0, 100.4, 50.6], 0, None, 96, false),
            ([0.0, 0.0, 100.4, 50.6], 90, None, 200, false),
            ([0.0, 0.0, 99.99, 33.33], 270, None, 72, false),
            ([0.0, 0.0, 41.95, 59.53], 0, None, 300, false),
            ([0.0, 0.0, 100.0, 80.0], 0, Some([10.0, 10.0, 90.0, 70.0]), 144, true),
            ([0.0, 0.0, 100.0, 80.0], 0, Some([100.0, 80.0, 0.0, 0.0]), 144, false),
            ([612.0, 792.0, 0.0, 0.0], 0, None, 72, false),
            ([612.0, 792.0, 0.0, 0.0], 90, None, 150, false),
            ([612.0, 792.0, 0.0, 0.0], 0, Some([0.0, 0.0, 612.0, 792.0]), 72, false),
        ];
        for (media_box, rotate, crop, dpi, reset) in cases {
            let label = format!("{media_box:?}, /Rotate {rotate}, crop {crop:?}, {dpi} dpi");
            let doc = open(one_page_pdf(media_box, rotate, crop, BLACK_RECT));
            let canvas = native_canvas(&doc, 0, dpi).unwrap_or_else(|error| panic!("{label}: {error}"));
            let (raster, rendered_dpi) =
                xberg_native_pdf::rendering::render_rgb8_page_with_dpi_budget(&doc, 0, dpi, dpi, 1 << 32)
                    .unwrap_or_else(|error| panic!("{label}: native render failed: {error}"));
            assert_eq!(rendered_dpi, dpi, "{label}");
            assert_eq!((canvas.width, canvas.height), (raster.width, raster.height), "{label}");
            assert_eq!(canvas.crop_reset.is_some(), reset, "{label}");
        }
    }

    /// An inverted MediaBox (`[612 792 0 0]`) is the same page as `[0 0 612 792]`.
    #[test]
    fn an_inverted_media_box_is_normalised() {
        let doc = open(one_page_pdf([612.0, 792.0, 0.0, 0.0], 0, None, BLACK_RECT));
        let canvas = native_canvas(&doc, 0, 72).expect("an inverted MediaBox is a valid page");
        assert_eq!((canvas.width, canvas.height), (612, 792));
        assert_eq!(canvas.crop_reset, None);
        if !pdfium_or_skip() {
            return;
        }
        let raster: Rgb8Raster = render_unbudgeted(&doc, 72);
        let native = native_raster(&doc, 72);
        // y down from the 792 pt top: (50, 40) pt is inside the rectangle, (10, 40) pt left of it.
        for (x, y, inside) in [(50, 752, true), (10, 752, false)] {
            let expected = if inside { [0, 0, 0] } else { [255, 255, 255] };
            assert_eq!(pixel(&raster, x, y), expected, "pdfium at ({x}, {y})");
            assert_eq!(pixel(&native, x, y), expected, "native at ({x}, {y})");
        }
    }

    #[test]
    fn pdfium_renders_the_native_canvas_with_the_crop_box_reset_to_the_media_box() {
        if !pdfium_or_skip() {
            return;
        }
        let doc = open(one_page_pdf(
            [0.0, 0.0, 100.0, 80.0],
            0,
            Some([10.0, 10.0, 90.0, 70.0]),
            BLACK_RECT,
        ));
        let raster: Rgb8Raster = render_unbudgeted(&doc, 144);
        assert_eq!((raster.width, raster.height), (200, 160));
        assert_eq!(raster.data.len(), 200 * 160 * 3);
        // 2 px per point, y down from the 80 pt top: (25, 40) pt is inside the rectangle.
        assert!(
            pixel(&raster, 50, 80).iter().all(|&channel| channel < 64),
            "inside: {:?}",
            pixel(&raster, 50, 80)
        );
        // (15, 40) pt is left of it. Had pdfium kept the CropBox, the canvas would stretch the
        // crop over 200 px and this pixel would land at (22, 40) pt, inside the rectangle.
        assert_eq!(pixel(&raster, 30, 80), [255, 255, 255], "outside");

        let png: RenderedImage = render_unbudgeted(&doc, 144);
        assert_eq!((png.width, png.height, png.format), (200, 160, ImageFormat::Png));
        assert!(png.data.starts_with(b"\x89PNG"));
    }

    /// Pdfium's bitmap byte order depends on a render flag; the raster must come out as RGB, in
    /// the PNG too.
    #[test]
    fn pdfium_rasters_keep_the_rgb_channel_order() {
        if !pdfium_or_skip() {
            return;
        }
        let doc = open(one_page_pdf(
            [0.0, 0.0, 100.0, 80.0],
            0,
            None,
            "0.8 0.4 0.1 rg 20 20 60 40 re f\n",
        ));
        let expected = [204, 102, 26];
        let close = |actual: [u8; 3]| actual.iter().zip(expected).all(|(&a, e)| a.abs_diff(e) <= 2);
        let raster: Rgb8Raster = render_unbudgeted(&doc, 72);
        assert!(
            close(pixel(&raster, 50, 40)),
            "RGB raster: {:?}",
            pixel(&raster, 50, 40)
        );
        let png: RenderedImage = render_unbudgeted(&doc, 72);
        let decoded = image::load_from_memory(&png.data).expect("PNG decodes").into_rgb8();
        assert!(
            close(decoded.get_pixel(50, 40).0),
            "PNG: {:?}",
            decoded.get_pixel(50, 40).0
        );
    }

    /// `/Rotate 90` turns the page clockwise: user (x, y) lands at device (y, x) on the 80 x 100
    /// canvas of a 100 x 80 pt page, in pdfium's raster as in the native one.
    #[test]
    fn pdfium_rasters_turn_a_rotate_90_page_like_the_native_renderer() {
        if !pdfium_or_skip() {
            return;
        }
        // A wide, short bar near the lower-left corner: x 10..50, y 10..20 pt.
        let doc = open(one_page_pdf(
            [0.0, 0.0, 100.0, 80.0],
            90,
            None,
            "0 0 0 rg 10 10 40 10 re f\n",
        ));
        let raster: Rgb8Raster = render_unbudgeted(&doc, 72);
        let native = native_raster(&doc, 72);
        assert_eq!((raster.width, raster.height), (80, 100));
        assert_eq!((native.width, native.height), (80, 100));
        // Turned, the bar stands upright at the top left: x 10..20, y 10..50 px.
        for (x, y, inside) in [(15, 40, true), (15, 12, true), (40, 15, false), (15, 70, false)] {
            let expected = if inside { [0, 0, 0] } else { [255, 255, 255] };
            assert_eq!(pixel(&native, x, y), expected, "native at ({x}, {y})");
            assert_eq!(pixel(&raster, x, y), expected, "pdfium at ({x}, {y})");
        }
    }

    /// The pdfium raster is admitted against the native budget: clamped to the native DPI and
    /// size, or refused with the native error.
    #[test]
    fn pdfium_rasters_are_admitted_against_the_native_render_budget() {
        if !pdfium_or_skip() {
            return;
        }
        let doc = open(one_page_pdf([0.0, 0.0, 612.0, 792.0], 0, None, BLACK_RECT));
        let limit = 64 << 20;
        let (native, native_dpi) =
            xberg_native_pdf::rendering::render_rgb8_page_with_dpi_budget(&doc, 0, 400, 72, limit).expect("native");
        assert!(native_dpi < 400, "the fixture must be clamped");
        let (raster, dpi) = render_page::<Rgb8Raster>(&doc, 0, 400, 72, Some(limit))
            .expect("admitted")
            .expect("pdfium renders");
        assert_eq!(dpi, native_dpi);
        assert_eq!((raster.width, raster.height), (native.width, native.height));

        let native_error = xberg_native_pdf::rendering::render_rgb8_page_with_dpi_budget(&doc, 0, 300, 200, 1 << 20)
            .expect_err("refused natively");
        let error = render_page::<Rgb8Raster>(&doc, 0, 300, 200, Some(1 << 20)).expect_err("refused");
        assert_eq!(error.to_string(), native_error.to_string());
    }

    /// A user-password PDF the native document was authenticated for falls back to the native
    /// renderer with one warning, instead of failing every page.
    #[test]
    fn a_password_protected_pdf_falls_back_to_the_native_renderer_with_one_warning() {
        if !pdfium_or_skip() {
            return;
        }
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pdf/encrypted_needs_password.pdf");
        let doc = open(std::fs::read(&path).unwrap_or_else(|error| panic!("read {path:?}: {error}")));
        assert!(doc.authenticate(b"secret").expect("authenticate"), "fixture password");
        let _ = crate::pdf::render::take_xberg_native_pdf_render_warnings();
        for _ in 0..2 {
            let outcome = render_page::<Rgb8Raster>(&doc, 0, 72, 72, Some(1 << 28)).expect("no page failure");
            assert!(
                outcome.is_none(),
                "pdfium has no password, the page must render natively"
            );
        }
        let warnings = crate::pdf::render::take_xberg_native_pdf_render_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].message.contains("password-protected"), "{warnings:?}");
    }
}
