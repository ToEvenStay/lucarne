//! Mise en page des aperçus et position du panneau. Que du calcul, sans interface.

use crate::dock::{Edge, center};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};

/// Marge intérieure du panneau, et espace entre deux cartes.
const MARGIN: f64 = 8.0;
const SPACING: f64 = 4.0;
/// Marge intérieure d'une carte et hauteur de son titre.
const PADDING: f64 = 8.0;
const TITLE: f64 = 22.0;
/// Proportions limites d'un aperçu : ni ruban, ni bannière.
const NARROWEST: f64 = 0.8;
const WIDEST: f64 = 1.75;
const SMALLEST_HEIGHT: f64 = 48.0;
/// Barre de lecture : hauteur, et largeur minimale du panneau pour qu'un titre y soit lisible.
const PLAYER: f64 = 52.0;
const PLAYER_WIDTH: f64 = 300.0;
/// Écart entre l'icône du Dock et le panneau, et entre le panneau et les bords.
const GAP: f64 = 6.0;
const SCREEN_MARGIN: f64 = 8.0;

/// Une carte, avec l'origine en haut à gauche du panneau.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub frame: CGRect,
    pub image: CGRect,
    pub title: CGRect,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub cards: Vec<Card>,
    /// Barre de lecture, sous les cartes.
    pub player: Option<CGRect>,
    pub size: CGSize,
}

/// Range les aperçus dans la place disponible, en les rétrécissant s'il le faut.
pub fn arrange(windows: &[CGSize], player: bool, height: f64, edge: Edge, room: CGSize) -> Layout {
    let below = if player { PLAYER + SPACING } else { 0.0 };
    let room = CGSize::new(room.width - 2.0 * SCREEN_MARGIN, room.height - 2.0 * SCREEN_MARGIN - below);
    let mut height = height;
    loop {
        let layout = lines(windows, height, edge, room);
        let fits = layout.size.width <= room.width && layout.size.height <= room.height;
        if fits || height <= SMALLEST_HEIGHT {
            return if player { with_player(layout) } else { layout };
        }
        height = (height * 0.9).max(SMALLEST_HEIGHT);
    }
}

/// Ajoute la barre de lecture sous les cartes, recentrées si le panneau s'élargit.
fn with_player(mut layout: Layout) -> Layout {
    let width = layout.size.width.max(PLAYER_WIDTH);
    let shift = ((width - layout.size.width) / 2.0).round();
    for card in &mut layout.cards {
        for part in [&mut card.frame, &mut card.image, &mut card.title] {
            part.origin.x += shift;
        }
    }
    let top = if layout.cards.is_empty() { MARGIN } else { layout.size.height - MARGIN + SPACING };
    layout.player = Some(rect(MARGIN, top, width - 2.0 * MARGIN, PLAYER));
    layout.size = CGSize::new(width, top + PLAYER + MARGIN);
    layout
}

