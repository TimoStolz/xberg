//! Experiment switch: `XBERG_RASTER_PDFIUM=1` takes every page raster the native extraction
//! path uses (layout detection, OCR, formula crops) from pdfium instead of `xberg_native_pdf`.
//!
//! The native renderer draws some embedded Type-1 LaTeX fonts with the wrong glyphs; pdfium
//! renders the same pages correctly. This module lets the rest of the pipeline run unchanged
//! on pdfium's pixels so the two rasterizers can be A/B tested end to end.
//!
//! Pixel geometry mirrors `xberg_native_pdf`: the page is the MediaBox in display orientation
//! (`/Rotate` applied), `width_px = ceil(w_pt * dpi / 72)`, `height_px` likewise. The bitmap is
//! requested at exactly those dimensions so layout boxes project back to points identically.
//! Pdfium's own page size is the CropBox, so the CropBox is reset to the MediaBox before
//! rendering when the two differ.
//!
//! Pdfium is process-global and single-threaded: the document load, the render and the drop
//! all happen under the pdfium engine's operation lock.

use std::sync::Once;

use pdfium_render::prelude::*;
use xberg_native_pdf::rendering::{ImageFormat, RenderedImage, Rgb8Raster};

use crate::extractors::pdf::pdfium_engine::{PDFIUM_OPERATION_LOCK, bind_once};

/// Whether `XBERG_RASTER_PDFIUM` is set to anything but `0`.
pub(crate) fn enabled() -> bool {
    std::env::var_os("XBERG_RASTER_PDFIUM").is_some_and(|value| value != "0")
}

/// A page raster type the pdfium bridge can produce from RGB8 pixels.
pub(crate) trait FromPdfiumPixels: Sized {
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

/// Render `page_index` of `doc` with pdfium at `dpi` into `T`.
///
/// Every failure (library binding, document load, page load, render, pixel conversion) maps to
/// [`xberg_native_pdf::Error::InvalidPdf`], the variant the native render guards already use, so
/// callers keep their render-failure handling.
pub(crate) fn render_page<T: FromPdfiumPixels>(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    dpi: u32,
) -> Result<T, xberg_native_pdf::Error> {
    render_rgb8(doc, page_index, dpi).and_then(T::from_rgb8)
}

fn invalid(page_index: usize, message: impl std::fmt::Display) -> xberg_native_pdf::Error {
    xberg_native_pdf::Error::InvalidPdf(format!("pdfium raster for page {}: {message}", page_index + 1))
}

fn announce() {
    static ANNOUNCED: Once = Once::new();
    ANNOUNCED.call_once(|| {
        tracing::info!("XBERG_RASTER_PDFIUM set: page rasters for layout, OCR and formula crops come from pdfium");
    });
}

/// The native renderer's canvas size for this page: MediaBox in display orientation, ceil'd.
fn native_canvas(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    dpi: u32,
) -> Result<Canvas, xberg_native_pdf::Error> {
    let info = doc.get_page_info(page_index)?;
    let media = info.media_box;
    let rotated = matches!(info.rotation.rem_euclid(360), 90 | 270);
    let (w_pt, h_pt) = if rotated {
        (media.height, media.width)
    } else {
        (media.width, media.height)
    };
    let (width, height) = canvas_px(w_pt, h_pt, dpi);
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err(invalid(
            page_index,
            format!("degenerate canvas {width}x{height} at {dpi} dpi"),
        ));
    }
    let crop_differs = info.crop_box.is_some_and(|crop| {
        (crop.x - media.x).abs() > 0.01
            || (crop.y - media.y).abs() > 0.01
            || (crop.width - media.width).abs() > 0.01
            || (crop.height - media.height).abs() > 0.01
    });
    Ok(Canvas {
        width,
        height,
        media_box: crop_differs.then_some((media.x, media.y, media.x + media.width, media.y + media.height)),
    })
}

/// `xberg_native_pdf`'s raster size for `w_pt` x `h_pt` points at `dpi` without a scale override
/// (`raster_budget::raster_dimensions`): `ceil(pt * dpi / 72)` per axis, in `f32` like the native path.
fn canvas_px(w_pt: f32, h_pt: f32, dpi: u32) -> (u32, u32) {
    let scale = dpi as f32 / 72.0;
    ((w_pt * scale).ceil() as u32, (h_pt * scale).ceil() as u32)
}

struct Canvas {
    width: u32,
    height: u32,
    /// `(llx, lly, urx, ury)` to force as CropBox when pdfium's CropBox differs from the MediaBox.
    media_box: Option<(f32, f32, f32, f32)>,
}

