//! Rasterizes a display list with tiny-skia.

use super::image::cache::{ImageCache, ImageKey};
use super::scene::{Effect, Group, LineCap, LineJoin, Node, Paint, Raster, Stroke};
use crate::model::color::Rgba;
use crate::path::{Affine, Path, PathEl, Point, Rect};
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tiny_skia as sk;

/// Renders `nodes` (points) into a `width`×`height` image at `scale` pixels per point.
pub fn rasterize(nodes: &[Node], width: u32, height: u32, scale: f32) -> Raster {
    rasterize_with(nodes, width, height, scale, None)
}

/// [`rasterize`], keeping each group's effect layer (shadows, glows,
/// reflections, soft edges) in `layers` and reusing it while the group,
/// the scale, and its pixel placement are unchanged.
pub(crate) fn rasterize_cached(
    nodes: &[Node],
    width: u32,
    height: u32,
    scale: f32,
    layers: &mut ImageCache,
) -> Raster {
    rasterize_with(nodes, width, height, scale, Some(layers))
}

fn rasterize_with(
    nodes: &[Node],
    width: u32,
    height: u32,
    scale: f32,
    layers: Option<&mut ImageCache>,
) -> Raster {
    let Some(mut pm) = sk::Pixmap::new(width.max(1), height.max(1)) else {
        return Raster::new(width, height);
    };
    let r = Rasterizer {
        scale,
        layers: layers.map(RefCell::new),
    };
    r.draw_nodes(&mut pm, nodes, (0, 0));
    Raster {
        width: pm.width(),
        height: pm.height(),
        pixels: pm.take(),
    }
}

/// Converts an engine transform to tiny-skia's.
pub fn to_sk_transform(a: &Affine) -> sk::Transform {
    sk::Transform::from_row(
        a.a as f32, a.b as f32, a.c as f32, a.d as f32, a.e as f32, a.f as f32,
    )
}

/// Largest coordinate (points) passed to the rasterizer; far beyond any slide.
const COORD_LIMIT: f32 = 200_000.0;

fn el_points(el: &PathEl) -> Vec<Point> {
    match *el {
        PathEl::MoveTo(a) | PathEl::LineTo(a) => vec![a],
        PathEl::QuadTo(c, a) => vec![c, a],
        PathEl::CubicTo(c1, c2, a) => vec![c1, c2, a],
        PathEl::Close => Vec::new(),
    }
}

fn el_points_mut(el: &mut PathEl) -> Vec<&mut Point> {
    match el {
        PathEl::MoveTo(a) | PathEl::LineTo(a) => vec![a],
        PathEl::QuadTo(c, a) => vec![c, a],
        PathEl::CubicTo(c1, c2, a) => vec![c1, c2, a],
        PathEl::Close => Vec::new(),
    }
}

/// Converts an engine path to tiny-skia's (`None` if empty or degenerate).
pub fn to_sk_path(p: &Path) -> Option<sk::Path> {
    // Hostile or degenerate geometry must not reach the rasterizer: tiny-skia
    // overflows its fixed-point maths on coordinates in the millions of pixels.
    if p.els.iter().any(|el| {
        el_points(el)
            .iter()
            .any(|q| !q.x.is_finite() || !q.y.is_finite())
    }) {
        return None;
    }
    if p.els.iter().any(|el| {
        el_points(el)
            .iter()
            .any(|q| q.x.abs() > COORD_LIMIT || q.y.abs() > COORD_LIMIT)
    }) {
        let mut clamped = p.clone();
        for el in &mut clamped.els {
            for q in el_points_mut(el) {
                q.x = q.x.clamp(-COORD_LIMIT, COORD_LIMIT);
                q.y = q.y.clamp(-COORD_LIMIT, COORD_LIMIT);
            }
        }
        return to_sk_path(&clamped);
    }
    let mut b = sk::PathBuilder::with_capacity(p.els.len(), p.els.len() * 2);
    let mut open = false;
    for el in &p.els {
        match *el {
            PathEl::MoveTo(a) => {
                b.move_to(a.x, a.y);
                open = true;
            }
            PathEl::LineTo(a) => {
                if !open {
                    b.move_to(a.x, a.y);
                    open = true;
                } else {
                    b.line_to(a.x, a.y);
                }
            }
            PathEl::QuadTo(c, a) => {
                if open {
                    b.quad_to(c.x, c.y, a.x, a.y);
                }
            }
            PathEl::CubicTo(c1, c2, a) => {
                if open {
                    b.cubic_to(c1.x, c1.y, c2.x, c2.y, a.x, a.y);
                }
            }
            PathEl::Close => b.close(),
        }
    }
    b.finish()
}

