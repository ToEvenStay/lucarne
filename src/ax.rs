//! Accès sûr à l'API d'accessibilité de macOS : lire et piloter les éléments des autres apps.

use objc2_application_services::{AXError, AXIsProcessTrusted, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFData, CFRetained, CFString, CFType, CFURL, CFURLPathStyle, CGPoint, CGSize,
};
use std::ffi::c_void;
use std::ptr::{NonNull, null};

/// Une app figée ne doit pas nous figer : au-delà, l'appel échoue.
const TIMEOUT: f32 = 0.4;

unsafe extern "C" {
    // Fonctions non documentées, mais stables et utilisées par tous les outils de ce genre.
    fn _AXUIElementGetWindow(element: &AXUIElement, id: *mut u32) -> AXError;
    fn _AXUIElementCreateWithRemoteToken(token: &CFData) -> Option<NonNull<AXUIElement>>;
}

#[derive(Clone)]
pub struct Element(CFRetained<AXUIElement>);

// SAFETY: un AXUIElement est une référence immuable vers un objet distant ;
// ses fonctions s'appellent depuis n'importe quel thread.
unsafe impl Send for Element {}
unsafe impl Sync for Element {}

pub fn trusted() -> bool {
    // SAFETY: simple lecture d'état.
    unsafe { AXIsProcessTrusted() }
}

/// Applique le délai maximal à tous les appels de ce processus.
pub fn limit_waiting() {
    // SAFETY: l'élément « système » porte le réglage global.
    unsafe { AXUIElement::new_system_wide().set_messaging_timeout(TIMEOUT) };
}

impl Element {
    pub fn app(pid: i32) -> Self {
        // SAFETY: un pid inexistant donne un élément dont les appels échouent.
        Self(unsafe { AXUIElement::new_application(pid) })
    }

    /// Élément désigné par son numéro interne : seul moyen d'atteindre une
    /// fenêtre d'un autre bureau, que l'app ne liste pas.
    pub fn numbered(pid: i32, number: u64) -> Option<Self> {
        let mut token = [0u8; 20];
        token[0..4].copy_from_slice(&pid.to_ne_bytes());
        token[8..12].copy_from_slice(&0x636f_636f_u32.to_ne_bytes());
        token[12..20].copy_from_slice(&number.to_ne_bytes());
        // SAFETY: les données sont copiées ; la fonction rend une référence qui nous appartient.
        unsafe {
            let data = CFData::new(None, token.as_ptr(), token.len() as isize)?;
            _AXUIElementCreateWithRemoteToken(&data).map(|e| Self(CFRetained::from_raw(e)))
        }
    }

    pub fn raw(&self) -> &AXUIElement {
        &self.0
    }

    fn get(&self, name: &str) -> Option<CFRetained<CFType>> {
        let mut value: *const CFType = null();
        // SAFETY: en cas de succès, la valeur rendue nous appartient.
        unsafe {
            let error = self.0.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut value));
            if error != AXError::Success {
                return None;
            }
            NonNull::new(value.cast_mut()).map(|v| CFRetained::from_raw(v))
        }
    }

    pub fn string(&self, name: &str) -> Option<String> {
        self.get(name)?.downcast::<CFString>().ok().map(|s| s.to_string())
    }

    pub fn flag(&self, name: &str) -> bool {
        self.get(name).and_then(|v| v.downcast::<CFBoolean>().ok()).is_some_and(|b| b.as_bool())
    }

    pub fn path(&self, name: &str) -> Option<String> {
        let url = self.get(name)?.downcast::<CFURL>().ok()?;
        url.file_system_path(CFURLPathStyle::CFURLPOSIXPathStyle).map(|p| p.to_string())
    }

    pub fn element(&self, name: &str) -> Option<Element> {
        self.get(name)?.downcast::<AXUIElement>().ok().map(Element)
    }

    pub fn elements(&self, name: &str) -> Vec<Element> {
        let Some(array) = self.get(name).and_then(|v| v.downcast::<CFArray>().ok()) else {
            return Vec::new();
        };
        // SAFETY: tout tableau contient des objets CF ; on vérifie ensuite leur type.
        let array = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(array) };
        array.iter().filter_map(|v| v.downcast::<AXUIElement>().ok().map(Element)).collect()
    }

    /// Position et taille, avec l'origine en haut à gauche de l'écran principal.
    pub fn frame(&self) -> Option<(CGPoint, CGSize)> {
        let (mut point, mut size) = (CGPoint::ZERO, CGSize::ZERO);
        self.value("AXPosition", AXValueType::CGPoint, NonNull::from(&mut point).cast())?;
        self.value("AXSize", AXValueType::CGSize, NonNull::from(&mut size).cast())?;
        Some((point, size))
    }

    fn value(&self, name: &str, kind: AXValueType, out: NonNull<c_void>) -> Option<()> {
        let value = self.get(name)?.downcast::<AXValue>().ok()?;
        // SAFETY: `frame` passe un pointeur du type annoncé par `kind`.
        unsafe { value.value(kind, out) }.then_some(())
    }

    pub fn set_flag(&self, name: &str, on: bool) -> bool {
        // SAFETY: l'attribut et la valeur sont des objets CF valides.
        unsafe {
            self.0.set_attribute_value(&CFString::from_str(name), CFBoolean::new(on)) == AXError::Success
        }
    }

    pub fn perform(&self, action: &str) -> bool {
        // SAFETY: une action inconnue rend simplement une erreur.
        unsafe { self.0.perform_action(&CFString::from_str(action)) == AXError::Success }
    }

    /// Numéro de la fenêtre pour le serveur graphique.
    pub fn window_id(&self) -> Option<u32> {
        let mut id = 0;
        // SAFETY: `id` est un entier valide pour la durée de l'appel.
        let error = unsafe { _AXUIElementGetWindow(&self.0, &mut id) };
        (error == AXError::Success && id != 0).then_some(id)
    }
}
