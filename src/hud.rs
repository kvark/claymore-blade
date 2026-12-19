//! Shared screen-space buttons. Click tests and the GPU draw the same rects.

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, nx: f32, ny: f32) -> bool {
        nx >= self.x && nx <= self.x + self.w && ny >= self.y && ny <= self.y + self.h
    }

    pub fn pos(self) -> [f32; 4] {
        [self.x, self.y, self.w, self.h]
    }

    pub fn inset(self, p: f32) -> Self {
        Self {
            x: self.x + p,
            y: self.y + p,
            w: (self.w - p * 2.0).max(0.01),
            h: (self.h - p * 2.0).max(0.01),
        }
    }
}

pub fn title_new() -> Rect {
    // Compact chip: thumb height, width fit to "NEW HUNT"
    Rect::new(0.07, 0.70, 0.17, 0.08)
}

pub fn title_continue() -> Rect {
    Rect::new(0.07, 0.80, 0.17, 0.08)
}

pub fn world_codex() -> Rect {
    Rect::new(0.84, 0.90, 0.14, 0.08)
}

pub fn town_hunt() -> Rect {
    Rect::new(0.06, 0.78, 0.14, 0.08)
}

pub fn town_rest() -> Rect {
    Rect::new(0.22, 0.78, 0.13, 0.08)
}

pub fn town_leave() -> Rect {
    Rect::new(0.37, 0.78, 0.14, 0.08)
}

pub fn result_ok() -> Rect {
    Rect::new(0.10, 0.74, 0.15, 0.08)
}

pub fn scene_yes() -> Rect {
    Rect::new(0.08, 0.78, 0.16, 0.08)
}

pub fn scene_no() -> Rect {
    Rect::new(0.26, 0.78, 0.16, 0.08)
}

pub struct CombatBar {
    pub wait: Rect,
    pub raise: Rect,
    pub guard: Rect,
    pub cut: Rect,
    pub slot: Rect,
    pub forfeit: Rect,
}

/// Combat action bar. Lifted off the desktop dock / phone home indicator
/// (y ~0.865) while keeping six finger-sized chips.
pub fn combat_bar() -> CombatBar {
    CombatBar {
        wait: Rect::new(0.04, 0.865, 0.13, 0.08),
        raise: Rect::new(0.18, 0.865, 0.13, 0.08),
        guard: Rect::new(0.32, 0.865, 0.14, 0.08),
        cut: Rect::new(0.47, 0.865, 0.13, 0.08),
        slot: Rect::new(0.61, 0.865, 0.15, 0.08),
        forfeit: Rect::new(0.82, 0.865, 0.14, 0.08),
    }
}

/// Shared geometry for the two-column skills popover.
pub fn skill_panel(count: usize) -> Rect {
    let h = 0.064 + count.div_ceil(2) as f32 * 0.079;
    Rect::new(0.36, 0.825 - h, 0.60, h)
}

pub fn skill_row(index: usize, count: usize) -> Rect {
    let panel = skill_panel(count);
    Rect::new(panel.x + 0.013 + (index % 2) as f32 * 0.293,
        panel.y + 0.047 + (index / 2) as f32 * 0.079, 0.281, 0.069)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_new_is_clickable() {
        let r = title_new();
        assert!(r.contains(0.20, 0.72));
        assert!(!r.contains(0.80, 0.20));
    }

    #[test]
    fn combat_wait_sits_on_the_bar() {
        let b = combat_bar();
        assert!(b.wait.contains(0.08, 0.90));
        assert!(!b.forfeit.contains(0.08, 0.90));
    }
}
