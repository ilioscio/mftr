//! The sound synthesizer (doc 26, D89): every first-party sound is a recipe of physical events
//! (a struck stone, a blade through air, a blast, a voice), rendered here once at build time and
//! shipped as Ogg Vorbis. Nothing here runs in the game.
//!
//! - [`dsp`]: random numbers, filters, envelopes, saturation, dynamics, loudness.
//! - [`modal`]: struck, broken and scraped solids: stone, wood, metal, bone, glass, bells, drums.
//! - [`air`]: noise with a shape: whooshes, blasts, fire, sparks.
//! - [`tone`]: pitched sources: strings, breathy tones, hums, brass, choirs, throats.
//! - [`space`]: early reflections and a feedback delay network.
//! - [`recipe`]: `sounds.ron` and how a sound is put together.
//! - [`measure`]: what a sound is like, in numbers: this team can't listen, so it measures.

pub mod air;
pub mod dsp;
pub mod measure;
pub mod modal;
pub mod recipe;
pub mod space;
pub mod tone;

/// Everything renders at 44.1 kHz, Godot's own mix rate: no resampling on the way out.
pub const RATE: u32 = 44_100;
pub(crate) const SR: f32 = RATE as f32;
