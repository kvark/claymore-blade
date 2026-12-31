//! Claymore — one crate. Hex hunt, Blade graphics, native and web.

#![allow(irrefutable_let_patterns)]

pub mod app;
pub mod audio;
pub mod catalog;
pub mod clip;
pub mod combat;
pub mod dialog;
pub mod font;
pub mod gltf;
pub mod fx;
pub mod game;
pub mod gpu;
pub mod hex;
pub mod terrain;
pub mod hud;
pub mod io;
pub mod inkart;
pub mod iso;
pub mod mapart;
pub mod prism;
pub mod portrait_art;
pub mod rng;
pub mod skel;
pub mod warrior;
pub mod yoma;
pub mod boss;
pub mod world;

pub use app::run;
pub use hex::Axial;

#[cfg(target_arch = "wasm32")]
mod web_start {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn start() {
        crate::run();
    }
}
