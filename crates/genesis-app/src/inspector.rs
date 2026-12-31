//! Docked Right Inspector (`350px` wide) with smooth vertical scrolling, crisp `X` close button,
//! left-anchored hover tooltips (zero right-edge clipping!), 5-tab Town Inspector, and 3-tab
//! Character Inspector with Targeted `Actions on [Name]` panel.

type LeftTooltip = Option<(Pos2, String, Vec<(String, Color32)>)>;

use crate::app::{CharTab, GenesisApp, Selection, TownTab};
use crate::theme;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use genesis_sim::{
    text, titles, ActivityMode, BannerShape, BuildingKind, CampId, ClothingStyle, CultureId, Era,
    FaithId, FaithOrganization, FaithPrecept, FieldMissionKind, Gender, GoodKind, GuildId,
    HeadwearStyle, HookStrength, LifePathProgress, OpinionBreakdown, Person, PersonId,
    PhoneticProfile, PinnedEntity, PlayerCommand, PlazaPropStyle, RelationshipKind, RuinId,
    SailStyle, SchemeId, SiteId, SocialRole, TechId, TownId, TownTask, WatchPin,
    LIFE_PATH_TOTAL_STEPS,
};
use std::collections::BTreeMap;

pub const INSPECTOR_WIDTH: f32 = 350.0;

pub fn draw_right_inspector(app: &mut GenesisApp, ctx: &egui::Context) {
    let sel = app.selection;
    if sel == Selection::None {
        return;
    }

    let mut left_tooltip: LeftTooltip = None;

    egui::SidePanel::right("right_inspector")
        .exact_width(INSPECTOR_WIDTH)
        .resizable(false)
        .frame(
            egui::Frame::NONE
                .fill(theme::BG_PRIMARY)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(Margin {
                    left: 10,
                    right: 10,
                    top: 8,
                    bottom: 8,
                }),
        )
        .show(ctx, |ui| match sel {
            Selection::Town(town_id) => draw_town_inspector(app, ctx, ui, town_id, &mut left_tooltip),
            Selection::Person(person_id) => {
                draw_character_inspector(app, ctx, ui, person_id, &mut left_tooltip)
            }
            Selection::Culture(culture_id) => draw_culture_inspector(app, ui, culture_id),
            Selection::Faith(faith_id) => draw_faith_inspector(app, ui, faith_id),
            Selection::Landmark(lm_id) => draw_landmark_inspector(app, ui, lm_id),
            Selection::MythicSite(site_id) => draw_mythic_site_inspector(app, ui, site_id),
            Selection::HistoricSite(hs_id) => draw_historic_site_inspector(app, ui, hs_id),
            Selection::Ruin(ruin_id) => draw_ruin_inspector(app, ui, ruin_id),
            Selection::Guild(gid) => draw_guild_inspector(app, ui, gid),
            Selection::Domicile(did) => draw_domicile_inspector(app, ui, did),
            Selection::SpyNetwork(snid) => draw_spy_network_inspector(app, ui, snid),
            Selection::Camp(cid) => draw_camp_inspector(app, ui, cid),
            Selection::TradePost(tpid) => draw_trade_post_inspector(app, ui, tpid),
            Selection::Scheme(sid) => draw_scheme_inspector(app, ui, sid),
            Selection::None => {}
        });

    // Left-anchored tooltip (strictly left of the right inspector so it NEVER clips off-screen!)
    if let Some((anchor_left, title, lines)) = left_tooltip {
        let screen = ctx.screen_rect();
        let tip_x = (screen.max.x - INSPECTOR_WIDTH - 10.0).max(260.0);
        let tip_y = anchor_left.y.clamp(44.0, (screen.max.y - 160.0).max(44.0));
        egui::Area::new(egui::Id::new("inspector_left_tooltip"))
            .order(Order::Tooltip)
            .interactable(false)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(Pos2::new(tip_x, tip_y))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(20, 24, 36, 250))
                    .stroke(Stroke::new(1.2_f32, theme::GOLD))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_max_width(250.0);
                        ui.label(RichText::new(title).color(theme::GOLD_BRIGHT).strong().size(12.0));
                        ui.separator();
                        for (txt, col) in lines {
                            ui.label(RichText::new(txt).color(col).size(11.5));
                        }
                    });
            });
    }
}

// ============================================================================
// 5-Tab Town Inspector (Overview, People, Politics, Tech, History)
// ============================================================================

fn draw_town_inspector(
    app: &mut GenesisApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    town_id: TownId,
    left_tooltip: &mut LeftTooltip,
) {
    let Some(town) = app.world.town(town_id).cloned() else {
        app.selection = Selection::None;
        return;
    };

    let pop = town
        .residents
        .iter()
        .filter(|&&pid| app.world.person(pid).is_some_and(|p| p.alive))
        .count();
    let top_realm_id = titles::top_liege(&app.world, town.barony_title);
    let top_realm_name = app
        .world
        .title(top_realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Independent".to_string());
    let total_food = town.granary_food
        + town.stockpiles[GoodKind::Grain as usize]
        + town.stockpiles[GoodKind::Bread as usize]
        + town.stockpiles[GoodKind::Fish as usize];
    let food_label = if total_food == 0 {
        "Starving"
    } else if total_food < (pop as u32 * 3) {
        "Lean"
    } else {
        "Fed"
    };

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(220.0);
            ui.label(
                RichText::new(&town.name)
                    .color(theme::TEXT_PRIMARY)
                    .strong()
                    .size(19.0),
            );
            let kind_lbl = if town.way_of_life_adopted_year.is_some() {
                town.way_of_life.label()
            } else {
                town.camp_label.as_str()
            };
            ui.label(
                RichText::new(format!(
                    "{} of {} ({}), {}, {}",
                    town.stage.label(),
                    pop,
                    kind_lbl,
                    food_label,
                    top_realm_name
                ))
                .color(theme::TEXT_MUTED)
                .size(11.5),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("X").strong().size(13.0))
                        .min_size(Vec2::new(24.0, 24.0)),
                )
                .clicked()
            {
                app.selection = Selection::None;
                return;
            }
            if ui
                .add_enabled(
                    !app.nav_forward.is_empty(),
                    egui::Button::new(RichText::new(">").strong().size(12.0))
                        .min_size(Vec2::new(22.0, 24.0)),
                )
                .on_hover_text("Inspector Forward")
                .clicked()
            {
                app.nav_go_forward();
            }
            if ui
                .add_enabled(
                    !app.nav_back.is_empty(),
                    egui::Button::new(RichText::new("<").strong().size(12.0))
                        .min_size(Vec2::new(22.0, 24.0)),
                )
                .on_hover_text("Inspector Back")
                .clicked()
            {
                app.nav_go_back();
            }
            let pinned = app.world.watch_pins.contains(&WatchPin::Town(town_id));
            if ui
                .add(theme::gold_button(if pinned { "★" } else { "☆" }, pinned).min_size(Vec2::new(24.0, 24.0)))
                .on_hover_text("Pin town to Watchlist")
                .clicked()
            {
                app.execute_cmd(PlayerCommand::ToggleWatchPin(WatchPin::Town(town_id)));
                let ent = PinnedEntity::Town(town_id);
                if app.world.watch_pins.contains(&WatchPin::Town(town_id)) {
                    app.world.pinned_entities.insert(ent);
                } else {
                    app.world.pinned_entities.remove(&ent);
                }
            }
            if ui
                .add(theme::gold_button("Go", false).min_size(Vec2::new(24.0, 24.0)))
                .on_hover_text("Center camera on town")
                .clicked()
            {
                app.focus_tile(town.center, Some(1.8));
            }
        });
    });

    ui.add_space(6.0);

    // 5-Tab Bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (tab, lbl) in [
            (TownTab::Overview, "Overview"),
            (TownTab::People, "People"),
            (TownTab::Politics, "Politics"),
            (TownTab::Tech, "Tech"),
            (TownTab::History, "History"),
        ] {
            if theme::tab_button(ui, lbl, app.town_tab == tab) {
                app.town_tab = tab;
            }
        }
    });
    ui.separator();

    // Smooth vertical ScrollArea (zero stuck pagination, zero right-edge clipping!)
    ScrollArea::vertical()
        .id_salt(("town_inspector_scroll", town_id.0, app.town_tab as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            match app.town_tab {
                TownTab::Overview => draw_town_overview(app, ui, &town, left_tooltip),
                TownTab::People => draw_town_people(app, ctx, ui, &town),
                TownTab::Politics => draw_town_politics(app, ui, &town),
                TownTab::Tech => draw_town_tech(app, ui, &town, left_tooltip),
                TownTab::History => draw_town_history(app, ui, &town),
            }
            ui.add_space(12.0);
        });
}

