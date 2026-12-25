//! Aim previews (25 §8) against what the cast then does, with the shipped kits.

use mftr_sim::ability::Effect;
use mftr_sim::map::{Map, MapId};
use mftr_sim::terrain::FixtureKind;
use mftr_sim::world::{AimPiece, AimRole, AimShape, World};
use mftr_sim::{ChampionId, Command, CommandKind, PlayerId, QPoint, SimEvent, SubTick, Team, UnitId, Vec2};

const ME: PlayerId = PlayerId(1);

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// `me` at (2000, 2000), a wall from x 2380 to 2460 and y 1400 to 2600, an enemy at `foe`.
fn arena(me: ChampionId, foe: Vec2) -> (World, UnitId, UnitId) {
    let mut w = World::new(3);
    let wall = vec![v(2380.0, 1400.0), v(2460.0, 1400.0), v(2460.0, 2600.0), v(2380.0, 2600.0)];
    w.set_map(std::sync::Arc::new(Map::new(MapId::Custom, vec![wall], Vec::new(), Some(v(4500.0, 4500.0)))));
    let a = w.spawn_champion(ME, Team::Blue, me, v(2000.0, 2000.0));
    let b = w.spawn_champion(PlayerId(2), Team::Red, ChampionId::Rook, foe);
    w.step(&[]);
    w.take_events();
    (w, a, b)
}

fn cast(w: &mut World, slot: u8, at: Vec2, seconds: f32) -> Vec<SimEvent> {
    let tick = w.tick().next();
    let kind = CommandKind::Cast { slot, target: QPoint::from_vec2(at) };
    w.step(&[Command { player: ME, seq: 1, tick, sub: SubTick::START, kind }]);
    let mut events = w.take_events();
    for _ in 0..(seconds * 30.0) as u32 {
        w.step(&[]);
        events.extend(w.take_events());
    }
    events
}

fn of(p: &[AimPiece], role: AimRole) -> Vec<&AimShape> {
    p.iter().filter(|p| p.role == role).map(|p| &p.shape).collect()
}

fn landing(p: &[AimPiece]) -> Vec2 {
    match of(p, AimRole::Land)[..] {
        [AimShape::Circle { center, .. }] => *center,
        ref o => panic!("one landing: {o:?}"),
    }
}

/// Wherever a dash, a blink, a kick, a skim or a recoil is aimed, the caster ends where it said.
#[test]
fn the_caster_lands_where_the_preview_says() {
    for (c, slot) in [
        (ChampionId::Vesper, 2),
        (ChampionId::Quill, 2),
        (ChampionId::Quill, 3),
        (ChampionId::Wren, 2),
        (ChampionId::Ember, 2),
        (ChampionId::Quill, 4),
        (ChampionId::Bastion, 0),
        (ChampionId::Cairn, 3),
    ] {
        let mut seen = 0;
        for to in [v(700.0, 0.0), v(700.0, 300.0), v(-500.0, 80.0), v(100.0, -650.0), v(330.0, 500.0)] {
            let at = v(2000.0, 2000.0) + to;
            let (mut w, me, _) = arena(c, v(400.0, 400.0));
            let p = w.aim(me, slot, at, None).expect("ready");
            cast(&mut w, slot, at, 4.0);
            let end = w.unit(me).unwrap().state.pos;
            if of(&p, AimRole::Land).is_empty() {
                assert!(end.distance(v(2000.0, 2000.0)) < 2.0, "{} {slot} {to:?} moved to {end:?}", c.def().name);
                continue;
            }
            seen += 1;
            let said = landing(&p);
            assert!(said.distance(end) < 6.0, "{} {slot} {to:?}: said {said:?}, landed {end:?}", c.def().name);
        }
        println!("{} {slot}: {seen} landings", c.def().name);
        assert!(seen > 0, "{} {slot} never moves", c.def().name);
    }
}

