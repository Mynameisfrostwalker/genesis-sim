//! All Modal Dialogs & High-Priority Narrative Cards:
//! - Places (7 tabs: Towns, Realms, Houses, Intrigue, Econ, Sites, Milestones 0/7..7/7)
//! - History (6 tabs: Timeline w/ causal drill-down, Dynasties, Realms & Ages, deduplicated Wars, Faiths, Ruins)
//! - Prayers (Interactive mortal petitions + Divine Favour & Pantheon aspect)
//! - Target Picker Modals (with Cancel! War & Peace hiding Offer Peace when at peace, Envoy, Vassal Charter, Laws, Council/Research/Great Works, War Directive, Sway/Bribe, Plot/Challenge, Swear Vengeance, Property, Delve, Conquest Adventure, Life Path, Culture)
//! - Dilemma Card Modal & Succession Handoff Modal
//! - Save / Load Modal (local `.json`/`.bin` + `GENESIS1:` portable code + Autosave)
//! - New World Dialog (WorldSize Grand/Standard/Small, MysticismMode Historical/Grounded/HighMythic, 11 Presets, Seed, Camps) + Mandatory Confirmation Modal
//! - `?` Help & Keybinds Modal

use crate::app::{
    ActiveModal, GenesisApp, HistoryTab, PlacesTab, TargetPickerKind,
};
use crate::hud::inhabited_realm_active_wars;
use crate::theme;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use genesis_sim::{
    text, titles, AuthorityLevel, BuildingKind, CampKind, ChronicleCategory, FoundingOrigin,
    GreatWorkKind, InteractionKind, LifePathKind, MysticismMode, ObligationLevel, PactKind,
    PersonId, PlayerCommand, RelationshipKind, SignatureOrderKind, SimWorld, SuccessionLaw,
    TechId, TitleId, TitleTier, TownId, WarDirective, WarType, WorldPreset, WorldRules,
    WorldSize, LIFE_PATH_TOTAL_STEPS, TOTAL_MILESTONES,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const SAVES_DIR: &str = "saves";

#[derive(Clone, Debug, Default)]
pub struct SaveModalState {
    pub save_name: String,
    pub clipboard_code: String,
    pub status_msg: Option<(bool, String)>,
}

#[derive(Clone, Debug)]
pub struct NewWorldModalState {
    pub seed_text: String,
    pub preset: WorldPreset,
    pub map_size: WorldSize,
    pub mysticism: MysticismMode,
    pub starting_camps: u8,
    pub wanderer_start: bool,
}

impl NewWorldModalState {
    pub fn new(seed: u64, preset: WorldPreset, rules: WorldRules) -> Self {
        Self {
            seed_text: seed.to_string(),
            preset,
            map_size: rules.map_size,
            mysticism: rules.mysticism,
            starting_camps: rules.resolved_starting_camps(),
            wanderer_start: rules.wanderer_start,
        }
    }

    pub fn parsed_seed(&self) -> u64 {
        self.seed_text.trim().parse::<u64>().unwrap_or(314_159)
    }

    pub fn build_rules(&self) -> WorldRules {
        WorldRules {
            map_size: self.map_size,
            mysticism: self.mysticism,
            starting_camps: Some(self.starting_camps.clamp(1, 12)),
            wanderer_start: self.wanderer_start,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TargetPickerState {
    pub pact_kind: PactKind,
    pub war_type: WarType,
    pub tax_law: ObligationLevel,
    pub levy_law: ObligationLevel,
    pub authority: AuthorityLevel,
    pub succession: SuccessionLaw,
    pub zealous_policy: bool,
    pub selected_vassal_towns: BTreeSet<TownId>,
    pub property_town_id: Option<TownId>,
    pub signature_target_town: Option<TownId>,
    pub signature_target_person: Option<PersonId>,
}

impl Default for TargetPickerState {
    fn default() -> Self {
        Self {
            pact_kind: PactKind::Alliance,
            war_type: WarType::Conquest,
            tax_law: ObligationLevel::Normal,
            levy_law: ObligationLevel::Normal,
            authority: AuthorityLevel::Medium,
            succession: SuccessionLaw::Primogeniture,
            zealous_policy: false,
            selected_vassal_towns: BTreeSet::new(),
            property_town_id: None,
            signature_target_town: None,
            signature_target_person: None,
        }
    }
}

pub fn write_autosave(world: &SimWorld) -> Result<(), String> {
    let dir = Path::new(SAVES_DIR);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = world.to_binary_save().map_err(|e| e.message)?;
    std::fs::write(dir.join("autosave.bin"), bytes).map_err(|e| e.to_string())
}

fn draw_backdrop(ctx: &egui::Context, id: &str) -> bool {
    let screen = ctx.screen_rect();
    let mut clicked = false;
    egui::Area::new(egui::Id::new(id))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, Sense::click());
            if resp.clicked() {
                clicked = true;
            }
            ui.painter().rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(10, 12, 18, 155),
            );
        });
    clicked
}

pub fn draw_active_modal(app: &mut GenesisApp, ctx: &egui::Context) {
    let modal = app.active_modal;
    if modal == ActiveModal::None {
        return;
    }

    if draw_backdrop(ctx, "modal_backdrop") {
        app.active_modal = ActiveModal::None;
        return;
    }

    match modal {
        ActiveModal::Places(tab) => draw_places_modal(app, ctx, tab),
        ActiveModal::History(tab) => draw_history_modal(app, ctx, tab),
        ActiveModal::Prayers => draw_prayers_modal(app, ctx),
        ActiveModal::SaveLoad => draw_save_load_modal(app, ctx),
        ActiveModal::NewWorld => draw_new_world_modal(app, ctx),
        ActiveModal::NewWorldConfirm {
            seed,
            preset,
            rules,
        } => draw_new_world_confirm_modal(app, ctx, seed, preset, rules),
        ActiveModal::Help => draw_help_modal(app, ctx),
        ActiveModal::TargetPicker(kind) => draw_target_picker_modal(app, ctx, kind),
        ActiveModal::DynastyTree(_) | ActiveModal::None => {}
    }
}

fn modal_header(ui: &mut egui::Ui, title: &str, subtitle: Option<&str>) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).color(theme::GOLD_BRIGHT).strong().size(18.0));
            if let Some(sub) = subtitle {
                ui.label(RichText::new(sub).color(theme::TEXT_MUTED).size(11.5));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if ui
                .add(egui::Button::new(RichText::new("X").strong().size(13.0)).min_size(Vec2::new(26.0, 24.0)))
                .clicked()
            {
                close = true;
            }
        });
    });
    ui.separator();
    close
}

fn draw_war_score_bar(ui: &mut egui::Ui, score: i32) {
    let clamped = score.clamp(-100, 100);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(110.0, 10.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(2), theme::BG_DARK);
    let mid_x = rect.center().x;
    let half = rect.width() * 0.5;
    let frac = clamped as f32 / 100.0;
    if frac > 0.0 {
        let r = Rect::from_min_max(Pos2::new(mid_x, rect.min.y), Pos2::new(mid_x + half * frac, rect.max.y));
        ui.painter().rect_filled(r, CornerRadius::same(1), theme::GOOD_GREEN);
    } else if frac < 0.0 {
        let r = Rect::from_min_max(Pos2::new(mid_x + half * frac, rect.min.y), Pos2::new(mid_x, rect.max.y));
        ui.painter().rect_filled(r, CornerRadius::same(1), theme::BAD_RED);
    }
    ui.painter().line_segment([Pos2::new(mid_x, rect.min.y), Pos2::new(mid_x, rect.max.y)], Stroke::new(1.0_f32, theme::TEXT_MUTED));
    ui.painter().rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
}

// ============================================================================
// 1. PLACES MODAL (7 Tabs: Towns, Realms, Houses, Intrigue, Econ, Sites, Milestones)
// ============================================================================

fn draw_places_modal(app: &mut GenesisApp, ctx: &egui::Context, active_tab: PlacesTab) {
    let screen = ctx.screen_rect();
    let w = (screen.width() - 80.0).clamp(620.0, 960.0);
    let h = (screen.height() - 90.0).clamp(440.0, 680.0);

    let mut close = false;
    let mut next_tab = active_tab;

    egui::Window::new("places_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(w, h))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            let sub = format!(
                "{} | {} | {} | Milestones {}/{}",
                app.world.preset.label(),
                app.world.rules.map_size.label(),
                app.world.rules.mysticism.label(),
                app.world.milestones_count(),
                TOTAL_MILESTONES
            );
            if modal_header(ui, "Places & World Ledger", Some(&sub)) {
                close = true;
            }

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tab, lbl) in [
                    (PlacesTab::Towns, "Towns"),
                    (PlacesTab::Realms, "Realms"),
                    (PlacesTab::Houses, "Houses"),
                    (PlacesTab::Intrigue, "Intrigue"),
                    (PlacesTab::Econ, "Econ"),
                    (PlacesTab::Sites, "Sites & Artifacts"),
                    (PlacesTab::Milestones, "Milestones"),
                ] {
                    if theme::tab_button(ui, lbl, next_tab == tab) {
                        next_tab = tab;
                    }
                }
            });
            ui.add_space(4.0);

            ScrollArea::vertical()
                .id_salt(("places_scroll", next_tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| match next_tab {
                    PlacesTab::Towns => draw_places_towns(app, ui, &mut close),
                    PlacesTab::Realms => draw_places_realms(app, ui, &mut close),
                    PlacesTab::Houses => draw_places_houses(app, ui),
                    PlacesTab::Intrigue => draw_places_intrigue(app, ui, &mut close),
                    PlacesTab::Econ => draw_places_econ(app, ui),
                    PlacesTab::Sites => draw_places_sites(app, ui, &mut close),
                    PlacesTab::Milestones => draw_places_milestones(app, ui),
                });
        });

    if close {
        app.active_modal = ActiveModal::None;
    } else if matches!(app.active_modal, ActiveModal::Places(_)) && next_tab != active_tab {
        app.active_modal = ActiveModal::Places(next_tab);
    }
}

fn draw_places_towns(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Sort by:").color(theme::TEXT_MUTED).size(11.5));
        for (idx, lbl) in [(0u8, "Pop"), (1, "Economy"), (2, "Treasury"), (3, "Era"), (4, "Name")] {
            if theme::tab_button(ui, lbl, app.places_town_sort == idx) {
                app.places_town_sort = idx;
            }
        }
    });
    ui.add_space(4.0);

    let mut towns: Vec<(TownId, usize, u8, u32, u8, String)> = app
        .world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| {
            let pop = t.residents.iter().filter(|&&pid| app.world.person(pid).is_some_and(|p| p.alive)).count();
            (t.id, pop, t.economy.score, t.treasury, t.era as u8, t.name.clone())
        })
        .collect();

    match app.places_town_sort {
        1 => towns.sort_by(|a, b| b.2.cmp(&a.2)),
        2 => towns.sort_by(|a, b| b.3.cmp(&a.3)),
        3 => towns.sort_by(|a, b| b.4.cmp(&a.4)),
        4 => towns.sort_by(|a, b| a.5.cmp(&b.5)),
        _ => towns.sort_by(|a, b| b.1.cmp(&a.1)),
    }

    let per_page: usize = 25;
    let total_pages = (towns.len().max(1) + per_page - 1) / per_page;
    app.places_towns_page = app.places_towns_page.min(total_pages.saturating_sub(1));
    let start = app.places_towns_page * per_page;
    let end = (start + per_page).min(towns.len());

    if total_pages > 1 {
        ui.horizontal(|ui| {
            if ui.add_enabled(app.places_towns_page > 0, egui::Button::new("< Prev")).clicked() {
                app.places_towns_page = app.places_towns_page.saturating_sub(1);
            }
            ui.label(
                RichText::new(format!(
                    "Page {}/{} ({} towns)",
                    app.places_towns_page + 1,
                    total_pages,
                    towns.len()
                ))
                .color(theme::TEXT_MUTED)
                .size(11.5),
            );
            if ui.add_enabled(app.places_towns_page + 1 < total_pages, egui::Button::new("Next >")).clicked() {
                app.places_towns_page += 1;
            }
        });
        ui.add_space(3.0);
    }

    let mut pick: Option<TownId> = None;
    for &(tid, pop, _es, _tr, _er, _) in &towns[start..end] {
        let Some(t) = app.world.town(tid) else { continue };
        let top = titles::top_liege(&app.world, t.barony_title);
        let rname = app.world.title(top).map(|x| x.name.as_str()).unwrap_or("Independent");
        let rcol = app.world.title(top).map(|x| theme::palette_color32(x.color_idx)).unwrap_or(theme::GOLD);

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (sw, _) = ui.allocate_exact_size(Vec2::new(8.0, 18.0), Sense::hover());
                ui.painter().rect_filled(sw, CornerRadius::same(2), rcol);
                if ui.link(RichText::new(&t.name).color(theme::TEXT_PRIMARY).strong().size(13.0)).clicked() {
                    pick = Some(tid);
                }
                ui.label(RichText::new(format!("{} of {} | {}", t.stage.label(), pop, rname)).color(theme::TEXT_MUTED).size(11.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Inspect").clicked() {
                        pick = Some(tid);
                    }
                    ui.label(
                        RichText::new(format!("{} ({})", t.economy.tier.label(), t.economy.score))
                            .color(theme::economy_color(t.economy.tier))
                            .size(11.5),
                    );
                    ui.label(RichText::new(format!("{}g | {} | {}", t.treasury, t.era.roman(), t.gear_tier.short_label())).color(theme::TEXT_MUTED).size(11.0));
                });
            });
        });
        ui.add_space(3.0);
    }

    if let Some(tid) = pick {
        app.select_town(tid, true);
        *close = true;
    }
}

