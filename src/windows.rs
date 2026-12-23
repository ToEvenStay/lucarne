//! Fenêtres d'une app : les lister, les photographier, les activer, les fermer.

use crate::ax::Element;
use crate::sky;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGInterpolationQuality, CGWindowListCopyWindowInfo, CGWindowListOption,
};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// En dessous, ce n'est pas une fenêtre que l'on cherche à retrouver.
const SMALLEST: f64 = 60.0;
/// Recherche des fenêtres des autres bureaux : bornée, car elle tâtonne.
const SEARCH_LIMIT: Duration = Duration::from_millis(150);
const SEARCH_NUMBERS: u64 = 1000;
const SEARCH_ATTEMPTS: u8 = 3;

#[derive(Clone)]
pub struct Window {
    pub id: u32,
    pub pid: i32,
    pub title: String,
    pub size: CGSize,
    pub minimized: bool,
    /// Absent pour une fenêtre d'un autre bureau que l'accessibilité n'a encore jamais vue.
    element: Option<Element>,
}

/// Image prête à dessiner, que l'on fait passer d'un thread à l'autre.
#[derive(Clone)]
pub struct Thumbnail(CFRetained<CGImage>);

// SAFETY: une CGImage est immuable.
unsafe impl Send for Thumbnail {}
unsafe impl Sync for Thumbnail {}

impl Thumbnail {
    pub fn image(&self) -> &CGImage {
        &self.0
    }
}

/// Processus en cours de l'app située à ce chemin.
pub fn processes(path: &str) -> Vec<i32> {
    let path = path.trim_end_matches('/');
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    let matches = |app: &NSRunningApplication| {
        app.bundleURL().and_then(|u| u.path()).is_some_and(|p| p.to_string().trim_end_matches('/') == path)
    };
    running.iter().filter(|a| matches(a)).map(|a| a.processIdentifier()).collect()
}

/// Fenêtres dans leur ordre de création : chacune garde sa place d'une fois à l'autre.
pub fn list(pids: &[i32]) -> Vec<Window> {
    let mut windows: Vec<Window> = Vec::new();
    for &pid in pids {
        let here = Element::app(pid).elements("AXWindows");
        windows.extend(here.into_iter().filter_map(|e| describe(pid, e)));
        let known: Vec<u32> = windows.iter().map(|w| w.id).collect();
        windows.extend(elsewhere(pid, &known));
    }
    windows.sort_by_key(|w| w.id);
    windows.dedup_by_key(|w| w.id);
    windows
}

fn describe(pid: i32, element: Element) -> Option<Window> {
    let id = element.window_id()?;
    let minimized = element.flag("AXMinimized");
    // Une fenêtre réduite s'annonce comme un simple dialogue. Les palettes et
    // calques invisibles, eux, n'ont pas de bouton de fermeture.
    let real = minimized
        || element.string("AXSubrole").as_deref() == Some("AXStandardWindow")
        || element.element("AXCloseButton").is_some();
    let (_, size) = element.frame()?;
    if !real || size.width < SMALLEST || size.height < SMALLEST {
        return None;
    }
    let title = element.string("AXTitle").unwrap_or_default().trim().to_owned();
    Some(Window { id, pid, title, size, minimized, element: Some(element) })
}

/// Fenêtres des bureaux non affichés, que l'app ne liste pas elle-même.
fn elsewhere(pid: i32, known: &[u32]) -> Vec<Window> {
    /// Élément trouvé, ou nombre de recherches infructueuses.
    type Memory = HashMap<u32, Result<Element, u8>>;
    static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);

    let current = sky::current_spaces();
    let hidden = |id: &u32| {
        let spaces = sky::spaces_of(*id);
        !spaces.is_empty() && !spaces.iter().any(|s| current.contains(s))
    };
    let mut seen = on_server(pid);
    seen.retain(|w| !known.contains(&w.id) && hidden(&w.id));
    let mut missing: Vec<u32> = seen.iter().map(|w| w.id).collect();
    if missing.is_empty() {
        return Vec::new();
    }

    let mut memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    let memory = memory.get_or_insert_default();
    let mut found = Vec::new();
    missing.retain(|id| match memory.get(id) {
        Some(Ok(element)) if element.window_id() == Some(*id) => {
            found.push(element.clone());
            false
        }
        Some(Err(attempts)) => *attempts < SEARCH_ATTEMPTS,
        _ => true,
    });
    let start = Instant::now();
    for number in 0..SEARCH_NUMBERS {
        if missing.is_empty() || start.elapsed() > SEARCH_LIMIT {
            break;
        }
        let Some(element) = Element::numbered(pid, number) else { continue };
        let Some(id) = element.window_id().filter(|id| missing.contains(id)) else { continue };
        // Un bouton connaît aussi sa fenêtre : on ne garde que la fenêtre elle-même.
        if element.string("AXRole").as_deref() == Some("AXWindow") {
            missing.retain(|m| *m != id);
            memory.insert(id, Ok(element.clone()));
            found.push(element);
        }
    }
    for id in missing {
        let attempts = memory.get(&id).and_then(|m| m.as_ref().err()).map_or(1, |n| n + 1);
        memory.insert(id, Err(attempts));
    }
    let complete = |window: Window| match found.iter().find(|e| e.window_id() == Some(window.id)) {
        Some(element) => describe(pid, element.clone()),
        // Sans titre, c'est presque toujours une fenêtre interne de l'app.
        None => (!window.title.is_empty()).then_some(window),
    };
    seen.into_iter().filter_map(complete).collect()
}

