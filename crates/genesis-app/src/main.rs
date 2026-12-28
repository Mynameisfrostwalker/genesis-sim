//! Genesis: Civilisation Simulator - Native Desktop Application (`eframe 0.31` glow + `egui 0.31`).
//!
//! Features:
//! - Custom dark slate-navy (`#1B202D` / `#222838` / `#3A4358`) + antique gold (`#D4A84B`) CK3 theme
//!   with crisp proportional + tabular numeric fonts (eliminating blurry pixel-font artifacts).
//! - CLI smoke-test & screenshot capture support (`--smoke-frames N`, `--screenshot <path>`,
//!   `--seed <u64>`, `--preset <name>`, `--advance-years <N>`).

mod app;
mod dynasty_tree;
mod hud;
mod inspector;
mod modals;

use crate::app::{CliConfig, GenesisApp};
use eframe::egui;
use genesis_sim::{MysticismMode, WorldPreset, WorldSize};
use std::path::PathBuf;

/// Shared CK3 dark slate-navy & antique gold theme palette and UI widget helpers.
pub mod theme {
    use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke};
    use genesis_art::ArtEngine;
    use genesis_sim::{ChronicleCategory, EconomyTier, Trait};

    pub const BG_DARK: Color32 = Color32::from_rgb(20, 24, 36); // #141824
    pub const BG_PRIMARY: Color32 = Color32::from_rgb(27, 32, 45); // #1B202D
    pub const BG_PANEL: Color32 = Color32::from_rgb(34, 40, 56); // #222838
    pub const BG_CARD: Color32 = Color32::from_rgb(40, 47, 66); // #282F42
    pub const BG_HOVER: Color32 = Color32::from_rgb(49, 58, 80); // #313A50
    pub const BORDER: Color32 = Color32::from_rgb(58, 67, 88); // #3A4358
    pub const BORDER_GOLD: Color32 = Color32::from_rgb(168, 134, 62); // muted antique gold
    pub const GOLD: Color32 = Color32::from_rgb(212, 168, 75); // #D4A84B
    pub const GOLD_BRIGHT: Color32 = Color32::from_rgb(240, 202, 108);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(234, 230, 220);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(160, 170, 192);
    pub const TEXT_DARK: Color32 = Color32::from_rgb(20, 24, 34);

    pub const GOOD_GREEN: Color32 = Color32::from_rgb(106, 204, 126);
    pub const WARN_AMBER: Color32 = Color32::from_rgb(232, 178, 72);
    pub const BAD_RED: Color32 = Color32::from_rgb(228, 96, 96);
    pub const MYTHIC_CYAN: Color32 = Color32::from_rgb(102, 214, 232);
    pub const FAITH_VIOLET: Color32 = Color32::from_rgb(190, 138, 240);
    pub const INTRIGUE_MAGENTA: Color32 = Color32::from_rgb(224, 118, 184);

    pub fn palette_color32(color_idx: u8) -> Color32 {
        let [r, g, b] = ArtEngine::palette_color(color_idx);
        Color32::from_rgb(r, g, b)
    }

    pub fn faith_color32(color_idx: u8) -> Color32 {
        let [r, g, b] = ArtEngine::faith_palette_color(color_idx);
        Color32::from_rgb(r, g, b)
    }

    pub fn economy_color(tier: EconomyTier) -> Color32 {
        match tier {
            EconomyTier::Ruined => BAD_RED,
            EconomyTier::Crisis => Color32::from_rgb(235, 124, 86),
            EconomyTier::Struggling => WARN_AMBER,
            EconomyTier::Steady => Color32::from_rgb(154, 196, 222),
            EconomyTier::Prosperous => GOOD_GREEN,
            EconomyTier::Booming => GOLD_BRIGHT,
        }
    }

    pub fn stress_color(stress: u8) -> Color32 {
        if stress >= 75 {
            BAD_RED
        } else if stress >= 40 {
            WARN_AMBER
        } else {
            GOOD_GREEN
        }
    }

    pub fn category_color(cat: ChronicleCategory) -> Color32 {
        match cat {
            ChronicleCategory::Founding => GOOD_GREEN,
            ChronicleCategory::War => BAD_RED,
            ChronicleCategory::Politics => GOLD,
            ChronicleCategory::Dynasty => Color32::from_rgb(226, 186, 122),
            ChronicleCategory::Economy => Color32::from_rgb(122, 214, 152),
            ChronicleCategory::Faith => FAITH_VIOLET,
            ChronicleCategory::Tech => Color32::from_rgb(112, 212, 196),
            ChronicleCategory::Intrigue => INTRIGUE_MAGENTA,
            ChronicleCategory::Mystic => MYTHIC_CYAN,
            ChronicleCategory::Climate => WARN_AMBER,
            ChronicleCategory::Culture => Color32::from_rgb(142, 184, 240),
            ChronicleCategory::God => GOLD_BRIGHT,
        }
    }

    pub fn trait_color(tr: Trait) -> Color32 {
        match tr {
            Trait::Compassionate | Trait::Generous | Trait::Just | Trait::Honest | Trait::Patient | Trait::Diligent => {
                Color32::from_rgb(66, 134, 92)
            }
            Trait::Cruel | Trait::Greedy | Trait::Arbitrary | Trait::Deceitful | Trait::Wrathful => {
                Color32::from_rgb(150, 56, 62)
            }
            Trait::Zealous | Trait::Cynical => Color32::from_rgb(108, 78, 148),
            Trait::Brave | Trait::Ambitious => Color32::from_rgb(148, 108, 48),
            Trait::Cautious | Trait::Content | Trait::Gregarious | Trait::Shy | Trait::Lazy => {
                Color32::from_rgb(72, 86, 114)
            }
        }
    }

    pub fn trait_description(tr: Trait) -> &'static str {
        match tr {
            Trait::Brave => "+Combat & battlefield courage; gains Stress from cowardice.",
            Trait::Cautious => "Prefers defense & survival; loses Stress from careful planning.",
            Trait::Compassionate => "Merciful ruler; gains heavy Stress from cruelty or executions.",
            Trait::Cruel => "Harsh & feared; gains Stress from mercy, comfortable with executions.",
            Trait::Zealous => "Devout believer; backs Clergy & Holy Wars, distrusts heresies.",
            Trait::Cynical => "Skeptical & pragmatic; resists zealous fanaticism, sharper plots.",
            Trait::Generous => "Open-handed with coin; boosts vassal opinion, dislikes hoarding.",
            Trait::Greedy => "Covets gold & tolls; raises taxes and chases lucrative monopolies.",
            Trait::Just => "Upholds law & oaths; gains Stress from tyranny or blackmail.",
            Trait::Arbitrary => "Rules by whim; ignores precedent and abuses crown prerogative.",
            Trait::Ambitious => "Hungers for higher crowns, claims, and expansion.",
            Trait::Content => "Values peace and stability over risky conquests.",
            Trait::Honest => "Plain-spoken & trustworthy; struggles with deceitful schemes.",
            Trait::Deceitful => "Cunning plotter; excels at secrets, schemes, and blackmail.",
            Trait::Gregarious => "Warm diplomat & host; thrives at feasts and alliances.",
            Trait::Shy => "Withdrawn & guarded; prefers quiet study over crowded courts.",
            Trait::Wrathful => "Quick to vengeance and duels; fierce in combat.",
            Trait::Patient => "Measured & methodical; excels in sieges, craft, and scholarship.",
            Trait::Diligent => "Relentless worker; drives town growth and mastery at higher Stress.",
            Trait::Lazy => "Avoids toil; sheds Stress easily but develops skills slower.",
        }
    }

    pub fn card_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 6))
    }

    pub fn modal_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(BG_PRIMARY)
            .stroke(Stroke::new(1.5_f32, BORDER_GOLD))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(12))
    }

    pub fn hud_bar_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 29, 42, 242))
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 4))
    }

    pub fn gold_button(label: impl Into<String>, active: bool) -> egui::Button<'static> {
        let label = label.into();
        if active {
            egui::Button::new(RichText::new(label).color(TEXT_DARK).strong())
                .fill(GOLD)
                .stroke(Stroke::new(1.0_f32, GOLD_BRIGHT))
                .corner_radius(CornerRadius::same(3))
        } else {
            egui::Button::new(RichText::new(label).color(TEXT_PRIMARY))
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(3))
        }
    }

    pub fn tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
        let btn = if active {
            egui::Button::new(RichText::new(label).color(TEXT_DARK).strong().size(12.5))
                .fill(GOLD)
                .stroke(Stroke::new(1.0_f32, GOLD_BRIGHT))
                .corner_radius(CornerRadius::same(3))
        } else {
            egui::Button::new(RichText::new(label).color(TEXT_MUTED).size(12.5))
                .fill(BG_PANEL)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(CornerRadius::same(3))
        };
        ui.add(btn).clicked()
    }

    pub fn section_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
        ui.add_space(4.0);
    }

    pub fn apply_genesis_theme(ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_PRIMARY;
        visuals.window_fill = BG_PRIMARY;
        visuals.extreme_bg_color = BG_DARK;
        visuals.faint_bg_color = BG_PANEL;
        visuals.code_bg_color = BG_DARK;
        visuals.override_text_color = Some(TEXT_PRIMARY);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(212, 168, 75, 90);
        visuals.selection.stroke = Stroke::new(1.0_f32, GOLD);
        visuals.hyperlink_color = GOLD_BRIGHT;
        visuals.warn_fg_color = WARN_AMBER;
        visuals.error_fg_color = BAD_RED;
        visuals.window_corner_radius = CornerRadius::same(6);
        visuals.window_stroke = Stroke::new(1.5_f32, BORDER_GOLD);

        visuals.widgets.noninteractive.bg_fill = BG_PANEL;
        visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(3);

        visuals.widgets.inactive.bg_fill = BG_CARD;
        visuals.widgets.inactive.weak_bg_fill = BG_CARD;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

        visuals.widgets.hovered.bg_fill = BG_HOVER;
        visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, GOLD);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

        visuals.widgets.active.bg_fill = Color32::from_rgb(70, 62, 44);
        visuals.widgets.active.weak_bg_fill = Color32::from_rgb(70, 62, 44);
        visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, GOLD_BRIGHT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, GOLD_BRIGHT);
        visuals.widgets.active.corner_radius = CornerRadius::same(3);

        visuals.widgets.open.bg_fill = BG_HOVER;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, GOLD);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);

        let mut style = (*ctx.style()).clone();
        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(7.0, 3.5);
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(18.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(13.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(12.5, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::new(11.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::new(12.5, egui::FontFamily::Monospace),
        );
        ctx.set_style(style);
    }
}

fn parse_preset_arg(s: &str) -> Option<WorldPreset> {
    let lower = s.to_ascii_lowercase();
    for preset in WorldPreset::ALL {
        if preset.label().to_ascii_lowercase() == lower
            || format!("{:?}", preset).to_ascii_lowercase() == lower
        {
            return Some(preset);
        }
    }
    if lower.contains("old") || lower.contains("new") {
        Some(WorldPreset::OldWorldAndNewWorld)
    } else if lower.contains("twin") {
        Some(WorldPreset::TwinContinentsStrait)
    } else if lower.contains("arch") {
        Some(WorldPreset::ShatteredArchipelago)
    } else if lower.contains("mount") || lower.contains("pang") {
        Some(WorldPreset::MountainSpinePangaea)
    } else if lower.contains("river") || lower.contains("delta") {
        Some(WorldPreset::GreatRiverlandsDelta)
    } else if lower.contains("inland") || lower.contains("ring") {
        Some(WorldPreset::InlandSeaRing)
    } else if lower.contains("three") {
        Some(WorldPreset::ThreeCrowns)
    } else if lower.contains("fjord") || lower.contains("north") {
        Some(WorldPreset::FracturedFjordsNorth)
    } else if lower.contains("steppe") || lower.contains("oasis") {
        Some(WorldPreset::GreatSteppeOasis)
    } else if lower.contains("classic") {
        Some(WorldPreset::Classic)
    } else if lower.contains("random") {
        Some(WorldPreset::Random)
    } else {
        None
    }
}

fn parse_cli_args() -> CliConfig {
    let mut cfg = CliConfig::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--smoke-frames" => {
                if let Some(val) = args.next() {
                    if let Ok(n) = val.parse::<u32>() {
                        cfg.smoke_frames = Some(n.max(1));
                    }
                }
            }
            "--screenshot" => {
                if let Some(path) = args.next() {
                    cfg.screenshot_path = Some(PathBuf::from(path));
                }
            }
            "--seed" => {
                if let Some(val) = args.next() {
                    if let Ok(seed) = val.parse::<u64>() {
                        cfg.seed = Some(seed);
                    }
                }
            }
            "--preset" => {
                if let Some(val) = args.next() {
                    cfg.preset = parse_preset_arg(&val);
                }
            }
            "--advance-years" => {
                if let Some(val) = args.next() {
                    if let Ok(y) = val.parse::<u32>() {
                        cfg.advance_years = Some(y);
                    }
                }
            }
            "--size" => {
                if let Some(val) = args.next() {
                    let lower = val.to_ascii_lowercase();
                    cfg.map_size = match lower.as_str() {
                        "small" => Some(WorldSize::Small),
                        "standard" => Some(WorldSize::Standard),
                        "grand" => Some(WorldSize::Grand),
                        "vast" => Some(WorldSize::Vast),
                        "colossal" => Some(WorldSize::Colossal),
                        "titanic" => Some(WorldSize::Titanic),
                        _ => None,
                    };
                }
            }
            "--mysticism" => {
                if let Some(val) = args.next() {
                    let lower = val.to_ascii_lowercase();
                    cfg.mysticism = match lower.as_str() {
                        "historical" => Some(MysticismMode::Historical),
                        "grounded" => Some(MysticismMode::Grounded),
                        "high" | "highmythic" | "high_mythic" => Some(MysticismMode::HighMythic),
                        _ => None,
                    };
                }
            }
            _ => {}
        }
    }
    cfg
}

fn main() -> eframe::Result<()> {
    let cli = parse_cli_args();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 600.0])
            .with_title("Genesis: Civilisation Simulator"),
        ..Default::default()
    };

    eframe::run_native(
        "Genesis: Civilisation Simulator",
        native_options,
        Box::new(move |cc| {
            theme::apply_genesis_theme(&cc.egui_ctx);
            Ok(Box::new(GenesisApp::new(cc, cli)))
        }),
    )
}