fn color(c: Rgba) -> sk::Color {
    sk::Color::from_rgba(
        c.r.clamp(0.0, 1.0),
        c.g.clamp(0.0, 1.0),
        c.b.clamp(0.0, 1.0),
        c.a.clamp(0.0, 1.0),
    )
    .unwrap_or(sk::Color::BLACK)
}

fn stops(s: &[(f32, Rgba)]) -> Vec<sk::GradientStop> {
    s.iter()
        .map(|(p, c)| sk::GradientStop::new(p.clamp(0.0, 1.0), color(*c)))
        .collect()
}

struct Rasterizer<'c> {
    scale: f32,
    layers: Option<RefCell<&'c mut ImageCache>>,
}

/// A rectangle in device pixels.
#[derive(Clone, Copy, Debug)]
struct PxRect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Rasterizer<'_> {
    /// Scene → device transform for a layer whose origin is at `origin` (device px).
    fn base(&self, origin: (i32, i32)) -> sk::Transform {
        sk::Transform::from_row(
            self.scale,
            0.0,
            0.0,
            self.scale,
            -origin.0 as f32,
            -origin.1 as f32,
        )
    }

    fn paint<'a>(&self, p: &'a Paint) -> Option<sk::Paint<'a>> {
        let mut paint = sk::Paint {
            anti_alias: true,
            ..Default::default()
        };
        match p {
            Paint::Solid(c) => {
                if c.a <= 0.0 {
                    return None;
                }
                paint.set_color(color(*c));
            }
            Paint::Linear {
                start,
                end,
                stops: s,
                transform,
            } => {
                let degenerate = (start.x - end.x).abs() < 1e-6 && (start.y - end.y).abs() < 1e-6;
                if s.len() == 1 || degenerate {
                    paint.set_color(color(s.last()?.1));
                } else {
                    paint.shader = sk::LinearGradient::new(
                        sk::Point::from_xy(start.x, start.y),
                        sk::Point::from_xy(end.x, end.y),
                        stops(s),
                        sk::SpreadMode::Pad,
                        to_sk_transform(transform),
                    )?;
                }
            }
            Paint::Radial {
                stops: s,
                transform,
            } => {
                if s.len() == 1 {
                    paint.set_color(color(s[0].1));
                } else {
                    let c = sk::Point::from_xy(0.0, 0.0);
                    paint.shader = sk::RadialGradient::new(
                        c,
                        c,
                        1.0,
                        stops(s),
                        sk::SpreadMode::Pad,
                        to_sk_transform(transform),
                    )?;
                }
            }
            Paint::Image {
                image,
                transform,
                repeat,
                opacity,
            } => {
                // Borrowed, not copied: pictures can be tens of megabytes.
                let pm = sk::PixmapRef::from_bytes(&image.pixels, image.width, image.height)?;
                // Downscaled images look better with bicubic filtering.
                let scale = transform.mean_scale() as f32 * self.scale;
                let quality = if scale < 0.9 {
                    sk::FilterQuality::Bicubic
                } else {
                    sk::FilterQuality::Bilinear
                };
                paint.shader = sk::Pattern::new(
                    pm,
                    if *repeat {
                        sk::SpreadMode::Repeat
                    } else {
                        sk::SpreadMode::Pad
                    },
                    quality,
                    *opacity,
                    to_sk_transform(transform),
                );
            }
        }
        Some(paint)
    }

    fn draw_nodes(&self, pm: &mut sk::Pixmap, nodes: &[Node], origin: (i32, i32)) {
        for n in nodes {
            self.draw_node(pm, n, origin);
        }
    }

    fn draw_node(&self, pm: &mut sk::Pixmap, node: &Node, origin: (i32, i32)) {
        let base = self.base(origin);
        match node {
            Node::Fill {
                path,
                paint,
                even_odd,
            } => {
                let Some(p) = to_sk_path(path) else { return };
                let Some(paint) = self.paint(paint) else {
                    return;
                };
                let rule = if *even_odd {
                    sk::FillRule::EvenOdd
                } else {
                    sk::FillRule::Winding
                };
                pm.fill_path(&p, &paint, rule, base, None);
            }
            Node::Stroke {
                path,
                paint,
                stroke,
            } => {
                let Some(p) = to_sk_path(path) else { return };
                let Some(paint) = self.paint(paint) else {
                    return;
                };
                let s = sk_stroke(stroke);
                pm.stroke_path(&p, &paint, &s, base, None);
            }
            Node::Group(g) => self.draw_group(pm, g, origin),
        }
    }

    fn draw_group(&self, target: &mut sk::Pixmap, g: &Group, origin: (i32, i32)) {
        let needs_layer = g.opacity < 0.999 || g.clip.is_some() || !g.effects.is_empty();
        if !needs_layer {
            self.draw_nodes(target, &g.children, origin);
            return;
        }
        if g.opacity <= 0.0 {
            return;
        }
        // Allocate a layer only as large as the content plus effect margins.
        let Some(content) = nodes_bounds(&g.children) else {
            return;
        };
        let mut margin = 0.0f32;
        for e in &g.effects {
            margin = margin.max(match e {
                Effect::OuterShadow {
                    blur,
                    offset,
                    transform,
                    ..
                } => {
                    let skew =
                        (transform.c.abs() + transform.b.abs()) as f32 * content.w.max(content.h);
                    blur * 2.0
                        + offset.x.abs().max(offset.y.abs())
                        + skew
                        + content.w.max(content.h)
                            * ((transform.a.abs().max(transform.d.abs()) as f32) - 1.0).max(0.0)
                }
                Effect::Glow { radius, .. } => radius * 2.0,
                Effect::Reflection {
                    dist, height, blur, ..
                } => dist + height + blur * 2.0,
                _ => 0.0,
            });
        }
        let r = content.outset(margin + 2.0);
        let px = PxRect {
            x0: (r.x * self.scale).floor() as i32,
            y0: (r.y * self.scale).floor() as i32,
            x1: (r.right() * self.scale).ceil() as i32,
            y1: (r.bottom() * self.scale).ceil() as i32,
        };
        // Intersect with the target.
        let tx0 = origin.0;
        let ty0 = origin.1;
        let tx1 = origin.0 + target.width() as i32;
        let ty1 = origin.1 + target.height() as i32;
        let lx0 = px.x0.max(tx0);
        let ly0 = px.y0.max(ty0);
        let lx1 = px.x1.min(tx1);
        let ly1 = px.y1.min(ty1);
        if lx1 <= lx0 || ly1 <= ly0 {
            return;
        }
        let (lw, lh) = ((lx1 - lx0) as u32, (ly1 - ly0) as u32);
        let lorigin = (lx0, ly0);
        let Some(layer) = self.group_layer(g, lorigin, (lw, lh)) else {
            return;
        };
        let paint = sk::PixmapPaint {
            opacity: g.opacity.clamp(0.0, 1.0),
            ..Default::default()
        };
        target.draw_pixmap(
            lx0 - origin.0,
            ly0 - origin.1,
            layer.as_ref(),
            &paint,
            sk::Transform::identity(),
            None,
        );
    }

    /// A group's layer at `lorigin`, `size` pixels: its children, effects
    /// and clip. Layers with effects come from (and go to) the effect cache.
    fn group_layer(&self, g: &Group, lorigin: (i32, i32), size: (u32, u32)) -> Option<sk::Pixmap> {
        let (lw, lh) = size;
        let key = match (&self.layers, g.effects.is_empty()) {
            (Some(_), false) => Some(self.layer_key(g, lorigin, size)),
            _ => None,
        };
        if let (Some(layers), Some((key, _))) = (&self.layers, &key)
            && let Some(Some(cached)) = layers.borrow_mut().get(key)
        {
            return sk::Pixmap::from_vec(cached.pixels.clone(), sk::IntSize::from_wh(lw, lh)?);
        }
        let mut layer = sk::Pixmap::new(lw, lh)?;
        self.draw_nodes(&mut layer, &g.children, lorigin);
        if !g.effects.is_empty() {
            layer = self.apply_effects(layer, &g.effects, lorigin);
        }
        if let Some(clip) = &g.clip
            && let (Some(p), Some(mut mask)) = (to_sk_path(clip), sk::Mask::new(lw, lh))
        {
            mask.fill_path(&p, sk::FillRule::Winding, true, self.base(lorigin));
            layer.apply_mask(&mask);
        }
        if let (Some(layers), Some((key, pins))) = (&self.layers, key) {
            let raster = Raster {
                width: lw,
                height: lh,
                pixels: layer.data().to_vec(),
            };
            layers
                .borrow_mut()
                .insert_pinned(key, Some(Arc::new(raster)), pins);
        }
        Some(layer)
    }

    /// The cache key of a group's layer: everything that determines its
    /// pixels, and the pictures it draws (pinned, as they are keyed by
    /// address).
    fn layer_key(
        &self,
        g: &Group,
        lorigin: (i32, i32),
        size: (u32, u32),
    ) -> (ImageKey, Vec<Arc<Raster>>) {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut pins = Vec::new();
        self.scale.to_bits().hash(&mut h);
        lorigin.hash(&mut h);
        size.hash(&mut h);
        hash_group(&mut h, g, &mut pins);
        let key = ImageKey {
            part: format!("effect layer {:016x}", h.finish()),
            variant: String::new(),
        };
        (key, pins)
    }

    /// Applies a group's effects the way PowerPoint composes them: soft
    /// edges and inner shadows change the content itself; outer shadows and
    /// glows are cast by that content and drawn beneath it (shadows lowest);
    /// reflections mirror the result.
    fn apply_effects(
        &self,
        mut layer: sk::Pixmap,
        effects: &[Effect],
        lorigin: (i32, i32),
    ) -> sk::Pixmap {
        for e in effects {
            if let Effect::SoftEdge { radius } = e {
                layer = self.soft_edge(layer, *radius);
            }
        }
        for e in effects {
            if let Effect::InnerShadow {
                color,
                blur,
                offset,
            } = e
            {
                layer = self.inner_shadow(layer, *color, *blur, *offset);
            }
        }
        let shadows = effects.iter().filter_map(|e| match e {
            Effect::OuterShadow {
                color,
                blur,
                offset,
                transform,
            } => self.outer_shadow(&layer, *color, *blur, *offset, transform, lorigin),
            _ => None,
        });
        let glows = effects.iter().filter_map(|e| match e {
            Effect::Glow { color, radius } => Some(self.glow(&layer, *color, *radius)),
            _ => None,
        });
        let beneath: Vec<sk::Pixmap> = shadows.chain(glows).collect();
        if !beneath.is_empty() {
            let mut out = beneath[0].clone();
            for b in beneath.iter().skip(1).chain(std::iter::once(&layer)) {
                draw_over(&mut out, b);
            }
            layer = out;
        }
        for e in effects {
            if let Effect::Reflection {
                axis,
                dist,
                start_alpha,
                end_alpha,
                end_pos,
                height,
                blur,
            } = e
            {
                let fade = Fade {
                    start_alpha: *start_alpha,
                    end_alpha: *end_alpha,
                    end_pos: *end_pos,
                    height: *height,
                };
                layer = self.reflection(layer, *axis, *dist, fade, *blur, lorigin);
            }
        }
        layer
    }

    /// The shadow `layer` casts: its shape, scaled and skewed about the
    /// anchor (`transform`), offset, blurred, and colored.
    fn outer_shadow(
        &self,
        layer: &sk::Pixmap,
        c: Rgba,
        blur: f32,
        offset: Point,
        transform: &Affine,
        lorigin: (i32, i32),
    ) -> Option<sk::Pixmap> {
        let (w, h) = (layer.width(), layer.height());
        let mut shadow = sk::Pixmap::new(w, h)?;
        let t = transform;
        let shift = sk::Transform::from_translate(lorigin.0 as f32, lorigin.1 as f32);
        let scene_t = sk::Transform::from_row(
            t.a as f32,
            t.b as f32,
            t.c as f32,
            t.d as f32,
            t.e as f32 * self.scale,
            t.f as f32 * self.scale,
        );
        let full = shift
            .post_concat(scene_t)
            .post_concat(sk::Transform::from_translate(
                offset.x * self.scale - lorigin.0 as f32,
                offset.y * self.scale - lorigin.1 as f32,
            ));
        shadow.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &sk::PixmapPaint::default(),
            full,
            None,
        );
        let mut alpha: Vec<u8> = shadow.data().chunks_exact(4).map(|p| p[3]).collect();
        blur_alpha(&mut alpha, w as usize, h as usize, blur * self.scale);
        Some(colorize(&alpha, w, h, c))
    }

    /// A colored halo around `layer`'s opaque area.
    fn glow(&self, layer: &sk::Pixmap, c: Rgba, radius: f32) -> sk::Pixmap {
        let (w, h) = (layer.width(), layer.height());
        let mut alpha: Vec<u8> = layer.data().chunks_exact(4).map(|p| p[3]).collect();
        let r = radius * self.scale;
        dilate_alpha(&mut alpha, w as usize, h as usize, r * 0.6);
        blur_alpha(&mut alpha, w as usize, h as usize, r * 0.5);
        colorize(&alpha, w, h, c)
    }

    /// Feathers `layer`'s edges: its alpha, eroded and blurred, masks it.
    fn soft_edge(&self, mut layer: sk::Pixmap, radius: f32) -> sk::Pixmap {
        let (w, h) = (layer.width(), layer.height());
        let mut alpha: Vec<u8> = layer.data().chunks_exact(4).map(|p| p[3]).collect();
        let r = radius * self.scale;
        erode_alpha(&mut alpha, w as usize, h as usize, r * 0.5);
        blur_alpha(&mut alpha, w as usize, h as usize, r * 0.5);
        for (px, a) in layer.data_mut().chunks_exact_mut(4).zip(alpha) {
            let k = u32::from(a);
            for v in px.iter_mut() {
                *v = ((u32::from(*v) * k + 127) / 255) as u8;
            }
        }
        layer
    }

    /// Darkens the inside of `layer` along the edges facing away from `offset`.
    fn inner_shadow(&self, mut layer: sk::Pixmap, c: Rgba, blur: f32, offset: Point) -> sk::Pixmap {
        let (w, h) = (layer.width(), layer.height());
        let src: Vec<u8> = layer.data().chunks_exact(4).map(|p| p[3]).collect();
        let (dx, dy) = (
            (offset.x * self.scale).round() as i32,
            (offset.y * self.scale).round() as i32,
        );
        let (wi, hi) = (w as i32, h as i32);
        let mut inv = vec![0u8; src.len()];
        for y in 0..hi {
            for x in 0..wi {
                let (sx, sy) = (x - dx, y - dy);
                let a = if sx >= 0 && sy >= 0 && sx < wi && sy < hi {
                    src[(sy * wi + sx) as usize]
                } else {
                    0
                };
                inv[(y * wi + x) as usize] = 255 - a;
            }
        }
        blur_alpha(&mut inv, w as usize, h as usize, blur * self.scale);
        for (i, a) in inv.iter_mut().enumerate() {
            *a = ((u32::from(*a) * u32::from(src[i]) + 127) / 255) as u8;
        }
        let shade = colorize(&inv, w, h, c);
        draw_over(&mut layer, &shade);
        layer
    }

    /// Adds a mirrored, blurred, fading copy of `layer` below the axis.
    fn reflection(
        &self,
        layer: sk::Pixmap,
        axis: f32,
        dist: f32,
        fade: Fade,
        blur: f32,
        lorigin: (i32, i32),
    ) -> sk::Pixmap {
        let (w, h) = (layer.width(), layer.height());
        let Some(mut refl) = sk::Pixmap::new(w, h) else {
            return layer;
        };
        // Mirror about the axis, shifted down by `dist`.
        let ay = (axis * self.scale) - lorigin.1 as f32;
        let mirror =
            sk::Transform::from_row(1.0, 0.0, 0.0, -1.0, 0.0, 2.0 * ay + dist * self.scale);
        refl.draw_pixmap(
            0,
            0,
            layer.as_ref(),
            &sk::PixmapPaint::default(),
            mirror,
            None,
        );
        blur_rgba(refl.data_mut(), w as usize, h as usize, blur * self.scale);
        let fade_len = (fade.height * fade.end_pos.max(0.01) * self.scale).max(1.0);
        let start = ay + dist * self.scale;
        for y in 0..h {
            let t = ((y as f32 - start) / fade_len).clamp(0.0, 1.0);
            let a = if (y as f32) < start {
                0.0
            } else {
                fade.start_alpha + (fade.end_alpha - fade.start_alpha) * t
            };
            let k = (a.clamp(0.0, 1.0) * 255.0) as u32;
            let row = &mut refl.data_mut()[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
            for v in row.iter_mut() {
                *v = ((u32::from(*v) * k + 127) / 255) as u8;
            }
        }
        draw_over(&mut refl, &layer);
        refl
    }
}

