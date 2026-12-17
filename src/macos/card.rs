//! The card: a floating panel that never takes focus from System Settings.
//!
//! During a step it shows only that step: the instruction with System Settings' own words in bold, a reason, and how
//! far along the user is. It is drawn like System Settings' own
//! window, either as a card or as a bar as wide as the window it lies along.
//! When the step is unknown it lists all steps.

use std::{cell::Cell, ptr::NonNull};

use block2::RcBlock;
use objc2::{
    rc::Retained, runtime::AnyObject, AnyThread, MainThreadMarker, MainThreadOnly, Message,
};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSApplication, NSBackingStoreType, NSBox,
    NSBoxType, NSColor, NSControlSize, NSControlStateValueOn, NSFloatingWindowLevel, NSFont,
    NSFontAttributeName, NSFontWeightSemibold, NSForegroundColorAttributeName, NSImage,
    NSImageSymbolConfiguration, NSImageView, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSPanel, NSStackView, NSSwitch, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation,
    NSView, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSEdgeInsets, NSMutableAttributedString, NSString,
};
use objc2_quartz_core::{kCAMediaTimingFunctionEaseOut, CAMediaTimingFunction};

use crate::{
    geometry::{Point, Size},
    text::Span,
};

/// The width of a step that is not a bar, and of the list.
pub const WIDTH: f64 = 320.0;
/// Around the list of steps.
const PADDING: f64 = 16.0;
/// Around a step, which is a single row and needs less.
const STEP_PADDING_X: f64 = 14.0;
const STEP_PADDING_Y: f64 = 12.0;
const CORNER_RADIUS: f64 = 14.0;
/// The room on a step's left where an arrow's tail starts.
const ARROW_SLOT_WIDTH: f64 = 18.0;
/// Between the cue, the text and the progress dots.
const ROW_SPACING: f64 = 12.0;
/// A step drops its progress dots rather than squeeze its text narrower
/// than this.
const MIN_TEXT_WIDTH: f64 = 160.0;
/// Seconds for the card to move to a new step's place.
const MOVE_SECONDS: f64 = 0.3;
/// Seconds for a new step's content, or the card itself, to fade in.
const FADE_SECONDS: f64 = 0.22;

/// What the card shows beside the text to lead the eye.
pub enum Cue {
    /// Room for the tail of an arrow at the control, for a card right next
    /// to it. [`super::pointer`] draws the arrow; see [`Card::arrow_tail`].
    Arrow,
    /// A small switch that is on, drawn with AppKit's own control, for a
    /// card too far from the switch to point at it.
    Switch,
}

pub struct StepContent {
    pub cue: Option<Cue>,
    pub instruction: Vec<Span>,
    pub reason: Option<String>,
    /// Shown above the step in the system's red, for a grant that falls short.
    pub notice: Option<String>,
    pub index: usize,
    pub count: usize,
    /// Lays the step out as a bar this wide instead of as a card.
    pub bar_width: Option<f64>,
}

pub struct ListContent {
    pub title: String,
    pub notice: Option<String>,
    pub steps: Vec<String>,
}

/// What the card shows.
pub enum CardContent {
    Step(StepContent),
    List(ListContent),
}

pub struct Card {
    mtm: MainThreadMarker,
    panel: Retained<NSPanel>,
    stack: Retained<NSStackView>,
    size: Size,
    /// The frame the card is at or moving to, in AppKit coordinates.
    frame: Cell<Option<CGRect>>,
    /// The next move goes to a new step's place, so it animates.
    moved: Cell<bool>,
    /// The content has room for an arrow's tail.
    has_tail: Cell<bool>,
}

