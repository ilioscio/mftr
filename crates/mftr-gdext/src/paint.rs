//! The world's painted materials and its baked shade for the client (15 §3.1, §7).

use godot::classes::Image;
use godot::classes::image::Format;
use godot::prelude::*;
use std::sync::Mutex;
use std::thread::JoinHandle;

use mftr_client::shade::{self, Caster};
use mftr_client::{ground, materials};

/// The world's painted materials (15 §3.1) and the still world's shade (15 §7), as Godot images.
#[derive(GodotClass)]
#[class(base = RefCounted, no_init)]
pub struct MftrPaint {
    base: Base<RefCounted>,
}

fn mipmapped(size: usize, bytes: Vec<u8>) -> Gd<Image> {
    let bytes = PackedByteArray::from(bytes);
    let mut image =
        Image::create_from_data(size as i32, size as i32, false, Format::RGBA8, &bytes).expect("a square RGBA image");
    image.generate_mipmaps();
    image
}

/// The painting under way: the layers, then the macro noise.
type Painting = JoinHandle<(Vec<Vec<u8>>, Vec<u8>)>;
static PAINTING: Mutex<Option<Painting>> = Mutex::new(None);

/// The shade being baked by `shade_start`.
static SHADING: Mutex<Option<JoinHandle<shade::Shade>>> = Mutex::new(None);

fn shade_image(s: shade::Shade) -> Gd<Image> {
    Image::create_from_data(s.width as i32, s.height as i32, false, Format::RG8, &PackedByteArray::from(s.rg))
        .expect("the shade image")
}

/// Wait for a painting or a shade nobody took: the library is about to be unloaded
/// (`model::stop_forges`).
pub(crate) fn stop_painting() {
    if let Some(shading) = SHADING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = shading.join();
    }
    if let Some(painting) = PAINTING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = painting.join();
    }
}

/// The work of `MftrPaint::shade`, free of the engine.
fn baking(
    size_m: Vector2,
    casters: &PackedFloat32Array,
    control: &Gd<Image>,
    cliff_m: f32,
    sun: Vector3,
) -> impl FnOnce() -> shade::Shade + Send + 'static {
    let list: Vec<Caster> = casters
        .as_slice()
        .as_chunks::<7>()
        .0
        .iter()
        .map(|&[x, z, radius, height, crown, dense, taper]| Caster { x, z, radius, height, crown, dense, taper })
        .collect();
    let (w, h) = (control.get_width().max(1) as usize, control.get_height().max(1) as usize);
    let rgba = control.get_data().to_vec();
    move || {
        let texel = ground::TEXEL_U / 100.0;
        let cliff = |x: f32, z: f32| {
            if x < 0.0 || z < 0.0 {
                return false;
            }
            let (cx, cz) = ((x / texel) as usize, (z / texel) as usize);
            cx < w && cz < h && rgba.get((cz * w + cx) * 4 + 3).is_some_and(|&a| a < 128)
        };
        shade::bake((size_m.x, size_m.y), &list, cliff, cliff_m, [sun.x, sun.y, sun.z])
    }
}

#[godot_api]
impl MftrPaint {
    /// Start painting the materials on threads of their own; `take()` gives them.
    #[func]
    fn start() {
        *PAINTING.lock().unwrap() = Some(std::thread::spawn(|| (materials::layers(), materials::macro_noise())));
    }

    /// Whether `take()` would give the paintings without waiting.
    #[func]
    fn done() -> bool {
        PAINTING.lock().unwrap().as_ref().is_some_and(|p| p.is_finished())
    }

    /// The paintings, waiting for them if need be: the materials' layers in `materials`' order
    /// (for a `Texture2DArray`), then four fBms in one tiling image; all mipmapped. Empty if
    /// `start()` wasn't called since the last `take()`.
    #[func]
    fn take() -> Array<Gd<Image>> {
        let Some(painting) = PAINTING.lock().unwrap().take() else {
            return Array::new();
        };
        let (layers, noise) = painting.join().expect("painting the materials");
        let mut images: Array<Gd<Image>> = layers.into_iter().map(|l| mipmapped(materials::SIZE, l)).collect();
        images.push(&mipmapped(materials::MACRO_SIZE, noise));
        images
    }

    /// The shade of what stands still on a map `size_m` across, as an RG8 image reaching
    /// `shade_margin()` past each edge. `casters` holds seven floats each: x, z, radius, height,
    /// crown, density and taper (`shade::Caster`). `control` is the ground control map, whose alpha
    /// says where the cliffs are; `sun` is the way the light travels.
    #[func]
    fn shade(
        size_m: Vector2,
        casters: PackedFloat32Array,
        control: Gd<Image>,
        cliff_m: f32,
        sun: Vector3,
    ) -> Gd<Image> {
        shade_image(baking(size_m, &casters, &control, cliff_m, sun)())
    }

    /// The same on a thread of its own; `shade_take()` gives it.
    #[func]
    fn shade_start(size_m: Vector2, casters: PackedFloat32Array, control: Gd<Image>, cliff_m: f32, sun: Vector3) {
        let bake = baking(size_m, &casters, &control, cliff_m, sun);
        *SHADING.lock().unwrap() = Some(std::thread::spawn(bake));
    }

    /// The shade `shade_start` began, or null until it's done.
    #[func]
    fn shade_take() -> Option<Gd<Image>> {
        let mut shading = SHADING.lock().unwrap();
        if !shading.as_ref()?.is_finished() {
            return None;
        }
        shading.take().map(|s| shade_image(s.join().expect("baking the shade")))
    }

    #[func]
    fn shade_margin() -> f32 {
        shade::MARGIN_M
    }
}