/// How a reflection fades: alpha from `start_alpha` at the axis to
/// `end_alpha` after `end_pos` of `height` (points).
#[derive(Clone, Copy)]
struct Fade {
    start_alpha: f32,
    end_alpha: f32,
    end_pos: f32,
    height: f32,
}

/// Draws `top` over `base` (same size, source-over).
fn draw_over(base: &mut sk::Pixmap, top: &sk::Pixmap) {
    base.draw_pixmap(
        0,
        0,
        top.as_ref(),
        &sk::PixmapPaint::default(),
        sk::Transform::identity(),
        None,
    );
}

/// Blurs premultiplied RGBA pixels, each channel like [`blur_alpha`].
fn blur_rgba(px: &mut [u8], w: usize, h: usize, radius: f32) {
    if radius < 0.5 || w == 0 || h == 0 {
        return;
    }
    let mut channel = vec![0u8; w * h];
    for c in 0..4 {
        for (dst, p) in channel.iter_mut().zip(px.chunks_exact(4)) {
            *dst = p[c];
        }
        blur_alpha(&mut channel, w, h, radius);
        for (p, v) in px.chunks_exact_mut(4).zip(&channel) {
            p[c] = *v;
        }
    }
    // Rounding may leave a color channel above its alpha; premultiplied
    // pixels must not.
    for p in px.chunks_exact_mut(4) {
        let a = p[3];
        for v in &mut p[..3] {
            *v = (*v).min(a);
        }
    }
}