impl Card {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(WIDTH, 100.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // The card is only read, never clicked, so it can never take focus
        // from System Settings or block a click meant for it, even where it
        // covers System Settings.
        panel.setIgnoresMouseEvents(true);
        panel.setFloatingPanel(true);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setHidesOnDeactivate(false);
        panel.setLevel(NSFloatingWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        // Rust owns the panel; AppKit must not release it again on close.
        unsafe { panel.setReleasedWhenClosed(false) };

        let stack = vertical_stack(mtm, 10.0);
        stack.setEdgeInsets(NSEdgeInsets {
            top: PADDING,
            left: PADDING,
            bottom: PADDING,
            right: PADDING,
        });
        panel.setContentView(Some(&background(mtm, &stack)));

        Self {
            mtm,
            panel,
            stack,
            size: Size {
                width: WIDTH,
                height: 100.0,
            },
            frame: Cell::new(None),
            moved: Cell::new(false),
            has_tail: Cell::new(false),
        }
    }

    /// The size the content needs, as of the last [`Card::set_content`].
    pub fn size(&self) -> Size {
        self.size
    }

    pub fn set_content(&mut self, content: &CardContent) {
        let mtm = self.mtm;
        for view in self.stack.arrangedSubviews() {
            self.stack.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let width = match content {
            CardContent::Step(step) => step.bar_width.unwrap_or(WIDTH),
            CardContent::List(_) => WIDTH,
        };
        self.has_tail.set(false);
        match content {
            CardContent::Step(step) => {
                self.pad(STEP_PADDING_X, STEP_PADDING_Y);
                self.build_step(mtm, step, width - STEP_PADDING_X * 2.0);
            }
            CardContent::List(list) => {
                self.pad(PADDING, PADDING);
                self.build_list(mtm, list, width - PADDING * 2.0);
            }
        }

        let height = self.stack.fittingSize().height.ceil();
        self.size = Size { width, height };
        self.moved.set(true);
        if self.panel.isVisible() && !reduce_motion() {
            self.stack.setAlphaValue(0.0);
            let stack = self.stack.clone();
            animate(FADE_SECONDS, move || stack.animator().setAlphaValue(1.0));
        }
    }

    fn pad(&self, x: f64, y: f64) {
        self.stack.setEdgeInsets(NSEdgeInsets {
            top: y,
            left: x,
            bottom: y,
            right: x,
        });
    }

    /// A step is one row: the cue, the instruction with its reason, and the
    /// progress dots. A shortfall in the grant goes above it.
    fn build_step(&self, mtm: MainThreadMarker, step: &StepContent, width: f64) {
        if let Some(notice) = &step.notice {
            self.stack.addArrangedSubview(&warning(mtm, notice, width));
        }
        let cue: Option<(Retained<NSView>, f64)> = step.cue.as_ref().map(|cue| match cue {
            Cue::Arrow => {
                let slot = NSView::new(mtm);
                fix_size(&slot, ARROW_SLOT_WIDTH, 1.0);
                (slot, ARROW_SLOT_WIDTH)
            }
            Cue::Switch => {
                let switch = NSSwitch::new(mtm);
                switch.setControlSize(NSControlSize::Small);
                switch.setState(NSControlStateValueOn);
                let width = switch.fittingSize().width;
                (as_view(&switch), width)
            }
        });
        self.has_tail.set(matches!(step.cue, Some(Cue::Arrow)));

        let mut text_width = width;
        if let Some((_, cue_width)) = &cue {
            text_width -= cue_width + ROW_SPACING;
        }
        let progress = (step.count > 1).then(|| dots(mtm, step.index, step.count));
        let progress = progress
            .filter(|dots| text_width - dots.fittingSize().width - ROW_SPACING >= MIN_TEXT_WIDTH);
        if let Some(dots) = &progress {
            text_width -= dots.fittingSize().width + ROW_SPACING;
        }

        let text = step_text(mtm, step, text_width);
        let mut views: Vec<&NSView> = Vec::new();
        if let Some((cue, _)) = &cue {
            views.push(cue);
        }
        views.push(&text);
        if let Some(dots) = &progress {
            views.push(dots);
        }
        self.stack
            .addArrangedSubview(&horizontal_stack(mtm, &views, ROW_SPACING));
    }

    /// Where an arrow's tail starts, from the card's top left with y growing
    /// down, if the content left room for one.
    pub fn arrow_tail(&self) -> Option<Point> {
        self.has_tail.get().then(|| Point {
            x: STEP_PADDING_X + ARROW_SLOT_WIDTH / 2.0,
            y: self.size.height / 2.0,
        })
    }

    fn build_list(&self, mtm: MainThreadMarker, list: &ListContent, width: f64) {
        let font = unsafe { NSFont::systemFontOfSize_weight(13.0, NSFontWeightSemibold) };
        self.stack
            .addArrangedSubview(&header(mtm, &list.title, &font, None, width));
        if let Some(notice) = &list.notice {
            self.stack.addArrangedSubview(&warning(mtm, notice, width));
        }
        let steps = vertical_stack(mtm, 6.0);
        for (index, step) in list.steps.iter().enumerate() {
            let line = label(
                mtm,
                &format!("{}. {}", index + 1, step),
                &NSFont::systemFontOfSize(12.0),
                width,
            );
            steps.addArrangedSubview(&line);
        }
        self.stack.addArrangedSubview(&steps);
    }

    /// Shows the card at `frame`, in AppKit coordinates. It fades in when it
    /// appears and glides to a new step's place; while System Settings moves,
    /// it follows at once.
    pub fn show(&self, frame: CGRect) {
        let reduce = reduce_motion();
        if !self.panel.isVisible() {
            self.panel.setFrame_display(frame, true);
            self.frame.set(Some(frame));
            self.moved.set(false);
            self.panel.setAlphaValue(if reduce { 1.0 } else { 0.0 });
            self.panel.orderFrontRegardless();
            if !reduce {
                let panel = self.panel.clone();
                animate(FADE_SECONDS, move || panel.animator().setAlphaValue(1.0));
            }
            return;
        }
        if self.frame.get() == Some(frame) {
            return;
        }
        self.frame.set(Some(frame));
        if self.moved.replace(false) && !reduce {
            let panel = self.panel.clone();
            animate(MOVE_SECONDS, move || {
                panel.animator().setFrame_display(frame, true);
            });
        } else {
            self.panel.setFrame_display(frame, true);
        }
    }

    pub fn hide(&self) {
        if self.panel.isVisible() {
            self.panel.orderOut(None);
        }
    }

    pub fn close(&self) {
        self.panel.close();
    }
}

/// The instruction, and the reason under it.
fn step_text(mtm: MainThreadMarker, step: &StepContent, width: f64) -> Retained<NSStackView> {
    let text = vertical_stack(mtm, 2.0);
    let instruction = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
    instruction.setAttributedStringValue(&attributed(&step.instruction));
    instruction.setSelectable(false);
    fix_width(&instruction, width);
    text.addArrangedSubview(&instruction);
    if let Some(reason) = &step.reason {
        let reason = label(mtm, reason, &NSFont::systemFontOfSize(11.0), width);
        reason.setTextColor(Some(&NSColor::secondaryLabelColor()));
        text.addArrangedSubview(&reason);
    }
    text
}

/// The host's icon and `title`, with `trailing` at the far end.
fn header(
    mtm: MainThreadMarker,
    title: &str,
    font: &NSFont,
    trailing: Option<&NSView>,
    width: f64,
) -> Retained<NSStackView> {
    let icon = NSImageView::new(mtm);
    let image = NSApplication::sharedApplication(mtm).applicationIconImage();
    icon.setImage(image.as_deref());
    fix_size(&icon, 18.0, 18.0);

    // Beside a trailing view the title is the host's short name; alone it is
    // the list's title, which may need two lines.
    let text = match trailing {
        Some(_) => NSTextField::labelWithString(&NSString::from_str(title), mtm),
        None => {
            let text = NSTextField::wrappingLabelWithString(&NSString::from_str(title), mtm);
            text.setSelectable(false);
            fix_width(&text, width - 24.0);
            text
        }
    };
    text.setFont(Some(font));
    let color = if trailing.is_some() {
        NSColor::secondaryLabelColor()
    } else {
        NSColor::labelColor()
    };
    text.setTextColor(Some(&color));
    // The title takes the room the trailing view leaves.
    text.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    text.setContentCompressionResistancePriority_forOrientation(
        1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let mut views: Vec<&NSView> = vec![&icon, &text];
    views.extend(trailing);
    let row = horizontal_stack(mtm, &views, 6.0);
    fix_width(&row, width);
    row
}

/// `text` in the system's red, after a warning sign.
fn warning(mtm: MainThreadMarker, text: &str, width: f64) -> Retained<NSStackView> {
    let sign = symbol(
        mtm,
        "exclamationmark.triangle.fill",
        11.0,
        &NSColor::systemRedColor(),
    );
    let text = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    text.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    text.setTextColor(Some(&NSColor::systemRedColor()));
    text.setSelectable(false);
    fix_width(&text, width - 18.0);
    let row = horizontal_stack(mtm, &[&sign, &text], 5.0);
    row.setAlignment(NSLayoutAttribute::FirstBaseline);
    row
}

/// An SF Symbol at `size` points, tinted `color`.
fn symbol(mtm: MainThreadMarker, name: &str, size: f64, color: &NSColor) -> Retained<NSImageView> {
    let view = NSImageView::new(mtm);
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    );
    view.setImage(image.as_deref());
    let configuration = unsafe {
        NSImageSymbolConfiguration::configurationWithPointSize_weight(size, NSFontWeightSemibold)
    };
    view.setSymbolConfiguration(Some(&configuration));
    view.setContentTintColor(Some(color));
    view
}

pub(super) fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Runs `changes` in an ease-out animation of `seconds`.
fn animate(seconds: f64, changes: impl Fn() + 'static) {
    let block = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes the current animation context.
        let context = unsafe { context.as_ref() };
        context.setDuration(seconds);
        context.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
            kCAMediaTimingFunctionEaseOut
        })));
        changes();
    });
    NSAnimationContext::runAnimationGroup(&block);
}

