//! Vue qui dessine les aperçus et reçoit les clics.

use crate::dock::contains;
use crate::lang::t;
use crate::layout::{Card, Layout, fit, rect};
use crate::media::{Command, Status};
use crate::windows::{Thumbnail, Window};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBezierPath, NSColor, NSCompositingOperation, NSEvent, NSFont, NSFontAttributeName, NSFontWeightMedium,
    NSFontWeightRegular, NSForegroundColorAttributeName, NSGraphicsContext, NSImage, NSLineBreakMode,
    NSLineCapStyle, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSStringDrawing, NSTextAlignment,
    NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSObjectProtocol, NSString};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

const BUTTON: f64 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Focus,
    Close,
    Minimize,
    /// Barre de lecture : une commande, ou la barre entière tant qu'elle n'est pas autorisée.
    Play(Command),
    AllowPlayer,
}

/// Cible de la barre de lecture, qui n'est pas une fenêtre.
const PLAYER: u32 = 0;
const COMMANDS: [Command; 3] = [Command::Previous, Command::Toggle, Command::Next];

#[derive(Default)]
pub struct Model {
    windows: RefCell<Vec<Window>>,
    cards: RefCell<Vec<Card>>,
    images: RefCell<HashMap<u32, Retained<NSImage>>>,
    icon: RefCell<Option<Retained<NSImage>>>,
    player: RefCell<Option<(CGRect, Status)>>,
    pointed: Cell<Option<(u32, Action)>>,
    pressed: Cell<Option<(u32, Action)>>,
}

define_class!(
    // SAFETY: NSView accepte d'être héritée, et `Board` n'a pas de `Drop`.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Model]
    pub struct Board;

    unsafe impl NSObjectProtocol for Board {}

    impl Board {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// Le premier clic agit, alors que Lucarne n'est jamais l'app active.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: CGRect) {
            self.draw();
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.point_at(self.target(event));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.point_at(self.target(event));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            self.point_at(None);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().pressed.set(self.target(event));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let pressed = self.ivars().pressed.take();
            if pressed.is_some() && pressed == self.target(event) {
                self.act(pressed);
            }
        }

        /// Clic du milieu : fermer, comme un onglet.
        #[unsafe(method(otherMouseUp:))]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.act(self.target(event).map(|(id, _)| (id, Action::Close)));
        }
    }
);