fn sk_stroke(s: &Stroke) -> sk::Stroke {
    sk::Stroke {
        width: s.width.max(0.0),
        miter_limit: s.miter_limit.max(1.0),
        line_cap: match s.cap {
            LineCap::Butt => sk::LineCap::Butt,
            LineCap::Round => sk::LineCap::Round,
            LineCap::Square => sk::LineCap::Square,
        },
        line_join: match s.join {
            LineJoin::Miter => sk::LineJoin::Miter,
            LineJoin::Round => sk::LineJoin::Round,
            LineJoin::Bevel => sk::LineJoin::Bevel,
        },
        dash: s.dash.as_ref().and_then(|d| {
            let mut d: Vec<f32> = d.iter().map(|v| v.max(0.01)).collect();
            if d.len() % 2 == 1 {
                let copy = d.clone();
                d.extend(copy);
            }
            sk::StrokeDash::new(d, 0.0)
        }),
    }
}

/// Bounds of nodes in scene coordinates (including stroke widths).
pub fn nodes_bounds(nodes: &[Node]) -> Option<Rect> {
    let mut acc: Option<Rect> = None;
    let mut add = |r: Rect| acc = Some(acc.map_or(r, |a| a.union(&r)));
    for n in nodes {
        match n {
            Node::Fill { path, .. } => {
                if let Some(b) = path.bounds() {
                    add(b);
                }
            }
            Node::Stroke { path, stroke, .. } => {
                if let Some(b) = path.bounds() {
                    add(b.outset(stroke.width * 2.0 + 1.0));
                }
            }
            Node::Group(g) => {
                if let Some(b) = nodes_bounds(&g.children) {
                    add(b);
                }
            }
        }
    }
    acc
}

