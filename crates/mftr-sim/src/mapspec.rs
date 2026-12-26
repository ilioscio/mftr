//! Map specs (12, D56): a lane map as a map maker draws it. Lines with widths (lanes, the
//! river, jungle paths, tall grass), clearings, rocks, camps, great-objective points and health
//! relics, on blue's half of a square map (below the river line, the diagonal from the top-left
//! corner to the bottom right). Red's half is blue's turned half a turn about the map's center
//! (like the reference 5v5 map: blue's top-side jungle is red's bottom side), so both teams get
//! the same map. Everything not drawn is wall.
//!
//! A map is one of two kinds (12 §1): **Classic** (1–5 lanes, a jungle, the base in blue's
//! corner) or **ARAM** (one lane whose start is the base, no jungle, health relics, a fountain
//! that doesn't heal). The Bridge is an ARAM map, Crossroads a Classic one.
//!
//! Building a map from a spec (`build`) is deterministic, so a server can send just the spec and
//! every client builds the same map:
//! 1. The lines become capsules on a grid of `CELL` cells, their edges gently wavy.
//! 2. The grid is turned onto red's half; ground cut off from the base becomes wall.
//! 3. Wall outlines are traced tile by tile (each outline a simple polygon, as the simulation
//!    needs), smoothed and simplified.

use crate::jungle::{Camp, CampKind};
use crate::lane::{BASE_TURRET_TIER, GATEHOUSE_TIER, Pacing};
use crate::map::{Layout, Map, MapId, Placement, Season, Stroke, StrokeKind};
use crate::math::Vec2;
use crate::world::{Team, UnitKind};

/// Grid cell of the build.
pub const CELL: f32 = 25.0;
/// Wall outlines are traced in square tiles of this many cells.
const TILE: usize = 32;
/// The sizes a Classic map can have (square, game units).
pub const SIZES: [f32; 3] = [10_000.0, 14_500.0, 16_000.0];
/// The sizes an ARAM map can have (The Bridge is the middle one).
pub const ARAM_SIZES: [f32; 3] = [9_000.0, 10_607.0, 12_000.0];
pub const MAX_LANES: usize = 5;
/// The base: blue's corner square, this share of the map's side.
pub const BASE_SHARE: f32 = 0.27;
/// Clearings carved around camps and great objectives.
pub const BUFF_CLEARING: f32 = 520.0;
pub const CAMP_CLEARING: f32 = 460.0;
pub const OBJECTIVE_CLEARING: f32 = 700.0;
/// A lane ends this close to the river line, where it joins its partner's turned half.
pub const LANE_END_SLACK: f32 = 450.0;
/// Rules: camps on a side, jungle ground as a share of a half.
pub const MIN_CAMPS: usize = 3;
pub const MIN_JUNGLE_SHARE: f32 = 0.05;
/// Default structure spots along a lane, as shares of its length from the base: the Gatehouse,
/// the gatehouse turret, the inner turret, the outer turret.
pub const STRUCTURE_SHARES: [f32; 4] = [0.08, 0.16, 0.45, 0.78];
/// The same on an ARAM lane, measured from its start (the back of the base): The Bridge's,
/// after the reference ARAM (17 §13): the outer turrets a third of the way from the center to
/// the Base, so the open ground between them is where teams fight.
pub const ARAM_STRUCTURE_SHARES: [f32; 4] = [0.392, 0.475, 0.583, 0.747];
/// An ARAM base is the start of its lane. Distances along it from its first point: the
/// fountain (and its radius), where champions appear, the Base, its two turrets (side by side,
/// this far either side of the lane) and where minion waves start. The Bridge's.
pub const ARAM_FOUNTAIN: f32 = 300.0;
pub const ARAM_FOUNTAIN_RADIUS: f32 = 600.0;
pub const ARAM_HOME: f32 = 450.0;
pub const ARAM_BASE: f32 = 1250.0;
pub const ARAM_BASE_TURRETS: f32 = 1650.0;
pub const ARAM_BASE_TURRET_SPREAD: f32 = 250.0;
pub const ARAM_WAVE_SPAWN: f32 = 1700.0;
/// The open court around an ARAM base: its center along the lane, and its radius.
pub const ARAM_COURT: (f32, f32) = (1300.0, 1450.0);
/// An ARAM lane runs at least this far (from its start to the center).
pub const ARAM_MIN_LANE: f32 = 4000.0;

/// What a map is played as (12 §1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapKind {
    /// 1–5 lanes, a jungle with camps, great objectives; the base in blue's corner.
    #[default]
    Classic,
    /// One lane, its start the base; no jungle; health relics; the fountain doesn't heal.
    Aram,
}

impl MapKind {
    pub fn key(self) -> &'static str {
        match self {
            MapKind::Classic => "classic",
            MapKind::Aram => "aram",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s {
            "classic" => Some(MapKind::Classic),
            "aram" => Some(MapKind::Aram),
            _ => None,
        }
    }

    /// The sizes a map of this kind can have.
    pub fn sizes(self) -> &'static [f32] {
        match self {
            MapKind::Classic => &SIZES,
            MapKind::Aram => &ARAM_SIZES,
        }
    }
}

/// A line with a width (a lane, river, jungle path or tall grass stroke).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub width: f32,
    pub points: Vec<Vec2>,
}

/// A map as drawn: blue's half (map coordinates, y down; blue's half has y > x).
#[derive(Clone, Debug, PartialEq)]
pub struct MapSpec {
    pub name: String,
    pub kind: MapKind,
    pub size: f32,
    /// From the base to the river line, in the order lanes are numbered (top, mid, bottom…).
    pub lanes: Vec<Line>,
    pub river: Vec<Line>,
    pub jungle: Vec<Line>,
    pub grass: Vec<Line>,
    /// Open ground: center and radius.
    pub clearings: Vec<(Vec2, f32)>,
    pub camps: Vec<(CampKind, Vec2)>,
    /// Great objectives (both of a pair, in the river).
    pub objectives: Vec<Vec2>,
    /// Structures moved along their lane: (lane, tier 1–4, distance from the lane's start).
    pub structures: Vec<(u8, u8, f32)>,
    /// Health relics (ARAM).
    pub relics: Vec<Vec2>,
    /// Rocks: walls in the open, center and radius.
    pub rocks: Vec<(Vec2, f32)>,
    /// The season it's dressed for by default (15 §9).
    pub season: Season,
}

impl MapSpec {
    pub fn new(name: &str, size: f32) -> Self {
        MapSpec {
            name: name.to_string(),
            kind: MapKind::Classic,
            size,
            lanes: Vec::new(),
            river: Vec::new(),
            jungle: Vec::new(),
            grass: Vec::new(),
            clearings: Vec::new(),
            camps: Vec::new(),
            objectives: Vec::new(),
            structures: Vec::new(),
            relics: Vec::new(),
            rocks: Vec::new(),
            season: Season::Summer,
        }
    }