impl Board {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Model::default());
        // SAFETY: initialiseur désigné de NSView, puis zone suivie par la vue elle-même.
        unsafe {
            let this: Retained<Self> = msg_send![super(this), initWithFrame: rect(0.0, 0.0, 10.0, 10.0)];
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect;
            let area = NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                CGRect::ZERO,
                options,
                Some(&this),
                None,
            );
            this.addTrackingArea(&area);
            this
        }
    }

    pub fn show(
        &self,
        windows: Vec<Window>,
        layout: Layout,
        icon: Option<Retained<NSImage>>,
        player: Option<Status>,
    ) {
        let model = self.ivars();
        model.images.borrow_mut().retain(|id, _| windows.iter().any(|w| w.id == *id));
        model.windows.replace(windows);
        model.cards.replace(layout.cards);
        model.player.replace(layout.player.zip(player));
        model.icon.replace(icon);
        self.setNeedsDisplay(true);
    }

    pub fn status(&self) -> Option<Status> {
        self.ivars().player.borrow().as_ref().map(|(_, status)| status.clone())
    }

    pub fn set_image(&self, id: u32, thumbnail: &Thumbnail) {
        let image = NSImage::initWithCGImage_size(NSImage::alloc(), thumbnail.image(), CGSize::ZERO);
        self.ivars().images.borrow_mut().insert(id, image);
        self.setNeedsDisplay(true);
    }

    /// Remet la carte sous le pointeur en évidence quand les cartes ont bougé sans lui.
    pub fn refresh_pointed(&self) {
        let Some(window) = self.window() else { return };
        let point = self.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        self.point_at(self.target_at(point));
    }

    fn act(&self, target: Option<(u32, Action)>) {
        let Some((id, action)) = target else { return };
        if id == PLAYER {
            self.act_on_player(action);
            return;
        }
        let window = self.ivars().windows.borrow().iter().find(|w| w.id == id).cloned();
        if let Some(window) = window {
            crate::app::act(window, action);
        }
    }

    fn act_on_player(&self, action: Action) {
        let refused = {
            let mut player = self.ivars().player.borrow_mut();
            let Some((_, status)) = player.as_mut() else { return };
            // Le lecteur met un instant à répondre : le bouton, lui, change tout de suite.
            if let (Status::Ready { playing, .. }, Action::Play(Command::Toggle)) = (&mut *status, action) {
                *playing = !*playing;
            }
            *status == Status::Refused
        };
        self.setNeedsDisplay(true);
        match action {
            Action::Play(command) => crate::app::play(command),
            Action::AllowPlayer if refused => crate::permissions::open_settings("Privacy_Automation"),
            Action::AllowPlayer => crate::app::allow_player(),
            _ => {}
        }
    }

    fn point_at(&self, target: Option<(u32, Action)>) {
        if self.ivars().pointed.replace(target) != target {
            self.setNeedsDisplay(true);
        }
    }

    fn target(&self, event: &NSEvent) -> Option<(u32, Action)> {
        self.target_at(self.convertPoint_fromView(event.locationInWindow(), None))
    }

    fn target_at(&self, point: CGPoint) -> Option<(u32, Action)> {
        let model = self.ivars();
        if let Some((bar, status)) = model.player.borrow().as_ref().filter(|(bar, _)| contains(bar, point)) {
            let action = match status {
                Status::Ready { .. } => {
                    Action::Play(COMMANDS.into_iter().find(|c| contains(&key(bar, *c), point))?)
                }
                _ => Action::AllowPlayer,
            };
            return Some((PLAYER, action));
        }
        let (windows, cards) = (model.windows.borrow(), model.cards.borrow());
        let (window, card) = windows.iter().zip(cards.iter()).find(|(_, c)| contains(&c.frame, point))?;
        let action = [Action::Close, Action::Minimize]
            .into_iter()
            .find(|a| window.controllable() && contains(&button(card, *a), point))
            .unwrap_or(Action::Focus);
        Some((window.id, action))
    }

    fn draw(&self) {
        let model = self.ivars();
        if let Some((bar, status)) = model.player.borrow().as_ref() {
            draw_player(bar, status, model.pointed.get().map(|(_, a)| a));
        }
        let images = model.images.borrow();
        for (window, card) in model.windows.borrow().iter().zip(model.cards.borrow().iter()) {
            let pointed = model.pointed.get().filter(|(id, _)| *id == window.id).map(|(_, a)| a);
            if pointed.is_some() {
                NSColor::labelColor().colorWithAlphaComponent(0.12).setFill();
                rounded(&card.frame, 12.0).fill();
            }
            let faded = if window.minimized { 0.55 } else { 1.0 };
            match images.get(&window.id) {
                Some(image) => draw_window(image, &card.image, faded),
                None => draw_placeholder(model.icon.borrow().as_deref(), window, &card.image),
            }
            if window.minimized {
                draw_badge(t("Réduite", "Minimized"), &card.image);
            }
            let weight = if pointed.is_some() { bold() } else { regular() };
            let title = if window.title.is_empty() { t("Sans titre", "Untitled") } else { &window.title };
            draw_text(title, &card.title, 12.0, weight, &NSColor::labelColor());
            if let Some(action) = pointed.filter(|_| window.controllable()) {
                draw_button(&button(card, Action::Close), Action::Close, action, window.minimized);
                draw_button(&button(card, Action::Minimize), Action::Minimize, action, window.minimized);
            }
        }
    }
}

/// Boutons en haut à gauche de la carte, comme sur une fenêtre.
fn button(card: &Card, action: Action) -> CGRect {
    let index = if action == Action::Close { 0.0 } else { 1.0 };
    rect(card.frame.origin.x + 4.0 + index * (BUTTON + 4.0), card.frame.origin.y + 4.0, BUTTON, BUTTON)
}

/// Boutons de lecture, à droite de la barre.
fn key(bar: &CGRect, command: Command) -> CGRect {
    let index = COMMANDS.iter().position(|c| *c == command).unwrap_or(0) as f64;
    let (side, right) = (36.0, bar.origin.x + bar.size.width - 8.0);
    rect(right - (3.0 - index) * side, bar.origin.y + (bar.size.height - side) / 2.0, side, side)
}