/// Dock en bas : des rangées. Dock sur un côté : des colonnes.
fn lines(windows: &[CGSize], height: f64, edge: Edge, room: CGSize) -> Layout {
    let tall = height + 2.0 * PADDING + TITLE;
    let wide = |w: &CGSize| {
        (height * w.width / w.height.max(1.0)).clamp(height * NARROWEST, height * WIDEST).round()
            + 2.0 * PADDING
    };
    let mut lines: Vec<Vec<f64>> = vec![Vec::new()];
    if edge == Edge::Bottom {
        let mut used = MARGIN;
        for width in windows.iter().map(wide) {
            let line = lines.last_mut().expect("il y a toujours une ligne");
            if !line.is_empty() && used + width + MARGIN > room.width {
                lines.push(vec![width]);
                used = MARGIN + width + SPACING;
            } else {
                line.push(width);
                used += width + SPACING;
            }
        }
    } else {
        let per_column = (((room.height - 2.0 * MARGIN + SPACING) / (tall + SPACING)) as usize).max(1);
        let columns = windows.len().div_ceil(per_column).max(1);
        let width = windows.iter().map(wide).fold(0.0, f64::max);
        lines = windows.chunks(columns).map(|line| vec![width; line.len()]).collect();
    }

    let length = |line: &Vec<f64>| line.iter().sum::<f64>() + SPACING * line.len().saturating_sub(1) as f64;
    let widest = lines.iter().map(length).fold(0.0, f64::max);
    let mut cards = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let y = MARGIN + row as f64 * (tall + SPACING);
        let mut x = MARGIN + ((widest - length(line)) / 2.0).round();
        for &width in line {
            let inner = width - 2.0 * PADDING;
            cards.push(Card {
                frame: rect(x, y, width, tall),
                image: rect(x + PADDING, y + PADDING, inner, height),
                title: rect(x + PADDING, y + PADDING + height + 5.0, inner, TITLE - 5.0),
            });
            x += width + SPACING;
        }
    }
    let rows = lines.len() as f64;
    Layout {
        cards,
        player: None,
        size: CGSize::new(widest + 2.0 * MARGIN, rows * (tall + SPACING) - SPACING + 2.0 * MARGIN),
    }
}

/// Place le panneau contre l'icône, sans déborder de l'écran.
pub fn place(size: CGSize, icon: &CGRect, edge: Edge, screen: &CGRect) -> CGRect {
    let middle = center(icon);
    let (x, y) = match edge {
        Edge::Bottom => (middle.x - size.width / 2.0, icon.origin.y + icon.size.height + GAP),
        Edge::Left => (icon.origin.x + icon.size.width + GAP, middle.y - size.height / 2.0),
        Edge::Right => (icon.origin.x - size.width - GAP, middle.y - size.height / 2.0),
    };
    let within = |v: f64, start: f64, room: f64, own: f64| {
        let (low, high) = (start + SCREEN_MARGIN, start + room - own - SCREEN_MARGIN);
        v.min(high).max(low).round()
    };
    let x = within(x, screen.origin.x, screen.size.width, size.width);
    let y = within(y, screen.origin.y, screen.size.height, size.height);
    CGRect::new(CGPoint::new(x, y), size)
}

/// Rectangle qui relie l'icône au panneau : le pointeur peut le traverser sans tout fermer.
pub fn bridge(icon: &CGRect, panel: &CGRect) -> CGRect {
    let left = icon.origin.x.max(panel.origin.x);
    let right = (icon.origin.x + icon.size.width).min(panel.origin.x + panel.size.width);
    let bottom = icon.origin.y.min(panel.origin.y);
    let top = (icon.origin.y + icon.size.height).max(panel.origin.y + panel.size.height);
    if right > left {
        return rect(left, bottom, right - left, top - bottom);
    }
    // Dock sur un côté : icône et panneau se suivent horizontalement.
    let left = icon.origin.x.min(panel.origin.x);
    let right = (icon.origin.x + icon.size.width).max(panel.origin.x + panel.size.width);
    rect(left, icon.origin.y, right - left, icon.size.height)
}

