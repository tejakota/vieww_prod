//! Coverage where a shape's edge is, and rectangles where it is solid.
//!
//! # Why
//!
//! [`super::fill::rasterize`] answers with one value for every pixel of a
//! shape's bounding box. For an icon that is the right answer. For a country's
//! outline on a map, a wide panel's curved edge or a route drawn corner to
//! corner it is a screenful of values of which nearly all are zero or one: the
//! GPU planner measured 30 ms a frame for a map being dragged at a Galaxy S23
//! Ultra's size (2026-12-28, `apps/travelnn/examples/bench.rs`), two thirds of
//! it turning those values into bytes.
//!
//! A shape is only *interesting* where its outline passes. So the bounding box
//! is cut into cells of [`CELL`] pixels; the cells an edge touches are walked
//! by the same scanline pass as ever, and a cell no edge touches is wholly
//! inside or wholly outside, which one winding count settles. The cost follows
//! the length of the outline instead of the area it spans.
//!
//! # Why it is the same picture
//!
//! The partial runs come out of `rasterize_row_range` itself, over the same
//! edges in the same admission order, only with a narrower row. Between them,
//! nothing crosses the cell row at all, so every one of the four scanlines of
//! every pixel there has the same winding, and the walk would have accumulated
//! exactly four whole pixels or none.
//! `the_cells_are_the_whole_mask_byte_for_byte` holds the two together.

use vieww_foundation::Rect;

use super::fill::{self, CoverageMask, Edge};
use super::flatten::Polyline;

/// The side of a cell, in device pixels. Small enough that a slanted edge
/// leaves few empty pixels around itself, large enough that a tall shape is
/// some hundreds of pieces and not thousands.
const CELL: i32 = 16;

/// A shape as the pieces that are not empty. They never overlap.
#[derive(Debug, Clone, Default)]
pub(crate) struct SparseMask {
    /// `(x0, y0, x1, y1)`, half-open device pixels: coverage one throughout.
    pub(crate) solid: Vec<(i32, i32, i32, i32)>,
    /// Where the outline runs.
    pub(crate) partial: Vec<CoverageMask>,
}

/// The columns `[from, to]` a segment covers between two rows, or `None` when
/// it does not reach them.
fn reach(p: (f32, f32), q: (f32, f32), top: f32, bottom: f32) -> Option<(f32, f32)> {
    let (p, q) = if p.1 <= q.1 { (p, q) } else { (q, p) };
    if q.1 < top || p.1 > bottom {
        return None;
    }
    let dy = q.1 - p.1;
    if dy < f32::EPSILON {
        return Some((p.0.min(q.0), p.0.max(q.0)));
    }
    let at = |y: f32| p.0 + (q.0 - p.0) * ((y - p.1) / dy).clamp(0.0, 1.0);
    let (a, b) = (at(top), at(bottom));
    Some((a.min(b), a.max(b)))
}