fn colorize(alpha: &[u8], w: u32, h: u32, c: Rgba) -> sk::Pixmap {
    let mut pm = sk::Pixmap::new(w.max(1), h.max(1)).expect("non-zero layer");
    let (r, g, b, a) = (
        c.r.clamp(0.0, 1.0),
        c.g.clamp(0.0, 1.0),
        c.b.clamp(0.0, 1.0),
        c.a.clamp(0.0, 1.0),
    );
    for (px, &m) in pm.data_mut().chunks_exact_mut(4).zip(alpha) {
        let k = f32::from(m) / 255.0 * a;
        px[0] = (r * k * 255.0).round() as u8;
        px[1] = (g * k * 255.0).round() as u8;
        px[2] = (b * k * 255.0).round() as u8;
        px[3] = (k * 255.0).round() as u8;
    }
    pm
}

/// Approximates a Gaussian blur of standard deviation `radius / 2` with three box blurs.
pub fn blur_alpha(a: &mut [u8], w: usize, h: usize, radius: f32) {
    if radius < 0.5 || w == 0 || h == 0 {
        return;
    }
    let sigma = radius / 2.0;
    let b = (((12.0 * sigma * sigma / 3.0) + 1.0).sqrt().floor() as usize).max(1);
    let r = b / 2;
    let mut buf: Vec<f32> = a.iter().map(|&v| f32::from(v)).collect();
    let mut tmp = vec![0f32; buf.len()];
    for _ in 0..3 {
        box_pass(&buf, &mut tmp, w, h, r, true);
        box_pass(&tmp, &mut buf, w, h, r, false);
    }
    for (dst, v) in a.iter_mut().zip(buf) {
        *dst = v.round().clamp(0.0, 255.0) as u8;
    }
}

