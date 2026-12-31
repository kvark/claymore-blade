use super::*;
use super::util::make_depth;

impl Renderer {
    pub fn resize(&mut self, context: &gpu::Context, screen: gpu::Extent) {
        if screen == self.screen {
            return;
        }
        context.destroy_texture_view(self.depth_view);
        context.destroy_texture(self.depth);
        let (d, v) = make_depth(context, screen);
        self.depth = d;
        self.depth_view = v;
        self.screen = screen;
        let _ = self.format;
    }

    pub fn depth_texture(&self) -> gpu::Texture {
        self.depth
    }

    pub fn is_zero_screen(&self) -> bool {
        self.screen.width == 0 || self.screen.height == 0
    }

    pub fn render(
        &mut self,
        encoder: &mut gpu::CommandEncoder,
        target: gpu::TextureView,
        game: &Game,
    ) {
        let w = self.screen.width.max(1) as f32;
        let h = self.screen.height.max(1) as f32;
        crate::font::set_screen(w, h);
        if let mut pass = encoder.render(
            "hunt",
            gpu::RenderTargetSet {
                colors: &[gpu::RenderTarget {
                    view: target,
                    init_op: gpu::InitOp::Clear(gpu::TextureColor::OpaqueBlack),
                    finish_op: gpu::FinishOp::Store,
                }],
                depth_stencil: Some(gpu::RenderTarget {
                    view: self.depth_view,
                    init_op: gpu::InitOp::Clear(gpu::TextureColor::White),
                    finish_op: gpu::FinishOp::Store,
                }),
            },
        ) {
            if game.mode == Mode::Combat {
                if let Some(combat) = game.combat.as_ref() {
                    self.draw_board(&mut pass, combat, game, w, h, false);
                }
            }
        }
        // Move / threat hex overlays sit on the cells but under the fighters.
        if let Some(combat) = game.combat.as_ref().filter(|_| game.mode == Mode::Combat) {
            if let mut pass = encoder.render(
                "hex-overlays",
                gpu::RenderTargetSet {
                    colors: &[gpu::RenderTarget {
                        view: target,
                        init_op: gpu::InitOp::Load,
                        finish_op: gpu::FinishOp::Store,
                    }],
                    depth_stencil: None,
                },
            ) {
                self.draw_hex_overlays(&mut pass, game, w, h);
            }
            // While yoma ink is visible: enemies, then ink, then heroes.
            let split_ink = !game.fx.ink_drops.is_empty();
            if let mut pass = encoder.render(
                "fighters",
                gpu::RenderTargetSet {
                    colors: &[gpu::RenderTarget {
                        view: target,
                        init_op: gpu::InitOp::Load,
                        finish_op: gpu::FinishOp::Store,
                    }],
                    depth_stencil: Some(gpu::RenderTarget {
                        view: self.depth_view,
                        init_op: gpu::InitOp::Load,
                        finish_op: if split_ink {
                            gpu::FinishOp::Store
                        } else {
                            gpu::FinishOp::Discard
                        },
                    }),
                },
            ) {
                let layer = if split_ink {
                    super::board::UnitLayer::BehindInk
                } else {
                    super::board::UnitLayer::All
                };
                self.draw_board_layer(&mut pass, combat, game, w, h, true, layer);
            }
            if split_ink {
                if let mut pass = encoder.render(
                    "yoma-ink",
                    gpu::RenderTargetSet {
                        colors: &[gpu::RenderTarget {
                            view: target,
                            init_op: gpu::InitOp::Load,
                            finish_op: gpu::FinishOp::Store,
                        }],
                        depth_stencil: None,
                    },
                ) {
                    self.draw_yoma_ink(&mut pass, game);
                }
                if let mut pass = encoder.render(
                    "heroes",
                    gpu::RenderTargetSet {
                        colors: &[gpu::RenderTarget {
                            view: target,
                            init_op: gpu::InitOp::Load,
                            finish_op: gpu::FinishOp::Store,
                        }],
                        depth_stencil: Some(gpu::RenderTarget {
                            view: self.depth_view,
                            init_op: gpu::InitOp::Load,
                            finish_op: gpu::FinishOp::Discard,
                        }),
                    },
                ) {
                    self.draw_board_layer(
                        &mut pass,
                        combat,
                        game,
                        w,
                        h,
                        true,
                        super::board::UnitLayer::Heroes,
                    );
                }
            }
        }
        if let mut pass = encoder.render(
            "flat",
            gpu::RenderTargetSet {
                colors: &[gpu::RenderTarget {
                    view: target,
                    init_op: if game.mode == Mode::Combat {
                        gpu::InitOp::Load
                    } else {
                        gpu::InitOp::Clear(gpu::TextureColor::OpaqueBlack)
                    },
                    finish_op: gpu::FinishOp::Store,
                }],
                depth_stencil: None,
            },
        ) {
            match game.mode {
                Mode::Title => self.draw_title(&mut pass, game, w, h),
                Mode::Intro => self.draw_intro(&mut pass, game, w, h),
                Mode::World => self.draw_world(&mut pass, game, w, h),
                Mode::Town => self.draw_town(&mut pass, game, w, h),
                Mode::Combat => self.draw_combat_overlay(&mut pass, game, w, h),
                Mode::Result => self.draw_result(&mut pass, game, w, h),
                Mode::Codex => self.draw_codex(&mut pass, game, w, h),
                Mode::Scene => self.draw_scene(&mut pass, game, w, h),
            }
        }
        // Island party mesh under HUD: map → vika → chips/prompts.
        if game.mode == Mode::World {
            if let mut pass = encoder.render(
                "world-party",
                gpu::RenderTargetSet {
                    colors: &[gpu::RenderTarget {
                        view: target,
                        init_op: gpu::InitOp::Load,
                        finish_op: gpu::FinishOp::Store,
                    }],
                    depth_stencil: Some(gpu::RenderTarget {
                        view: self.depth_view,
                        init_op: gpu::InitOp::Clear(gpu::TextureColor::White),
                        finish_op: gpu::FinishOp::Discard,
                    }),
                },
            ) {
                self.draw_world_party(&mut pass, game, w, h);
            }
            if let mut pass = encoder.render(
                "world-hud",
                gpu::RenderTargetSet {
                    colors: &[gpu::RenderTarget {
                        view: target,
                        init_op: gpu::InitOp::Load,
                        finish_op: gpu::FinishOp::Store,
                    }],
                    depth_stencil: None,
                },
            ) {
                self.draw_world_hud(&mut pass, game, w, h);
            }
        }
        // Screen change: an ink wipe brushes off the new screen.
        let cover = if game.mode != game.shown_mode { 1.0 } else { game.fx.wipe_cover() };
        if cover > 0.0 {
            if let mut pass = encoder.render(
                "ink-wipe",
                gpu::RenderTargetSet {
                    colors: &[gpu::RenderTarget {
                        view: target,
                        init_op: gpu::InitOp::Load,
                        finish_op: gpu::FinishOp::Store,
                    }],
                    depth_stencil: None,
                },
            ) {
                let mut rc = pass.with(&self.flat);
                for (r, tint) in ink_wipe_rects(cover) {
                    self.rect(&mut rc, r, tint);
                }
            }
        }
    }

