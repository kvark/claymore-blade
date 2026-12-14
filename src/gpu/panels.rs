use super::*;
use crate::font;

/// Codex title banner rect.
const CODEX_BANNER: [f32; 4] = [0.06, 0.05, 0.4, 0.08];
/// Text width inside a 0.20-wide Codex card (0.02 inset each side).
const CODEX_TEXT_W: f32 = 0.16;

impl Renderer {
    pub(super) fn draw_result(&self, pass: &mut gpu::RenderCommandEncoder, game: &Game, w: f32, h: f32) {
        let mut rc = pass.with(&self.flat);
        // C1/C4: ash-grey title art under black ink, a manga panel plate with
        // tone, a blood hairline under the title, and the combat ink button.
        self.rect(&mut rc, [0.0, 0.0, 1.0, 1.0], chrome::INK);
        let full = [0.0, 0.0, 1.0, 1.0];
        self.blit_toned(&mut rc, self.tex("art/title.jpg"), self.sampler, full, full, [1.0; 4], chrome::RESULT_ART_TONE);
        self.tone_shade(&mut rc, full, 0.3, chrome::TONE_INK, w, h);
        self.ink_plate(&mut rc, chrome::RESULT_PLATE, w, h);
        let fit = |s: &str, g: f32| chrome::plate_text_h(s, g, chrome::RESULT_PLATE, 0.12);
        self.text(&mut rc, &game.result_title, 0.12, 0.34, fit(&game.result_title, 0.022));
        self.rect(&mut rc, [0.12, 0.34 + 0.022 + 0.014, 0.30, 2.0 / h], chrome::BLOOD_INK);
        self.text_tint(&mut rc, &game.result_body, 0.12, 0.44, fit(&game.result_body, 0.014), chrome::ASH_BODY);
        self.ink_btn(&mut rc, hud::result_ok(), "RETURN", false, false, false, true, w, h);
        self.draw_fx(&mut rc, game);
    }

    pub(super) fn draw_codex(&self, pass: &mut gpu::RenderCommandEncoder, _game: &Game, w: f32, h: f32) {
        let mut rc = pass.with(&self.flat);
        // Same C2/C4 ink as the result and scene screens; rects and fit as #44.
        self.rect(&mut rc, [0.0, 0.0, 1.0, 1.0], chrome::INK);
        self.tone_shade(&mut rc, [0.0, 0.0, 1.0, 1.0], 0.3, chrome::TONE_ASH, w, h);
        self.ink_plate(&mut rc, CODEX_BANNER, w, h);
        let g = font::fit("CODEX", 0.022, CODEX_BANNER[2] - 0.04);
        self.text(&mut rc, "CODEX", 0.08, 0.07, g);
        let rule = (font::text_w("CODEX", g) + 0.04).min(CODEX_BANNER[0] + CODEX_BANNER[2] - 0.02 - 0.08);
        self.rect(&mut rc, [0.08, 0.07 + g + 0.006, rule, 2.0 / h], chrome::BLOOD_INK);
        for (i, wr) in WARRIORS.iter().take(8).enumerate() {
            let col = (i % 4) as f32;
            let row = (i / 4) as f32;
            let x = 0.08 + col * 0.22;
            let y = 0.18 + row * 0.32;
            self.ink_plate(&mut rc, [x, y, 0.20, 0.28], w, h);
            let portrait = [x + 0.03, y + 0.02, 0.14, 0.18];
            self.blit(&mut rc, self.painted_portrait(wr.portrait), portrait, [1.0; 4]);
            self.tone_shade(&mut rc, portrait, 0.4, chrome::TONE_INK, w, h);
            self.steel_frame(&mut rc, portrait, w, h);
            self.text(&mut rc, wr.name, x + 0.02, y + 0.21, font::fit(wr.name, 0.012, CODEX_TEXT_W));
            self.text_tint(&mut rc, wr.title, x + 0.02, y + 0.235, font::fit(wr.title, 0.010, CODEX_TEXT_W), chrome::ASH_BODY);
        }
        let g = font::fit("CLICK TO CLOSE", 0.014, 0.84);
        self.text_tint(&mut rc, "CLICK TO CLOSE", 0.08, 0.90, g, super::combat_ui::KEY_PROMPT);
    }