fn box_pass(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize, horizontal: bool) {
    let win = (2 * r + 1) as f32;
    if horizontal {
        for (s, d) in src.chunks_exact(w).zip(dst.chunks_exact_mut(w)) {
            box_line(s, d, r, win);
        }
        return;
    }
    // Down the columns, all columns at once a row at a time, so memory is
    // read in order; each column sums in the same order as `box_line`.
    let mut sums = vec![0.0f32; w];
    for i in 0..=r.min(h - 1) {
        for (sum, v) in sums.iter_mut().zip(&src[i * w..(i + 1) * w]) {
            *sum += v;
        }
    }
    for i in 0..h {
        for (d, sum) in dst[i * w..(i + 1) * w].iter_mut().zip(&sums) {
            *d = sum / win;
        }
        let add = i + r + 1;
        if add < h {
            for (sum, v) in sums.iter_mut().zip(&src[add * w..(add + 1) * w]) {
                *sum += v;
            }
        }
        if i >= r {
            let sub = i - r;
            for (sum, v) in sums.iter_mut().zip(&src[sub * w..(sub + 1) * w]) {
                *sum -= v;
            }
        }
    }
}

/// One line of a box blur: the mean over `[i - r, i + r]`, zero outside.
fn box_line(src: &[f32], dst: &mut [f32], r: usize, win: f32) {
    let n = src.len();
    let mut sum = 0.0f32;
    for v in &src[..=r.min(n - 1)] {
        sum += v;
    }
    for i in 0..n {
        dst[i] = sum / win;
        let add = i + r + 1;
        if add < n {
            sum += src[add];
        }
        if i >= r {
            sum -= src[i - r];
        }
    }
}

