//! A hand-drawn arrow from the card to the control to click, on its own
//! transparent panel so it can reach past the card's edge.

use objc2::{rc::Retained, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBezierPath, NSColor, NSFloatingWindowLevel, NSPanel, NSView,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNumber, NSString};
use objc2_quartz_core::{
    kCAFillModeBackwards, kCALineCapRound, kCALineJoinRound, kCAMediaTimingFunctionEaseOut,
    CABasicAnimation, CACurrentMediaTime, CAMediaTiming, CAMediaTimingFunction, CAShapeLayer,
    CATransaction,
};

use super::{card::reduce_motion, windows::Flip};
use crate::{
    geometry::{Point, Rect},
    sketch::{arrow, Sketch},
};

/// Room around the arrow inside its panel, for the stroke and its halo.
const MARGIN: f64 = 12.0;
const LINE_WIDTH: f64 = 2.75;
/// A pale stroke under the line keeps it readable over any control.
const HALO_WIDTH: f64 = 7.0;
/// The arrow draws itself in this long, once the card has settled.
const DRAW_SECONDS: f64 = 0.4;
const DRAW_DELAY: f64 = 0.25;

pub struct Pointer {
    panel: Retained<NSPanel>,
    halo: Retained<CAShapeLayer>,
    line: Retained<CAShapeLayer>,
    /// The tail and tip drawn, in Quartz coordinates.
    drawn: Option<(Point, Point)>,
}

impl Pointer {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(10.0, 10.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // Like the card: only seen, never clicked, and above the card.
        panel.setIgnoresMouseEvents(true);
        panel.setFloatingPanel(true);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSFloatingWindowLevel + 1);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        // Rust owns the panel; AppKit must not release it again on close.
        unsafe { panel.setReleasedWhenClosed(false) };

        let view = NSView::new(mtm);
        view.setWantsLayer(true);
        let halo = stroke(HALO_WIDTH);
        let line = stroke(LINE_WIDTH);
        if let Some(layer) = view.layer() {
            layer.addSublayer(&halo);
            layer.addSublayer(&line);
        }
        panel.setContentView(Some(&view));

        Self {
            panel,
            halo,
            line,
            drawn: None,
        }
    }

    /// Shows an arrow from `tail` to `tip`, in Quartz coordinates. With
    /// `fresh`, for a new step, it draws itself in.
    pub fn show(&mut self, flip: Flip, tail: Point, tip: Point, fresh: bool) {
        if !fresh && self.drawn == Some((tail, tip)) && self.panel.isVisible() {
            return;
        }
        let Some(sketch) = arrow(tail, tip) else {
            self.hide();
            return;
        };
        let bounds = bounds(&sketch);
        self.panel.setFrame_display(flip.to_appkit(bounds), false);
        let scale = self.panel.backingScaleFactor();

        // The panel's view has y growing up from its bottom left.
        let local = |p: Point| CGPoint::new(p.x - bounds.x, bounds.max_y() - p.y);
        let path = NSBezierPath::bezierPath();
        path.moveToPoint(local(sketch.tail));
        path.curveToPoint_controlPoint1_controlPoint2(
            local(sketch.tip),
            local(sketch.control1),
            local(sketch.control2),
        );
        for head in sketch.head {
            path.moveToPoint(local(sketch.tip));
            path.lineToPoint(local(head));
        }
        let path = path.CGPath();
        let size = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(bounds.width, bounds.height),
        );

        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let halo_color = NSColor::windowBackgroundColor().colorWithAlphaComponent(0.9);
        let line_color = NSColor::controlAccentColor();
        for (layer, color) in [(&self.halo, halo_color), (&self.line, line_color)] {
            layer.setFrame(size);
            layer.setContentsScale(scale);
            layer.setPath(Some(&path));
            layer.setStrokeColor(Some(&color.CGColor()));
        }
        CATransaction::commit();

        if fresh && !reduce_motion() {
            for layer in [&self.halo, &self.line] {
                draw_in(layer);
            }
        }
        self.drawn = Some((tail, tip));
        if !self.panel.isVisible() {
            self.panel.orderFrontRegardless();
        }
    }

    pub fn hide(&mut self) {
        self.drawn = None;
        if self.panel.isVisible() {
            self.panel.orderOut(None);
        }
    }

    pub fn close(&mut self) {
        self.hide();
        self.panel.close();
    }
}

/// A shape layer that strokes its path with round ends and fills nothing.
fn stroke(width: f64) -> Retained<CAShapeLayer> {
    let layer = CAShapeLayer::new();
    layer.setFillColor(None);
    layer.setLineWidth(width);
    unsafe {
        layer.setLineCap(kCALineCapRound);
        layer.setLineJoin(kCALineJoinRound);
    }
    layer
}

/// Draws `layer`'s path from tail to tip, as a pen would, once the card has
/// moved to its new place.
fn draw_in(layer: &CAShapeLayer) {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("strokeEnd")));
    unsafe {
        animation.setFromValue(Some(&NSNumber::new_f64(0.0)));
        animation.setToValue(Some(&NSNumber::new_f64(1.0)));
        animation.setFillMode(kCAFillModeBackwards);
        animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(
            kCAMediaTimingFunctionEaseOut,
        )));
    }
    animation.setDuration(DRAW_SECONDS);
    animation.setBeginTime(layer.convertTime_fromLayer(CACurrentMediaTime(), None) + DRAW_DELAY);
    layer.addAnimation_forKey(&animation, Some(&NSString::from_str("draw")));
}

/// The area the arrow covers, with room for its stroke.
fn bounds(sketch: &Sketch) -> Rect {
    let points = [
        sketch.tail,
        sketch.control1,
        sketch.control2,
        sketch.tip,
        sketch.head[0],
        sketch.head[1],
    ];
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min) - MARGIN;
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min) - MARGIN;
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max) + MARGIN;
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max) + MARGIN;
    Rect::new(
        min_x.floor(),
        min_y.floor(),
        (max_x - min_x).ceil(),
        (max_y - min_y).ceil(),
    )
}