    /// The base square's side.
    pub fn base_side(&self) -> f32 {
        self.size * BASE_SHARE
    }

    /// Red's image of a point: half a turn about the map's center.
    pub fn turn(&self, p: Vec2) -> Vec2 {
        Vec2::new(self.size - p.x, self.size - p.y)
    }

    /// The lanes in order down the river line, top first (by where each ends on it). A lane
    /// pairs with the lane as far from the other end: blue's top lane runs on into red's half
    /// of blue's bottom lane, turned (the middle lane of an odd count pairs with itself).
    pub fn lane_order(&self) -> Vec<usize> {
        let along = |i: usize| self.lanes[i].points.last().map_or(0.0, |p| p.x + p.y);
        let mut order: Vec<usize> = (0..self.lanes.len()).collect();
        order.sort_by(|a, b| along(*a).total_cmp(&along(*b)).then(a.cmp(b)));
        order
    }

    /// A point on blue's half (or on the river line).
    pub fn on_blue_half(p: Vec2) -> bool {
        p.y >= p.x
    }

    /// Blue's corner coordinates (`dx` right, `dy` up from blue's corner) on the map.
    pub fn corner(&self, dx: f32, dy: f32) -> Vec2 {
        Vec2::new(dx, self.size - dy)
    }

    /// The point `d` along the first lane from its start (ARAM: the back of the base).
    pub fn lane_point(&self, d: f32) -> Vec2 {
        self.lanes.first().map_or(Vec2::ZERO, |l| point_along(&l.points, d))
    }

    /// The first lane's direction at `d` along it.
    pub fn lane_dir(&self, d: f32) -> Vec2 {
        let (a, b) = (self.lane_point((d - 10.0).max(0.0)), self.lane_point(d + 10.0));
        let v = b - a;
        if v.length() > 0.0 { v * (1.0 / v.length()) } else { Vec2::new(1.0, -1.0) * std::f32::consts::FRAC_1_SQRT_2 }
    }

    /// Where blue's base is: (the Base, its two turrets, where champions appear, the fountain
    /// and its radius). Red's is the same turned.
    pub fn base_spots(&self) -> (Vec2, [Vec2; 2], Vec2, Vec2, f32) {
        match self.kind {
            MapKind::Classic => (
                self.corner(1800.0, 1800.0),
                [self.corner(2500.0, 2050.0), self.corner(2050.0, 2500.0)],
                self.corner(800.0, 800.0),
                self.corner(600.0, 600.0),
                750.0,
            ),
            MapKind::Aram => {
                let dir = self.lane_dir(ARAM_BASE_TURRETS);
                let across = Vec2::new(-dir.y, dir.x) * ARAM_BASE_TURRET_SPREAD;
                let t = self.lane_point(ARAM_BASE_TURRETS);
                (
                    self.lane_point(ARAM_BASE),
                    [t - across, t + across],
                    self.lane_point(ARAM_HOME),
                    self.lane_point(ARAM_FOUNTAIN),
                    ARAM_FOUNTAIN_RADIUS,
                )
            }
        }
    }

    // ---- text ---------------------------------------------------------------------------

    /// The spec as text (`*.mftrmap`): one item a line.
    pub fn to_text(&self) -> String {
        let pt = |p: Vec2| format!("{},{}", p.x.round() as i64, p.y.round() as i64);
        let line = |kind: &str, l: &Line| {
            let pts: Vec<String> = l.points.iter().map(|p| pt(*p)).collect();
            format!("{kind} {} {}\n", l.width.round() as i64, pts.join(" "))
        };
        let mut s = format!("mftr-map 1\nname {}\n", self.name);
        if self.kind != MapKind::Classic {
            s += &format!("kind {}\n", self.kind.key());
        }
        s += &format!("size {}\n", self.size.round() as i64);
        if self.season != Season::Summer {
            s += &format!("season {}\n", self.season.key());
        }
        for l in &self.lanes {
            s += &line("lane", l);
        }
        for l in &self.river {
            s += &line("river", l);
        }
        for l in &self.jungle {
            s += &line("jungle", l);
        }
        for l in &self.grass {
            s += &line("grass", l);
        }
        for (c, r) in &self.clearings {
            s += &format!("clearing {} {}\n", pt(*c), r.round() as i64);
        }
        for (k, p) in &self.camps {
            s += &format!("camp {} {}\n", camp_key(*k), pt(*p));
        }
        for p in &self.objectives {
            s += &format!("objective {}\n", pt(*p));
        }
        for (lane, tier, d) in &self.structures {
            s += &format!("structure {lane} {tier} {}\n", d.round() as i64);
        }
        for p in &self.relics {
            s += &format!("relic {}\n", pt(*p));
        }
        for (c, r) in &self.rocks {
            s += &format!("rock {} {}\n", pt(*c), r.round() as i64);
        }
        s
    }

    /// Read a spec from its text. Unknown lines are errors (with their line number).
    pub fn parse(text: &str) -> Result<MapSpec, String> {
        let mut spec = MapSpec::new("Untitled", SIZES[1]);
        let mut header = false;
        for (n, raw) in text.lines().enumerate() {
            let at = |e: &str| format!("line {}: {e}", n + 1);
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let mut words = raw.split_whitespace();
            let key = words.next().unwrap_or("");
            let rest: Vec<&str> = words.collect();
            let num = |s: &str| s.parse::<f32>().map_err(|_| at(&format!("not a number: {s}")));
            let point = |s: &str| -> Result<Vec2, String> {
                let (x, y) = s.split_once(',').ok_or_else(|| at(&format!("not a point: {s}")))?;
                Ok(Vec2::new(num(x)?, num(y)?))
            };
            let line = || -> Result<Line, String> {
                let (w, pts) = rest.split_first().ok_or_else(|| at("a width and points"))?;
                let points = pts.iter().map(|p| point(p)).collect::<Result<Vec<_>, _>>()?;
                if points.len() < 2 {
                    return Err(at("a line needs at least two points"));
                }
                Ok(Line { width: num(w)?, points })
            };
            match key {
                "mftr-map" => {
                    if rest.first() != Some(&"1") {
                        return Err(at("unknown format version"));
                    }
                    header = true;
                }
                "name" => spec.name = rest.join(" "),
                "kind" => {
                    let k = rest.first().ok_or_else(|| at("a kind"))?;
                    spec.kind = MapKind::from_key(k).ok_or_else(|| at(&format!("unknown kind: {k}")))?;
                }
                "size" => spec.size = num(rest.first().ok_or_else(|| at("a size"))?)?,
                "season" => {
                    let k = rest.first().ok_or_else(|| at("a season"))?;
                    spec.season = Season::from_key(k).ok_or_else(|| at(&format!("unknown season: {k}")))?;
                }
                "lane" => spec.lanes.push(line()?),
                "river" => spec.river.push(line()?),
                "jungle" => spec.jungle.push(line()?),
                "grass" => spec.grass.push(line()?),
                "clearing" if rest.len() == 2 => spec.clearings.push((point(rest[0])?, num(rest[1])?)),
                "camp" if rest.len() == 2 => {
                    let kind = camp_from_key(rest[0]).ok_or_else(|| at(&format!("unknown camp: {}", rest[0])))?;
                    spec.camps.push((kind, point(rest[1])?));
                }
                "objective" if rest.len() == 1 => spec.objectives.push(point(rest[0])?),
                "structure" if rest.len() == 3 => {
                    let (lane, tier) = (num(rest[0])? as u8, num(rest[1])? as u8);
                    spec.structures.push((lane, tier, num(rest[2])?));
                }
                "relic" if rest.len() == 1 => spec.relics.push(point(rest[0])?),
                "rock" if rest.len() == 2 => spec.rocks.push((point(rest[0])?, num(rest[1])?)),
                _ => return Err(at(&format!("can't read: {raw}"))),
            }
        }
        if !header {
            return Err("not a map file (no `mftr-map 1` line)".into());
        }
        Ok(spec)
    }

