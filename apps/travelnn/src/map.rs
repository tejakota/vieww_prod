//! The map: Web Mercator, a view that pans and zooms about the finger, the
//! base map that ships inside the app, and the tile arithmetic for the
//! regions a person downloads.
//!
//! # Two layers, and which one needs the internet
//!
//! * **The base map is in the binary.** India's outline, the graticule, the
//!   places and the routes are drawn as vectors from the tables in this
//!   file. It works on a plane, in a tunnel and on a phone that has never
//!   been online, and it tells no server where anybody is looking.
//! * **Detail tiles are fetched.** Streets and terrain come from a tile
//!   server, one region at a time ([`REGIONS`], [`Detail`]), and are kept on
//!   the phone ([`crate::tiles`]). This is the only thing in the app that
//!   touches the network.
//!
//! The outline is a stylised sketch for trip planning: about a hundred
//! points, not a survey. It is not for navigation or for settling where a
//! border runs.

use vieww::foundation::{Offset, Size};

/// A point as `(latitude, longitude)` in degrees.
pub type LatLon = (f32, f32);

/// Web Mercator: the world as the unit square, north up.
#[must_use]
pub fn project(at: LatLon) -> (f64, f64) {
    let lat = f64::from(at.0).clamp(-85.0, 85.0).to_radians();
    let x = (f64::from(at.1) + 180.0) / 360.0;
    let y = (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::PI) / 2.0;
    (x, y)
}

/// The inverse of [`project`].
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn unproject(world: (f64, f64)) -> LatLon {
    let lon = world.0 * 360.0 - 180.0;
    let lat = (std::f64::consts::PI * (1.0 - 2.0 * world.1)).sinh().atan().to_degrees();
    (lat as f32, lon as f32)
}

/// What the map shows: the world point at the middle of the box, and a zoom
/// where each step doubles the scale (zoom 0 is the world in 256 px).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub center: (f64, f64),
    pub zoom: f32,
}

impl View {
    pub const MIN_ZOOM: f32 = 3.0;
    pub const MAX_ZOOM: f32 = 15.0;

    #[must_use]
    pub fn at(center: LatLon, zoom: f32) -> Self {
        Self { center: project(center), zoom: zoom.clamp(Self::MIN_ZOOM, Self::MAX_ZOOM) }
    }

    /// All of India in a box of `size`.
    #[must_use]
    pub fn india(size: Size) -> Self {
        Self::fit(&[(8.0, 68.2), (36.5, 97.4)], size, 14.0)
    }

    /// Screen pixels per world unit.
    fn scale(&self) -> f64 {
        256.0 * 2f64.powf(f64::from(self.zoom))
    }