fn draw_town_overview(
    app: &mut GenesisApp,
    ui: &mut egui::Ui,
    town: &genesis_sim::Town,
    left_tooltip: &mut LeftTooltip,
) {
    // 1. Siege / Blockade Warning Card (if active)
    if town.under_siege.is_some() || town.blockaded_by.is_some() || town.in_riot || town.in_revolt {
        egui::Frame::NONE
            .fill(Color32::from_rgb(56, 26, 30))
            .stroke(Stroke::new(1.2_f32, theme::BAD_RED))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(war_id) = town.under_siege {
                    let siege_info = app
                        .world
                        .sieges
                        .iter()
                        .find(|s| s.town_id == town.id && s.war_id == war_id);
                    let prog = siege_info.map(|s| s.progress).unwrap_or(0);
                    let breach = siege_info.map(|s| s.breach_level).unwrap_or(0);
                    ui.label(
                        RichText::new(format!(
                            "UNDER SIEGE ({}% | Breach Lv {} | Siege stores: {} left)",
                            prog,
                            breach,
                            text::plural(town.siege_stores_days as usize, "day", "days")
                        ))
                        .color(theme::BAD_RED)
                        .strong()
                        .size(12.0),
                    );
                }
                if let Some(blk) = town.blockaded_by {
                    let bname = app
                        .world
                        .title(blk)
                        .map(|t| t.name.as_str())
                        .unwrap_or("Enemy Fleet");
                    ui.label(
                        RichText::new(format!("Harbour blockaded by {}", bname))
                            .color(theme::WARN_AMBER)
                            .size(11.5),
                    );
                }
                if town.in_revolt {
                    ui.label(RichText::new("Active Revolt in town!").color(theme::BAD_RED).size(11.5));
                } else if town.in_riot {
                    ui.label(RichText::new("Bread Riots erupting!").color(theme::WARN_AMBER).size(11.5));
                }
            });
        ui.add_space(4.0);
    }

    // 1b. Town Control, Exclave, Literacy, Former Names, Dormant Techs & Stacked Demographic Bar
    theme::section_card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let ctrl_col = if town.control >= 75 {
                theme::GOOD_GREEN
            } else if town.control >= 40 {
                theme::WARN_AMBER
            } else {
                theme::BAD_RED
            };
            ui.label(
                RichText::new(format!("Control: {}%", town.control))
                    .color(ctrl_col)
                    .strong()
                    .size(11.5),
            );
            ui.label(
                RichText::new(format!("Literacy: {}%", town.literacy_pct))
                    .color(theme::MYTHIC_CYAN)
                    .size(11.5),
            );
            ui.label(
                RichText::new(format!("Crowding: {}%", town.crowding_bp / 100))
                    .color(if town.crowding_bp >= 9_500 { theme::BAD_RED } else if town.crowding_bp >= 7_500 { theme::WARN_AMBER } else { theme::TEXT_MUTED })
                    .size(11.0),
            );
            if town.is_exclave {
                egui::Frame::NONE
                    .fill(Color32::from_rgb(80, 42, 24))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(5, 1))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("EXCLAVE")
                                .color(theme::WARN_AMBER)
                                .strong()
                                .size(10.0),
                        );
                    });
            }
        });
        if !town.former_names.is_empty() {
            let names: Vec<String> = town
                .former_names
                .iter()
                .map(|fnr| format!("{} (Y{})", fnr.name, fnr.renamed_year))
                .collect();
            ui.label(
                RichText::new(format!("Formerly: {}", names.join(", ")))
                    .color(theme::TEXT_MUTED)
                    .italics()
                    .size(10.5),
            );
        }
        if !town.dormant_techs.is_empty() {
            let dt: Vec<&str> = town.dormant_techs.iter().map(|t| t.label()).collect();
            ui.label(
                RichText::new(format!("Dormant Techs (unkept): {}", dt.join(", ")))
                    .color(theme::WARN_AMBER)
                    .size(10.5),
            );
        }
        ui.label(
            RichText::new(format!(
                "Wild Food Base: {} | Sustainable Food EMA: {}",
                town.wild_food_base, town.sustainable_food_ema
            ))
            .color(theme::TEXT_MUTED)
            .size(10.5),
        );
        ui.label(
            RichText::new(format!(
                "Pacification Dread: {}% | Rebel Org: {}% | Rebel War Chest: {}g",
                town.pacification_dread, town.rebel_organization, town.rebel_war_chest
            ))
            .color(if town.rebel_organization >= 50 {
                theme::BAD_RED
            } else if town.pacification_dread >= 40 {
                theme::WARN_AMBER
            } else {
                theme::TEXT_MUTED
            })
            .size(10.5),
        );
        if !town.last_unrest_breakdown.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new("Unrest / Revolt Drivers:").color(theme::WARN_AMBER).strong().size(10.5));
            for cause in town.last_unrest_breakdown.iter().take(4) {
                ui.label(RichText::new(format!("  • {}", cause)).color(theme::TEXT_PRIMARY).size(10.0));
            }
        }

        // Inline stacked demographic bar (Commoners / Burghers / Clergy / Nobles)
        let mut c_cnt = 0u32;
        let mut b_cnt = 0u32;
        let mut cl_cnt = 0u32;
        let mut n_cnt = 0u32;
        for &pid in &town.residents {
            if let Some(p) = app.world.person(pid) {
                if !p.alive {
                    continue;
                }
                match p.role {
                    SocialRole::Burgher { .. } => b_cnt += 1,
                    SocialRole::Clergy { .. } => cl_cnt += 1,
                    SocialRole::Ruler { .. }
                    | SocialRole::LandedNoble { .. }
                    | SocialRole::ImpoverishedGentry { .. } => n_cnt += 1,
                    _ => c_cnt += 1,
                }
            }
        }
        let total = (c_cnt + b_cnt + cl_cnt + n_cnt).max(1);
        ui.add_space(3.0);
        ui.label(
            RichText::new(format!(
                "Estates: Commoners {} | Burghers {} | Clergy {} | Nobles {}",
                c_cnt, b_cnt, cl_cnt, n_cnt
            ))
            .color(theme::TEXT_MUTED)
            .size(10.5),
        );
        let bar_w = ui.available_width().max(60.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 9.0), Sense::hover());
        let pntr = ui.painter();
        let segs = [
            (c_cnt, Color32::from_rgb(138, 128, 110)),
            (b_cnt, Color32::from_rgb(76, 154, 198)),
            (cl_cnt, theme::FAITH_VIOLET),
            (n_cnt, theme::GOLD_BRIGHT),
        ];
        let mut x = rect.min.x;
        for (cnt, col) in segs {
            if cnt == 0 {
                continue;
            }
            let sw = (cnt as f32 / total as f32) * rect.width();
            let sr = Rect::from_min_max(Pos2::new(x, rect.min.y), Pos2::new((x + sw).min(rect.max.x), rect.max.y));
            pntr.rect_filled(sr, 0.0, col);
            x += sw;
        }
        pntr.rect_stroke(rect, 2.0, Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
    });
    ui.add_space(4.0);

    // 2. Treasury, Debt & Housing Summary
    theme::section_card(ui, |ui| {
        let debt_str = if town.debt_total == 0 {
            "no debt".to_string()
        } else {
            format!("debt {}g", town.debt_total)
        };
        ui.label(
            RichText::new(format!("Treasury: {} gold, {}", town.treasury, debt_str))
                .color(theme::TEXT_PRIMARY)
                .strong(),
        );
        let living_res = town
            .residents
            .iter()
            .filter(|&&pid| app.world.person(pid).is_some_and(|p| p.alive))
            .count();
        let homes = town
            .buildings
            .iter()
            .filter_map(|bid| app.world.buildings.get(bid.index()))
            .filter(|b| b.kind == BuildingKind::Dwelling && b.abandoned_years == 0)
            .count();
        let roofed = town
            .residents
            .iter()
            .filter_map(|&pid| app.world.person(pid))
            .filter(|p| p.alive && p.home_property.is_some())
            .count();
        let without_roof = living_res.saturating_sub(roofed);
        ui.label(
            RichText::new(format!(
                "People: {} living, {}, {} without a roof",
                living_res,
                text::plural(homes, "home", "homes"),
                without_roof
            ))
            .color(if without_roof > 0 { theme::WARN_AMBER } else { theme::TEXT_MUTED })
            .size(11.5),
        );
        if app.world.clock.year < town.credit_frozen_until_year {
            ui.label(
                RichText::new(format!(
                    "Credit Frozen until Y{} (Default Austerity: builds paused, +45% food risk premium)",
                    town.credit_frozen_until_year
                ))
                .color(theme::BAD_RED)
                .size(11.0),
            );
        } else if town.debt_total > 150 {
            ui.label(
                RichText::new("Heavy Debt Austerity: non-essential building paused, +30% food prices")
                    .color(theme::WARN_AMBER)
                    .size(11.0),
            );
        }
        if town.unpaid_garrison_seasons > 0 {
            ui.label(
                RichText::new(format!(
                    "Unpaid garrison ({} overdue)",
                    text::plural(town.unpaid_garrison_seasons as usize, "season", "seasons")
                ))
                .color(theme::BAD_RED)
                .size(11.5),
            );
        }
    });

    // 3. Regional Goods, Workshops, Ledger, Fleet & Infrastructure
    theme::section_card(ui, |ui| {
        let reg_goods: Vec<&str> = town.regional_goods.iter().map(|g| g.label()).collect();
        let reg_text = if reg_goods.is_empty() {
            "Grain, Timber".to_string()
        } else {
            reg_goods.join(", ")
        };
        let mut workshop_goods: Vec<&str> = Vec::new();
        for bid in &town.buildings {
            if let Some(b) = app.world.buildings.get(bid.index()) {
                match b.kind {
                    BuildingKind::Weaver => {
                        if !workshop_goods.contains(&"cloth") {
                            workshop_goods.push("cloth");
                        }
                    }
                    BuildingKind::Smithy => {
                        if !workshop_goods.contains(&"tools") {
                            workshop_goods.push("tools");
                        }
                        if !workshop_goods.contains(&"arms") {
                            workshop_goods.push("arms");
                        }
                    }
                    BuildingKind::Tavern => {
                        if !workshop_goods.contains(&"ale") {
                            workshop_goods.push("ale");
                        }
                    }
                    BuildingKind::Kiln => {
                        if !workshop_goods.contains(&"luxuries") {
                            workshop_goods.push("luxuries");
                        }
                    }
                    BuildingKind::Windmill
                        if !workshop_goods.contains(&"bread") => {
                            workshop_goods.push("bread");
                        }
                    _ => {}
                }
            }
        }
        let region_line = if workshop_goods.is_empty() {
            format!("Region makes {}", reg_text)
        } else {
            format!(
                "Region makes {}; its workshops make {}",
                reg_text,
                workshop_goods.join(", ")
            )
        };
        ui.label(RichText::new(region_line).size(12.0));

        let is_river_port = town
            .port_tile
            .is_some_and(|(px, py)| app.world.tile(px, py).terrain == genesis_sim::TerrainKind::River);
        let port_str = match (is_river_port, town.dock_tier) {
            (true, 0) => "River Access (No Pier)",
            (true, 1) => "River Port (Wooden Pier)",
            (true, 2) => "River Port (Stone Harbour)",
            (true, _) => "Grand River Port",
            (false, 0) => "None",
            (false, 1) => "Wooden Pier",
            (false, 2) => "Stone Harbour",
            (false, _) => "Grand Port",
        };
        let bridge_count = town.bridges.len();
        let tolls_this: u32 = town
            .bridges
            .iter()
            .filter_map(|bid| app.world.bridges.get(bid.index()))
            .map(|b| b.tolls_this_year)
            .sum();
        let tolls_last: u32 = town
            .bridges
            .iter()
            .filter_map(|bid| app.world.bridges.get(bid.index()))
            .map(|b| b.tolls_last_year)
            .sum();

        ui.label(
            RichText::new(format!(
                "Port: {} | Bridges: {} | Bridge Tolls: {}g ({}g last yr)",
                port_str, bridge_count, tolls_this, tolls_last
            ))
            .color(theme::TEXT_MUTED)
            .size(11.5),
        );
        if town.transit_tolls_this_year > 0 || town.transit_tolls_last_year > 0 {
            ui.label(
                RichText::new(format!(
                    "Transit Tolls: {}g ({}g last yr)",
                    town.transit_tolls_this_year, town.transit_tolls_last_year
                ))
                .color(theme::GOLD)
                .size(11.0),
            );
        }

        // Full Seasonal TownLedger (fallback to last completed season on early days before seasonal settlement)
        let ldg = if town.seasonal_ledger.trade_profit == 0
            && town.seasonal_ledger.toll_income == 0
            && app.world.clock.day_in_season <= 3
            && (town.last_season_ledger.trade_profit > 0 || town.last_season_ledger.toll_income > 0)
        {
            let mut merged = genesis_sim::TownLedger {
                trade_profit: town.last_season_ledger.trade_profit,
                toll_income: town.last_season_ledger.toll_income,
                vassal_tribute: town.last_season_ledger.vassal_tribute,
                ..town.seasonal_ledger
            };
            merged.net_gold_flow = merged.tax_income
                + merged.vassal_tribute
                + merged.toll_income
                + merged.trade_profit
                - merged.garrison_wages
                - merged.civic_wages
                - merged.upkeep_cost;
            merged
        } else {
            town.seasonal_ledger
        };
        let net_col = if ldg.net_gold_flow > 0 {
            theme::GOOD_GREEN
        } else if ldg.net_gold_flow < 0 {
            theme::BAD_RED
        } else {
            theme::TEXT_MUTED
        };
        let iron_status = if town.iron_deficit_seasons > 0 {
            format!("Deficit ({}s)", town.iron_deficit_seasons)
        } else if town.stockpiles[GoodKind::IronOre as usize] + town.stockpiles[GoodKind::Arms as usize] > 0 {
            "Supplied".to_string()
        } else {
            "Low".to_string()
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new(format!("Net Flow: {:+}g/s", ldg.net_gold_flow))
                    .color(net_col)
                    .strong()
                    .size(11.0),
            );
            let trib_txt = if ldg.vassal_tribute != 0 {
                format!(" | Tribute {:+}g", ldg.vassal_tribute)
            } else {
                String::new()
            };
            ui.label(
                RichText::new(format!(
                    "| Tax +{}g{} | Toll +{}g | Trade +{}g",
                    ldg.tax_income, trib_txt, ldg.toll_income, ldg.trade_profit
                ))
                .color(theme::TEXT_MUTED)
                .size(10.5),
            );
        });
        ui.label(
            RichText::new(format!(
                "Out: Gar -{}g | Civic -{}g | Upkeep -{}g | Wages: {:.2}x | Food {}/{} | Iron: {}",
                ldg.garrison_wages,
                ldg.civic_wages,
                ldg.upkeep_cost,
                (town.dynamic_wage_bp as f32) / 100.0,
                ldg.food_produced,
                ldg.food_consumed,
                iron_status
            ))
            .color(if town.iron_deficit_seasons >= 2 { theme::BAD_RED } else { theme::TEXT_MUTED })
            .size(10.5),
        );

        // Compact Resource Deficit Pills (`P-8`) for strategic goods (Horses, Iron, Salt)
        let missing_horses = town.stockpiles[GoodKind::Horses as usize] == 0;
        let missing_iron = town.stockpiles[GoodKind::IronOre as usize] == 0
            && town.stockpiles[GoodKind::Arms as usize] == 0;
        let missing_salt = town.stockpiles[GoodKind::Salt as usize] == 0;
        if missing_horses || missing_iron || missing_salt {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (missing, lbl, col) in [
                    (missing_iron, "! 0 Iron", theme::BAD_RED),
                    (missing_horses, "! 0 Horses", theme::WARN_AMBER),
                    (missing_salt, "! 0 Salt", theme::WARN_AMBER),
                ] {
                    if missing {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(48, 28, 30))
                            .stroke(Stroke::new(1.0_f32, col))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(RichText::new(lbl).color(col).strong().size(10.0));
                            });
                    }
                }
            });
        }

        // Persistent Fleet roster (prefer town.fleet_roster when populated, alongside active ships)
        let mut cogs = 0usize;
        let mut caravels = 0usize;
        let mut galleys = 0usize;
        let mut boats = 0usize;
        for s in &app.world.ships {
            if s.active && s.owner_town == Some(town.id) {
                match s.kind {
                    genesis_sim::ShipKind::TradeCog => cogs += 1,
                    genesis_sim::ShipKind::ExplorerCaravel => caravels += 1,
                    genesis_sim::ShipKind::WarGalley | genesis_sim::ShipKind::TroopTransport => galleys += 1,
                    _ => boats += 1,
                }
            }
        }
        let fr = town.fleet_roster;
        if town.has_ocean_access || fr.total() > 0 || (cogs + caravels + galleys + boats > 0) {
            let show_cogs = (fr.cogs as usize).max(cogs);
            let show_caravels = (fr.caravels as usize).max(caravels);
            let show_galleys = (fr.war_galleys as usize).max(galleys);
            let repair_note = if fr.repair_progress > 0 {
                format!(" | Repair {}%", fr.repair_progress)
            } else {
                String::new()
            };
            ui.label(
                RichText::new(format!(
                    "Fleet: {} Cogs, {} Caravels, {} War Galleys, {} Boats{}",
                    show_cogs, show_caravels, show_galleys, boats, repair_note
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        }

        if town.colony_stage != genesis_sim::ColonyStage::Metropole || town.colonial_charter_vassal {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Colony: {} (Autonomy {}%)",
                        town.colony_stage.label(),
                        town.colonial_autonomy_desire
                    ))
                    .color(theme::WARN_AMBER)
                    .size(11.0),
                );
                if town.colonial_charter_vassal {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(38, 52, 74))
                        .stroke(Stroke::new(1.0_f32, theme::GOLD))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Colonial Charter").color(theme::GOLD_BRIGHT).strong().size(10.0));
                        });
                }
            });
        }

        if town.war_exhaustion > 0 || town.war_scar_seasons > 0 {
            let scar_pen = if town.war_scar_seasons > 0 { " (-15% output)" } else { "" };
            ui.label(
                RichText::new(format!(
                    "War Exhaustion: {}% | War Scars: {}{}",
                    town.war_exhaustion,
                    text::plural(town.war_scar_seasons as usize, "season", "seasons"),
                    scar_pen
                ))
                .color(if town.war_exhaustion >= 50 || town.war_scar_seasons > 0 {
                    theme::BAD_RED
                } else {
                    theme::WARN_AMBER
                })
                .size(11.0),
            );
        }

        if town.is_border_fortress {
            ui.label(RichText::new("Border Fortress (+defense & patrol levy)").color(theme::GOLD).size(11.5));
        }
        if let Some(fid) = town.faith_id {
            if let Some(f) = app.world.faith(fid) {
                if f.holy_site_town == Some(town.id) {
                    ui.label(
                        RichText::new(format!("Holy Site of {}", f.name))
                            .color(theme::FAITH_VIOLET)
                            .strong()
                            .size(11.5),
                    );
                }
            }
        }
    });

    // 4. Economy Breakdown (with hover breakdown tooltip + honest drivers!)
    theme::section_card(ui, |ui| {
        let econ = &town.economy;
        let ecol = theme::economy_color(econ.tier);
        let resp = ui
            .horizontal_wrapped(|ui| {
                ui.label(RichText::new("Economy:").strong());
                ui.label(
                    RichText::new(format!("{} ({})", econ.tier.label(), econ.score))
                        .color(ecol)
                        .strong(),
                );
                let shown_trips = town.trade_trips_this_year.max(town.trade_trips_last_year);
                let trips_note = if town.trade_trips_last_year > 0
                    && town.trade_trips_this_year != town.trade_trips_last_year
                {
                    format!(
                        "{} ({} last yr)",
                        text::plural(shown_trips as usize, "trip", "trips"),
                        town.trade_trips_last_year
                    )
                } else {
                    text::plural(shown_trips as usize, "trip", "trips")
                };
                ui.label(
                    RichText::new(format!(
                        "| Dev {} | Unrest {} | Trade {}",
                        town.development, town.unrest, trips_note
                    ))
                    .color(theme::TEXT_MUTED)
                    .size(11.5),
                );
            })
            .response;

        if let Some(cap_reason) = &econ.hard_cap_reason {
            let clean = cap_reason.strip_prefix("Capped: ").unwrap_or(cap_reason);
            ui.label(RichText::new(clean).color(theme::BAD_RED).size(11.5));
        }
        // Visual Economy Score bar (0..=100) + live Food Price multiplier
        let (ebar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::hover());
        ui.painter().rect_filled(ebar, CornerRadius::same(2), theme::BG_DARK);
        let efill = Rect::from_min_size(
            ebar.min,
            Vec2::new(ebar.width() * (econ.score as f32 / 100.0).clamp(0.0, 1.0), ebar.height()),
        );
        ui.painter().rect_filled(efill, CornerRadius::same(2), ecol);
        ui.painter().rect_stroke(ebar, CornerRadius::same(2), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);

        let food_mult = (town.food_price_bp.max(100) as f32) / 100.0;
        let fp_col = if food_mult >= 2.2 {
            theme::BAD_RED
        } else if food_mult > 1.25 {
            theme::WARN_AMBER
        } else {
            theme::GOOD_GREEN
        };
        ui.label(
            RichText::new(format!(
                "Food Market Price: {:.2}x | Granary: {} stores",
                food_mult, town.granary_food
            ))
            .color(fp_col)
            .size(11.0),
        );
        if !econ.drivers.is_empty() {
            let summary: Vec<String> = econ
                .drivers
                .iter()
                .take(5)
                .map(|d| {
                    if d.delta >= 0 {
                        format!("{} +{}", d.label, d.delta)
                    } else {
                        format!("{} {}", d.label, d.delta)
                    }
                })
                .collect();
            ui.label(RichText::new(summary.join(" | ")).color(theme::TEXT_MUTED).size(11.0));
        }

        if resp.hovered() {
            let mut lines = Vec::new();
            for d in &econ.drivers {
                let col = if d.delta >= 0 { theme::GOOD_GREEN } else { theme::BAD_RED };
                let s = if d.delta >= 0 {
                    format!("{}: +{}", d.label, d.delta)
                } else {
                    format!("{}: {}", d.label, d.delta)
                };
                lines.push((s, col));
            }
            if let Some(cap) = &econ.hard_cap_reason {
                lines.push((format!("Hard Ceiling: {}", cap), theme::WARN_AMBER));
            }
            if lines.is_empty() {
                lines.push(("Balanced local production and trade.".to_string(), theme::TEXT_MUTED));
            }
            *left_tooltip = Some((
                resp.rect.left_top(),
                format!("Economy Breakdown ({}/100)", econ.score),
                lines,
            ));
        }
    });

    // 5. Mythic Site of Power (if controlled by town)
    if let Some(sid) = town.mythic_site {
        if let Some(site) = app.world.mythic_sites.get(sid.index()) {
            egui::Frame::NONE
                .fill(Color32::from_rgb(26, 38, 48))
                .stroke(Stroke::new(1.1_f32, theme::MYTHIC_CYAN))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("Site of Power: {}", site.kind.name()))
                            .color(theme::MYTHIC_CYAN)
                            .strong()
                            .size(12.0),
                    );
                    ui.label(RichText::new(site.kind.effect_summary()).color(theme::TEXT_PRIMARY).size(11.5));
                    let cd_note = if site.cooldown_until_year > app.world.clock.year {
                        format!(" | Cooldown until Y{}", site.cooldown_until_year)
                    } else {
                        String::new()
                    };
                    ui.label(
                        RichText::new(format!(
                            "Delves completed: {} | Active ticks: {}{}",
                            site.delves_completed, site.effect_ticks, cd_note
                        ))
                        .color(theme::TEXT_MUTED)
                        .size(10.5),
                    );
                });
            ui.add_space(4.0);
        }
    }

    // 6. Army Gear & Last Battle
    theme::section_card(ui, |ui| {
        ui.label(
            RichText::new(format!("Army Gear: {}", town.gear_tier.label()))
                .color(theme::GOLD_BRIGHT)
                .size(12.0),
        );
        let horses = town.stockpiles[GoodKind::Horses as usize];
        ui.label(
            RichText::new(format!(
                "Garrison: {} | Walls: {} | Horses: {}",
                town.garrison_strength,
                match town.wall_tier {
                    0 => "Unfortified",
                    1 => "Timber Palisades",
                    _ => "Stone Walls",
                },
                if horses > 0 {
                    format!("{} (Cavalry ready)", horses)
                } else {
                    "0 (No mounts)".to_string()
                }
            ))
            .color(if horses > 0 { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED })
            .size(11.5),
        );

        let away_levies = town
            .residents
            .iter()
            .filter(|&&pid| {
                app.world.person(pid).is_some_and(|p| {
                    p.alive
                        && matches!(p.activity, ActivityMode::InArmy { .. })
                        && !p.role.is_exempt_from_menial_labor()
                })
            })
            .count();
        if away_levies > 0 {
            let harvest_warn = matches!(
                app.world.clock.season,
                genesis_sim::Season::Summer | genesis_sim::Season::Autumn
            ) && !town.known_techs.contains(&TechId::StandingRegiments)
                && away_levies >= 3;
            ui.label(
                RichText::new(if harvest_warn {
                    format!("Levies Mobilized: {} (Harvest grain output reduced!)", away_levies)
                } else {
                    format!("Levies Mobilized: {}", away_levies)
                })
                .color(if harvest_warn { theme::WARN_AMBER } else { theme::TEXT_MUTED })
                .size(11.0),
            );
        }

        if let Some(b) = &town.last_battle {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Last Battle (Y{} {})", b.year, b.season.short()))
                        .color(theme::GOLD)
                        .strong()
                        .size(11.5),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(theme::gold_button("Battle Breakdown", false))
                        .clicked()
                    {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                egui::Id::new("genesis_battle_breakdown_modal"),
                                Some(b.clone()),
                            );
                        });
                    }
                });
            });
            ui.label(
                RichText::new(format!(
                    "Power {:.1} vs {:.1} | {}: {} (Inf {} / Cav {} / Arch {}, {}, Cmd {:+}%, Roll {:+}%) vs {}: {} (Inf {} / Cav {} / Arch {}, {}, Cmd {:+}%, Walls {:+}%, Terrain {:+}%, Roll {:+}%)",
                    b.attacker_power_x10 as f32 / 10.0,
                    b.defender_power_x10 as f32 / 10.0,
                    b.attacker_name,
                    b.attacker_count,
                    b.attacker_inf,
                    b.attacker_cav,
                    b.attacker_arch,
                    b.attacker_gear.short_label(),
                    b.attacker_cmd_bonus_pct,
                    b.attacker_roll_pct,
                    b.defender_name,
                    b.defender_count,
                    b.defender_inf,
                    b.defender_cav,
                    b.defender_arch,
                    b.defender_gear.short_label(),
                    b.defender_cmd_bonus_pct,
                    b.wall_bonus_pct,
                    b.terrain_bonus_pct,
                    b.defender_roll_pct,
                ))
                .color(theme::TEXT_PRIMARY)
                .size(11.0),
            );
            ui.label(
                RichText::new(format!(
                    "Casualties: {} atk / {} def | Prisoners: {}",
                    b.attacker_casualties, b.defender_casualties, b.prisoners_taken
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        }
    });

    // 7. Buildings, Scaffolds & Great Works
    theme::section_card(ui, |ui| {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for bid in &town.buildings {
            if let Some(b) = app.world.buildings.get(bid.index()) {
                let lbl = b.kind.tier_label(b.tier).to_string();
                *counts.entry(lbl).or_insert(0) += 1;
            }
        }
        let b_list: Vec<String> = counts
            .into_iter()
            .map(|(k, v)| if v > 1 { format!("{} x{}", k, v) } else { k })
            .collect();
        ui.label(RichText::new("Buildings:").strong().size(12.0));
        ui.label(
            RichText::new(if b_list.is_empty() {
                "Campfire & shelters".to_string()
            } else {
                b_list.join(", ")
            })
            .color(theme::TEXT_MUTED)
            .size(11.5),
        );

        // Active scaffolds
        let active_scaffolds: Vec<_> = town
            .scaffolds
            .iter()
            .filter_map(|sid| app.world.scaffolds.get(sid.index()))
            .collect();
        if !active_scaffolds.is_empty() {
            ui.add_space(3.0);
            for sc in active_scaffolds.iter().take(3) {
                ui.label(
                    RichText::new(format!(
                        "Building {}: {}% (Timber {}/{}, Stone {}/{})",
                        sc.kind.label(),
                        sc.progress,
                        sc.timber_delivered,
                        sc.timber_needed,
                        sc.stone_delivered,
                        sc.stone_needed
                    ))
                    .color(theme::WARN_AMBER)
                    .size(11.0),
                );
            }
        }

        if let Some(gw) = &town.active_great_work {
            ui.add_space(3.0);
            ui.label(
                RichText::new(format!("Great Work: {} ({}%)", gw.kind.label(), gw.progress))
                    .color(theme::GOLD_BRIGHT)
                    .size(11.5),
            );
        }
    });

    // 8. Classes, Goods & Land Tenure
    let mut jump_richest: Option<PersonId> = None;
    theme::section_card(ui, |ui| {
        let mut magnates = 0usize;
        let mut notables = 0usize;
        let mut commoners = 0usize;
        let mut poor = 0usize;
        let mut nobles_cnt = 0usize;
        let mut burghers_cnt = 0usize;
        let mut workers_cnt = 0usize;
        let mut clergy_cnt = 0usize;
        let mut richest: Option<(PersonId, u32)> = None;
        for &pid in &town.residents {
            if let Some(p) = app.world.person(pid) {
                if !p.alive {
                    continue;
                }
                if p.age >= 16 {
                    match p.role {
                        SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. } => nobles_cnt += 1,
                        SocialRole::Burgher { .. } => burghers_cnt += 1,
                        SocialRole::Clergy { .. } => clergy_cnt += 1,
                        _ => workers_cnt += 1,
                    }
                }
                if richest.is_none_or(|(_, w)| p.wealth > w) {
                    richest = Some((pid, p.wealth));
                }
                if p.wealth >= 400 {
                    magnates += 1;
                } else if p.wealth >= 120 {
                    notables += 1;
                } else if p.wealth >= 25 {
                    commoners += 1;
                } else {
                    poor += 1;
                }
            }
        }
        ui.label(
            RichText::new(format!(
                "Estates: {} Nobles | {} Burghers | {} Workers | {} Clergy",
                nobles_cnt, burghers_cnt, workers_cnt, clergy_cnt
            ))
            .color(theme::GOLD_BRIGHT)
            .size(11.5),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Wealth: {} magnate, {} notable, {} commoner, {} poor",
                    magnates, notables, commoners, poor
                ))
                .size(11.5),
            );
            if let Some((rpid, rw)) = richest {
                let rname = app.world.full_name(rpid);
                if ui.link(RichText::new(format!("(richest: {}, {}g)", rname, rw)).size(11.5)).clicked() {
                    jump_richest = Some(rpid);
                }
            }
        });

        let goods_line: Vec<String> = GoodKind::ALL
            .iter()
            .filter_map(|&g| {
                let amt = town.stockpiles[g as usize];
                if amt > 0 {
                    Some(format!("{} {}", g.label(), amt))
                } else {
                    None
                }
            })
            .collect();
        ui.label(
            RichText::new(format!(
                "Goods: {}",
                if goods_line.is_empty() {
                    "Subsistence stores".to_string()
                } else {
                    goods_line.join(", ")
                }
            ))
            .color(theme::TEXT_MUTED)
            .size(11.5),
        );

        let estate_pct = (town.estate_share_bp / 100).min(100);
        let freehold_pct = 100u16.saturating_sub(estate_pct);
        let pastures = town
            .buildings
            .iter()
            .filter(|bid| {
                app.world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::Pasture)
            })
            .count();
        let apprentices: usize = town
            .properties
            .iter()
            .filter_map(|pid| app.world.properties.get(pid.index()))
            .map(|pr| pr.apprentices.len())
            .sum();

        let farm_count = town
            .buildings
            .iter()
            .filter(|bid| {
                app.world
                    .buildings
                    .get(bid.index())
                    .is_some_and(|b| b.kind == BuildingKind::FarmPlot && b.abandoned_years == 0)
            })
            .count();

        if farm_count == 0 {
            ui.label(
                RichText::new(format!(
                    "Land: no tilled fields yet | Pastures: {} ({} head) | Apprentices: {}",
                    pastures, town.livestock_head, apprentices
                ))
                .color(theme::TEXT_MUTED)
                .size(11.5),
            );
        } else {
            ui.label(
                RichText::new(format!(
                    "Fields: {} farmed | Estates: {}% | Freehold: {}% | Pastures: {} ({} head) | Apprentices: {}",
                    farm_count, estate_pct, freehold_pct, pastures, town.livestock_head, apprentices
                ))
                .color(if estate_pct >= 75 { theme::WARN_AMBER } else { theme::TEXT_PRIMARY })
                .size(11.5),
            );
        }
    });
    if let Some(pid) = jump_richest {
        app.select_person(pid, false);
    }

    // 9. 4 Internal Town Power Blocs Visual Bar
    theme::section_card(ui, |ui| {
        let pb = town.power_blocs;
        ui.label(
            RichText::new(format!(
                "Power Blocs: Nobility {}% | Burghers {}% | Clergy {}% | Folk {}%",
                pb.nobility, pb.burghers, pb.clergy, pb.folk
            ))
            .size(11.5),
        );
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
        let segments = [
            (pb.nobility as f32 / 100.0, Color32::from_rgb(198, 92, 92)),
            (pb.burghers as f32 / 100.0, theme::GOLD),
            (pb.clergy as f32 / 100.0, theme::FAITH_VIOLET),
            (pb.folk as f32 / 100.0, theme::GOOD_GREEN),
        ];
        let mut cursor_x = rect.min.x;
        for (frac, col) in segments {
            let w = rect.width() * frac;
            if w > 0.5 {
                let seg = Rect::from_min_size(Pos2::new(cursor_x, rect.min.y), Vec2::new(w, rect.height()));
                ui.painter().rect_filled(seg, CornerRadius::same(1), col);
                cursor_x += w;
            }
        }
        ui.painter().rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
    });

    // 10. Market, Guild, Environment & Trade Partners
    let mut jump_partner: Option<TownId> = None;
    theme::section_card(ui, |ui| {
        let mut exports: Vec<&str> = Vec::new();
        let mut demands: Vec<&str> = Vec::new();
        for &g in GoodKind::ALL.iter() {
            let stk = town.stockpiles[g as usize];
            if stk >= 30 && exports.len() < 3 {
                exports.push(g.label());
            } else if stk <= 2 && demands.len() < 3 {
                demands.push(g.label());
            }
        }
        ui.label(
            RichText::new(format!(
                "Market: exports {}; in demand {}",
                if exports.is_empty() { "none".to_string() } else { exports.join(", ") },
                if demands.is_empty() { "none".to_string() } else { demands.join(", ") }
            ))
            .size(11.5),
        );

        for g in &app.world.guilds {
            if g.chapters.contains(&town.id) {
                ui.label(
                    RichText::new(format!(
                        "Guild: {} ({} chapters, chest {}g)",
                        g.name,
                        g.chapters.len(),
                        g.treasury
                    ))
                    .color(theme::GOLD)
                    .size(11.0),
                );
            }
        }

        let health_str = if town.plague_id.is_some() {
            format!("Plague (severity {})", town.plague_severity)
        } else {
            "Healthy".to_string()
        };
        let roads = if town.paved_roads { "paved roads" } else { "dirt/cobble roads" };
        ui.label(
            RichText::new(format!(
                "Environment: {} | {} | Canals: {} | Levees: {} | {}",
                town.weather.label(),
                health_str,
                town.canals_count,
                town.levees_count,
                roads
            ))
            .color(theme::TEXT_MUTED)
            .size(11.5),
        );

        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Trade Partners:").size(11.5));
            if town.trade_partners.is_empty() {
                ui.label(RichText::new("none").color(theme::TEXT_MUTED).size(11.5));
            } else {
                for &pt in &town.trade_partners {
                    if let Some(other) = app.world.town(pt) {
                        if ui.link(RichText::new(&other.name).size(11.5)).clicked() {
                            jump_partner = Some(pt);
                        }
                    }
                }
            }
        });
    });
    if let Some(pt) = jump_partner {
        app.select_town(pt, true);
    }
}

