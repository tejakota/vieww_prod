//! The map on screen: the chart painter, and the widget that puts labels on
//! it and gestures under it.

use std::rc::Rc;

use vieww::foundation::{Color, Dash, DragDetails, EdgeInsets, FontWeight, Offset, Path, Rect, ScaleDetails, Size, Sketchbook, StrokeStyle, TapDetails, ViewMetrics};
use vieww::prelude::*;
use vieww::widget::{Painter, Painting};

use crate::map::{outline, visible_tiles, LatLon, TileId, View, ISLANDS, REGIONS};
use crate::places::{HOMES, PLACES};
use crate::plan::{Mode, Trip};
use crate::tiles::TileStore;
use crate::{style, App, CARD, CORAL, INK, LAND, SEA, SUN, TEAL};

/// Everything one frame of the map draws.
#[derive(Debug, Clone)]
pub struct Chart {
    pub view: View,
    /// Home, the stops in order, home again.
    pub route: Vec<LatLon>,
    /// For each leg of the route, whether it leaves the road.
    pub leaps: Vec<bool>,
    pub home: Option<LatLon>,
    /// Draw every place as a dot, not only the trip's.
    pub all_places: bool,
    pub picked: Option<usize>,
    /// Draw how far home reaches: half a day by road, and overnight.
    pub reach: bool,
    /// A real base map is under this: draw what goes on a map, not the map.
    pub bare: bool,
    /// Places been to: drawn as suns.
    pub visited: Vec<usize>,
    /// Regions kept on the phone.
    pub packs: Vec<usize>,
    pub tiles: Option<Rc<TileStore>>,
}

impl Chart {
    /// The chart of a trip at `view`.
    pub fn of(view: View, trip: Option<&Trip>, home: usize) -> Self {
        let at = HOMES[home.min(HOMES.len() - 1)];
        let (route, leaps) = match trip {
            Some(trip) if !trip.stops.is_empty() => {
                (trip.points(), trip.legs().iter().map(|l| l.mode != Mode::Road).collect())
            }
            _ => (Vec::new(), Vec::new()),
        };
        Self {
            view,
            route,
            leaps,
            home: Some((at.lat, at.lon)),
            all_places: false,
            picked: None,
            reach: false,
            bare: false,
            visited: Vec::new(),
            packs: Vec::new(),
            tiles: None,
        }
    }
}

/// A circle of `km` around a point, as places.
fn ring(center: LatLon, km: f32) -> Vec<LatLon> {
    let dlat = km / 111.0;
    let dlon = km / (111.0 * center.0.to_radians().cos().max(0.2));
    (0..144u8)
        .map(|i| {
            let a = f32::from(i) / 144.0 * std::f32::consts::TAU;
            (center.0 + dlat * a.sin(), center.1 + dlon * a.cos())
        })
        .collect()
}

/// A polygon cut to a rectangle (Sutherland–Hodgman).
///
/// Zoomed in on a town, India is a polygon tens of thousands of pixels
/// across of which a phone's worth is on screen, and the rasteriser's work
/// follows the geometry it is handed, not the pixels that show. Cutting to
/// the view first makes a frame cost what it shows.
fn clipped(points: &[Offset], to: Rect) -> Vec<Offset> {
    let mut shape = points.to_vec();
    // Each edge: which side is inside, and where a segment crosses it.
    type Inside = fn(Offset, Rect) -> bool;
    type Cross = fn(Offset, Offset, Rect) -> Offset;
    let edges: [(Inside, Cross); 4] = [
        (|p, r| p.dx >= r.left, |a, b, r| Offset::new(r.left, a.dy + (b.dy - a.dy) * (r.left - a.dx) / (b.dx - a.dx))),
        (|p, r| p.dx <= r.right, |a, b, r| Offset::new(r.right, a.dy + (b.dy - a.dy) * (r.right - a.dx) / (b.dx - a.dx))),
        (|p, r| p.dy >= r.top, |a, b, r| Offset::new(a.dx + (b.dx - a.dx) * (r.top - a.dy) / (b.dy - a.dy), r.top)),
        (|p, r| p.dy <= r.bottom, |a, b, r| Offset::new(a.dx + (b.dx - a.dx) * (r.bottom - a.dy) / (b.dy - a.dy), r.bottom)),
    ];
    for (inside, cross) in edges {
        let from = std::mem::take(&mut shape);
        for (index, point) in from.iter().enumerate() {
            let before = from[(index + from.len() - 1) % from.len()];
            match (inside(before, to), inside(*point, to)) {
                (true, true) => shape.push(*point),
                (true, false) => shape.push(cross(before, *point, to)),
                (false, true) => {
                    shape.push(cross(before, *point, to));
                    shape.push(*point);
                }
                (false, false) => {}
            }
        }
        if shape.is_empty() {
            break;
        }
    }
    shape
}