fn draw_places_realms(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    let mut realm_towns: std::collections::BTreeMap<TitleId, Vec<TownId>> = std::collections::BTreeMap::new();
    for t in &app.world.towns {
        if t.alive {
            let top = titles::top_liege(&app.world, t.barony_title);
            realm_towns.entry(top).or_default().push(t.id);
        }
    }

    let mut rows: Vec<(TitleId, Vec<TownId>, usize)> = realm_towns
        .into_iter()
        .map(|(rid, tids)| {
            let pop: usize = tids
                .iter()
                .filter_map(|&tid| app.world.town(tid))
                .map(|t| t.residents.iter().filter(|&&pid| app.world.person(pid).is_some_and(|p| p.alive)).count())
                .sum();
            (rid, tids, pop)
        })
        .collect();
    rows.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(b.2.cmp(&a.2)));

    let mut jump_town: Option<TownId> = None;
    let mut jump_person: Option<PersonId> = None;

    for (rid, tids, pop) in rows {
        let Some(title) = app.world.title(rid) else { continue };
        let col = theme::palette_color32(title.color_idx);
        let rtitle = titles::displayed_ruler_title(&app.world, rid);
        let holder_name = title.holder.map(|p| app.world.full_name(p)).unwrap_or_else(|| "Interregnum".to_string());
        let active_war = app.world.active_wars.iter().find(|w| w.involves(rid));

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (sw, _) = ui.allocate_exact_size(Vec2::new(10.0, 22.0), Sense::hover());
                ui.painter().rect_filled(sw, CornerRadius::same(2), col);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&title.name).color(col).strong().size(13.5));
                        ui.label(RichText::new(format!("({} | {:?})", title.tier.label(), title.government)).color(theme::TEXT_MUTED).size(11.5));
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} ", rtitle)).color(theme::TEXT_MUTED).size(11.5));
                        if let Some(hid) = title.holder {
                            if ui.link(RichText::new(&holder_name).size(11.5)).clicked() {
                                jump_person = Some(hid);
                            }
                        } else {
                            ui.label(RichText::new(&holder_name).color(theme::TEXT_MUTED).size(11.5));
                        }
                        ui.label(
                            RichText::new(format!(
                                "| {} | Pop {} | Legitimacy {}%",
                                text::plural(tids.len(), "town", "towns"),
                                pop,
                                title.legitimacy
                            ))
                            .color(theme::TEXT_MUTED)
                            .size(11.5),
                        );
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(cap) = title.capital_town.or_else(|| tids.first().copied()) {
                        if ui.small_button("Capital").clicked() {
                            jump_town = Some(cap);
                        }
                    }
                    if let Some(w) = active_war {
                        let sc = w.score_for(rid);
                        draw_war_score_bar(ui, sc);
                        ui.label(RichText::new(format!("War {}", text::format_signed_pct(sc))).color(theme::BAD_RED).size(11.0));
                    }
                });
            });
        });
        ui.add_space(3.0);
    }

    if let Some(pid) = jump_person {
        app.select_person(pid, true);
        *close = true;
    } else if let Some(tid) = jump_town {
        app.select_town(tid, true);
        *close = true;
    }
}

fn draw_places_houses(app: &mut GenesisApp, ui: &mut egui::Ui) {
    let mut houses: Vec<_> = app
        .world
        .houses
        .iter()
        .map(|h| {
            let living = app.world.people.iter().filter(|p| p.alive && p.house_id == h.id).count();
            (h.id, living, h.prestige)
        })
        .filter(|(_, living, _)| *living > 0)
        .collect();
    houses.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.cmp(&a.1)));

    let mut open_tree = None;
    for (hid, living, _) in houses.into_iter().take(40) {
        let Some(h) = app.world.house(hid) else { continue };
        let head = h.head_id.map(|p| app.world.full_name(p)).unwrap_or_else(|| "None".to_string());
        let bl = h
            .bloodline
            .and_then(|bid| app.world.bloodlines.get(bid.index()))
            .map(|b| b.kind.label().to_string());

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("House {}", h.name)).color(theme::GOLD_BRIGHT).strong().size(13.0));
                ui.label(
                    RichText::new(format!("Head: {} | {} living | Prestige {}", head, living, h.prestige))
                        .color(theme::TEXT_MUTED)
                        .size(11.5),
                );
                if let Some(bl_lbl) = bl {
                    ui.label(RichText::new(format!("[{}]", bl_lbl)).color(theme::MYTHIC_CYAN).size(11.0));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(theme::gold_button("Dynasty Tree", false)).clicked() {
                        open_tree = Some(hid);
                    }
                });
            });
        });
        ui.add_space(3.0);
    }

    if let Some(hid) = open_tree {
        app.open_dynasty_tree(hid);
    }
}

fn draw_places_intrigue(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    let mut jump_p: Option<PersonId> = None;

    theme::section_card(ui, |ui| {
        let active_schemes: Vec<_> = app.world.schemes.iter().filter(|s| s.active).collect();
        ui.label(RichText::new(format!("Active Schemes ({})", active_schemes.len())).color(theme::INTRIGUE_MAGENTA).strong().size(13.0));
        if active_schemes.is_empty() {
            ui.label(RichText::new("No active schemes in the realm.").color(theme::TEXT_MUTED).size(11.5));
        } else {
            for s in active_schemes.iter().take(20) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}:", s.kind.label())).color(theme::GOLD).size(11.5));
                    if ui.link(RichText::new(app.world.full_name(s.owner_id)).size(11.5)).clicked() {
                        jump_p = Some(s.owner_id);
                    }
                    ui.label(RichText::new("->").color(theme::TEXT_MUTED));
                    if ui.link(RichText::new(app.world.full_name(s.target_id)).size(11.5)).clicked() {
                        jump_p = Some(s.target_id);
                    }
                    ui.label(
                        RichText::new(format!(
                            "({}% prog | {}% chance | {} agents)",
                            s.progress,
                            s.success_chance,
                            s.agents.len()
                        ))
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                    );
                });
            }
        }
    });

    theme::section_card(ui, |ui| {
        let active_factions: Vec<_> = app.world.factions.iter().filter(|f| f.active).collect();
        ui.label(RichText::new(format!("Active Factions ({})", active_factions.len())).color(theme::WARN_AMBER).strong().size(13.0));
        if active_factions.is_empty() {
            ui.label(RichText::new("No active rebel or liberty factions.").color(theme::TEXT_MUTED).size(11.5));
        } else {
            for f in active_factions {
                let target = app.world.title(f.target_realm).map(|t| t.name.as_str()).unwrap_or("Crown");
                ui.label(
                    RichText::new(format!(
                        "• {} ({}) vs {} | {} members | {}% crown power | {}% discontent",
                        f.name,
                        f.kind.label(),
                        target,
                        f.member_titles.len(),
                        f.power_pct_of_crown,
                        f.discontent
                    ))
                    .size(11.5),
                );
            }
        }
    });

    theme::section_card(ui, |ui| {
        let exposed: Vec<_> = app.world.secrets.iter().filter(|s| s.exposed).rev().take(15).collect();
        ui.label(RichText::new(format!("Exposed Secrets ({})", exposed.len())).color(theme::BAD_RED).strong().size(13.0));
        for s in exposed {
            ui.label(
                RichText::new(format!(
                    "Y{} | {} - {:?}: {}",
                    s.created_year,
                    app.world.full_name(s.owner_id),
                    s.kind,
                    s.summary
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        }
    });

    if let Some(pid) = jump_p {
        app.select_person(pid, true);
        *close = true;
    }
}

fn draw_places_econ(app: &GenesisApp, ui: &mut egui::Ui) {
    let l = &app.world.economy_ledger;
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Conserved Coin & World Economy Ledger").color(theme::GOLD_BRIGHT).strong().size(13.0));
        ui.label(format!(
            "Minted Gold: {}g | Destroyed/Lost: {}g | Total Trade Volume: {}g",
            l.total_minted_gold, l.total_destroyed_gold, l.total_trade_volume_gold
        ));
        ui.label(
            RichText::new(format!(
                "Taxes Collected: {}g | Wages Paid: {}g | Bridge/Port Tolls: {}g | Ransoms: {}g",
                l.total_taxes_collected, l.total_wages_paid, l.total_tolls_collected, l.total_ransoms_paid
            ))
            .color(theme::TEXT_MUTED)
            .size(11.5),
        );
    });

    theme::section_card(ui, |ui| {
        ui.label(RichText::new(format!("Merchant & Craft Guilds ({})", app.world.guilds.len())).color(theme::GOLD).strong().size(12.5));
        if app.world.guilds.is_empty() {
            ui.label(RichText::new("No guilds chartered yet (requires Guild Charters).").color(theme::TEXT_MUTED).size(11.5));
        } else {
            for g in &app.world.guilds {
                let gm = g.guildmaster.map(|p| app.world.full_name(p)).unwrap_or_else(|| "None".to_string());
                ui.label(
                    RichText::new(format!(
                        "• {} ({:?}) | {} | Chest {}g | Power {} | Guildmaster: {}",
                        g.name,
                        g.kind,
                        text::plural(g.chapters.len(), "chapter", "chapters"),
                        g.treasury,
                        g.power,
                        gm
                    ))
                    .size(11.5),
                );
            }
        }
    });

    theme::section_card(ui, |ui| {
        let open_loans: Vec<_> = app.world.loans.iter().filter(|ln| ln.amount_due > 0).collect();
        ui.label(RichText::new(format!("Sovereign Debt Loans ({})", open_loans.len())).color(theme::WARN_AMBER).strong().size(12.5));
        if open_loans.is_empty() {
            ui.label(RichText::new("No active sovereign loans.").color(theme::TEXT_MUTED).size(11.5));
        } else {
            for ln in open_loans.iter().take(20) {
                let borrower = app.world.town(ln.borrower_town).map(|t| t.name.as_str()).unwrap_or("Town");
                let status = if ln.defaulted { "DEFAULTED" } else { "Active" };
                ui.label(
                    RichText::new(format!(
                        "• {} owes {}g (principal {}g, due Y{}, {})",
                        borrower, ln.amount_due, ln.principal, ln.due_year, status
                    ))
                    .color(if ln.defaulted { theme::BAD_RED } else { theme::TEXT_PRIMARY })
                    .size(11.5),
                );
            }
        }
    });
}