/// A shot's way, banks and all, is the way its missiles fly.
#[test]
fn a_shot_flies_the_way_it_was_drawn() {
    for (c, slot) in [
        (ChampionId::Wren, 0),
        (ChampionId::Quill, 0),
        (ChampionId::Quill, 1),
        (ChampionId::Vesper, 0),
        (ChampionId::Cairn, 0),
        (ChampionId::Ember, 0),
        (ChampionId::Shade, 0),
    ] {
        if !matches!(c.ability(slot).unwrap().effect, Effect::Line(_)) {
            continue;
        }
        for to in [v(700.0, 0.0), v(600.0, 350.0), v(-500.0, 80.0), v(300.0, -650.0)] {
            let at = v(2000.0, 2000.0) + to;
            let (mut w, me, _) = arena(c, v(400.0, 4000.0));
            let p = w.aim(me, slot, at, None).unwrap();
            let drawn: Vec<Vec2> = p
                .iter()
                .filter(|p| matches!(p.role, AimRole::Hit | AimRole::Then))
                .filter_map(
                    |p| if let AimShape::Path { points, .. } = &p.shape { points.last().copied() } else { None },
                )
                .collect();
            let events = cast(&mut w, slot, at, 4.0);
            let shots: Vec<_> = events
                .iter()
                .filter_map(|e| if let SimEvent::MissileSpawned(m) = e { Some(*m) } else { None })
                .collect();
            assert!(!shots.is_empty());
            assert_eq!(drawn.len(), shots.len(), "{} {slot} {to:?}", c.def().name);
            for m in shots {
                let gone = events.iter().find_map(|e| match e {
                    SimEvent::MissileExpired { id, at } if *id == m.id => Some(*at),
                    _ => None,
                });
                let end = m.position_at(gone.expect("it ends"));
                let near = drawn.iter().map(|d| d.distance(end)).fold(f32::MAX, f32::min);
                assert!(near < 6.0, "{} {slot} {to:?}: ends at {end:?}, drawn {drawn:?}", c.def().name);
            }
        }
    }
}

