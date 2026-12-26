//! Map files for the map editor (12): `MftrMaps` reads, checks and builds `*.mftrmap` text with
//! the simulation's own code, so the editor shows exactly the map the game will build.

use godot::prelude::*;
use mftr_sim::Vec2;
use mftr_sim::map::{Map, MapId};
use mftr_sim::mapspec::{self, Line, MapKind, MapSpec};

#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrMaps {
    base: Base<RefCounted>,
}

fn v(p: Vec2) -> Vector2 {
    Vector2::new(p.x, p.y)
}

fn points(pts: &[Vec2]) -> PackedVector2Array {
    pts.iter().map(|p| v(*p)).collect()
}

fn polygons(polys: &[Vec<Vec2>]) -> VarArray {
    let mut out = VarArray::new();
    for p in polys {
        out.push(&points(p).to_variant());
    }
    out
}

/// The cliffs' height (m), as the client draws them.
pub const CLIFF_M: f32 = 1.4;

/// The ground control map (15 §3) as an RGBA8 image, one texel per `ground::TEXEL_U` units.
pub fn ground_image(map: &Map) -> Gd<godot::classes::Image> {
    use godot::classes::image::Format;
    let g = mftr_client::ground::control_map(map);
    let bytes: PackedByteArray = g.rgba.into_iter().collect();
    godot::classes::Image::create_from_data(g.width as i32, g.height as i32, false, Format::RGBA8, &bytes)
        .expect("ground image")
}

/// The cliffs (15 §4): `groups`, triangles per group of wall pieces (PackedVector3Array, meters,
/// three vertices a triangle), and `outcrops`, the indices of the walls that are boulders in the
/// field instead (drawn with rock props); `bays`, the ground past the map's edge.
pub fn cliffs(map: &Map, height_m: f32) -> VarDictionary {
    let mut d = cliffs_dict(mftr_client::cliffs::build(map, height_m));
    d.set("bays", &polygons(&mftr_client::cliffs::bays(map)));
    d
}

/// The pieces the cliffs are built from (the walls, then the frame past the map's edges), for
/// the client to cut (the shops' alcoves, 19 §4) and build with `cliffs_from`.
pub fn cliff_pieces(map: &Map) -> VarArray {
    polygons(&mftr_client::cliffs::pieces(map))
}

/// The cliffs of `pieces` (PackedVector2Arrays, units), the first `walls_n` the map's walls.
pub fn cliffs_from(pieces: &VarArray, walls_n: usize, height_m: f32) -> VarDictionary {
    let polys: Vec<Vec<Vec2>> = pieces
        .iter_shared()
        .filter_map(|p| p.try_to::<PackedVector2Array>().ok())
        .map(|p| p.as_slice().iter().map(|q| Vec2::new(q.x, q.y)).collect())
        .collect();
    cliffs_dict(mftr_client::cliffs::build_pieces(&polys, walls_n, height_m))
}

fn cliffs_dict(c: mftr_client::cliffs::Cliffs) -> VarDictionary {
    let mut groups = VarArray::new();
    for g in &c.groups {
        let tris: PackedVector3Array = g.iter().map(|v| Vector3::new(v[0], v[1], v[2])).collect();
        groups.push(&tris.to_variant());
    }
    let outcrops: PackedInt32Array = c.outcrops.iter().map(|&i| i as i32).collect();
    let mut d = VarDictionary::new();
    d.set("groups", &groups);
    d.set("outcrops", &outcrops);
    d
}

fn lines(ls: &[Line]) -> VarArray {
    let mut out = VarArray::new();
    for l in ls {
        let mut d = VarDictionary::new();
        d.set("width", l.width);
        d.set("points", &points(&l.points));
        out.push(&d.to_variant());
    }
    out
}

#[godot_api]
impl MftrMaps {
    /// The built-in Crossroads' text (a starting point to edit).
    #[func]
    fn crossroads() -> GString {
        mftr_sim::map::CROSSROADS_SPEC.into()
    }

    /// The pieces the cliffs of map `text` are built from (its walls, then the frame past its
    /// edges), for cutting the shops' alcoves (19 §4); empty when the text doesn't read.
    #[func]
    fn cliff_pieces(text: GString) -> VarArray {
        let Ok(spec) = MapSpec::parse(&text.to_string()) else { return VarArray::new() };
        cliff_pieces(&mapspec::build(&spec, MapId::Custom))
    }