fn render_rgb8(
    doc: &xberg_native_pdf::PdfDocument,
    page_index: usize,
    dpi: u32,
) -> Result<Rgb8Raster, xberg_native_pdf::Error> {
    announce();
    bind_once().map_err(|error| invalid(page_index, error))?;
    let canvas = native_canvas(doc, page_index, dpi)?;

    let _guard = PDFIUM_OPERATION_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let pdfium = Pdfium;
    let document = pdfium
        .load_pdf_from_byte_slice(doc.source_bytes.as_ref(), None)
        .map_err(|error| invalid(page_index, format!("load failed: {error:?}")))?;
    let index = PdfPageIndex::try_from(page_index).map_err(|_| invalid(page_index, "page index out of range"))?;
    let mut page = document
        .pages()
        .get(index)
        .map_err(|error| invalid(page_index, format!("page load failed: {error:?}")))?;
    if let Some((llx, lly, urx, ury)) = canvas.media_box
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
        .set_fixed_size(canvas.width as Pixels, canvas.height as Pixels)
        .set_format(PdfBitmapFormat::BGRx)
        .clear_before_rendering(true)
        .set_clear_color(PdfColor::WHITE)
        .render_annotations(true)
        .render_form_data(true);
    let bitmap = page
        .render_with_config(&config)
        .map_err(|error| invalid(page_index, format!("render failed: {error:?}")))?;
    let (width, height) = (bitmap.width() as u32, bitmap.height() as u32);
    let rgba = bitmap.as_rgba_bytes();
    drop(bitmap);
    drop(page);
    drop(document);
    let expected = (width as usize) * (height as usize) * 4;
    if width != canvas.width || height != canvas.height || rgba.len() != expected {
        return Err(invalid(
            page_index,
            format!(
                "unexpected bitmap {width}x{height} ({} bytes), wanted {}x{}",
                rgba.len(),
                canvas.width,
                canvas.height
            ),
        ));
    }
    let mut data = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for pixel in rgba.as_chunks::<4>().0 {
        data.extend_from_slice(&pixel[..3]);
    }
    tracing::debug!(page = page_index + 1, dpi, width, height, "pdfium page raster");
    Ok(Rgb8Raster { width, height, data })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF of `w` x `h` points with `/Rotate`, an optional `/CropBox`, and a black
    /// rectangle filled over (20, 20)-(80, 60) in user space.
    fn one_page_pdf(w: f32, h: f32, rotate: i32, crop: Option<[f32; 4]>) -> Vec<u8> {
        let content = "0 0 0 rg 20 20 60 40 re f\n";
        let crop = crop
            .map(|[llx, lly, urx, ury]| format!(" /CropBox [{llx} {lly} {urx} {ury}]"))
            .unwrap_or_default();
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}]{crop} /Rotate {rotate} /Resources << >> /Contents 4 0 R >>"
            ),
            format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
        ];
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
    /// fractional MediaBoxes, quarter turns and a CropBox the native renderer ignores.
    #[test]
    fn native_canvas_equals_the_native_raster_size() {
        // (width pt, height pt, /Rotate, /CropBox, dpi)
        let cases = [
            (612.0, 792.0, 0, None, 72),
            (595.28, 841.89, 0, None, 150),
            (100.4, 50.6, 0, None, 96),
            (100.4, 50.6, 90, None, 200),
            (99.99, 33.33, 270, None, 72),
            (41.95, 59.53, 0, None, 300),
            (100.0, 80.0, 0, Some([10.0, 10.0, 90.0, 70.0]), 144),
        ];
        for (w, h, rotate, crop, dpi) in cases {
            let label = format!("{w}x{h} pt, /Rotate {rotate}, crop {crop:?}, {dpi} dpi");
            let doc = xberg_native_pdf::PdfDocument::from_bytes(one_page_pdf(w, h, rotate, crop))
                .unwrap_or_else(|error| panic!("{label}: fixture must open: {error}"));
            let canvas = native_canvas(&doc, 0, dpi).unwrap_or_else(|error| panic!("{label}: {error}"));
            let (raster, rendered_dpi) =
                xberg_native_pdf::rendering::render_rgb8_page_with_dpi_budget(&doc, 0, dpi, dpi, 1 << 32)
                    .unwrap_or_else(|error| panic!("{label}: native render failed: {error}"));
            assert_eq!(rendered_dpi, dpi, "{label}");
            assert_eq!((canvas.width, canvas.height), (raster.width, raster.height), "{label}");
            assert_eq!(canvas.media_box.is_some(), crop.is_some(), "{label}");
        }
    }

    /// Needs libpdfium: runs only when `PDFIUM_DYNAMIC_LIB_PATH` is set, passes trivially otherwise.
    #[test]
    fn pdfium_renders_the_native_canvas_with_the_crop_box_reset_to_the_media_box() {
        if std::env::var_os("PDFIUM_DYNAMIC_LIB_PATH").is_none() {
            eprintln!("skipped: set PDFIUM_DYNAMIC_LIB_PATH to the directory holding libpdfium");
            return;
        }
        let doc =
            xberg_native_pdf::PdfDocument::from_bytes(one_page_pdf(100.0, 80.0, 0, Some([10.0, 10.0, 90.0, 70.0])))
                .expect("fixture must open");
        let raster: Rgb8Raster = render_page(&doc, 0, 144).expect("pdfium render");
        assert_eq!((raster.width, raster.height), (200, 160));
        assert_eq!(raster.data.len(), 200 * 160 * 3);
        let pixel = |x: u32, y: u32| {
            let at = ((y * raster.width + x) * 3) as usize;
            [raster.data[at], raster.data[at + 1], raster.data[at + 2]]
        };
        // 2 px per point, y down from the 80 pt top: (25, 40) pt is inside the rectangle.
        assert!(
            pixel(50, 80).iter().all(|&channel| channel < 64),
            "inside: {:?}",
            pixel(50, 80)
        );
        // (15, 40) pt is left of it. Had pdfium kept the CropBox, the canvas would stretch the
        // crop over 200 px and this pixel would land at (22, 40) pt, inside the rectangle.
        assert_eq!(pixel(30, 80), [255, 255, 255], "outside");

        let png: RenderedImage = render_page(&doc, 0, 144).expect("pdfium PNG render");
        assert_eq!((png.width, png.height, png.format), (200, 160, ImageFormat::Png));
        assert!(png.data.starts_with(b"\x89PNG"));
    }
}