fn draw_places_sites(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    let mut jump_tile: Option<(u16, u16)> = None;
    let mut jump_person: Option<PersonId> = None;

    theme::section_card(ui, |ui| {
        ui.label(
            RichText::new(format!(
                "Mythic Sites of Power ({} | Mode: {})",
                app.world.mythic_sites.len(),
                app.world.rules.mysticism.label()
            ))
            .color(theme::MYTHIC_CYAN)
            .strong()
            .size(13.0),
        );
        if app.world.mythic_sites.is_empty() {
            ui.label(
                RichText::new("No Mythic Sites in this world (Historical mode focuses on fallen-city Ruins & Relics).")
                    .color(theme::TEXT_MUTED)
                    .size(11.5),
            );
        } else {
            for s in &app.world.mythic_sites {
                let ctrl = s
                    .controlling_town
                    .and_then(|tid| app.world.town(tid))
                    .map(|t| t.name.as_str())
                    .unwrap_or("Unclaimed Wilds");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(s.kind.name()).color(theme::GOLD_BRIGHT).strong().size(12.0));
                    ui.label(
                        RichText::new(format!("| {} | Delves: {}", ctrl, s.delves_completed))
                            .color(theme::TEXT_MUTED)
                            .size(11.0),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Locate").clicked() {
                            jump_tile = Some(s.tile);
                        }
                    });
                });
                ui.label(RichText::new(s.kind.effect_summary()).color(theme::TEXT_PRIMARY).size(11.0));
                ui.add_space(3.0);
            }
        }
    });

    theme::section_card(ui, |ui| {
        let mythic_arts: Vec<_> = app.world.artifacts.iter().filter(|a| a.is_mythic).collect();
        ui.label(RichText::new(format!("Unearthed [MYTHIC] Artifacts ({})", mythic_arts.len())).color(theme::GOLD_BRIGHT).strong().size(13.0));
        if mythic_arts.is_empty() {
            ui.label(RichText::new("No Mythic Artifacts have been unearthed yet.").color(theme::TEXT_MUTED).size(11.5));
        } else {
            for a in mythic_arts {
                let (pow, trade) = a.kind.power_and_tradeoff();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("[MYTHIC]").color(theme::MYTHIC_CYAN).strong().size(11.0));
                    ui.label(RichText::new(&a.name).color(theme::GOLD_BRIGHT).strong().size(12.0));
                    if let Some(owner) = a.owner_id {
                        ui.label(RichText::new("held by").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(app.world.full_name(owner)).size(11.5)).clicked() {
                            jump_person = Some(owner);
                        }
                    } else {
                        ui.label(RichText::new("(buried in ruins)").color(theme::TEXT_MUTED).size(11.0));
                    }
                });
                ui.label(RichText::new(format!("Power: {} | Trade-off: {}", pow, trade)).color(theme::TEXT_MUTED).size(11.0));
            }
        }
    });

    if let Some(pid) = jump_person {
        app.select_person(pid, true);
        *close = true;
    } else if let Some(tile) = jump_tile {
        app.focus_tile(tile, Some(2.0));
        *close = true;
    }
}

fn draw_places_milestones(app: &GenesisApp, ui: &mut egui::Ui) {
    let items = [
        ("First Stone Walls", "A settlement masters Masonry and raises stone fortifications."),
        ("First Kingdom Crowned", "A sovereign unites realms into a tier-3 Kingdom."),
        ("First Overseas Colony", "Explorers chart open waters and found a colony across the sea."),
        ("First Mythic Artifact Unearthed", "Delvers or master smiths claim a legendary artifact."),
        ("First Era III Metropolis", "A city reaches Era III and rises into a thriving centre of guilds."),
        ("First Grand Cathedral or Monument", "A town completes a multi-year communal Great Work."),
        ("First Empire / Era IV+ Dawn", "An Empire is cemented or civilization reaches Era IV-VI (Renaissance, Gunpowder & Enlightenment)."),
    ];
    let done = app.world.milestones_count();
    ui.label(
        RichText::new(format!("World Milestones Unlocked: {} / {}", done, TOTAL_MILESTONES))
            .color(theme::GOLD_BRIGHT)
            .strong()
            .size(14.0),
    );
    ui.add_space(6.0);

    for (idx, (name, desc)) in items.iter().enumerate() {
        let unlocked = app.world.milestones.get(idx).copied().unwrap_or(false);
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let mark = if unlocked { "* UNLOCKED" } else { "[ ] Pending" };
                let col = if unlocked { theme::GOLD_BRIGHT } else { theme::TEXT_MUTED };
                ui.label(RichText::new(mark).color(col).strong().size(11.5));
                ui.vertical(|ui| {
                    ui.label(RichText::new(*name).color(if unlocked { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED }).strong().size(12.5));
                    ui.label(RichText::new(*desc).color(theme::TEXT_MUTED).size(11.0));
                });
            });
        });
        ui.add_space(4.0);
    }
}

// ============================================================================
// 2. HISTORY MODAL (6 Tabs: Timeline, Dynasties, Realms & Ages, Wars, Faiths, Ruins)
// ============================================================================

fn draw_history_modal(app: &mut GenesisApp, ctx: &egui::Context, active_tab: HistoryTab) {
    let screen = ctx.screen_rect();
    let w = (screen.width() - 80.0).clamp(640.0, 980.0);
    let h = (screen.height() - 90.0).clamp(440.0, 680.0);

    let mut close = false;
    let mut next_tab = active_tab;

    egui::Window::new("history_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(w, h))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            let sub = format!(
                "Year {} {} | {} Chronicle Entries | {} Wars Recorded",
                app.world.clock.year,
                app.world.clock.season.label(),
                app.world.chronicle.len(),
                app.world.active_wars.len() + app.world.past_wars.len()
            );
            if modal_header(ui, "Chronicle & Living History", Some(&sub)) {
                close = true;
            }

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tab, lbl) in [
                    (HistoryTab::Timeline, "Timeline"),
                    (HistoryTab::Dynasties, "Dynasties"),
                    (HistoryTab::RealmsAndAges, "Realms & Ages"),
                    (HistoryTab::Wars, "Wars"),
                    (HistoryTab::Faiths, "Faiths"),
                    (HistoryTab::Ruins, "Ruins"),
                ] {
                    if theme::tab_button(ui, lbl, next_tab == tab) {
                        next_tab = tab;
                    }
                }
            });
            ui.add_space(4.0);

            ScrollArea::vertical()
                .id_salt(("history_scroll", next_tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| match next_tab {
                    HistoryTab::Timeline => draw_history_timeline(app, ui, &mut close),
                    HistoryTab::Dynasties => draw_places_houses(app, ui),
                    HistoryTab::RealmsAndAges => draw_history_realms_and_ages(app, ui),
                    HistoryTab::Wars => draw_history_wars(app, ui),
                    HistoryTab::Faiths => draw_history_faiths(app, ui, &mut close),
                    HistoryTab::Ruins => draw_history_ruins(app, ui, &mut close),
                });
        });

    if close {
        app.active_modal = ActiveModal::None;
    } else if matches!(app.active_modal, ActiveModal::History(_)) && next_tab != active_tab {
        app.active_modal = ActiveModal::History(next_tab);
    }
}

fn draw_history_timeline(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    // Filter row
    ui.horizontal_wrapped(|ui| {
        if theme::tab_button(ui, "All", app.chronicle_category_filter.is_none()) {
            app.chronicle_category_filter = None;
        }
        for cat in [
            ChronicleCategory::War,
            ChronicleCategory::Politics,
            ChronicleCategory::Dynasty,
            ChronicleCategory::Faith,
            ChronicleCategory::Tech,
            ChronicleCategory::Mystic,
            ChronicleCategory::Economy,
            ChronicleCategory::Founding,
        ] {
            if theme::tab_button(ui, &format!("{:?}", cat), app.chronicle_category_filter == Some(cat)) {
                app.chronicle_category_filter = Some(cat);
            }
        }
        ui.label(RichText::new("Search:").color(theme::TEXT_MUTED).size(11.5));
        ui.add(egui::TextEdit::singleline(&mut app.chronicle_search).desired_width(150.0));
    });
    ui.add_space(4.0);

    // Causal Chain Drill-Down Card (if an entry is selected!)
    let mut jump_town: Option<TownId> = None;
    let mut jump_tile: Option<(u16, u16)> = None;
    if let Some(cid) = app.selected_chronicle {
        if let Some(entry) = app.world.chronicle.get(cid.index()).cloned() {
            egui::Frame::NONE
                .fill(Color32::from_rgb(30, 36, 52))
                .stroke(Stroke::new(1.2_f32, theme::GOLD))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let cat_col = theme::category_color(entry.category);
                        ui.label(
                            RichText::new(format!("[{:?}]", entry.category))
                                .color(cat_col)
                                .strong()
                                .size(11.0),
                        );
                        ui.label(
                            RichText::new(format!("Y{} {} - {}", entry.year, entry.season.label(), entry.headline))
                                .color(theme::GOLD_BRIGHT)
                                .strong()
                                .size(12.5),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("< Back to History").clicked() {
                                app.selected_chronicle = None;
                            }
                            if entry.town_id.is_some() || entry.tile.is_some() {
                                if ui.small_button("Jump").clicked() {
                                    jump_town = entry.town_id;
                                    jump_tile = entry.tile;
                                }
                            }
                        });
                    });
                    if !entry.why.is_empty() {
                        ui.label(RichText::new(format!("Why: {}", entry.why)).color(theme::TEXT_PRIMARY).size(11.5));
                    }
                    if let Some(parent_id) = entry.sparked_by {
                        if let Some(p) = app.world.chronicle.get(parent_id.index()) {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Sparked by:").color(theme::WARN_AMBER).size(11.0));
                                if ui.link(RichText::new(format!("Y{} - {}", p.year, p.headline)).size(11.0)).clicked() {
                                    app.selected_chronicle = Some(parent_id);
                                }
                            });
                        }
                    }
                    if !entry.led_to.is_empty() {
                        ui.label(RichText::new("Led to:").color(theme::GOOD_GREEN).size(11.0));
                        for &child_id in &entry.led_to {
                            if let Some(c) = app.world.chronicle.get(child_id.index()) {
                                if ui.link(RichText::new(format!("• Y{} - {}", c.year, c.headline)).size(11.0)).clicked() {
                                    app.selected_chronicle = Some(child_id);
                                }
                            }
                        }
                    }
                });
            ui.add_space(4.0);
        }
    }

    let q = app.chronicle_search.to_ascii_lowercase();
    let filtered: Vec<_> = app
        .world
        .chronicle
        .iter()
        .rev()
        .filter(|e| {
            app.chronicle_category_filter.is_none_or(|c| e.category == c)
                && (q.is_empty() || e.headline.to_ascii_lowercase().contains(&q))
        })
        .cloned()
        .collect();

    let per_page: usize = 25;
    let total_pages = (filtered.len().max(1) + per_page - 1) / per_page;
    app.history_page = app.history_page.min(total_pages.saturating_sub(1));
    let start = app.history_page * per_page;
    let end = (start + per_page).min(filtered.len());

    if total_pages > 1 {
        ui.horizontal(|ui| {
            if ui.add_enabled(app.history_page > 0, egui::Button::new("< Prev")).clicked() {
                app.history_page = app.history_page.saturating_sub(1);
            }
            ui.label(
                RichText::new(format!(
                    "Page {}/{} ({} entries)",
                    app.history_page + 1,
                    total_pages,
                    filtered.len()
                ))
                .color(theme::TEXT_MUTED)
                .size(11.5),
            );
            if ui.add_enabled(app.history_page + 1 < total_pages, egui::Button::new("Next >")).clicked() {
                app.history_page += 1;
            }
        });
        ui.add_space(3.0);
    }

    for e in filtered[start..end].iter() {
        let selected = app.selected_chronicle == Some(e.id);
        let col = theme::category_color(e.category);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Y{} {}", e.year, e.season.short())).color(theme::TEXT_MUTED).size(11.0));
            if ui
                .selectable_label(selected, RichText::new(&e.headline).color(col).size(12.0))
                .clicked()
            {
                app.selected_chronicle = Some(e.id);
            }
            if !e.led_to.is_empty() || e.sparked_by.is_some() {
                ui.label(RichText::new("[link]").color(theme::GOLD).size(10.5));
            }
        });
    }

    if let Some(tid) = jump_town {
        app.select_town(tid, true);
        *close = true;
    } else if let Some(tile) = jump_tile {
        app.focus_tile(tile, Some(1.8));
        *close = true;
    }
}

fn draw_history_realms_and_ages(app: &GenesisApp, ui: &mut egui::Ui) {
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Named Historical Ages").color(theme::GOLD_BRIGHT).strong().size(13.0));
        if app.world.named_ages.is_empty() {
            ui.label(RichText::new("Age of First Hearths (Y1-present)").color(theme::TEXT_PRIMARY).size(11.5));
        } else {
            for age in &app.world.named_ages {
                let span = match age.end_year {
                    Some(end) => format!("Y{}-Y{}", age.start_year, end),
                    None => format!("Y{}-present", age.start_year),
                };
                ui.label(RichText::new(format!("• {} ({})", age.name, span)).color(theme::GOLD).strong().size(12.0));
                if !age.summary.is_empty() {
                    ui.label(RichText::new(&age.summary).color(theme::TEXT_MUTED).size(11.0));
                }
            }
        }
    });

    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Realms Past & Present").color(theme::GOLD).strong().size(13.0));
        for t in app.world.titles.iter().filter(|t| t.tier != TitleTier::Barony || t.de_facto_liege.is_none()).take(60) {
            let status = match t.dissolved_year {
                Some(dy) => format!("Fell Y{} ({})", dy, t.fall_cause.as_deref().unwrap_or("dissolved")),
                None => "Active".to_string(),
            };
            ui.label(
                RichText::new(format!(
                    "• {} ({}) | Founded Y{} by {} | Peak: {} | {}",
                    t.name,
                    t.peak_tier.label(),
                    t.created_year,
                    t.founder_name,
                    text::plural(t.peak_towns as usize, "town", "towns"),
                    status
                ))
                .color(if t.dissolved_year.is_none() { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED })
                .size(11.5),
            );
        }
    });
}

