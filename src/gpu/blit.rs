use super::*;

impl Renderer {
    pub(super) fn draw_fx(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, game: &Game) {
        for p in &game.fx.particles {
            let a = (p.life / p.max).clamp(0.0, 1.0);
            let mut tint = p.tint;
            tint[3] *= a;
            self.blit_px(
                rc,
                self.tex(p.sprite),
                [p.x - p.size * 0.5, p.y - p.size * 0.5, p.size, p.size],
                tint,
            );
        }
        for b in &game.fx.bursts {
            let t = 1.0 - (b.life / b.max);
            let s = b.size * (0.55 + t * 0.8);
            let a = (b.life / b.max).clamp(0.0, 1.0);
            let mut tint = b.tint;
            tint[3] *= a;
            self.blit(
                rc,
                self.tex(b.sprite),
                [b.x - s * 0.5, b.y - s * 0.5, s, s],
                tint,
            );
        }
        for f in &game.fx.floaters {
            let a = (f.life / f.max).clamp(0.0, 1.0);
            let glyph_h = f.glyph_h();
            let mut tint = f.tint;
            tint[3] *= a;
            let [w, h] = game.ui.screen;
            if f.plate {
                self.manga_caption(rc, f.plate_rect(), a, w, h);
            }
            // C2 ink stroke so numbers read on any wash or tile.
            let x = f.draw_x();
            for [dx, dy] in super::chrome::stroke_offsets(w, h) {
                self.text_tint(rc, &f.text, x + dx, f.y + dy, glyph_h, [0.0, 0.0, 0.0, 0.9 * a]);
            }
            self.text_tint(rc, &f.text, x, f.y, glyph_h, tint);
        }
        if game.fx.flash > 0.02 {
            self.rect(rc, [0.0, 0.0, 1.0, 1.0], [0.92, 0.82, 0.72, game.fx.flash * 0.4]);
        }
    }

    pub(super) fn kenney_btn(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        kind: &str,
        r: hud::Rect,
        label: &str,
        hot: bool,
    ) {
        self.kenney_btn_ex(rc, kind, r, label, hot, 0.022);
    }

    pub(super) fn kenney_btn_ex(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        kind: &str,
        r: hud::Rect,
        label: &str,
        hot: bool,
        glyph_h: f32,
    ) {
        self.kenney_btn_state(rc, kind, r, label, hot, glyph_h, true);
    }

    /// Button with an enabled state: a disabled plate is veiled in ink and
    /// its label drops to dim ash, so blocked input reads at a glance.
    pub(super) fn kenney_btn_state(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        kind: &str,
        r: hud::Rect,
        label: &str,
        hot: bool,
        glyph_h: f32,
        enabled: bool,
    ) {
        let hot = hot && enabled;
        let tex = if hot {
            "kenney/ui/button-line.png"
        } else {
            kind
        };
        // Dark ink plates; danger chips (button-red) keep a blood tint.
        let plate = if kind.contains("button-red") {
            BLOOD
        } else {
            INK_PLATE
        };
        self.blit_px(rc, self.tex(tex), r.pos(), plate);
        if hot {
            let mut steel = STEEL;
            steel[3] = 0.22;
            self.rect(rc, r.pos(), steel);
        }
        let text_w = crate::font::text_w(label, glyph_h);
        let tx = r.x + (r.w - text_w) * 0.5;
        let ty = r.y + (r.h - glyph_h) * 0.5;
        if !enabled {
            self.rect(rc, r.pos(), super::combat_ui::DISABLED_VEIL);
        }
        let ink = if enabled { ASH_TYPE } else { super::combat_ui::DISABLED_TYPE };
        self.text_tint(rc, label, tx, ty, glyph_h, ink);
    }

    pub(super) fn prompt(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, rel: &str, x: f32, y: f32, s: f32) {
        self.prompt_state(rc, rel, x, y, s, true);
    }

    /// Key-hint chip; dimmed with its button while turn input is blocked.
    pub(super) fn prompt_state(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, rel: &str, x: f32, y: f32, s: f32, enabled: bool) {
        let tint = if enabled {
            super::combat_ui::KEY_PROMPT
        } else {
            super::combat_ui::DISABLED_PROMPT
        };
        self.blit_px(rc, self.tex(rel), [x, y, s, s], tint);
    }

    pub(super) fn blit(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, view: gpu::TextureView, pos: [f32; 4], tint: [f32; 4]) {
        self.blit_uv(rc, view, self.sampler, pos, [0.0, 0.0, 1.0, 1.0], tint);
    }

