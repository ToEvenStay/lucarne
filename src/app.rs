//! Contrôle : quand ouvrir le panneau, que montrer, quand le fermer.

use crate::board::Action;
use crate::dock::{self, Dock, Item, contains};
use crate::lang::t;
use crate::media::{Command, Player, Status};
use crate::panel::Panel;
use crate::permissions::{self, Guide};
use crate::windows::{self, Thumbnail, Window};
use crate::{ax, layout, login, settings};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSApplication, NSApplicationDelegate, NSControlStateValueOff, NSControlStateValueOn, NSEvent,
    NSEventMask, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSRunningApplication, NSScreen, NSStatusBar,
    NSStatusItem, NSVariableStatusItemLength, NSWorkspace,
};
use objc2_foundation::{
    NSBundle, NSNotification, NSObject, NSObjectProtocol, NSString, NSTimer, NSURL, ns_string,
};
use std::cell::{OnceCell, RefCell};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Page de Lucarne, où trouver la dernière version.
const WEBSITE: &str = "https://lucarne.toevenstay.com";

/// Temps d'arrêt sur une icône avant d'ouvrir, puis pour passer à une autre.
const OPEN_DELAY: Duration = Duration::from_millis(180);
const SWITCH_DELAY: Duration = Duration::from_millis(90);
/// Temps hors du panneau et de l'icône avant de fermer.
const CLOSE_DELAY: Duration = Duration::from_millis(250);
const REFRESH: Duration = Duration::from_millis(1500);
/// Le temps que l'app ferme ou réduise sa fenêtre, animation comprise.
const AFTER_ACTION: Duration = Duration::from_millis(450);
/// Le temps que le lecteur passe au morceau suivant.
const AFTER_COMMAND: Duration = Duration::from_millis(350);
/// Cadence du suivi du pointeur, seulement quand un panneau est ouvert ou attendu.
const TICK: f64 = 1.0 / 30.0;
/// Vérification des autorisations et du redémarrage du Dock.
const WATCH: f64 = 3.0;

/// Numéro de la demande en cours : les réponses à une demande dépassée sont ignorées.
static REQUEST: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// N'existe que sur le thread principal.
    static DELEGATE: OnceCell<Retained<Delegate>> = const { OnceCell::new() };
}

struct Shown {
    item: Item,
    player: Option<Player>,
    left: Option<Instant>,
    refresh_at: Instant,
}

#[derive(Default)]
pub struct State {
    dock: RefCell<Option<Dock>>,
    panel: OnceCell<Panel>,
    status: OnceCell<Retained<NSStatusItem>>,
    guide: OnceCell<Guide>,
    shown: RefCell<Option<Shown>>,
    pending: RefCell<Option<(Item, Instant)>>,
    /// App cliquée dans le Dock : son panneau ne revient pas tant qu'on n'a pas quitté l'icône.
    muted: RefCell<Option<Item>>,
    ticker: RefCell<Option<Retained<NSTimer>>>,
    monitor: OnceCell<Option<Retained<objc2::runtime::AnyObject>>>,
}

