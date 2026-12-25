//! The world's painted materials and its baked shade for the client (15 §3.1, §7).

use godot::classes::Image;
use godot::classes::image::Format;
use godot::prelude::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};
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

/// The shades being baked, by job: the menu's backdrop and a demonstration (28) may build their
/// maps at once. Dropped ones are job 0, kept until they end.
static SHADING: Mutex<Vec<(i64, JoinHandle<Shade>)>> = Mutex::new(Vec::new());
static JOBS: AtomicI64 = AtomicI64::new(1);

/// Wait for a painting or a shade nobody took: the library is about to be unloaded (`model::stop_forges`).
pub(crate) fn stop_painting() {
    if let Some(painting) = PAINTING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = painting.join();
    }
    for (_, shading) in SHADING.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        let _ = shading.join();
    }
}

#[godot_api]
impl MftrPaint {
    /// Start painting the materials on threads of their own; `take()` gives them. A painting that
    /// a scene left behind is the same one, and goes on: dropping its handle would leave a thread
    /// that `stop_painting` can't wait for, running as the library is unloaded.
    #[func]
    fn start() {
        PAINTING
            .lock()
            .unwrap()
            .get_or_insert_with(|| std::thread::spawn(|| (materials::layers(), materials::macro_noise())));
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
    /// `shade_take(job)` gives it. `casters` holds seven floats each: x, z, radius, height,
    /// crown, density and taper (`shade::Caster`). `control` is the ground control map, whose alpha
    /// says where the cliffs are; `sun` is the way the light travels.
    #[func]
    fn shade_start(
        size_m: Vector2,
        casters: PackedFloat32Array,
        control: Gd<Image>,
        cliff_m: f32,
        sun: Vector3,
    ) -> i64 {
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
        let job = JOBS.fetch_add(1, Ordering::Relaxed);
        let bake = move || shade::bake((size_m.x, size_m.y), &list, cliff, cliff_m, [sun.x, sun.y, sun.z]);
        let mut shading = SHADING.lock().unwrap();
        shading.retain(|(j, s)| *j != 0 || !s.is_finished());
        shading.push((job, std::thread::spawn(bake)));
        job
    }

    /// Nobody wants this job's shade any more.
    #[func]
    fn shade_drop(job: i64) {
        let mut shading = SHADING.lock().unwrap();
        for (j, _) in shading.iter_mut().filter(|(j, _)| *j == job) {
            *j = 0;
        }
        shading.retain(|(j, s)| *j != 0 || !s.is_finished());
    }

    /// Whether `shade_take(job)` would give a shade without waiting.
    #[func]
    fn shade_done(job: i64) -> bool {
        SHADING.lock().unwrap().iter().any(|(j, s)| *j == job && s.is_finished())
    }

    /// This job's shade, waiting for it if need be, as an RG8 image reaching
    /// `shade_margin()` past each edge; null if there is no such job.
    #[func]
    fn shade_take(job: i64) -> Option<Gd<Image>> {
        let handle = {
            let mut shading = SHADING.lock().unwrap();
            let i = shading.iter().position(|(j, _)| *j == job && job != 0)?;
            shading.swap_remove(i).1
        };
        let s = handle.join().expect("baking the shade");
        let bytes = PackedByteArray::from(s.rg);
        Image::create_from_data(s.width as i32, s.height as i32, false, Format::RG8, &bytes)
    }

    #[func]
    fn shade_margin() -> f32 {
        shade::MARGIN_M
    }
}
