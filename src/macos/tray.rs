//! The tray: a floating panel against the System Settings window of the
//! current step, with the instruction and the app.
//!
//! Its top row is the instruction with a close button, after a cue that
//! points at the window the step is about. Under it is the app. Before macOS
//! 27.3 the app drags like a file from Finder, and the list takes it as the
//! app's bundle. From macOS 27.3 the user adds the app with the list's +
//! button, so the app only shows how far along the user is. The tray takes
//! clicks, but it never activates the host, so System Settings stays in
//! front.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use objc2::{
    define_class, msg_send, rc::Retained, runtime::ProtocolObject, DefinedClass, MainThreadMarker,
    MainThreadOnly, Message,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAnimatablePropertyContainer, NSBackingStoreType,
    NSColor, NSCursor, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSFloatingWindowLevel, NSFont, NSFontWeightRegular, NSImage,
    NSImageSymbolConfiguration, NSImageView, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSPanel, NSResponder, NSStackView, NSTextField, NSView, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSArray, NSBundle, NSEdgeInsets, NSObject, NSObjectProtocol, NSString, NSURL,
};

use super::views::{
    animate, as_view, attributed, background, dots, filled_box, fix_size, fix_width,
    horizontal_stack, pin, reduce_motion, semibold, symbol, vertical_stack, warning,
};
use crate::{geometry::Size, layout::Edge, text::Span};

/// The tray's width when it does not lie along a window as wide as it.
pub const WIDTH: f64 = 320.0;

const PADDING_X: f64 = 12.0;
const PADDING_TOP: f64 = 10.0;
const PADDING_BOTTOM: f64 = 12.0;
/// The cue before the instruction, and the close button after it.
const SIDE_WIDTH: f64 = 18.0;
const ROW_SPACING: f64 = 6.0;
/// The app's tile: its height, its icon, and the gap around them.
const TILE_HEIGHT: f64 = 44.0;
const TILE_ICON: f64 = 32.0;
const TILE_INSET: f64 = 6.0;
const TILE_RADIUS: f64 = 12.0;
/// The image under the pointer while the app is dragged.
const DRAG_IMAGE: f64 = 48.0;
/// Seconds for the tray, or a new step's content, to fade in.
const FADE_SECONDS: f64 = 0.22;
/// Seconds for the tray to move to a new step's place.
const MOVE_SECONDS: f64 = 0.3;

/// The app the tray offers: its bundle, or its executable when it does not
/// run from one.
pub struct TrayApp {
    pub path: PathBuf,
    pub name: String,
}

impl TrayApp {
    /// The running app.
    pub fn current() -> Option<Self> {
        let bundle = NSBundle::mainBundle().bundlePath().to_string();
        let path = if bundle.ends_with(".app") {
            PathBuf::from(bundle)
        } else {
            std::env::current_exe().ok()?
        };
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())?;
        Some(Self { path, name })
    }
}

/// What the app's tile does.
pub enum Tile {
    /// The user drags the app into the list.
    Drag,
    /// The app only shows progress: `index` is the current step of `count`.
    Progress { index: usize, count: usize },
}

pub struct TrayContent {
    /// The drop did not work: the instruction is a warning.
    pub warning: bool,
    /// Shown above the instruction in the system's red, for a grant that
    /// falls short.
    pub notice: Option<String>,
    pub instruction: Vec<Span>,
    pub reason: Option<String>,
    /// `None` leaves the tray with the instruction alone, where there is
    /// little room.
    pub tile: Option<Tile>,
    /// The close button's accessibility label.
    pub close: String,
    pub width: f64,
}

/// What the user did in the tray since it was last asked.
#[derive(Default)]
struct Signals {
    /// Where a window took the app, in AppKit coordinates.
    dropped: Cell<Option<CGPoint>>,
    /// The user closed the tray.
    dismissed: Cell<bool>,
}

pub struct Tray {
    mtm: MainThreadMarker,
    panel: Retained<NSPanel>,
    stack: Retained<NSStackView>,
    app: TrayApp,
    signals: Rc<Signals>,
    size: Size,
    /// The frame the tray is at or moving to, in AppKit coordinates.
    frame: Cell<Option<CGRect>>,
    /// The next move goes to a new step's place, so it animates.
    moved: Cell<bool>,
    /// The cue before the instruction, unless it is a warning sign.
    cue: Option<Retained<NSImageView>>,
}

