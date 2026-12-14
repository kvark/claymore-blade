//! Terrain kit, painted backdrop and weather for the hunt view (see
//! crate::terrain). Same hunt pipeline and WebGL2 path as the board.
use super::*;
use crate::skel::identity_palette;
use crate::terrain::{biome_for, headroom_fit, prop_top, Biome, Prop};

// Material kinds past MAT_INK, mirrored in hunt.wgsl.
pub(super) const MAT_BARK: f32 = 8.0;
pub(super) const MAT_LEAF: f32 = 9.0;
/// Full-screen painted backdrop behind the board (depth just in front of
/// the far floor, so every tile, prop and fighter stays in front of it).
pub(super) const MAT_SKY: f32 = 10.0;
/// Full-screen weather in front of everything 3D (flat HUD still on top).
pub(super) const MAT_WEATHER: f32 = 11.0;
/// Prop contour width in px: between the party and the yoma brush.
pub(super) const PROP_HULL_PX: f32 = 1.6;

/// Albedo per prop kind and biome: cold ash stone, black-brown bark, inky
/// green-black leaves; snow props a touch lighter so the dusting reads.
pub(super) fn prop_tint(prop: Prop, biome: Biome, hash: f32) -> [f32; 3] {
    let v = 0.9 + 0.2 * hash;
    let c = match prop {
        Prop::Trunk => [0.075, 0.058, 0.046],
        Prop::Canopy => [0.032, 0.052, 0.036],
        Prop::Pine => [0.03, 0.05, 0.045],
        Prop::Rock => [0.09, 0.088, 0.09],
        _ => match biome {
            Biome::Snow => [0.17, 0.175, 0.19],
            _ => [0.15, 0.145, 0.14],
        },
    };
    c.map(|x| x * v)
}

fn prop_material(prop: Prop) -> f32 {
    match prop {
        Prop::Trunk => MAT_BARK,
        Prop::Canopy | Prop::Pine => MAT_LEAF,
        _ => nest::MAT_ROCK,
    }
}

