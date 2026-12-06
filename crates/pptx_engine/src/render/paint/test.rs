use super::*;
use crate::model::fill::{ImageFill, ImageMode, RelRect};

/// A 1000 × 500 picture source that records what it was asked to fit.
struct Source {
    fitted: Option<([f32; 4], (u32, u32))>,
}

impl ImageSource for Source {
    fn raster(&mut self, _: &str) -> Option<Arc<Raster>> {
        Some(Arc::new(Raster::new(1000, 500)))
    }

    fn size(&mut self, _: &str) -> Option<(u32, u32)> {
        Some((1000, 500))
    }

    fn fitted(
        &mut self,
        _: &str,
        _: &[BlipEffect],
        crop: [f32; 4],
        _: [f32; 4],
        size: (u32, u32),
    ) -> Option<Arc<Raster>> {
        self.fitted = Some((crop, size));
        Some(Arc::new(Raster::new(size.0 + 2, size.1 + 2)))
    }

    fn pixels_per_point(&self) -> Option<f32> {
        Some(1.0)
    }
}

#[test]
fn a_fitted_picture_covers_whole_device_pixels_where_it_really_lies() {
    let fill = Fill::Image(Box::new(ImageFill {
        part: Some("image1.png".into()),
        src_rect: RelRect::default(),
        mode: ImageMode::Stretch(RelRect::default()),
        effects: Vec::new(),
        rotate_with_shape: true,
    }));
    let mut source = Source { fitted: None };
    // 100 × 50 points at x = 10.25 (one device pixel per point): a tenth of
    // the picture's size, starting a quarter of a device pixel in.
    let bbox = Rect::from_xywh(10.25, 20.0, 100.0, 50.0);
    let paint = fill_paint(&fill, bbox, &Affine::IDENTITY, &mut source).unwrap();
    let (crop, size) = source.fitted.unwrap();
    // Device pixels 10 to 111 (the last one partly covered), 20 to 70.
    assert_eq!(size, (101, 50));
    // Ten source pixels per device pixel, widened by the quarter pixel.
    assert_eq!(crop, [-2.5, 0.0, 1010.0, 500.0]);
    let Paint::Image { transform, .. } = paint else {
        panic!("not an image paint");
    };
    // Its pixels sit on whole device pixels, past the one-pixel border.
    let origin = transform.apply(crate::path::Point::new(1.0, 1.0));
    assert_eq!((origin.x, origin.y), (10.0, 20.0));
}