fn draw_history_wars(app: &GenesisApp, ui: &mut egui::Ui) {
    // Strictly deduplicated: 1 row per WarId across active_wars and past_wars!
    let mut seen = BTreeSet::new();
    let all_wars: Vec<_> = app
        .world
        .active_wars
        .iter()
        .chain(app.world.past_wars.iter().rev())
        .filter(|w| seen.insert(w.id))
        .collect();

    if all_wars.is_empty() {
        ui.label(RichText::new("No wars have been fought yet.").color(theme::TEXT_MUTED));
        return;
    }

    for w in all_wars {
        let atk = if w.attacker_names_snapshot.is_empty() {
            "Attackers".to_string()
        } else {
            w.attacker_names_snapshot.join(", ")
        };
        let def = if w.defender_names_snapshot.is_empty() {
            "Defenders".to_string()
        } else {
            w.defender_names_snapshot.join(", ")
        };
        let is_active = w.end_year.is_none();
        let score = w.attackers.first().map(|&r| w.score_for(r)).unwrap_or(0);

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&w.name)
                        .color(if is_active { theme::BAD_RED } else { theme::GOLD_BRIGHT })
                        .strong()
                        .size(13.0),
                );
                ui.label(RichText::new(format!("({})", w.war_type.label())).color(theme::TEXT_MUTED).size(11.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if is_active {
                        draw_war_score_bar(ui, score);
                        ui.label(RichText::new(format!("ONGOING {}", text::format_signed_pct(score))).color(theme::BAD_RED).strong().size(11.0));
                    } else {
                        let out = w.outcome.map(|o| format!("{:?}", o)).unwrap_or_else(|| "Ended".to_string());
                        ui.label(RichText::new(format!("Y{}-Y{} | {}", w.start_year, w.end_year.unwrap_or(w.start_year), out)).color(theme::TEXT_MUTED).size(11.0));
                    }
                });
            });
            ui.label(RichText::new(format!("{} vs {}", atk, def)).color(theme::TEXT_PRIMARY).size(11.5));
            ui.label(
                RichText::new(format!(
                    "Battles fought: {} | Occupied towns: {} | Exhaustion Atk {}% / Def {}%",
                    w.battles.len(),
                    w.occupied_towns.len(),
                    w.war_exhaustion_atk,
                    w.war_exhaustion_def
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        });
        ui.add_space(3.0);
    }
}

fn draw_history_faiths(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    let mut jump_town: Option<TownId> = None;
    let mut jump_person: Option<PersonId> = None;

    if app.world.faiths.is_empty() {
        ui.label(RichText::new("No organized faiths have arisen yet - prophets will emerge organically.").color(theme::TEXT_MUTED));
        return;
    }

    for f in &app.world.faiths {
        let followers = app.world.people.iter().filter(|p| p.alive && p.faith_id == Some(f.id)).count();
        let col = theme::palette_color32(f.color_idx);
        let docs: Vec<&str> = f.doctrines.iter().map(|d| d.label()).collect();
        let kind_tag = if f.is_heresy {
            " [Heresy]"
        } else if f.is_syncretic {
            " [Syncretic]"
        } else {
            ""
        };

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}{}", f.name, kind_tag)).color(col).strong().size(13.0));
                ui.label(
                    RichText::new(format!("Founded Y{} | {} faithful | Fervor {}%", f.founded_year, followers, f.fervor))
                        .color(theme::TEXT_MUTED)
                        .size(11.5),
                );
            });
            ui.label(RichText::new(format!("Doctrines: {}", docs.join(", "))).size(11.5));
            ui.horizontal_wrapped(|ui| {
                if let Some(hof) = f.head_of_faith {
                    ui.label(RichText::new("Head of Faith:").color(theme::TEXT_MUTED).size(11.0));
                    if ui.link(RichText::new(app.world.full_name(hof)).size(11.0)).clicked() {
                        jump_person = Some(hof);
                    }
                }
                if let Some(hs) = f.holy_site_town {
                    if let Some(t) = app.world.town(hs) {
                        ui.label(RichText::new("| Holy Site:").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(&t.name).size(11.0)).clicked() {
                            jump_town = Some(hs);
                        }
                    }
                }
            });
        });
        ui.add_space(3.0);
    }

    if let Some(pid) = jump_person {
        app.select_person(pid, true);
        *close = true;
    } else if let Some(tid) = jump_town {
        app.select_town(tid, true);
        *close = true;
    }
}

fn draw_history_ruins(app: &mut GenesisApp, ui: &mut egui::Ui, close: &mut bool) {
    if app.world.ruins.is_empty() {
        ui.label(RichText::new("No cities have fallen into ruin yet.").color(theme::TEXT_MUTED));
        return;
    }
    let mut jump_tile = None;
    for r in &app.world.ruins {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Ruins of {}", r.old_town_name)).color(theme::WARN_AMBER).strong().size(13.0));
                ui.label(RichText::new(format!("(Y{}-Y{}, {})", r.founded_year, r.fell_year, r.fall_cause)).color(theme::TEXT_MUTED).size(11.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Locate").clicked() {
                        jump_tile = Some(r.tile);
                    }
                });
            });
            ui.label(
                RichText::new(format!(
                    "Buried: {}g, {} stone, {} lost techs, {} artifacts | Delves: {} | {}",
                    r.buried_gold,
                    r.buried_stone,
                    r.lost_techs.len(),
                    r.buried_artifacts.len(),
                    r.delved_count,
                    if r.resettled { "Resettled" } else { "Unclaimed Ruin" }
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        });
        ui.add_space(3.0);
    }
    if let Some(tile) = jump_tile {
        app.focus_tile(tile, Some(2.0));
        *close = true;
    }
}

// ============================================================================
// 3. PRAYERS MODAL (Divine Favour & Mortal Petitions)
// ============================================================================

fn draw_prayers_modal(app: &mut GenesisApp, ctx: &egui::Context) {
    let mut close = false;
    let mut action: Option<(genesis_sim::PrayerId, bool)> = None;

    egui::Window::new("prayers_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(560.0, 480.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            let sub = format!(
                "Divine Favour: {} | Pantheon Alignment: {:?}",
                app.world.divine_favour, app.world.divine_aspect
            );
            if modal_header(ui, "Mortal Prayers & Petitions", Some(&sub)) {
                close = true;
            }

            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let pending: Vec<_> = app.world.prayers.iter().filter(|p| p.answered.is_none()).cloned().collect();
                if pending.is_empty() {
                    ui.label(RichText::new("No unanswered prayers at this moment. Mortals pray in times of drought, plague, war, and hope.").color(theme::TEXT_MUTED));
                } else {
                    for pr in pending {
                        let petitioner = app.world.full_name(pr.petitioner);
                        let town = app.world.town(pr.town_id).map(|t| t.name.as_str()).unwrap_or("Town");
                        let can_afford = app.world.divine_favour >= pr.favour_cost as u32;
                        theme::card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(format!("Y{} | {} of {} ({:?})", pr.year, petitioner, town, pr.kind)).color(theme::GOLD_BRIGHT).strong().size(12.0));
                            ui.label(RichText::new(&pr.text).color(theme::TEXT_PRIMARY).size(12.0));
                            ui.horizontal(|ui| {
                                let ans_btn = ui.add_enabled(
                                    can_afford,
                                    theme::gold_button(format!("Answer ({} Favour)", pr.favour_cost), can_afford),
                                );
                                if ans_btn.clicked() {
                                    action = Some((pr.id, true));
                                }
                                if ui.button("Ignore").clicked() {
                                    action = Some((pr.id, false));
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                }

                let past: Vec<_> = app.world.prayers.iter().filter(|p| p.answered.is_some()).rev().take(12).collect();
                if !past.is_empty() {
                    ui.separator();
                    ui.label(RichText::new("Recent Answered / Ignored Petitions").color(theme::TEXT_MUTED).strong().size(11.5));
                    for pr in past {
                        let st = if pr.answered == Some(true) { "Answered" } else { "Ignored" };
                        ui.label(
                            RichText::new(format!("Y{} | {}: {} ({})", pr.year, app.world.full_name(pr.petitioner), pr.text, st))
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        );
                    }
                }
            });
        });

    if let Some((pid, accept)) = action {
        app.execute_cmd(PlayerCommand::AnswerPrayer {
            prayer_id: pid,
            accept,
        });
    }
    if close {
        app.active_modal = ActiveModal::None;
    }
}

// ============================================================================
// 4. TARGET PICKER MODAL (Explicit Target Selection + Cancel!)
// ============================================================================

