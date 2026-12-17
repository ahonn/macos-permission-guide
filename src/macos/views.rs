//! Views the tray is built from, drawn like System Settings' own.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject, AnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSAnimationContext, NSBox, NSBoxType, NSColor, NSFont, NSFontAttributeName, NSFontWeight,
    NSFontWeightSemibold, NSForegroundColorAttributeName, NSImage, NSImageSymbolConfiguration,
    NSImageView, NSLayoutAttribute, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSWorkspace,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSAttributedString, NSDictionary, NSMutableAttributedString, NSString};
use objc2_quartz_core::{kCAMediaTimingFunctionEaseOut, CAMediaTimingFunction};

use crate::text::Span;

const CORNER_RADIUS: f64 = 14.0;

/// `text` in the system's red, after a warning sign.
pub(super) fn warning(mtm: MainThreadMarker, text: &str, width: f64) -> Retained<NSStackView> {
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

/// The semibold font weight.
pub(super) fn semibold() -> NSFontWeight {
    // SAFETY: a constant of AppKit.
    unsafe { NSFontWeightSemibold }
}

/// An SF Symbol at `size` points, tinted `color`.
pub(super) fn symbol(
    mtm: MainThreadMarker,
    name: &str,
    size: f64,
    color: &NSColor,
) -> Retained<NSImageView> {
    let view = NSImageView::new(mtm);
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    );
    view.setImage(image.as_deref());
    let configuration =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(size, semibold());
    view.setSymbolConfiguration(Some(&configuration));
    view.setContentTintColor(Some(color));
    view
}

pub(super) fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Runs `changes` in an ease-out animation of `seconds`.
pub(super) fn animate(seconds: f64, changes: impl Fn() + 'static) {
    let block = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit passes the current animation context.
        let context = unsafe { context.as_ref() };
        context.setDuration(seconds);
        // SAFETY: a constant string of Quartz Core.
        let ease_out = unsafe { kCAMediaTimingFunctionEaseOut };
        context.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(ease_out)));
        changes();
    });
    NSAnimationContext::runAnimationGroup(&block);
}

/// A rounded background behind `content`, drawn like System Settings' window.
pub(super) fn background(mtm: MainThreadMarker, content: &NSStackView) -> Retained<NSView> {
    let window = filled_box(mtm, &NSColor::windowBackgroundColor(), CORNER_RADIUS);
    window.setBorderWidth(0.5);
    window.setBorderColor(&NSColor::separatorColor());
    if let Some(inside) = window.contentView() {
        content.setTranslatesAutoresizingMaskIntoConstraints(false);
        inside.addSubview(content);
        pin(content, &inside);
    }
    as_view(&window)
}

pub(super) fn pin(view: &NSView, to: &NSView) {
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

pub(super) fn vertical_stack(mtm: MainThreadMarker, spacing: f64) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(spacing);
    stack
}

pub(super) fn horizontal_stack(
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

pub(super) fn fix_width(view: &NSView, width: f64) {
    view.widthAnchor()
        .constraintEqualToConstant(width)
        .setActive(true);
}

pub(super) fn fix_size(view: &NSView, width: f64, height: f64) {
    fix_width(view, width);
    view.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
}

fn attributes(font: &NSFont, color: &NSColor) -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: constant strings of AppKit.
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    NSDictionary::from_slices(&keys, &[font.as_ref(), color.as_ref()])
}

fn styled(text: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    // SAFETY: each attribute has the type its key asks for.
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
pub(super) fn attributed(spans: &[Span]) -> Retained<NSAttributedString> {
    let text = NSMutableAttributedString::new();
    let plain = NSFont::systemFontOfSize(13.0);
    let strong = NSFont::systemFontOfSize_weight(13.0, semibold());
    let color = NSColor::labelColor();
    for span in spans {
        let font = if span.label { &strong } else { &plain };
        text.appendAttributedString(&styled(&span.text, font, &color));
    }
    Retained::into_super(text)
}

/// The progress dots: done and current in the accent color, the current one
/// wider.
pub(super) fn dots(mtm: MainThreadMarker, index: usize, count: usize) -> Retained<NSStackView> {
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

pub(super) fn filled_box(mtm: MainThreadMarker, color: &NSColor, radius: f64) -> Retained<NSBox> {
    let filled = NSBox::new(mtm);
    filled.setBoxType(NSBoxType::Custom);
    filled.setTitlePosition(NSTitlePosition::NoTitle);
    filled.setBorderWidth(0.0);
    filled.setCornerRadius(radius);
    filled.setFillColor(color);
    filled.setContentViewMargins(CGSize::new(0.0, 0.0));
    filled
}

pub(super) fn as_view(view: &NSView) -> Retained<NSView> {
    view.retain()
}