    pub(super) fn draw_scene(&self, pass: &mut gpu::RenderCommandEncoder, game: &Game, w: f32, h: f32) {
        let mut rc = pass.with(&self.flat);
        let art = match game.scene.as_ref().map(|s| s.id) {
            Some(crate::dialog::SceneId::OpheliaIntro) => "art/battle-gonal.jpg",
            Some(crate::dialog::SceneId::TownDoga) => "art/tavern.jpg",
            Some(crate::dialog::SceneId::TownDogaLate) => "art/battle-doga.jpg",
            Some(crate::dialog::SceneId::RecruitPaburo) => "art/battle-paburo.jpg",
            Some(crate::dialog::SceneId::RecruitPieta) => "art/battle-pieta.jpg",
            _ => "art/title.jpg",
        };
        self.blit(&mut rc, self.tex(art), [0.0, 0.0, 1.0, 1.0], [0.45, 0.42, 0.38, 1.0]);
        self.rect(&mut rc, [0.0, 0.0, 1.0, 1.0], [0.04, 0.03, 0.02, 0.55]);
        if let Some(scene) = game.scene.as_ref() {
            self.draw_scene_busts(&mut rc, scene, game.fx.time, false, w, h);
        }
        // Same C2/C4 ink as the result screen; the art stays as it was.
        self.ink_plate(&mut rc, chrome::SCENE_PLATE, w, h);
        if let Some(scene) = game.scene.as_ref() {
            if let Some(line) = scene.current() {
                if !line.speaker.is_empty() {
                    let g = chrome::plate_text_h(line.speaker, 0.016, chrome::SCENE_PLATE, 0.12);
                    self.text(&mut rc, line.speaker, 0.12, 0.28, g);
                    let u = chrome::caption_plate(line.speaker, 0.12, 0.28, g);
                    self.rect(&mut rc, [0.12, 0.28 + 0.016 + 0.010, u[2] + 0.010, 2.0 / h], chrome::BLOOD_INK);
                }
                // wrap-ish: single line may be long; draw once. The width is
                // reserved so the speaker bust never covers the line.
                let (_, text_max) = super::portrait_art::scene_layout(Some(line), w, h);
                let g = font::fit(line.text, chrome::plate_text_h(line.text, 0.014, chrome::SCENE_PLATE, 0.12), text_max);
                self.text_tint(&mut rc, line.text, 0.12, 0.38, g, chrome::ASH_BODY);
                let step = format!("{}/{}", scene.step + 1, scene.lines().len());
                self.text_tint(&mut rc, &step, 0.12, 0.52, 0.011, chrome::ASH_BODY);
            }
            if scene.at_end() {
                let choices = scene.choices();
                if choices.len() >= 1 {
                    self.ink_btn(&mut rc, crate::hud::scene_yes(), choices[0].label, true, false, false, true, w, h);
                }
                if choices.len() >= 2 {
                    self.ink_btn(&mut rc, crate::hud::scene_no(), choices[1].label, false, false, false, true, w, h);
                }
            } else {
                self.prompt(&mut rc, "kenney/prompt/space.png", 0.12, 0.84, 0.05);
                self.text(&mut rc, "CONTINUE", 0.19, 0.855, 0.014);
            }
        }
        if let Some(scene) = game.scene.as_ref() {
            self.draw_scene_busts(&mut rc, scene, game.fx.time, true, w, h);
        }
        self.draw_fx(&mut rc, game);
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_text_fits_its_cards_at_every_size() {
        for (w, h) in [(390.0, 844.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            font::set_screen(w, h);
            for wr in WARRIORS.iter().take(8) {
                for (s, g) in [(wr.name, 0.012), (wr.title, 0.010)] {
                    let tw = font::text_w(s, font::fit(s, g, CODEX_TEXT_W));
                    assert!(tw <= CODEX_TEXT_W + 1e-5, "{w}x{h} {s:?} {tw}");
                }
            }
            let tw = font::text_w("CODEX", font::fit("CODEX", 0.022, CODEX_BANNER[2] - 0.04));
            assert!(0.08 + tw <= CODEX_BANNER[0] + CODEX_BANNER[2] - 0.02 + 1e-5);
        }
        font::set_screen(1280.0, 800.0);
    }
}
