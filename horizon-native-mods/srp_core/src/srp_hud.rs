//! Pure HUD content for the SRP overlay.
//!
//! `lib.rs` draws these lines inside `gui_layer_draw` / `render_gui_post` with
//! `DrawContext::fill`/`text` (Horizon dd67b76, `host/draw.rs`). Keeping the
//! content generation pure makes it testable without a client.

pub(crate) struct HudLine {
    pub text: String,
    pub color: u32,
}

/// ARGB colour for the evolution phase, matching the port's boss-bar palette.
pub(crate) fn phase_color(phase: i32) -> u32 {
    match phase {
        0..=1 => 0xFF55_FF55,
        2..=3 => 0xFF_FFFF55,
        4..=5 => 0xFFFF_5555,
        6..=7 => 0xFFFF_55FF,
        _ => 0xFFAA_55FF,
    }
}

/// The overlay's lines: phase, evolution points, then scent/node pressure.
pub(crate) fn hud_lines(phase: i32, ep: i32, scent: i32, nodes: usize) -> Vec<HudLine> {
    vec![
        HudLine {
            text: format!("SRP Phase {phase}"),
            color: phase_color(phase),
        },
        HudLine {
            text: format!("EP {ep}"),
            color: 0xFFAA_AAAA,
        },
        HudLine {
            text: format!("Scent {scent}  Nodes {nodes}"),
            color: 0xFFAA_5555,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_lines_follow_phase_state() {
        let lines = hud_lines(3, 1200, 40, 2);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "SRP Phase 3");
        assert_eq!(lines[0].color, phase_color(3));
        assert_eq!(lines[1].text, "EP 1200");
        assert_eq!(lines[2].text, "Scent 40  Nodes 2");
        assert_ne!(phase_color(0), phase_color(9));
    }
}