fn draw_town_people(
    app: &mut GenesisApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    town: &genesis_sim::Town,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for (idx, lbl) in [
            (0u8, "All"),
            (1, "Ruler/Noble"),
            (2, "Burghers"),
            (3, "Clergy"),
            (4, "Folk"),
        ] {
            if theme::tab_button(ui, lbl, app.people_filter == idx) {
                app.people_filter = idx;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new("Find:").size(11.5).color(theme::TEXT_MUTED));
        ui.add(egui::TextEdit::singleline(&mut app.people_search).desired_width(210.0));
    });
    ui.add_space(4.0);

    let search = app.people_search.to_ascii_lowercase();
    let mut living: Vec<PersonId> = town
        .residents
        .iter()
        .copied()
        .filter(|&pid| {
            let Some(p) = app.world.person(pid) else {
                return false;
            };
            if !p.alive {
                return false;
            }
            let role_ok = match app.people_filter {
                1 => matches!(p.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. }),
                2 => matches!(p.role, SocialRole::Burgher { .. }),
                3 => matches!(p.role, SocialRole::Clergy { .. }),
                4 => matches!(p.role, SocialRole::Commoner { .. } | SocialRole::Child | SocialRole::ImpoverishedGentry { .. }),
                _ => true,
            };
            if !role_ok {
                return false;
            }
            if search.is_empty() {
                true
            } else {
                app.world.full_name(pid).to_ascii_lowercase().contains(&search)
            }
        })
        .collect();

    living.sort_by_key(|&pid| {
        let p = app.world.person(pid);
        let rank = match p.map(|x| x.role) {
            Some(SocialRole::Ruler { .. }) => 0u8,
            Some(SocialRole::LandedNoble { .. }) => 1,
            Some(SocialRole::Clergy { .. }) => 2,
            Some(SocialRole::Burgher { .. }) => 3,
            Some(SocialRole::Commoner { .. }) => 4,
            Some(SocialRole::ImpoverishedGentry { .. }) => 5,
            Some(SocialRole::Outcast { .. }) => 6,
            _ => 7,
        };
        (rank, std::cmp::Reverse(p.map(|x| x.wealth).unwrap_or(0)), pid.0)
    });

    ui.label(
        RichText::new(format!("Showing {} living residents", living.len()))
            .color(theme::TEXT_MUTED)
            .size(11.0),
    );
    ui.add_space(3.0);

    let mut select_pid: Option<PersonId> = None;
    let mut inhabit_pid: Option<PersonId> = None;

    for pid in living {
        let tex_id = app.get_portrait_texture(ctx, pid);
        let Some(p) = app.world.person(pid).cloned() else {
            continue;
        };
        let full_name = app.world.full_name(pid);
        let role_str = format_social_role(&app.world, &p);

        let card_resp = theme::card_frame()
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.image(egui::load::SizedTexture::new(tex_id, Vec2::new(26.0, 26.0)));
                    let row_resp = ui
                        .vertical(|ui| {
                            ui.set_width(196.0);
                            ui.label(RichText::new(&full_name).color(theme::GOLD_BRIGHT).strong().size(12.0));
                            ui.label(
                                RichText::new(format!("{} | Age {} | {}g", role_str, p.age, p.wealth))
                                    .color(theme::TEXT_MUTED)
                                    .size(10.5),
                            );
                        })
                        .response
                        .interact(Sense::click());
                    if row_resp.clicked() {
                        select_pid = Some(pid);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let is_inh = app.world.inhabited_person == Some(pid);
                        if ui
                            .add(theme::gold_button(if is_inh { "Soul" } else { "Inhabit" }, is_inh))
                            .clicked()
                        {
                            inhabit_pid = Some(pid);
                        }
                    });
                });
            })
            .response
            .interact(Sense::click());
        if card_resp.clicked() && inhabit_pid.is_none() {
            select_pid = Some(pid);
        }
        ui.add_space(3.0);
    }

    if let Some(pid) = inhabit_pid {
        app.execute_cmd(PlayerCommand::Inhabit(pid));
    } else if let Some(pid) = select_pid {
        app.select_person(pid, false);
    }
}

fn draw_town_politics(app: &mut GenesisApp, ui: &mut egui::Ui, town: &genesis_sim::Town) {
    let mut select_person: Option<PersonId> = None;
    let barony_id = town.barony_title;
    let top_id = titles::top_liege(&app.world, barony_id);
    let is_crown_domain = titles::is_crown_domain(&app.world, town.id);

    // 1. Crown & Feudal Standing (STRICT mutual exclusivity: Crown Domain OR Vassal!)
    theme::section_card(ui, |ui| {
        if let Some(top) = app.world.title(top_id) {
            let sovereign_name = top
                .holder
                .map(|pid| app.world.full_name(pid))
                .unwrap_or_else(|| "Interregnum".to_string());
            let standing = if is_crown_domain {
                format!("Crown Domain - held directly by {}", sovereign_name)
            } else {
                let direct_liege = app
                    .world
                    .title(barony_id)
                    .and_then(|b| b.de_facto_liege)
                    .and_then(|lid| app.world.title(lid))
                    .map(|l| l.name.as_str())
                    .unwrap_or(&top.name);
                format!("Vassal of {}", direct_liege)
            };
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if ui.add(theme::gold_button("Realm Tree", false)).clicked() {
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                egui::Id::new("genesis_realm_tree_modal"),
                                Some(top_id),
                            );
                        });
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Crown: {} ({}, tier {} of 4)",
                                top.name,
                                top.tier.label(),
                                top.tier.tier_number()
                            ))
                            .color(theme::GOLD_BRIGHT)
                            .strong()
                            .size(12.0),
                        );
                    });
                });
            });
            ui.label(RichText::new(standing).color(theme::TEXT_PRIMARY).size(11.5));
            ui.label(
                RichText::new(format!(
                    "Law: {} | Tax: {} | Levy: {} | Legitimacy: {}%",
                    top.succession_law.label(),
                    top.tax_law.label(),
                    top.levy_law.label(),
                    top.legitimacy
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        }

        if let Some(barony) = app.world.title(barony_id) {
            if let Some(holder_id) = barony.holder {
                let r_title = titles::displayed_ruler_title(&app.world, barony_id);
                let h_name = app.world.full_name(holder_id);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}:", r_title)).strong().size(11.5));
                    if ui.link(RichText::new(&h_name).size(11.5)).clicked() {
                        select_person = Some(holder_id);
                    }
                });
                if let Some(reg) = &barony.regent {
                    if reg.regent_id != holder_id {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Regent:").color(theme::WARN_AMBER).strong().size(11.5));
                            if ui.link(RichText::new(app.world.full_name(reg.regent_id)).size(11.5)).clicked() {
                                select_person = Some(reg.regent_id);
                            }
                        });
                    }
                }
                // Authoritative Heir from TitleGraph succession law (Primogeniture/Elective/Tanistry/Partition!)
                let heir_opt = titles::choose_heir(&app.world, barony_id, Some(holder_id));
                if let Some(heir_id) = heir_opt {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Heir:").strong().size(11.5));
                        if ui.link(RichText::new(app.world.full_name(heir_id)).size(11.5)).clicked() {
                            select_person = Some(heir_id);
                        }
                    });
                }
                let on_council = app.world.title(top_id).is_some_and(|top| {
                    genesis_sim::CouncilSeat::ALL
                        .iter()
                        .any(|&s| top.council.get(s) == Some(holder_id))
                });
                let council_note = if !is_crown_domain && !on_council && town.residents.len() >= 25 {
                    " (powerful vassal, left off the council)"
                } else {
                    ""
                };
                ui.label(
                    RichText::new(format!("Title: {}, held by {}{}", barony.name, h_name, council_note))
                        .color(if council_note.is_empty() { theme::TEXT_MUTED } else { theme::WARN_AMBER })
                        .size(11.0),
                );
                if let Some(until_yr) = barony.crushed_rebellion_until_year {
                    if until_yr > app.world.clock.year {
                        ui.label(
                            RichText::new(format!("Crushed Rebellion (pacified until Y{})", until_yr))
                                .color(theme::GOOD_GREEN)
                                .size(11.0),
                        );
                    }
                }
            }
            if !is_crown_domain {
                if let Some(contract) = &barony.vassal_contract {
                    let rights: Vec<&str> = contract.rights.iter().map(|r| r.label()).collect();
                    let r_txt = if rights.is_empty() {
                        "No special rights".to_string()
                    } else {
                        rights.join(", ")
                    };
                    ui.label(
                        RichText::new(format!(
                            "Feudal Contract: Tax {} | Levy {} | {}",
                            contract.tax.label(),
                            contract.levy.label(),
                            r_txt
                        ))
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                    );
                }
            }
        }
    });

    // 2. Culture, Founding, Guild & Faith
    theme::section_card(ui, |ui| {
        if let Some(cult) = app.world.culture(town.culture_id) {
            let trads: Vec<&str> = cult.traditions.iter().map(|t| t.label()).collect();
            let cult_id = cult.id;
            let cult_name = cult.name.clone();
            let cult_ethos = cult.ethos;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Culture:").color(theme::TEXT_MUTED).size(12.0));
                if ui
                    .link(
                        RichText::new(&cult_name)
                            .strong()
                            .size(12.0),
                    )
                    .clicked()
                {
                    app.select_culture(cult_id);
                }
            });
            ui.label(
                RichText::new(format!("Way of Life: {}", town.way_of_life.label()))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
            );
            if !trads.is_empty() {
                ui.label(
                    RichText::new(format!("Traditions: {}", trads.join("; ")))
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                );
            }
            if cult_ethos != [0, 0, 0, 0] {
                ui.label(
                    RichText::new(format!(
                        "Ethos: Martial {:+} | Mercantile {:+} | Pious {:+} | Traditional {:+}",
                        cult_ethos[0], cult_ethos[1], cult_ethos[2], cult_ethos[3]
                    ))
                    .color(theme::TEXT_MUTED)
                    .size(10.5),
                );
            }
        }
        if !town.shipyard_queue.is_empty() {
            let sq: Vec<String> = town
                .shipyard_queue
                .iter()
                .map(|(sk, days)| {
                    let sname = match sk {
                        genesis_sim::ShipKind::FishingBoat => "Fishing Boat",
                        genesis_sim::ShipKind::TradeCog => "Trade Cog",
                        genesis_sim::ShipKind::ExplorerCaravel => "Explorer Caravel",
                        genesis_sim::ShipKind::WarGalley => "War Galley",
                        genesis_sim::ShipKind::TroopTransport => "Troop Transport",
                        genesis_sim::ShipKind::CorsairRaider => "Corsair Raider",
                    };
                    format!("{} ({}d)", sname, days)
                })
                .collect();
            ui.label(
                RichText::new(format!("Shipyard Queue: {}", sq.join(", ")))
                    .color(theme::MYTHIC_CYAN)
                    .size(11.0),
            );
        }

        ui.label(
            RichText::new(format!(
                "Founded: Y{} as {}",
                town.founded_year,
                town.founding_origin.label()
            ))
            .size(11.5),
        );
        if town.colony_stage != genesis_sim::ColonyStage::Metropole {
            ui.label(
                RichText::new(format!(
                    "Colony Stage: {} | Autonomy Desire: {}%",
                    town.colony_stage.label(),
                    town.colonial_autonomy_desire
                ))
                .color(theme::WARN_AMBER)
                .size(11.0),
            );
        }

        if let Some(vote) = &town.senate_last_vote {
            ui.label(
                RichText::new(format!("Senate / Assembly: {}", vote))
                    .color(theme::GOLD_BRIGHT)
                    .size(11.0),
            );
        }

        // Guild chapters in town
        for g in &app.world.guilds {
            if g.chapters.contains(&town.id) {
                let gm = g
                    .guildmaster
                    .map(|id| app.world.full_name(id))
                    .unwrap_or_else(|| "Vacant".to_string());
                ui.label(
                    RichText::new(format!(
                        "Guild: {} ({}, chest {}g, Guildmaster {})",
                        g.name,
                        text::plural(g.chapters.len(), "chapter", "chapters"),
                        g.treasury,
                        gm
                    ))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
                );
            }
        }

        // Faith
        if let Some(fid) = town.faith_id {
            let mut open_faith = false;
            if let Some(f) = app.world.faith(fid) {
                let docs: Vec<&str> = f.doctrines.iter().map(|d| d.label()).collect();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .link(
                            RichText::new(format!("Faith: {} (Fervor {}%)", f.name, f.fervor))
                                .color(theme::FAITH_VIOLET)
                                .strong()
                                .size(11.5),
                        )
                        .clicked()
                    {
                        open_faith = true;
                    }
                    if let Some(hof) = f.head_of_faith {
                        if ui
                            .link(RichText::new(format!("Head: {}", app.world.full_name(hof))).size(11.0))
                            .clicked()
                        {
                            select_person = Some(hof);
                        }
                    }
                });
                let church_gold = app
                    .world
                    .economy_ledger
                    .faith_treasuries
                    .get(&fid)
                    .copied()
                    .unwrap_or(0);
                ui.label(
                    RichText::new(format!("Doctrines: {} | Church Treasury: {}g", docs.join(", "), church_gold))
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                );
                if let Some(last_act) = app.world.economy_ledger.faith_last_spend.get(&fid) {
                    ui.label(
                        RichText::new(format!("Church Action: {}", last_act))
                            .color(theme::FAITH_VIOLET)
                            .size(10.5),
                    );
                }
                if f.clerical_decadence > 0 || !f.syncretic_with.is_empty() {
                    let sync_note = if f.syncretic_with.is_empty() {
                        String::new()
                    } else {
                        format!(" | Syncretic links: {}", f.syncretic_with.len())
                    };
                    ui.label(
                        RichText::new(format!("Clerical Decadence: {}%{}", f.clerical_decadence, sync_note))
                            .color(if f.clerical_decadence >= 60 { theme::WARN_AMBER } else { theme::TEXT_MUTED })
                            .size(10.5),
                    );
                }
            }
            if open_faith {
                app.select_faith(fid);
            }
        } else {
            ui.label(RichText::new("Faith: Local folk shrines (no organized faith)").color(theme::TEXT_MUTED).size(11.0));
        }
    });

    // 3. Era Requirement Check & Known World (Single-source-of-truth - ZERO contradictions!)
    theme::section_card(ui, |ui| {
        let era_check = app.world.era_check(town.id);
        let world_era = app.world.highest_era();
        ui.label(
            RichText::new(format!(
                "Era: {} | World Era: {}",
                era_check.format_summary(),
                world_era.roman()
            ))
            .size(11.5),
        );

        let (known_other, total_other) = app.world.known_world_counts(town.id);
        let active_explorer = app.world.people.iter().find(|p| {
            p.alive
                && matches!(
                    &p.activity,
                    ActivityMode::InFieldMission { mission }
                        if mission.origin_town == town.id
                            && matches!(mission.kind, FieldMissionKind::LandExplore | FieldMissionKind::SeaExplore)
                )
        });
        let known_line = if let Some(exp) = active_explorer {
            format!(
                "Known world: knows of {} of {}; {} is out exploring",
                known_other,
                text::plural(total_other, "other town", "other towns"),
                app.world.full_name(exp.id)
            )
        } else {
            format!(
                "Known world: knows of {} of {}",
                known_other,
                text::plural(total_other, "other town", "other towns")
            )
        };
        ui.label(RichText::new(known_line).color(theme::TEXT_MUTED).size(11.5));

        if let Some(wy) = town.way_of_life_adopted_year {
            ui.label(
                RichText::new(format!("Way of life: {}, taken up in Y{}", town.way_of_life.label(), wy))
                    .color(theme::TEXT_MUTED)
                    .size(11.5),
            );
        } else {
            ui.label(
                RichText::new(format!(
                    "Way of life: {} (no settled identity yet). Still wanting: thriving market & guilds (Merchant City); stone walls & watch (Fortress); great temple under a priest (Sacred City).",
                    town.way_of_life.label()
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        }

        // Diplomatic Pacts (non-aggression / alliances / trade charters)
        let pacts: Vec<String> = app
            .world
            .pacts
            .iter()
            .filter(|pk| pk.realm_a == top_id || pk.realm_b == top_id)
            .map(|pk| {
                let other = if pk.realm_a == top_id { pk.realm_b } else { pk.realm_a };
                let oname = app.world.title(other).map(|t| t.name.as_str()).unwrap_or("Realm");
                format!("{} with {}", pk.kind.label(), oname)
            })
            .collect();
        if !pacts.is_empty() {
            ui.label(RichText::new(format!("Pacts: {}", pacts.join("; "))).color(theme::GOLD).size(11.0));
        }

        let cur_y = app.world.clock.year;
        let emb_out: Vec<String> = app
            .world
            .town_locks
            .trade_embargo_until
            .iter()
            .filter(|(&(by, _), &u)| by == top_id && u > cur_y)
            .filter_map(|(&(_, tgt), &u)| {
                let nm = app.world.title(tgt)?.name.as_str();
                Some(format!("{} ({}y)", nm, u - cur_y))
            })
            .collect();
        let emb_in: Vec<String> = app
            .world
            .town_locks
            .trade_embargo_until
            .iter()
            .filter(|(&(_, tgt), &u)| tgt == top_id && u > cur_y)
            .filter_map(|(&(by, _), &u)| {
                let nm = app.world.title(by)?.name.as_str();
                Some(format!("{} ({}y)", nm, u - cur_y))
            })
            .collect();
        if !emb_out.is_empty() {
            ui.label(RichText::new(format!("Embargoing: {}", emb_out.join(", "))).color(theme::WARN_AMBER).size(11.0));
        }
        if !emb_in.is_empty() {
            ui.label(RichText::new(format!("Embargoed by: {}", emb_in.join(", "))).color(theme::BAD_RED).size(11.0));
        }
    });

    // 4. De Jure Chain, De Jure Drift & Loyal Tenure
    theme::section_card(ui, |ui| {
        let mut chain = Vec::new();
        let mut cur = Some(barony_id);
        for _ in 0..5 {
            let Some(cid) = cur else { break };
            if let Some(t) = app.world.title(cid) {
                chain.push(format!("{} ({})", t.name, t.tier.label()));
                cur = t.de_jure_liege;
            } else {
                break;
            }
        }
        ui.label(RichText::new(format!("De Jure: {}", chain.join(" -> "))).size(11.5));

        if let Some(barony) = app.world.title(barony_id) {
            if let Some(drift) = &barony.de_jure_drift {
                let target_nm = app
                    .world
                    .title(drift.target_crown)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Crown");
                ui.label(
                    RichText::new(format!(
                        "De Jure drift into {}: {}/{} yrs",
                        target_nm,
                        drift.years,
                        genesis_sim::DE_JURE_DRIFT_YEARS
                    ))
                    .color(theme::GOLD)
                    .size(11.0),
                );
            }
            let tenure_yrs = barony.tenure_years_under_liege;
            let tenure_mod = (10i32 - (tenure_yrs as i32 * 2)).max(-30);
            ui.label(
                RichText::new(format!(
                    "Loyal Tenure: {} under current liege (Indep. desire {:+})",
                    text::plural(tenure_yrs as usize, "year", "years"),
                    tenure_mod
                ))
                .color(theme::TEXT_MUTED)
                .size(11.0),
            );
        }
    });

    // 5. Council, Wars, Pacts, Truces & Factions
    let mut council_cmd: Option<PlayerCommand> = None;
    theme::section_card(ui, |ui| {
        if let Some(top) = app.world.title(top_id).cloned() {
            let player_is_sovereign = app.world.inhabited_person.is_some() && app.world.inhabited_person == top.holder;
            ui.label(RichText::new("Realm Council:").strong().size(11.5));
            if top.threat > 0 || top.rally_cooldown_days > 0 {
                let mut status_bits: Vec<String> = Vec::new();
                if top.threat > 0 {
                    status_bits.push(format!("Threat: {}", top.threat));
                }
                if top.rally_cooldown_days > 0 {
                    status_bits.push(format!("Rally Cooldown: {}d", top.rally_cooldown_days));
                }
                ui.label(
                    RichText::new(status_bits.join(" | "))
                        .color(if top.threat >= 50 { theme::BAD_RED } else { theme::WARN_AMBER })
                        .size(10.5),
                );
            }
            ui.horizontal_wrapped(|ui| {
                for seat in genesis_sim::CouncilSeat::ALL {
                    if let Some(holder) = top.council.get(seat) {
                        if ui
                            .link(
                                RichText::new(format!("{}: {}", seat.label(), app.world.full_name(holder)))
                                    .size(11.0),
                            )
                            .clicked()
                        {
                            select_person = Some(holder);
                        }
                    } else {
                        ui.label(
                            RichText::new(format!("{}: Vacant", seat.label()))
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        );
                    }
                }
            });

            // Highlight powerful vassals left off the council (-25 Wants Council Seat)
            let mut snubbed: Vec<(PersonId, String)> = Vec::new();
            for t in &app.world.towns {
                if !t.alive || titles::top_liege(&app.world, t.barony_title) != top_id {
                    continue;
                }
                if let Some(b) = app.world.title(t.barony_title) {
                    if let Some(hid) = b.holder {
                        if Some(hid) != top.holder
                            && !top.council.contains(hid)
                            && t.residents.len() >= 25
                            && !snubbed.iter().any(|(id, _)| *id == hid)
                        {
                            snubbed.push((hid, app.world.full_name(hid)));
                        }
                    }
                }
            }
            for (hid, nm) in snubbed.into_iter().take(4) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("! {} (-25 Wants Council Seat)", nm))
                            .color(theme::WARN_AMBER)
                            .size(10.5),
                    );
                    if player_is_sovereign && ui.small_button("Appoint").clicked() {
                        council_cmd = Some(PlayerCommand::ExecuteInteraction {
                            target: hid,
                            kind: genesis_sim::InteractionKind::AppointCouncil,
                            use_hook: None,
                        });
                    }
                });
            }
        }

        // Active Wars with visual War Score bar
        let wars: Vec<_> = app
            .world
            .active_wars
            .iter()
            .filter(|w| w.involves(top_id))
            .collect();
        if !wars.is_empty() {
            ui.separator();
            for w in wars {
                let sc = w.score_for(top_id);
                ui.label(
                    RichText::new(format!(
                        "Active War: {} ({}, {})",
                        w.name,
                        w.war_type.label(),
                        text::format_signed_pct(sc)
                    ))
                    .color(theme::BAD_RED)
                    .size(11.5),
                );
                let (wrect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::hover());
                ui.painter().rect_filled(wrect, CornerRadius::same(2), theme::BG_DARK);
                let mid = wrect.center().x;
                let half = wrect.width() * 0.5;
                let frac = (sc.clamp(-100, 100) as f32) / 100.0;
                if frac > 0.0 {
                    let r = Rect::from_min_max(Pos2::new(mid, wrect.min.y), Pos2::new(mid + half * frac, wrect.max.y));
                    ui.painter().rect_filled(r, CornerRadius::same(1), theme::GOOD_GREEN);
                } else if frac < 0.0 {
                    let r = Rect::from_min_max(Pos2::new(mid + half * frac, wrect.min.y), Pos2::new(mid, wrect.max.y));
                    ui.painter().rect_filled(r, CornerRadius::same(1), theme::BAD_RED);
                }
                ui.painter().line_segment([Pos2::new(mid, wrect.min.y), Pos2::new(mid, wrect.max.y)], Stroke::new(1.0_f32, theme::TEXT_MUTED));
                ui.painter().rect_stroke(wrect, CornerRadius::same(2), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
                ui.add_space(2.0);
            }
        }

        // Truces
        let truces: Vec<String> = app
            .world
            .truces
            .iter()
            .filter(|tr| tr.realm_a == top_id || tr.realm_b == top_id)
            .filter_map(|tr| {
                let other = if tr.realm_a == top_id { tr.realm_b } else { tr.realm_a };
                let rem = tr.expires_year.saturating_sub(app.world.clock.year);
                if rem > 0 {
                    let oname = app.world.title(other).map(|t| t.name.as_str()).unwrap_or("Realm");
                    Some(format!("{} ({}y)", oname, rem))
                } else {
                    None
                }
            })
            .collect();
        if !truces.is_empty() {
            ui.label(RichText::new(format!("Truces: {}", truces.join(", "))).color(theme::TEXT_MUTED).size(11.0));
        }

        // Factions targeting this realm
        for fac in &app.world.factions {
            if fac.active && fac.target_realm == top_id {
                ui.label(
                    RichText::new(format!(
                        "Faction: {} ({}% crown power, discontent {}%)",
                        fac.name, fac.power_pct_of_crown, fac.discontent
                    ))
                    .color(theme::WARN_AMBER)
                    .size(11.0),
                );
            }
        }
    });

    if let Some(cmd) = council_cmd {
        app.execute_cmd(cmd);
    }
    if let Some(pid) = select_person {
        app.select_person(pid, false);
    }
}