impl Tray {
    pub fn new(mtm: MainThreadMarker, app: TrayApp) -> Self {
        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(320.0, 100.0));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // A non-activating panel takes the clicks that start a drag without
        // bringing the host forward, which would hide System Settings' list.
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
        // SAFETY: Rust owns the panel; AppKit must not release it again on
        // close.
        unsafe { panel.setReleasedWhenClosed(false) };

        let stack = vertical_stack(mtm, 8.0);
        stack.setEdgeInsets(NSEdgeInsets {
            top: PADDING_TOP,
            left: PADDING_X,
            bottom: PADDING_BOTTOM,
            right: PADDING_X,
        });
        panel.setContentView(Some(&background(mtm, &stack)));

        Self {
            mtm,
            panel,
            stack,
            app,
            signals: Rc::new(Signals::default()),
            size: Size {
                width: 320.0,
                height: 100.0,
            },
            frame: Cell::new(None),
            moved: Cell::new(false),
            cue: None,
        }
    }

    /// Names the tray for VoiceOver.
    pub fn set_title(&self, title: &str) {
        self.panel.setTitle(&NSString::from_str(title));
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn set_content(&mut self, content: &TrayContent) {
        let mtm = self.mtm;
        for view in self.stack.arrangedSubviews() {
            self.stack.removeArrangedSubview(&view);
            view.removeFromSuperview();
        }
        let inner = content.width - PADDING_X * 2.0;
        if let Some(notice) = &content.notice {
            self.stack.addArrangedSubview(&warning(mtm, notice, inner));
        }
        let (row, cue) = self.instruction_row(content, inner);
        self.cue = cue;
        self.stack.addArrangedSubview(&row);
        let tile = content.tile.as_ref().map(|tile| match *tile {
            Tile::Drag => DragTile::view(mtm, &self.app, self.signals.clone(), inner),
            Tile::Progress { index, count } => progress_tile(mtm, &self.app, index, count, inner),
        });
        if let Some(tile) = tile {
            self.stack.addArrangedSubview(&tile);
        }

        let height = self.stack.fittingSize().height.ceil();
        self.size = Size {
            width: content.width,
            height,
        };
        self.moved.set(true);
        if self.panel.isVisible() && !reduce_motion() {
            self.stack.setAlphaValue(0.0);
            let stack = self.stack.clone();
            animate(FADE_SECONDS, move || stack.animator().setAlphaValue(1.0));
        }
    }

    /// Turns the cue toward the window the tray lies against, from `edge`
    /// of it.
    pub fn point(&self, edge: Edge) {
        let Some(cue) = &self.cue else {
            return;
        };
        let name = match edge {
            Edge::Below => "arrow.up",
            Edge::Above => "arrow.down",
            Edge::Right => "arrow.left",
            Edge::Left => "arrow.right",
        };
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(name),
            None,
        );
        cue.setImage(image.as_deref());
    }

    /// The cue, the instruction with its reason, and the close button. Also
    /// returns the cue, unless it is a warning sign.
    fn instruction_row(
        &self,
        content: &TrayContent,
        width: f64,
    ) -> (Retained<NSStackView>, Option<Retained<NSImageView>>) {
        let mtm = self.mtm;
        let (name, color) = if content.warning {
            (
                "exclamationmark.triangle.fill",
                NSColor::systemOrangeColor(),
            )
        } else {
            ("arrow.up", NSColor::controlAccentColor())
        };
        let cue = symbol(mtm, name, 13.0, &color);
        fix_size(&cue, SIDE_WIDTH, SIDE_WIDTH);
        let pointing = (!content.warning).then(|| cue.clone());

        let text_width = width - (SIDE_WIDTH + ROW_SPACING) * 2.0;
        let text = vertical_stack(mtm, 2.0);
        let instruction = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
        instruction.setAttributedStringValue(&attributed(&content.instruction));
        instruction.setSelectable(false);
        fix_width(&instruction, text_width);
        text.addArrangedSubview(&instruction);
        if let Some(reason) = &content.reason {
            let reason = NSTextField::wrappingLabelWithString(&NSString::from_str(reason), mtm);
            reason.setFont(Some(&NSFont::systemFontOfSize(11.0)));
            reason.setTextColor(Some(&NSColor::secondaryLabelColor()));
            reason.setSelectable(false);
            fix_width(&reason, text_width);
            text.addArrangedSubview(&reason);
        }

        let close = CloseButton::view(mtm, &content.close, self.signals.clone());
        let row = horizontal_stack(mtm, &[&cue, &text, &close], ROW_SPACING);
        row.setAlignment(NSLayoutAttribute::Top);
        fix_width(&row, width);
        (row, pointing)
    }

    /// Where a window took the app since the last call, in AppKit
    /// coordinates. It can be any app's window.
    pub fn take_dropped(&self) -> Option<CGPoint> {
        self.signals.dropped.take()
    }

    /// Whether the user closed the tray since the last call.
    pub fn take_dismissed(&self) -> bool {
        self.signals.dismissed.replace(false)
    }

    /// Shows the tray at `frame`, in AppKit coordinates. It fades in when it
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
        if self.frame.replace(Some(frame)) == Some(frame) {
            return;
        }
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

