//! Places the tray against a System Settings window without covering it.

use crate::geometry::{Point, Rect, Size};

/// Space between the tray and the window it sits against.
pub const GAP: f64 = 12.0;

/// A side of a window that the tray can sit against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Below,
    Above,
    Right,
    Left,
}

/// Where the tray lines up along the edge it sits against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// Places the tray against `target`, trying `edges` in order, and returns its
/// origin and the edge it sits on. Along the edge the tray lines up as `align`
/// says, moved only as far as it takes to stay on the screen that shows
/// `target`. The tray may cover other windows.
pub fn against(
    target: Rect,
    edges: &[Edge],
    align: Align,
    screens: &[Rect],
    size: Size,
) -> Option<(Point, Edge)> {
    let screen = screen_for(target, screens)?;
    edges.iter().find_map(|&edge| {
        let origin = match edge {
            Edge::Below | Edge::Above => Point {
                x: clamp_x(
                    line_up(target.x, target.width, size.width, align),
                    size.width,
                    screen,
                ),
                y: match edge {
                    Edge::Below => target.max_y() + GAP,
                    _ => target.y - GAP - size.height,
                },
            },
            Edge::Right | Edge::Left => Point {
                x: match edge {
                    Edge::Right => target.max_x() + GAP,
                    _ => target.x - GAP - size.width,
                },
                y: clamp_y(
                    line_up(target.y, target.height, size.height, align),
                    size.height,
                    screen,
                ),
            },
        };
        screen
            .contains_rect(&Rect::from_origin_size(origin, size))
            .then_some((origin, edge))
    })
}

fn line_up(start: f64, length: f64, size: f64, align: Align) -> f64 {
    match align {
        Align::Start => start,
        Align::Center => start + (length - size) / 2.0,
        Align::End => start + length - size,
    }
}

/// The screen that shows most of `extent`.
fn screen_for(extent: Rect, screens: &[Rect]) -> Option<Rect> {
    screens
        .iter()
        .filter_map(|screen| {
            screen
                .intersection(&extent)
                .map(|overlap| (*screen, overlap.area()))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(screen, _)| screen)
}

fn clamp_y(y: f64, height: f64, screen: Rect) -> f64 {
    y.min(screen.max_y() - height).max(screen.y)
}

fn clamp_x(x: f64, width: f64, screen: Rect) -> f64 {
    x.min(screen.max_x() - width).max(screen.x)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRAY: Size = Size {
        width: 300.0,
        height: 200.0,
    };
    /// A 1512 × 982 display with a 33-point menu bar.
    const PRIMARY: Rect = Rect::new(0.0, 33.0, 1512.0, 949.0);

    #[test]
    fn against_tries_edges_in_order() {
        let dialog = Rect::new(460.0, 336.0, 540.0, 338.0);
        let below = against(
            dialog,
            &[Edge::Below, Edge::Above],
            Align::Start,
            &[PRIMARY],
            TRAY,
        );
        assert_eq!(below, Some((Point { x: 460.0, y: 686.0 }, Edge::Below)));

        // No room below a dialog near the bottom: the tray goes above it.
        let low = Rect::new(460.0, 700.0, 540.0, 200.0);
        let above = against(
            low,
            &[Edge::Below, Edge::Above],
            Align::Start,
            &[PRIMARY],
            TRAY,
        );
        assert_eq!(above, Some((Point { x: 460.0, y: 488.0 }, Edge::Above)));
    }

    #[test]
    fn against_keeps_the_tray_on_screen_along_the_edge() {
        let menu = Rect::new(1300.0, 830.0, 200.0, 150.0);
        let left = against(
            menu,
            &[Edge::Right, Edge::Left],
            Align::Center,
            &[PRIMARY],
            TRAY,
        );
        // The right side is off screen; on the left, the tray moves up to fit.
        assert_eq!(left, Some((Point { x: 988.0, y: 782.0 }, Edge::Left)));
    }

    #[test]
    fn keeps_the_tray_on_screen_when_the_window_starts_high() {
        // The window's top is above the visible frame, under the menu bar.
        let extent = Rect::new(100.0, 0.0, 700.0, 600.0);
        let (origin, _) = against(extent, &[Edge::Right], Align::Start, &[PRIMARY], TRAY).unwrap();
        assert_eq!(origin.y, PRIMARY.y);
    }

    #[test]
    fn uses_the_screen_that_shows_most_of_the_window() {
        // A second display above the primary one has negative y.
        let upper = Rect::new(-200.0, -1080.0, 1920.0, 1055.0);
        let extent = Rect::new(0.0, -900.0, 700.0, 600.0);
        let (origin, edge) = against(
            extent,
            &[Edge::Right],
            Align::Start,
            &[PRIMARY, upper],
            TRAY,
        )
        .unwrap();
        assert_eq!(edge, Edge::Right);
        assert_eq!(
            origin,
            Point {
                x: 712.0,
                y: -900.0
            }
        );
    }

    #[test]
    fn a_window_on_no_screen_gets_no_place() {
        let extent = Rect::new(5000.0, 5000.0, 700.0, 600.0);
        let placed = against(extent, &[Edge::Right], Align::Start, &[PRIMARY], TRAY);
        assert_eq!(placed, None);
    }
}
