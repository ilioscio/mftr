//! The world's painted materials and its baked shade for the client (15 §3.1, §7).

use godot::classes::Image;
use godot::classes::image::Format;
use godot::prelude::*;
use std::sync::Mutex;
use std::thread::JoinHandle;

use mftr_client::shade::{self, Caster, Shade};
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

/// The shade being baked, if any.
static SHADING: Mutex<Option<JoinHandle<Shade>>> = Mutex::new(None);

/// Wait for a painting or a shade nobody took: the library is about to be unloaded (`model::stop_forges`).
pub(crate) fn stop_painting() {
    if let Some(painting) = PAINTING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = painting.join();
    }
    if let Some(shading) = SHADING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = shading.join();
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

    /// Bake the shade of what stands still on a map `size_m` across, on a thread of its own;
    /// `shade_take()` gives it. A bake still under way is let go. `casters` holds seven floats each: x, z, radius, height,
    /// crown, density and taper (`shade::Caster`). `control` is the ground control map, whose alpha
    /// says where the cliffs are; `sun` is the way the light travels.
    #[func]
    fn shade_start(
        size_m: Vector2,
        casters: PackedFloat32Array,
        control: Gd<Image>,
        cliff_m: f32,
        sun: Vector3,
    ) {
        let list: Vec<Caster> = casters
            .as_slice()
            .as_chunks::<7>()
            .0
            .iter()
            .map(|&[x, z, radius, height, crown, dense, taper]| Caster { x, z, radius, height, crown, dense, taper })
            .collect();
        let (w, h) = (control.get_width().max(1) as usize, control.get_height().max(1) as usize);
        let cliffs: Vec<bool> =
            control.get_data().as_slice().as_chunks::<4>().0.iter().map(|&[_, _, _, a]| a < 128).collect();
        let texel = ground::TEXEL_U / 100.0;
        let cliff = move |x: f32, z: f32| {
            if x < 0.0 || z < 0.0 {
                return false;
            }
            let (cx, cz) = ((x / texel) as usize, (z / texel) as usize);
            cx < w && cz < h && cliffs.get(cz * w + cx).is_some_and(|&c| c)
        };
        *SHADING.lock().unwrap() = Some(std::thread::spawn(move || {
            shade::bake((size_m.x, size_m.y), &list, cliff, cliff_m, [sun.x, sun.y, sun.z])
        }));
    }

    /// Whether `shade_take()` would give a shade without waiting.
    #[func]
    fn shade_done() -> bool {
        SHADING.lock().unwrap().as_ref().is_some_and(|s| s.is_finished())
    }

    /// The shade last started, waiting for it if need be, as an RG8 image reaching
    /// `shade_margin()` past each edge; null if none was.
    #[func]
    fn shade_take() -> Option<Gd<Image>> {
        let s = SHADING.lock().unwrap().take()?.join().expect("baking the shade");
        let bytes = PackedByteArray::from(s.rg);
        Image::create_from_data(s.width as i32, s.height as i32, false, Format::RG8, &bytes)
    }

    #[func]
    fn shade_margin() -> f32 {
        shade::MARGIN_M
    }
}