fn draw_town_tech(
    app: &mut GenesisApp,
    ui: &mut egui::Ui,
    town: &genesis_sim::Town,
    left_tooltip: &mut LeftTooltip,
) {
    let era_check = app.world.era_check(town.id);
    let mut jump_scholar: Option<PersonId> = None;
    let has_library = town.buildings.iter().any(|bid| {
        app.world
            .buildings
            .get(bid.index())
            .is_some_and(|b| b.kind == BuildingKind::Library)
    });
    let scholars: Vec<PersonId> = town
        .residents
        .iter()
        .copied()
        .filter(|&pid| {
            app.world.person(pid).is_some_and(|p| {
                p.alive
                    && matches!(
                        p.role,
                        SocialRole::Burgher {
                            craft: genesis_sim::CraftKind::Scholar,
                            ..
                        }
                    )
            })
        })
        .collect();
    let per_scholar: u16 = if has_library { 55 } else { 25 };

    theme::section_card(ui, |ui| {
        ui.label(RichText::new(era_check.format_summary()).color(theme::GOLD_BRIGHT).size(12.0));
        if let Some(focus) = town.active_research_focus {
            ui.label(
                RichText::new(format!("Active Focus: {}", focus.label()))
                    .color(theme::GOOD_GREEN)
                    .size(11.5),
            );
        } else {
            ui.label(
                RichText::new("Click any unresearched tech to set Research Focus (as ruler).")
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
            );
        }
        let lib_str = if has_library { "Library active" } else { "No Library yet" };
        ui.label(
            RichText::new(format!(
                "Scholars: {} (+{}/yr) | {}",
                scholars.len(),
                scholars.len() * per_scholar as usize,
                lib_str
            ))
            .color(if scholars.is_empty() { theme::TEXT_MUTED } else { theme::MYTHIC_CYAN })
            .size(11.0),
        );
        if !scholars.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for &sid in scholars.iter().take(6) {
                    if ui.link(RichText::new(app.world.full_name(sid)).size(11.0)).clicked() {
                        jump_scholar = Some(sid);
                    }
                }
            });
        }
        let traveling_here: Vec<(PersonId, TechId, TownId)> = app
            .world
            .economy_ledger
            .scholar_manuscripts
            .iter()
            .filter(|(&pid, &(_, dest))| {
                dest == town.id
                    || app
                        .world
                        .person(pid)
                        .is_some_and(|p| p.alive && p.home_town == town.id)
            })
            .map(|(&pid, &(t, d))| (pid, t, d))
            .take(3)
            .collect();
        for (spid, stech, sdest) in traveling_here {
            let dname = app.world.town(sdest).map(|t| t.name.as_str()).unwrap_or("Town");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .link(
                        RichText::new(format!(
                            "Traveling: {} carrying {} -> {}",
                            app.world.full_name(spid),
                            stech.label(),
                            dname
                        ))
                        .color(theme::MYTHIC_CYAN)
                        .size(10.5),
                    )
                    .clicked()
                {
                    jump_scholar = Some(spid);
                }
            });
        }
    });

    let mut pick_focus: Option<TechId> = None;

    for era in Era::ALL {
        theme::section_card(ui, |ui| {
            ui.label(
                RichText::new(format!("{} - {} ({})", era.roman(), era.title(), era.target_year_hint()))
                    .color(theme::GOLD)
                    .strong()
                    .size(12.0),
            );
            ui.add_space(2.0);
            for tech in TechId::ALL.iter().copied().filter(|t| t.era() == era) {
                let known = town.known_techs.contains(&tech);
                let prog = town.tech_progress.get(&tech).copied().unwrap_or(0);
                let cost = tech.cost().max(1);
                let is_focus = town.active_research_focus == Some(tech);

                let resp = ui
                    .horizontal(|ui| {
                        let status = if known {
                            RichText::new("[x]").color(theme::GOLD_BRIGHT).strong()
                        } else if is_focus {
                            RichText::new(">").color(theme::GOOD_GREEN).strong()
                        } else {
                            RichText::new("|").color(theme::TEXT_MUTED)
                        };
                        ui.label(status);

                        let lbl_col = if known {
                            theme::TEXT_PRIMARY
                        } else if is_focus {
                            theme::GOOD_GREEN
                        } else {
                            theme::TEXT_MUTED
                        };
                        let click = ui
                            .add(
                                egui::Button::new(RichText::new(tech.label()).color(lbl_col).size(11.5))
                                    .frame(false),
                            )
                            .clicked();
                        if click && !known {
                            pick_focus = Some(tech);
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if known {
                                ui.label(RichText::new("Known").color(theme::GOLD).size(10.5));
                            } else {
                                let pct = ((prog as f32 / cost as f32) * 100.0).clamp(0.0, 100.0);
                                ui.label(RichText::new(format!("{:.0}%", pct)).color(theme::TEXT_MUTED).size(10.5));
                            }
                        });
                    })
                    .response;

                if resp.hovered() {
                    *left_tooltip = Some((
                        resp.rect.left_top(),
                        format!("{} ({})", tech.label(), era.roman()),
                        vec![
                            (tech.effect_summary().to_string(), theme::TEXT_PRIMARY),
                            (
                                if known {
                                    "Status: Researched in this town.".to_string()
                                } else {
                                    format!(
                                        "Progress: {}/{} ({:.0}%)",
                                        prog,
                                        cost,
                                        ((prog as f32 / cost as f32) * 100.0).clamp(0.0, 100.0)
                                    )
                                },
                                theme::GOLD,
                            ),
                        ],
                    ));
                }
            }
        });
    }

    if let Some(sid) = jump_scholar {
        app.select_person(sid, false);
    }
    if let Some(tech) = pick_focus {
        app.execute_cmd(PlayerCommand::SetResearchFocus {
            town_id: town.id,
            tech,
        });
    }
}

fn draw_town_history(app: &mut GenesisApp, ui: &mut egui::Ui, town: &genesis_sim::Town) {
    if !town.completed_great_works.is_empty() || !town.relics.is_empty() {
        theme::section_card(ui, |ui| {
            if !town.completed_great_works.is_empty() {
                let gw: Vec<&str> = town.completed_great_works.iter().map(|g| g.label()).collect();
                ui.label(RichText::new(format!("Great Works: {}", gw.join(", "))).color(theme::GOLD_BRIGHT).size(11.5));
            }
            if !town.relics.is_empty() {
                for rid in &town.relics {
                    if let Some(rel) = app.world.relics.get(rid.index()) {
                        ui.label(
                            RichText::new(format!("Relic: {} (Y{})", rel.name, rel.created_year))
                                .color(theme::FAITH_VIOLET)
                                .size(11.5),
                        );
                    }
                }
            }
        });
    }

    let entries: Vec<_> = app
        .world
        .chronicle
        .iter()
        .rev()
        .filter(|e| e.town_id == Some(town.id))
        .take(50)
        .collect();

    if entries.is_empty() {
        ui.label(RichText::new("No recorded events for this settlement yet.").color(theme::TEXT_MUTED));
    } else {
        for e in entries {
            theme::card_frame().inner_margin(Margin::symmetric(7, 5)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Y{} {}", e.year, e.season.short()))
                            .color(theme::TEXT_MUTED)
                            .size(10.5),
                    );
                    ui.label(
                        RichText::new(&e.headline)
                            .color(theme::category_color(e.category))
                            .size(11.5),
                    );
                });
                if !e.why.is_empty() {
                    ui.label(RichText::new(format!("Why: {}", e.why)).color(theme::TEXT_MUTED).size(10.5));
                }
            });
            ui.add_space(3.0);
        }
    }
}

// ============================================================================
// 3-Tab Character Inspector (Sheet, Details, Mind + Targeted Actions)
// ============================================================================

fn draw_character_inspector(
    app: &mut GenesisApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    person_id: PersonId,
    left_tooltip: &mut LeftTooltip,
) {
    let Some(person) = app.world.person(person_id).cloned() else {
        app.selection = Selection::None;
        return;
    };

    let full_name = app.world.full_name(person_id);
    let activity_text = describe_activity(&app.world, &person);
    let portrait_tex = app.get_portrait_texture(ctx, person_id);

    // Header
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(284.0);
            ui.label(
                RichText::new(&full_name)
                    .color(theme::TEXT_PRIMARY)
                    .strong()
                    .size(19.0),
            );
            ui.label(RichText::new(activity_text).color(theme::TEXT_MUTED).size(11.5));
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("X").strong().size(13.0))
                        .min_size(Vec2::new(24.0, 24.0)),
                )
                .clicked()
            {
                app.selection = Selection::None;
            }
            if ui
                .add_enabled(
                    !app.nav_forward.is_empty(),
                    egui::Button::new(RichText::new(">").strong().size(12.0))
                        .min_size(Vec2::new(22.0, 24.0)),
                )
                .on_hover_text("Inspector Forward")
                .clicked()
            {
                app.nav_go_forward();
            }
            if ui
                .add_enabled(
                    !app.nav_back.is_empty(),
                    egui::Button::new(RichText::new("<").strong().size(12.0))
                        .min_size(Vec2::new(22.0, 24.0)),
                )
                .on_hover_text("Inspector Back")
                .clicked()
            {
                app.nav_go_back();
            }
        });
    });

    ui.add_space(5.0);

    // 3-Tab Bar
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (tab, lbl) in [
            (CharTab::Sheet, "Sheet"),
            (CharTab::Details, "Details"),
            (CharTab::Mind, "Mind"),
        ] {
            if theme::tab_button(ui, lbl, app.char_tab == tab) {
                app.char_tab = tab;
            }
        }
    });
    ui.separator();

    // Portrait + 3 Trait Pills + Core Identity Header
    let mut open_tree_house = None;
    ui.horizontal(|ui| {
        // 32x32 procedural portrait rendered crisp NEAREST at 58x58
        egui::Frame::NONE
            .fill(theme::BG_DARK)
            .stroke(Stroke::new(
                1.5_f32,
                if person.child_of_prophecy {
                    theme::MYTHIC_CYAN
                } else if titles::is_sitting_ruler(&app.world, person_id) {
                    theme::GOLD_BRIGHT
                } else {
                    theme::BORDER
                },
            ))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(2))
            .show(ui, |ui| {
                ui.image(egui::load::SizedTexture::new(portrait_tex, Vec2::new(56.0, 56.0)));
            });

        ui.vertical(|ui| {
            // Up to 3 Color-Coded Trait Pills (hover -> left-anchored tooltip!)
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for &tr in person.traits.iter().take(3) {
                    let pill_resp = egui::Frame::NONE
                        .fill(theme::trait_color(tr))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(RichText::new(tr.label()).color(Color32::WHITE).strong().size(11.0));
                        })
                        .response;
                    if pill_resp.hovered() {
                        *left_tooltip = Some((
                            pill_resp.rect.left_top(),
                            format!("Trait: {}", tr.label()),
                            vec![(theme::trait_description(tr).to_string(), theme::TEXT_PRIMARY)],
                        ));
                    }
                }
            });

            let sex = match person.gender {
                Gender::Male => "Man",
                Gender::Female => "Woman",
            };
            let role_str = format_social_role(&app.world, &person);
            // Fix Character Header mismatch: show primary title realm (with double prefixes stripped)
            // instead of `home_town` when the character holds or regents a title.
            let realm_str = if let Some(tid) = titles::primary_title(&app.world, person.id) {
                app.world
                    .title(tid)
                    .map(|t| titles::strip_tier_prefix(&t.name))
                    .unwrap_or_else(|| "Unknown Realm".to_string())
            } else if let Some(home) = app.world.town(person.home_town) {
                home.name.clone()
            } else {
                "Wanderer".to_string()
            };

            ui.label(
                RichText::new(format!("{}, {} | {} of {}", sex, person.age, role_str, realm_str))
                    .color(theme::GOLD_BRIGHT)
                    .size(11.5),
            );
            if person.stress >= 90 {
                egui::Frame::NONE
                    .fill(Color32::from_rgb(120, 24, 34))
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("MENTAL BREAK (Stress {}%)", person.stress))
                                .color(Color32::from_rgb(255, 220, 220))
                                .strong()
                                .size(10.5),
                        );
                    });
            }

            if let Some(house) = app.world.house(person.house_id) {
                let is_head = house.head_id == Some(person_id);
                let head_tag = if is_head { "head" } else { "member" };
                if ui
                    .link(
                        RichText::new(format!(
                            "House {} ({}, prestige {})",
                            house.name, head_tag, house.prestige
                        ))
                        .size(11.5),
                    )
                    .clicked()
                {
                    open_tree_house = Some(house.id);
                }
            }
            ui.label(
                RichText::new(format!("Wealth: {}g | Prestige: {}", person.wealth, person.prestige))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
            );
            if person.child_of_prophecy {
                ui.label(
                    RichText::new("* Child of Prophecy")
                        .color(theme::MYTHIC_CYAN)
                        .strong()
                        .size(11.5),
                );
            }
        });
    });

    if let Some(hid) = open_tree_house {
        app.open_dynasty_tree(hid);
    }

    ui.add_space(4.0);

    // Dedicated Fixed Bottom Footer (`[Inhabit] [Follow] [* Pin] [Dynasty]`) ALWAYS 1-click reachable without scrolling!
    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        egui::Frame::NONE
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_GOLD))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(6, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let is_inhabited = app.world.inhabited_person == Some(person_id);
                    let inhabit_lbl = if is_inhabited { "Inhabiting" } else { "Inhabit" };
                    let inh_btn = ui.add_enabled(person.alive, theme::gold_button(inhabit_lbl, is_inhabited));
                    if inh_btn.clicked() {
                        app.execute_cmd(PlayerCommand::Inhabit(person_id));
                    }

                    let following = app.follow_person == Some(person_id);
                    if ui.add_enabled(person.alive, theme::gold_button("Follow", following)).clicked() {
                        app.follow_person = if following { None } else { Some(person_id) };
                    }

                    let pinned = app.world.watch_pins.contains(&WatchPin::Person(person_id));
                    if ui
                        .add(theme::gold_button(if pinned { "★ Pinned" } else { "★ Pin" }, pinned))
                        .clicked()
                    {
                        app.execute_cmd(PlayerCommand::ToggleWatchPin(WatchPin::Person(person_id)));
                        let ent = PinnedEntity::Person(person_id);
                        if app.world.watch_pins.contains(&WatchPin::Person(person_id)) {
                            app.world.pinned_entities.insert(ent);
                        } else {
                            app.world.pinned_entities.remove(&ent);
                        }
                    }

                    if ui.add(theme::gold_button("Dynasty", false)).clicked() {
                        app.open_dynasty_tree(person.house_id);
                    }
                });
            });

        ui.add_space(4.0);

        // Scrollable Character Body fills 100% of remaining space above the fixed footer!
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ScrollArea::vertical()
                .id_salt(("char_inspector_scroll", person_id.0, app.char_tab as u8))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(INSPECTOR_WIDTH - 28.0);

                    // Targeted `Actions on [Name]` Panel whenever inhabiting someone else!
                    if let Some(actor_id) = app.world.inhabited_person {
                        if actor_id != person_id && person.alive && app.world.person(actor_id).is_some_and(|a| a.alive) {
                            draw_targeted_actions_panel(app, ui, actor_id, person_id, &full_name, left_tooltip);
                        }
                    }

                    match app.char_tab {
                        CharTab::Sheet => draw_char_sheet(app, ui, &person, left_tooltip),
                        CharTab::Details => draw_char_details(app, ui, &person),
                        CharTab::Mind => draw_char_mind(app, ui, &person),
                    }
                    ui.add_space(8.0);
                });
        });
    });
}