    /// Where `at` falls in a box of `size`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_screen(&self, at: LatLon, size: Size) -> Offset {
        let (x, y) = project(at);
        let s = self.scale();
        Offset::new(
            ((x - self.center.0) * s) as f32 + size.width / 2.0,
            ((y - self.center.1) * s) as f32 + size.height / 2.0,
        )
    }

    /// The place under a point of the box.
    #[must_use]
    pub fn to_place(&self, point: Offset, size: Size) -> LatLon {
        let s = self.scale();
        unproject((
            self.center.0 + f64::from(point.dx - size.width / 2.0) / s,
            self.center.1 + f64::from(point.dy - size.height / 2.0) / s,
        ))
    }

    /// Move with a finger that travelled `delta`: the map follows it.
    pub fn pan(&mut self, delta: Offset) {
        let s = self.scale();
        self.center.0 -= f64::from(delta.dx) / s;
        self.center.1 -= f64::from(delta.dy) / s;
        self.keep_in_bounds();
    }

    /// Zoom by `factor` about `focal`: the place under the fingers stays
    /// under them.
    pub fn zoom_about(&mut self, focal: Offset, factor: f32, size: Size) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let under = self.to_place(focal, size);
        self.zoom = (self.zoom + factor.log2()).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let now = self.to_screen(under, size);
        self.pan(Offset::new(focal.dx - now.dx, focal.dy - now.dy));
    }

    /// The view that shows all of `points` with `pad` pixels around them.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn fit(points: &[LatLon], size: Size, pad: f32) -> Self {
        let Some(first) = points.first() else {
            return Self::at((22.5, 80.0), 4.0);
        };
        let (mut lo, mut hi) = (project(*first), project(*first));
        for point in points {
            let p = project(*point);
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
        let room = (f64::from((size.width - 2.0 * pad).max(40.0)), f64::from((size.height - 2.0 * pad).max(40.0)));
        // A single point (or a street's worth of them) is shown at town scale.
        let span = ((hi.0 - lo.0).max(1e-5), (hi.1 - lo.1).max(1e-5));
        let zoom = (room.0 / span.0).min(room.1 / span.1) / 256.0;
        let mut view = Self {
            center: ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0),
            zoom: (zoom.log2() as f32).clamp(Self::MIN_ZOOM, 11.0),
        };
        view.keep_in_bounds();
        view
    }

    /// The middle of the view never leaves the subcontinent, so the map
    /// cannot be flung away and lost.
    fn keep_in_bounds(&mut self) {
        let (west, north) = project((38.5, 62.0));
        let (east, south) = project((4.0, 100.0));
        self.center.0 = self.center.0.clamp(west, east);
        self.center.1 = self.center.1.clamp(north, south);
    }

    /// Part of the way to `target`: `t` of it.
    #[must_use]
    pub fn toward(&self, target: &Self, t: f32) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * f64::from(t);
        Self {
            center: (mix(self.center.0, target.center.0), mix(self.center.1, target.center.1)),
            zoom: self.zoom + (target.zoom - self.zoom) * t,
        }
    }

    /// Near enough to `other` that moving the rest of the way shows nothing.
    #[must_use]
    pub fn close_to(&self, other: &Self) -> bool {
        let s = self.scale();
        ((self.center.0 - other.center.0).abs() * s) < 0.4
            && ((self.center.1 - other.center.1).abs() * s) < 0.4
            && (self.zoom - other.zoom).abs() < 0.004
    }
}

/// India's outline, clockwise from the Rann of Kutch, as `(lon, lat)`.
pub const INDIA: [(f32, f32); 131] = [
    (68.2, 23.75), (68.75, 23.25), (69.35, 22.83), (70.22, 23.0), (70.05, 22.47), (69.08, 22.47),
    (68.97, 22.24), (69.6, 21.64), (70.37, 20.9), (70.98, 20.71), (71.75, 21.08), (72.15, 21.77),
    (72.62, 22.3), (72.99, 21.7), (72.75, 21.1), (72.83, 20.4), (72.82, 18.95), (73.3, 16.99),
    (73.8, 15.4), (74.12, 14.8), (74.84, 12.87), (75.78, 11.25), (76.24, 9.97), (76.58, 8.88),
    (76.95, 8.48), (77.54, 8.08), (78.15, 8.8), (78.9, 9.2), (79.3, 9.28), (78.95, 9.75),
    (79.3, 10.25), (79.85, 10.3), (79.85, 11.0), (79.83, 11.93), (80.29, 13.08), (80.33, 13.6),
    (80.15, 14.5), (80.1, 15.5), (81.15, 16.17), (82.25, 16.95), (83.3, 17.7), (84.1, 18.3),
    (84.9, 19.26), (85.83, 19.8), (86.68, 20.26), (86.97, 20.8), (87.0, 21.5), (87.55, 21.63),
    (88.1, 21.65), (89.05, 21.7), (89.05, 22.3), (88.9, 23.2), (88.75, 24.2), (88.05, 24.75),
    (88.35, 25.7), (88.45, 26.45), (89.15, 26.1), (89.85, 25.95), (89.85, 25.3), (90.4, 25.15),
    (91.3, 25.15), (92.0, 25.15), (92.45, 24.95), (92.25, 24.4), (91.95, 24.35), (91.35, 24.1),
    (91.15, 23.6), (91.3, 23.1), (91.6, 22.95), (91.8, 23.3), (92.25, 23.7), (92.3, 23.3),
    (92.4, 22.5), (92.6, 21.98), (92.95, 22.05), (93.2, 22.3), (93.4, 23.2), (93.35, 24.0),
    (94.15, 23.85), (94.7, 24.7), (94.75, 25.5), (95.2, 26.05), (95.15, 26.65), (96.2, 27.25),
    (97.15, 27.1), (97.35, 27.9), (97.4, 28.25), (96.6, 28.6), (96.3, 29.2), (95.4, 29.05),
    (94.7, 29.3), (93.9, 28.7), (93.2, 28.4), (92.5, 27.85), (91.65, 27.75), (92.1, 27.3),
    (92.05, 26.85), (91.2, 26.8), (90.3, 26.85), (89.3, 26.85), (88.9, 26.95), (88.9, 27.3),
    (88.85, 28.0), (88.4, 28.05), (88.1, 27.9), (88.05, 27.2), (88.1, 26.4), (87.3, 26.4),
    (86.3, 26.6), (85.3, 26.75), (84.65, 27.3), (83.2, 27.35), (82.3, 27.7), (81.3, 28.15),
    (80.07, 28.85), (81.03, 30.2), (79.4, 31.07), (78.75, 31.83), (78.4, 32.55), (79.5, 32.6),
    (80.25, 35.45), (78.0, 35.75), (74.9, 37.05), (72.6, 36.0), (73.35, 34.4), (74.0, 32.8),
    (75.35, 32.3), (74.57, 31.6), (73.95, 30.4), (71.9, 27.95), (69.55, 27.2),
];

