//! The icons: drawn here, as vectors on a 24-unit grid, so they are sharp at
//! any size and density and need no image files.

use vieww::foundation::{Color, Offset, Path, Rect, Size, Sketchbook, StrokeStyle};
use vieww::prelude::*;
use vieww::widget::{Painter, Painting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Compass,
    Calendar,
    Route,
    Map,
    Crew,
    Pin,
    Shuffle,
    Plus,
    Minus,
    Close,
    Check,
    Back,
    Forward,
    Download,
    Lock,
    Bag,
    Sun,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Glyph {
    icon: Icon,
    color: Color,
}

impl Painter for Glyph {
    #[allow(clippy::too_many_lines, clippy::many_single_char_names)]
    fn paint(&self, book: &mut Sketchbook, size: Size) {
        let k = size.width.min(size.height) / 24.0;
        let c = self.color;
        let p = |x: f32, y: f32| Offset::new(x * k, y * k);
        let w = 1.9 * k;
        let round = StrokeStyle::rounded;
        // A stroked run of straight lines.
        let lines = |book: &mut Sketchbook, points: &[(f32, f32)], closed: bool| {
            let mut path = Path::new();
            for (i, (x, y)) in points.iter().enumerate() {
                if i == 0 {
                    path.move_to(p(*x, *y));
                } else {
                    path.line_to(p(*x, *y));
                }
            }
            if closed {
                path.close();
            }
            book.stroke_styled(path, c, w, round());
        };
        let curve = |book: &mut Sketchbook, from: (f32, f32), c1: (f32, f32), c2: (f32, f32), to: (f32, f32)| {
            let mut path = Path::new();
            path.move_to(p(from.0, from.1)).cubic_to(p(c1.0, c1.1), p(c2.0, c2.1), p(to.0, to.1));
            book.stroke_styled(path, c, w, round());
        };
        let rrect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::new(x0 * k, y0 * k, x1 * k, y1 * k);
        match self.icon {
            Icon::Compass => {
                book.ring(p(12.0, 12.0), 9.5 * k, w, c);
                let mut north = Path::new();
                north.move_to(p(12.0, 5.5)).line_to(p(14.6, 12.0)).line_to(p(9.4, 12.0)).close();
                book.fill(north, c);
                lines(book, &[(9.4, 12.0), (12.0, 18.5), (14.6, 12.0)], false);
            }
            Icon::Calendar => {
                book.stroke_rrect(rrect(4.0, 5.5, 20.0, 20.5), 3.0 * k, c, w);
                lines(book, &[(4.5, 10.0), (19.5, 10.0)], false);
                lines(book, &[(8.5, 3.5), (8.5, 7.0)], false);
                lines(book, &[(15.5, 3.5), (15.5, 7.0)], false);
                book.rrect(rrect(8.0, 13.0, 11.5, 16.5), 0.8 * k, c);
            }
            Icon::Route => {
                book.ring(p(6.5, 6.5), 2.6 * k, w, c);
                book.circle(p(17.5, 17.5), 3.0 * k, c);
                curve(book, (9.0, 7.5), (20.0, 8.0), (4.0, 15.0), (14.5, 17.0));
            }
            Icon::Map => {
                lines(
                    book,
                    &[(3.5, 6.5), (9.0, 4.5), (15.0, 6.5), (20.5, 4.5), (20.5, 17.5), (15.0, 19.5), (9.0, 17.5), (3.5, 19.5)],
                    true,
                );
                lines(book, &[(9.0, 4.5), (9.0, 17.5)], false);
                lines(book, &[(15.0, 6.5), (15.0, 19.5)], false);
            }
            Icon::Crew => {
                book.ring(p(9.0, 8.5), 3.1 * k, w, c);
                curve(book, (3.0, 19.5), (3.0, 13.5), (15.0, 13.5), (15.0, 19.5));
                curve(book, (15.2, 5.8), (18.6, 5.6), (18.6, 11.4), (15.2, 11.2));
                curve(book, (17.0, 14.4), (19.6, 14.8), (21.0, 16.8), (21.0, 19.5));
            }
            Icon::Pin => {
                let mut drop = Path::new();
                drop.move_to(p(12.0, 21.5))
                    .cubic_to(p(6.5, 14.5), p(5.5, 11.5), p(5.5, 9.0))
                    .cubic_to(p(5.5, 5.4), p(8.4, 2.5), p(12.0, 2.5))
                    .cubic_to(p(15.6, 2.5), p(18.5, 5.4), p(18.5, 9.0))
                    .cubic_to(p(18.5, 11.5), p(17.5, 14.5), p(12.0, 21.5))
                    .close();
                book.stroke_styled(drop, c, w, round());
                book.circle(p(12.0, 9.0), 2.3 * k, c);
            }
            Icon::Shuffle => {
                curve(book, (3.5, 7.0), (11.0, 7.0), (12.0, 17.0), (20.0, 17.0));
                curve(book, (3.5, 17.0), (11.0, 17.0), (12.0, 7.0), (20.0, 7.0));
                lines(book, &[(17.5, 4.5), (20.2, 7.0), (17.5, 9.5)], false);
                lines(book, &[(17.5, 14.5), (20.2, 17.0), (17.5, 19.5)], false);
            }
            Icon::Plus => {
                lines(book, &[(12.0, 5.0), (12.0, 19.0)], false);
                lines(book, &[(5.0, 12.0), (19.0, 12.0)], false);
            }
            Icon::Minus => lines(book, &[(5.0, 12.0), (19.0, 12.0)], false),
            Icon::Close => {
                lines(book, &[(6.0, 6.0), (18.0, 18.0)], false);
                lines(book, &[(18.0, 6.0), (6.0, 18.0)], false);
            }
            Icon::Check => lines(book, &[(4.5, 12.5), (9.5, 17.5), (19.5, 6.5)], false),
            Icon::Back => lines(book, &[(14.5, 5.0), (7.5, 12.0), (14.5, 19.0)], false),
            // A door, and an arrow out of it.
            Icon::Leave => {
                lines(book, &[(10.5, 4.0), (4.5, 4.0), (4.5, 20.0), (10.5, 20.0)], false);
                lines(book, &[(9.5, 12.0), (20.0, 12.0)], false);
                lines(book, &[(15.5, 7.5), (20.0, 12.0), (15.5, 16.5)], false);
            }
            Icon::Forward => lines(book, &[(9.5, 5.0), (16.5, 12.0), (9.5, 19.0)], false),
            Icon::Download => {
                lines(book, &[(12.0, 3.5), (12.0, 15.0)], false);
                lines(book, &[(7.0, 10.5), (12.0, 15.5), (17.0, 10.5)], false);
                lines(book, &[(4.5, 20.0), (19.5, 20.0)], false);
            }
            Icon::Lock => {
                book.stroke_rrect(rrect(5.5, 10.5, 18.5, 20.5), 2.5 * k, c, w);
                curve(book, (8.5, 10.5), (8.0, 1.5), (16.0, 1.5), (15.5, 10.5));
                book.circle(p(12.0, 15.5), 1.5 * k, c);
            }
            Icon::Bag => {
                book.stroke_rrect(rrect(3.5, 8.0, 20.5, 20.0), 2.5 * k, c, w);
                lines(book, &[(9.0, 8.0), (9.0, 4.5), (15.0, 4.5), (15.0, 8.0)], false);
                lines(book, &[(3.5, 13.5), (20.5, 13.5)], false);
            }
            Icon::Sun => {
                book.circle(p(12.0, 12.0), 4.2 * k, c);
                for step in 0..8u8 {
                    let a = f32::from(step) * std::f32::consts::FRAC_PI_4;
                    let (s, co) = a.sin_cos();
                    lines(book, &[(12.0 + co * 7.2, 12.0 + s * 7.2), (12.0 + co * 9.6, 12.0 + s * 9.6)], false);
                }
            }
        }
    }

    fn should_repaint(&self, previous: &dyn Painter) -> bool {
        previous.as_any().downcast_ref::<Self>() != Some(self)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// An icon, `size` logical pixels square.
pub fn icon(icon: Icon, size: f32, color: Color) -> WidgetNode {
    Painting::sized(Size::new(size, size), Glyph { icon, color }).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_draws_something_inside_its_box() {
        for which in [
            Icon::Compass, Icon::Calendar, Icon::Route, Icon::Map, Icon::Crew, Icon::Pin, Icon::Shuffle, Icon::Plus,
            Icon::Minus, Icon::Close, Icon::Check, Icon::Back, Icon::Forward, Icon::Download, Icon::Lock, Icon::Bag, Icon::Sun, Icon::Leave,
        ] {
            let glyph = Glyph { icon: which, color: Color::rgb(0, 0, 0) };
            for side in [16.0_f32, 24.0, 40.0] {
                let mut book = Sketchbook::new();
                glyph.paint(&mut book, Size::new(side, side));
                assert!(!book.is_empty(), "{which:?} is blank");
            }
        }
    }
}