    /// The cliffs of map `text` built from `pieces` (`cliff_pieces`, cut): `{ groups, outcrops }`.
    #[func]
    fn cliffs_from_pieces(text: GString, pieces: VarArray) -> VarDictionary {
        let Ok(spec) = MapSpec::parse(&text.to_string()) else { return VarDictionary::new() };
        let walls_n = mapspec::build(&spec, MapId::Custom).walls.len();
        cliffs_from(&pieces, walls_n, CLIFF_M)
    }

    /// Where the simulation has the shops of the game's own map of `kind` ("classic", "aram"):
    /// blue's, then red's. The client must draw them there (`shop_spots_test.gd`).
    #[func]
    fn shops(kind: GString) -> PackedVector2Array {
        use mftr_sim::map::MapId;
        let map = if kind == "classic" { MapId::Crossroads } else { MapId::Bridge }.shared();
        map.layout.shops.iter().flatten().map(|p| v(*p)).collect()
    }

    /// The built-in Bridge's text (ARAM).
    #[func]
    fn bridge() -> GString {
        mftr_sim::map::BRIDGE_SPEC.into()
    }

    /// The map sizes a kind ("classic" or "aram") can have (small, medium, large).
    #[func]
    fn sizes(kind: GString) -> PackedFloat32Array {
        MapKind::from_key(&kind.to_string()).unwrap_or_default().sizes().iter().copied().collect()
    }

    /// Read map text: `{ ok, error }` and, when it reads, the spec as data: `name`, `kind`
    /// ("classic" or "aram"), `size`, `lane`/`river`/`jungle`/`grass` (each
    /// `[{ width, points }]`), `clearings` and `rocks` (`[{ pos, radius }]`), `camps`
    /// (`[{ kind, pos }]`), `objectives` and `relics` (points) and `structures`
    /// (`[{ lane, tier, distance }]`).
    #[func]
    fn parse(text: GString) -> VarDictionary {
        let mut d = VarDictionary::new();
        let spec = match MapSpec::parse(&text.to_string()) {
            Ok(s) => s,
            Err(e) => {
                d.set("ok", false);
                d.set("error", e.as_str());
                return d;
            }
        };
        d.set("ok", true);
        d.set("name", spec.name.as_str());
        d.set("kind", spec.kind.key());
        d.set("size", spec.size);
        d.set("season", spec.season.key());
        d.set("lane", &lines(&spec.lanes));
        d.set("river", &lines(&spec.river));
        d.set("jungle", &lines(&spec.jungle));
        d.set("grass", &lines(&spec.grass));
        let mut clearings = VarArray::new();
        for (c, r) in &spec.clearings {
            let mut e = VarDictionary::new();
            e.set("pos", v(*c));
            e.set("radius", *r);
            clearings.push(&e.to_variant());
        }
        d.set("clearings", &clearings);
        let mut rocks = VarArray::new();
        for (c, r) in &spec.rocks {
            let mut e = VarDictionary::new();
            e.set("pos", v(*c));
            e.set("radius", *r);
            rocks.push(&e.to_variant());
        }
        d.set("rocks", &rocks);
        let relics: PackedVector2Array = spec.relics.iter().map(|p| v(*p)).collect();
        d.set("relics", &relics);
        let mut camps = VarArray::new();
        for (k, p) in &spec.camps {
            let mut e = VarDictionary::new();
            e.set("kind", mapspec::camp_key(*k));
            e.set("pos", v(*p));
            camps.push(&e.to_variant());
        }
        d.set("camps", &camps);
        let objectives: PackedVector2Array = spec.objectives.iter().map(|p| v(*p)).collect();
        d.set("objectives", &objectives);
        let mut structures = VarArray::new();
        for (lane, tier, dist) in &spec.structures {
            let mut e = VarDictionary::new();
            e.set("lane", *lane as i64);
            e.set("tier", *tier as i64);
            e.set("distance", *dist);
            structures.push(&e.to_variant());
        }
        d.set("structures", &structures);
        d
    }