    // ---- geometry -----------------------------------------------------------------------

    /// The full path of lane `li` (in lane order) for blue, base to red's Base: blue's half to
    /// the river line, then its partner's half turned, backwards from the river line.
    pub fn lane_path(&self, li: usize) -> Vec<Vec2> {
        let order = self.lane_order();
        let n = order.len();
        if li >= n {
            return Vec::new();
        }
        let (mine, theirs) = (&self.lanes[order[li]].points, &self.lanes[order[n - 1 - li]].points);
        let on_axis = |p: Vec2| Vec2::new((p.x + p.y) / 2.0, (p.x + p.y) / 2.0);
        let mut path = mine.clone();
        let mut push = |p: Vec2| {
            if path.last().is_none_or(|q| q.distance(p) > 1.0) {
                path.push(p);
            }
        };
        let my_end = *mine.last().unwrap_or(&Vec2::ZERO);
        push(on_axis(my_end));
        let their: Vec<Vec2> = theirs.iter().rev().map(|p| self.turn(*p)).collect();
        if let Some(first) = their.first() {
            push(on_axis(*first));
        }
        for p in their {
            push(p);
        }
        path
    }

    /// Where structure `tier` (1–4) of `lane` stands on blue's half.
    pub fn structure_spot(&self, lane: usize, tier: u8) -> Option<Vec2> {
        let l = self.lanes.get(lane)?;
        let length = polyline_length(&l.points);
        let d = self
            .structures
            .iter()
            .find(|(sl, st, _)| *sl as usize == lane && *st == tier)
            .map(|(_, _, d)| *d)
            .unwrap_or_else(|| {
                let shares = if self.kind == MapKind::Aram { ARAM_STRUCTURE_SHARES } else { STRUCTURE_SHARES };
                shares[(4 - tier.clamp(1, 4)) as usize] * length
            });
        Some(point_along(&l.points, d.clamp(0.0, length)))
    }

    /// The clearing every camp and objective carves (center, radius), drawn ones included.
    pub fn all_clearings(&self) -> Vec<(Vec2, f32)> {
        let mut out = self.clearings.clone();
        for (k, p) in &self.camps {
            let r = if matches!(k, CampKind::Warden | CampKind::Brute) { BUFF_CLEARING } else { CAMP_CLEARING };
            out.push((*p, r));
        }
        out.extend(self.objectives.iter().map(|p| (*p, OBJECTIVE_CLEARING)));
        out
    }
}

/// The largest map text a server sends.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;

pub fn camp_key(k: CampKind) -> &'static str {
    match k {
        CampKind::Warden => "warden",
        CampKind::Brute => "brute",
        CampKind::Hounds => "hounds",
        CampKind::Toad => "toad",
        CampKind::Ravens => "ravens",
        CampKind::Crawlers => "crawlers",
    }
}

pub fn camp_from_key(s: &str) -> Option<CampKind> {
    Some(match s {
        "warden" => CampKind::Warden,
        "brute" => CampKind::Brute,
        "hounds" => CampKind::Hounds,
        "toad" => CampKind::Toad,
        "ravens" => CampKind::Ravens,
        "crawlers" => CampKind::Crawlers,
        _ => return None,
    })
}

pub fn polyline_length(pts: &[Vec2]) -> f32 {
    pts.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The point `d` along a polyline.
pub fn point_along(pts: &[Vec2], d: f32) -> Vec2 {
    let mut left = d;
    for w in pts.windows(2) {
        let len = w[0].distance(w[1]);
        if left <= len && len > 0.0 {
            return w[0] + (w[1] - w[0]) * (left / len);
        }
        left -= len;
    }
    *pts.last().unwrap_or(&Vec2::ZERO)
}

// ---- the grid -----------------------------------------------------------------------------

/// The built grid: what's open ground, and what's tall grass.
pub struct Grid {
    pub n: usize,
    pub open: Vec<bool>,
    pub grass: Vec<bool>,
    /// Open cells drawn but cut off from the base (validation).
    pub cut_off: Vec<usize>,
    /// Jungle cells (paths, clearings, camps) on blue's half (validation).
    pub jungle_cells: usize,
    /// Rocks on both halves (center, radius): walls added whole, not traced (a small traced
    /// outline would be simplified away).
    pub rocks: Vec<(Vec2, f32)>,
}

/// cos and sin of 22.5° (constants: no platform trigonometry in the simulation, 03 §17).
const COS_22_5: f32 = 0.923_879_5;
const SIN_22_5: f32 = 0.382_683_43;
const COS_45: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// A rock's wall: an octagon of radius `r` about `c`, its corners at 22.5° + k × 45°.
pub fn rock_polygon(c: Vec2, r: f32) -> Vec<Vec2> {
    let (a, b) = (COS_22_5 * r, SIN_22_5 * r);
    [(a, b), (b, a), (-b, a), (-a, b), (-a, -b), (-b, -a), (b, -a), (a, -b)]
        .iter()
        .map(|&(x, y)| Vec2::new(c.x + x, c.y + y))
        .collect()
}

/// Sixteen directions, every 22.5° from +x, as unit vectors.
const DIRECTIONS: [(f32, f32); 16] = [
    (1.0, 0.0),
    (COS_22_5, SIN_22_5),
    (COS_45, COS_45),
    (SIN_22_5, COS_22_5),
    (0.0, 1.0),
    (-SIN_22_5, COS_22_5),
    (-COS_45, COS_45),
    (-COS_22_5, SIN_22_5),
    (-1.0, 0.0),
    (-COS_22_5, -SIN_22_5),
    (-COS_45, -COS_45),
    (-SIN_22_5, -COS_22_5),
    (0.0, -1.0),
    (SIN_22_5, -COS_22_5),
    (COS_45, -COS_45),
    (COS_22_5, -SIN_22_5),
];

/// Smooth noise in [-1, 1] along a line (`t` in lengths of a wave), from a seed.
fn wave(t: f32, seed: u32) -> f32 {
    let hash = |i: i64| {
        let mut x = (i as u64 ^ (seed as u64).wrapping_mul(0x9E37_79B9)).wrapping_mul(0x2545_F491_4F6C_DD1D);
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 32;
        (x & 0xFFFF) as f32 / 32767.5 - 1.0
    };
    let i = t.floor();
    let f = t - i;
    let s = f * f * (3.0 - 2.0 * f);
    let (a, b) = (hash(i as i64), hash(i as i64 + 1));
    a + (b - a) * s
}

/// Paint a line's capsules into `cells`: its width wobbles by `wobble` (a share) along it.
fn paint_line(cells: &mut [bool], n: usize, l: &Line, wobble: f32, seed: u32) {
    let mut walked = 0.0;
    for w in l.points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = b - a;
        let len = seg.length();
        let reach = l.width * 0.5 * (1.0 + wobble) + CELL;
        let (lo, hi) = (a.min(b) - Vec2::new(reach, reach), a.max(b) + Vec2::new(reach, reach));
        let (c0, c1) = (((lo.x / CELL).floor().max(0.0)) as usize, ((hi.x / CELL).ceil() as usize).min(n));
        let (r0, r1) = (((lo.y / CELL).floor().max(0.0)) as usize, ((hi.y / CELL).ceil() as usize).min(n));
        for r in r0..r1 {
            for c in c0..c1 {
                let p = Vec2::new((c as f32 + 0.5) * CELL, (r as f32 + 0.5) * CELL);
                let t = if len > 0.0 { ((p - a).dot(seg) / (len * len)).clamp(0.0, 1.0) } else { 0.0 };
                let d = p.distance(a + seg * t);
                let half = l.width * 0.5 * (1.0 + wobble * wave((walked + t * len) / 420.0, seed));
                if d <= half {
                    cells[r * n + c] = true;
                }
            }
        }
        walked += len;
    }
}

