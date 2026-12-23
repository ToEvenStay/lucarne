//! Panneau flottant au-dessus du Dock, qui ne prend jamais la main sur l'app active.

use crate::board::Board;
use crate::layout::rect;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, available};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAutoresizingMaskOptions, NSBackingStoreType,
    NSColor, NSGlassEffectView, NSPanel, NSPopUpMenuWindowLevel, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_core_foundation::CGRect;
use std::cell::Cell;
use std::rc::Rc;

const RADIUS: f64 = 20.0;
const FADE: f64 = 0.12;

pub struct Panel {
    panel: Retained<NSPanel>,
    pub board: Retained<Board>,
    visible: Rc<Cell<bool>>,
}

impl Panel {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let frame = rect(0.0, 0.0, 10.0, 10.0);
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        let board = Board::new(mtm);
        board.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        // SAFETY: `Panel` garde la fenêtre en vie, elle ne doit pas se libérer seule.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setLevel(NSPopUpMenuWindowLevel);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setHidesOnDeactivate(false);
        panel.setAcceptsMouseMovedEvents(true);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setContentView(Some(&background(&board, mtm)));
        Self { panel, board, visible: Rc::default() }
    }

    pub fn show(&self, frame: CGRect) {
        self.panel.setFrame_display(frame, true);
        self.panel.invalidateShadow();
        if !self.visible.replace(true) {
            self.panel.setAlphaValue(0.0);
            self.panel.orderFrontRegardless();
            self.fade(1.0, || {});
        }
    }

    /// `at_once` quand l'utilisateur a choisi : la fenêtre visée doit apparaître sans voile.
    pub fn hide(&self, at_once: bool) {
        if !self.visible.replace(false) {
            return;
        }
        if at_once {
            self.panel.orderOut(None);
            return;
        }
        let (panel, visible) = (self.panel.clone(), self.visible.clone());
        self.fade(0.0, move || {
            // Le panneau a pu être rouvert pendant le fondu.
            if !visible.get() {
                panel.orderOut(None);
            }
        });
    }

    pub fn frame(&self) -> CGRect {
        self.panel.frame()
    }

    fn fade(&self, alpha: f64, then: impl Fn() + 'static) {
        let panel = self.panel.clone();
        let changes = RcBlock::new(move |context: std::ptr::NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passe un contexte valide pour la durée du bloc.
            unsafe { context.as_ref() }.setDuration(FADE);
            panel.animator().setAlphaValue(alpha);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, Some(&RcBlock::new(then)));
    }
}

/// Verre de macOS 26, ou matériau translucide des versions précédentes.
fn background(board: &Board, mtm: MainThreadMarker) -> Retained<NSView> {
    if available!(macos = 26.0) {
        let glass = NSGlassEffectView::new(mtm);
        glass.setCornerRadius(RADIUS);
        glass.setContentView(Some(board));
        return Retained::into_super(glass);
    }
    let effect = NSVisualEffectView::new(mtm);
    effect.setMaterial(NSVisualEffectMaterial::Popover);
    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect.setState(NSVisualEffectState::Active);
    effect.setWantsLayer(true);
    if let Some(layer) = effect.layer() {
        layer.setCornerRadius(RADIUS);
        layer.setMasksToBounds(true);
    }
    board.setFrame(effect.bounds());
    effect.addSubview(board.as_super());
    Retained::into_super(effect)
}