fn draw_player(bar: &CGRect, status: &Status, pointed: Option<Action>) {
    let ink = NSColor::labelColor();
    let strength = if pointed == Some(Action::AllowPlayer) { 0.16 } else { 0.07 };
    ink.colorWithAlphaComponent(strength).setFill();
    rounded(bar, 12.0).fill();

    let (title, detail, room) = match status {
        Status::Ready { title, artist, .. } => {
            let title = if title.is_empty() { t("Rien en lecture", "Nothing playing") } else { title };
            (title, artist.as_str(), 3.0 * 36.0 + 8.0)
        }
        Status::NotAskedYet => (
            t("Contrôler la lecture d'ici", "Control playback from here"),
            t("Cliquez, puis acceptez la demande de macOS", "Click, then accept the macOS request"),
            0.0,
        ),
        Status::Refused => (
            t("Contrôles non autorisés", "Controls not allowed"),
            t("Cliquez pour ouvrir les Réglages", "Click to open Settings"),
            0.0,
        ),
    };
    let width = bar.size.width - room - 22.0;
    let left = NSTextAlignment::Left;
    let (x, y) = (bar.origin.x + 12.0, bar.origin.y);
    if detail.is_empty() {
        draw_aligned(title, &rect(x, y + 17.0, width, 18.0), 13.0, bold(), &ink, left);
    } else {
        draw_aligned(title, &rect(x, y + 9.0, width, 18.0), 13.0, bold(), &ink, left);
        draw_aligned(
            detail,
            &rect(x, y + 27.0, width, 16.0),
            11.0,
            regular(),
            &NSColor::secondaryLabelColor(),
            left,
        );
    }
    let Status::Ready { playing, .. } = status else { return };
    for command in COMMANDS {
        let area = key(bar, command);
        if pointed == Some(Action::Play(command)) {
            ink.colorWithAlphaComponent(0.14).setFill();
            rounded(&area, 18.0).fill();
        }
        ink.setFill();
        draw_key(crate::dock::center(&area), command, *playing);
    }
}

fn draw_key(c: CGPoint, command: Command, playing: bool) {
    // Triangle de base verticale en `x`, pointe du côté de `direction`.
    let triangle = |x: f64, half: f64, direction: f64| {
        let path = NSBezierPath::bezierPath();
        path.moveToPoint(CGPoint::new(c.x + x, c.y - half));
        path.lineToPoint(CGPoint::new(c.x + x + direction * half * 1.6, c.y));
        path.lineToPoint(CGPoint::new(c.x + x, c.y + half));
        path.closePath();
        path.fill();
    };
    match command {
        Command::Toggle if playing => {
            rounded(&rect(c.x - 6.5, c.y - 8.0, 4.5, 16.0), 1.5).fill();
            rounded(&rect(c.x + 2.0, c.y - 8.0, 4.5, 16.0), 1.5).fill();
        }
        Command::Toggle => triangle(-5.5, 9.0, 1.0),
        Command::Previous => {
            triangle(0.0, 5.5, -1.0);
            triangle(8.8, 5.5, -1.0);
        }
        Command::Next => {
            triangle(0.0, 5.5, 1.0);
            triangle(-8.8, 5.5, 1.0);
        }
    }
}

fn rounded(r: &CGRect, radius: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(*r, radius, radius)
}

fn draw_window(image: &NSImage, area: &CGRect, opacity: f64) {
    let frame = fit(image.size(), area);
    NSGraphicsContext::saveGraphicsState_class();
    rounded(&frame, 6.0).addClip();
    draw_image(image, frame, opacity);
    NSGraphicsContext::restoreGraphicsState_class();
    NSColor::labelColor().colorWithAlphaComponent(0.15).setStroke();
    let inside =
        rect(frame.origin.x + 0.5, frame.origin.y + 0.5, frame.size.width - 1.0, frame.size.height - 1.0);
    rounded(&inside, 5.5).stroke();
}