/// A rounded background behind `content`, drawn like System Settings' window.
fn background(mtm: MainThreadMarker, content: &NSStackView) -> Retained<NSView> {
    let window = filled_box(mtm, &NSColor::windowBackgroundColor(), CORNER_RADIUS);
    window.setBorderWidth(0.5);
    window.setBorderColor(&NSColor::separatorColor());
    embed(&window, content, false);
    as_view(&window)
}

fn pin(view: &NSView, to: &NSView) {
    view.leadingAnchor()
        .constraintEqualToAnchor(&to.leadingAnchor())
        .setActive(true);
    view.trailingAnchor()
        .constraintEqualToAnchor(&to.trailingAnchor())
        .setActive(true);
    view.topAnchor()
        .constraintEqualToAnchor(&to.topAnchor())
        .setActive(true);
    view.bottomAnchor()
        .constraintEqualToAnchor(&to.bottomAnchor())
        .setActive(true);
}

fn vertical_stack(mtm: MainThreadMarker, spacing: f64) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(spacing);
    stack
}

fn horizontal_stack(
    mtm: MainThreadMarker,
    views: &[&NSView],
    spacing: f64,
) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    stack.setAlignment(NSLayoutAttribute::CenterY);
    stack.setSpacing(spacing);
    for view in views {
        stack.addArrangedSubview(view);
    }
    stack
}