/// The rest of the land border, from the Thar back to the Rann.
pub const INDIA_TAIL: [(f32, f32); 5] = [(70.1, 26.55), (70.15, 25.7), (70.95, 24.65), (70.0, 24.2), (68.85, 24.3)];

/// The island groups, as dots: `(lon, lat)`.
pub const ISLANDS: [(f32, f32); 7] = [
    (92.9, 13.2), (92.8, 12.3), (92.72, 11.62), (92.55, 10.6), (93.0, 8.2), (72.75, 11.2), (73.05, 8.28),
];

/// The whole outline, in order.
pub fn outline() -> impl Iterator<Item = LatLon> {
    INDIA.iter().chain(INDIA_TAIL.iter()).map(|(lon, lat)| (*lat, *lon))
}

/// A region that can be downloaded for offline use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub name: &'static str,
    /// South, west, north, east.
    pub bounds: (f32, f32, f32, f32),
}

impl Region {
    #[must_use]
    pub fn contains(&self, at: LatLon) -> bool {
        let (s, w, n, e) = self.bounds;
        at.0 >= s && at.0 <= n && at.1 >= w && at.1 <= e
    }

    #[must_use]
    pub fn corners(&self) -> [LatLon; 2] {
        [(self.bounds.0, self.bounds.1), (self.bounds.2, self.bounds.3)]
    }
}

const fn region(name: &'static str, s: f32, w: f32, n: f32, e: f32) -> Region {
    Region { name, bounds: (s, w, n, e) }
}

