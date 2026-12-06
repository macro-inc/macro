//! Slide images for a model to look at: which slides go in which image, and
//! the PNGs, within a fixed token and byte budget.

use super::PresentationError;
use pptx_engine::Presentation;
use pptx_engine::font::FontDb;
use pptx_engine::render::scene::Raster;

/// Most slides one render or edit preview shows.
pub const MAX_RENDER_SLIDES: usize = 8;

/// Most images one render or preview makes: what one tool result may show a
/// model (the toolset's tests hold it to the agent's limit).
pub const MAX_IMAGES: usize = 2;

/// Most slides one image holds, as a two-column sheet.
const SHEET_SLIDES: usize = 4;

/// Columns of a sheet of slides.
const SHEET_COLUMNS: u32 = 2;

/// Width of every image: the longest edge a model sees without downscaling.
const IMAGE_WIDTH: u32 = 1568;

/// Width tried once when an image at [`IMAGE_WIDTH`] is over [`MAX_PNG_BYTES`].
const REDUCED_WIDTH: u32 = 1024;

/// Largest PNG one image may be.
pub const MAX_PNG_BYTES: usize = 1_500_000;

/// Space around and between the slides of a sheet, in pixels.
const GUTTER: u32 = 8;

/// The sheet's background, so slide edges stay visible (premultiplied, opaque).
const GUTTER_GRAY: [u8; 4] = [0x80, 0x80, 0x80, 0xff];

/// The 1-based slides each image shows, in order. One or two slides get an
/// image each; more go in sheets of up to four.
pub fn plan_images(slides: &[usize]) -> Vec<Vec<usize>> {
    if slides.len() <= MAX_IMAGES {
        slides.iter().map(|&slide| vec![slide]).collect()
    } else {
        slides.chunks(SHEET_SLIDES).map(<[usize]>::to_vec).collect()
    }
}

/// One rendered image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideImage {
    /// 1-based slides it shows, left to right, top to bottom.
    pub slides: Vec<u32>,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The PNG bytes.
    pub png: Vec<u8>,
}

/// Which slides a render shows and leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideSelection {
    /// Slides shown, 1-based, in the order asked.
    pub shown: Vec<usize>,
    /// Slides asked for but over [`MAX_RENDER_SLIDES`], 1-based.
    pub omitted: Vec<u32>,
}

/// The slides to render: `requested` (1-based, duplicates dropped) or the
/// first slides of the deck, at most [`MAX_RENDER_SLIDES`].
pub fn select_slides(
    requested: Option<&[usize]>,
    slide_count: usize,
) -> Result<SlideSelection, PresentationError> {
    let mut wanted: Vec<usize> = match requested {
        Some(requested) => {
            if let Some(&bad) = requested.iter().find(|&&n| n == 0 || n > slide_count) {
                return Err(PresentationError::NoSuchSlide {
                    slide: bad,
                    slide_count,
                });
            }
            let mut seen = std::collections::HashSet::new();
            requested
                .iter()
                .copied()
                .filter(|n| seen.insert(*n))
                .collect()
        }
        None => (1..=slide_count).collect(),
    };
    let omitted = wanted
        .split_off(wanted.len().min(MAX_RENDER_SLIDES))
        .into_iter()
        .map(slide_number)
        .collect();
    Ok(SlideSelection {
        shown: wanted,
        omitted,
    })
}

/// Renders `slides` (1-based) into at most [`MAX_IMAGES`] PNGs.
pub fn render_images(
    pres: &mut Presentation,
    slides: &[usize],
    fonts: &FontDb,
) -> anyhow::Result<Vec<SlideImage>> {
    plan_images(slides)
        .into_iter()
        .map(|group| {
            let image = render_image(pres, &group, IMAGE_WIDTH, fonts)?;
            if image.png.len() <= MAX_PNG_BYTES {
                return Ok(image);
            }
            let image = render_image(pres, &group, REDUCED_WIDTH, fonts)?;
            if image.png.len() <= MAX_PNG_BYTES {
                Ok(image)
            } else {
                Err(PresentationError::ImageTooLarge {
                    slides: image.slides,
                }
                .into())
            }
        })
        .collect()
}

#[tracing::instrument(
    name = "presentation.render_image",
    skip_all,
    err,
    fields(slides = group.len(), width = width, png_bytes = tracing::field::Empty)
)]
fn render_image(
    pres: &mut Presentation,
    group: &[usize],
    width: u32,
    fonts: &FontDb,
) -> anyhow::Result<SlideImage> {
    let raster = match group {
        [slide] => render_slide(pres, *slide, width, fonts)?,
        _ => sheet(pres, group, width, fonts)?,
    };
    let png = {
        let _span = tracing::info_span!("presentation.encode_png").entered();
        raster.to_png()
    };
    tracing::Span::current().record("png_bytes", png.len());
    Ok(SlideImage {
        slides: group.iter().copied().map(slide_number).collect(),
        width: raster.width,
        height: raster.height,
        png,
    })
}

fn render_slide(
    pres: &mut Presentation,
    slide: usize,
    width: u32,
    fonts: &FontDb,
) -> anyhow::Result<Raster> {
    let _span = tracing::info_span!("presentation.render_slide", slide).entered();
    pres.render_slide(slide - 1, width, fonts)
        .map_err(|error| anyhow::anyhow!("rendering slide {slide}: {error}"))
}

/// The slides of `group` in a two-column grid `width` pixels wide.
fn sheet(
    pres: &mut Presentation,
    group: &[usize],
    width: u32,
    fonts: &FontDb,
) -> anyhow::Result<Raster> {
    let cell_width = (width - GUTTER * (SHEET_COLUMNS + 1)) / SHEET_COLUMNS;
    let cells = group
        .iter()
        .map(|&slide| render_slide(pres, slide, cell_width, fonts))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let cell_height = cells.iter().map(|cell| cell.height).max().unwrap_or(0);
    let rows = (group.len() as u32).div_ceil(SHEET_COLUMNS);
    let height = rows * cell_height + GUTTER * (rows + 1);
    let mut out = Raster::new(width, height);
    for pixel in out.pixels.chunks_exact_mut(4) {
        pixel.copy_from_slice(&GUTTER_GRAY);
    }
    for (index, cell) in (0u32..).zip(&cells) {
        let left = GUTTER + (index % SHEET_COLUMNS) * (cell_width + GUTTER);
        let top = GUTTER + (index / SHEET_COLUMNS) * (cell_height + GUTTER);
        blit(&mut out, cell, left, top);
    }
    Ok(out)
}

/// Draws `cell` over `out` with its top-left corner at (`left`, `top`).
fn blit(out: &mut Raster, cell: &Raster, left: u32, top: u32) {
    let row_bytes = cell.width.min(out.width.saturating_sub(left)) as usize * 4;
    for row in 0..cell.height.min(out.height.saturating_sub(top)) {
        let from = row as usize * cell.width as usize * 4;
        let to = ((top + row) as usize * out.width as usize + left as usize) * 4;
        let source = &cell.pixels[from..from + row_bytes];
        let target = &mut out.pixels[to..to + row_bytes];
        for (target, source) in target.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
            // Premultiplied "source over": a transparent slide area shows the gutter.
            let keep = 255 - u16::from(source[3]);
            for channel in 0..4 {
                target[channel] = source[channel]
                    .saturating_add(((u16::from(target[channel]) * keep + 127) / 255) as u8);
            }
        }
    }
}

fn slide_number(slide: usize) -> u32 {
    u32::try_from(slide).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod test;