define_class!(
    // SAFETY: NSObject accepte d'être héritée, et `Delegate` n'a pas de `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _: &NSNotification) {
            self.start();
        }

        /// Relancer l'app déjà ouverte montre ce qui lui manque.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_reopen(&self, _: &NSApplication, _: bool) -> bool {
            if !permissions::all() {
                self.show_guide();
            }
            true
        }
    }

    unsafe impl NSMenuDelegate for Delegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill_menu(menu);
        }
    }

    impl Delegate {
        #[unsafe(method(tick:))]
        fn on_tick(&self, _: &NSTimer) {
            self.tick();
        }

        #[unsafe(method(watch:))]
        fn on_watch(&self, _: &NSTimer) {
            self.watch();
        }

        #[unsafe(method(allowAccessibility:))]
        fn allow_accessibility(&self, _: Option<&NSObject>) {
            permissions::request_accessibility();
        }

        #[unsafe(method(allowScreen:))]
        fn allow_screen(&self, _: Option<&NSObject>) {
            permissions::request_screen();
        }

        #[unsafe(method(relaunch:))]
        fn relaunch(&self, _: Option<&NSObject>) {
            permissions::relaunch();
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        #[unsafe(method(showGuide:))]
        fn on_show_guide(&self, _: Option<&NSObject>) {
            self.show_guide();
        }

        #[unsafe(method(openWebsite:))]
        fn open_website(&self, _: Option<&NSObject>) {
            if let Some(url) = NSURL::URLWithString(&NSString::from_str(WEBSITE)) {
                NSWorkspace::sharedWorkspace().openURL(&url);
            }
        }

        #[unsafe(method(toggleSingle:))]
        fn toggle_single(&self, _: Option<&NSObject>) {
            settings::set_single(!settings::single());
        }

        #[unsafe(method(setSize:))]
        fn set_size(&self, item: &NSMenuItem) {
            settings::set_size(item.tag() as usize);
        }

        #[unsafe(method(toggleLogin:))]
        fn toggle_login(&self, _: Option<&NSObject>) {
            if let Err(message) = login::toggle() {
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(&NSString::from_str(t("Réglage impossible", "Could not change this setting")));
                alert.setInformativeText(&NSString::from_str(&message));
                alert.runModal();
            }
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State::default());
        // SAFETY: initialiseur de NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn start(&self) {
        let (mtm, state) = (self.mtm(), self.ivars());
        state.panel.set(Panel::new(mtm)).ok();

        let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = status.button(mtm) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("macwindow.on.rectangle"),
                Some(ns_string!("Lucarne")),
            );
            button.setImage(image.as_deref());
        }
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        status.setMenu(Some(&menu));
        state.status.set(status).ok();

        // Un clic ailleurs que dans le panneau le referme ; celui sur le Dock garde son effet habituel.
        let clicked = RcBlock::new(|_| with_app(Delegate::clicked_elsewhere));
        let mask = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        state.monitor.set(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &clicked)).ok();

        self.repeat(WATCH, sel!(watch:));
        self.watch();
        if !permissions::all() {
            self.show_guide();
        }
    }

    fn repeat(&self, interval: f64, selector: Sel) -> Retained<NSTimer> {
        // SAFETY: `Delegate` implémente ces sélecteurs et vit autant que l'app.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                interval, self, selector, None, true,
            )
        }
    }

    /// (Re)branche le suivi du Dock dès que c'est possible.
    fn watch(&self) {
        let state = self.ivars();
        if let Some(guide) = state.guide.get().filter(|g| g.window.isVisible()) {
            guide.refresh();
        }
        let trusted = ax::trusted();
        let current = state.dock.borrow().as_ref().map(|d| d.pid);
        if trusted && current.is_some() && current == dock::pid() {
            return;
        }
        if !trusted {
            state.dock.replace(None);
            self.hide(true);
            return;
        }
        state.dock.replace(Dock::watch(dock_changed));
    }

    fn show_guide(&self) {
        let guide = self.ivars().guide.get_or_init(|| Guide::new(self));
        guide.refresh();
        NSApplication::sharedApplication(self.mtm()).activate();
        guide.window.makeKeyAndOrderFront(None);
        guide.window.orderFrontRegardless();
    }

    /// L'icône survolée vient de changer.
    fn hover_changed(&self) {
        let state = self.ivars();
        let item = state.dock.borrow().as_ref().and_then(|d| d.hovered(self.mtm()));
        let Some(item) = item else {
            state.muted.replace(None);
            state.pending.replace(None);
            return;
        };
        if state.muted.borrow().as_ref().is_some_and(|m| m.path == item.path) {
            return;
        }
        state.muted.replace(None);
        if let Some(shown) = state.shown.borrow_mut().as_mut().filter(|s| s.item.path == item.path) {
            shown.item = item;
            shown.left = None;
            state.pending.replace(None);
            return;
        }
        // Le Dock répète parfois la même annonce : elle ne doit pas relancer l'attente.
        let same = state.pending.borrow().as_ref().is_some_and(|(p, _)| p.path == item.path);
        if !same {
            state.pending.replace(Some((item, Instant::now())));
            self.tick_on();
        }
    }

    fn tick_on(&self) {
        let mut ticker = self.ivars().ticker.borrow_mut();
        if ticker.is_none() {
            *ticker = Some(self.repeat(TICK, sel!(tick:)));
        }
    }

    fn tick(&self) {
        let state = self.ivars();
        let pointer = NSEvent::mouseLocation();
        let now = Instant::now();

        // Le Dock n'annonce pas toujours que l'on quitte une icône : le pointeur fait foi.
        let left = state.muted.borrow().as_ref().is_some_and(|m| !contains(&m.frame, pointer));
        if left {
            state.muted.replace(None);
        }
        // Bouton enfoncé : l'utilisateur déplace quelque chose, on ne s'en mêle pas.
        if NSEvent::pressedMouseButtons() != 0 {
            state.pending.replace(None);
        }
        let delay = if state.shown.borrow().is_some() { SWITCH_DELAY } else { OPEN_DELAY };
        let due = state.pending.borrow().as_ref().is_some_and(|(_, since)| now - *since >= delay);
        if due {
            state.pending.replace(None);
            // Le Dock a pu bouger (agrandissement, apparition) : on relit la position.
            let item = state.dock.borrow().as_ref().and_then(|d| d.hovered(self.mtm()));
            if let Some(item) = item.filter(|i| contains(&i.frame, pointer)) {
                self.request(item, true);
            }
        }

        let mut close = false;
        let mut refresh = None;
        if let (Some(shown), Some(panel)) = (state.shown.borrow_mut().as_mut(), state.panel.get()) {
            let frame = panel.frame();
            let inside = [frame, shown.item.frame, layout::bridge(&shown.item.frame, &frame)]
                .iter()
                .any(|r| contains(r, pointer));
            if inside {
                shown.left = None;
            } else {
                close = now - *shown.left.get_or_insert(now) >= CLOSE_DELAY;
            }
            if now >= shown.refresh_at {
                shown.refresh_at = now + REFRESH;
                refresh = Some(shown.item.clone());
            }
        }
        if close {
            self.hide(false);
        } else if let Some(item) = refresh {
            self.request(item, false);
        }
        if state.shown.borrow().is_none()
            && state.pending.borrow().is_none()
            && state.muted.borrow().is_none()
            && let Some(ticker) = state.ticker.borrow_mut().take()
        {
            ticker.invalidate();
        }
    }

    /// Demande la liste des fenêtres, puis leurs images, hors du thread principal.
    fn request(&self, item: Item, opening: bool) {
        let request = REQUEST.fetch_add(1, Ordering::Relaxed) + 1;
        let scale = NSScreen::screens(self.mtm()).iter().map(|s| s.backingScaleFactor()).fold(1.0, f64::max);
        let pixels = settings::height() * scale;
        let capture = permissions::screen();
        requests().exec_async(move || {
            let current = move || REQUEST.load(Ordering::Relaxed) == request;
            if !current() {
                return;
            }
            let pids = windows::processes(&item.path);
            let windows = windows::list(&pids);
            let player = Player::among(&pids).map(|p| (p, p.status()));
            let ids: Vec<u32> = windows.iter().map(|w| w.id).collect();
            on_main(move |app| {
                if current() {
                    app.present(item, windows, player, opening);
                }
            });
            if capture {
                captures().exec_async(move || {
                    for id in ids {
                        if !current() {
                            return;
                        }
                        if let Some(image) = windows::thumbnail(id, pixels) {
                            on_main(move |app| app.set_image(id, &image));
                        }
                    }
                });
            }
        });
    }

    fn present(
        &self,
        item: Item,
        windows: Vec<Window>,
        player: Option<(Player, Option<Status>)>,
        opening: bool,
    ) {
        let state = self.ivars();
        let Some(panel) = state.panel.get() else { return };
        // Lecteur trop occupé pour répondre : on garde ce qu'on savait de lui.
        let player = player.and_then(|(player, status)| {
            let same = state.shown.borrow().as_ref().is_some_and(|s| s.player == Some(player));
            Some((player, status.or_else(|| panel.board.status().filter(|_| same))?))
        });
        // Une fois ouvert, le panneau reste tant qu'il a quelque chose à montrer.
        // Un lecteur de musique s'ouvre même sans fenêtre, pour ses commandes.
        let enough = match () {
            _ if player.is_some() => 0,
            _ if opening && !settings::single() => 2,
            _ => 1,
        };
        if windows.len() < enough || (!opening && state.shown.borrow().is_none()) {
            self.hide(false);
            return;
        }
        let screens = NSScreen::screens(self.mtm());
        let middle = dock::center(&item.frame);
        let screen = screens.iter().find(|s| contains(&s.frame(), middle)).or_else(|| screens.firstObject());
        let Some(screen) = screen.map(|s| s.visibleFrame()) else { return };

        let sizes: Vec<_> = windows.iter().map(|w| w.size).collect();
        let layout = layout::arrange(&sizes, player.is_some(), settings::height(), item.edge, screen.size);
        let frame = layout::place(layout.size, &item.frame, item.edge, &screen);
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&item.path));
        let (player, status) = player.unzip();
        panel.board.show(windows, layout, Some(icon), status);
        panel.show(frame);
        panel.board.refresh_pointed();
        state.shown.replace(Some(Shown { item, player, left: None, refresh_at: Instant::now() + REFRESH }));
        self.tick_on();
    }

    fn set_image(&self, id: u32, image: &Thumbnail) {
        if let Some(panel) = self.ivars().panel.get().filter(|_| self.ivars().shown.borrow().is_some()) {
            panel.board.set_image(id, image);
        }
    }

    fn hide(&self, at_once: bool) {
        REQUEST.fetch_add(1, Ordering::Relaxed);
        self.ivars().shown.replace(None);
        if let Some(panel) = self.ivars().panel.get() {
            panel.hide(at_once);
        }
    }

    fn clicked_elsewhere(&self) {
        let state = self.ivars();
        let item = state.dock.borrow().as_ref().and_then(|d| d.hovered(self.mtm()));
        let pointer = NSEvent::mouseLocation();
        state.muted.replace(item.filter(|i| contains(&i.frame, pointer)));
        state.pending.replace(None);
        self.hide(true);
        if state.muted.borrow().is_some() {
            self.tick_on();
        }
    }

    fn act(&self, window: Window, action: Action) {
        if action == Action::Focus {
            self.hide(true);
            requests().exec_async(move || window.focus());
            return;
        }
        if let Some(shown) = self.ivars().shown.borrow_mut().as_mut() {
            shown.refresh_at = Instant::now() + AFTER_ACTION;
        }
        requests().exec_async(move || match action {
            Action::Close => window.close(),
            _ => window.toggle_minimized(),
        });
    }

    /// S'adresse au lecteur affiché, puis relit son état.
    fn tell_player(&self, work: impl FnOnce(Player) + Send + 'static) {
        let Some(player) = self.ivars().shown.borrow().as_ref().and_then(|s| s.player) else { return };
        commands().exec_async(move || {
            work(player);
            on_main(|app| {
                if let Some(shown) = app.ivars().shown.borrow_mut().as_mut() {
                    shown.refresh_at = Instant::now() + AFTER_COMMAND;
                }
            });
        });
    }

    fn fill_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        menu.removeAllItems();
        let add = |menu: &NSMenu, title: &str, selector: Sel, on: bool| {
            let item = self.item(title, selector);
            item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
            menu.addItem(&item);
            item
        };
        if !permissions::all() {
            let title = t("Autorisations à accorder…", "Permissions needed…");
            add(menu, title, sel!(showGuide:), false);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let single = t("Afficher aussi pour une seule fenêtre", "Also show for a single window");
        add(menu, single, sel!(toggleSingle:), settings::single());

        let sizes = NSMenu::new(mtm);
        sizes.setAutoenablesItems(false);
        let names = [t("Petite", "Small"), t("Moyenne", "Medium"), t("Grande", "Large")];
        for (index, name) in names.into_iter().enumerate() {
            add(&sizes, name, sel!(setSize:), settings::size() == index).setTag(index as isize);
        }
        let holder = NSMenuItem::new(mtm);
        holder.setTitle(&NSString::from_str(t("Taille des aperçus", "Preview size")));
        holder.setSubmenu(Some(&sizes));
        menu.addItem(&holder);

        let at_login = t("Ouvrir au démarrage du Mac", "Open at login");
        add(menu, at_login, sel!(toggleLogin:), login::enabled());
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        add(menu, t("Site et mises à jour", "Website and updates"), sel!(openWebsite:), false);
        let quit = self.item(t("Quitter Lucarne", "Quit Lucarne"), sel!(terminate:));
        // SAFETY: sans cible, l'action remonte jusqu'à l'application, qui l'implémente.
        unsafe { quit.setTarget(None) };
        quit.setKeyEquivalent(ns_string!("q"));
        menu.addItem(&quit);
    }

    fn item(&self, title: &str, selector: Sel) -> Retained<NSMenuItem> {
        // SAFETY: `Delegate` implémente les actions passées, et vit autant que l'app.
        unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &NSString::from_str(title),
                Some(selector),
                ns_string!(""),
            );
            item.setTarget(Some(self));
            item
        }
    }
}

