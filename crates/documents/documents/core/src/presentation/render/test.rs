use super::*;

#[test]
fn one_or_two_slides_get_an_image_each() {
    assert_eq!(plan_images(&[3]), vec![vec![3]]);
    assert_eq!(plan_images(&[3, 7]), vec![vec![3], vec![7]]);
}

#[test]
fn three_to_eight_slides_go_in_sheets_of_four() {
    assert_eq!(plan_images(&[1, 2, 3]), vec![vec![1, 2, 3]]);
    assert_eq!(plan_images(&[1, 2, 3, 4]), vec![vec![1, 2, 3, 4]]);
    assert_eq!(
        plan_images(&[1, 2, 3, 4, 5]),
        vec![vec![1, 2, 3, 4], vec![5]]
    );
    assert_eq!(
        plan_images(&[8, 7, 6, 5, 4, 3, 2, 1]),
        vec![vec![8, 7, 6, 5], vec![4, 3, 2, 1]]
    );
}

#[test]
fn no_slides_need_no_images() {
    assert!(plan_images(&[]).is_empty());
}

#[test]
fn the_first_eight_slides_are_the_default() {
    let selection = select_slides(None, 10).unwrap();
    assert_eq!(selection.shown, (1..=8).collect::<Vec<_>>());
    assert_eq!(selection.omitted, vec![9, 10]);
}

#[test]
fn asked_slides_keep_their_order_without_duplicates() {
    let selection = select_slides(Some(&[4, 2, 4, 1]), 5).unwrap();
    assert_eq!(selection.shown, vec![4, 2, 1]);
    assert!(selection.omitted.is_empty());
}

#[test]
fn a_slide_outside_the_deck_is_refused() {
    assert!(matches!(
        select_slides(Some(&[0]), 3),
        Err(PresentationError::NoSuchSlide {
            slide: 0,
            slide_count: 3
        })
    ));
    assert!(matches!(
        select_slides(Some(&[4]), 3),
        Err(PresentationError::NoSuchSlide {
            slide: 4,
            slide_count: 3
        })
    ));
}

#[test]
fn a_sheet_shows_the_gutter_where_a_slide_is_transparent() {
    let mut out = Raster::new(4, 1);
    for pixel in out.pixels.chunks_exact_mut(4) {
        pixel.copy_from_slice(&GUTTER_GRAY);
    }
    let cell = Raster {
        width: 2,
        height: 1,
        pixels: vec![0, 0, 0, 0, 255, 255, 255, 255],
    };

    blit(&mut out, &cell, 1, 0);

    assert_eq!(
        out.pixels,
        [GUTTER_GRAY, GUTTER_GRAY, [255, 255, 255, 255], GUTTER_GRAY].concat()
    );
}