fn draw_target_picker_modal(app: &mut GenesisApp, ctx: &egui::Context, kind: TargetPickerKind) {
    let Some(actor_id) = app.world.inhabited_person else {
        app.active_modal = ActiveModal::None;
        return;
    };

    let mut close = false;
    let mut pending_cmd: Option<PlayerCommand> = None;

    let title = match kind {
        TargetPickerKind::WarAndPeace => "War & Peace",
        TargetPickerKind::SendEnvoy => "Send Diplomatic Envoy",
        TargetPickerKind::VassalCharter => "Vassal Charter & Grants",
        TargetPickerKind::RealmLaws => "Realm Taxes, Laws & Quarantine",
        TargetPickerKind::CouncilAndResearch => "Council, Research Focus & Great Works",
        TargetPickerKind::WarDirective => "Realm War Directive",
        TargetPickerKind::SwayOrBribe => "Sway, Gift Gold or Preach",
        TargetPickerKind::PlotOrChallenge => "Plot Against or Challenge Rival",
        TargetPickerKind::SwearVengeance => "Swear Vengeance",
        TargetPickerKind::BuyOrUpgradeProperty => "Property & Guild",
        TargetPickerKind::DelveSiteOrRuin => "Delve Mythic Site or Historical Ruin",
        TargetPickerKind::ConquestAdventure => "Launch Conquest Adventure",
        TargetPickerKind::LifePathSelect => "Life Path & Next Step Actions",
        TargetPickerKind::CultureAction => "Cultural Diplomacy & Hybridization",
        TargetPickerKind::SignatureOrders => "Signature Realm Orders",
        TargetPickerKind::FoundColonyOrOutpost => "Found Inland Outpost or Overseas Colony",
    };

    egui::Window::new("target_picker_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(560.0, 480.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            if modal_header(ui, title, Some(&format!("Acting as {}", app.world.full_name(actor_id)))) {
                close = true;
            }

            let scroll_h = (ui.available_height() - 40.0).max(160.0);
            ScrollArea::vertical()
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| match kind {
                    TargetPickerKind::WarAndPeace => {
                        let active_war_ids = inhabited_realm_active_wars(app, actor_id);
                        let primary = titles::primary_title(&app.world, actor_id);
                        let top = primary.map(|p| titles::top_liege(&app.world, p));

                        // STRICT RULE: Offer Peace ONLY when actually at war!
                        if active_war_ids.is_empty() {
                            theme::section_card(ui, |ui| {
                                ui.label(RichText::new("Your realm is currently at peace.").color(theme::GOOD_GREEN).strong());
                                ui.label(RichText::new("Select a war goal and a rival realm below to declare war.").color(theme::TEXT_MUTED).size(11.5));
                            });
                        } else {
                            theme::section_card(ui, |ui| {
                                ui.label(RichText::new("Active Wars - Offer Peace").color(theme::BAD_RED).strong().size(13.0));
                                for wid in &active_war_ids {
                                    if let Some(w) = app.world.active_wars.iter().find(|x| x.id == *wid) {
                                        let sc = top.map(|r| w.score_for(r)).unwrap_or(0);
                                        let enemy = if top.is_some_and(|r| w.attackers.contains(&r)) {
                                            w.defender_names_snapshot.join(", ")
                                        } else {
                                            w.attacker_names_snapshot.join(", ")
                                        };
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(format!("{} vs {} ({})", w.name, enemy, text::format_signed_pct(sc))).size(12.0));
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui.add(theme::gold_button(format!("Offer Peace to {}", enemy), true)).clicked() {
                                                    pending_cmd = Some(PlayerCommand::OfferPeace { war_id: *wid });
                                                }
                                            });
                                        });
                                    }
                                }
                            });
                        }

                        // Declare War section
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Casus Belli:").size(12.0));
                            egui::ComboBox::from_id_salt("war_type_combo")
                                .selected_text(app.target_picker_state.war_type.label())
                                .show_ui(ui, |ui| {
                                    for wt in [
                                        WarType::Conquest,
                                        WarType::DeJureReunification,
                                        WarType::HolyWar,
                                        WarType::BorderRaid,
                                        WarType::MythicSiteWar,
                                    ] {
                                        ui.selectable_value(&mut app.target_picker_state.war_type, wt, wt.label());
                                    }
                                });
                        });
                        ui.add_space(4.0);

                        for t in &app.world.titles {
                            if t.dissolved_year.is_some() || t.de_facto_liege.is_some() || Some(t.id) == top {
                                continue;
                            }
                            // Filter out undiscovered realms whose capital lies in an unexplored tile
                            if let Some(cap_id) = t.capital_town {
                                if let Some(cap) = app.world.town(cap_id) {
                                    let rid = app.world.tile(cap.center.0, cap.center.1).region_id;
                                    if app.world.regions.get(rid.index()).is_some_and(|r| r.discovered_year.is_none()) {
                                        continue;
                                    }
                                }
                            }
                            let has_truce = top.is_some_and(|my_r| {
                                app.world.truces.iter().any(|tr| {
                                    tr.expires_year > app.world.clock.year
                                        && ((tr.realm_a == my_r && tr.realm_b == t.id)
                                            || (tr.realm_b == my_r && tr.realm_a == t.id))
                                })
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&t.name).strong());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if has_truce {
                                        ui.label(RichText::new("Truce active").color(theme::TEXT_MUTED).size(11.0));
                                    } else if ui.button("Declare War").clicked() {
                                        pending_cmd = Some(PlayerCommand::DeclareWar {
                                            target_realm: t.id,
                                            war_type: app.target_picker_state.war_type,
                                            target_town: t.capital_town,
                                        });
                                    }
                                });
                            });
                        }
                    }

                    TargetPickerKind::SendEnvoy => {
                        ui.horizontal(|ui| {
                            ui.label("Pact:");
                            for pk in [
                                PactKind::Alliance,
                                PactKind::NonAggression,
                                PactKind::DefensivePact,
                                PactKind::TradeCharter,
                                PactKind::Federation,
                            ] {
                                if theme::tab_button(ui, &format!("{:?}", pk), app.target_picker_state.pact_kind == pk) {
                                    app.target_picker_state.pact_kind = pk;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        let my_top = titles::primary_title(&app.world, actor_id).map(|p| titles::top_liege(&app.world, p));
                        for t in &app.world.titles {
                            if t.dissolved_year.is_some() || t.de_facto_liege.is_some() || Some(t.id) == my_top {
                                continue;
                            }
                            // Filter out undiscovered realms
                            if let Some(cap_id) = t.capital_town {
                                if let Some(cap) = app.world.town(cap_id) {
                                    let rid = app.world.tile(cap.center.0, cap.center.1).region_id;
                                    if app.world.regions.get(rid.index()).is_some_and(|r| r.discovered_year.is_none()) {
                                        continue;
                                    }
                                }
                            }
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&t.name).strong());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(theme::gold_button("Send Envoy", false)).clicked() {
                                        pending_cmd = Some(PlayerCommand::SendEnvoy {
                                            target_realm: t.id,
                                            pact_kind: app.target_picker_state.pact_kind,
                                        });
                                    }
                                });
                            });
                        }
                    }

                    TargetPickerKind::RealmLaws => {
                        let Some(primary) = titles::primary_title(&app.world, actor_id) else {
                            ui.label("You must hold a title to enact realm laws.");
                            return;
                        };
                        let realm_id = titles::top_liege(&app.world, primary);
                        if let Some(t) = app.world.title(realm_id).cloned() {
                            ui.label(RichText::new(format!("Enacting Laws for {}", t.name)).color(theme::GOLD_BRIGHT).strong());
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label("Taxation:");
                                for lv in [ObligationLevel::Low, ObligationLevel::Normal, ObligationLevel::High] {
                                    if theme::tab_button(ui, lv.label(), app.target_picker_state.tax_law == lv) {
                                        app.target_picker_state.tax_law = lv;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Levies:");
                                for lv in [ObligationLevel::Low, ObligationLevel::Normal, ObligationLevel::High] {
                                    if theme::tab_button(ui, lv.label(), app.target_picker_state.levy_law == lv) {
                                        app.target_picker_state.levy_law = lv;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Crown Authority:");
                                for au in [AuthorityLevel::Low, AuthorityLevel::Medium, AuthorityLevel::High] {
                                    if theme::tab_button(ui, &format!("{:?}", au), app.target_picker_state.authority == au) {
                                        app.target_picker_state.authority = au;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Succession:");
                                for sl in [
                                    SuccessionLaw::Primogeniture,
                                    SuccessionLaw::Partition,
                                    SuccessionLaw::FeudalElective,
                                    SuccessionLaw::Tanistry,
                                ] {
                                    if theme::tab_button(ui, sl.label(), app.target_picker_state.succession == sl) {
                                        app.target_picker_state.succession = sl;
                                    }
                                }
                            });
                            ui.checkbox(&mut app.target_picker_state.zealous_policy, "Zealous Religious Policy (favours clergy & conversion)");
                            ui.add_space(6.0);
                            if ui.add(theme::gold_button("Enact Realm Laws", true)).clicked() {
                                pending_cmd = Some(PlayerCommand::SetRealmLaws {
                                    realm_id,
                                    tax: Some(app.target_picker_state.tax_law),
                                    levy: Some(app.target_picker_state.levy_law),
                                    authority: Some(app.target_picker_state.authority),
                                    succession: Some(app.target_picker_state.succession),
                                    zealous_policy: Some(app.target_picker_state.zealous_policy),
                                });
                            }
                            if let Some(cap) = t.capital_town {
                                let q = app.world.town(cap).is_some_and(|ct| ct.gates_quarantined);
                                ui.separator();
                                if ui
                                    .button(if q { "Lift Capital Gate Quarantine" } else { "Quarantine Capital Gates & Port" })
                                    .clicked()
                                {
                                    pending_cmd = Some(PlayerCommand::ToggleQuarantine {
                                        town_id: cap,
                                        quarantined: !q,
                                    });
                                }
                            }
                        }
                    }

                    TargetPickerKind::VassalCharter => {
                        let home = app.world.person(actor_id).map(|p| p.home_town);
                        ui.label(RichText::new("Select 2+ towns and a noble recipient to create & grant a De Jure Duchy:").size(12.0));
                        let my_top = titles::primary_title(&app.world, actor_id).map(|p| titles::top_liege(&app.world, p));
                        for t in &app.world.towns {
                            if t.alive && Some(titles::top_liege(&app.world, t.barony_title)) == my_top {
                                let mut picked = app.target_picker_state.selected_vassal_towns.contains(&t.id);
                                if ui.checkbox(&mut picked, &t.name).changed() {
                                    if picked {
                                        app.target_picker_state.selected_vassal_towns.insert(t.id);
                                    } else {
                                        app.target_picker_state.selected_vassal_towns.remove(&t.id);
                                    }
                                }
                            }
                        }
                        ui.separator();
                        ui.label(RichText::new("Pick Recipient:").strong());
                        let candidates: Vec<PersonId> = app
                            .world
                            .people
                            .iter()
                            .filter(|p| p.alive && p.age >= 16 && p.id != actor_id && Some(p.home_town) == home)
                            .take(15)
                            .map(|p| p.id)
                            .collect();
                        for cid in candidates {
                            ui.horizontal(|ui| {
                                ui.label(app.world.full_name(cid));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Grant Duchy").clicked() {
                                        let towns: Vec<TownId> = app.target_picker_state.selected_vassal_towns.iter().copied().collect();
                                        pending_cmd = Some(PlayerCommand::CreateAndGrantDuchy {
                                            towns,
                                            recipient: cid,
                                        });
                                    }
                                    if ui.button("Modify Contract").clicked() {
                                        pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                            target: cid,
                                            kind: InteractionKind::ModifyFeudalContract,
                                            use_hook: None,
                                        });
                                    }
                                });
                            });
                        }
                    }

                    TargetPickerKind::CouncilAndResearch => {
                        let Some(home_id) = app.world.person(actor_id).map(|p| p.home_town) else { return };
                        if let Some(town) = app.world.town(home_id).cloned() {
                            ui.label(RichText::new(format!("Launch Communal Great Work in {}", town.name)).color(theme::GOLD_BRIGHT).strong());
                            ui.horizontal_wrapped(|ui| {
                                for gw in [
                                    GreatWorkKind::DrainMarsh,
                                    GreatWorkKind::ClearAncientRuins,
                                    GreatWorkKind::DeepCistern,
                                    GreatWorkKind::GrandMonument,
                                    GreatWorkKind::GreatCathedral,
                                    GreatWorkKind::GreatTollBridge,
                                ] {
                                    if ui.button(gw.label()).clicked() {
                                        pending_cmd = Some(PlayerCommand::StartGreatWork {
                                            town_id: home_id,
                                            kind: gw,
                                        });
                                    }
                                }
                            });
                            ui.separator();
                            ui.label(RichText::new("Set Research Focus:").color(theme::GOLD).strong());
                            for tech in TechId::ALL.iter().copied().filter(|t| !town.known_techs.contains(t)).take(12) {
                                ui.horizontal(|ui| {
                                    ui.label(format!("{} ({})", tech.label(), tech.era().roman()));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("Focus").clicked() {
                                            pending_cmd = Some(PlayerCommand::SetResearchFocus {
                                                town_id: home_id,
                                                tech,
                                            });
                                        }
                                    });
                                });
                            }
                        }
                    }

                    TargetPickerKind::WarDirective => {
                        let Some(primary) = titles::primary_title(&app.world, actor_id) else { return };
                        let realm_id = titles::top_liege(&app.world, primary);
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(theme::gold_button("Auto Campaign", false)).clicked() {
                                pending_cmd = Some(PlayerCommand::SetWarDirective {
                                    realm_id,
                                    directive: WarDirective::Auto,
                                });
                            }
                            if ui.add(theme::gold_button("Defend Capital", false)).clicked() {
                                pending_cmd = Some(PlayerCommand::SetWarDirective {
                                    realm_id,
                                    directive: WarDirective::DefendCapital,
                                });
                            }
                            if ui.add(theme::gold_button("Lead Host Personally", false)).clicked() {
                                pending_cmd = Some(PlayerCommand::SetWarDirective {
                                    realm_id,
                                    directive: WarDirective::LeadHostPersonally,
                                });
                            }
                        });
                        ui.separator();
                        for t in app.world.towns.iter().filter(|t| t.alive) {
                            ui.horizontal(|ui| {
                                ui.label(&t.name);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if t.has_ocean_access && ui.small_button("Blockade").clicked() {
                                        pending_cmd = Some(PlayerCommand::SetWarDirective {
                                            realm_id,
                                            directive: WarDirective::BlockadePort(t.id),
                                        });
                                    }
                                    if ui.small_button("Relieve").clicked() {
                                        pending_cmd = Some(PlayerCommand::SetWarDirective {
                                            realm_id,
                                            directive: WarDirective::RelieveTown(t.id),
                                        });
                                    }
                                    if ui.small_button("Besiege").clicked() {
                                        pending_cmd = Some(PlayerCommand::SetWarDirective {
                                            realm_id,
                                            directive: WarDirective::BesiegeTown(t.id),
                                        });
                                    }
                                });
                            });
                        }
                    }

                    TargetPickerKind::SwayOrBribe => {
                        draw_local_person_picker(app, ui, actor_id, |ui, pid| {
                            if ui.small_button("Sway").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::Sway,
                                    use_hook: None,
                                });
                            }
                            if ui.small_button("Gift Gold").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::GiftGold,
                                    use_hook: None,
                                });
                            }
                            if ui.small_button("Convert").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::DemandConversion,
                                    use_hook: None,
                                });
                            }
                        });
                    }

                    TargetPickerKind::PlotOrChallenge => {
                        draw_local_person_picker(app, ui, actor_id, |ui, pid| {
                            if ui.small_button("Pry Secret").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::PrySecret,
                                    use_hook: None,
                                });
                            }
                            if ui.small_button("Murder Plot").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::StartMurderScheme,
                                    use_hook: None,
                                });
                            }
                            if ui.small_button("Duel").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::ChallengeDuel,
                                    use_hook: None,
                                });
                            }
                        });
                    }

                    TargetPickerKind::SwearVengeance => {
                        let actor = app.world.person(actor_id).cloned();
                        draw_local_person_picker(app, ui, actor_id, |ui, pid| {
                            let already_sworn = actor
                                .as_ref()
                                .is_some_and(|a| a.relations.get(&pid) == Some(&RelationshipKind::SwornVengeance));
                            if already_sworn {
                                ui.label(RichText::new("Already Sworn").color(theme::BAD_RED).size(11.0));
                            } else if ui.small_button("Swear Vengeance").clicked() {
                                pending_cmd = Some(PlayerCommand::ExecuteInteraction {
                                    target: pid,
                                    kind: InteractionKind::SwearVengeance,
                                    use_hook: None,
                                });
                            }
                        });
                    }

                    TargetPickerKind::BuyOrUpgradeProperty => {
                        let Some(actor) = app.world.person(actor_id).cloned() else { return };
                        let mut allowed_towns: Vec<TownId> = vec![actor.home_town];
                        for &vt in &actor.visited_towns {
                            if !allowed_towns.contains(&vt) && app.world.town(vt).is_some_and(|t| t.alive) {
                                allowed_towns.push(vt);
                            }
                        }
                        let selected_town = app
                            .target_picker_state
                            .property_town_id
                            .filter(|t| allowed_towns.contains(t))
                            .unwrap_or(actor.home_town);
                        app.target_picker_state.property_town_id = Some(selected_town);

                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Town (visited only):").color(theme::TEXT_MUTED).size(11.5));
                            for tid in &allowed_towns {
                                let nm = app.world.town(*tid).map(|t| t.name.as_str()).unwrap_or("Town");
                                if theme::tab_button(ui, nm, *tid == selected_town) {
                                    app.target_picker_state.property_town_id = Some(*tid);
                                }
                            }
                        });
                        ui.label(
                            RichText::new(format!("Personal Purse: {}g", actor.wealth))
                                .color(theme::GOLD_BRIGHT)
                                .size(11.5),
                        );
                        ui.separator();

                        // 1. Commission New Property
                        ui.label(RichText::new("Commission New Property").color(theme::GOLD).strong());
                        let is_coastal = app.world.town(selected_town).is_some_and(|t| t.has_ocean_access);
                        for (kind, cost, yield_desc) in [
                            (BuildingKind::Dwelling, 35u32, "Housing & rent income"),
                            (BuildingKind::FarmPlot, 30, "Seasonal crops & food rent"),
                            (BuildingKind::Smithy, 65, "Tools, arms & guild profit"),
                            (BuildingKind::Weaver, 55, "Cloth & market trade profit"),
                            (BuildingKind::Windmill, 60, "Flour milling fee income"),
                            (BuildingKind::Tavern, 65, "Ale sales & tavern rumours"),
                            (BuildingKind::Market, 85, "Merchant stalls & tolls"),
                            (BuildingKind::Pasture, 45, "Livestock, wool & meat"),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("{} - {}g ({})", kind.label(), cost, yield_desc)).size(11.5));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let can_afford = actor.wealth >= cost;
                                    if ui.add_enabled(can_afford, theme::gold_button("Commission", false)).clicked() {
                                        pending_cmd = Some(PlayerCommand::BuyOrCommissionProperty {
                                            town_id: selected_town,
                                            kind,
                                            existing_property: None,
                                        });
                                    }
                                });
                            });
                        }
                        if is_coastal {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Personal Trade Cog Ship - 75g (Coastal sea trade profits)").size(11.5));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add_enabled(actor.wealth >= 75, theme::gold_button("Buy Ship", false)).clicked() {
                                        pending_cmd = Some(PlayerCommand::BuyPersonalTradeShip { town_id: selected_town });
                                    }
                                });
                            });
                        }

                        ui.separator();
                        // 2. Buy Existing Local Property
                        ui.label(RichText::new("Buy Existing Local Property").color(theme::GOLD).strong());
                        let local_for_sale: Vec<_> = app
                            .world
                            .properties
                            .iter()
                            .filter(|pr| pr.town_id == selected_town && pr.owner_id != Some(actor_id))
                            .take(12)
                            .cloned()
                            .collect();
                        if local_for_sale.is_empty() {
                            ui.label(RichText::new("No existing properties listed in this town.").color(theme::TEXT_MUTED).size(11.0));
                        } else {
                            for pr in local_for_sale {
                                let owner = pr.owner_id.map(|o| app.world.full_name(o)).unwrap_or_else(|| "Town Commons".to_string());
                                let btier = app.world.buildings.get(pr.building_id.index()).map(|b| b.tier).unwrap_or(1);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} T{} | {} | {}g | Rent {}g/s",
                                            pr.kind.label(), btier, owner, pr.estimated_value, pr.rent_per_season
                                        ))
                                        .size(11.0),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add_enabled(actor.wealth >= pr.estimated_value, egui::Button::new("Buy")).clicked() {
                                            pending_cmd = Some(PlayerCommand::BuyOrCommissionProperty {
                                                town_id: selected_town,
                                                kind: pr.kind,
                                                existing_property: Some(pr.id),
                                            });
                                        }
                                    });
                                });
                            }
                        }

                        ui.separator();
                        // 3. Upgrade Owned Property
                        ui.label(RichText::new("Your Properties in This Town").color(theme::GOLD).strong());
                        let owned: Vec<_> = app
                            .world
                            .properties
                            .iter()
                            .filter(|pr| pr.town_id == selected_town && pr.owner_id == Some(actor_id))
                            .cloned()
                            .collect();
                        if owned.is_empty() {
                            ui.label(RichText::new("You own no properties in this town yet.").color(theme::TEXT_MUTED).size(11.0));
                        } else {
                            for pr in owned {
                                let btier = app.world.buildings.get(pr.building_id.index()).map(|b| b.tier).unwrap_or(1);
                                ui.label(
                                    RichText::new(format!(
                                        "- {} T{} | Value {}g | Rent {}g/s | {} tenants",
                                        pr.kind.label(), btier, pr.estimated_value, pr.rent_per_season, pr.tenants.len()
                                    ))
                                    .size(11.0),
                                );
                            }
                        }
                    }

                    TargetPickerKind::DelveSiteOrRuin => {
                        ui.label(RichText::new("Discovered Mythic Sites of Power").color(theme::MYTHIC_CYAN).strong());
                        let mut any_site = false;
                        for s in app.world.mythic_sites.iter().filter(|s| s.discovered) {
                            any_site = true;
                            ui.horizontal(|ui| {
                                ui.label(s.kind.name());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(theme::gold_button("Delve", false)).clicked() {
                                        pending_cmd = Some(PlayerCommand::DelveSite { site_id: s.id });
                                    }
                                });
                            });
                        }
                        if !any_site {
                            ui.label(RichText::new("No mythic sites discovered yet.").color(theme::TEXT_MUTED).size(11.0));
                        }
                        ui.separator();
                        ui.label(RichText::new("Historical Ruins").color(theme::WARN_AMBER).strong());
                        if app.world.ruins.is_empty() {
                            ui.label(RichText::new("No fallen-city ruins exist yet.").color(theme::TEXT_MUTED).size(11.0));
                        }
                        for r in &app.world.ruins {
                            ui.horizontal(|ui| {
                                ui.label(format!("Ruins of {}", r.old_town_name));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(theme::gold_button("Delve Ruin", false)).clicked() {
                                        pending_cmd = Some(PlayerCommand::DelveRuin { ruin_id: r.id });
                                    }
                                });
                            });
                        }
                    }

                    TargetPickerKind::ConquestAdventure => {
                        for t in app.world.towns.iter().filter(|t| t.alive) {
                            ui.horizontal(|ui| {
                                ui.label(format!("{} ({})", t.name, t.stage.label()));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.add(theme::gold_button("Launch Adventure", false)).clicked() {
                                        pending_cmd = Some(PlayerCommand::LaunchConquestAdventure { target_town: t.id });
                                    }
                                });
                            });
                        }
                    }

                    TargetPickerKind::LifePathSelect => {
                        let home_town = app.world.person(actor_id).map(|p| p.home_town);
                        let current = app.world.person(actor_id).and_then(|p| p.life_path.clone());
                        if let Some(lp) = current {
                            theme::section_card(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Active: {}, step {} of {} - Next: {}",
                                        lp.kind.label(),
                                        lp.step.clamp(1, LIFE_PATH_TOTAL_STEPS),
                                        LIFE_PATH_TOTAL_STEPS,
                                        lp.kind.step_objective(lp.step)
                                    ))
                                    .color(theme::GOLD_BRIGHT),
                                );
                                if let Some(ht) = home_town {
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        match lp.kind {
                                            LifePathKind::CraftAndMerchant => {
                                                if ui.add(theme::gold_button("Commission / Buy Property", false)).clicked() {
                                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::BuyOrUpgradeProperty);
                                                }
                                                if ui.button("Buy Trade Cog (75g)").clicked() {
                                                    pending_cmd = Some(PlayerCommand::BuyPersonalTradeShip { town_id: ht });
                                                }
                                                if ui.button("Buy Mayor Charter / Ennoble").clicked() {
                                                    pending_cmd = Some(PlayerCommand::BuyMayorCharterOrEnnoblement { town_id: ht });
                                                }
                                            }
                                            LifePathKind::SwordAndAdventurer => {
                                                if ui.add(theme::gold_button("Enlist in Watch / Company", false)).clicked() {
                                                    pending_cmd = Some(PlayerCommand::EnlistInWatchOrCompany { town_id: ht });
                                                }
                                                if ui.button("Found Adventurer Band").clicked() {
                                                    pending_cmd = Some(PlayerCommand::FoundAdventurerOrMercBand { kind: CampKind::AdventurerBand });
                                                }
                                                if ui.button("Found Mercenary Company").clicked() {
                                                    pending_cmd = Some(PlayerCommand::FoundAdventurerOrMercBand { kind: CampKind::MercenaryCompany });
                                                }
                                                if ui.button("Delve Site / Ruin").clicked() {
                                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                                }
                                            }
                                            LifePathKind::Faith => {
                                                if ui.add(theme::gold_button("Go on Pilgrimage", false)).clicked() {
                                                    let target = app.world.towns.iter().find(|t| t.alive && t.id != ht).map(|t| t.id).unwrap_or(ht);
                                                    pending_cmd = Some(PlayerCommand::GoOnPilgrimage { target_town: target });
                                                }
                                                if ui.button("Tend Plague / Preach").clicked() {
                                                    pending_cmd = Some(PlayerCommand::TendPlagueOrPreach { town_id: ht });
                                                }
                                                if ui.button("Found / Join Order").clicked() {
                                                    pending_cmd = Some(PlayerCommand::FoundOrJoinOrder { town_id: ht });
                                                }
                                            }
                                            LifePathKind::Shadow => {
                                                if ui.add(theme::gold_button("Plot / Pry Secret", false)).clicked() {
                                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::PlotOrChallenge);
                                                }
                                                if ui.button("Sway / Bribe").clicked() {
                                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwayOrBribe);
                                                }
                                            }
                                        }
                                    });
                                }
                            });
                            ui.separator();
                        }
                        for lp in [
                            LifePathKind::CraftAndMerchant,
                            LifePathKind::SwordAndAdventurer,
                            LifePathKind::Shadow,
                            LifePathKind::Faith,
                        ] {
                            theme::card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(lp.label()).color(theme::GOLD).strong());
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(theme::gold_button("Embark", false)).clicked() {
                                            pending_cmd = Some(PlayerCommand::SelectLifePath(lp));
                                        }
                                    });
                                });
                                ui.label(RichText::new(format!("Step 1 of 5: {}", lp.step_objective(1))).color(theme::TEXT_MUTED).size(11.0));
                            });
                            ui.add_space(4.0);
                        }
                    }

                    TargetPickerKind::SignatureOrders => {
                        let towns: Vec<(TownId, String)> = app
                            .world
                            .towns
                            .iter()
                            .filter(|t| t.alive)
                            .map(|t| (t.id, t.name.clone()))
                            .collect();
                        let sel_town = app
                            .target_picker_state
                            .signature_target_town
                            .or_else(|| towns.first().map(|(id, _)| *id));
                        app.target_picker_state.signature_target_town = sel_town;

                        ui.horizontal(|ui| {
                            ui.label("Target Town:");
                            let cur_nm = sel_town
                                .and_then(|tid| app.world.town(tid))
                                .map(|t| t.name.as_str())
                                .unwrap_or("None");
                            egui::ComboBox::from_id_salt("sig_order_town_combo")
                                .selected_text(cur_nm)
                                .show_ui(ui, |ui| {
                                    for (tid, nm) in &towns {
                                        ui.selectable_value(&mut app.target_picker_state.signature_target_town, Some(*tid), nm);
                                    }
                                });
                        });
                        ui.separator();

                        for order in SignatureOrderKind::ALL {
                            let (cost, desc) = match order {
                                SignatureOrderKind::SenateElectionBribe => (80, "Bribe electors to boost realm legitimacy and opinion."),
                                SignatureOrderKind::CharterTradeEnclave => (100, "Charter a trade enclave & dispatch a caravan to target town."),
                                SignatureOrderKind::HirePrivateers => (110, "Commission a Corsair Raider to harass rival shipping."),
                                SignatureOrderKind::ClanRaidingExpedition => (75, "Launch a raiding party against target town."),
                                SignatureOrderKind::HonorDuelLeadership => (25, "Challenge a rival to a public Honor Duel."),
                                SignatureOrderKind::ExcommunicateRuler => (90, "Denounce a rival ruler, damaging legitimacy & clergy opinion."),
                                SignatureOrderKind::SponsorMissionaryVoyage => (85, "Send a missionary expedition to spread your faith."),
                            };
                            theme::card_frame().show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{} ({}g)", order.label(), cost)).color(theme::GOLD_BRIGHT).strong().size(12.0));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(theme::gold_button("Issue Order", false)).clicked() {
                                            pending_cmd = Some(PlayerCommand::SignatureRealmOrder {
                                                order,
                                                target_town: app.target_picker_state.signature_target_town,
                                                target_person: app.target_picker_state.signature_target_person,
                                            });
                                        }
                                    });
                                });
                                ui.label(RichText::new(desc).color(theme::TEXT_MUTED).size(11.0));
                            });
                            ui.add_space(3.0);
                        }
                    }

                    TargetPickerKind::FoundColonyOrOutpost => {
                        let home_id = app.world.person(actor_id).map(|p| p.home_town);
                        let (inland_sites, overseas_sites) = home_id
                            .and_then(|tid| app.world.town(tid))
                            .map(|t| (t.charted_inland_sites.clone(), t.charted_colony_sites.clone()))
                            .unwrap_or_default();

                        ui.label(RichText::new("Charted Inland Outpost & Colony Sites").color(theme::GOLD_BRIGHT).strong());
                        if inland_sites.is_empty() {
                            ui.label(RichText::new("No inland sites charted yet. Dispatch scouts or wait for explorers.").color(theme::TEXT_MUTED).size(11.0));
                            ui.horizontal(|ui| {
                                if ui.add(theme::gold_button("Dispatch Overcrowded Colony", false)).clicked() {
                                    pending_cmd = Some(PlayerCommand::FoundFrontierTown {
                                        origin: FoundingOrigin::OvercrowdedColony,
                                    });
                                }
                            });
                        } else {
                            for (sx, sy, origin) in inland_sites {
                                ui.horizontal(|ui| {
                                    ui.label(format!("({}, {}) - {}", sx, sy, origin.label()));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(theme::gold_button("Send Settlers", false)).clicked() {
                                            pending_cmd = Some(PlayerCommand::FoundInlandColony {
                                                site: (sx, sy),
                                                origin,
                                            });
                                        }
                                    });
                                });
                            }
                        }

                        ui.separator();
                        ui.label(RichText::new("Charted Overseas Colony Sites").color(theme::MYTHIC_CYAN).strong());
                        if overseas_sites.is_empty() {
                            ui.label(RichText::new("No overseas colony sites charted yet (requires Era II & Shipbuilding).").color(theme::TEXT_MUTED).size(11.0));
                        } else {
                            for (sx, sy) in overseas_sites {
                                ui.horizontal(|ui| {
                                    ui.label(format!("({}, {}) - Overseas Colony", sx, sy));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.add(theme::gold_button("Launch Voyage", false)).clicked() {
                                            pending_cmd = Some(PlayerCommand::FoundInlandColony {
                                                site: (sx, sy),
                                                origin: FoundingOrigin::OverseasColony,
                                            });
                                        }
                                    });
                                });
                            }
                        }
                    }

                    TargetPickerKind::CultureAction => {
                        let my_cult = app.world.person(actor_id).map(|p| p.culture_id);
                        for c in &app.world.cultures {
                            if Some(c.id) == my_cult {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&c.name).strong());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Form Hybrid").clicked() {
                                        pending_cmd = Some(PlayerCommand::FormHybridCulture { target_culture: c.id });
                                    }
                                    if ui.small_button("Promote Acceptance").clicked() {
                                        pending_cmd = Some(PlayerCommand::PromoteCulturalAcceptance { target_culture: c.id });
                                    }
                                });
                            });
                        }
                    }
                });

            ui.separator();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });

    if let Some(cmd) = pending_cmd {
        app.execute_cmd(cmd);
        app.active_modal = ActiveModal::None;
    } else if close {
        app.active_modal = ActiveModal::None;
    }
}