/// Cut `polylines`, within `limit`, into [`SparseMask`]'s pieces.
pub(crate) fn rasterize(polylines: &[Polyline], limit: Rect) -> SparseMask {
    let mut out = SparseMask::default();
    let edges = fill::edges_from(polylines);
    let Some((bx0, by0, bx1, by1)) = fill::pixel_bounds(&edges, limit) else {
        return out;
    };
    // The horizontal segments `edges_from` leaves out: they cross no scanline
    // and yet separate inside from outside, so a cell they pass is not whole.
    let mut flats: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for line in polylines {
        let n = line.points.len();
        for i in 0..n {
            let (p, q) = (line.points[i], line.points[(i + 1) % n]);
            if (p.1 - q.1).abs() < f32::EPSILON {
                flats.push((p, q));
            }
        }
    }
    let order = fill::admission_order(&edges);

    let columns = ((bx1 - bx0 + CELL - 1) / CELL) as usize;
    let mut touched = vec![false; columns];
    let mut live: Vec<usize> = Vec::new();
    let mut pending = 0;
    // Solid pieces that ended on the row above, to be made taller.
    let mut above: Vec<usize> = Vec::new();
    let mut scratch = fill::RowScratch::new(0);
    let mut top = by0;
    while top < by1 {
        let bottom = (top + CELL).min(by1);
        let (row_top, row_bottom) = (top as f32, bottom as f32);
        while pending < order.len() && edges[order[pending]].ymin < row_bottom {
            live.push(order[pending]);
            pending += 1;
        }
        live.retain(|&edge| edges[edge].ymax > row_top);

        touched.fill(false);
        let mut touch = |span: Option<(f32, f32)>| {
            let Some((from, to)) = span else { return };
            // A pixel either side, so rounding in the crossing arithmetic
            // never puts one outside the cells marked for it.
            let from = (from - 1.0).max(bx0 as f32);
            let to = (to + 1.0).min(bx1 as f32);
            if from < to {
                let first = (from as i32 - bx0) / CELL;
                let last = ((to as i32 - bx0) / CELL).min(columns as i32 - 1);
                touched[first as usize..=last as usize].fill(true);
            }
        };
        for &edge in &live {
            let e = &edges[edge];
            touch(reach((e.x0, e.y0), (e.x1, e.y1), row_top, row_bottom));
        }
        for &(p, q) in &flats {
            touch(reach(p, q, row_top, row_bottom));
        }

        // Every run is its own walk over the live edges, so two runs with
        // little between them are cheaper as one.
        let worth_a_run = (live.len() * 6) as i32;
        let mut runs: Vec<(i32, i32)> = Vec::new();
        for (column, _) in touched.iter().enumerate().filter(|(_, t)| **t) {
            let x0 = bx0 + column as i32 * CELL;
            let x1 = (x0 + CELL).min(bx1);
            match runs.last_mut() {
                Some(run) if x0 - run.1 <= worth_a_run => run.1 = x1,
                _ => runs.push((x0, x1)),
            }
        }

        let mut now: Vec<usize> = Vec::new();
        let mut gap = |x0: i32, x1: i32, solid: &mut Vec<(i32, i32, i32, i32)>| {
            if x0 >= x1 || !inside(&edges, &live, (x0 + x1) as f32 * 0.5, row_top + 0.375) {
                return;
            }
            let grown = above
                .iter()
                .copied()
                .find(|&i| solid[i].0 == x0 && solid[i].2 == x1);
            now.push(if let Some(i) = grown {
                solid[i].3 = bottom;
                i
            } else {
                solid.push((x0, top, x1, bottom));
                solid.len() - 1
            });
        };
        let mut x = bx0;
        for &(x0, x1) in &runs {
            gap(x, x0, &mut out.solid);
            x = x1;
        }
        gap(x, bx1, &mut out.solid);
        above = now;

        for (x0, x1) in runs {
            let mask = fill::walk(&edges, &live, (x0, top, x1, bottom), &mut scratch);
            if mask.data.iter().any(|c| *c > 0.0) {
                out.partial.push(mask);
            }
        }
        top = bottom;
    }
    out
}