/// Dilates (max) or erodes (min) alpha over a square of half-width
/// `radius`, treating pixels outside the image as transparent: two
/// separable passes of a running max/min.
fn morph(a: &mut [u8], w: usize, h: usize, radius: f32, dilate: bool) {
    let r = radius.round() as i32;
    if r <= 0 || w == 0 || h == 0 {
        return;
    }
    // Past the longest side every window already spans the whole line, so a
    // larger radius changes nothing but the buffers' size.
    let r = (r as usize).min(w.max(h));
    let mut window = Window::new(r, w.max(h), dilate);
    let mut line = vec![0u8; w.max(h)];
    for row in a.chunks_exact_mut(w) {
        line[..w].copy_from_slice(row);
        window.run(&line[..w], row);
    }
    let mut column = vec![0u8; h];
    for x in 0..w {
        for (y, v) in line[..h].iter_mut().enumerate() {
            *v = a[y * w + x];
        }
        window.run(&line[..h], &mut column);
        for (y, v) in column.iter().enumerate() {
            a[y * w + x] = *v;
        }
    }
}

/// A running max (or min) over `2r + 1` samples, with zeros past both ends
/// (van Herk / Gil-Werman: three comparisons per sample, whatever `r`).
struct Window {
    r: usize,
    dilate: bool,
    padded: Vec<u8>,
    prefix: Vec<u8>,
    suffix: Vec<u8>,
}

impl Window {
    fn new(r: usize, longest: usize, dilate: bool) -> Self {
        let n = longest + 2 * r;
        Self {
            r,
            dilate,
            padded: vec![0; n],
            prefix: vec![0; n],
            suffix: vec![0; n],
        }
    }

    fn pick(&self, x: u8, y: u8) -> u8 {
        if self.dilate { x.max(y) } else { x.min(y) }
    }

    /// `out[i]` = max/min of `src[i - r ..= i + r]`, zero outside `src`.
    fn run(&mut self, src: &[u8], out: &mut [u8]) {
        let (r, n) = (self.r, src.len());
        let size = 2 * r + 1;
        let len = n + 2 * r;
        self.padded[..len].fill(0);
        self.padded[r..r + n].copy_from_slice(src);
        // Running picks from each block's start (prefix) and to its end (suffix).
        for i in 0..len {
            let v = self.padded[i];
            self.prefix[i] = if i % size == 0 {
                v
            } else {
                self.pick(self.prefix[i - 1], v)
            };
        }
        for i in (0..len).rev() {
            let v = self.padded[i];
            self.suffix[i] = if i + 1 == len || (i + 1) % size == 0 {
                v
            } else {
                self.pick(self.suffix[i + 1], v)
            };
        }
        for (i, o) in out.iter_mut().enumerate().take(n) {
            *o = self.pick(self.suffix[i], self.prefix[i + size - 1]);
        }
    }
}

/// Feeds everything that determines a group's pixels to `h`; pictures are
/// fed by address and collected in `pins`.
fn hash_group(h: &mut impl Hasher, g: &Group, pins: &mut Vec<Arc<Raster>>) {
    g.opacity.to_bits().hash(h);
    hash_optional_path(h, g.clip.as_ref());
    g.effects.len().hash(h);
    for e in &g.effects {
        hash_effect(h, e);
    }
    hash_nodes(h, &g.children, pins);
}

fn hash_nodes(h: &mut impl Hasher, nodes: &[Node], pins: &mut Vec<Arc<Raster>>) {
    nodes.len().hash(h);
    for n in nodes {
        match n {
            Node::Fill {
                path,
                paint,
                even_odd,
            } => {
                0u8.hash(h);
                hash_path(h, path);
                hash_paint(h, paint, pins);
                even_odd.hash(h);
            }
            Node::Stroke {
                path,
                paint,
                stroke,
            } => {
                1u8.hash(h);
                hash_path(h, path);
                hash_paint(h, paint, pins);
                hash_floats(h, &[stroke.width, stroke.miter_limit]);
                (stroke.cap as u8).hash(h);
                (stroke.join as u8).hash(h);
                match &stroke.dash {
                    Some(d) => {
                        1u8.hash(h);
                        hash_floats(h, d);
                    }
                    None => 0u8.hash(h),
                }
            }
            Node::Group(g) => {
                2u8.hash(h);
                hash_group(h, g, pins);
            }
        }
    }
}