/// Areas, strikes and beams: whoever the preview covers is hit, and nobody else.
#[test]
fn who_stands_in_it_is_hit() {
    let inside = |s: &AimShape, p: Vec2, r: f32| match s {
        AimShape::Circle { center, radius } => center.distance(p) <= radius + r,
        AimShape::Discs { centers, radius } => centers.iter().any(|c| c.distance(p) <= radius + r),
        AimShape::Path { points, radius } => points.windows(2).any(|w| seg(w[0], w[1], p) <= radius + r),
        AimShape::Area { corners } => {
            let n = corners.len();
            let turn = |i: usize| {
                let (a, b) = (corners[i], corners[(i + 1) % n]);
                (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
            };
            (0..n).all(|i| turn(i) >= 0.0)
                || (0..n).all(|i| turn(i) <= 0.0)
                || (0..n).any(|i| seg(corners[i], corners[(i + 1) % n], p) <= r)
        }
    };
    for (c, slot) in [
        (ChampionId::Bastion, 2),
        (ChampionId::Bastion, 3),
        (ChampionId::Quill, 2),
        (ChampionId::Quill, 3),
        (ChampionId::Marrow, 0),
        (ChampionId::Rook, 0),
        (ChampionId::Ember, 1),
    ] {
        let (mut hit, mut spared) = (0, 0);
        for foe in
            [v(-150.0, 0.0), v(-240.0, 60.0), v(-200.0, 210.0), v(-420.0, 30.0), v(-120.0, -190.0), v(-600.0, 0.0)]
        {
            let me_at = v(2000.0, 2000.0);
            let (mut w, me, them) = arena(c, me_at + foe);
            let at = me_at + v(-400.0, 0.0);
            let p = w.aim(me, slot, at, None).unwrap();
            let (q, r) = (w.unit(them).unwrap().state.pos, w.unit(them).unwrap().gameplay_radius);
            let shapes = of(&p, AimRole::Hit);
            if shapes.is_empty() {
                continue;
            }
            // Too close to the edge to tell: the drawn arc has corners.
            let sure = |r: f32| shapes.iter().any(|s| inside(s, q, r));
            if sure(r + 4.0) != sure(r - 4.0) {
                continue;
            }
            let told = sure(r);
            let events = cast(&mut w, slot, at, 1.6);
            let was = events.iter().any(|e| matches!(e, SimEvent::Damage { target, .. } if *target == them));
            assert_eq!(told, was, "{} {slot}, enemy at {foe:?}: {shapes:?}", c.def().name);
            if was { hit += 1 } else { spared += 1 }
        }
        println!("{} {slot}: hit {hit}, spared {spared}", c.def().name);
    }
}

fn seg(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    let d = b - a;
    let t = if d.length_sq() > 0.0 { ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + d * t)
}

/// A star's halves are drawn from the first enemy in its way; walls and tunnels where they stand.
#[test]
fn halves_walls_and_tunnels() {
    let (w, me, _) = arena(ChampionId::Quill, v(1400.0, 2000.0));
    let p = w.aim(me, 0, v(1000.0, 2000.0), None).unwrap();
    assert_eq!(of(&p, AimRole::Then).len(), 2, "{p:?}");
    for slot in 0..4 {
        let (mut w, me, _) = arena(ChampionId::Cairn, v(400.0, 400.0));
        let at = v(2300.0, 1900.0);
        let p = w.aim(me, slot, at, None).unwrap();
        let events = cast(&mut w, slot, at, 1.5);
        for e in &events {
            if let SimEvent::FixturePlaced(f) = e {
                let (a, b) = (f.a, f.b);
                let ok = of(&p, AimRole::Place).iter().any(|s| match (s, f.kind) {
                    (AimShape::Area { corners }, FixtureKind::Wall { .. }) => {
                        let ends = [(corners[0] + corners[3]) * 0.5, (corners[1] + corners[2]) * 0.5];
                        seg(ends[0], ends[1], a) < 2.0 && seg(ends[0], ends[1], b) < 2.0
                    }
                    (AimShape::Circle { center, .. }, _) => center.distance(a) < 2.0,
                    _ => false,
                });
                assert!(ok, "{slot}: {f:?} isn't in {p:?}");
            }
        }
    }
}

/// Looking changes nothing, and what's on cooldown shows nothing.
#[test]
fn a_look_leaves_no_trace() {
    for c in ChampionId::ALL {
        let (mut w, me, _) = arena(c, v(1700.0, 2000.0));
        let before = w.state_hash();
        for slot in 0..6 {
            for at in [v(1700.0, 2000.0), v(2400.0, 2100.0), v(2000.0, 2000.0)] {
                let _ = w.aim(me, slot, at, None);
            }
        }
        assert_eq!(w.state_hash(), before, "{}", c.def().name);
        cast(&mut w, 4, v(1800.0, 2000.0), 0.2);
        assert_eq!(w.aim(me, 4, v(1700.0, 2000.0), None), None, "{}: cooling down", c.def().name);
    }
}

/// A double thrown ahead: the preview marks where it will stand, also when a wall is in the way.
#[test]
fn a_thrown_double_stands_where_the_preview_says() {
    let mut def = *ChampionId::Shade.def();
    def.name = "Straw Aimer";
    let Effect::Effigy(e) = &mut def.abilities[1].effect else { panic!("Shade's W is his double") };
    e.range = 600.0;
    let c = ChampionId::register(def).unwrap();
    for to in [v(-900.0, 0.0), v(100.0, 200.0), v(420.0, 0.0), v(700.0, 0.0)] {
        let at = v(2000.0, 2000.0) + to;
        let (mut w, me, _) = arena(c, v(400.0, 400.0));
        let p = w.aim(me, 1, at, None).expect("ready");
        let [AimShape::Circle { center, .. }] = of(&p, AimRole::Place)[..] else { panic!("one place: {p:?}") };
        cast(&mut w, 1, at, 0.0);
        let double = w.units().iter().find(|u| u.summon.is_some()).expect("a double");
        assert!(center.distance(double.state.pos) < 2.0, "{to:?}: {center:?} {:?}", double.state.pos);
        assert!(double.state.pos.distance(v(2000.0, 2000.0)) < 605.0);
    }
}