/// The stretches of a line that come near a rectangle, each a path of its
/// own: an outline stroked only where it can be seen.
fn runs_near(points: &[Offset], near: Rect, close: bool) -> Vec<Path> {
    let touches = |a: Offset, b: Offset| {
        a.dx.max(b.dx) >= near.left && a.dx.min(b.dx) <= near.right && a.dy.max(b.dy) >= near.top && a.dy.min(b.dy) <= near.bottom
    };
    let count = if close { points.len() } else { points.len().saturating_sub(1) };
    let mut paths = Vec::new();
    let mut run: Option<Path> = None;
    for index in 0..count {
        let (a, b) = (points[index], points[(index + 1) % points.len()]);
        if touches(a, b) {
            let path = run.get_or_insert_with(|| {
                let mut path = Path::new();
                path.move_to(a);
                path
            });
            path.line_to(b);
        } else if let Some(done) = run.take() {
            paths.push(done);
        }
    }
    paths.extend(run);
    paths
}

fn polyline(points: impl Iterator<Item = Offset>, close: bool) -> Path {
    let mut path = Path::new();
    for (i, point) in points.enumerate() {
        if i == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    if close {
        path.close();
    }
    path
}

impl Painter for Chart {
    #[allow(clippy::too_many_lines)]
    fn paint(&self, book: &mut Sketchbook, size: Size) {
        let view = &self.view;
        let on = |at: LatLon| view.to_screen(at, size);
        let seen = |p: Offset, margin: f32| {
            p.dx >= -margin && p.dx <= size.width + margin && p.dy >= -margin && p.dy <= size.height + margin
        };
        let view_box = Rect::new(-24.0, -24.0, size.width + 24.0, size.height + 24.0);
        if !self.bare {
            book.rect(Rect::new(0.0, 0.0, size.width, size.height), SEA);

            // The graticule: every five degrees, like a chart.
            let line = Color::rgba(0x0B, 0x6E, 0x6E, 34);
            let (north_west, south_east) = (view.to_place(Offset::new(0.0, 0.0), size), view.to_place(Offset::new(size.width, size.height), size));
            #[allow(clippy::cast_possible_truncation)]
            let grid = |low: f32, high: f32| ((low / 5.0).floor() as i32..=(high / 5.0).ceil() as i32).map(|i| i as f32 * 5.0);
            if view.zoom < 8.5 {
                for lon in grid(north_west.1, south_east.1) {
                    let x = on((0.0, lon)).dx;
                    book.line(Offset::new(x, 0.0), Offset::new(x, size.height), line, 1.0);
                }
                for lat in grid(south_east.0, north_west.0) {
                    let y = on((lat, 0.0)).dy;
                    book.line(Offset::new(0.0, y), Offset::new(size.width, y), line, 1.0);
                }
            }

            // The land: filled where it shows, its coast stroked where it shows.
            let land: Vec<Offset> = outline().map(on).collect();
            book.fill(polyline(clipped(&land, view_box).into_iter(), true), LAND);
            for coast in runs_near(&land, view_box, true) {
                book.stroke_styled(coast, Color::rgba(0x0B, 0x6E, 0x6E, 150), 1.4, StrokeStyle::rounded());
            }
            let dot = (1.2 * 2f32.powf(view.zoom - 4.0)).clamp(1.5, 40.0);
            for (lon, lat) in ISLANDS {
                let p = on((lat, lon));
                if seen(p, dot) {
                    book.circle(p, dot, LAND);
                    book.ring(p, dot, 1.0, Color::rgba(0x0B, 0x6E, 0x6E, 150));
                }
            }
        }

        // Detail tiles, where a region has been downloaded.
        if let Some(store) = &self.tiles {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let z = (view.zoom.round() as u8).min(18);
            if z >= 3 {
                store.begin_drawing();
                let (mut sharp, mut soft) = (Vec::new(), Vec::new());
                for tile in visible_tiles(view, size, z) {
                    match store.ready(tile) {
                        Some(image) => sharp.push((tile, image)),
                        // Until it is, the same ground from further out.
                        None => soft.extend(store.stand_in(tile)),
                    }
                }
                soft.sort_by_key(|(t, _)| (t.z, t.x, t.y));
                soft.dedup_by_key(|(t, _)| *t);
                for (tile, image) in soft.into_iter().chain(sharp) {
                    let (a, b) = (on(tile.corner()), on(TileId { z: tile.z, x: tile.x + 1, y: tile.y + 1 }.corner()));
                    book.image(Rect::new(a.dx, a.dy, b.dx, b.dy), image);
                }
            }
        }

        // What is on the phone, as a dashed box.
        for region in &self.packs {
            let [south_west, north_east] = REGIONS[*region].corners();
            let (a, b) = (on(south_west), on(north_east));
            let rect = Rect::new(a.dx.min(b.dx), a.dy.min(b.dy), a.dx.max(b.dx), a.dy.max(b.dy));
            book.rrect(rect, 6.0, Color::rgba(0x0B, 0x6E, 0x6E, 22));
            book.stroke_styled(
                Path::rounded_rect(rect, 6.0),
                Color::rgba(0x0B, 0x6E, 0x6E, 170),
                1.2,
                StrokeStyle::rounded().dash(Dash::new([5.0, 4.0])),
            );
        }

        // How far home reaches.
        if let (true, Some(home)) = (self.reach, self.home) {
            let near: Vec<Offset> = ring(home, 230.0).into_iter().map(on).collect();
            book.fill(polyline(clipped(&near, view_box).into_iter(), true), Color::rgba(0xE9, 0xA2, 0x3B, 46));
            for arc in runs_near(&near, view_box, true) {
                book.stroke(arc, Color::rgba(0xB8, 0x3A, 0x22, 150), 1.2);
            }
            let far: Vec<Offset> = ring(home, 700.0).into_iter().map(on).collect();
            for arc in runs_near(&far, view_box, true) {
                book.stroke_styled(arc, Color::rgba(0xB8, 0x3A, 0x22, 130), 1.2, StrokeStyle::rounded().dash(Dash::new([6.0, 5.0])));
            }
        }

        // Every place, small.
        if self.all_places {
            for (index, place) in PLACES.iter().enumerate() {
                let p = on((place.lat, place.lon));
                if !seen(p, 8.0) {
                    continue;
                }
                book.circle(p, 4.2, CARD);
                book.circle(p, 2.8, if self.picked == Some(index) { CORAL } else { TEAL });
            }
        }

        for place in &self.visited {
            let p = on((PLACES[*place].lat, PLACES[*place].lon));
            if seen(p, 10.0) {
                book.circle(p, 8.0, CARD);
                book.circle(p, 5.5, SUN);
                book.ring(p, 5.5, 1.2, CORAL);
            }
        }

        // The route: a line on the road, dashes where it leaves it.
        for (index, pair) in self.route.windows(2).enumerate() {
            let (a, b) = (on(pair[0]), on(pair[1]));
            if a.dx.max(b.dx) < -200.0 || a.dx.min(b.dx) > size.width + 200.0 || a.dy.max(b.dy) < -200.0 || a.dy.min(b.dy) > size.height + 200.0 {
                continue;
            }
            let mut path = Path::new();
            if self.leaps.get(index).copied().unwrap_or(false) {
                // An arc, so a flight reads as one.
                let mid = Offset::new((a.dx + b.dx) / 2.0 - (b.dy - a.dy) * 0.18, (a.dy + b.dy) / 2.0 + (b.dx - a.dx) * 0.18);
                path.move_to(a).cubic_to(mid, mid, b);
                book.stroke_styled(path, CORAL, 2.2, StrokeStyle::rounded().dash(Dash::new([7.0, 6.0])));
            } else {
                path.move_to(a).line_to(b);
                book.stroke_styled(path.clone(), CARD, 5.0, StrokeStyle::rounded());
                book.stroke_styled(path, CORAL, 2.6, StrokeStyle::rounded());
            }
        }
        if self.route.len() > 2 {
            for stop in &self.route[1..self.route.len() - 1] {
                let p = on(*stop);
                book.circle(p, 8.5, CARD);
                book.circle(p, 6.0, CORAL);
            }
        }
        if let Some(home) = self.home {
            let p = on(home);
            book.circle(p, 8.0, CARD);
            book.circle(p, 5.5, INK);
            book.circle(p, 2.0, SUN);
        }
        if let Some(picked) = self.picked {
            let p = on((PLACES[picked].lat, PLACES[picked].lon));
            book.ring(p, 11.0, 2.2, CORAL);
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn label(text: &str, strong: bool) -> WidgetNode {
    Container::new()
        .decoration(BoxDecoration::new().color(CARD.with_alpha(if strong { 240 } else { 200 })).radius(6.0))
        .padding(EdgeInsets::symmetric(5.0, 1.0))
        .child(Text::new(text.to_owned()).style(style(11.0, if strong { FontWeight::Bold } else { FontWeight::Medium }, INK, 0.0)))
        .into()
}

/// A chart with its names on it, `size` big. Not interactive: a picture of a
/// trip, framed on it.
pub fn picture(chart: Chart, size: Size) -> WidgetNode {
    let mut layers: Vec<WidgetNode> = Vec::new();
    let names = names_for(&chart, size, 1.0);
    layers.push(Painting::sized(size, chart).into());
    layers.extend(names);
    SizedBox::from_size(size)
        .child(Clip::rounded(14.0).child(Stack::new().fit(StackFit::Expand).children(layers)))
        .into()
}

/// The names a chart shows: the trip's stops always; every place once the
/// map is close enough for them not to pile up.
///
/// Placed on whole device pixels, `ratio` of them to a point: a name that
/// rides a fraction of one along with the map has every letter drawn afresh
/// on every frame of a drag, and shimmers.
fn names_for(chart: &Chart, size: Size, ratio: f32) -> Vec<WidgetNode> {
    let on_pixel = |v: f32| if ratio > 0.0 { (v * ratio).round() / ratio } else { v };
    let mut names: Vec<(LatLon, &str, bool)> = Vec::new();
    let stops: &[LatLon] = if chart.route.len() > 2 { &chart.route[1..chart.route.len() - 1] } else { &[] };
    for (index, place) in PLACES.iter().enumerate() {
        let at = (place.lat, place.lon);
        let is_stop = stops.iter().any(|s| (s.0 - at.0).abs() < 1e-4 && (s.1 - at.1).abs() < 1e-4);
        let been = chart.visited.contains(&index);
        if is_stop || been || chart.picked == Some(index) || (chart.all_places && chart.view.zoom >= 5.6) {
            names.push((at, place.name, is_stop || been || chart.picked == Some(index)));
        }
    }
    if let Some(home) = chart.home {
        if let Some(city) = HOMES.iter().find(|h| (h.lat - home.0).abs() < 1e-4 && (h.lon - home.1).abs() < 1e-4) {
            names.push((home, city.name, true));
        }
    }
    // The trip's own names first, so they are the ones that find room.
    names.sort_by_key(|(_, _, strong)| !*strong);
    let mut taken: Vec<Rect> = Vec::new();
    let mut out = Vec::new();
    for (at, name, strong) in names {
        let p = chart.view.to_screen(at, size);
        if !(p.dx >= 4.0 && p.dx <= size.width - 4.0 && p.dy >= 4.0 && p.dy <= size.height - 4.0) {
            continue;
        }
        // About how big the label is: enough to keep names off each other.
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (name.chars().count() as f32 * 6.6 + 12.0, 17.0);
        // Right of the dot, left of it, under it, over it: the first that fits.
        let spots = [
            Rect::new(p.dx + 9.0, p.dy - 8.0, p.dx + 9.0 + w, p.dy - 8.0 + h),
            Rect::new(p.dx - 9.0 - w, p.dy - 8.0, p.dx - 9.0, p.dy - 8.0 + h),
            Rect::new(p.dx - w / 2.0, p.dy + 9.0, p.dx + w / 2.0, p.dy + 9.0 + h),
            Rect::new(p.dx - w / 2.0, p.dy - 9.0 - h, p.dx + w / 2.0, p.dy - 9.0),
        ];
        let clear = |r: &Rect| {
            r.left >= 2.0
                && r.right <= size.width - 2.0
                && r.top >= 2.0
                && r.bottom <= size.height - 2.0
                && !taken.iter().any(|t| r.left < t.right && t.left < r.right && r.top < t.bottom && t.top < r.bottom)
        };
        if let Some(index) = spots.iter().position(clear) {
            let spot = spots[index];
            taken.push(spot);
            let at = Positioned::new().top(on_pixel(spot.top));
            // Anchored on the side nearest the dot, so a width guessed a
            // little wrong never leaves a gap.
            let at = if index == 1 { at.right(on_pixel(size.width - spot.right)) } else { at.left(on_pixel(spot.left)) };
            out.push(at.child(label(name, strong)).into());
        }
    }
    out
}

/// The map tab's map: follows the finger, zooms about a pinch or the wheel,
/// coasts when let go, and a tap picks the place under it.
#[derive(Debug)]
pub struct MapView {
    pub app: Rc<App>,
}

impl Widget for MapView {
    fn debug_name(&self) -> &'static str {
        "MapView"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let ratio = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio;
        let app = self.app.clone();
        let view = app.view.get();
        let picked = app.spot.get();
        let trip_index = app.open_trip.get();
        let (home, kept, packs) = app.saved(|s| {
            (s.home, s.trips.get(trip_index).cloned(), s.packs.iter().map(|(region, _)| *region).collect::<Vec<_>>())
        });
        // Beside the Plan tab the map shows the plan being offered.
        let trip = if app.screen.get() == crate::Screen::Plan {
            let windows = app.windows();
            windows.get(app.picked.get().min(windows.len().saturating_sub(1))).map(|w| app.draft(w))
        } else {
            kept
        };
        let tiles = app.tile_store();
        let for_box = app.clone();
        let body = LayoutBuilder::new(move |c| {
            let size = Size::new(c.max_width, c.max_height);
            for_box.map_box.set(size);
            // Until it is moved, the map frames what it is showing.
            let view = if for_box.auto_fit.get() {
                for_box.fit_view(trip.as_ref(), size, 84.0)
            } else {
                view
            };
            for_box.shown.set(view);
            for_box.drew(view, size);
            // The tiles this view needs, fetched where they are not kept.
            let live = for_box.live_tiles();
            if live.is_some() {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let z = (view.zoom.round() as u8).clamp(3, 18);
                for_box.want_tiles(visible_tiles(&view, size, z));
            }
            let chart = Chart {
                bare: for_box.tiles_on.get(),
                all_places: true,
                picked,
                reach: true,
                packs: packs.clone(),
                tiles: tiles.clone(),
                ..Chart::of(view, trip.as_ref(), home)
            };
            let names = names_for(&chart, size, ratio);
            let mut layers: Vec<WidgetNode> = vec![Painting::new(chart).into()];
            layers.extend(names);
            // OpenStreetMap asks to be credited wherever its map is shown.
            if live.is_some_and(|url| url.contains("openstreetmap.org")) {
                layers.push(
                    Positioned::new()
                        // Under the row of buttons: the bottom is where the
                        // cards and the tabs are.
                        .right(8.0)
                        .top(62.0)
                        .child(
                            Container::new()
                                .padding(EdgeInsets::symmetric(6.0, 2.0))
                                .decoration(BoxDecoration::new().color(crate::CARD.with_alpha(215)).radius(6.0))
                                .child(crate::screens::text("© OpenStreetMap contributors", 10.0, FontWeight::Regular, crate::INK)),
                        )
                        .into(),
                );
            }
            Clip::rect().child(Stack::new().fit(StackFit::Expand).children(layers)).into()
        });

        let (a1, a2, a3, a4, a5, a6) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
        let (c1, c2, c3) = (app.clone(), app.clone(), app.clone());
        // A point on the screen, in the map's own box.
        let within = |app: &App, at: Offset| {
            let size = app.map_box.get();
            app.map_corner.get().map_or(Offset::new(size.width / 2.0, size.height / 2.0), |corner| Offset::new(at.dx - corner.dx, at.dy - corner.dy))
        };
        GestureDetector::new()
            .on_tap_down(move |d: TapDetails| c1.map_corner.set(Some(Offset::new(d.position.dx - d.local.dx, d.position.dy - d.local.dy))))
            .on_tap(move |d: TapDetails| {
                let place = a1.place_at(d.local);
                if place.is_some() {
                    vieww_ui_kit::sense::buzz(vieww::foundation::mobile::HapticPattern::Selection);
                }
                a1.pick_place(place);
            })
            .on_drag_start(move |d: DragDetails| c2.map_corner.set(Some(Offset::new(d.position.dx - d.local.dx, d.position.dy - d.local.dy))))
            .on_drag_update(move |d: DragDetails| a2.pan(d.delta))
            .on_drag_end(move |d: DragDetails| a3.fling(d.velocity))
            .on_scale_start(move |_: ScaleDetails| c3.pinch.set((1.0, Offset::new(0.0, 0.0))))
            .on_scale_update(move |d: ScaleDetails| {
                // Both are counted from where the pinch began: what is wanted
                // is how far the fingers have gone since the last move.
                let (scale, travelled) = a4.pinch.replace((d.scale, d.focal_delta));
                if scale > 0.0 && d.scale > 0.0 {
                    a4.zoom(within(&a4, d.focal), d.scale / scale);
                }
                a4.pan(Offset::new(d.focal_delta.dx - travelled.dx, d.focal_delta.dy - travelled.dy));
            })
            .on_scroll(move |e| {
                // The wheel rolled away from the person zooms in, and so do two
                // fingers spreading on a trackpad, which arrive as the same
                // thing: both are a positive `delta.dy` here.
                a5.zoom(within(&a5, e.position), 2f32.powf(e.delta.dy / 160.0));
            })
            .on_long_press(move |_| a6.frame(None))
            .child(body)
            .into()
    }
}
vieww::widget::widget_node_from!(MapView);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cal::Day;

    const BOX: Size = Size { width: 358.0, height: 420.0 };

    #[test]
    fn a_chart_draws_the_land_the_route_and_the_stops() {
        let mut trip = Trip::new(0, Day::ymd(2027, 1, 23).unwrap(), 5);
        trip.add(PLACES.iter().position(|p| p.name == "Coorg").unwrap());
        trip.add(PLACES.iter().position(|p| p.name == "Mysuru").unwrap());
        let bare = Chart::of(View::india(BOX), None, 0);
        let with = Chart::of(View::fit(&trip.points(), BOX, 40.0), Some(&trip), 0);
        let count = |chart: &Chart| {
            let mut book = Sketchbook::new();
            chart.paint(&mut book, BOX);
            book.len()
        };
        assert!(count(&bare) > 10, "sea, graticule, land, islands, home");
        // Three road legs (two strokes each) and two stops (two discs each).
        assert!(count(&with) >= 10, "{}", count(&with));
        assert_eq!(with.route.len(), 4);
        assert_eq!(with.leaps, vec![false, false, false]);
        assert_eq!(names_for(&with, BOX, 1.0).len(), 3, "Mysuru, Coorg and Bengaluru");
    }

    #[test]
    fn geometry_is_cut_to_what_shows() {
        let view_box = Rect::new(0.0, 0.0, 100.0, 100.0);
        // A square four times the view, around it: what is left is the view.
        let big = [Offset::new(-150.0, -150.0), Offset::new(250.0, -150.0), Offset::new(250.0, 250.0), Offset::new(-150.0, 250.0)];
        let cut = clipped(&big, view_box);
        assert_eq!(cut.len(), 4);
        assert!(cut.iter().all(|p| (0.0..=100.0).contains(&p.dx) && (0.0..=100.0).contains(&p.dy)), "{cut:?}");
        // One wholly outside is nothing; one wholly inside is itself.
        let away: Vec<Offset> = big.iter().map(|p| Offset::new(p.dx + 1000.0, p.dy)).collect();
        assert!(clipped(&away, view_box).is_empty());
        let small = [Offset::new(10.0, 10.0), Offset::new(40.0, 10.0), Offset::new(40.0, 40.0)];
        assert_eq!(clipped(&small, view_box), small.to_vec());
        // A line that crosses the view twice is two runs; its far side is none.
        let zigzag = [Offset::new(-50.0, 50.0), Offset::new(50.0, 50.0), Offset::new(50.0, 500.0), Offset::new(500.0, 500.0), Offset::new(500.0, 50.0), Offset::new(90.0, 50.0)];
        assert_eq!(runs_near(&zigzag, view_box, false).len(), 2);
        assert_eq!(runs_near(&away, view_box, true).len(), 0);
        // Zoomed in on a town the chart is a handful of sketches, not a continent.
        let town = Chart { reach: true, all_places: true, ..Chart::of(View::at((12.97, 77.59), 12.0), None, 0) };
        let mut book = Sketchbook::new();
        town.paint(&mut book, BOX);
        assert!(book.len() < 40, "{} sketches for a town", book.len());
    }

    #[test]
    fn a_reach_ring_is_about_as_wide_as_it_says() {
        let around = ring((12.97, 77.59), 230.0);
        for at in &around {
            let km = crate::places::km_between((12.97, 77.59), *at);
            assert!((215.0..245.0).contains(&km), "{km}");
        }
    }
}