fn fix_width(view: &NSView, width: f64) {
    view.widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
}

fn fix_size(view: &NSView, width: f64, height: f64) {
    fix_width(view, width);
    view.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
}

/// A label that wraps within the card.
fn label(mtm: MainThreadMarker, text: &str, font: &NSFont, width: f64) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(font));
    label.setSelectable(false);
    fix_width(&label, width);
    label
}

fn attributes(font: &NSFont, color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
    NSDictionary::from_slices(
        unsafe { &[NSFontAttributeName, NSForegroundColorAttributeName] },
        &[font.as_ref(), color.as_ref()],
    )
}

fn styled(text: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    unsafe {
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(text),
            Some(&attributes(font, color)),
        )
    }
}

/// The instruction: the host's words at regular weight, System Settings'
/// labels at semibold.
fn attributed(spans: &[Span]) -> Retained<NSAttributedString> {
    let text = NSMutableAttributedString::new();
    let plain = NSFont::systemFontOfSize(13.0);
    let strong = unsafe { NSFont::systemFontOfSize_weight(13.0, NSFontWeightSemibold) };
    let color = NSColor::labelColor();
    for span in spans {
        let font = if span.label { &strong } else { &plain };
        text.appendAttributedString(&styled(&span.text, font, &color));
    }
    Retained::into_super(text)
}

/// The progress dots: done and current in the accent color, the current one
/// wider.
fn dots(mtm: MainThreadMarker, index: usize, count: usize) -> Retained<NSStackView> {
    let dots: Vec<Retained<NSBox>> = (0..count)
        .map(|i| {
            let color = if i <= index {
                NSColor::controlAccentColor()
            } else {
                NSColor::quaternaryLabelColor()
            };
            let dot = filled_box(mtm, &color, 2.5);
            fix_size(&dot, if i == index { 12.0 } else { 5.0 }, 5.0);
            dot
        })
        .collect();
    let views: Vec<&NSView> = dots.iter().map(|dot| &***dot).collect();
    horizontal_stack(mtm, &views, 4.0)
}

fn filled_box(mtm: MainThreadMarker, color: &NSColor, radius: f64) -> Retained<NSBox> {
    let filled = NSBox::new(mtm);
    filled.setBoxType(NSBoxType::Custom);
    filled.setTitlePosition(NSTitlePosition::NoTitle);
    filled.setBorderWidth(0.0);
    filled.setCornerRadius(radius);
    filled.setFillColor(color);
    filled.setContentViewMargins(CGSize::new(0.0, 0.0));
    filled
}

/// Puts `content` in `container`'s content view: centered, or filling it.
fn embed(container: &NSBox, content: &NSView, centered: bool) {
    let Some(inside) = container.contentView() else {
        return;
    };
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    inside.addSubview(content);
    if centered {
        content
            .centerXAnchor()
            .constraintEqualToAnchor(&inside.centerXAnchor())
            .setActive(true);
        content
            .centerYAnchor()
            .constraintEqualToAnchor(&inside.centerYAnchor())
            .setActive(true);
    } else {
        pin(content, &inside);
    }
}

fn as_view(view: &NSView) -> Retained<NSView> {
    view.retain()
}