pub fn run() {
    if already_running() {
        return;
    }
    let mtm = MainThreadMarker::new().expect("l'interface démarre sur le thread principal");
    let app = NSApplication::sharedApplication(mtm);
    let delegate = Delegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|d| d.set(delegate).ok());
    app.run();
}

/// Clic sur une carte du panneau.
pub fn act(window: Window, action: Action) {
    with_app(|app| app.act(window, action));
}

/// Clic dans la barre de lecture.
pub fn play(command: Command) {
    with_app(|app| app.tell_player(move |p| p.send(command)));
}

/// Demande à macOS le droit de piloter le lecteur affiché.
pub fn allow_player() {
    with_app(|app| app.tell_player(|p| p.ask()));
}

fn dock_changed() {
    with_app(Delegate::hover_changed);
}

fn with_app(work: impl FnOnce(&Delegate)) {
    DELEGATE.with(|d| {
        if let Some(app) = d.get() {
            work(app);
        }
    });
}

fn on_main(work: impl FnOnce(&Delegate) + Send + 'static) {
    DispatchQueue::main().exec_async(move || with_app(work));
}

/// Demandes aux autres apps, l'une après l'autre, sans jamais bloquer l'interface.
fn requests() -> &'static DispatchQueue {
    static QUEUE: OnceLock<DispatchRetained<DispatchQueue>> = OnceLock::new();
    QUEUE.get_or_init(|| DispatchQueue::new("com.toevenstay.lucarne.requests", DispatchQueueAttr::SERIAL))
}

/// Captures à part : l'une d'elles peut traîner sans retarder un clic.
fn captures() -> &'static DispatchQueue {
    static QUEUE: OnceLock<DispatchRetained<DispatchQueue>> = OnceLock::new();
    QUEUE.get_or_init(|| DispatchQueue::new("com.toevenstay.lucarne.captures", DispatchQueueAttr::SERIAL))
}

/// Commandes de lecture à part : la première attend que l'utilisateur réponde à macOS.
fn commands() -> &'static DispatchQueue {
    static QUEUE: OnceLock<DispatchRetained<DispatchQueue>> = OnceLock::new();
    QUEUE.get_or_init(|| DispatchQueue::new("com.toevenstay.lucarne.commands", DispatchQueueAttr::SERIAL))
}

/// Deux Lucarne à la fois se couperaient sans fin l'une l'autre du service de
/// capture de macOS, qui les confond : la seconde s'efface.
fn already_running() -> bool {
    let Some(own) = NSBundle::mainBundle().bundleIdentifier() else { return false };
    let mine = std::process::id() as i32;
    let all = NSRunningApplication::runningApplicationsWithBundleIdentifier(&own);
    all.iter().any(|a| a.processIdentifier() != mine && !a.isTerminated())
}
