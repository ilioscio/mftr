//! Tests only: the kits the official ten had before doc 25, frozen. The engine's tests and golden
//! hashes run on them, so rebalancing or redesigning a champion doesn't touch what they prove.

use crate::champion::ChampionId;
use crate::data::read_champion;

macro_rules! kits {
    ($($id:ident),*) => {
        $(pub fn $id() -> ChampionId {
            let def = read_champion(include_str!(concat!("classic/", stringify!($id), ".ron"))).unwrap();
            ChampionId::register(def).unwrap()
        })*
        /// All ten, in `ChampionId::ALL`'s order.
        pub fn all() -> [ChampionId; 10] {
            [$($id()),*]
        }
    };
}
kits!(ember, vesper, bastion, rook, lumen, shade, quill, cairn, marrow, wren);