fn draw_local_person_picker(
    app: &GenesisApp,
    ui: &mut egui::Ui,
    actor_id: PersonId,
    mut buttons: impl FnMut(&mut egui::Ui, PersonId),
) {
    let home = app.world.person(actor_id).map(|p| p.home_town);
    let mut list: Vec<PersonId> = app
        .world
        .people
        .iter()
        .filter(|p| p.alive && p.age >= 16 && p.id != actor_id && (Some(p.home_town) == home || titles::is_sitting_ruler(&app.world, p.id)))
        .map(|p| p.id)
        .take(30)
        .collect();
    list.sort_by_key(|&pid| std::cmp::Reverse(app.world.person(pid).map(|p| p.prestige).unwrap_or(0)));

    for pid in list {
        let nm = app.world.full_name(pid);
        let town = app
            .world
            .person(pid)
            .and_then(|p| app.world.town(p.home_town))
            .map(|t| t.name.as_str())
            .unwrap_or("");
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} ({})", nm, town)).size(12.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                buttons(ui, pid);
            });
        });
    }
}

// ============================================================================
// 5. DILEMMA CARD MODAL & SUCCESSION HANDOFF MODAL (Highest Priority!)
// ============================================================================

pub fn draw_dilemma_card(app: &mut GenesisApp, ctx: &egui::Context) {
    let Some(card) = app.world.pending_dilemma.clone() else {
        return;
    };

    draw_backdrop(ctx, "dilemma_backdrop");

    let mut chosen: Option<String> = None;

    egui::Window::new("dilemma_card_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(540.0, 400.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ui.label(RichText::new(&card.title).color(theme::GOLD_BRIGHT).strong().size(18.0));
            ui.label(
                RichText::new(format!("Decision for {}", app.world.full_name(card.person_id)))
                    .color(theme::TEXT_MUTED)
                    .size(11.5),
            );
            ui.separator();

            ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                ui.label(RichText::new(&card.body).color(theme::TEXT_PRIMARY).size(13.0));
            });

            ui.add_space(10.0);
            ui.separator();

            for ch in &card.choices {
                egui::Frame::NONE
                    .fill(theme::BG_CARD)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_GOLD))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(theme::gold_button(&ch.label, false))
                                .clicked()
                            {
                                chosen = Some(ch.id.clone());
                            }
                            // Non-breaking matched [±X Stress: Trait] badge!
                            if ch.stress_delta != 0 {
                                let col = if ch.stress_delta > 0 { theme::BAD_RED } else { theme::GOOD_GREEN };
                                let badge = match &ch.stress_trait_label {
                                    Some(tl) => format!("[{:+} Stress: {}]", ch.stress_delta, tl),
                                    None => format!("[{:+} Stress]", ch.stress_delta),
                                };
                                ui.label(RichText::new(badge).color(col).strong().size(11.5));
                            }
                            if ch.gold_delta != 0 {
                                let col = if ch.gold_delta > 0 { theme::GOLD_BRIGHT } else { theme::WARN_AMBER };
                                ui.label(RichText::new(format!("[{:+}g]", ch.gold_delta)).color(col).size(11.5));
                            }
                        });
                        if !ch.description.is_empty() {
                            ui.label(RichText::new(&ch.description).color(theme::TEXT_MUTED).size(11.5));
                        }
                    });
                ui.add_space(5.0);
            }
        });

    if let Some(choice_id) = chosen {
        app.execute_cmd(PlayerCommand::ResolveDilemma {
            dilemma_id: card.id,
            choice_id,
        });
    }
}