    pub(super) fn blit_px(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, view: gpu::TextureView, pos: [f32; 4], tint: [f32; 4]) {
        self.blit_uv(rc, view, self.pixel, pos, [0.0, 0.0, 1.0, 1.0], tint);
    }

    #[allow(dead_code)]
    pub(super) fn blit_s(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        view: gpu::TextureView,
        sampler: gpu::Sampler,
        pos: [f32; 4],
        tint: [f32; 4],
    ) {
        self.blit_uv(rc, view, sampler, pos, [0.0, 0.0, 1.0, 1.0], tint);
    }

    /// Blit with a custom UV rect. Use `[1, 0, -1, 1]` to flip horizontally.
    pub(super) fn blit_uv(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        view: gpu::TextureView,
        sampler: gpu::Sampler,
        pos: [f32; 4],
        uv: [f32; 4],
        tint: [f32; 4],
    ) {
        self.blit_toned(rc, view, sampler, pos, uv, tint, [0.0; 4]);
    }

    /// C2 cut-in screentone: an ink dot grid over `pos`, denser toward the
    /// edges of the rect `uv` (its place in the full tone rect) belongs to.
    pub(super) fn tone_rect(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        pos: [f32; 4],
        uv: [f32; 4],
        tint: [f32; 4],
        tone: [f32; 4],
    ) {
        self.blit_toned(rc, self.white.view, self.sampler, pos, uv, tint, tone);
    }

    /// Unit portrait: party as painted, yoma inked to the board's dark flesh.
    pub(super) fn blit_portrait(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        view: gpu::TextureView,
        pos: [f32; 4],
        side: crate::combat::Side,
        tint: [f32; 4],
    ) {
        let tone = if side == crate::combat::Side::Enemy && !self.portraits.hud_inked { super::chrome::YOMA_PORTRAIT_TONE } else { [0.0; 4] };
        self.blit_toned(rc, view, self.sampler, pos, [0.0, 0.0, 1.0, 1.0], tint, tone);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn blit_toned(
        &self,
        rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>,
        view: gpu::TextureView,
        sampler: gpu::Sampler,
        pos: [f32; 4],
        uv: [f32; 4],
        tint: [f32; 4],
        tone: [f32; 4],
    ) {
        rc.bind(
            0,
            &FlatFrame {
                globals: FlatGlobals { pad: [0.0; 4] },
                sprite_texture: view,
                sprite_sampler: sampler,
            },
        );
        rc.bind(
            1,
            &FlatDraw {
                locals: FlatLocal {
                    pos_size: pos,
                    uv_rect: uv,
                    tint,
                    tone,
                },
            },
        );
        rc.bind_vertex(0, self.quad.into());
        rc.draw(0, 4, 0, 1);
    }

    pub(super) fn rect(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, pos: [f32; 4], tint: [f32; 4]) {
        self.blit(rc, self.white.view, pos, tint);
    }

    pub(super) fn text(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, s: &str, x: f32, y: f32, glyph_h: f32) {
        self.text_tint(rc, s, x, y, glyph_h, [0.92, 0.88, 0.78, 1.0]);
    }

    pub(super) fn text_tint(&self, rc: &mut impl gpu::traits::RenderPipelineEncoder<BufferPiece = gpu::BufferPiece>, s: &str, x: f32, y: f32, glyph_h: f32, tint: [f32; 4]) {
        // Designed glyph aspect on any screen; drawn centered in the nominal box.
        let glyph_w = crate::font::glyph_w(glyph_h);
        let draw_h = crate::font::glyph_draw_h(glyph_h);
        let y = y + (glyph_h - draw_h) * 0.5;
        rc.bind(
            0,
            &FlatFrame {
                globals: FlatGlobals { pad: [0.0; 4] },
                sprite_texture: self.font.view,
                sprite_sampler: self.sampler,
            },
        );
        let mut cx = x;
        for ch in s.chars() {
            if ch == '\n' {
                continue;
            }
            let (u, v, du, dv) = font::glyph_uv(if ch == '·' {
                '-'
            } else {
                ch.to_ascii_uppercase()
            });
            rc.bind(
                1,
                &FlatDraw {
                    locals: FlatLocal {
                        pos_size: [cx, y, glyph_w, draw_h],
                        uv_rect: [u, v, du, dv],
                        tint,
                        tone: [0.0; 4],
                    },
                },
            );
            rc.bind_vertex(0, self.quad.into());
            rc.draw(0, 4, 0, 1);
            cx += glyph_w * 0.85;
        }
    }
}
