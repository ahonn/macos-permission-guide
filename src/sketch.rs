//! The shape of a hand-drawn arrow: a bowed stroke from a tail to a tip, and
//! a head of two strokes of uneven length and angle, as a pen would leave it.

use crate::geometry::Point;

/// A hand-drawn arrow. The shaft is a cubic Bézier curve from `tail` to
/// `tip`; each head stroke runs from `tip` to its point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sketch {
    pub tail: Point,
    pub control1: Point,
    pub control2: Point,
    pub tip: Point,
    pub head: [Point; 2],
}

/// Shorter arrows are not drawn: they would be all head.
const MIN_LENGTH: f64 = 16.0;
/// The tip stops this far short of the target, so it never covers it.
const SHORT_OF_TARGET: f64 = 7.0;

/// Sketches an arrow from `tail` toward `target`, ending just short of it,
/// or `None` if they are too close.
pub fn arrow(tail: Point, target: Point) -> Option<Sketch> {
    let (dx, dy) = (target.x - tail.x, target.y - tail.y);
    let reach = dx.hypot(dy);
    if reach < MIN_LENGTH + SHORT_OF_TARGET {
        return None;
    }
    let tip = Point {
        x: target.x - dx / reach * SHORT_OF_TARGET,
        y: target.y - dy / reach * SHORT_OF_TARGET,
    };
    let (dx, dy) = (tip.x - tail.x, tip.y - tail.y);
    let length = dx.hypot(dy);
    if length < MIN_LENGTH {
        return None;
    }
    // The shaft bows to one side of the straight line, more for a longer
    // arrow, and more near the tail than near the tip, so it lands firmly.
    let bow = (length * 0.22).clamp(6.0, 36.0);
    let (nx, ny) = (dy / length, -dx / length);
    let control1 = Point {
        x: tail.x + dx * 0.3 + nx * bow,
        y: tail.y + dy * 0.3 + ny * bow,
    };
    let control2 = Point {
        x: tail.x + dx * 0.72 + nx * bow * 0.6,
        y: tail.y + dy * 0.72 + ny * bow * 0.6,
    };

    // The head follows the shaft's direction where it meets the tip.
    let (ux, uy) = {
        let (x, y) = (tip.x - control2.x, tip.y - control2.y);
        let norm = x.hypot(y);
        (x / norm, y / norm)
    };
    let stroke = |degrees: f64, length: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        // Back along the shaft, turned by `degrees`.
        let (bx, by) = (-ux, -uy);
        Point {
            x: tip.x + (bx * cos - by * sin) * length,
            y: tip.y + (bx * sin + by * cos) * length,
        }
    };
    Some(Sketch {
        tail,
        control1,
        control2,
        tip,
        head: [stroke(28.0, 11.0), stroke(-34.0, 9.0)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn the_head_trails_the_tip_on_both_sides() {
        let sketch = arrow(point(100.0, 200.0), point(100.0, 120.0)).unwrap();
        for head in sketch.head {
            // Behind the tip of an arrow pointing up…
            assert!(head.y > sketch.tip.y);
        }
        // …and on either side of the shaft.
        let [a, b] = sketch.head;
        let side = |p: Point| (p.x - sketch.tip.x).signum();
        assert_ne!(side(a), side(b));
        // Uneven, as drawn by hand.
        let length = |p: Point| (p.x - sketch.tip.x).hypot(p.y - sketch.tip.y);
        assert!((length(a) - length(b)).abs() > 1.0);
    }

    #[test]
    fn the_shaft_bows_off_the_straight_line() {
        let sketch = arrow(point(0.0, 0.0), point(100.0, 0.0)).unwrap();
        assert!(sketch.control1.y.abs() > 5.0);
        // The tip stops short of the target.
        assert_eq!(sketch.tip, point(93.0, 0.0));
        assert_eq!(sketch.control1.y.signum(), sketch.control2.y.signum());
    }

    #[test]
    fn no_arrow_between_close_points() {
        assert_eq!(arrow(point(0.0, 0.0), point(12.0, 16.0)), None);
    }
}