pub fn draw_succession_handoff(app: &mut GenesisApp, ctx: &egui::Context) {
    let Some(handoff) = app.world.pending_handoff.clone() else {
        return;
    };

    draw_backdrop(ctx, "handoff_backdrop");

    let mut chosen_next: Option<Option<PersonId>> = None;

    egui::Window::new("succession_handoff_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(540.0, 440.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ui.label(
                RichText::new(format!("In Memoriam - {}", handoff.deceased_name))
                    .color(theme::GOLD_BRIGHT)
                    .strong()
                    .size(19.0),
            );
            ui.label(
                RichText::new(format!(
                    "Lived {} | {}",
                    text::plural(handoff.years_lived as usize, "year", "years"),
                    handoff.cause.label()
                ))
                .color(theme::TEXT_MUTED)
                .size(12.0),
            );
            ui.separator();

            theme::section_card(ui, |ui| {
                ui.label(RichText::new(&handoff.epitaph).italics().color(theme::TEXT_PRIMARY).size(13.0));
            });

            if let Some(heir_id) = handoff.primary_heir {
                let heir_name = app.world.full_name(heir_id);
                if ui
                    .add(
                        theme::gold_button(format!("Continue as Heir: {}", heir_name), true)
                            .min_size(Vec2::new(ui.available_width(), 32.0)),
                    )
                    .clicked()
                {
                    chosen_next = Some(Some(heir_id));
                }
                ui.add_space(6.0);
            }

            ui.label(RichText::new("Or choose another living member of the House:").color(theme::TEXT_MUTED).size(11.5));
            ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                for cand in &handoff.candidates {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} (Age {} | {})", cand.name, cand.age, cand.relation)).size(12.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Inhabit").clicked() {
                                chosen_next = Some(Some(cand.person_id));
                            }
                        });
                    });
                }
            });

            ui.separator();
            if ui
                .add(
                    egui::Button::new(RichText::new("Ascend to God Mode").color(theme::GOLD_BRIGHT).strong())
                        .min_size(Vec2::new(ui.available_width(), 28.0)),
                )
                .clicked()
            {
                chosen_next = Some(None);
            }
        });

    if let Some(next_person) = chosen_next {
        app.execute_cmd(PlayerCommand::CompleteSuccessionHandoff { next_person });
        if let Some(pid) = next_person {
            app.follow_person = Some(pid);
            app.select_person(pid, true);
        } else {
            app.follow_person = None;
        }
    }
}

// ============================================================================
// 6. SAVE / LOAD MODAL (Local .json / .bin + GENESIS1: Portable Code + Autosave)
// ============================================================================