/// Plus grand rectangle aux proportions de `size` tenant au centre de `area`.
pub fn fit(size: CGSize, area: &CGRect) -> CGRect {
    let scale = (area.size.width / size.width.max(1.0)).min(area.size.height / size.height.max(1.0));
    let (w, h) = ((size.width * scale).round(), (size.height * scale).round());
    let c = center(area);
    rect((c.x - w / 2.0).round(), (c.y - h / 2.0).round(), w, h)
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::contains;

    const SCREEN: CGRect =
        CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: 1440.0, height: 900.0 } };

    fn windows(n: usize) -> Vec<CGSize> {
        vec![CGSize::new(1200.0, 800.0); n]
    }

    fn overlap(a: &CGRect, b: &CGRect) -> bool {
        a.origin.x < b.origin.x + b.size.width
            && b.origin.x < a.origin.x + a.size.width
            && a.origin.y < b.origin.y + b.size.height
            && b.origin.y < a.origin.y + a.size.height
    }

    #[test]
    fn tout_tient_sans_chevauchement() {
        for edge in [Edge::Bottom, Edge::Left, Edge::Right] {
            for n in 1..=30 {
                let layout = arrange(&windows(n), false, 150.0, edge, SCREEN.size);
                assert_eq!(layout.cards.len(), n);
                assert!(layout.size.width <= 1440.0 && layout.size.height <= 900.0, "{edge:?} {n}");
                for (i, a) in layout.cards.iter().enumerate() {
                    assert!(a.frame.origin.x + a.frame.size.width <= layout.size.width);
                    assert!(a.frame.origin.y + a.frame.size.height <= layout.size.height);
                    assert!(layout.cards[..i].iter().all(|b| !overlap(&a.frame, &b.frame)), "{edge:?} {n}");
                }
            }
        }
    }

    #[test]
    fn deux_fenetres_cote_a_cote_ou_empilees() {
        let row = arrange(&windows(2), false, 150.0, Edge::Bottom, SCREEN.size).cards;
        assert_eq!(row[0].frame.origin.y, row[1].frame.origin.y);
        let column = arrange(&windows(2), false, 150.0, Edge::Left, SCREEN.size).cards;
        assert_eq!(column[0].frame.origin.x, column[1].frame.origin.x);
    }

    #[test]
    fn proportions_bornees() {
        let odd = [CGSize::new(100.0, 2000.0), CGSize::new(3000.0, 100.0), CGSize::new(10.0, 0.0)];
        for card in arrange(&odd, false, 100.0, Edge::Bottom, SCREEN.size).cards {
            assert!((80.0..=175.0).contains(&card.image.size.width));
        }
    }

    #[test]
    fn panneau_dans_l_ecran_et_hors_de_l_icone() {
        let size = CGSize::new(400.0, 200.0);
        for (icon, edge) in [
            (rect(0.0, 5.0, 58.0, 74.0), Edge::Bottom),
            (rect(1382.0, 5.0, 58.0, 74.0), Edge::Bottom),
            (rect(5.0, 0.0, 74.0, 58.0), Edge::Left),
            (rect(1361.0, 842.0, 74.0, 58.0), Edge::Right),
        ] {
            let panel = place(size, &icon, edge, &SCREEN);
            assert!(panel.origin.x >= 0.0 && panel.origin.x + 400.0 <= 1440.0);
            assert!(panel.origin.y >= 0.0 && panel.origin.y + 200.0 <= 900.0);
            assert!(!overlap(&panel, &icon), "{edge:?}");
            let bridge = bridge(&icon, &panel);
            assert!(contains(&bridge, center(&icon)), "{edge:?}");
            assert!(overlap(&bridge, &panel), "{edge:?}");
        }
    }

    #[test]
    fn ecran_secondaire_a_gauche() {
        let screen = rect(-1440.0, 180.0, 1440.0, 900.0);
        let panel =
            place(CGSize::new(300.0, 200.0), &rect(-1430.0, 185.0, 58.0, 74.0), Edge::Bottom, &screen);
        assert_eq!((panel.origin.x, panel.origin.y), (-1432.0, 265.0));
    }

    #[test]
    fn apercu_centre_sans_deformation() {
        let area = rect(0.0, 0.0, 200.0, 100.0);
        assert_eq!(fit(CGSize::new(1000.0, 1000.0), &area), rect(50.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn barre_de_lecture_sous_les_cartes() {
        for edge in [Edge::Bottom, Edge::Left] {
            for n in 0..=30 {
                let layout = arrange(&windows(n), true, 150.0, edge, SCREEN.size);
                let player = layout.player.expect("demandée");
                assert!(layout.size.width >= PLAYER_WIDTH && layout.size.height <= 900.0, "{edge:?} {n}");
                assert_eq!(player.origin.y + player.size.height + MARGIN, layout.size.height);
                assert!(layout.cards.iter().all(|c| !overlap(&c.frame, &player)), "{edge:?} {n}");
            }
        }
    }
}