fn draw_targeted_actions_panel(
    app: &mut GenesisApp,
    ui: &mut egui::Ui,
    actor_id: PersonId,
    target_id: PersonId,
    target_name: &str,
    left_tooltip: &mut LeftTooltip,
) {
    let opinion: OpinionBreakdown = app.world.get_opinion_breakdown(target_id, actor_id);
    let interactions = app.world.get_targeted_interactions(actor_id, target_id);
    let available_hook = interactions.iter().find_map(|opt| opt.can_use_hook);

    // Clear stale selected hook if it doesn't belong to this target
    if let Some(sh) = app.selected_hook_for_action {
        if !interactions.iter().any(|o| o.can_use_hook == Some(sh)) {
            app.selected_hook_for_action = None;
        }
    }

    let mut pending_exec: Option<PlayerCommand> = None;

    egui::Frame::NONE
        .fill(Color32::from_rgb(30, 36, 52))
        .stroke(Stroke::new(1.2_f32, theme::BORDER_GOLD))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Actions on {}", target_name))
                        .color(theme::GOLD_BRIGHT)
                        .strong()
                        .size(12.0),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let op_col = if opinion.total >= 20 {
                        theme::GOOD_GREEN
                    } else if opinion.total <= -20 {
                        theme::BAD_RED
                    } else {
                        theme::WARN_AMBER
                    };
                    let op_resp = ui.label(
                        RichText::new(format!("Opinion: {:+}", opinion.total))
                            .color(op_col)
                            .strong()
                            .size(11.5),
                    );
                    if op_resp.hovered() {
                        let mut lines = Vec::new();
                        if let Some(rel) = opinion.relation {
                            lines.push((format!("Bond: {}", rel.label()), theme::GOLD_BRIGHT));
                        }
                        for m in &opinion.modifiers {
                            let c = if m.value >= 0 { theme::GOOD_GREEN } else { theme::BAD_RED };
                            lines.push((format!("{}: {:+}", m.label, m.value), c));
                        }
                        if lines.is_empty() {
                            lines.push(("Neutral acquaintance (0)".to_string(), theme::TEXT_MUTED));
                        }
                        *left_tooltip = Some((
                            op_resp.rect.left_top(),
                            format!("{}'s Opinion of You ({:+})", target_name, opinion.total),
                            lines,
                        ));
                    }
                });
            });

            // [Use Hook] toggle if player holds a hook on this target!
            if let Some(hid) = available_hook {
                if let Some(hook) = app.world.hooks.get(hid.index()) {
                    let mut use_it = app.selected_hook_for_action == Some(hid);
                    let strength = match hook.strength {
                        HookStrength::Strong => "Strong Hook",
                        HookStrength::Weak => "Weak Hook",
                    };
                    if ui
                        .checkbox(
                            &mut use_it,
                            RichText::new(format!("Use {} ({})", strength, hook.reason))
                                .color(theme::INTRIGUE_MAGENTA)
                                .size(11.0),
                        )
                        .changed()
                    {
                        app.selected_hook_for_action = if use_it { Some(hid) } else { None };
                    }
                }
            }

            ui.add_space(3.0);

            if interactions.is_empty() {
                ui.label(
                    RichText::new("No direct court actions available with this person right now.")
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                );
            } else {
                // Group cleanly by category
                let mut by_cat: BTreeMap<String, Vec<_>> = BTreeMap::new();
                for opt in interactions {
                    by_cat.entry(opt.category.clone()).or_default().push(opt);
                }
                for (cat, opts) in by_cat {
                    egui::CollapsingHeader::new(RichText::new(cat).color(theme::GOLD).size(11.5))
                        .default_open(true)
                        .show(ui, |ui| {
                        for opt in opts {
                            let mut btn_txt = opt.label.clone();
                            if let Some(acc) = opt.acceptance_pct {
                                let clamped = acc.clamp(0, 100);
                                let verdict = if clamped >= 65 {
                                    "Likely"
                                } else if clamped >= 35 {
                                    "Uncertain"
                                } else {
                                    "Unlikely"
                                };
                                btn_txt.push_str(&format!(" [{} {}%]", verdict, clamped));
                            }
                            if opt.gold_cost > 0 {
                                btn_txt.push_str(&format!(" | {}g", opt.gold_cost));
                            }
                            if opt.stress_delta != 0 {
                                if let Some(tag) = &opt.stress_trait_tag {
                                    btn_txt.push_str(&format!(" [{:+} Stress: {}]", opt.stress_delta, tag));
                                } else {
                                    btn_txt.push_str(&format!(" [{:+} Stress]", opt.stress_delta));
                                }
                            }

                            let resp = ui.add(
                                egui::Button::new(
                                    RichText::new(btn_txt)
                                        .color(if opt.enabled {
                                            theme::TEXT_PRIMARY
                                        } else {
                                            theme::TEXT_MUTED
                                        })
                                        .size(11.0),
                                )
                                .fill(if opt.enabled { theme::BG_CARD } else { theme::BG_DARK })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if opt.enabled { theme::BORDER } else { Color32::from_rgb(44, 48, 60) },
                                )),
                            );

                            if resp.hovered() {
                                let mut lines = Vec::new();
                                if let Some(reason) = &opt.disabled_reason {
                                    lines.push((format!("Blocked: {}", reason), theme::BAD_RED));
                                }
                                for (r_lbl, r_val) in &opt.acceptance_reasons {
                                    let c = if *r_val >= 0 { theme::GOOD_GREEN } else { theme::BAD_RED };
                                    lines.push((format!("{}: {:+}", r_lbl, r_val), c));
                                }
                                if opt.stress_delta != 0 {
                                    let sc = if opt.stress_delta > 0 { theme::BAD_RED } else { theme::GOOD_GREEN };
                                    let st = match &opt.stress_trait_tag {
                                        Some(t) => format!("Stress {:+} ({})", opt.stress_delta, t),
                                        None => format!("Stress {:+}", opt.stress_delta),
                                    };
                                    lines.push((st, sc));
                                }
                                if !lines.is_empty() {
                                    *left_tooltip = Some((resp.rect.left_top(), opt.label.clone(), lines));
                                }
                            }

                            if resp.clicked() {
                                if opt.enabled {
                                    pending_exec = Some(PlayerCommand::ExecuteInteraction {
                                        target: target_id,
                                        kind: opt.kind,
                                        use_hook: app
                                            .selected_hook_for_action
                                            .filter(|&h| opt.can_use_hook == Some(h)),
                                    });
                                } else {
                                    let why = opt
                                        .disabled_reason
                                        .clone()
                                        .unwrap_or_else(|| "Action currently unavailable.".to_string());
                                    app.push_toast(false, why);
                                }
                            }
                        }
                    });
                }
            }
        });
    ui.add_space(4.0);

    if let Some(cmd) = pending_exec {
        app.execute_cmd(cmd);
    }
}

fn draw_char_sheet(
    app: &mut GenesisApp,
    ui: &mut egui::Ui,
    person: &Person,
    left_tooltip: &mut LeftTooltip,
) {
    let mut jump_town: Option<TownId> = None;
    let mut jump_person: Option<PersonId> = None;
    let mut jump_tile: Option<(u16, u16)> = None;
    let mut toggle_pin: Option<WatchPin> = None;

    if person.is_diplomatic_hostage_of.is_some() {
        theme::section_card(ui, |ui| {
            draw_diplomatic_hostage_status(app, ui, person, &mut jump_town);
        });
    }

    // 1. Ambition & Mastery (single canonical Ambition block with progress bar!)
    theme::section_card(ui, |ui| {
        if let Some(amb) = &person.ambition {
            ui.label(
                RichText::new(format!("Ambition: {} ({}%)", amb, person.ambition_progress))
                    .color(theme::GOLD_BRIGHT)
                    .size(11.5),
            );
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(2), theme::BG_DARK);
            let fill = Rect::from_min_size(
                rect.min,
                Vec2::new(rect.width() * (person.ambition_progress as f32 / 100.0).clamp(0.0, 1.0), rect.height()),
            );
            ui.painter().rect_filled(fill, CornerRadius::same(2), theme::GOLD);
            ui.add_space(2.0);
        }
        let s = person.skills;
        let mut skills = [
            ("Leadership", s.leadership),
            ("Combat", s.combat),
            ("Diplomacy", s.diplomacy),
            ("Intrigue", s.intrigue),
            ("Scholarship", s.scholarship),
            ("Trading", s.trading),
            ("Farming", s.farming),
            ("Crafting", s.crafting),
            ("Foraging", s.foraging),
            ("Exploration", s.exploration),
        ];
        skills.sort_by_key(|a| std::cmp::Reverse(a.1));
        let top4: Vec<String> = skills
            .iter()
            .take(4)
            .map(|(nm, v)| format!("{} {} ({})", genesis_sim::Skills::tier_label(*v), nm, v))
            .collect();
        ui.label(RichText::new(format!("Mastery: {}", top4.join(", "))).size(11.5));
    });

    // 2. Stress & Coping Traits
    theme::section_card(ui, |ui| {
        let scol = theme::stress_color(person.stress);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Stress: {} of 100", person.stress)).color(scol).strong().size(12.0));
            ui.label(
                RichText::new(format!("| Health: {}% | Energy: {}%", person.health, person.energy))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
            );
        });
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
        ui.painter().rect_filled(bar_rect, CornerRadius::same(2), theme::BG_DARK);
        let fill = Rect::from_min_size(
            bar_rect.min,
            Vec2::new(bar_rect.width() * (person.stress as f32 / 100.0).clamp(0.0, 1.0), bar_rect.height()),
        );
        ui.painter().rect_filled(fill, CornerRadius::same(2), scol);
        ui.painter().rect_stroke(bar_rect, CornerRadius::same(2), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);

        if !person.coping_traits.is_empty() {
            let ct: Vec<&str> = person.coping_traits.iter().map(|c| c.label()).collect();
            ui.label(RichText::new(format!("Coping: {}", ct.join(", "))).color(theme::WARN_AMBER).size(11.0));
        }
    });

    // 3. Faith, Culture & Home Town
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Faith & Culture").color(theme::GOLD).strong().size(11.5));
        if let Some(fid) = person.faith_id {
            let mut open_faith = false;
            if let Some(f) = app.world.faith(fid) {
                let docs: Vec<&str> = f.doctrines.iter().map(|d| d.label()).collect();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Faith:").color(theme::TEXT_MUTED).size(11.5));
                    if ui
                        .link(RichText::new(&f.name).color(theme::FAITH_VIOLET).size(11.5))
                        .clicked()
                    {
                        open_faith = true;
                    }
                });
                if let Some(hof) = f.head_of_faith {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Head of Faith:").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(app.world.full_name(hof)).size(11.0)).clicked() {
                            jump_person = Some(hof);
                        }
                    });
                }
                ui.label(RichText::new(format!("Doctrines: {}", docs.join(", "))).color(theme::TEXT_MUTED).size(11.0));
            }
            if open_faith {
                app.select_faith(fid);
            }
        } else {
            ui.label(RichText::new("Faith: Unorganized folk custom").color(theme::TEXT_MUTED).size(11.0));
        }

        if let Some((cid, cname)) = app.world.culture(person.culture_id).map(|c| (c.id, c.name.clone())) {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Culture:").color(theme::TEXT_MUTED).size(11.5));
                if ui.link(RichText::new(&cname).size(11.5)).clicked() {
                    app.select_culture(cid);
                }
            });
        }
        if let Some(home) = app.world.town(person.home_town) {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Home:").color(theme::TEXT_MUTED).size(11.5));
                if ui.link(RichText::new(&home.name).size(11.5)).clicked() {
                    jump_town = Some(home.id);
                }
            });
        }
        if let Some(wid) = person.workplace {
            if let Some(b) = app.world.buildings.get(wid.index()) {
                ui.label(
                    RichText::new(format!("Workplace: at {}", b.kind.tier_label(b.tier)))
                        .color(theme::GOLD)
                        .size(11.0),
                );
            }
        }
        if let genesis_sim::ActivityMode::InFieldMission { mission: fm } = &person.activity {
            if let Some(pact) = fm.pending_proposal {
                let tgt = fm
                    .target_realm
                    .and_then(|rid| app.world.title(rid))
                    .map(|t| t.name.as_str())
                    .unwrap_or("foreign court");
                ui.label(
                    RichText::new(format!("Envoy Proposal: {} -> {}", pact.label(), tgt))
                        .color(theme::MYTHIC_CYAN)
                        .size(11.0),
                );
            }
        }
    });

    // 4. Canonical 5-Step Life Path (`step X of 5`) with live numeric progress!
    if let Some(lp) = &person.life_path {
        draw_life_path_card(&app.world, person, ui, lp);
    }

    // 5. Titles, Domain & Claims
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Titles & Claims").color(theme::GOLD).strong().size(11.5));
        let held_titles: Vec<&genesis_sim::Title> = app
            .world
            .titles
            .iter()
            .filter(|t| t.dissolved_year.is_none() && t.holder == Some(person.id))
            .collect();
        if held_titles.is_empty() {
            ui.label(RichText::new("Holds no feudal titles.").color(theme::TEXT_MUTED).size(11.0));
        } else {
            let domain_towns = held_titles.iter().filter(|t| t.town_id.is_some()).count();
            ui.label(
                RichText::new(format!(
                    "Domain: {} held in person",
                    text::plural(domain_towns, "town", "towns")
                ))
                .size(11.5),
            );
            for t in held_titles {
                let r_lbl = titles::displayed_ruler_title(&app.world, t.id);
                ui.label(
                    RichText::new(format!("• {} of {} ({})", r_lbl, t.name, t.tier.label()))
                        .color(theme::TEXT_PRIMARY)
                        .size(11.5),
                );
            }
        }
        for cl in &person.claims {
            let tname = app.world.title(cl.title_id).map(|t| t.name.as_str()).unwrap_or("Title");
            let kind = if cl.strong { "Strong (pressed)" } else { "Weak (unpressed)" };
            ui.label(
                RichText::new(format!("Claim on {}: {}", tname, kind))
                    .color(if cl.strong { theme::WARN_AMBER } else { theme::TEXT_MUTED })
                    .size(11.0),
            );
        }
    });

    // 6. Heirlooms, [MYTHIC] Artifacts & Bloodline / Legacy
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Artifacts & Bloodline").color(theme::GOLD).strong().size(11.5));
        if person.artifacts.is_empty() {
            ui.label(RichText::new("No heirlooms or artifacts carried.").color(theme::TEXT_MUTED).size(11.0));
        } else {
            for &aid in &person.artifacts {
                if let Some(art) = app.world.artifacts.get(aid.index()) {
                    let (power, tradeoff) = art.kind.power_and_tradeoff();
                    let resp = ui
                        .horizontal(|ui| {
                            if art.is_mythic {
                                ui.label(RichText::new("[MYTHIC]").color(theme::MYTHIC_CYAN).strong().size(11.0));
                            }
                            ui.label(
                                RichText::new(&art.name)
                                    .color(if art.is_mythic { theme::GOLD_BRIGHT } else { theme::TEXT_PRIMARY })
                                    .size(11.5),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let pinned = app.world.watch_pins.contains(&WatchPin::Artifact(aid));
                                if ui.small_button(if pinned { "★" } else { "☆" }).clicked() {
                                    toggle_pin = Some(WatchPin::Artifact(aid));
                                }
                            });
                        })
                        .response;
                    ui.label(
                        RichText::new(format!("  Power: {} | Trade-off: {}", power, tradeoff))
                            .color(if art.is_mythic { theme::MYTHIC_CYAN } else { theme::TEXT_MUTED })
                            .size(10.5),
                    );
                    if !art.provenance.is_empty() {
                        let hops: Vec<String> = art
                            .provenance
                            .iter()
                            .take(5)
                            .map(|h| format!("Y{}: {} ({})", h.year, h.holder_name, h.town_name))
                            .collect();
                        ui.label(
                            RichText::new(format!("  Provenance: {}", hops.join(" -> ")))
                                .color(theme::TEXT_MUTED)
                                .size(10.0),
                        );
                    }
                    if resp.hovered() {
                        *left_tooltip = Some((
                            resp.rect.left_top(),
                            art.name.clone(),
                            vec![
                                (format!("Power: {}", power), theme::GOOD_GREEN),
                                (format!("Trade-off: {}", tradeoff), theme::WARN_AMBER),
                                (
                                    format!("Forged Y{} by {} | Changed hands {}x", art.created_year, art.creator_name, art.times_changed_hands),
                                    theme::TEXT_MUTED,
                                ),
                            ],
                        ));
                    }
                }
            }
        }

        if let Some(bl_id) = person.bloodline {
            if let Some(bl) = app.world.bloodlines.get(bl_id.index()) {
                let col = if bl.kind.is_curse() { theme::BAD_RED } else { theme::MYTHIC_CYAN };
                let state = if bl.lifted_year.is_some() { " (Lifted)" } else { "" };
                ui.label(
                    RichText::new(format!("Bloodline: {}{}", bl.kind.label(), state))
                        .color(col)
                        .strong()
                        .size(11.5),
                );
            }
        }
        if let Some(house) = app.world.house(person.house_id) {
            if !house.unlocked_legacies.is_empty() {
                let legs: Vec<&str> = house.unlocked_legacies.iter().map(|l| l.label()).collect();
                ui.label(RichText::new(format!("House Legacies: {}", legs.join(", "))).color(theme::GOLD).size(11.0));
            }
        }
    });

    // 7. Standing, Guild / Company & Property (non-redundant!)
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Standing & Property").color(theme::GOLD).strong().size(11.5));
        let company_txt = app
            .world
            .camps
            .iter()
            .find(|c| c.active && (c.leader_id == person.id || c.members.contains(&person.id)))
            .map(|c| c.name.clone())
            .or_else(|| {
                app.world
                    .guilds
                    .iter()
                    .find(|g| g.members.contains(&person.id))
                    .map(|g| g.name.clone())
            })
            .or_else(|| {
                app.world.town(person.home_town).map(|t| match person.role {
                    SocialRole::Clergy { .. } => format!("Clergy of {}", t.name),
                    SocialRole::Burgher { .. } => format!("{} Craftfolk", t.name),
                    _ => format_social_role(&app.world, person),
                })
            })
            .unwrap_or_else(|| format_social_role(&app.world, person));
        ui.label(RichText::new(format!("Company / Affiliation: {}", company_txt)).color(theme::TEXT_PRIMARY).size(11.0));

        // Property (clickable links jumping camera to building tile!)
        if person.owned_properties.is_empty() {
            ui.label(RichText::new("Property: None owned").color(theme::TEXT_MUTED).size(11.0));
        } else {
            ui.label(RichText::new("Property:").color(theme::TEXT_MUTED).size(11.0));
            for &pr_id in person.owned_properties.iter().take(4) {
                if let Some(pr) = app.world.properties.get(pr_id.index()) {
                    let b_tile = app.world.buildings.get(pr.building_id.index()).map(|b| b.tile);
                    let lbl = format!("  {} ({}g)", pr.kind.label(), pr.estimated_value);
                    if b_tile.is_some() {
                        if ui.link(RichText::new(lbl).size(11.0)).clicked() {
                            jump_tile = b_tile;
                        }
                    } else {
                        ui.label(RichText::new(lbl).size(11.0));
                    }
                }
            }
        }
    });

    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Family, Liege, Friends & Rivals").color(theme::GOLD).strong().size(11.5));
        let mut shown_any = false;
        let liege_id = titles::primary_title(&app.world, person.id)
            .and_then(|tid| app.world.title(tid))
            .and_then(|t| t.de_facto_liege)
            .and_then(|lid| app.world.title(lid))
            .and_then(|lt| lt.holder)
            .filter(|&lid| lid != person.id);
        let mut links: Vec<(&str, PersonId)> = Vec::new();
        if let Some(lid) = liege_id {
            links.push(("Liege", lid));
        }
        if let Some(sp) = person.spouse {
            links.push(("Spouse", sp));
        }
        if let Some(fa) = person.father {
            links.push(("Father", fa));
        }
        if let Some(mo) = person.mother {
            links.push(("Mother", mo));
        }
        for &cid in person.children.iter().take(6) {
            links.push(("Child", cid));
        }
        for (lbl, other) in links {
            shown_any = true;
            let op = app.world.get_opinion_breakdown(person.id, other).total;
            let op_col = if op >= 15 { theme::GOOD_GREEN } else if op <= -15 { theme::BAD_RED } else { theme::TEXT_MUTED };
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}:", lbl)).color(theme::TEXT_MUTED).size(11.0));
                if ui.link(RichText::new(app.world.full_name(other)).size(11.0)).clicked() {
                    jump_person = Some(other);
                }
                ui.label(RichText::new(format!("({:+})", op)).color(op_col).size(10.5));
            });
        }
        for (&other, &rel) in person.relations.iter().take(6) {
            shown_any = true;
            let op = app.world.get_opinion_breakdown(person.id, other).total;
            let r_col = match rel {
                RelationshipKind::Friend | RelationshipKind::BestFriend | RelationshipKind::Lover | RelationshipKind::Mentor | RelationshipKind::Apprentice => theme::GOOD_GREEN,
                RelationshipKind::Rival | RelationshipKind::Nemesis | RelationshipKind::SwornVengeance => theme::BAD_RED,
                RelationshipKind::Ward | RelationshipKind::Hostage => theme::WARN_AMBER,
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}:", rel.label())).color(r_col).size(11.0));
                if ui.link(RichText::new(app.world.full_name(other)).size(11.0)).clicked() {
                    jump_person = Some(other);
                }
                let op_col = if op >= 15 { theme::GOOD_GREEN } else if op <= -15 { theme::BAD_RED } else { theme::TEXT_MUTED };
                ui.label(RichText::new(format!("({:+})", op)).color(op_col).size(10.5));
            });
        }
        if !shown_any {
            ui.label(RichText::new("No close family, liege, or sworn bonds yet.").color(theme::TEXT_MUTED).size(11.0));
        }
    });

    if let Some(pin) = toggle_pin {
        app.execute_cmd(PlayerCommand::ToggleWatchPin(pin));
    }
    if let Some(tid) = jump_town {
        app.select_town(tid, true);
    } else if let Some(pid) = jump_person {
        app.select_person(pid, false);
    } else if let Some(tile) = jump_tile {
        app.focus_tile(tile, Some(2.0));
    }
}