fn draw_save_load_modal(app: &mut GenesisApp, ctx: &egui::Context) {
    let mut close = false;
    let mut loaded_world: Option<SimWorld> = None;

    egui::Window::new("save_load_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(580.0, 500.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            let sub = format!(
                "Year {} {} | {} | Hash {:016x}",
                app.world.clock.year,
                app.world.clock.season.label(),
                app.world.preset.label(),
                app.world.state_hash()
            );
            if modal_header(ui, "Save & Load World", Some(&sub)) {
                close = true;
            }

            if let Some((ok, msg)) = &app.save_state.status_msg {
                ui.label(
                    RichText::new(msg)
                        .color(if *ok { theme::GOOD_GREEN } else { theme::BAD_RED })
                        .size(12.0),
                );
                ui.add_space(4.0);
            }

            // Local file save
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Save to Local Disk (saves/)").color(theme::GOLD).strong());
                ui.horizontal(|ui| {
                    if app.save_state.save_name.is_empty() {
                        app.save_state.save_name = format!("year_{}", app.world.clock.year);
                    }
                    ui.add(egui::TextEdit::singleline(&mut app.save_state.save_name).desired_width(220.0));
                    if ui.add(theme::gold_button("Save .bin", true)).clicked() {
                        let clean = sanitize_filename(&app.save_state.save_name);
                        let _ = std::fs::create_dir_all(SAVES_DIR);
                        let path = PathBuf::from(SAVES_DIR).join(format!("{}.bin", clean));
                        match app.world.to_binary_save().and_then(|b| std::fs::write(&path, b).map_err(|e| genesis_sim::SaveError { message: e.to_string() })) {
                            Ok(()) => app.save_state.status_msg = Some((true, format!("Saved binary world to {}", path.display()))),
                            Err(e) => app.save_state.status_msg = Some((false, e.message)),
                        }
                    }
                    if ui.add(theme::gold_button("Save .json", false)).clicked() {
                        let clean = sanitize_filename(&app.save_state.save_name);
                        let _ = std::fs::create_dir_all(SAVES_DIR);
                        let path = PathBuf::from(SAVES_DIR).join(format!("{}.json", clean));
                        match app.world.to_json_save().and_then(|s| std::fs::write(&path, s).map_err(|e| genesis_sim::SaveError { message: e.to_string() })) {
                            Ok(()) => app.save_state.status_msg = Some((true, format!("Saved JSON world to {}", path.display()))),
                            Err(e) => app.save_state.status_msg = Some((false, e.message)),
                        }
                    }
                });
            });

            // Existing files in saves/ + Autosave
            theme::section_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Saved Worlds").color(theme::GOLD).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let auto_path = Path::new(SAVES_DIR).join("autosave.bin");
                        if auto_path.exists() && ui.add(theme::gold_button("Reload Autosave", false)).clicked() {
                            match std::fs::read(&auto_path).map_err(|e| e.to_string()).and_then(|b| SimWorld::from_binary_save(&b).map_err(|e| e.message)) {
                                Ok(w) => loaded_world = Some(w),
                                Err(e) => app.save_state.status_msg = Some((false, e)),
                            }
                        }
                    });
                });
                ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                    let mut files: Vec<PathBuf> = std::fs::read_dir(SAVES_DIR)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.ok().map(|x| x.path()))
                        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("bin" | "json")))
                        .collect();
                    files.sort();
                    if files.is_empty() {
                        ui.label(RichText::new("No save files in saves/ yet.").color(theme::TEXT_MUTED).size(11.5));
                    } else {
                        for path in files {
                            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("save").to_string();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&fname).size(12.0));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Delete").clicked() {
                                        let _ = std::fs::remove_file(&path);
                                    }
                                    if ui.small_button("Load").clicked() {
                                        let res = if fname.ends_with(".bin") {
                                            std::fs::read(&path)
                                                .map_err(|e| e.to_string())
                                                .and_then(|b| SimWorld::from_binary_save(&b).map_err(|e| e.message))
                                        } else {
                                            std::fs::read_to_string(&path)
                                                .map_err(|e| e.to_string())
                                                .and_then(|s| SimWorld::from_json_save(&s).map_err(|e| e.message))
                                        };
                                        match res {
                                            Ok(w) => loaded_world = Some(w),
                                            Err(e) => app.save_state.status_msg = Some((false, e)),
                                        }
                                    }
                                });
                            });
                        }
                    }
                });
            });

            // Portable Code (GENESIS1:...) & JSON Clipboard Import/Export
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Portable Save Code (GENESIS1: or JSON)").color(theme::GOLD).strong());
                ui.horizontal(|ui| {
                    if ui.button("Export GENESIS1: Code").clicked() {
                        match app.world.to_portable_code() {
                            Ok(code) => {
                                ctx.copy_text(code.clone());
                                app.save_state.clipboard_code = code;
                                app.save_state.status_msg = Some((true, "Copied GENESIS1: portable save code to clipboard!".to_string()));
                            }
                            Err(e) => app.save_state.status_msg = Some((false, e.message)),
                        }
                    }
                    if ui.button("Export JSON").clicked() {
                        match app.world.to_json_save() {
                            Ok(js) => {
                                ctx.copy_text(js.clone());
                                app.save_state.clipboard_code = js;
                                app.save_state.status_msg = Some((true, "Copied full JSON save to clipboard!".to_string()));
                            }
                            Err(e) => app.save_state.status_msg = Some((false, e.message)),
                        }
                    }
                    if ui.add(theme::gold_button("Load Pasted Code / JSON", true)).clicked() {
                        let raw = app.save_state.clipboard_code.trim();
                        let res = if raw.starts_with("GENESIS1:") {
                            SimWorld::from_portable_code(raw)
                        } else {
                            SimWorld::from_json_save(raw)
                        };
                        match res {
                            Ok(w) => loaded_world = Some(w),
                            Err(e) => app.save_state.status_msg = Some((false, e.message)),
                        }
                    }
                });
                ScrollArea::vertical().max_height(80.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut app.save_state.clipboard_code)
                            .desired_width(ui.available_width())
                            .hint_text("Paste a GENESIS1:... code or JSON save here..."),
                    );
                });
            });
        });

    if let Some(world) = loaded_world {
        let preset_lbl = world.preset.label();
        let yr = world.clock.year;
        app.world = world;
        app.portrait_cache.clear();
        app.selection = crate::app::Selection::None;
        app.follow_person = app.world.inhabited_person;
        app.active_modal = ActiveModal::None;
        app.push_toast(true, format!("Loaded {} (Year {}).", preset_lbl, yr));
    } else if close {
        app.active_modal = ActiveModal::None;
    }
}

fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(40)
        .collect();
    if cleaned.is_empty() {
        "genesis_save".to_string()
    } else {
        cleaned
    }
}

// ============================================================================
// 7. NEW WORLD DIALOG (WorldSize, MysticismMode, 11 Presets) + CONFIRMATION MODAL
// ============================================================================

fn draw_new_world_modal(app: &mut GenesisApp, ctx: &egui::Context) {
    let mut close = false;
    let mut proceed_confirm = false;

    egui::Window::new("new_world_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(660.0, 560.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            if modal_header(ui, "Create New World", Some("6 Eras & 41 Techs (Year 1 to 1000+) | World Size, Mysticism, Geography & Seed")) {
                close = true;
            }

            // WorldSize selector (Grand 224x160 default / Standard 160x112 / Small 128x96)
            theme::section_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Map Size:").color(theme::GOLD).strong());
                    for sz in WorldSize::ALL {
                        if theme::tab_button(ui, sz.label(), app.new_world_state.map_size == sz) {
                            app.new_world_state.map_size = sz;
                            app.new_world_state.starting_camps = sz.default_starting_camps();
                        }
                    }
                });

                ui.add_space(4.0);
                // MysticismMode selector (Historical / Grounded default / High Mythic)
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Mysticism:").color(theme::GOLD).strong());
                    for mm in MysticismMode::ALL {
                        if theme::tab_button(ui, mm.label(), app.new_world_state.mysticism == mm) {
                            app.new_world_state.mysticism = mm;
                        }
                    }
                });
                ui.label(
                    RichText::new(app.new_world_state.mysticism.description())
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                );

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Seed:").color(theme::GOLD).strong());
                    ui.add(egui::TextEdit::singleline(&mut app.new_world_state.seed_text).desired_width(130.0));
                    if ui.button("Random Seed").clicked() {
                        let t = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.subsec_nanos() as u64 ^ (d.as_secs().wrapping_mul(2654435761)))
                            .unwrap_or(987_654);
                        app.new_world_state.seed_text = (t % 9_999_999).max(1).to_string();
                    }
                    ui.separator();
                    ui.label(RichText::new("Starting Bands:").color(theme::GOLD).strong());
                    ui.add(egui::Slider::new(&mut app.new_world_state.starting_camps, 2..=8));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Start Style:").color(theme::GOLD).strong());
                    if theme::tab_button(ui, "Wanderer Arrival (Towns 0)", app.new_world_state.wanderer_start) {
                        app.new_world_state.wanderer_start = true;
                    }
                    if theme::tab_button(ui, "Pre-Settled Hamlets", !app.new_world_state.wanderer_start) {
                        app.new_world_state.wanderer_start = false;
                    }
                });
            });

            // All 11 Geography Presets
            let scroll_h = (ui.available_height() - 44.0).max(160.0);
            ScrollArea::vertical().max_height(scroll_h).show(ui, |ui| {
                for preset in WorldPreset::ALL {
                    let sel = app.new_world_state.preset == preset;
                    let stroke = if sel { Stroke::new(1.5_f32, theme::GOLD_BRIGHT) } else { Stroke::new(1.0_f32, theme::BORDER) };
                    let fill = if sel { Color32::from_rgb(44, 48, 66) } else { theme::BG_PANEL };
                    let resp = egui::Frame::NONE
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(preset.label()).color(if sel { theme::GOLD_BRIGHT } else { theme::TEXT_PRIMARY }).strong().size(12.5));
                            ui.label(RichText::new(preset.description()).color(theme::TEXT_MUTED).size(11.0));
                        })
                        .response;
                    if resp.interact(Sense::click()).clicked() {
                        app.new_world_state.preset = preset;
                    }
                    ui.add_space(3.0);
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(theme::gold_button("Create World...", true)).clicked() {
                        proceed_confirm = true;
                    }
                });
            });
        });

    if proceed_confirm {
        app.active_modal = ActiveModal::NewWorldConfirm {
            seed: app.new_world_state.parsed_seed(),
            preset: app.new_world_state.preset,
            rules: app.new_world_state.build_rules(),
        };
    } else if close {
        app.active_modal = ActiveModal::None;
    }
}

fn draw_new_world_confirm_modal(
    app: &mut GenesisApp,
    ctx: &egui::Context,
    seed: u64,
    preset: WorldPreset,
    rules: WorldRules,
) {
    let mut back = false;
    let mut confirm = false;

    egui::Window::new("new_world_confirm_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(450.0, 210.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            ui.label(RichText::new("Confirm New World").color(theme::WARN_AMBER).strong().size(17.0));
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Abandon your active world (Year {}, Pop {}, {}) and generate a brand-new world?",
                    app.world.clock.year,
                    app.world.living_population(),
                    app.world.preset.label()
                ))
                .size(12.5),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "New World: {} | {} | {} | Seed {} | {} camps",
                    preset.label(),
                    rules.map_size.label(),
                    rules.mysticism.label(),
                    seed,
                    rules.resolved_starting_camps()
                ))
                .color(theme::GOLD_BRIGHT)
                .size(12.0),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if ui.button("Back / Cancel").clicked() {
                    back = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Confirm New World").color(Color32::WHITE).strong())
                                .fill(Color32::from_rgb(156, 48, 52))
                                .stroke(Stroke::new(1.0_f32, theme::BAD_RED)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                });
            });
        });

    if confirm {
        app.execute_cmd(PlayerCommand::NewWorldWithRules {
            seed,
            preset,
            rules,
        });
    } else if back {
        app.active_modal = ActiveModal::NewWorld;
    }
}

// ============================================================================
// 8. HELP & KEYBINDS MODAL
// ============================================================================

fn draw_help_modal(app: &mut GenesisApp, ctx: &egui::Context) {
    let mut close = false;

    egui::Window::new("help_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(540.0, 460.0))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            if modal_header(ui, "Genesis Controls & Guide", Some("Watchful God & Inhabit Any Soul")) {
                close = true;
            }

            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                theme::section_card(ui, |ui| {
                    ui.label(RichText::new("Camera & Map Controls").color(theme::GOLD).strong());
                    ui.label("• WASD / Arrow Keys / Left- or Middle-Drag: Pan map");
                    ui.label("• Scroll Wheel / Q & E: Smooth Semantic Zoom (Street <-> Town <-> Atlas)");
                    ui.label("• Click or Drag Minimap: Instant camera jump");
                    ui.label("• Click Villager / Town / Army / Mythic Site / Ruin: Open Inspector");
                });

                theme::section_card(ui, |ui| {
                    ui.label(RichText::new("Simulation & HUD Hotkeys").color(theme::GOLD).strong());
                    ui.label("• Space: Pause / Resume simulation");
                    ui.label("• 1 / 2 / 3 / 4 / 5: Set Speed (1x, 2x, 5x, 10x, 100x)");
                    ui.label("• B: Cycle all 6 Map Modes (Terrain, Realms, Peoples, Faiths, Trade, Unrest)");
                    ui.label("• M: Toggle Minimap | F: Toggle Fog of War | H: Hide/Show HUD");
                    ui.label("• C: Open Chronicle Timeline | Esc: Close modal / cancel brush / unfollow");
                });

                theme::section_card(ui, |ui| {
                    ui.label(RichText::new("God Mode & Inhabit Mode").color(theme::GOLD).strong());
                    ui.label("• God Mode: Arm any of the 12 Divine Powers on the bottom bar and click the map (Right-click/Esc cancels). Answer mortal Prayers for Divine Favour.");
                    ui.label("• Inhabit Any Soul: Click any living villager and press 'Inhabit' to step into their life - from penniless apprentice to emperor.");
                    ui.label("• Click-to-Walk (Inhabit): Toggle 'Walk' on the Inhabit strip or Shift+Click any land tile to walk your character directly there!");
                    ui.label("• Targeted Actions: While inhabiting someone, click any other NPC to open 'Actions on [Name]' with live Opinion, Acceptance %, Hooks, and Stress math.");
                });
            });
        });

    if close {
        app.active_modal = ActiveModal::None;
    }
}
