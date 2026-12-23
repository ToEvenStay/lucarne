//! Les deux autorisations de macOS dont Lucarne a besoin, et la fenêtre qui les explique.

use crate::app::Delegate;
use crate::ax;
use crate::lang::t;
use crate::layout::rect;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSBackingStoreType, NSButton, NSColor, NSFont, NSFontWeightSemibold, NSTextField, NSView, NSWindow,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSBundle, NSString, NSURL};

const WIDTH: f64 = 520.0;
const HEIGHT: f64 = 300.0;

pub fn screen() -> bool {
    CGPreflightScreenCaptureAccess()
}

pub fn all() -> bool {
    ax::trusted() && screen()
}

/// Fait apparaître Lucarne dans la liste des Réglages, puis ouvre cette liste.
pub fn request_accessibility() {
    // SAFETY: la clé attend un booléen.
    unsafe {
        let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
    }
    open_settings("Privacy_Accessibility");
}

pub fn request_screen() {
    CGRequestScreenCaptureAccess();
    open_settings("Privacy_ScreenCapture");
}

pub fn open_settings(pane: &str) {
    let address = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(&address)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// macOS n'applique l'autorisation d'écran qu'au lancement suivant de l'app.
pub fn relaunch() {
    let path = NSBundle::mainBundle().bundlePath().to_string();
    let script = "while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; open \"$0\"";
    let pid = std::process::id().to_string();
    let _ = std::process::Command::new("/bin/sh").args(["-c", script, &path, &pid]).spawn();
}

pub struct Guide {
    pub window: Retained<NSWindow>,
    accessibility: Row,
    screen: Row,
}

struct Row {
    button: Retained<NSButton>,
    granted: Retained<NSTextField>,
}

impl Guide {
    pub fn new(target: &Delegate) -> Self {
        let mtm = target.mtm();
        // SAFETY: initialiseur désigné ; `Guide` garde la fenêtre en vie.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(0.0, 0.0, WIDTH, HEIGHT),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&NSString::from_str("Lucarne"));
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, WIDTH, HEIGHT));
        window.setContentView(Some(&view));

        let text = |content: &str, size: f64, strong: bool, frame: (f64, f64, f64, f64)| {
            let label = NSTextField::wrappingLabelWithString(&NSString::from_str(content), mtm);
            label.setFrame(rect(frame.0, frame.1, frame.2, frame.3));
            label.setSelectable(false);
            // SAFETY: constante exportée par AppKit.
            let weight = unsafe { NSFontWeightSemibold };
            let font = if strong {
                NSFont::systemFontOfSize_weight(size, weight)
            } else {
                NSFont::systemFontOfSize(size)
            };
            label.setFont(Some(&font));
            if !strong {
                label.setTextColor(Some(&NSColor::secondaryLabelColor()));
            }
            view.addSubview(&label);
            label
        };
        let button = |title: &str, action: Sel, frame: (f64, f64, f64, f64)| {
            // SAFETY: `Delegate` implémente ces actions et vit autant que l'app.
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(target),
                    Some(action),
                    mtm,
                )
            };
            button.setFrame(rect(frame.0, frame.1, frame.2, frame.3));
            view.addSubview(&button);
            button
        };
        let row = |y: f64, title: &str, why: &str, action: Sel| {
            text(title, 13.0, true, (24.0, y + 34.0, 340.0, 18.0));
            text(why, 12.0, false, (24.0, y, 340.0, 34.0));
            let granted = text(t("Accordée", "Granted"), 13.0, true, (396.0, y + 20.0, 100.0, 18.0));
            granted.setTextColor(Some(&NSColor::systemGreenColor()));
            Row {
                button: button(t("Autoriser…", "Allow…"), action, (384.0, y + 14.0, 116.0, 30.0)), granted
            }
        };

        let title = t("Deux autorisations pour commencer", "Two permissions to get started");
        text(title, 17.0, true, (24.0, 254.0, 470.0, 24.0));
        let accessibility = row(
            182.0,
            t("Accessibilité", "Accessibility"),
            t(
                "Pour repérer l'icône survolée dans le Dock et afficher la fenêtre choisie.",
                "To see which Dock icon you point at and bring up the window you pick.",
            ),
            sel!(allowAccessibility:),
        );
        let screen = row(
            108.0,
            t("Enregistrement de l'écran", "Screen Recording"),
            t(
                "Pour dessiner les aperçus. Rien n'est enregistré, rien ne quitte ce Mac.",
                "To draw the previews. Nothing is saved, nothing leaves this Mac.",
            ),
            sel!(allowScreen:),
        );
        text(
            t(
                "Après avoir accordé l'enregistrement de l'écran, relancez Lucarne pour voir les aperçus.",
                "After allowing Screen Recording, relaunch Lucarne to see the previews.",
            ),
            12.0,
            false,
            (24.0, 24.0, 320.0, 34.0),
        );
        button(t("Relancer", "Relaunch"), sel!(relaunch:), (384.0, 28.0, 116.0, 30.0));
        window.center();
        let guide = Self { window, accessibility, screen };
        guide.refresh();
        guide
    }

    pub fn refresh(&self) {
        for (row, granted) in [(&self.accessibility, ax::trusted()), (&self.screen, screen())] {
            row.button.setHidden(granted);
            row.granted.setHidden(!granted);
        }
    }
}
