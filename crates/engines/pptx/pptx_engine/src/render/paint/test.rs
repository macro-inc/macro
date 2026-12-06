use super::*;
use crate::model::fill::{GradientStop, PathShape, RelRect};

/// Center and radius of the radial paint of a circle path gradient in a 200×100 box.
fn radial(focus: RelRect) -> (f64, f64, f64) {
    let g = Gradient {
        stops: vec![
            GradientStop {
                pos: 0.0,
                color: Rgba::WHITE,
            },
            GradientStop {
                pos: 1.0,
                color: Rgba::from_hex("000000").unwrap(),
            },
        ],
        kind: GradientKind::Path {
            shape: PathShape::Circle,
            focus,
        },
        rotate_with_shape: true,
    };
    let bbox = Rect::from_xywh(0.0, 0.0, 200.0, 100.0);
    match gradient_paint(&g, bbox, &Affine::IDENTITY) {
        Some(Paint::Radial { transform, .. }) => (transform.e, transform.f, transform.a),
        other => panic!("{other:?}"),
    }
}

#[test]
fn path_gradient_focus_outside_the_box_is_clamped_to_its_edge() {
    let inside = RelRect {
        l: 0.5,
        t: 0.5,
        r: 0.5,
        b: 0.5,
    };
    let (x, y, r) = radial(inside);
    assert_eq!((x, y), (100.0, 50.0));
    assert!(
        (r - 125f64.sqrt() * 10.0).abs() < 1e-3,
        "reaches the corners: {r}"
    );
    // An inside focus at a corner reaches the opposite corner.
    let corner = RelRect {
        l: 0.0,
        t: 0.0,
        r: 1.0,
        b: 1.0,
    };
    let (x, y, r) = radial(corner);
    assert_eq!((x, y), (0.0, 0.0));
    assert!((r - 500f64.sqrt() * 10.0).abs() < 1e-3, "{r}");
    // A theme background's focus 80% above the box starts at its top edge.
    let above = RelRect {
        l: 0.5,
        t: -0.8,
        r: 0.5,
        b: 1.8,
    };
    // LibreOffice's reading, with no PowerPoint reference yet.
    let (x, y, r) = radial(above);
    assert_eq!((x, y), (100.0, 0.0));
    assert!(
        (r - 125f64.sqrt() * 10.0).abs() < 1e-3,
        "half the diagonal: {r}"
    );
    let below = RelRect {
        l: 0.5,
        t: 1.3,
        r: 0.5,
        b: -0.3,
    };
    assert_eq!(radial(below).1, 100.0);
}