    pub fn destroy(&mut self, context: &gpu::Context) {
        super::util::finish_uploads(context);
        context.destroy_buffer(self.kit);
        context.destroy_texture_view(self.depth_view);
        context.destroy_texture(self.depth);
        context.destroy_texture_view(self.white.view);
        context.destroy_texture(self.white.texture);
        context.destroy_texture_view(self.font.view);
        context.destroy_texture(self.font.texture);
        for t in self.images.values() {
            context.destroy_texture_view(t.view);
            context.destroy_texture(t.texture);
        }
        self.portraits.destroy(context);
        context.destroy_sampler(self.sampler);
        context.destroy_sampler(self.pixel);
        context.destroy_buffer(self.prism);
        context.destroy_buffer(self.fighter);
        if let Some((buf, _)) = self.vika.take() {
            context.destroy_buffer(buf);
        }
        if let Some((buf, _)) = self.valefor.take() {
            context.destroy_buffer(buf);
        }
        for w in self.warriors.drain(..) {
            context.destroy_buffer(w.buf);
        }
        context.destroy_buffer(self.quad);
        context.destroy_render_pipeline(&mut self.hunt);
        context.destroy_render_pipeline(&mut self.flat);
    }

    pub(super) fn pan(game: &Game, w: f32, h: f32) -> [f32; 2] {
        let s = game.fx.shake(w, h);
        let pan = game.view_camera().0;
        [pan[0] + s[0], pan[1] + s[1]]
    }

    pub(super) fn tex(&self, rel: &str) -> gpu::TextureView {
        self.images
            .get(rel)
            .map(|t| t.view)
            .unwrap_or(self.white.view)
    }
}

/// Brush bands in the ink wipe.
pub(super) const WIPE_BANDS: usize = 12;

/// Ink-wipe rects for a cover in 0..1 (1 = fully inked): ragged horizontal
/// brush bands whose left edges sweep off to the right, each with a thinner
/// dry-brush lip ahead of it. Returns normalized x, y, w, h plus a tint.
pub(super) fn ink_wipe_rects(cover: f32) -> Vec<([f32; 4], [f32; 4])> {
    let ink = super::chrome::INK;
    let reveal = 1.0 - cover.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(WIPE_BANDS * 2);
    let band_h = 1.0 / WIPE_BANDS as f32;
    for i in 0..WIPE_BANDS {
        // Fixed per-band stagger (0..0.24) so the edge reads hand-brushed.
        let jag = ((i as f32 * 12.9898).sin() * 43_758.547).fract().abs() * 0.24;
        let left = (reveal * 1.3 - jag).clamp(0.0, 1.0);
        if left >= 1.0 {
            continue;
        }
        let y = i as f32 * band_h;
        out.push(([left, y, 1.0 - left, band_h + 0.002], [ink[0], ink[1], ink[2], 1.0]));
        let lip = 0.025;
        if left > 0.0 {
            let x = (left - lip).max(0.0);
            out.push((
                [x, y + band_h * 0.2, left - x, band_h * 0.6],
                [ink[0], ink[1], ink[2], 0.7],
            ));
        }
    }
    out
}

#[cfg(test)]
mod wipe_tests {
    use super::*;

    #[test]
    fn ink_wipe_covers_then_clears() {
        let full = ink_wipe_rects(1.0);
        assert_eq!(full.len(), WIPE_BANDS);
        assert!(full.iter().all(|(r, t)| r[0] == 0.0 && r[2] == 1.0 && t[3] == 1.0));
        assert!(ink_wipe_rects(0.0).is_empty());
        let mid = ink_wipe_rects(0.5);
        assert!(!mid.is_empty() && mid.iter().any(|(r, _)| r[0] > 0.0));
    }
}