fn paint_circle(cells: &mut [bool], n: usize, c: Vec2, radius: f32) {
    let (c0, c1) =
        ((((c.x - radius) / CELL).floor().max(0.0)) as usize, (((c.x + radius) / CELL).ceil() as usize).min(n));
    let (r0, r1) =
        ((((c.y - radius) / CELL).floor().max(0.0)) as usize, (((c.y + radius) / CELL).ceil() as usize).min(n));
    for r in r0..r1 {
        for col in c0..c1 {
            let p = Vec2::new((col as f32 + 0.5) * CELL, (r as f32 + 0.5) * CELL);
            if p.distance(c) <= radius {
                cells[r * n + col] = true;
            }
        }
    }
}

/// Union each cell with its image half a turn about the grid's center.
fn turn_cells(cells: &mut [bool], n: usize) {
    let total = n * n;
    for i in 0..total / 2 {
        let j = total - 1 - i;
        let v = cells[i] || cells[j];
        cells[i] = v;
        cells[j] = v;
    }
}

impl Grid {
    pub fn build(spec: &MapSpec) -> Grid {
        let n = (spec.size / CELL).ceil() as usize;
        let mut open = vec![false; n * n];
        // The base: blue's corner (Classic), or a court around the lane's start (ARAM).
        match spec.kind {
            MapKind::Classic => {
                let b = spec.base_side();
                paint_rect(&mut open, n, Vec2::new(0.0, spec.size - b), Vec2::new(b, spec.size));
            }
            MapKind::Aram if !spec.lanes.is_empty() => {
                paint_circle(&mut open, n, spec.lane_point(ARAM_COURT.0), ARAM_COURT.1);
            }
            MapKind::Aram => {}
        }
        for (i, l) in spec.lanes.iter().enumerate() {
            paint_line(&mut open, n, l, 0.05, 100 + i as u32);
        }
        for (i, l) in spec.river.iter().enumerate() {
            paint_line(&mut open, n, l, 0.18, 200 + i as u32);
        }
        let mut jungle = vec![false; n * n];
        for (i, l) in spec.jungle.iter().enumerate() {
            paint_line(&mut jungle, n, l, 0.16, 300 + i as u32);
        }
        for (c, r) in spec.all_clearings() {
            paint_circle(&mut jungle, n, c, r);
        }
        let jungle_cells = (0..n * n).filter(|i| jungle[*i] && !open[*i] && i / n > i % n).count();
        for (o, j) in open.iter_mut().zip(&jungle) {
            *o |= *j;
        }
        turn_cells(&mut open, n);
        // Open ground cut off from the base is wall.
        let start = {
            let f = spec.base_spots().3;
            ((f.y / CELL) as usize).min(n - 1) * n + ((f.x / CELL) as usize).min(n - 1)
        };
        let mut reached = vec![false; n * n];
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if reached[i] || !open[i] {
                continue;
            }
            reached[i] = true;
            let (r, c) = (i / n, i % n);
            if r > 0 {
                stack.push(i - n);
            }
            if r + 1 < n {
                stack.push(i + n);
            }
            if c > 0 {
                stack.push(i - 1);
            }
            if c + 1 < n {
                stack.push(i + 1);
            }
        }
        let cut_off = (0..n * n).filter(|i| open[*i] && !reached[*i]).collect();
        let open = reached;
        let mut grass = vec![false; n * n];
        for (i, l) in spec.grass.iter().enumerate() {
            paint_line(&mut grass, n, l, 0.2, 400 + i as u32);
        }
        turn_cells(&mut grass, n);
        for (g, o) in grass.iter_mut().zip(&open) {
            *g &= *o;
        }
        let rocks = spec.rocks.iter().flat_map(|&(c, r)| [(c, r), (spec.turn(c), r)]).collect();
        Grid { n, open, grass, cut_off, jungle_cells, rocks }
    }

    /// The ground that's cut off, for showing where: strips one cell high, each its corner and its
    /// length.
    pub fn cut_off_strips(&self) -> Vec<(Vec2, f32)> {
        let mut out: Vec<(Vec2, f32)> = Vec::new();
        let mut last = None;
        for &i in &self.cut_off {
            match out.last_mut() {
                Some(strip) if last == Some(i - 1) && !i.is_multiple_of(self.n) => strip.1 += CELL,
                _ => out.push((Vec2::new((i % self.n) as f32 * CELL, (i / self.n) as f32 * CELL), CELL)),
            }
            last = Some(i);
        }
        out
    }

    pub fn open_at(&self, p: Vec2) -> bool {
        let (c, r) = ((p.x / CELL).floor(), (p.y / CELL).floor());
        !self.rocks.iter().any(|(rc, rr)| p.distance(*rc) <= *rr)
            && c >= 0.0
            && r >= 0.0
            && (c as usize) < self.n
            && (r as usize) < self.n
            && self.open[r as usize * self.n + c as usize]
    }
}