impl Renderer {
    /// Kit props around the board, the backdrop and (biome) weather.
    pub(super) fn draw_terrain_kit(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        combat: &CombatState,
        size: f32,
        yaw: u8,
    ) {
        let biome = biome_for(&combat.id);
        let (cx, cz) = crate::iso::board_ground_center(combat.cols, combat.rows, size, yaw);
        // Camera-side half of the board's diagonal: past it, only low props.
        let mut extent = 0.0_f32;
        for q in [0, combat.cols - 1] {
            for r in [0, combat.rows - 1] {
                let (x, z) = axial_to_world_yaw(crate::hex::Axial::new(q, r), size, yaw);
                extent = extent.max((x - cx) + (z - cz));
            }
        }
        // Iso depth of the board's far row: props behind it must stay under
        // the fighter headroom so they never climb into the unit queue.
        let mut top_iso = f32::MAX;
        for q in 0..combat.cols {
            for r in 0..combat.rows {
                let (x, z) = axial_to_world_yaw(crate::hex::Axial::new(q, r), size, yaw);
                top_iso = top_iso.min((x + z) * 0.5);
            }
        }
        rc.bind_vertex(0, self.kit.into());
        for p in crate::terrain::layout(combat.cols, combat.rows, biome) {
            let (x, z) = axial_to_world_yaw(p.hex, size, yaw);
            let front = (x - cx) + (z - cz) > extent * 0.15;
            let mut prop = if front && p.prop.tall() { p.prop.low() } else { p.prop };
            if front && p.prop == Prop::Canopy {
                continue; // its trunk became a rock
            }
            let mut scale = size * (0.85 + 0.35 * p.hash);
            // A tree's canopy follows its trunk's fit so the pair stays one tree.
            let tree = matches!(prop, Prop::Trunk | Prop::Canopy);
            let top = if tree { prop_top(Prop::Trunk).max(prop_top(Prop::Canopy)) } else { prop_top(prop) };
            let base_iso = (x + z) * 0.5;
            // Well behind the far row even stubs float over the horizon line
            // right under the unit queue: leave that band to the backdrop.
            if base_iso < top_iso - size * 1.5 {
                continue;
            }
            match headroom_fit(base_iso, top_iso, top * scale, size) {
                Some(k) if k >= 0.55 => scale *= k,
                // Too squat to read as a tree / ruin: a low stub, if that fits.
                Some(_) if prop.tall() && prop != Prop::Canopy => {
                    prop = prop.low();
                    match headroom_fit(base_iso, top_iso, prop_top(prop) * scale, size) {
                        Some(k) => scale *= k,
                        None => continue,
                    }
                }
                _ => continue,
            }
            let (first, count) = self.kit_ranges[prop.index()];
            let a = p.hash * std::f32::consts::TAU + yaw as f32 * std::f32::consts::FRAC_PI_2;
            let [r, g, b] = prop_tint(prop, biome, p.hash);
            let locals = HuntLocal {
                world: [x, -size * 0.05, z, scale],
                color: [r, g, b, scale],
                pose: [a.cos(), a.sin(), 0.0, 0.03],
                rim: NO_RIM,
                mat: nest::material(prop_material(prop), size, combat, 1.0 + p.hash * 3.0),
                joints: identity_palette(),
            };
            rc.bind(1, &HuntDraw { locals });
            rc.draw(first, count, 0, 1);
            // Canopy sprays fade into the mist: an ink contour would bring
            // back the dark tuft read (and they are the busiest mesh).
            // Low rubble piles sit in the fog at the board edge; skipping
            // their contour keeps the denser ruins within the draw budget.
            if prop != Prop::Canopy && prop != Prop::Rubble {
                rc.bind(1, &HuntDraw { locals: nest::ink_hull_px(locals, PROP_HULL_PX) });
                rc.draw(first, count, 0, 1);
            }
        }
        rc.bind_vertex(0, self.prism.into());
        let screen = |kind: f32| HuntLocal {
            world: [0.0, 0.0, 0.0, 1.0],
            color: [0.0, 0.0, 0.0, 1.0],
            pose: [1.0, 0.0, 0.0, 0.0],
            rim: NO_RIM,
            // Seed slot carries the yaw (parallax); z the clearing radius.
            mat: nest::material(kind, size, combat, yaw as f32),
            joints: identity_palette(),
        };
        rc.bind(1, &HuntDraw { locals: screen(MAT_SKY) });
        rc.draw(0, self.prism_count, 0, 1);
        if biome == Biome::Snow {
            rc.bind(1, &HuntDraw { locals: screen(MAT_WEATHER) });
            rc.draw(0, self.prism_count, 0, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kit_materials_match_hunt_wgsl() {
        let src = include_str!("../../assets/hunt.wgsl");
        for (name, v) in [("MAT_BARK", MAT_BARK), ("MAT_LEAF", MAT_LEAF), ("MAT_SKY", MAT_SKY), ("MAT_WEATHER", MAT_WEATHER)] {
            assert!(src.contains(&format!("const {name}: f32 = {v:.1};")), "{name}");
        }
    }

    #[test]
    fn props_stay_dark_ink_under_the_board() {
        let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let grass = luma(super::super::board::terrain_tint(Terrain::Grass));
        for biome in [Biome::Forest, Biome::Ruins, Biome::Snow] {
            for p in crate::terrain::PROPS {
                let c = prop_tint(p, biome, 1.0);
                // Never brighter than ruin flags, so the board keeps the eye.
                assert!(luma(c) <= luma(super::super::board::terrain_tint(Terrain::Ruin)), "{p:?}");
                if matches!(p, Prop::Canopy | Prop::Pine | Prop::Trunk) {
                    assert!(luma(c) < grass, "{p:?} reads as silhouette");
                }
            }
        }
    }
}