/// Whether the winding at `(x, y)` is nonzero, `y` on a scanline.
fn inside(edges: &[Edge], live: &[usize], x: f32, y: f32) -> bool {
    let winding: i32 = live
        .iter()
        .map(|&edge| &edges[edge])
        .filter(|e| y >= e.ymin && y < e.ymax)
        .filter(|e| e.x0 + (y - e.y0) / (e.y1 - e.y0) * (e.x1 - e.x0) < x)
        .map(|e| e.winding)
        .sum();
    winding != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use vieww_foundation::{Offset, Path, Transform};

    fn lines(points: &[(f32, f32)]) -> Polyline {
        Polyline {
            points: points.to_vec(),
            closed: true,
        }
    }

    /// The pieces laid out over the whole mask's own pixels.
    fn assert_same(what: &str, polylines: &[Polyline], limit: Rect) -> SparseMask {
        let whole = fill::rasterize_general(polylines, limit, 1);
        let sparse = rasterize(polylines, limit);
        let mut seen = vec![None::<f32>; whole.data.len()];
        let mut put = |x: i32, y: i32, c: f32| {
            let i = (y - whole.y0) as usize * whole.width as usize + (x - whole.x0) as usize;
            assert!(seen[i].replace(c).is_none(), "{what}: ({x}, {y}) twice");
        };
        for &(x0, y0, x1, y1) in &sparse.solid {
            for y in y0..y1 {
                for x in x0..x1 {
                    put(x, y, 1.0);
                }
            }
        }
        for mask in &sparse.partial {
            for y in mask.y0..mask.y0 + mask.height as i32 {
                for x in mask.x0..mask.x0 + mask.width as i32 {
                    put(x, y, mask.coverage_at(x, y));
                }
            }
        }
        for (i, (want, got)) in whole.data.iter().zip(&seen).enumerate() {
            let got = got.unwrap_or(0.0);
            assert!(
                want.to_bits() == got.to_bits(),
                "{what}: pixel {} of {}x{}: {got}, the whole mask says {want}",
                i,
                whole.width,
                whole.height
            );
        }
        sparse
    }

    #[test]
    fn the_cells_are_the_whole_mask_byte_for_byte() {
        let limit = Rect::new(0.0, 0.0, 400.0, 300.0);
        // Points from a small generator: spiky, self-crossing outlines, some
        // reaching far outside the limit, at arbitrary sub-pixel places.
        let mut seed = 0x9E37_79B9_u32;
        let mut next = move |low: f32, high: f32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            low + (high - low) * (seed % 100_003) as f32 / 100_003.0
        };
        for round in 0..300 {
            let shapes: Vec<Polyline> = (0..1 + round % 3)
                .map(|_| {
                    let points: Vec<(f32, f32)> = (0..3 + round % 19)
                        .map(|_| (next(-300.0, 700.0), next(-200.0, 500.0)))
                        .collect();
                    lines(&points)
                })
                .collect();
            assert_same(&format!("round {round}"), &shapes, limit);
        }
    }

    #[test]
    fn flat_edges_inside_a_cell_row_are_not_missed() {
        let limit = Rect::new(0.0, 0.0, 400.0, 300.0);
        // A wide block whose top and bottom fall mid-cell, a notch in it, and
        // one whose top is flat to within the walk's own epsilon.
        let block = lines(&[(3.3, 21.4), (390.2, 21.4), (390.2, 260.7), (3.3, 260.7)]);
        let notch = lines(&[
            (100.0, 90.5),
            (100.0, 120.25),
            (300.0, 120.25),
            (300.0, 90.5),
        ]);
        let nearly = lines(&[(5.0, 40.0), (380.0, 40.000_000_1), (200.0, 280.0)]);
        assert_same("block", std::slice::from_ref(&block), limit);
        assert_same("notched", &[block, notch], limit);
        assert_same("nearly flat", &[nearly], limit);
    }

    #[test]
    fn a_big_curve_costs_its_outline_not_its_area() {
        let limit = Rect::new(0.0, 0.0, 1080.0, 2317.0);
        let mut path = Path::new();
        path.move_to(Offset::new(40.0, 900.0));
        path.cubic_to(
            Offset::new(200.0, 100.0),
            Offset::new(900.0, 80.0),
            Offset::new(1040.0, 1000.0),
        );
        path.cubic_to(
            Offset::new(900.0, 2200.0),
            Offset::new(100.0, 2250.0),
            Offset::new(40.0, 900.0),
        );
        let polylines = super::super::flatten::flatten_path(&path, Transform::IDENTITY);
        let sparse = assert_same("curve", &polylines, limit);
        let whole = fill::rasterize_general(&polylines, limit, 1).data.len();
        let kept: usize = sparse.partial.iter().map(|m| m.data.len()).sum();
        assert!(kept * 10 < whole, "{kept} of {whole} values");
    }

    #[test]
    fn nothing_in_reach_is_nothing() {
        let away = lines(&[(500.0, 10.0), (600.0, 10.0), (600.0, 90.0)]);
        let sparse = rasterize(&[away], Rect::new(0.0, 0.0, 100.0, 100.0));
        assert!(sparse.solid.is_empty() && sparse.partial.is_empty());
    }
}