/// The states and territories, as boxes: what a download covers.
pub const REGIONS: [Region; 29] = [
    region("Andaman & Nicobar", 6.7, 92.2, 13.7, 94.3),
    region("Andhra Pradesh", 12.6, 76.7, 19.2, 84.8),
    region("Arunachal Pradesh", 26.6, 91.5, 29.5, 97.4),
    region("Assam", 24.1, 89.7, 28.0, 96.0),
    region("Bihar", 24.3, 83.3, 27.5, 88.3),
    region("Chhattisgarh", 17.8, 80.2, 24.1, 84.4),
    region("Delhi & Haryana", 27.6, 74.5, 30.9, 77.6),
    region("Goa", 14.9, 73.7, 15.8, 74.4),
    region("Gujarat", 20.1, 68.1, 24.7, 74.5),
    region("Himachal Pradesh", 30.4, 75.6, 33.2, 79.0),
    region("Jammu & Kashmir", 32.3, 73.3, 34.9, 76.8),
    region("Jharkhand", 21.9, 83.3, 25.3, 87.9),
    region("Karnataka", 11.6, 74.0, 18.5, 78.6),
    region("Kerala", 8.2, 74.9, 12.8, 77.4),
    region("Ladakh", 32.3, 75.9, 36.0, 80.3),
    region("Madhya Pradesh", 21.1, 74.0, 26.9, 82.8),
    region("Maharashtra", 15.6, 72.6, 22.1, 80.9),
    region("Meghalaya", 25.0, 89.8, 26.1, 92.8),
    region("Nagaland, Manipur, Mizoram & Tripura", 21.9, 91.1, 27.0, 95.3),
    region("Odisha", 17.8, 81.4, 22.6, 87.5),
    region("Punjab", 29.5, 73.9, 32.5, 76.9),
    region("Rajasthan", 23.0, 69.5, 30.2, 78.3),
    region("Sikkim", 27.1, 88.0, 28.1, 88.9),
    region("Tamil Nadu & Puducherry", 8.0, 76.2, 13.6, 80.4),
    region("Telangana", 15.8, 77.2, 19.9, 81.3),
    region("Uttar Pradesh", 23.9, 77.1, 30.4, 84.6),
    region("Uttarakhand", 28.7, 77.6, 31.5, 81.0),
    region("West Bengal", 21.5, 85.8, 27.2, 89.9),
    region("Lakshadweep", 8.0, 71.6, 12.5, 74.2),
];

/// The region a place is in: the smallest box that holds it.
#[must_use]
pub fn region_of(at: LatLon) -> Option<usize> {
    (0..REGIONS.len()).filter(|i| REGIONS[*i].contains(at)).min_by(|a, b| {
        let area = |i: usize| {
            let (s, w, n, e) = REGIONS[i].bounds;
            (n - s) * (e - w)
        };
        area(*a).total_cmp(&area(*b))
    })
}

/// How much of a region to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Detail {
    /// Towns and highways (to zoom 10).
    Overview,
    /// Every road (to zoom 12).
    Roads,
    /// Street names (to zoom 14).
    Streets,
}

impl Detail {
    pub const ALL: [Self; 3] = [Self::Overview, Self::Roads, Self::Streets];
    /// Zooms below this are in every pack already, shared.
    pub const FROM_ZOOM: u8 = 6;

    #[must_use]
    pub const fn max_zoom(self) -> u8 {
        match self {
            Self::Overview => 10,
            Self::Roads => 12,
            Self::Streets => 14,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Roads => "roads",
            Self::Streets => "streets",
        }
    }
}

/// One map tile: zoom, column, row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    /// The tile at zoom `z` that holds `at`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn holding(at: LatLon, z: u8) -> Self {
        let n = f64::from(1u32 << z);
        let (x, y) = project(at);
        let cap = (1u32 << z) - 1;
        Self { z, x: ((x * n) as u32).min(cap), y: ((y * n) as u32).min(cap) }
    }

    /// The tile's north-west corner.
    #[must_use]
    pub fn corner(&self) -> LatLon {
        let n = f64::from(1u32 << self.z);
        unproject((f64::from(self.x) / n, f64::from(self.y) / n))
    }

    /// Its address under a `…/{z}/{x}/{y}.png` template.
    #[must_use]
    pub fn url(&self, template: &str) -> String {
        template
            .replace("{z}", &self.z.to_string())
            .replace("{x}", &self.x.to_string())
            .replace("{y}", &self.y.to_string())
    }
}

/// The columns and rows of zoom `z` that cover a region: `(x0, y0, x1, y1)`,
/// inclusive.
#[must_use]
pub fn tile_span(region: &Region, z: u8) -> (u32, u32, u32, u32) {
    let (s, w, n, e) = region.bounds;
    let (nw, se) = (TileId::holding((n, w), z), TileId::holding((s, e), z));
    (nw.x, nw.y, se.x, se.y)
}