fn paint_rect(cells: &mut [bool], n: usize, lo: Vec2, hi: Vec2) {
    let (c0, c1) = (((lo.x / CELL).floor().max(0.0)) as usize, ((hi.x / CELL).ceil() as usize).min(n));
    let (r0, r1) = (((lo.y / CELL).floor().max(0.0)) as usize, ((hi.y / CELL).ceil() as usize).min(n));
    for r in r0..r1 {
        for c in c0..c1 {
            cells[r * n + c] = true;
        }
    }
}

// ---- tracing ------------------------------------------------------------------------------

/// The outlines of the `true` cells of `cells` within the tile `[x0, x1) × [y0, y1)`: one simple
/// polygon per 4-connected piece (no holes: open ground inside a tile always reaches its edge),
/// in grid corner coordinates. Corners on the tile's edge are flagged (they stay put when
/// smoothing, so neighboring tiles' outlines still meet).
fn trace_tile(cells: &[bool], n: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<Vec<(i32, i32, bool)>> {
    let inside = |c: i64, r: i64| {
        c >= x0 as i64 && r >= y0 as i64 && c < x1 as i64 && r < y1 as i64 && cells[r as usize * n + c as usize]
    };
    let mut seen = vec![false; (x1 - x0) * (y1 - y0)];
    let local = |c: usize, r: usize| (r - y0) * (x1 - x0) + (c - x0);
    let mut out = Vec::new();
    for r in y0..y1 {
        for c in x0..x1 {
            if !cells[r * n + c] || seen[local(c, r)] {
                continue;
            }
            // The piece.
            let mut piece = Vec::new();
            let mut stack = vec![(c, r)];
            seen[local(c, r)] = true;
            while let Some((pc, pr)) = stack.pop() {
                piece.push((pc, pr));
                for (dc, dr) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let (qc, qr) = (pc as i64 + dc, pr as i64 + dr);
                    if inside(qc, qr) && !seen[local(qc as usize, qr as usize)] {
                        seen[local(qc as usize, qr as usize)] = true;
                        stack.push((qc as usize, qr as usize));
                    }
                }
            }
            // Its boundary edges, clockwise around each cell (y down).
            let mut edges: std::collections::BTreeMap<(i32, i32), Vec<(i32, i32)>> = std::collections::BTreeMap::new();
            let mut add = |a: (i32, i32), b: (i32, i32)| edges.entry(a).or_default().push(b);
            for &(pc, pr) in &piece {
                let (x, y) = (pc as i32, pr as i32);
                let (ci, ri) = (pc as i64, pr as i64);
                if !inside(ci, ri - 1) {
                    add((x, y), (x + 1, y));
                }
                if !inside(ci + 1, ri) {
                    add((x + 1, y), (x + 1, y + 1));
                }
                if !inside(ci, ri + 1) {
                    add((x + 1, y + 1), (x, y + 1));
                }
                if !inside(ci - 1, ri) {
                    add((x, y + 1), (x, y));
                }
            }
            // Link them into loops; where two leave a corner (pieces touching diagonally), take
            // the sharper turn so loops stay apart.
            while let Some((&start, _)) = edges.iter().find(|(_, v)| !v.is_empty()) {
                let mut lp = vec![start];
                let (mut at, mut dir) = (start, (0, 0));
                loop {
                    let outs = edges.get_mut(&at).expect("an outgoing edge");
                    let pick = (0..outs.len())
                        .max_by_key(|&i| {
                            let d = (outs[i].0 - at.0, outs[i].1 - at.1);
                            dir.0 * d.1 - dir.1 * d.0
                        })
                        .expect("an edge");
                    let next = outs.swap_remove(pick);
                    dir = (next.0 - at.0, next.1 - at.1);
                    at = next;
                    if at == start {
                        break;
                    }
                    lp.push(at);
                }
                // Corners only (drop points in the middle of straight runs).
                let m = lp.len();
                let corners: Vec<(i32, i32, bool)> = (0..m)
                    .filter(|&i| {
                        let (p, q, s) = (lp[(i + m - 1) % m], lp[i], lp[(i + 1) % m]);
                        (q.0 - p.0) * (s.1 - q.1) - (q.1 - p.1) * (s.0 - q.0) != 0
                    })
                    .map(|i| {
                        let (x, y) = lp[i];
                        let edge = x == x0 as i32 || x == x1 as i32 || y == y0 as i32 || y == y1 as i32;
                        (x, y, edge)
                    })
                    .collect();
                if corners.len() >= 3 {
                    out.push(corners);
                }
            }
        }
    }
    out
}

/// Round a traced outline: two Chaikin passes (pinned corners stay), then drop points that
/// deviate less than `tolerance` from the line through their neighbors.
fn smooth(corners: &[(i32, i32, bool)], tolerance: f32) -> Vec<Vec2> {
    let mut pts: Vec<(Vec2, bool)> =
        corners.iter().map(|&(x, y, pin)| (Vec2::new(x as f32, y as f32) * CELL, pin)).collect();
    for _ in 0..2 {
        let m = pts.len();
        let mut next: Vec<(Vec2, bool)> = Vec::with_capacity(m * 2);
        for i in 0..m {
            let ((p, pp), (q, qp)) = (pts[i], pts[(i + 1) % m]);
            let a = if pp { (p, true) } else { (p * 0.75 + q * 0.25, false) };
            let b = if qp { (q, true) } else { (p * 0.25 + q * 0.75, false) };
            for v in [a, b] {
                if next.last().is_none_or(|l: &(Vec2, bool)| l.0.distance(v.0) > 0.01) {
                    next.push(v);
                }
            }
        }
        if next.len() > 1 && next[0].0.distance(next[next.len() - 1].0) < 0.01 {
            next.pop();
        }
        pts = next;
    }
    // Drop near-straight points (never pinned ones), one pass. Each is measured from the last
    // point kept, so an outline with nothing pinned (a grass patch) keeps its first point:
    // measured from neighbors alone, every point of a smooth loop would go.
    let m = pts.len();
    let anchored = pts.iter().any(|p| p.1);
    let mut out: Vec<Vec2> = Vec::with_capacity(m);
    for i in 0..m {
        let (p, pin) = pts[i];
        let prev = out.last().copied().unwrap_or(pts[(i + m - 1) % m].0);
        let next = pts[(i + 1) % m].0;
        if pin || (out.is_empty() && !anchored) || crate::map::dist_point_segment(p, prev, next) >= tolerance {
            out.push(p);
        }
    }
    out
}

/// The wall polygons of a built grid.
pub fn walls(grid: &Grid) -> Vec<Vec<Vec2>> {
    let n = grid.n;
    let wall: Vec<bool> = grid.open.iter().map(|o| !o).collect();
    let mut out = Vec::new();
    for ty in (0..n).step_by(TILE) {
        for tx in (0..n).step_by(TILE) {
            for outline in trace_tile(&wall, n, tx, ty, (tx + TILE).min(n), (ty + TILE).min(n)) {
                let poly = smooth(&outline, 6.0);
                if poly.len() >= 3 {
                    out.push(poly);
                }
            }
        }
    }
    out
}