struct CloseIvars {
    signals: Rc<Signals>,
}

// The tray's views take their clicks themselves rather than through
// NSButton: the tray's panel never becomes key, and they must work on the
// first click. Each answers hit tests for its whole frame, so the labels and
// images inside do not take the mouse.
//
// No `#[name]`: objc2 then makes class names unique to this crate and its
// version, so two copies of the crate in one binary do not collide.
define_class!(
    /// The close button: a circled cross that closes the tray on release.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CloseIvars]
    struct CloseButton;

    impl CloseButton {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: CGPoint) -> Option<Retained<NSView>> {
            // SAFETY: NSView's own method, with its signature.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(self.retain()))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            if contains(self.bounds(), at) {
                self.ivars().signals.dismissed.set(true);
            }
        }

        /// VoiceOver presses the button through this, not the mouse.
        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            self.ivars().signals.dismissed.set(true);
            true
        }
    }

    unsafe impl NSObjectProtocol for CloseButton {}
);

impl CloseButton {
    fn view(mtm: MainThreadMarker, label: &str, signals: Rc<Signals>) -> Retained<NSView> {
        let this = mtm.alloc::<Self>().set_ivars(CloseIvars { signals });
        // SAFETY: NSView's `init`, on an object whose ivars are set.
        let button: Retained<Self> = unsafe { msg_send![super(this), init] };
        button.setAccessibilityElement(true);
        // SAFETY: a constant string of AppKit.
        button.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
        button.setAccessibilityLabel(Some(&NSString::from_str(label)));
        button.setTranslatesAutoresizingMaskIntoConstraints(false);
        fix_size(&button, SIDE_WIDTH, SIDE_WIDTH);

        let image = NSImageView::new(mtm);
        image.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("xmark.circle.fill"),
                None,
            )
            .as_deref(),
        );
        // The button speaks for its image.
        image.setAccessibilityElement(false);
        // SAFETY: a constant of AppKit.
        let regular = unsafe { NSFontWeightRegular };
        image.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(14.0, regular),
        ));
        image.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
        image.setTranslatesAutoresizingMaskIntoConstraints(false);
        button.addSubview(&image);
        pin(&image, &button);
        Retained::into_super(button)
    }
}

struct TileIvars {
    /// The bundle, as the file URL the list takes.
    url: Retained<NSURL>,
    icon: Retained<NSImage>,
    signals: Rc<Signals>,
    /// A drag started during the current press.
    dragging: Cell<bool>,
}

define_class!(
    /// The app's tile. Pressing and moving it starts a drag of the app's
    /// bundle.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TileIvars]
    struct DragTile;

    impl DragTile {
        /// The first click goes to the tile even though the host is not
        /// active, so one press starts the drag.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: CGPoint) -> Option<Retained<NSView>> {
            // SAFETY: NSView's own method, with its signature.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(self.retain()))
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.ivars().dragging.set(false);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if !self.ivars().dragging.replace(true) {
                self.begin_drag(event);
            }
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::openHandCursor());
        }
    }

    unsafe impl NSObjectProtocol for DragTile {}

    unsafe impl NSDraggingSource for DragTile {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn source_operation_mask(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> NSDragOperation {
            // The list asks for one of these; Finder's drags offer all three.
            NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Generic
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, session: &NSDraggingSession, _at: CGPoint, operation: NSDragOperation) {
            if operation != NSDragOperation::None {
                // The pointer decides which window takes the drop.
                let at = session.draggingLocation();
                self.ivars().signals.dropped.set(Some(at));
            }
        }
    }
);

