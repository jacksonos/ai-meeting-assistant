//! Pure placement math, kept separate so it can be unit-tested without a window.

/// Gap between the overlay and the screen edges, in logical pixels.
pub const SCREEN_MARGIN: f64 = 16.0;

/// Top-left position that puts a window of `size` in the top-right corner of
/// the work area, `margin` pixels away from its edges.
pub fn top_right(
    area_pos: (i32, i32),
    area_size: (i32, i32),
    size: (i32, i32),
    margin: i32,
) -> (i32, i32) {
    let x = area_pos.0 + area_size.0 - size.0 - margin;
    let y = area_pos.1 + margin;
    (x.max(area_pos.0), y)
}

/// New x so that the right edge stays where it was after a width change.
#[cfg(any(test, not(target_os = "linux")))]
pub fn keep_right_edge(old_x: i32, old_width: i32, new_width: i32) -> i32 {
    old_x + old_width - new_width
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_top_right_with_margin() {
        assert_eq!(top_right((0, 0), (1920, 1040), (360, 96), 16), (1544, 16));
    }

    #[test]
    fn respects_work_area_offset_on_secondary_monitor() {
        assert_eq!(
            top_right((1920, 0), (2560, 1400), (360, 96), 16),
            (4104, 16)
        );
    }

    #[test]
    fn never_starts_left_of_the_work_area() {
        assert_eq!(top_right((0, 0), (300, 600), (360, 96), 16), (0, 16));
    }

    #[test]
    fn right_edge_is_preserved_when_growing_and_shrinking() {
        assert_eq!(keep_right_edge(1544, 360, 420), 1484);
        assert_eq!(keep_right_edge(1484, 420, 360), 1544);
    }
}