/// Sans capture (autorisation absente, ou image pas encore prête) : l'icône de l'app.
fn draw_placeholder(icon: Option<&NSImage>, window: &Window, area: &CGRect) {
    let frame = fit(window.size, area);
    NSColor::labelColor().colorWithAlphaComponent(0.08).setFill();
    rounded(&frame, 6.0).fill();
    if let Some(icon) = icon {
        let side = (frame.size.height.min(frame.size.width) * 0.5).min(64.0);
        let square = rect(
            frame.origin.x + (frame.size.width - side) / 2.0,
            frame.origin.y + (frame.size.height - side) / 2.0,
            side,
            side,
        );
        draw_image(icon, square, 1.0);
    }
}

fn draw_image(image: &NSImage, frame: CGRect, opacity: f64) {
    // SAFETY: sans indications particulières de rendu.
    unsafe {
        image.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            frame,
            CGRect::ZERO,
            NSCompositingOperation::SourceOver,
            opacity,
            true,
            None,
        );
    }
}

fn draw_badge(text: &str, area: &CGRect) {
    let (w, h) = (66.0, 18.0);
    let x = area.origin.x + (area.size.width - w) / 2.0;
    let y = area.origin.y + (area.size.height - h) / 2.0;
    NSColor::blackColor().colorWithAlphaComponent(0.7).setFill();
    rounded(&rect(x, y, w, h), h / 2.0).fill();
    draw_text(text, &rect(x, y + 2.0, w, h - 2.0), 11.0, bold(), &NSColor::whiteColor());
}

fn draw_button(frame: &CGRect, kind: Action, pointed: Action, minimized: bool) {
    let color = match kind {
        _ if kind != pointed => NSColor::colorWithSRGBRed_green_blue_alpha(0.16, 0.16, 0.18, 0.88),
        Action::Close => NSColor::colorWithSRGBRed_green_blue_alpha(0.86, 0.16, 0.14, 1.0),
        _ => NSColor::colorWithSRGBRed_green_blue_alpha(0.35, 0.35, 0.38, 1.0),
    };
    color.setFill();
    rounded(frame, BUTTON / 2.0).fill();

    let (x, y) = (frame.origin.x + BUTTON / 2.0, frame.origin.y + BUTTON / 2.0);
    let path = NSBezierPath::bezierPath();
    let line = |from: (f64, f64), to: (f64, f64)| {
        path.moveToPoint(CGPoint::new(x + from.0, y + from.1));
        path.lineToPoint(CGPoint::new(x + to.0, y + to.1));
    };
    if kind == Action::Close {
        line((-3.5, -3.5), (3.5, 3.5));
        line((-3.5, 3.5), (3.5, -3.5));
    } else {
        line((-4.0, 0.0), (4.0, 0.0));
        // Fenêtre déjà réduite : le même bouton la rouvre.
        if minimized {
            line((0.0, -4.0), (0.0, 4.0));
        }
    }
    path.setLineWidth(1.6);
    path.setLineCapStyle(NSLineCapStyle::Round);
    NSColor::whiteColor().setStroke();
    path.stroke();
}

fn regular() -> f64 {
    // SAFETY: constante exportée par AppKit.
    unsafe { NSFontWeightRegular }
}

fn bold() -> f64 {
    // SAFETY: constante exportée par AppKit.
    unsafe { NSFontWeightMedium }
}

fn draw_text(text: &str, area: &CGRect, size: f64, weight: f64, color: &NSColor) {
    draw_aligned(text, area, size, weight, color, NSTextAlignment::Center);
}

fn draw_aligned(text: &str, area: &CGRect, size: f64, weight: f64, color: &NSColor, side: NSTextAlignment) {
    let style = NSMutableParagraphStyle::new();
    style.setAlignment(side);
    style.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    let font = NSFont::systemFontOfSize_weight(size, weight);
    // SAFETY: chaque attribut reçoit le type d'objet que sa clé attend.
    unsafe {
        let keys: [&NSAttributedStringKey; 3] =
            [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName];
        let values: [&AnyObject; 3] = [&font, color, &style];
        let attributes = NSDictionary::from_slices(&keys, &values);
        NSString::from_str(text).drawInRect_withAttributes(*area, Some(&attributes));
    }
}
