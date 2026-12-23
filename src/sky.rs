//! Fonctions privées du serveur graphique (SkyLight).
//!
//! macOS n'offre rien de public pour capturer une fenêtre réduite ni pour activer
//! une fenêtre précise d'un autre bureau. Ces fonctions sont cherchées à
//! l'exécution : si l'une disparaît, seule la fonctionnalité concernée est perdue.

use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::CGImage;
use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::OnceLock;

type Connection = unsafe extern "C" fn() -> i32;
type Capture = unsafe extern "C" fn(i32, *const u32, i32, u32) -> *mut CFArray;
type SpacesOf = unsafe extern "C" fn(i32, i32, &CFArray) -> *mut CFArray;
type Displays = unsafe extern "C" fn(i32) -> *mut CFArray;
type ProcessFor = unsafe extern "C" fn(i32, *mut Process) -> i32;
type SetFront = unsafe extern "C" fn(*const Process, u32, u32) -> i32;
type PostEvent = unsafe extern "C" fn(*const Process, *const u8) -> i32;

/// Ancien identifiant de processus, encore attendu par ces fonctions.
#[repr(C)]
#[derive(Default)]
struct Process {
    high: u32,
    low: u32,
}

const ALL_SPACES: i32 = 7;
const CAPTURE_BEST_RESOLUTION: u32 = 1 << 8;
const CAPTURE_WHOLE_WINDOW: u32 = 1 << 11;
const USER_GENERATED: u32 = 0x200;

fn symbol(name: &CStr) -> Option<NonNull<c_void>> {
    static LIBRARY: OnceLock<usize> = OnceLock::new();
    let library = *LIBRARY.get_or_init(|| {
        let path = c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight";
        // SAFETY: bibliothèque du système, jamais refermée.
        unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) as usize }
    });
    // SAFETY: recherche par nom ; un symbole absent donne un pointeur nul.
    unsafe {
        let found =
            if library == 0 { std::ptr::null_mut() } else { libc::dlsym(library as _, name.as_ptr()) };
        NonNull::new(if found.is_null() { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) } else { found })
    }
}

/// Résout un symbole une seule fois, avec la signature annoncée.
macro_rules! function {
    ($name:literal as $kind:ty) => {{
        static FOUND: OnceLock<Option<$kind>> = OnceLock::new();
        // SAFETY: la signature est celle qu'emploient les outils existants pour ce symbole.
        *FOUND.get_or_init(|| symbol($name).map(|p| unsafe { std::mem::transmute::<_, $kind>(p.as_ptr()) }))
    }};
}

fn connection() -> Option<i32> {
    // SAFETY: sans argument.
    function!(c"CGSMainConnectionID" as Connection).map(|f| unsafe { f() })
}

/// Prend possession d'un tableau rendu par une fonction « Copy » ou « Create ».
fn owned(array: *mut CFArray) -> Option<CFRetained<CFArray<CFType>>> {
    // SAFETY: le tableau nous appartient et ne contient que des objets CF.
    NonNull::new(array).map(|a| unsafe { CFRetained::cast_unchecked(CFRetained::from_raw(a)) })
}

/// Image d'une fenêtre, même réduite, masquée par d'autres ou sur un autre bureau.
pub fn capture(window: u32) -> Option<CFRetained<CGImage>> {
    let capture = function!(c"CGSHWCaptureWindowList" as Capture)?;
    let options = CAPTURE_BEST_RESOLUTION | CAPTURE_WHOLE_WINDOW;
    // SAFETY: un seul identifiant, comme annoncé.
    let images = owned(unsafe { capture(connection()?, &window, 1, options) })?;
    images.iter().next()?.downcast::<CGImage>().ok()
}

/// Bureaux qui contiennent cette fenêtre.
pub fn spaces_of(window: u32) -> Vec<i64> {
    let (Some(spaces), Some(connection)) = (function!(c"CGSCopySpacesForWindows" as SpacesOf), connection())
    else {
        return Vec::new();
    };
    let windows = CFArray::from_retained_objects(&[CFNumber::new_i32(window as i32)]);
    // SAFETY: tableau de nombres, comme attendu.
    let found = owned(unsafe { spaces(connection, ALL_SPACES, windows.as_opaque()) });
    found.iter().flat_map(|a| a.iter()).filter_map(|v| v.downcast::<CFNumber>().ok()?.as_i64()).collect()
}

/// Bureau actuellement affiché sur chaque écran.
pub fn current_spaces() -> Vec<i64> {
    let (Some(displays), Some(connection)) =
        (function!(c"CGSCopyManagedDisplaySpaces" as Displays), connection())
    else {
        return Vec::new();
    };
    // SAFETY: rend un tableau de dictionnaires, un par écran.
    let displays = owned(unsafe { displays(connection) });
    let current = |display: CFRetained<CFType>| {
        let space = lookup(display.downcast::<CFDictionary>().ok()?, "Current Space")?;
        lookup(space.downcast::<CFDictionary>().ok()?, "ManagedSpaceID")?
            .downcast::<CFNumber>()
            .ok()?
            .as_i64()
    };
    displays.iter().flat_map(|a| a.iter()).filter_map(current).collect()
}

/// Valeur d'un dictionnaire dont les clés sont des chaînes.
pub fn lookup(dictionary: CFRetained<CFDictionary>, key: &str) -> Option<CFRetained<CFType>> {
    // SAFETY: les dictionnaires passés ici viennent du système, avec des clés chaînes.
    let typed = unsafe { CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(dictionary) };
    typed.get(&CFString::from_str(key))
}

/// Met une fenêtre précise au premier plan, en changeant de bureau si besoin.
pub fn bring_to_front(pid: i32, window: u32) -> bool {
    let (Some(process_for), Some(set_front), Some(post)) = (
        function!(c"GetProcessForPID" as ProcessFor),
        function!(c"_SLPSSetFrontProcessWithOptions" as SetFront),
        function!(c"SLPSPostEventRecordTo" as PostEvent),
    ) else {
        return false;
    };
    let mut process = Process::default();
    // Événement « cette fenêtre devient la fenêtre active », à l'appui puis au relâchement.
    let mut event = [0u8; 0xf8];
    event[0x04] = 0xf8;
    event[0x3a] = 0x10;
    event[0x3c..0x40].copy_from_slice(&window.to_ne_bytes());
    event[0x20..0x30].fill(0xff);
    // SAFETY: structures à la taille et au format attendus, valides pendant les appels.
    unsafe {
        if process_for(pid, &mut process) != 0 || set_front(&process, window, USER_GENERATED) != 0 {
            return false;
        }
        for phase in [0x01, 0x02] {
            event[0x08] = phase;
            post(&process, event.as_ptr());
        }
    }
    true
}
