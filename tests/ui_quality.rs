use std::path::Path;

use ironbanner::data::GameData;
use ironbanner::render::{
    composite_over, contrast_ratio, faction_text_color, CRIMSON, FOREST_TEXT, GOLD, GOLD_TEXT,
    SEPIA, VELLUM,
};
use macroquad::prelude::Color;

fn assert_printable_ascii(label: &str, text: &str) {
    for ch in text.chars() {
        assert!(
            ch.is_ascii() && (' '..='~').contains(&ch),
            "{label} contains non-printable-ASCII char {:?} (U+{:04X}) in {:?}",
            ch,
            ch as u32,
            text
        );
    }
}

#[test]
fn test_all_data_and_trait_strings_are_ascii() {
    let data = GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
        .expect("RON data must load");

    for fac in &data.factions {
        assert_printable_ascii("faction.name", &fac.name);
        assert_printable_ascii("faction.tagline", &fac.tagline);
        if let Some(tr) = fac.faction_trait() {
            assert_printable_ascii("trait.name", tr.name());
            assert_printable_ascii("trait.description", tr.description());
        }
        for u in &fac.units {
            assert_printable_ascii("unit.name", &u.name);
        }
    }
    for t in &data.campaign.territories {
        assert_printable_ascii("territory.name", &t.name);
    }
    for upg in &data.upgrades {
        assert_printable_ascii("upgrade.name", &upg.name);
        assert_printable_ascii("upgrade.description", &upg.description);
    }
}

#[test]
fn test_ui_source_strings_are_ascii() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "src/render/screens.rs",
        "src/render/hud.rs",
        "src/render/battlefield.rs",
    ] {
        let content = std::fs::read_to_string(root.join(rel)).expect("UI file must exist");
        for (idx, line) in content.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            for ch in line.chars() {
                assert!(
                    ch.is_ascii(),
                    "{rel}:{} has non-ASCII char {:?} (U+{:04X}) in {:?}",
                    idx + 1,
                    ch,
                    ch as u32,
                    trimmed
                );
            }
        }
    }
}

#[test]
fn test_palette_wcag_aa_contrast() {
    let mut pairs: Vec<(&str, Color, Color)> = vec![
        ("SEPIA on VELLUM", SEPIA, VELLUM),
        ("CRIMSON on VELLUM", CRIMSON, VELLUM),
        ("GOLD_TEXT on VELLUM", GOLD_TEXT, VELLUM),
        ("FOREST_TEXT on VELLUM", FOREST_TEXT, VELLUM),
        (
            "secondary ink(0.78) on VELLUM",
            Color::new(SEPIA.r, SEPIA.g, SEPIA.b, 0.78),
            VELLUM,
        ),
        (
            "disabled button ink(0.75) on disabled bg",
            Color::new(SEPIA.r, SEPIA.g, SEPIA.b, 0.75),
            Color::new(0.84, 0.79, 0.70, 0.95),
        ),
        (
            "VELLUM on dark pill ink(0.86)",
            VELLUM,
            composite_over(Color::new(SEPIA.r, SEPIA.g, SEPIA.b, 0.86), VELLUM),
        ),
        ("VELLUM on CRIMSON primary button", VELLUM, CRIMSON),
        (
            "GOLD on dark charge callout pill",
            GOLD,
            Color::new(0.18, 0.04, 0.04, 1.0),
        ),
    ];

    for (label, fg, bg) in pairs.drain(..) {
        let ratio = contrast_ratio(fg, bg);
        assert!(
            ratio >= 4.5,
            "{label} contrast ratio {ratio:.2}:1 is below WCAG AA 4.5:1"
        );
    }
}

#[test]
fn test_all_faction_text_colors_wcag_aa() {
    let data = GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
        .expect("RON data must load");
    for fac in &data.factions {
        let col = faction_text_color(fac);
        let ratio = contrast_ratio(col, VELLUM);
        assert!(
            ratio >= 4.5,
            "faction {} text color contrast {ratio:.2}:1 on VELLUM is below WCAG AA 4.5:1",
            fac.id
        );
    }
}