/// Fenêtres ordinaires d'un processus, d'après le serveur graphique.
fn on_server(pid: i32) -> Vec<Window> {
    let Some(all) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionAll, 0) else { return Vec::new() };
    // SAFETY: la fonction rend un tableau de dictionnaires.
    let all = unsafe { CFRetained::cast_unchecked::<objc2_core_foundation::CFArray<CFType>>(all) };
    let number = |d: &CFRetained<CFDictionary>, key: &str| {
        sky::lookup(d.clone(), key)?.downcast::<CFNumber>().ok()?.as_f64()
    };
    let suits = |d: CFRetained<CFDictionary>| {
        let bounds = sky::lookup(d.clone(), "kCGWindowBounds")?.downcast::<CFDictionary>().ok()?;
        let size = CGSize::new(number(&bounds, "Width")?, number(&bounds, "Height")?);
        let ordinary = number(&d, "kCGWindowOwnerPID")? as i32 == pid && number(&d, "kCGWindowLayer")? == 0.0;
        if !ordinary || size.width < SMALLEST || size.height < SMALLEST {
            return None;
        }
        let id = number(&d, "kCGWindowNumber")? as u32;
        let title = sky::lookup(d, "kCGWindowName").and_then(|v| v.downcast::<CFString>().ok());
        let title = title.map(|t| t.to_string()).unwrap_or_default();
        Some(Window { id, pid, title, size, minimized: false, element: None })
    };
    all.iter().filter_map(|v| suits(v.downcast::<CFDictionary>().ok()?)).collect()
}

/// Photographie une fenêtre, réduite à `height` pixels de haut.
pub fn thumbnail(id: u32, height: f64) -> Option<Thumbnail> {
    let image = sky::capture(id)?;
    let (w, h) = (CGImage::width(Some(&image)) as f64, CGImage::height(Some(&image)) as f64);
    if w < 1.0 || h < 1.0 {
        return None;
    }
    let scale = (height / h).min(1.0);
    let size = CGSize::new((w * scale).round().max(1.0), (h * scale).round().max(1.0));
    let own = CGImage::color_space(Some(&image));
    let context = own
        .as_deref()
        .and_then(|space| bitmap(size, space))
        .or_else(|| bitmap(size, &*CGColorSpace::new_device_rgb()?))?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    CGContext::draw_image(Some(&context), CGRect::new(CGPoint::ZERO, size), Some(&image));
    CGBitmapContextCreateImage(Some(&context)).map(Thumbnail)
}

fn bitmap(size: CGSize, space: &CGColorSpace) -> Option<CFRetained<CGContext>> {
    let alpha = CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: sans tampon fourni, CoreGraphics alloue et gère la mémoire.
    unsafe {
        CGBitmapContextCreate(
            std::ptr::null_mut(),
            size.width as usize,
            size.height as usize,
            8,
            0,
            Some(space),
            alpha,
        )
    }
}

impl Window {
    pub fn focus(&self) {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(self.pid);
        if let Some(app) = app.as_ref().filter(|a| a.isHidden()) {
            app.unhide();
        }
        if self.minimized {
            self.set_minimized(false);
        }
        if !sky::bring_to_front(self.pid, self.id)
            && let Some(app) = &app
        {
            app.activateWithOptions(NSApplicationActivationOptions::empty());
        }
        if let Some(element) = &self.element {
            element.perform("AXRaise");
        }
    }

    /// Peut-on la fermer et la réduire à distance ?
    pub fn controllable(&self) -> bool {
        self.element.is_some()
    }

    /// Équivaut à cliquer sur le bouton rouge : l'app peut demander d'enregistrer.
    pub fn close(&self) {
        if let Some(button) = self.element.as_ref().and_then(|e| e.element("AXCloseButton")) {
            button.perform("AXPress");
        }
    }

    pub fn toggle_minimized(&self) {
        self.set_minimized(!self.minimized);
    }

    fn set_minimized(&self, on: bool) {
        if let Some(element) = &self.element {
            element.set_flag("AXMinimized", on);
        }
    }
}