fn hash_floats(h: &mut impl Hasher, values: &[f32]) {
    values.len().hash(h);
    for v in values {
        v.to_bits().hash(h);
    }
}

fn hash_point(h: &mut impl Hasher, p: Point) {
    hash_floats(h, &[p.x, p.y]);
}

fn hash_affine(h: &mut impl Hasher, a: &Affine) {
    for v in [a.a, a.b, a.c, a.d, a.e, a.f] {
        v.to_bits().hash(h);
    }
}

fn hash_color(h: &mut impl Hasher, c: Rgba) {
    hash_floats(h, &[c.r, c.g, c.b, c.a]);
}

fn hash_path(h: &mut impl Hasher, p: &Path) {
    p.els.len().hash(h);
    for el in &p.els {
        match *el {
            PathEl::MoveTo(a) => {
                0u8.hash(h);
                hash_point(h, a);
            }
            PathEl::LineTo(a) => {
                1u8.hash(h);
                hash_point(h, a);
            }
            PathEl::QuadTo(c, a) => {
                2u8.hash(h);
                hash_point(h, c);
                hash_point(h, a);
            }
            PathEl::CubicTo(c1, c2, a) => {
                3u8.hash(h);
                hash_point(h, c1);
                hash_point(h, c2);
                hash_point(h, a);
            }
            PathEl::Close => 4u8.hash(h),
        }
    }
}

fn hash_optional_path(h: &mut impl Hasher, p: Option<&Path>) {
    match p {
        Some(p) => {
            1u8.hash(h);
            hash_path(h, p);
        }
        None => 0u8.hash(h),
    }
}

fn hash_stops(h: &mut impl Hasher, stops: &[(f32, Rgba)]) {
    stops.len().hash(h);
    for (at, c) in stops {
        at.to_bits().hash(h);
        hash_color(h, *c);
    }
}

fn hash_paint(h: &mut impl Hasher, p: &Paint, pins: &mut Vec<Arc<Raster>>) {
    match p {
        Paint::Solid(c) => {
            0u8.hash(h);
            hash_color(h, *c);
        }
        Paint::Linear {
            start,
            end,
            stops,
            transform,
        } => {
            1u8.hash(h);
            hash_point(h, *start);
            hash_point(h, *end);
            hash_stops(h, stops);
            hash_affine(h, transform);
        }
        Paint::Radial { stops, transform } => {
            2u8.hash(h);
            hash_stops(h, stops);
            hash_affine(h, transform);
        }
        Paint::Image {
            image,
            transform,
            repeat,
            opacity,
        } => {
            3u8.hash(h);
            (Arc::as_ptr(image) as usize).hash(h);
            (image.width, image.height).hash(h);
            hash_affine(h, transform);
            repeat.hash(h);
            opacity.to_bits().hash(h);
            pins.push(Arc::clone(image));
        }
    }
}

fn hash_effect(h: &mut impl Hasher, e: &Effect) {
    match e {
        Effect::OuterShadow {
            color,
            blur,
            offset,
            transform,
        } => {
            0u8.hash(h);
            hash_color(h, *color);
            blur.to_bits().hash(h);
            hash_point(h, *offset);
            hash_affine(h, transform);
        }
        Effect::InnerShadow {
            color,
            blur,
            offset,
        } => {
            1u8.hash(h);
            hash_color(h, *color);
            blur.to_bits().hash(h);
            hash_point(h, *offset);
        }
        Effect::Glow { color, radius } => {
            2u8.hash(h);
            hash_color(h, *color);
            radius.to_bits().hash(h);
        }
        Effect::SoftEdge { radius } => {
            3u8.hash(h);
            radius.to_bits().hash(h);
        }
        Effect::Reflection {
            axis,
            dist,
            start_alpha,
            end_alpha,
            end_pos,
            height,
            blur,
        } => {
            4u8.hash(h);
            hash_floats(
                h,
                &[
                    *axis,
                    *dist,
                    *start_alpha,
                    *end_alpha,
                    *end_pos,
                    *height,
                    *blur,
                ],
            );
        }
    }
}

fn dilate_alpha(a: &mut [u8], w: usize, h: usize, radius: f32) {
    morph(a, w, h, radius, true);
}

fn erode_alpha(a: &mut [u8], w: usize, h: usize, radius: f32) {
    morph(a, w, h, radius, false);
}

#[cfg(test)]
mod test;