/// The tall-grass polygons of a built grid (traced whole: grass patches have no holes).
pub fn grass(grid: &Grid) -> Vec<Vec<Vec2>> {
    trace_tile(&grid.grass, grid.n, 0, 0, grid.n, grid.n)
        .iter()
        .map(|o| smooth(o, 6.0))
        .filter(|p| p.len() >= 3)
        .collect()
}

// ---- the map ------------------------------------------------------------------------------

/// Build the map a spec describes (whatever its problems: `problems` lists them).
pub fn build(spec: &MapSpec, id: MapId) -> Map {
    let grid = Grid::build(spec);
    let size = Vec2::new(spec.size, spec.size);
    let mut wall_polys = walls(&grid);
    wall_polys.extend(grid.rocks.iter().map(|&(c, r)| rock_polygon(c, r)));
    let mut map = Map::new(id, wall_polys, grass(&grid), Some(size));
    let red = |p: Vec2| spec.turn(p);
    let aram = spec.kind == MapKind::Aram;
    let order = spec.lane_order();
    let n = order.len();
    let (base, base_turrets, home, fountain, fountain_radius) = spec.base_spots();
    // Structures: per lane on blue's half (the base's fixed by the kind); red's are blue's
    // turned, on the partner lane.
    let mut blue: Vec<(UnitKind, Vec2, u8, u8)> = Vec::new();
    for (li, &lane) in order.iter().enumerate() {
        for tier in 1..=GATEHOUSE_TIER {
            let kind = if tier == GATEHOUSE_TIER { UnitKind::Gatehouse } else { UnitKind::Turret };
            if let Some(p) = spec.structure_spot(lane, tier) {
                blue.push((kind, p, tier, li as u8));
            }
        }
    }
    let mid = (n / 2) as u8;
    for t in base_turrets {
        blue.push((UnitKind::Turret, t, BASE_TURRET_TIER, mid));
    }
    blue.push((UnitKind::Base, base, BASE_TURRET_TIER + 1, mid));
    let mut placements = Vec::new();
    for (kind, pos, tier, lane) in blue {
        let red_lane = if tier > GATEHOUSE_TIER { lane } else { (n - 1) as u8 - lane };
        placements.push(Placement { kind, team: Team::Blue, pos, tier, lane });
        placements.push(Placement { kind, team: Team::Red, pos: red(pos), tier, lane: red_lane });
    }
    // Health relics: neutral, both halves.
    for &p in &spec.relics {
        for pos in [p, red(p)] {
            placements.push(Placement { kind: UnitKind::Relic, team: Team::Blue, pos, tier: 0, lane: 0 });
        }
    }
    let red_base = red(base);
    let mut lanes = Vec::new();
    let mut wave_spawn = Vec::new();
    for li in 0..n {
        let mut path = spec.lane_path(li);
        if aram {
            // Waves start out of the base and walk to the enemy's Base.
            let total = polyline_length(&path);
            let mut walked = 0.0;
            let mut blue_path = Vec::new();
            for w in path.windows(2) {
                walked += w[0].distance(w[1]);
                if walked > ARAM_WAVE_SPAWN && walked < total - ARAM_BASE {
                    blue_path.push(w[1]);
                }
            }
            blue_path.push(red_base);
            let red_path: Vec<Vec2> = blue_path.iter().map(|p| red(*p)).collect();
            let start = spec.lane_point(ARAM_WAVE_SPAWN);
            lanes.push([blue_path, red_path]);
            wave_spawn.push([start, red(start)]);
            continue;
        }
        let start = path[0];
        let mut blue_path: Vec<Vec2> = path.iter().skip(1).copied().collect();
        blue_path.push(red_base);
        path.reverse();
        let red_start = path[0];
        let mut red_path: Vec<Vec2> = path.iter().skip(1).copied().collect();
        red_path.push(base);
        lanes.push([blue_path, red_path]);
        wave_spawn.push([start, red_start]);
    }
    // Camps on both halves, facing the nearest open ground away from their wall.
    let mut camps = Vec::new();
    for &(kind, pos) in &spec.camps {
        for p in [pos, red(pos)] {
            camps.push(Camp { kind, pos: p, facing: open_side(&grid, p) });
        }
    }
    // The river's course for drawing: blue's bank line, then red's (the jump between them runs
    // along the river).
    let river = spec.river.first().map(|l| {
        let mut pts = l.points.clone();
        pts.extend(l.points.iter().map(|p| red(*p)));
        pts
    });
    // The drawn features, both halves, for the client's ground (15 §3).
    let mut strokes = Vec::new();
    for (kind, lines) in [
        (StrokeKind::Lane, &spec.lanes),
        (StrokeKind::River, &spec.river),
        (StrokeKind::Jungle, &spec.jungle),
        (StrokeKind::Grass, &spec.grass),
    ] {
        for l in lines {
            strokes.push(Stroke { kind, width: l.width, points: l.points.clone() });
            strokes.push(Stroke { kind, width: l.width, points: l.points.iter().map(|p| red(*p)).collect() });
        }
    }
    for (c, r) in spec.all_clearings() {
        for p in [c, red(c)] {
            strokes.push(Stroke { kind: StrokeKind::Clearing, width: r * 2.0, points: vec![p] });
        }
    }
    map.layout = Layout {
        lanes,
        wave_spawn,
        champion_spawn: [home, red(home)],
        fountains: [Some((fountain, fountain_radius)), Some((red(fountain), fountain_radius))],
        shops: match id {
            MapId::Bridge | MapId::HordeBridge => [Some(Vec2::new(954.74, 8545.79)), Some(Vec2::new(8976.47, 388.57))],
            MapId::Crossroads => [Some(Vec2::new(247.87, 13028.45)), Some(Vec2::new(13547.87, -271.55))],
            _ => [None; 2],
        },
        fountain_heals: !aram,
        placements,
        pacing: if aram { Pacing::Aram } else { Pacing::Classic },
        river: river.unwrap_or_default(),
        plating: !aram,
        backdoor: !aram,
        camps,
        wards: !aram,
        strokes,
        season: spec.season,
    };
    map
}

/// The direction from `p` toward the most open ground around it (a camp's front).
fn open_side(grid: &Grid, p: Vec2) -> Vec2 {
    let mut best = (0, Vec2::new(0.0, 1.0));
    for &(x, y) in &DIRECTIONS {
        let dir = Vec2::new(x, y);
        let reach = (1..=40).take_while(|s| grid.open_at(p + dir * (*s as f32 * CELL))).count();
        if reach > best.0 {
            best = (reach, dir);
        }
    }
    best.1
}