impl DragTile {
    fn view(
        mtm: MainThreadMarker,
        app: &TrayApp,
        signals: Rc<Signals>,
        width: f64,
    ) -> Retained<NSView> {
        let path = NSString::from_str(&app.path.to_string_lossy());
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
        let this = mtm.alloc::<Self>().set_ivars(TileIvars {
            url: NSURL::fileURLWithPath(&path),
            icon: icon.clone(),
            signals,
            dragging: Cell::new(false),
        });
        // SAFETY: NSView's `init`, on an object whose ivars are set.
        let tile: Retained<Self> = unsafe { msg_send![super(this), init] };
        let hand = symbol(mtm, "hand.draw", 14.0, &NSColor::secondaryLabelColor());
        let tile = Retained::into_super(tile);
        fill_tile(mtm, &tile, &icon, &app.name, &hand, width);
        tile
    }

    fn begin_drag(&self, event: &NSEvent) {
        let ivars = self.ivars();
        let writer = ProtocolObject::from_ref(&*ivars.url);
        let item = NSDraggingItem::initWithPasteboardWriter(self.mtm().alloc(), writer);
        let at = self.convertPoint_fromView(event.locationInWindow(), None);
        let frame = CGRect::new(
            CGPoint::new(at.x - DRAG_IMAGE / 2.0, at.y - DRAG_IMAGE / 2.0),
            CGSize::new(DRAG_IMAGE, DRAG_IMAGE),
        );
        // SAFETY: an image is valid dragging contents.
        unsafe { item.setDraggingFrame_contents(frame, Some(&ivars.icon)) };
        let items = NSArray::from_retained_slice(&[item]);
        let session = self.beginDraggingSessionWithItems_event_source(
            &items,
            event,
            ProtocolObject::from_ref(self),
        );
        session.setAnimatesToStartingPositionsOnCancelOrFail(true);
    }
}

/// The app's tile from macOS 27.3: the app and the progress dots.
fn progress_tile(
    mtm: MainThreadMarker,
    app: &TrayApp,
    index: usize,
    count: usize,
    width: f64,
) -> Retained<NSView> {
    let icon = NSWorkspace::sharedWorkspace()
        .iconForFile(&NSString::from_str(&app.path.to_string_lossy()));
    let tile = NSView::new(mtm);
    fill_tile(
        mtm,
        &tile,
        &icon,
        &app.name,
        &dots(mtm, index, count),
        width,
    );
    tile
}

/// Lays out a tile: a rounded fill with the app's icon and name, and
/// `trailing` at the far end.
fn fill_tile(
    mtm: MainThreadMarker,
    tile: &NSView,
    icon: &NSImage,
    name: &str,
    trailing: &NSView,
    width: f64,
) {
    tile.setTranslatesAutoresizingMaskIntoConstraints(false);
    fix_size(tile, width, TILE_HEIGHT);

    let fill = filled_box(mtm, &NSColor::controlBackgroundColor(), TILE_RADIUS);
    fill.setBorderWidth(0.5);
    fill.setBorderColor(&NSColor::separatorColor());

    let image = NSImageView::new(mtm);
    image.setImage(Some(icon));
    fix_size(&image, TILE_ICON, TILE_ICON);
    let name = NSTextField::labelWithString(&NSString::from_str(name), mtm);
    name.setFont(Some(&NSFont::systemFontOfSize_weight(14.0, semibold())));
    name.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    let row = horizontal_stack(mtm, &[&image, &name, trailing], 10.0);
    row.setEdgeInsets(NSEdgeInsets {
        top: 0.0,
        left: TILE_INSET,
        bottom: 0.0,
        right: TILE_INSET + 4.0,
    });

    for view in [as_view(&fill), as_view(&row)] {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        tile.addSubview(&view);
        pin(&view, tile);
    }
}

fn contains(rect: CGRect, point: CGPoint) -> bool {
    (rect.origin.x..=rect.origin.x + rect.size.width).contains(&point.x)
        && (rect.origin.y..=rect.origin.y + rect.size.height).contains(&point.y)
}
