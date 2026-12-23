//! Réglages, conservés par macOS dans les préférences de l'app.

use objc2_foundation::{NSUserDefaults, ns_string};

/// Hauteur d'un aperçu, en points, pour chaque taille proposée dans le menu.
const HEIGHTS: [f64; 3] = [110.0, 150.0, 210.0];

/// Afficher aussi l'aperçu quand l'app n'a qu'une fenêtre.
pub fn single() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("single"))
}

pub fn set_single(on: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, ns_string!("single"));
}

/// 0 : petite, 1 : moyenne, 2 : grande.
pub fn size() -> usize {
    let defaults = NSUserDefaults::standardUserDefaults();
    if defaults.objectForKey(ns_string!("size")).is_none() {
        return 1;
    }
    defaults.integerForKey(ns_string!("size")).clamp(0, 2) as usize
}

pub fn set_size(size: usize) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(size as isize, ns_string!("size"));
}

pub fn height() -> f64 {
    HEIGHTS[size()]
}
