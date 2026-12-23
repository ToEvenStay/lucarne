//! Dock : quelle icône est survolée, et où se trouve-t-elle ?

use crate::ax::Element;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSRunningApplication, NSScreen};
use objc2_application_services::{AXError, AXObserver, AXUIElement};
use objc2_core_foundation::{
    CFRetained, CFRunLoop, CFString, CGPoint, CGRect, CGSize, kCFRunLoopCommonModes,
};
use objc2_foundation::ns_string;
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

const HOVER_CHANGED: &str = "AXSelectedChildrenChanged";

/// Bord de l'écran où se trouve le Dock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Bottom,
    Left,
    Right,
}

/// Icône d'une app en cours d'exécution.
#[derive(Clone, Debug)]
pub struct Item {
    pub path: String,
    /// En coordonnées AppKit : origine en bas à gauche de l'écran principal.
    pub frame: CGRect,
    pub edge: Edge,
}

pub struct Dock {
    pub pid: i32,
    list: Element,
    observer: CFRetained<AXObserver>,
}

/// Le Dock redémarre parfois : son pid change alors.
pub fn pid() -> Option<i32> {
    let docks = NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!("com.apple.dock"));
    docks.firstObject().map(|d| d.processIdentifier())
}

impl Dock {
    /// Suit le survol des icônes. `changed` est appelée sur le thread principal.
    pub fn watch(changed: fn()) -> Option<Self> {
        let pid = pid()?;
        let list =
            Element::app(pid).elements("AXChildren").into_iter().find(|e| is(e, "AXRole", "AXList"))?;
        let mut observer: *mut AXObserver = null_mut();
        // SAFETY: `changed` est une fonction, valable toute la durée du programme.
        unsafe {
            if AXObserver::create(pid, Some(relay), NonNull::from(&mut observer)) != AXError::Success {
                return None;
            }
            let observer = CFRetained::from_raw(NonNull::new(observer)?);
            let name = CFString::from_str(HOVER_CHANGED);
            if observer.add_notification(list.raw(), &name, changed as *mut c_void) != AXError::Success {
                return None;
            }
            CFRunLoop::main()?.add_source(Some(&observer.run_loop_source()), kCFRunLoopCommonModes);
            Some(Self { pid, list, observer })
        }
    }

    /// Icône survolée, si c'est celle d'une app ouverte.
    pub fn hovered(&self, mtm: MainThreadMarker) -> Option<Item> {
        let item = self.list.elements("AXSelectedChildren").into_iter().next()?;
        if !is(&item, "AXSubrole", "AXApplicationDockItem") || !item.flag("AXIsApplicationRunning") {
            return None;
        }
        let (list, icon) = (self.list.frame()?, item.frame()?);
        let screens = NSScreen::screens(mtm);
        let top = screens.firstObject()?.frame().size.height;
        let frame = flip(icon, top);
        let screen = screens.iter().map(|s| s.frame()).find(|f| contains(f, center(&frame)));
        Some(Item {
            path: item.path("AXURL")?,
            edge: edge(&flip(list, top), &screen.unwrap_or(frame)),
            frame,
        })
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        // SAFETY: la source a été ajoutée à cette même boucle dans `watch`.
        unsafe {
            if let Some(main) = CFRunLoop::main() {
                main.remove_source(Some(&self.observer.run_loop_source()), kCFRunLoopCommonModes);
            }
        }
    }
}

unsafe extern "C-unwind" fn relay(
    _: NonNull<AXObserver>,
    _: NonNull<AXUIElement>,
    _: NonNull<CFString>,
    changed: *mut c_void,
) {
    // SAFETY: `watch` a passé une `fn()` à cet endroit.
    let changed: fn() = unsafe { std::mem::transmute(changed) };
    changed();
}

fn is(element: &Element, attribute: &str, value: &str) -> bool {
    element.string(attribute).as_deref() == Some(value)
}

/// Passe de l'origine en haut (accessibilité) à l'origine en bas (AppKit).
fn flip((point, size): (CGPoint, CGSize), top: f64) -> CGRect {
    CGRect::new(CGPoint::new(point.x, top - point.y - size.height), size)
}

fn edge(dock: &CGRect, screen: &CGRect) -> Edge {
    if dock.size.width >= dock.size.height {
        Edge::Bottom
    } else if center(dock).x < center(screen).x {
        Edge::Left
    } else {
        Edge::Right
    }
}

pub fn center(r: &CGRect) -> CGPoint {
    CGPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0)
}

pub fn contains(r: &CGRect, p: CGPoint) -> bool {
    (r.origin.x..r.origin.x + r.size.width).contains(&p.x)
        && (r.origin.y..r.origin.y + r.size.height).contains(&p.y)
}