fn draw_life_path_card(
    world: &genesis_sim::SimWorld,
    person: &Person,
    ui: &mut egui::Ui,
    lp: &LifePathProgress,
) {
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Life Path").color(theme::GOLD).strong().size(11.5));
        let status = if lp.completed {
            format!("{} - Completed!", lp.kind.label())
        } else {
            format!(
                "{}, step {} of {}",
                lp.kind.label(),
                lp.step.clamp(1, LIFE_PATH_TOTAL_STEPS),
                LIFE_PATH_TOTAL_STEPS
            )
        };
        ui.label(RichText::new(status).color(theme::GOLD_BRIGHT).size(11.5));
        if !lp.completed {
            ui.label(
                RichText::new(format!("Next: {}", lp.kind.step_objective(lp.step)))
                    .color(theme::TEXT_PRIMARY)
                    .size(11.0),
            );
            let hint = match (lp.kind, lp.step) {
                (genesis_sim::LifePathKind::CraftAndMerchant, 1) => {
                    format!("Progress: Crafting {}/35 (set Daily Order -> Train, or Ask to Apprentice)", person.skills.crafting)
                }
                (genesis_sim::LifePathKind::CraftAndMerchant, 2) => {
                    format!("Progress: Owned properties {}/1 (open Property & Guild on bottom bar)", person.owned_properties.len())
                }
                (genesis_sim::LifePathKind::CraftAndMerchant, 3) => {
                    format!("Progress: Wealth {}/120g or Trading {}/50", person.wealth, person.skills.trading)
                }
                (genesis_sim::LifePathKind::CraftAndMerchant, 4) => {
                    format!("Progress: Wealth {}/250g or become Guildmaster", person.wealth)
                }
                (genesis_sim::LifePathKind::CraftAndMerchant, _) => {
                    format!("Progress: Properties {}/3 or hold a Ruler title (Buy Mayor Charter)", person.owned_properties.len())
                }
                (genesis_sim::LifePathKind::SwordAndAdventurer, 1) => {
                    format!("Progress: Combat {}/35 (Enlist in Watch or Train)", person.skills.combat)
                }
                (genesis_sim::LifePathKind::SwordAndAdventurer, 2) => {
                    format!("Progress: Prestige {}/40, Combat {}/45 (Challenge Duel or Enlist)", person.prestige, person.skills.combat)
                }
                (genesis_sim::LifePathKind::SwordAndAdventurer, 3) => {
                    format!("Progress: Leadership {}/50 or Found an Adventurer/Mercenary Band", person.skills.leadership)
                }
                (genesis_sim::LifePathKind::SwordAndAdventurer, 4) => {
                    format!("Progress: Combat {}/65 or earn Knighthood", person.skills.combat)
                }
                (genesis_sim::LifePathKind::SwordAndAdventurer, _) => {
                    "Progress: Claim a holding via Conquest Adventure or title grant".to_string()
                }
                (genesis_sim::LifePathKind::Shadow, 1) => {
                    "Progress: Click any NPC -> Pry for Secrets".to_string()
                }
                (genesis_sim::LifePathKind::Shadow, 2) => {
                    "Progress: Click a target with a known secret -> Blackmail for Hook".to_string()
                }
                (genesis_sim::LifePathKind::Shadow, 3) => {
                    "Progress: Start a Scheme -> Recruit Co-Conspirator".to_string()
                }
                (genesis_sim::LifePathKind::Shadow, 4) => {
                    "Progress: Obtain a Hook on a sitting Ruler".to_string()
                }
                (genesis_sim::LifePathKind::Shadow, _) => {
                    "Progress: Start a Palace Coup scheme against a sitting Ruler".to_string()
                }
                (genesis_sim::LifePathKind::Faith, 1) => {
                    "Progress: Adopt an organized faith or Go on Pilgrimage".to_string()
                }
                (genesis_sim::LifePathKind::Faith, 2) => {
                    "Progress: Tend Plague / Preach in a visited town".to_string()
                }
                (genesis_sim::LifePathKind::Faith, 3) => {
                    "Progress: Found or Join a Monastic/Holy Order".to_string()
                }
                (genesis_sim::LifePathKind::Faith, 4) => {
                    format!("Progress: Prestige {}/80 (Preach, Pilgrimage & Convert)", person.prestige)
                }
                (genesis_sim::LifePathKind::Faith, _) => {
                    let is_hof = world.faiths.iter().any(|f| f.head_of_faith == Some(person.id));
                    if is_hof {
                        "Progress: Head of Faith achieved!".to_string()
                    } else {
                        "Progress: Rise to Head of Faith or hold a Ruler title".to_string()
                    }
                }
            };
            ui.label(RichText::new(hint).color(theme::TEXT_MUTED).size(10.5));
        }
    });
}

fn draw_char_details(app: &mut GenesisApp, ui: &mut egui::Ui, person: &Person) {
    let mut jump_person: Option<PersonId> = None;
    let mut jump_town: Option<TownId> = None;
    let mut jump_tile: Option<(u16, u16)> = None;

    // 0. Status + Live Physical & Social Needs
    theme::section_card(ui, |ui| {
        let (status_txt, status_col) = match &person.activity {
            ActivityMode::Dead { year, season, cause } => (
                format!(
                    "Status: Deceased (Y{} {} - {})",
                    year,
                    season.short(),
                    cause.label()
                ),
                theme::BAD_RED,
            ),
            _ => (
                format!("Status: Alive (Age {}, born Y{})", person.age, person.birth_year),
                theme::GOOD_GREEN,
            ),
        };
        ui.label(RichText::new(status_txt).color(status_col).strong().size(11.5));
        ui.label(
            RichText::new(format!(
                "Needs: food {}%  water {}%  rest {}%  company {}%  health {}",
                person.hunger, person.thirst, person.energy, person.company, person.health
            ))
            .color(
                if person.hunger < 25 || person.thirst < 25 || person.health < 35 {
                    theme::BAD_RED
                } else if person.energy < 25 || person.company < 25 {
                    theme::WARN_AMBER
                } else {
                    theme::TEXT_PRIMARY
                },
            )
            .size(11.5),
        );
    });

    // 1. Family & Wards / Hostages
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Family & Guardianship").color(theme::GOLD).strong().size(12.0));
        for (lbl, opt) in [
            ("Father", person.father),
            ("Mother", person.mother),
            ("Spouse", person.spouse),
            ("Guardian", person.guardian),
        ] {
            if let Some(pid) = opt {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}:", lbl)).color(theme::TEXT_MUTED).size(11.5));
                    let alive = app.world.person(pid).is_some_and(|p| p.alive);
                    let nm = if alive {
                        app.world.full_name(pid)
                    } else {
                        format!("+ {}", app.world.full_name(pid))
                    };
                    if ui.link(RichText::new(nm).size(11.5)).clicked() {
                        jump_person = Some(pid);
                    }
                });
            }
        }
        draw_diplomatic_hostage_status(app, ui, person, &mut jump_town);
        if !person.children.is_empty() {
            ui.label(RichText::new("Children:").color(theme::TEXT_MUTED).size(11.5));
            ui.horizontal_wrapped(|ui| {
                for &cid in &person.children {
                    if ui.link(RichText::new(app.world.full_name(cid)).size(11.5)).clicked() {
                        jump_person = Some(cid);
                    }
                }
            });
        }
        if !person.wards.is_empty() {
            ui.label(RichText::new("Wards:").color(theme::TEXT_MUTED).size(11.5));
            ui.horizontal_wrapped(|ui| {
                for &wid in &person.wards {
                    if ui.link(RichText::new(app.world.full_name(wid)).size(11.5)).clicked() {
                        jump_person = Some(wid);
                    }
                }
            });
        }
    });

    // 2. Properties
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Properties & Estates").color(theme::GOLD).strong().size(12.0));
        if person.owned_properties.is_empty() {
            ui.label(RichText::new("Owns no buildings or estates.").color(theme::TEXT_MUTED).size(11.0));
        } else {
            for &pr_id in &person.owned_properties {
                if let Some(pr) = app.world.properties.get(pr_id.index()) {
                    let tag = if pr.is_noble_estate { " [Estate]" } else { "" };
                    let b_tile = app.world.buildings.get(pr.building_id.index()).map(|b| b.tile);
                    let lbl = format!(
                        "- {}{} | Val {}g | Rent {}g/season | {}",
                        pr.kind.label(),
                        tag,
                        pr.estimated_value,
                        pr.rent_per_season,
                        text::plural(pr.tenants.len(), "tenant", "tenants")
                    );
                    if b_tile.is_some() {
                        if ui.link(RichText::new(lbl).size(11.5)).clicked() {
                            jump_tile = b_tile;
                        }
                    } else {
                        ui.label(RichText::new(lbl).size(11.5));
                    }
                }
            }
        }
    });

    // 3. Secrets & Hooks
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Secrets & Hooks").color(theme::INTRIGUE_MAGENTA).strong().size(12.0));
        let my_secrets: Vec<_> = app
            .world
            .secrets
            .iter()
            .filter(|s| s.owner_id == person.id)
            .collect();
        if my_secrets.is_empty() {
            ui.label(RichText::new("No recorded secrets.").color(theme::TEXT_MUTED).size(11.0));
        } else {
            for s in my_secrets {
                let status = if s.exposed { "Exposed" } else { "Hidden" };
                ui.label(
                    RichText::new(format!("• {} ({}) - {}", s.kind.label(), status, s.summary))
                        .color(if s.exposed { theme::BAD_RED } else { theme::INTRIGUE_MAGENTA })
                        .size(11.0),
                );
            }
        }

        let hooks: Vec<_> = app
            .world
            .hooks
            .iter()
            .filter(|h| !h.spent && (h.holder_id == person.id || h.target_id == person.id))
            .collect();
        for h in hooks {
            let role = if h.holder_id == person.id {
                format!("Holds {} Hook on {}", h.strength.label(), app.world.full_name(h.target_id))
            } else {
                format!("Owes {} Hook to {}", h.strength.label(), app.world.full_name(h.holder_id))
            };
            ui.label(RichText::new(format!("• {} ({})", role, h.reason)).color(theme::WARN_AMBER).size(11.0));
        }
    });

    // 4. Relations
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Relations").color(theme::GOLD).strong().size(12.0));
        if person.relations.is_empty() {
            ui.label(RichText::new("No close bonds or sworn rivalries.").color(theme::TEXT_MUTED).size(11.0));
        } else {
            for (&other_id, &rel) in &person.relations {
                let col = match rel {
                    RelationshipKind::Friend | RelationshipKind::BestFriend | RelationshipKind::Lover | RelationshipKind::Mentor | RelationshipKind::Apprentice => theme::GOOD_GREEN,
                    RelationshipKind::Rival | RelationshipKind::Nemesis | RelationshipKind::SwornVengeance => theme::BAD_RED,
                    RelationshipKind::Ward | RelationshipKind::Hostage => theme::WARN_AMBER,
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}:", rel.label())).color(col).size(11.0));
                    if ui.link(RichText::new(app.world.full_name(other_id)).size(11.5)).clicked() {
                        jump_person = Some(other_id);
                    }
                });
            }
        }
    });

    if let Some(tid) = jump_town {
        app.select_town(tid, true);
    } else if let Some(pid) = jump_person {
        app.select_person(pid, false);
    } else if let Some(tile) = jump_tile {
        app.focus_tile(tile, Some(2.0));
    }
}

fn draw_char_mind(app: &mut GenesisApp, ui: &mut egui::Ui, person: &Person) {
    // 1. All 16-Axis Personality Mind Bars (8 dual-sided bipolar axes -100..=100)
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("16-Axis Personality Mind").color(theme::GOLD).strong().size(12.0));
        ui.add_space(3.0);
        let m = person.mind;
        let axes = [
            ("Brave", "Cautious", m.brave_vs_cautious),
            ("Compassionate", "Cruel", m.compassionate_vs_cruel),
            ("Zealous", "Cynical", m.zealous_vs_cynical),
            ("Generous", "Greedy", m.generous_vs_greedy),
            ("Just", "Arbitrary", m.just_vs_arbitrary),
            ("Ambitious", "Content", m.ambitious_vs_content),
            ("Honest", "Deceitful", m.honest_vs_deceitful),
            ("Gregarious", "Shy", m.gregarious_vs_shy),
        ];
        for (pos_lbl, neg_lbl, val) in axes {
            draw_bipolar_bar(ui, neg_lbl, pos_lbl, val);
        }
    });

    // 2. Active Schemes (clickable to open Scheme Inspector!)
    let schemes: Vec<(genesis_sim::SchemeId, String, Color32)> = app
        .world
        .schemes
        .iter()
        .filter(|s| s.active && (s.owner_id == person.id || s.target_id == person.id))
        .map(|s| {
            let target_nm = app.world.full_name(s.target_id);
            let owner_nm = app.world.full_name(s.owner_id);
            let txt = format!(
                "{}: {} -> {} ({}% prog | {}% chance | {}% secrecy | {} agents)",
                s.kind.label(),
                owner_nm,
                target_nm,
                s.progress,
                s.success_chance,
                s.secrecy,
                s.agents.len()
            );
            let col = if s.kind.is_hostile() { theme::BAD_RED } else { theme::GOOD_GREEN };
            (s.id, txt, col)
        })
        .collect();
    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Active Schemes").color(theme::INTRIGUE_MAGENTA).strong().size(12.0));
        if schemes.is_empty() {
            ui.label(RichText::new("No active schemes.").color(theme::TEXT_MUTED).size(11.0));
        } else {
            for (sid, txt, col) in schemes {
                if ui.link(RichText::new(txt).color(col).size(11.0)).clicked() {
                    app.set_selection(Selection::Scheme(sid));
                }
            }
        }
    });

    // 2b. NotableMemoryBank (with CoreMemory highlighted in bright magenta & cross-section dedup!)
    let mut displayed_memory_keys: std::collections::BTreeSet<(u32, String)> = std::collections::BTreeSet::new();
    let norm_mem = |s: &str| -> String {
        s.trim()
            .to_ascii_lowercase()
            .trim_end_matches('.')
            .to_string()
    };
    if let Some(bank) = &person.memory_bank {
        theme::section_card(ui, |ui| {
            ui.label(RichText::new("Notable Memories").color(theme::GOLD_BRIGHT).strong().size(12.0));
            if let Some(core) = &bank.core {
                displayed_memory_keys.insert((core.year, norm_mem(&core.text)));
                egui::Frame::NONE
                    .fill(Color32::from_rgb(64, 18, 58))
                    .stroke(Stroke::new(1.2_f32, Color32::from_rgb(255, 64, 220)))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("CORE MEMORY (Y{} - {})", core.year, format_memory_tag(&core.tag)))
                                .color(Color32::from_rgb(255, 96, 232))
                                .strong()
                                .size(11.0),
                        );
                        ui.label(
                            RichText::new(&core.text)
                                .color(Color32::from_rgb(255, 220, 250))
                                .size(11.0),
                        );
                    });
                ui.add_space(3.0);
            }
            let personal_dedup: Vec<_> = bank
                .personal
                .iter()
                .take(6)
                .filter(|m| displayed_memory_keys.insert((m.year, norm_mem(&m.text))))
                .collect();
            if !personal_dedup.is_empty() {
                ui.label(RichText::new("Personal:").color(theme::GOLD).size(10.5).strong());
                for mem in personal_dedup {
                    ui.label(
                        RichText::new(format!("  Y{} [{}]: {}", mem.year, format_memory_tag(&mem.tag), mem.text))
                            .color(theme::TEXT_PRIMARY)
                            .size(10.5),
                    );
                }
            }
            let world_dedup: Vec<_> = bank
                .world
                .iter()
                .take(6)
                .filter(|m| displayed_memory_keys.insert((m.year, norm_mem(&m.text))))
                .collect();
            if !world_dedup.is_empty() {
                ui.label(RichText::new("World:").color(theme::MYTHIC_CYAN).size(10.5).strong());
                for mem in world_dedup {
                    ui.label(
                        RichText::new(format!("  Y{} [{}]: {}", mem.year, format_memory_tag(&mem.tag), mem.text))
                            .color(theme::TEXT_PRIMARY)
                            .size(10.5),
                    );
                }
            }
        });
    }

    // 3. Epitaph (if deceased) & Deduplicated Memories
    if let Some(ep) = &person.epitaph {
        theme::section_card(ui, |ui| {
            ui.label(RichText::new("Epitaph").color(theme::GOLD_BRIGHT).strong().size(12.0));
            ui.label(RichText::new(ep).italics().color(theme::TEXT_PRIMARY).size(11.5));
        });
    }

    theme::section_card(ui, |ui| {
        ui.label(RichText::new("Memories").color(theme::GOLD).strong().size(12.0));
        let mems: Vec<_> = person
            .memories
            .iter()
            .rev()
            .filter(|m| displayed_memory_keys.insert((m.year, norm_mem(&m.text))))
            .take(25)
            .collect();
        if mems.is_empty() && displayed_memory_keys.is_empty() {
            ui.label(RichText::new("A quiet life so far.").color(theme::TEXT_MUTED).size(11.0));
        } else if mems.is_empty() {
            ui.label(RichText::new("No additional memories beyond Notable Memories above.").color(theme::TEXT_MUTED).size(10.5));
        } else {
            for mem in mems {
                ui.label(
                    RichText::new(format!("Y{} {}: {}", mem.year, mem.season.short(), mem.text))
                        .color(theme::TEXT_PRIMARY)
                        .size(11.0),
                );
            }
        }
    });
}

