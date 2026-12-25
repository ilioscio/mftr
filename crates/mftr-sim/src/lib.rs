//! `mftr-sim`: the deterministic MFTR simulation core.
//!
//! Each tick is a pure function of `(state, commands)`. There is no I/O, no wall clock,
//! no threads and no platform-dependent math. Server and client run this exact code;
//! see `docs/design/03-netcode.md` §17 for the determinism policy.

pub mod ability;
pub mod anchor;
pub mod anvils;
pub mod augments;
pub mod balance;
pub mod bonds;
pub mod champion;
#[cfg(test)]
mod classic;
pub mod collision;
pub mod combat;
pub mod data;
pub mod flight;
pub mod gear;
pub mod hash;
pub mod horde;
pub mod items;
pub mod jungle;
pub mod kit;
pub mod lane;
pub mod limits;
pub mod map;
pub mod mapspec;
pub mod mask;
pub mod math;
pub mod ping;
pub mod projectile;
pub mod rng;
pub mod shapes;
pub mod shopping;
pub mod strike;
pub mod terrain;
pub mod time;
pub mod veil;
pub mod vision;
pub mod wards;
pub mod world;

pub use champion::ChampionId;
pub use math::{QPoint, Vec2};
pub use time::{SUBTICKS, SimDuration, SimTime, SubTick, TICK_DT, TICK_DT_F64, TICK_HZ, Tick};
pub use world::{
    Area, AttackWindup, Bolt, Brain, Cast, Channel, Command, CommandKind, DashMove, MinionKind, Missile, Order,
    PlayerId, SimEvent, Team, Unit, UnitId, UnitKind, UnitState, World,
};
