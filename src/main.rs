//! Lucarne : au survol d'une icône du Dock, un aperçu de chaque fenêtre de l'app.

mod app;
mod ax;
mod board;
mod dock;
mod lang;
mod layout;
mod login;
mod media;
mod panel;
mod permissions;
mod settings;
mod sky;
mod windows;

use lang::t;
use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};

fn main() {
    ax::limit_waiting();
    match std::env::args().nth(1).as_deref() {
        Some("--list" | "--liste") => list(),
        Some("--version" | "-V") => println!("lucarne {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "--aide" | "-h") => {
            println!("lucarne          {}", t("ouvre l'application", "open the app"));
            println!("lucarne --list   {}", t("liste les fenêtres ici", "list windows here"));
        }
        _ => app::run(),
    }
}

/// Fenêtres vues par Lucarne, pour comprendre pourquoi l'une d'elles manque ou s'affiche à tort.
/// Sans capture : macOS n'en accepte que d'un processus Lucarne à la fois (voir `app::run`).
fn list() {
    if !ax::trusted() {
        println!("{}", t("Autorisation « Accessibilité » manquante.", "Accessibility permission missing."));
        return;
    }
    for app in NSWorkspace::sharedWorkspace().runningApplications() {
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            continue;
        }
        let start = std::time::Instant::now();
        let windows = windows::list(&[app.processIdentifier()]);
        let name = app.localizedName().map(|n| n.to_string()).unwrap_or_default();
        println!("{name} ({} ms)", start.elapsed().as_millis());
        for w in windows {
            let state = if w.minimized { t("réduite", "minimized") } else { "" };
            println!("  {:<7} {:>5}x{:<5} {state:<9} {}", w.id, w.size.width, w.size.height, w.title);
        }
    }
}