/// What's wrong with a spec, in words (empty: it can be exported and played).
pub fn problems(spec: &MapSpec) -> Vec<String> {
    let mut out = Vec::new();
    let aram = spec.kind == MapKind::Aram;
    if !spec.kind.sizes().contains(&spec.size) {
        out.push(format!("The size must be one of {:?}.", spec.kind.sizes()));
    }
    if aram && spec.lanes.len() != 1 {
        out.push(format!("An ARAM map has exactly one lane (it has {}).", spec.lanes.len()));
    } else if spec.lanes.is_empty() || spec.lanes.len() > MAX_LANES {
        out.push(format!("A map needs 1 to {MAX_LANES} lanes (it has {}).", spec.lanes.len()));
    }
    let b = spec.base_side();
    let in_base = |p: Vec2| p.x <= b && p.y >= spec.size - b;
    for (i, l) in spec.lanes.iter().enumerate() {
        let (first, last) = (l.points[0], *l.points.last().unwrap());
        if aram {
            if polyline_length(&l.points) < ARAM_MIN_LANE {
                out.push(format!(
                    "An ARAM lane must run at least {ARAM_MIN_LANE} from its start (its base) to the center."
                ));
            }
            if !MapSpec::on_blue_half(first) {
                out.push("The lane must start on blue's half (its start is blue's base).".into());
            }
        } else if !in_base(first) {
            out.push(format!("Lane {} must start in the base.", i + 1));
        }
        if (last.x - last.y).abs() / std::f32::consts::SQRT_2 > LANE_END_SLACK {
            out.push(format!("Lane {} must end on the river line.", i + 1));
        }
    }
    // Paired lanes meet on the river line: each ends where its partner's turned end is.
    let order = spec.lane_order();
    let n = order.len();
    for li in 0..n.div_ceil(2) {
        let (a, b) = (order[li], order[n - 1 - li]);
        let (ea, eb) = (*spec.lanes[a].points.last().unwrap(), *spec.lanes[b].points.last().unwrap());
        let along = |p: Vec2| (p.x + p.y) / 2.0;
        if (along(ea) + along(eb) - spec.size).abs() > 2.0 * LANE_END_SLACK {
            out.push(if a == b {
                format!("Lane {} is the middle lane: it must end at the map's center.", a + 1)
            } else {
                format!(
                    "Lanes {} and {} must end at matching spots on the river line (each where the other's turned end is).",
                    a + 1,
                    b + 1
                )
            });
        }
    }
    let grid = Grid::build(spec);
    if !grid.cut_off.is_empty() && !spec.lanes.is_empty() {
        out.push("Some drawn ground doesn't connect to the lanes or the base.".into());
    }
    let half = (grid.n * grid.n / 2) as f32;
    if aram {
        if !spec.camps.is_empty() || !spec.objectives.is_empty() {
            out.push("ARAM maps have no jungle camps or great objectives.".into());
        }
        for (i, p) in spec.relics.iter().enumerate() {
            if !MapSpec::on_blue_half(*p) {
                out.push(format!("Health relic {} must be on blue's half (below the river line).", i + 1));
            } else if !grid.open_at(*p) {
                out.push(format!("Health relic {} is in a wall.", i + 1));
            }
        }
        if !spec.lanes.is_empty() {
            let (base, turrets, home, fountain, _) = spec.base_spots();
            for (what, p) in [
                ("The Base", base),
                ("A base turret", turrets[0]),
                ("A base turret", turrets[1]),
                ("The fountain", fountain),
                ("The spawn point", home),
            ] {
                if !grid.open_at(p) {
                    out.push(format!("{what} is in a wall (a rock?)."));
                }
            }
        }
        for lane in 0..spec.lanes.len() {
            for tier in 1..=GATEHOUSE_TIER {
                if let Some(p) = spec.structure_spot(lane, tier)
                    && !grid.open_at(p)
                {
                    out.push(format!("The tier-{tier} structure is in a wall."));
                }
            }
        }
        return out;
    }
    if !spec.relics.is_empty() {
        out.push("Health relics are for ARAM maps.".into());
    }
    if (grid.jungle_cells as f32) < MIN_JUNGLE_SHARE * half {
        out.push(format!(
            "The jungle is too small ({:.1}% of a half; at least {:.0}%).",
            100.0 * grid.jungle_cells as f32 / half,
            100.0 * MIN_JUNGLE_SHARE
        ));
    }
    let blue_camps: Vec<CampKind> =
        spec.camps.iter().filter(|(_, p)| MapSpec::on_blue_half(*p)).map(|(k, _)| *k).collect();
    if blue_camps.len() < MIN_CAMPS || !blue_camps.contains(&CampKind::Warden) || !blue_camps.contains(&CampKind::Brute)
    {
        out.push(format!("Each side needs at least {MIN_CAMPS} camps, including an Azure Warden and an Ember Brute."));
    }
    for (k, p) in &spec.camps {
        if !MapSpec::on_blue_half(*p) {
            out.push(format!("The {} camp must be on blue's half (below the river line).", camp_key(*k)));
        }
    }
    // Great objectives: 2 or 4 in pairs through the center, or 1 on a 1-lane map.
    let n = spec.objectives.len();
    let paired = spec
        .objectives
        .iter()
        .all(|p| spec.objectives.iter().any(|q| q.distance(Vec2::new(spec.size, spec.size) - *p) < 50.0));
    match n {
        1 if spec.lanes.len() != 1 => out.push("A single great objective is only for 1-lane maps.".into()),
        1 | 2 | 4 if n == 1 || paired => {}
        _ => out.push("Great objectives come as 1 (1-lane maps), 2 or 4, each with its twin across the center.".into()),
    }
    let mut stands = |what: String, p: Vec2| {
        if !grid.open_at(p) {
            out.push(format!("{what} is in a wall."));
        }
    };
    for (k, p) in &spec.camps {
        stands(format!("The {} camp", camp_key(*k)), *p);
    }
    for (i, p) in spec.objectives.iter().enumerate() {
        stands(format!("Great objective {}", i + 1), *p);
    }
    for lane in 0..spec.lanes.len() {
        for tier in 1..=GATEHOUSE_TIER {
            if let Some(p) = spec.structure_spot(lane, tier) {
                stands(format!("Lane {}'s tier-{tier} structure", lane + 1), p);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> MapSpec {
        let mut s = MapSpec::new("Test", SIZES[0]);
        let c = |x: f32, y: f32| Vec2::new(x, y);
        // One mid lane, the river, a jungle loop with camps, and objectives.
        s.lanes.push(Line { width: 1000.0, points: vec![c(2400.0, 7600.0), c(5000.0, 5000.0)] });
        s.river.push(Line { width: 900.0, points: vec![c(1000.0, 1000.0), c(9000.0, 9000.0)] });
        s.jungle.push(Line { width: 450.0, points: vec![c(1500.0, 6000.0), c(2500.0, 4000.0), c(4000.0, 4100.0)] });
        s.camps.push((CampKind::Warden, c(2500.0, 4300.0)));
        s.camps.push((CampKind::Brute, c(5700.0, 7500.0)));
        s.camps.push((CampKind::Toad, c(1600.0, 5800.0)));
        s.jungle.push(Line { width: 450.0, points: vec![c(3500.0, 6800.0), c(5700.0, 7500.0), c(6600.0, 6600.0)] });
        s.objectives.push(c(3000.0, 3000.0));
        s.objectives.push(c(7000.0, 7000.0));
        s
    }

    #[test]
    fn specs_round_trip_as_text() {
        let s = tiny();
        let back = MapSpec::parse(&s.to_text()).unwrap();
        assert_eq!(back, s);
        assert!(MapSpec::parse("lane 100 1,2 3,4").is_err(), "no header");
        assert!(MapSpec::parse("mftr-map 1\ncamp dragon 1,2").is_err());
        // A season other than summer is written, read back and given to the built map.
        let mut s = tiny();
        assert!(!s.to_text().contains("season"));
        s.season = Season::Winter;
        let back = MapSpec::parse(&s.to_text()).unwrap();
        assert_eq!(back.season, Season::Winter);
        assert_eq!(build(&back, MapId::Custom).layout.season, Season::Winter);
        assert!(MapSpec::parse("mftr-map 1\nseason monsoon").is_err());
    }

    #[test]
    fn a_built_map_is_turned_connected_and_valid() {
        let s = tiny();
        assert_eq!(problems(&s), Vec::<String>::new());
        let m = build(&s, MapId::Custom);
        // Turned: open where its turned image is open.
        for p in [Vec2::new(2500.0, 4300.0), Vec2::new(5000.0, 5000.0), Vec2::new(3000.0, 6500.0)] {
            assert_eq!(m.walkable(p, 1.0), m.walkable(s.turn(p), 1.0), "{p:?}");
        }
        assert!(m.walkable(Vec2::new(2500.0, 4300.0), 60.0), "the camp's clearing");
        assert!(!m.walkable(Vec2::new(500.0, 5000.0), 1.0), "undrawn is wall");
        // Every structure stands in the open, and a champion paths base to base.
        for p in &m.layout.placements {
            assert!(m.walkable(p.pos, 1.0), "{p:?}");
        }
        let (a, b) = (m.layout.champion_spawn[0], m.layout.champion_spawn[1]);
        assert!(m.find_path(a, b).last().is_some_and(|p| p.distance(b) < 1.0));
        assert_eq!(m.layout.camps.len(), 6);
        assert_eq!(m.layout.lanes.len(), 1);
    }

    /// An ARAM map: one lane whose start is the base, no jungle, relics and rocks.
    fn tiny_aram() -> MapSpec {
        let mut s = MapSpec::new("Lane", ARAM_SIZES[0]);
        s.kind = MapKind::Aram;
        s.lanes.push(Line { width: 1400.0, points: vec![Vec2::new(900.0, 8100.0), Vec2::new(4500.0, 4500.0)] });
        s.relics.push(Vec2::new(3300.0, 5900.0));
        s.rocks.push((Vec2::new(3700.0, 5500.0), 110.0));
        s
    }

    /// 12 §1: an ARAM map builds its base from its lane's start, with ARAM rules: relics on
    /// both halves, rocks as walls, no healing fountain, no plating or wards, waves from out of
    /// the base to the enemy's Base.
    #[test]
    fn aram_maps_build_from_their_lane() {
        let s = tiny_aram();
        assert_eq!(problems(&s), Vec::<String>::new());
        let back = MapSpec::parse(&s.to_text()).unwrap();
        assert_eq!(back, s);
        let m = build(&s, MapId::Custom);
        let l = &m.layout;
        assert!(!l.fountain_heals && !l.plating && !l.wards && !l.backdoor);
        assert_eq!(l.pacing, Pacing::Aram);
        let relics: Vec<Vec2> = l.placements.iter().filter(|p| p.kind == UnitKind::Relic).map(|p| p.pos).collect();
        assert_eq!(relics, vec![s.relics[0], s.turn(s.relics[0])]);
        assert!(!m.walkable(s.rocks[0].0, 1.0) && !m.walkable(s.turn(s.rocks[0].0), 1.0), "rocks are walls");
        let base = l.placements.iter().find(|p| p.kind == UnitKind::Base && p.team == Team::Blue).unwrap();
        assert!(base.pos.distance(s.lane_point(ARAM_BASE)) < 1.0);
        let (fountain, r) = l.fountains[0].unwrap();
        assert!(fountain.distance(s.lane_point(ARAM_FOUNTAIN)) < 1.0 && r == ARAM_FOUNTAIN_RADIUS);
        assert!(l.wave_spawn[0][0].distance(s.lane_point(ARAM_WAVE_SPAWN)) < 1.0);
        let enemy_base = s.turn(base.pos);
        assert!(l.lanes[0][0].last().unwrap().distance(enemy_base) < 1.0, "waves walk to the enemy's Base");
        for p in &l.placements {
            assert!(m.walkable(p.pos, 1.0), "{p:?}");
        }
        let (a, b) = (l.champion_spawn[0], l.champion_spawn[1]);
        assert!(m.find_path(a, b).last().is_some_and(|p| p.distance(b) < 1.0));

        let mut bad = tiny_aram();
        bad.camps.push((CampKind::Warden, Vec2::new(3000.0, 6500.0)));
        bad.lanes.push(bad.lanes[0].clone());
        bad.size = SIZES[1];
        let p = problems(&bad);
        assert!(p.iter().any(|e| e.contains("exactly one lane")), "{p:?}");
        assert!(p.iter().any(|e| e.contains("no jungle camps")), "{p:?}");
        assert!(p.iter().any(|e| e.contains("size must be one of")), "{p:?}");
        let mut classic = tiny();
        classic.relics.push(Vec2::new(3000.0, 6500.0));
        assert!(problems(&classic).iter().any(|e| e.contains("Health relics are for ARAM")));
    }

    #[test]
    fn problems_are_reported() {
        let mut s = tiny();
        s.jungle.push(Line { width: 300.0, points: vec![Vec2::new(6000.0, 9500.0), Vec2::new(6500.0, 9500.0)] });
        s.objectives.push(Vec2::new(4000.0, 4000.0));
        s.camps.retain(|(k, _)| *k != CampKind::Brute);
        let p = problems(&s);
        assert!(p.iter().any(|e| e.contains("doesn't connect")), "{p:?}");
        // ...and it's told where: around the path drawn on its own, and its turned copy.
        let strips = Grid::build(&s).cut_off_strips();
        let holds = |q: Vec2| strips.iter().any(|(c, l)| q.x >= c.x && q.x < c.x + l && q.y >= c.y && q.y < c.y + CELL);
        assert!(holds(Vec2::new(6250.0, 9500.0)) && holds(s.turn(Vec2::new(6250.0, 9500.0))));
        assert!(!holds(s.lanes[0].points[0]));
        assert!(Grid::build(&tiny()).cut_off.is_empty());
        assert!(p.iter().any(|e| e.contains("Great objectives come as")), "{p:?}");
        assert!(p.iter().any(|e| e.contains("Ember Brute")), "{p:?}");
    }
}