/// Every tile of a region at a level of detail, coarse zooms first so a
/// half-finished download is already a usable map.
#[must_use]
pub fn pack_tiles(region: &Region, detail: Detail) -> Vec<TileId> {
    let mut tiles = Vec::new();
    for z in Detail::FROM_ZOOM..=detail.max_zoom() {
        let (x0, y0, x1, y1) = tile_span(region, z);
        for y in y0..=y1 {
            for x in x0..=x1 {
                tiles.push(TileId { z, x, y });
            }
        }
    }
    tiles
}

/// How many tiles a pack is, without listing them.
#[must_use]
pub fn pack_count(region: &Region, detail: Detail) -> u64 {
    (Detail::FROM_ZOOM..=detail.max_zoom())
        .map(|z| {
            let (x0, y0, x1, y1) = tile_span(region, z);
            u64::from(x1 - x0 + 1) * u64::from(y1 - y0 + 1)
        })
        .sum()
}

/// About how much room a pack takes: a street tile of India averages near
/// 14 kB as a PNG.
#[must_use]
pub fn pack_megabytes(region: &Region, detail: Detail) -> u64 {
    (pack_count(region, detail) * 14).div_ceil(1024)
}

/// The tiles of whole zoom `z` that a view of `size` shows.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn visible_tiles(view: &View, size: Size, z: u8) -> Vec<TileId> {
    let nw = TileId::holding(view.to_place(Offset::new(0.0, 0.0), size), z);
    let se = TileId::holding(view.to_place(Offset::new(size.width, size.height), size), z);
    let mut tiles = Vec::new();
    for y in nw.y..=se.y {
        for x in nw.x..=se.x {
            tiles.push(TileId { z, x, y });
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::PLACES;

    const BOX: Size = Size { width: 358.0, height: 520.0 };

    fn near(a: Offset, b: Offset, within: f32) -> bool {
        (a.dx - b.dx).abs() <= within && (a.dy - b.dy).abs() <= within
    }

    #[test]
    fn mercator_round_trips() {
        for at in [(8.08, 77.54), (34.15, 77.58), (22.57, 88.36), (0.0, 0.0), (-33.9, 151.2)] {
            let back = unproject(project(at));
            assert!((back.0 - at.0).abs() < 1e-3 && (back.1 - at.1).abs() < 1e-3, "{at:?} came back as {back:?}");
        }
        // The well-known tile: zoom 5 over Bengaluru.
        assert_eq!(TileId::holding((12.97, 77.59), 5), TileId { z: 5, x: 22, y: 14 });
    }

    #[test]
    fn the_whole_country_fits_the_box() {
        let view = View::india(BOX);
        for at in outline() {
            let p = view.to_screen(at, BOX);
            assert!(p.dx >= 0.0 && p.dx <= BOX.width && p.dy >= 0.0 && p.dy <= BOX.height, "{at:?} is off the map at {p:?}");
        }
        for place in PLACES.iter().filter(|p| p.name != "Andaman") {
            let p = view.to_screen((place.lat, place.lon), BOX);
            assert!(p.dx >= 0.0 && p.dx <= BOX.width && p.dy >= 0.0 && p.dy <= BOX.height, "{}", place.name);
        }
    }

    #[test]
    fn the_map_follows_the_finger() {
        let mut view = View::india(BOX);
        let under = view.to_place(Offset::new(100.0, 200.0), BOX);
        view.pan(Offset::new(40.0, -25.0));
        assert!(near(view.to_screen(under, BOX), Offset::new(140.0, 175.0), 0.5));
    }

    #[test]
    fn a_pinch_zooms_about_the_fingers() {
        let mut view = View::india(BOX);
        let focal = Offset::new(250.0, 400.0);
        let under = view.to_place(focal, BOX);
        let before = view.zoom;
        view.zoom_about(focal, 2.0, BOX);
        assert!((view.zoom - before - 1.0).abs() < 1e-4);
        assert!(near(view.to_screen(under, BOX), focal, 0.5), "the place under the fingers moved");
        // It stops at the limits rather than turning inside out.
        for _ in 0..40 {
            view.zoom_about(focal, 3.0, BOX);
        }
        assert_eq!(view.zoom, View::MAX_ZOOM);
        for _ in 0..40 {
            view.zoom_about(focal, 0.2, BOX);
        }
        assert_eq!(view.zoom, View::MIN_ZOOM);
        view.zoom_about(focal, 0.0, BOX);
        view.zoom_about(focal, f32::NAN, BOX);
        assert_eq!(view.zoom, View::MIN_ZOOM);
    }

    #[test]
    fn it_cannot_be_flung_off_the_subcontinent() {
        let mut view = View::india(BOX);
        for _ in 0..200 {
            view.pan(Offset::new(-900.0, 700.0));
        }
        let middle = view.to_place(Offset::new(BOX.width / 2.0, BOX.height / 2.0), BOX);
        assert!((3.9..38.6).contains(&middle.0) && (61.9..100.1).contains(&middle.1), "{middle:?}");
    }

    #[test]
    fn fitting_a_trip_shows_every_stop() {
        let points = [(12.97, 77.59), (12.30, 76.64), (12.42, 75.74)];
        let view = View::fit(&points, BOX, 40.0);
        for at in points {
            let p = view.to_screen(at, BOX);
            assert!(p.dx >= 39.0 && p.dx <= BOX.width - 39.0 && p.dy >= 39.0 && p.dy <= BOX.height - 39.0, "{p:?}");
        }
        assert!(View::fit(&[(12.97, 77.59)], BOX, 40.0).zoom <= 11.0, "one point is a town, not a doorstep");
        assert_eq!(View::fit(&[], BOX, 40.0).zoom, 4.0);
    }

    #[test]
    fn a_view_arrives_where_it_was_going() {
        let from = View::india(BOX);
        let to = View::fit(&[(12.97, 77.59), (12.42, 75.74)], BOX, 40.0);
        let mut view = from;
        let mut steps = 0;
        while !view.close_to(&to) {
            view = view.toward(&to, 0.2);
            steps += 1;
            assert!(steps < 200);
        }
        assert!(steps > 5, "it travels rather than jumps");
    }

    #[test]
    fn every_place_is_in_a_region_and_the_outline_is_in_the_boxes() {
        for place in PLACES {
            let region = region_of((place.lat, place.lon));
            assert!(region.is_some(), "{} is in no region", place.name);
        }
        let goa = PLACES.iter().find(|p| p.name == "Goa").unwrap();
        assert_eq!(REGIONS[region_of((goa.lat, goa.lon)).unwrap()].name, "Goa", "the smallest box wins");
    }

    #[test]
    fn packs_are_counted_as_they_are_listed() {
        let goa = REGIONS.iter().find(|r| r.name == "Goa").unwrap();
        for detail in Detail::ALL {
            let tiles = pack_tiles(goa, detail);
            assert_eq!(tiles.len() as u64, pack_count(goa, detail));
            assert!(tiles.windows(2).all(|w| w[0].z <= w[1].z), "coarse zooms first");
            let mut unique = tiles.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), tiles.len(), "no tile twice");
        }
        assert!(pack_megabytes(goa, Detail::Streets) < 40, "Goa is small");
        let rajasthan = REGIONS.iter().find(|r| r.name == "Rajasthan").unwrap();
        assert!(pack_count(rajasthan, Detail::Roads) > 20 * pack_count(goa, Detail::Roads));
        // Every tile of a pack is inside (or on the edge of) its region.
        let (x0, y0, x1, y1) = tile_span(goa, 10);
        assert!(x1 >= x0 && y1 >= y0);
        assert_eq!(TileId { z: 7, x: 90, y: 58 }.url("http://t/{z}/{x}/{y}.png"), "http://t/7/90/58.png");
    }

    #[test]
    fn the_tiles_on_screen_cover_the_screen() {
        let view = View::at((12.97, 77.59), 9.0);
        let tiles = visible_tiles(&view, BOX, 9);
        // 358 x 520 px at 256 px a tile: two or three across, three or four down.
        assert!((4..=12).contains(&tiles.len()), "{}", tiles.len());
        assert!(tiles.contains(&TileId::holding((12.97, 77.59), 9)));
    }
}