    /// Everything wrong with map text, in words (a read error is one); empty when it can be
    /// exported and played.
    #[func]
    fn problems(text: GString) -> PackedStringArray {
        match MapSpec::parse(&text.to_string()) {
            Ok(spec) => mapspec::problems(&spec).iter().map(|s| GString::from(s.as_str())).collect(),
            Err(e) => [GString::from(e.as_str())].into_iter().collect(),
        }
    }

    /// The map the game builds from map text, for drawing: `kind`, `walls` and `brush`
    /// (polygons), `size`, `lanes` (blue's full paths, top first), `structures` (`[{ kind,
    /// team, tier, lane, spec_lane, pos }]`), `relics` (points, both halves), `camps`
    /// (`[{ kind, pos }]`, both halves), `fountains` (centers) and `fountain_radius`, `river`
    /// (the river's course), the base (`base_side`, a Classic base's corner square; or
    /// `base_court`, an ARAM base's `[center, radius]`), `ground` (the ground control map, an
    /// Image, 15 §3) and `ok` (false when the text doesn't read).
    #[func]
    fn build(text: GString) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Ok(spec) = MapSpec::parse(&text.to_string()) else {
            d.set("ok", false);
            return d;
        };
        let map: Map = mapspec::build(&spec, MapId::Custom);
        d.set("ok", true);
        d.set("kind", spec.kind.key());
        d.set("size", spec.size);
        d.set("season", spec.season.key());
        d.set("walls", &polygons(&map.walls));
        d.set("brush", &polygons(&map.brush));
        d.set("ground", &ground_image(&map));
        d.set("cliffs", &cliffs(&map, CLIFF_M));
        let l = &map.layout;
        let mut lanes = VarArray::new();
        for lane in 0..spec.lanes.len() {
            lanes.push(&points(&spec.lane_path(lane)).to_variant());
        }
        d.set("lanes", &lanes);
        // Drawn ground that isn't joined to the rest: strips as (x, y, length, height).
        let mut cut_off = PackedVector4Array::new();
        if !spec.lanes.is_empty() {
            for (c, l) in mapspec::Grid::build(&spec).cut_off_strips() {
                cut_off.push(Vector4::new(c.x, c.y, l, mapspec::CELL));
            }
        }
        d.set("cut_off", &cut_off);
        let order = spec.lane_order();
        let mut structures = VarArray::new();
        let mut relics = PackedVector2Array::new();
        for p in &l.placements {
            if p.kind == mftr_sim::UnitKind::Relic {
                relics.push(v(p.pos));
                continue;
            }
            let mut e = VarDictionary::new();
            e.set(
                "kind",
                match p.kind {
                    mftr_sim::UnitKind::Gatehouse => "gatehouse",
                    mftr_sim::UnitKind::Base => "base",
                    _ => "turret",
                },
            );
            e.set("team", if p.team == mftr_sim::Team::Blue { "blue" } else { "red" });
            e.set("tier", p.tier as i64);
            e.set("lane", p.lane as i64);
            // The lane's index in the spec (as drawn), for moving blue's structures.
            e.set("spec_lane", order.get(p.lane as usize).copied().unwrap_or(0) as i64);
            e.set("pos", v(p.pos));
            structures.push(&e.to_variant());
        }
        d.set("structures", &structures);
        d.set("relics", &relics);
        let mut camps = VarArray::new();
        for c in &l.camps {
            let mut e = VarDictionary::new();
            e.set("kind", mapspec::camp_key(c.kind));
            e.set("pos", v(c.pos));
            camps.push(&e.to_variant());
        }
        d.set("camps", &camps);
        let fountains: PackedVector2Array = l.fountains.iter().flatten().map(|(c, _)| v(*c)).collect();
        d.set("fountains", &fountains);
        d.set("fountain_radius", l.fountains[0].map_or(750.0, |(_, r)| r));
        d.set("river", &points(&l.river));
        match spec.kind {
            MapKind::Classic => d.set("base_side", spec.base_side()),
            MapKind::Aram => {
                let court = mapspec::ARAM_COURT;
                let mut c = VarArray::new();
                c.push(&v(spec.lane_point(court.0)).to_variant());
                c.push(&court.1.to_variant());
                d.set("base_court", &c);
            }
        }
        d
    }
}