fn draw_bipolar_bar(ui: &mut egui::Ui, left_neg: &str, right_pos: &str, val: i8) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(left_neg)
                .color(if val < -15 { theme::WARN_AMBER } else { theme::TEXT_MUTED })
                .size(10.5),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(right_pos)
                    .color(if val > 15 { theme::GOLD_BRIGHT } else { theme::TEXT_MUTED })
                    .size(10.5),
            );
        });
    });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(2), theme::BG_DARK);
    let mid_x = rect.center().x;
    let frac = (val as f32 / 100.0).clamp(-1.0, 1.0);
    let half_w = rect.width() * 0.5;
    if frac > 0.0 {
        let fill = Rect::from_min_max(
            Pos2::new(mid_x, rect.min.y),
            Pos2::new(mid_x + half_w * frac, rect.max.y),
        );
        ui.painter().rect_filled(fill, CornerRadius::same(1), theme::GOLD);
    } else if frac < 0.0 {
        let fill = Rect::from_min_max(
            Pos2::new(mid_x + half_w * frac, rect.min.y),
            Pos2::new(mid_x, rect.max.y),
        );
        ui.painter().rect_filled(fill, CornerRadius::same(1), Color32::from_rgb(164, 96, 132));
    }
    ui.painter().line_segment(
        [Pos2::new(mid_x, rect.min.y), Pos2::new(mid_x, rect.max.y)],
        Stroke::new(1.0_f32, theme::TEXT_MUTED),
    );
    ui.add_space(3.0);
}

/// Renders a person's title badge, returning "Regent" instead of the sovereign ruler title
/// when the person governs `title_id` as a Regent rather than holding it directly.
pub fn displayed_person_title(
    world: &genesis_sim::SimWorld,
    person_id: PersonId,
    title_id: genesis_sim::TitleId,
) -> String {
    if world.title(title_id).is_some_and(|t| {
        t.holder != Some(person_id)
            && t.regent
                .as_ref()
                .is_some_and(|r| r.regent_id == person_id)
    }) {
        return "Regent".to_string();
    }
    titles::displayed_ruler_title(world, title_id).to_string()
}

fn draw_diplomatic_hostage_status(
    app: &GenesisApp,
    ui: &mut egui::Ui,
    person: &Person,
    jump_town: &mut Option<TownId>,
) {
    let Some(hostage_of) = person.is_diplomatic_hostage_of else {
        return;
    };
    let captor_title = app.world.title(hostage_of);
    let rnm = captor_title.map(|t| t.name.as_str()).unwrap_or("Realm");
    ui.label(
        RichText::new(format!("Diplomatic Hostage of {}", rnm))
            .color(theme::WARN_AMBER)
            .strong()
            .size(11.5),
    );
    if let Some(cap_town) = captor_title
        .and_then(|t| t.capital_town.or(t.town_id))
        .and_then(|tid| app.world.town(tid))
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Held at:").color(theme::TEXT_MUTED).size(11.0));
            if ui
                .link(
                    RichText::new(format!(
                        "{} ({}, {})",
                        cap_town.name, cap_town.center.0, cap_town.center.1
                    ))
                    .size(11.0),
                )
                .clicked()
            {
                *jump_town = Some(cap_town.id);
            }
        });
    }
}

pub fn format_social_role(world: &genesis_sim::SimWorld, person: &Person) -> String {
    if let Some(primary) = titles::primary_title(world, person.id) {
        return displayed_person_title(world, person.id, primary);
    }
    if titles::is_active_regent(world, person.id) {
        return "Regent".to_string();
    }
    match person.role {
        SocialRole::Child => "Child".to_string(),
        SocialRole::Ruler { primary_title } => {
            displayed_person_title(world, person.id, primary_title)
        }
        SocialRole::Clergy { is_head, .. } => {
            if is_head {
                "Head of Faith".to_string()
            } else {
                "Clergy".to_string()
            }
        }
        SocialRole::LandedNoble { .. } => "Landed Noble".to_string(),
        SocialRole::Burgher { craft, rank } => format!("{} {}", rank.label(), craft.label()),
        SocialRole::Commoner { work } => work.label().to_string(),
        SocialRole::ImpoverishedGentry { .. } => "Impoverished Gentry".to_string(),
        SocialRole::Outcast { kind } => kind.label().to_string(),
    }
}

pub fn describe_activity(world: &genesis_sim::SimWorld, person: &Person) -> String {
    match &person.activity {
        ActivityMode::Dead { year, season, cause } => {
            format!("Deceased (Y{} {} - {})", year, season.short(), cause.label())
        }
        ActivityMode::Imprisoned {
            captor_town,
            ransom_gold,
            ..
        } => {
            let tn = world.town(*captor_town).map(|t| t.name.as_str()).unwrap_or("Dungeon");
            format!("Imprisoned in {} (ransom {}g)", tn, ransom_gold)
        }
        ActivityMode::WildernessExile { banished_from, .. } => {
            let tn = world.town(*banished_from).map(|t| t.name.as_str()).unwrap_or("homeland");
            format!("Exiled in the wilderness (banished from {})", tn)
        }
        ActivityMode::InArmy { .. } => "Marching on campaign with the army".to_string(),
        ActivityMode::AtSea { .. } => "Sailing aboard a vessel at sea".to_string(),
        ActivityMode::InFieldMission { mission } => match mission.kind {
            FieldMissionKind::LandExplore => "Exploring uncharted lands".to_string(),
            FieldMissionKind::SeaExplore => "Charting unknown seas".to_string(),
            FieldMissionKind::SettlerExpedition => "Leading a frontier settler party".to_string(),
            FieldMissionKind::TradeCaravan => "Driving a merchant caravan".to_string(),
            FieldMissionKind::DiplomaticEnvoy => "Carrying diplomatic dispatches".to_string(),
            FieldMissionKind::MythicDelve(_) => "Delving a Mythic Site of Power".to_string(),
            FieldMissionKind::RuinDelve(_) => "Delving an ancient Historical Ruin".to_string(),
            FieldMissionKind::Pilgrimage(_) => "Walking a holy pilgrimage road".to_string(),
            FieldMissionKind::Tournament(_) => "Travelling to a knightly tournament".to_string(),
            FieldMissionKind::RefugeeFlight(_) => "Fleeing war or pestilence".to_string(),
            FieldMissionKind::ExileRefuge(_) => "Seeking refuge abroad".to_string(),
            FieldMissionKind::CampMarch(_) => "Marching with their landless company".to_string(),
            FieldMissionKind::EconomicMigrant => "Migrating in search of wages and hearth".to_string(),
            FieldMissionKind::RefugeeExodus => "Fleeing famine and ruin with family".to_string(),
        },
        ActivityMode::InTown { task } => match task {
            TownTask::Sleeping => "Sleeping, because night has fallen".to_string(),
            TownTask::Working(bid) => {
                let b = world
                    .buildings
                    .get(bid.index())
                    .map(|b| b.kind.label())
                    .unwrap_or("workplace");
                format!("Working at the {}, earning their daily keep", b)
            }
            TownTask::InspectingEstate(bid) => {
                let b = world
                    .buildings
                    .get(bid.index())
                    .map(|b| b.kind.label())
                    .unwrap_or("estate");
                format!("Inspecting their {}, because a landlord sees to what they own", b)
            }
            TownTask::Hauling => "Hauling timber & stone to the scaffold, because the town is building".to_string(),
            TownTask::Foraging => "Foraging in the wilds, because the hearth needs stores".to_string(),
            TownTask::ChoppingWood => "Felling timber in the woods, because hearths and builders need wood".to_string(),
            TownTask::Playing => "Playing outdoors with town children".to_string(),
            TownTask::Exploring => "Scouting the surrounding frontier".to_string(),
            TownTask::Governing => "Holding court in the hall, tending to realm affairs".to_string(),
            TownTask::Preaching => "Preaching to the faithful in the temple".to_string(),
            TownTask::Socializing => "Sharing tales and ale at dusk".to_string(),
            TownTask::Feasting => "Feasting with courtiers in the hall".to_string(),
            TownTask::Patrolling => "Patrolling the streets and gates on night watch".to_string(),
            other => other.describe().to_string(),
        },
    }
}

// ============================================================================
// Culture & Faith Inspectors (Wave 6)
// ============================================================================

fn inspector_nav_header(app: &mut GenesisApp, ui: &mut egui::Ui, title: &str, subtitle: &str) {
    inspector_nav_header_pin(app, ui, title, subtitle, None);
}

fn inspector_nav_header_pin(
    app: &mut GenesisApp,
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    pin_entity: Option<PinnedEntity>,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(214.0);
            ui.label(
                RichText::new(title)
                    .color(theme::TEXT_PRIMARY)
                    .strong()
                    .size(18.0),
            );
            ui.label(RichText::new(subtitle).color(theme::TEXT_MUTED).size(11.0));
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new("X").strong().size(13.0))
                        .min_size(Vec2::new(24.0, 24.0)),
                )
                .clicked()
            {
                app.selection = Selection::None;
            }
            if ui
                .add_enabled(
                    !app.nav_forward.is_empty(),
                    egui::Button::new(RichText::new(">").strong().size(12.0))
                        .min_size(Vec2::new(22.0, 24.0)),
                )
                .on_hover_text("Inspector Forward")
                .clicked()
            {
                app.nav_go_forward();
            }
            if ui
                .add_enabled(
                    !app.nav_back.is_empty(),
                    egui::Button::new(RichText::new("<").strong().size(12.0))
                        .min_size(Vec2::new(22.0, 24.0)),
                )
                .on_hover_text("Inspector Back")
                .clicked()
            {
                app.nav_go_back();
            }
            if let Some(ent) = pin_entity {
                let pinned = app.world.pinned_entities.contains(&ent);
                if ui
                    .add(theme::gold_button(if pinned { "★" } else { "☆" }, pinned).min_size(Vec2::new(24.0, 24.0)))
                    .on_hover_text("Pin/Unpin on Pinboard")
                    .clicked()
                {
                    app.toggle_pinned_entity(ent);
                }
            }
        });
    });
    ui.separator();
}

/// Converts raw internal memory tags like `arc_BorderWarden_0` or `shock_RedDeath_7`
/// into crisp human-readable labels.
pub fn format_memory_tag(tag: &str) -> String {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return "Memory".to_string();
    }
    if let Some(rest) = trimmed.strip_prefix("arc_") {
        let base = rest.split('_').next().unwrap_or(rest);
        return split_camel_case(base);
    }
    if let Some(rest) = trimmed.strip_prefix("shock_") {
        let base = rest.split('_').next().unwrap_or(rest);
        return match base {
            "RedDeath" => "The Red Death".to_string(),
            "VolcanicWinter" => "Volcanic Winter".to_string(),
            "GreatSteppeHorde" => "Great Steppe Horde".to_string(),
            "SchismCouncil" => "Schism Council".to_string(),
            other => split_camel_case(other),
        };
    }
    trimmed.replace('_', " ")
}

fn split_camel_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

pub fn phonetic_profile_label(p: PhoneticProfile) -> &'static str {
    match p {
        PhoneticProfile::NordicHard => "Nordic Hard",
        PhoneticProfile::LatinateFlow => "Latinate Flow",
        PhoneticProfile::SteppeGuttural => "Steppe Guttural",
        PhoneticProfile::CelticMist => "Celtic Mist",
        PhoneticProfile::DesertSibilant => "Desert Sibilant",
        PhoneticProfile::RiverineSoft => "Riverine Soft",
    }
}

pub fn faith_org_label(org: FaithOrganization) -> &'static str {
    match org {
        FaithOrganization::UnorganizedFolk => "Unorganized Folk",
        FaithOrganization::Organized => "Organized",
        FaithOrganization::ReformedSchism => "Reformed Schism",
    }
}

pub fn faith_precept_label(p: FaithPrecept) -> &'static str {
    match p {
        FaithPrecept::CharityFirst => "Charity First",
        FaithPrecept::CrusadingZeal => "Crusading Zeal",
        FaithPrecept::SilentContemplation => "Silent Contemplation",
        FaithPrecept::SacredMerchants => "Sacred Merchants",
        FaithPrecept::AncestorVeneration => "Ancestor Veneration",
        FaithPrecept::PuritanAusterity => "Puritan Austerity",
    }
}

fn clothing_label(s: ClothingStyle) -> &'static str {
    match s {
        ClothingStyle::TunicCloak => "Tunic & Cloak",
        ClothingStyle::QuiltedCoat => "Quilted Coat",
        ClothingStyle::KaftanRobe => "Kaftan Robe",
        ClothingStyle::FurParka => "Fur Parka",
        ClothingStyle::TogaSash => "Toga & Sash",
        ClothingStyle::BrigandineVest => "Brigandine Vest",
    }
}

fn headwear_label(s: HeadwearStyle) -> &'static str {
    match s {
        HeadwearStyle::None => "Bareheaded",
        HeadwearStyle::Hood => "Hood",
        HeadwearStyle::FurCap => "Fur Cap",
        HeadwearStyle::Turban => "Turban",
        HeadwearStyle::Circlet => "Circlet",
        HeadwearStyle::KettleHelm => "Kettle Helm",
    }
}

fn banner_label(s: BannerShape) -> &'static str {
    match s {
        BannerShape::Pennant => "Pennant",
        BannerShape::Swallowtail => "Swallowtail",
        BannerShape::SquareStandard => "Square Standard",
        BannerShape::Gonfalon => "Gonfalon",
        BannerShape::Horsetail => "Horsetail",
    }
}

fn sail_label(s: SailStyle) -> &'static str {
    match s {
        SailStyle::Square => "Square Sail",
        SailStyle::Lateen => "Lateen Sail",
        SailStyle::Junk => "Junk Sail",
    }
}

fn plaza_prop_label(s: PlazaPropStyle) -> &'static str {
    match s {
        PlazaPropStyle::StoneWell => "Stone Well",
        PlazaPropStyle::Runestone => "Runestone",
        PlazaPropStyle::MarketCanopy => "Market Canopy",
        PlazaPropStyle::Fountain => "Fountain",
        PlazaPropStyle::FireBrazier => "Fire Brazier",
        PlazaPropStyle::Obelisk => "Obelisk",
    }
}

fn draw_culture_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, culture_id: CultureId) {
    let Some(cult) = app.world.culture(culture_id).cloned() else {
        app.selection = Selection::None;
        return;
    };

    let status = if let Some(yr) = cult.extinct_year {
        format!("Extinct (Y{})", yr)
    } else {
        format!("Living | Formed Y{}", cult.formed_year.max(cult.created_year))
    };
    inspector_nav_header_pin(
        app,
        ui,
        &cult.name,
        &format!("Culture | {}", status),
        Some(PinnedEntity::Culture(culture_id)),
    );

    ScrollArea::vertical()
        .id_salt(("culture_inspector_scroll", culture_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Identity & Heritage").color(theme::GOLD).strong().size(12.0));
                if let Some(ext) = cult.extinct_year {
                    ui.label(
                        RichText::new(format!("EXTINCT since Year {}", ext))
                            .color(theme::BAD_RED)
                            .strong()
                            .size(11.5),
                    );
                }
                ui.label(
                    RichText::new(format!(
                        "Way of Life: {} | Heritage #{} | Prestige Gravity: {}",
                        cult.way_of_life.label(),
                        cult.heritage_id.0,
                        cult.prestige_gravity
                    ))
                    .color(theme::TEXT_PRIMARY)
                    .size(11.5),
                );
                ui.label(
                    RichText::new(format!(
                        "Phonetics: {} | Dialect Seed: {}",
                        phonetic_profile_label(cult.phonetics),
                        cult.dialect_seed
                    ))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
                );
                if let Some(obs) = cult.obsession {
                    ui.label(
                        RichText::new(format!("Cultural Obsession: {}", obs.label()))
                            .color(theme::MYTHIC_CYAN)
                            .strong()
                            .size(11.5),
                    );
                }
                if let Some((hid, hname)) = app.world.town(cult.homeland_town).map(|h| (h.id, h.name.clone())) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Homeland:").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(&hname).size(11.0)).clicked() {
                            app.select_town(hid, true);
                        }
                    });
                }
            });

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Ethos").color(theme::GOLD).strong().size(12.0));
                let e = cult.ethos;
                for (lbl, val) in [
                    ("Martial", e[0]),
                    ("Mercantile", e[1]),
                    ("Pious", e[2]),
                    ("Traditional", e[3]),
                ] {
                    draw_bipolar_bar(ui, &format!("Low {}", lbl), lbl, val);
                }
            });

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Traditions").color(theme::GOLD).strong().size(12.0));
                if cult.traditions.is_empty() {
                    ui.label(RichText::new("No formal traditions recorded.").color(theme::TEXT_MUTED).size(11.0));
                } else {
                    for tr in &cult.traditions {
                        ui.label(RichText::new(format!("• {}", tr.label())).color(theme::TEXT_PRIMARY).size(11.0));
                    }
                }
            });

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Aesthetics").color(theme::GOLD).strong().size(12.0));
                let a = &cult.aesthetics;
                ui.horizontal(|ui| {
                    let pcol = Color32::from_rgb(a.primary_rgb[0], a.primary_rgb[1], a.primary_rgb[2]);
                    let acol = Color32::from_rgb(a.accent_rgb[0], a.accent_rgb[1], a.accent_rgb[2]);
                    let (pr, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                    ui.painter().rect_filled(pr, 2.0, pcol);
                    ui.painter().rect_stroke(pr, 2.0, Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
                    let (ar, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                    ui.painter().rect_filled(ar, 2.0, acol);
                    ui.painter().rect_stroke(ar, 2.0, Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
                    ui.label(RichText::new("Palette (Primary / Accent)").color(theme::TEXT_MUTED).size(10.5));
                });
                ui.label(
                    RichText::new(format!(
                        "Clothing: {} | Headwear: {}\nBanner: {} | Sail: {}\nPlaza Prop: {}",
                        clothing_label(a.clothing),
                        headwear_label(a.headwear),
                        banner_label(a.banner),
                        sail_label(a.sail),
                        plaza_prop_label(a.plaza_prop),
                    ))
                    .color(theme::TEXT_PRIMARY)
                    .size(11.0),
                );
            });

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Cultural Acceptance").color(theme::GOLD).strong().size(12.0));
                if cult.acceptance.is_empty() {
                    ui.label(RichText::new("No external culture relations yet.").color(theme::TEXT_MUTED).size(11.0));
                } else {
                    let mut rows: Vec<(CultureId, u8)> = cult.acceptance.iter().map(|(&k, &v)| (k, v)).collect();
                    rows.sort_by_key(|a| std::cmp::Reverse(a.1));
                    for (other_id, pct) in rows.into_iter().take(12) {
                        if let Some(oc) = app.world.culture(other_id) {
                            let cname = oc.name.clone();
                            ui.horizontal(|ui| {
                                if ui.link(RichText::new(&cname).size(11.0)).clicked() {
                                    app.select_culture(other_id);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let col = if pct >= 65 {
                                        theme::GOOD_GREEN
                                    } else if pct >= 35 {
                                        theme::WARN_AMBER
                                    } else {
                                        theme::BAD_RED
                                    };
                                    ui.label(RichText::new(format!("{}%", pct)).color(col).strong().size(11.0));
                                });
                            });
                        }
                    }
                }
            });
        });
}

