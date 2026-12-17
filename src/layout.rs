//! Places the card beside System Settings without covering it.

use crate::geometry::{Point, Rect, Size};

/// Space between the card and the windows it sits beside.
pub const GAP: f64 = 12.0;

/// Where the card goes, in order of preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Trailing edge, top-aligned with the window.
    Right,
    /// Leading edge, top-aligned with the window.
    Left,
    /// Under the window, centered on it.
    Below,
}

/// Returns the card's top-left corner and the side it took, or `None` when
/// no side of the screen holding `extent` has room. In that case the caller
/// hides the card rather than cover System Settings.
///
/// `extent` is the area System Settings covers. `screens` are the visible
/// frames of the displays, without the menu bar and the Dock.
pub fn place(extent: Rect, screens: &[Rect], card: Size) -> Option<(Point, Side)> {
    let screen = screen_for(extent, screens)?;

    [Side::Right, Side::Left, Side::Below]
        .into_iter()
        .find_map(|side| {
            let origin = match side {
                Side::Right => Point {
                    x: extent.max_x() + GAP,
                    y: clamp_y(extent.y, card.height, screen),
                },
                Side::Left => Point {
                    x: extent.x - GAP - card.width,
                    y: clamp_y(extent.y, card.height, screen),
                },
                Side::Below => Point {
                    x: clamp_x(extent.mid_x() - card.width / 2.0, card.width, screen),
                    y: extent.max_y() + GAP,
                },
            };
            screen
                .contains_rect(&Rect::from_origin_size(origin, card))
                .then_some((origin, side))
        })
}

/// The screen that shows most of `extent`.
/// A side of a window that the card can sit against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Below,
    Above,
    Right,
    Left,
}

/// Where the card lines up along the edge it sits against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// Places the card against `target`, trying `edges` in order, and returns
/// its origin and the edge it sits on. Along the
/// edge the card lines up as `align` says, moved only as far as it takes to
/// stay on the screen that shows `target`. The card may cover other windows:
/// it lets clicks through.
pub fn against(
    target: Rect,
    edges: &[Edge],
    align: Align,
    screens: &[Rect],
    card: Size,
) -> Option<(Point, Edge)> {
    let screen = screen_for(target, screens)?;
    edges.iter().find_map(|&edge| {
        let origin = match edge {
            Edge::Below | Edge::Above => Point {
                x: clamp_x(
                    line_up(target.x, target.width, card.width, align),
                    card.width,
                    screen,
                ),
                y: match edge {
                    Edge::Below => target.max_y() + GAP,
                    _ => target.y - GAP - card.height,
                },
            },
            Edge::Right | Edge::Left => Point {
                x: match edge {
                    Edge::Right => target.max_x() + GAP,
                    _ => target.x - GAP - card.width,
                },
                y: clamp_y(
                    line_up(target.y, target.height, card.height, align),
                    card.height,
                    screen,
                ),
            },
        };
        screen
            .contains_rect(&Rect::from_origin_size(origin, card))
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

    const CARD: Size = Size {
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
            CARD,
        );
        assert_eq!(below, Some((Point { x: 460.0, y: 686.0 }, Edge::Below)));

        // No room below a dialog near the bottom: the card goes above it.
        let low = Rect::new(460.0, 700.0, 540.0, 200.0);
        let above = against(
            low,
            &[Edge::Below, Edge::Above],
            Align::Start,
            &[PRIMARY],
            CARD,
        );
        assert_eq!(above, Some((Point { x: 460.0, y: 488.0 }, Edge::Above)));
    }

    #[test]
    fn against_keeps_the_card_on_screen_along_the_edge() {
        let menu = Rect::new(1300.0, 830.0, 200.0, 150.0);
        let left = against(
            menu,
            &[Edge::Right, Edge::Left],
            Align::Center,
            &[PRIMARY],
            CARD,
        );
        // The right side is off screen; on the left, the card moves up to fit.
        assert_eq!(left, Some((Point { x: 988.0, y: 782.0 }, Edge::Left)));
    }

    #[test]
    fn prefers_the_right_side() {
        let extent = Rect::new(100.0, 100.0, 700.0, 600.0);
        let (origin, side) = place(extent, &[PRIMARY], CARD).unwrap();
        assert_eq!(side, Side::Right);
        assert_eq!(origin, Point { x: 812.0, y: 100.0 });
    }

    #[test]
    fn falls_back_to_the_left_when_the_right_is_full() {
        let extent = Rect::new(500.0, 100.0, 900.0, 600.0);
        let (origin, side) = place(extent, &[PRIMARY], CARD).unwrap();
        assert_eq!(side, Side::Left);
        assert_eq!(origin, Point { x: 188.0, y: 100.0 });
    }

    #[test]
    fn falls_back_to_below_when_both_sides_are_full() {
        let extent = Rect::new(150.0, 40.0, 1200.0, 600.0);
        let (origin, side) = place(extent, &[PRIMARY], CARD).unwrap();
        assert_eq!(side, Side::Below);
        assert_eq!(origin, Point { x: 600.0, y: 652.0 });
    }

    #[test]
    fn hides_when_nothing_fits() {
        let extent = Rect::new(0.0, 33.0, 1512.0, 900.0);
        assert_eq!(place(extent, &[PRIMARY], CARD), None);
    }

    #[test]
    fn keeps_the_card_on_screen_when_the_window_starts_high() {
        // The window's top is above the visible frame, under the menu bar.
        let extent = Rect::new(100.0, 0.0, 700.0, 600.0);
        let (origin, _) = place(extent, &[PRIMARY], CARD).unwrap();
        assert_eq!(origin.y, PRIMARY.y);
    }

    #[test]
    fn uses_the_screen_that_shows_most_of_the_window() {
        // A second display above the primary one has negative y.
        let upper = Rect::new(-200.0, -1080.0, 1920.0, 1055.0);
        let extent = Rect::new(0.0, -900.0, 700.0, 600.0);
        let (origin, side) = place(extent, &[PRIMARY, upper], CARD).unwrap();
        assert_eq!(side, Side::Right);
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
        assert_eq!(place(extent, &[PRIMARY], CARD), None);
    }
}