fn draw_faith_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, faith_id: FaithId) {
    let Some(faith) = app.world.faith(faith_id).cloned() else {
        app.selection = Selection::None;
        return;
    };

    inspector_nav_header_pin(
        app,
        ui,
        &faith.name,
        &format!("{} | Founded Y{}", faith_org_label(faith.organization), faith.founded_year),
        Some(PinnedEntity::Faith(faith_id)),
    );

    ScrollArea::vertical()
        .id_salt(("faith_inspector_scroll", faith_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);

            let treasury = app
                .world
                .economy_ledger
                .faith_treasuries
                .get(&faith_id)
                .copied()
                .unwrap_or(0);

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Overview & Authority").color(theme::FAITH_VIOLET).strong().size(12.0));
                ui.label(
                    RichText::new(format!(
                        "Organization: {} {}",
                        faith_org_label(faith.organization),
                        if faith.is_heresy { "(Heresy)" } else { "" }
                    ))
                    .color(theme::TEXT_PRIMARY)
                    .size(11.5),
                );
                ui.label(
                    RichText::new(format!(
                        "Fervor: {}% | Clerical Decadence: {}%",
                        faith.fervor, faith.clerical_decadence
                    ))
                    .color(if faith.clerical_decadence >= 60 { theme::BAD_RED } else { theme::GOOD_GREEN })
                    .size(11.5),
                );
                ui.label(
                    RichText::new(format!("Church Treasury: {} gold", treasury))
                        .color(theme::GOLD_BRIGHT)
                        .size(11.5),
                );
                if let Some(h_id) = faith.liturgical_language_heritage {
                    ui.label(
                        RichText::new(format!("Liturgical Heritage: #{}", h_id.0))
                            .color(theme::TEXT_MUTED)
                            .size(10.5),
                    );
                }
                if let Some(hof) = faith.head_of_faith {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Head of Faith:").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(app.world.full_name(hof)).size(11.0)).clicked() {
                            app.select_person(hof, true);
                        }
                    });
                }
                if let Some(hs_id) = faith.holy_site_town {
                    if let Some(town) = app.world.town(hs_id) {
                        let tname = town.name.clone();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Holy Site:").color(theme::TEXT_MUTED).size(11.0));
                            if ui.link(RichText::new(&tname).color(theme::GOLD_BRIGHT).size(11.0)).clicked() {
                                app.select_town(hs_id, true);
                            }
                        });
                    }
                }
            });

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Doctrines").color(theme::GOLD).strong().size(12.0));
                if faith.doctrines.is_empty() {
                    ui.label(RichText::new("None codified.").color(theme::TEXT_MUTED).size(11.0));
                } else {
                    for d in &faith.doctrines {
                        ui.label(RichText::new(format!("• {}", d.label())).color(theme::TEXT_PRIMARY).size(11.0));
                    }
                }
                if !faith.precepts.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Precepts").color(theme::MYTHIC_CYAN).strong().size(11.5));
                    for p in &faith.precepts {
                        ui.label(RichText::new(format!("• {}", faith_precept_label(*p))).color(theme::TEXT_PRIMARY).size(11.0));
                    }
                }
            });

            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Interfaith Syncretism Matrix").color(theme::GOLD).strong().size(12.0));
                let others: Vec<(FaithId, String, bool, bool)> = app
                    .world
                    .faiths
                    .iter()
                    .filter(|f| f.id != faith_id)
                    .map(|of| {
                        let is_sync = faith.syncretic_with.contains(&of.id)
                            || of.syncretic_with.contains(&faith_id);
                        let is_kin = faith.parent_faith == Some(of.id)
                            || of.parent_faith == Some(faith_id);
                        (of.id, of.name.clone(), is_sync, is_kin)
                    })
                    .collect();
                if others.is_empty() {
                    ui.label(RichText::new("No other faiths founded yet.").color(theme::TEXT_MUTED).size(11.0));
                } else {
                    for (of_id, of_name, is_sync, is_kin) in others {
                        let (badge, col) = if is_sync {
                            ("Syncretic", theme::GOOD_GREEN)
                        } else if is_kin {
                            ("Schism Kin", theme::WARN_AMBER)
                        } else {
                            ("Rival", theme::BAD_RED)
                        };
                        ui.horizontal(|ui| {
                            if ui.link(RichText::new(&of_name).size(11.0)).clicked() {
                                app.select_faith(of_id);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(badge).color(col).strong().size(10.5));
                            });
                        });
                    }
                }
            });
        });
}

// ============================================================================
// Landmark, Mythic Site, Historic Site & Ruin Inspectors (Wave 6B)
// ============================================================================

fn draw_landmark_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, lm_id: u16) {
    let Some(lm) = app.world.landmarks.iter().find(|l| l.id == lm_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    let region_name = app
        .world
        .regions
        .get(lm.region_id.index())
        .map(|r| r.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Uncharted Wilds".to_string());
    inspector_nav_header(
        app,
        ui,
        &lm.name,
        &format!("{} | {}", lm.kind.label(), region_name),
    );
    ScrollArea::vertical()
        .id_salt(("landmark_inspector", lm_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Geographic Landmark").color(theme::GOLD_BRIGHT).strong().size(12.0));
                ui.label(RichText::new(format!("Coordinates: ({}, {})", lm.tile.0, lm.tile.1)).color(theme::TEXT_MUTED).size(11.0));
                if let Some(dy) = lm.discovered_year {
                    ui.label(RichText::new(format!("Discovered: Year {}", dy)).color(theme::TEXT_PRIMARY).size(11.5));
                }
                if let Some(owner_id) = lm.owner_realm {
                    let oname = app
                        .world
                        .title(owner_id)
                        .map(|t| titles::strip_tier_prefix(&t.name))
                        .unwrap_or_else(|| "Unknown Realm".to_string());
                    let cap_opt = app.world.title(owner_id).and_then(|t| t.capital_town);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Owner Realm:").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(oname).color(theme::GOLD_BRIGHT).size(11.0)).clicked() {
                            if let Some(cap) = cap_opt {
                                app.select_town(cap, true);
                            }
                        }
                    });
                } else {
                    ui.label(RichText::new("Owner Realm: Unclaimed").color(theme::TEXT_MUTED).size(11.0));
                }
                if ui.add(theme::gold_button("Center Camera", false)).clicked() {
                    app.focus_tile(lm.tile, Some(2.0));
                }
            });
        });
}

fn draw_mythic_site_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, site_id: SiteId) {
    let Some(site) = app.world.mythic_sites.get(site_id.index()).cloned() else {
        app.selection = Selection::None;
        return;
    };
    inspector_nav_header(
        app,
        ui,
        site.kind.name(),
        "Mythic Site of Power",
    );
    ScrollArea::vertical()
        .id_salt(("mythic_site_inspector", site_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Lore & Mechanical Effect").color(theme::MYTHIC_CYAN).strong().size(12.0));
                ui.label(RichText::new(site.kind.effect_summary()).color(theme::TEXT_PRIMARY).size(11.5));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Coordinates: ({}, {}) | Delves Completed: {} | Vault Era: {}",
                        site.tile.0, site.tile.1, site.delves_completed, site.vault_era
                    ))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
                );
                if site.cooldown_until_year > app.world.clock.year {
                    ui.label(
                        RichText::new(format!("Cooldown until Year {}", site.cooldown_until_year))
                            .color(theme::WARN_AMBER)
                            .size(11.0),
                    );
                }
                if let Some(ctrl_id) = site.controlling_town {
                    if let Some((cid, cname)) = app.world.town(ctrl_id).map(|t| (t.id, t.name.clone())) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Controlled by:").color(theme::TEXT_MUTED).size(11.0));
                            if ui.link(RichText::new(cname).color(theme::GOLD_BRIGHT).size(11.0)).clicked() {
                                app.select_town(cid, true);
                            }
                        });
                    }
                } else {
                    ui.label(RichText::new("Controlled by: Unclaimed").color(theme::TEXT_MUTED).size(11.0));
                }
                if ui.add(theme::gold_button("Center Camera", false)).clicked() {
                    app.focus_tile(site.tile, Some(2.0));
                }
            });
        });
}

fn draw_historic_site_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, hs_id: u32) {
    let Some(hs) = app.world.historic_sites.iter().find(|h| h.id == hs_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    inspector_nav_header(
        app,
        ui,
        &hs.name,
        &format!("Historic Site | Year {}", hs.year),
    );
    ScrollArea::vertical()
        .id_salt(("historic_site_inspector", hs_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Historical Record").color(theme::GOLD).strong().size(12.0));
                if !hs.description.is_empty() {
                    ui.label(RichText::new(&hs.description).color(theme::TEXT_PRIMARY).size(11.5));
                }
                if hs.casualties > 0 {
                    ui.label(
                        RichText::new(format!("Casualties: {}", hs.casualties))
                            .color(theme::BAD_RED)
                            .strong()
                            .size(11.5),
                    );
                }
                ui.label(
                    RichText::new(format!("Coordinates: ({}, {})", hs.tile.0, hs.tile.1))
                        .color(theme::TEXT_MUTED)
                        .size(11.0),
                );
                if ui.add(theme::gold_button("Center Camera", false)).clicked() {
                    app.focus_tile(hs.tile, Some(2.0));
                }
            });
        });
}

fn draw_ruin_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, ruin_id: RuinId) {
    let Some(ruin) = app.world.ruins.get(ruin_id.index()).cloned() else {
        app.selection = Selection::None;
        return;
    };
    inspector_nav_header(
        app,
        ui,
        &format!("Ruins of {}", ruin.old_town_name),
        &format!("Y{} - Y{} | {}", ruin.founded_year, ruin.fell_year, if ruin.resettled { "Resettled" } else { "Abandoned" }),
    );
    ScrollArea::vertical()
        .id_salt(("ruin_inspector", ruin_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Cause of Fall").color(theme::BAD_RED).strong().size(12.0));
                ui.label(RichText::new(&ruin.fall_cause).color(theme::TEXT_PRIMARY).size(11.5));
                ui.add_space(4.0);
                ui.label(RichText::new("Buried Remnants").color(theme::WARN_AMBER).strong().size(11.5));
                ui.label(
                    RichText::new(format!(
                        "Gold: {}g | Stone: {} | Lost Techs: {} | Artifacts: {} | Delves: {}",
                        ruin.buried_gold,
                        ruin.buried_stone,
                        ruin.lost_techs.len(),
                        ruin.buried_artifacts.len(),
                        ruin.delved_count
                    ))
                    .color(theme::TEXT_MUTED)
                    .size(11.0),
                );
                if ui.add(theme::gold_button("Center Camera", false)).clicked() {
                    app.focus_tile(ruin.tile, Some(2.0));
                }
            });
        });
}

// ============================================================================
// Wave 6C Non-State & Intrigue Inspectors
// (Guild, Domicile, SpyNetwork, Camp, TradePost, Scheme)
// ============================================================================

fn draw_guild_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, guild_id: GuildId) {
    let Some(guild) = app.world.guilds.iter().find(|g| g.id == guild_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    inspector_nav_header(
        app,
        ui,
        &guild.name,
        &format!("{} Guild | Power {}%", guild.kind.label(), guild.power),
    );
    ScrollArea::vertical()
        .id_salt(("guild_inspector", guild_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Treasury & Leadership").color(theme::GOLD).strong().size(12.0));
                ui.label(
                    RichText::new(format!("Treasury: {} gold | Members: {}", guild.treasury, guild.members.len()))
                        .color(theme::GOLD_BRIGHT)
                        .size(11.5),
                );
                if let Some(gm) = guild.guildmaster {
                    let gname = app.world.full_name(gm);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Guildmaster:").color(theme::TEXT_MUTED).size(11.0));
                        if ui.link(RichText::new(gname).size(11.0)).clicked() {
                            app.select_person(gm, true);
                        }
                    });
                }
            });
            theme::section_card(ui, |ui| {
                ui.label(RichText::new(format!("Chapters ({})", guild.chapters.len())).color(theme::GOLD).strong().size(12.0));
                for &tid in &guild.chapters {
                    if let Some((id, name)) = app.world.town(tid).map(|t| (t.id, t.name.clone())) {
                        let striking = guild.striking_towns.contains(&tid);
                        ui.horizontal(|ui| {
                            if ui.link(RichText::new(name).size(11.0)).clicked() {
                                app.select_town(id, true);
                            }
                            if striking {
                                ui.label(RichText::new("[STRIKE]").color(theme::BAD_RED).strong().size(10.0));
                            }
                        });
                    }
                }
            });
            if !guild.members.is_empty() {
                theme::section_card(ui, |ui| {
                    ui.label(RichText::new(format!("Members ({})", guild.members.len())).color(theme::GOLD).strong().size(12.0));
                    for &pid in guild.members.iter().take(16) {
                        let pname = app.world.full_name(pid);
                        if ui.link(RichText::new(pname).size(11.0)).clicked() {
                            app.select_person(pid, true);
                        }
                    }
                });
            }
        });
}

fn draw_domicile_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, dom_id: u32) {
    let Some(dom) = app.world.domiciles.iter().find(|d| d.id == dom_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    let kind_lbl = match dom.kind {
        genesis_sim::DomicileKind::AdventurerCamp => "Adventurer Camp",
        genesis_sim::DomicileKind::OutlawHideout => "Outlaw Hideout",
        genesis_sim::DomicileKind::MonasticHermitage => "Monastic Hermitage",
        genesis_sim::DomicileKind::MerchantCaravanserai => "Merchant Caravanserai",
    };
    let purpose_lbl = match dom.purpose {
        genesis_sim::CampPurpose::RelicDelving => "Relic Delving",
        genesis_sim::CampPurpose::MercenaryService => "Mercenary Service",
        genesis_sim::CampPurpose::Raiding => "Raiding",
        genesis_sim::CampPurpose::Preaching => "Preaching",
        genesis_sim::CampPurpose::Trading => "Trading",
    };
    inspector_nav_header(app, ui, &dom.name, &format!("{} | {}", kind_lbl, purpose_lbl));
    ScrollArea::vertical()
        .id_salt(("domicile_inspector", dom_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Treasury: {}g | Provisions: {} | Founded Y{}",
                        dom.treasury, dom.provisions, dom.founded_year
                    ))
                    .color(theme::GOLD_BRIGHT)
                    .size(11.5),
                );
                let lname = app.world.full_name(dom.leader_id);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Leader:").color(theme::TEXT_MUTED).size(11.0));
                    if ui.link(RichText::new(lname).size(11.0)).clicked() {
                        app.select_person(dom.leader_id, true);
                    }
                });
                if ui.add(theme::gold_button("Center Camera", false)).clicked() {
                    app.focus_tile(dom.tile, Some(2.0));
                }
            });
            theme::section_card(ui, |ui| {
                ui.label(RichText::new(format!("Members ({})", dom.members.len())).color(theme::MYTHIC_CYAN).strong().size(12.0));
                for &pid in dom.members.iter().take(20) {
                    let pname = app.world.full_name(pid);
                    if ui.link(RichText::new(pname).size(11.0)).clicked() {
                        app.select_person(pid, true);
                    }
                }
            });
        });
}

fn draw_spy_network_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, sn_id: u32) {
    let Some(sn) = app.world.spy_networks.iter().find(|s| s.id == sn_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    let owner_name = app
        .world
        .title(sn.owner_realm)
        .map(|t| titles::strip_tier_prefix(&t.name))
        .unwrap_or_else(|| "Unknown Realm".to_string());
    let target_name = app
        .world
        .town(sn.target_town)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Unknown Town".to_string());
    inspector_nav_header(
        app,
        ui,
        &format!("Spy Network: {}", target_name),
        &format!("Run by {}", owner_name),
    );
    ScrollArea::vertical()
        .id_salt(("spy_net_inspector", sn_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Strength: {}% | Operations Completed: {}",
                        sn.strength, sn.ops_completed
                    ))
                    .color(if sn.compromised { theme::BAD_RED } else { theme::INTRIGUE_MAGENTA })
                    .strong()
                    .size(11.5),
                );
                if sn.compromised {
                    ui.label(RichText::new("STATUS: COMPROMISED (rebuilding cells)").color(theme::BAD_RED).strong().size(11.0));
                }
                if let Some(last) = &sn.last_operation {
                    ui.label(RichText::new(format!("Last Operation: {}", last)).color(theme::TEXT_PRIMARY).size(11.0));
                }
                if ui.small_button(format!("Inspect Target: {}", target_name)).clicked() {
                    app.select_town(sn.target_town, true);
                }
            });
            theme::section_card(ui, |ui| {
                ui.label(RichText::new("Operation Log").color(theme::GOLD).strong().size(12.0));
                if sn.operation_log.is_empty() {
                    ui.label(RichText::new("No covert operations logged yet.").color(theme::TEXT_MUTED).size(11.0));
                } else {
                    for line in sn.operation_log.iter().rev().take(16) {
                        ui.label(RichText::new(format!("• {}", line)).color(theme::TEXT_PRIMARY).size(10.5));
                    }
                }
            });
        });
}

fn draw_camp_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, camp_id: CampId) {
    let Some(camp) = app.world.camps.iter().find(|c| c.id == camp_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    inspector_nav_header(app, ui, &camp.name, &format!("Landless Camp ({} members)", camp.members.len()));
    ScrollArea::vertical()
        .id_salt(("camp_inspector", camp_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Treasury: {}g | Rations: {} days",
                        camp.treasury, camp.rations_days
                    ))
                    .color(theme::GOLD_BRIGHT)
                    .size(11.5),
                );
                let lname = app.world.full_name(camp.leader_id);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Leader:").color(theme::TEXT_MUTED).size(11.0));
                    if ui.link(RichText::new(lname).size(11.0)).clicked() {
                        app.select_person(camp.leader_id, true);
                    }
                });
                if ui.add(theme::gold_button("Center Camera", false)).clicked() {
                    app.focus_tile(camp.tile, Some(2.0));
                }
            });
            theme::section_card(ui, |ui| {
                ui.label(RichText::new(format!("Members ({})", camp.members.len())).color(theme::GOLD).strong().size(12.0));
                for &pid in camp.members.iter().take(20) {
                    let pname = app.world.full_name(pid);
                    if ui.link(RichText::new(pname).size(11.0)).clicked() {
                        app.select_person(pid, true);
                    }
                }
            });
        });
}

fn draw_trade_post_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, tp_id: u32) {
    let Some(tp) = app.world.trade_posts.iter().find(|t| t.id == tp_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    let owner_name = app
        .world
        .title(tp.owner_realm)
        .map(|t| titles::strip_tier_prefix(&t.name))
        .unwrap_or_else(|| "Unknown Realm".to_string());
    let host_name = app
        .world
        .town(tp.host_town)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Unknown Town".to_string());
    inspector_nav_header(
        app,
        ui,
        &format!("Trade Post in {}", host_name),
        &format!("Owned by {}", owner_name),
    );
    ScrollArea::vertical()
        .id_salt(("trade_post_inspector", tp_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Status: {} | Built Y{} | Seasonal Revenue: +{}g",
                        if tp.active { "Active" } else { "Closed" },
                        tp.built_year,
                        tp.seasonal_revenue
                    ))
                    .color(if tp.active { theme::GOOD_GREEN } else { theme::TEXT_MUTED })
                    .strong()
                    .size(11.5),
                );
                if ui.small_button(format!("Inspect Host Town: {}", host_name)).clicked() {
                    app.select_town(tp.host_town, true);
                }
            });
        });
}

fn draw_scheme_inspector(app: &mut GenesisApp, ui: &mut egui::Ui, scheme_id: SchemeId) {
    let Some(s) = app.world.schemes.iter().find(|sc| sc.id == scheme_id).cloned() else {
        app.selection = Selection::None;
        return;
    };
    inspector_nav_header(
        app,
        ui,
        s.kind.label(),
        &format!("{} | Started Y{}", if s.active { "Active Scheme" } else { "Ended" }, s.started_year),
    );
    ScrollArea::vertical()
        .id_salt(("scheme_inspector", scheme_id.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(INSPECTOR_WIDTH - 28.0);
            theme::section_card(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Progress: {}% | Success Chance: {}% | Secrecy: {}%",
                        s.progress, s.success_chance, s.secrecy
                    ))
                    .color(if s.kind.is_hostile() { theme::BAD_RED } else { theme::GOOD_GREEN })
                    .strong()
                    .size(11.5),
                );
                let owner_nm = app.world.full_name(s.owner_id);
                let target_nm = app.world.full_name(s.target_id);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Initiator:").color(theme::TEXT_MUTED).size(11.0));
                    if ui.link(RichText::new(owner_nm).size(11.0)).clicked() {
                        app.select_person(s.owner_id, true);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Target:").color(theme::TEXT_MUTED).size(11.0));
                    if ui.link(RichText::new(target_nm).size(11.0)).clicked() {
                        app.select_person(s.target_id, true);
                    }
                });
            });
            theme::section_card(ui, |ui| {
                ui.label(RichText::new(format!("Agents Involved ({})", s.agents.len())).color(theme::INTRIGUE_MAGENTA).strong().size(12.0));
                if s.agents.is_empty() {
                    ui.label(RichText::new("No co-conspirators recruited yet.").color(theme::TEXT_MUTED).size(11.0));
                } else {
                    for &aid in &s.agents {
                        let aname = app.world.full_name(aid);
                        if ui.link(RichText::new(aname).size(11.0)).clicked() {
                            app.select_person(aid, true);
                        }
                    }
                }
            });
        });
}
