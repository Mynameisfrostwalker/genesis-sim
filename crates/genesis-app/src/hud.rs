//! Responsive Zero-Overlap CK3 HUD:
//! - Auto-responsive Top Bar (zero clipping down to 800px width)
//! - Inhabit Mode Strip (Title, Stress bar, Active Scheme, Daily Order, Follow/Free, Ascend)
//! - Top-Center 3-Line Causal Chronicle Ticker (shifted clear of Right Inspector & hidden behind modals)
//! - Watchlist (`* Pin`) Side Chip
//! - Bottom-Left 2x3 Map Modes + Live Clickable/Draggable Minimap + Contextual Legend (auto-hidden under modals)
//! - Bottom-Center 12 God Powers / Contextual Inhabit Role Action Bar with tooltips STRICTLY ABOVE the bar!

use crate::app::{
    map_mode_label, rgba_to_color_image, ActiveModal, GenesisApp, HistoryTab, PlacesTab,
    Selection, SimSpeed, TargetPickerKind, ALL_ART_MAP_MODES,
};
use crate::theme;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Margin, Order, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, TextureOptions, Vec2,
};
use genesis_art::MapMode as ArtMapMode;
use genesis_sim::{
    titles, AutoSlowFilter, DailyOrder, GodPower, PlayerCommand, RoleBarKind, WatchPin,
};

pub fn draw_top_bar(app: &mut GenesisApp, ctx: &egui::Context) {
    let screen_w = ctx.screen_rect().width();
    let compact_mode = screen_w < 960.0;
    let medium_mode = screen_w < 1150.0;

    egui::TopBottomPanel::top("top_bar")
        .exact_height(34.0)
        .frame(
            egui::Frame::NONE
                .fill(theme::BG_PRIMARY)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(Margin::symmetric(8, 4)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = if compact_mode { 3.0_f32 } else { 5.0_f32 };

                // --- Left Status Readout (adapts gracefully so it NEVER collides with controls!) ---
                let era = app.world.highest_era();
                let clk = app.world.clock;
                let pop = app.world.living_population();
                let towns = app.world.living_town_count();

                let status_resp = if compact_mode {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("E{}", era as u8)).color(theme::GOLD).strong().size(12.0));
                        ui.label(RichText::new(format!("Y{} {} D{}", clk.year, clk.season.short(), clk.day_in_season)).color(theme::TEXT_PRIMARY).size(11.5));
                        ui.label(RichText::new(format!("| {}/{}", pop, towns)).color(theme::TEXT_MUTED).size(11.5));
                    })
                    .response
                } else if medium_mode {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(era.roman()).color(theme::GOLD).strong().size(12.5));
                        ui.label(RichText::new(format!("Y{} {} D{} {}", clk.year, clk.season.short(), clk.day_in_season, clk.phase.label())).color(theme::TEXT_PRIMARY).size(12.0));
                        ui.label(RichText::new(format!("Pop {} | Towns {}", pop, towns)).color(theme::TEXT_MUTED).size(12.0));
                    })
                    .response
                } else {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(era.roman()).color(theme::GOLD).strong().size(13.0));
                        ui.label(RichText::new("|").color(theme::BORDER));
                        ui.label(
                            RichText::new(format!(
                                "Y{} {} D{} {}",
                                clk.year,
                                clk.season.label(),
                                clk.day_in_season,
                                clk.phase.label()
                            ))
                            .color(theme::TEXT_PRIMARY)
                            .size(12.5),
                        );
                        ui.label(RichText::new("|").color(theme::BORDER));
                        ui.label(RichText::new(format!("Pop {}", pop)).color(theme::TEXT_PRIMARY).size(12.5));
                        ui.label(RichText::new("|").color(theme::BORDER));
                        ui.label(RichText::new(format!("Towns {}", towns)).color(theme::TEXT_PRIMARY).size(12.5));
                    })
                    .response
                };

                status_resp.on_hover_ui(|ui| {
                    ui.label(RichText::new(format!("World Era: {} - {}", era.roman(), era.title())).color(theme::GOLD).strong());
                    ui.label(format!(
                        "Geography: {} | {} | {}",
                        app.world.preset.label(),
                        app.world.rules.map_size.label(),
                        app.world.rules.mysticism.label()
                    ));
                    ui.label(format!("Climate: {} | Weather: {}", app.world.climate.cycle.label(), app.world.climate.global_weather.label()));
                    ui.label(format!("Seed: {} | Active Wars: {} | Milestones: {}/7", app.world.seed, app.world.active_wars.len(), app.world.milestones_count()));
                });

                // --- Right-aligned Controls ---
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = if compact_mode { 2.5_f32 } else { 4.0_f32 };

                    // Far-Right Utility Buttons (reverse order because right_to_left!)
                    if ui.add(theme::gold_button("?", app.active_modal == ActiveModal::Help)).clicked() {
                        app.active_modal = if app.active_modal == ActiveModal::Help {
                            ActiveModal::None
                        } else {
                            ActiveModal::Help
                        };
                    }
                    if ui.add(theme::gold_button("New", matches!(app.active_modal, ActiveModal::NewWorld | ActiveModal::NewWorldConfirm { .. }))).clicked() {
                        app.active_modal = ActiveModal::NewWorld;
                    }
                    if ui.add(theme::gold_button("Save", app.active_modal == ActiveModal::SaveLoad)).clicked() {
                        app.active_modal = ActiveModal::SaveLoad;
                    }
                    if ui.add(theme::gold_button("History", matches!(app.active_modal, ActiveModal::History(_)))).clicked() {
                        app.active_modal = ActiveModal::History(HistoryTab::Timeline);
                    }
                    if ui.add(theme::gold_button("Places", matches!(app.active_modal, ActiveModal::Places(_)))).clicked() {
                        app.active_modal = ActiveModal::Places(PlacesTab::Towns);
                    }

                    ui.separator();

                    // Speed Controls (reverse order: 100x .. Pause)
                    for spd in [
                        SimSpeed::X100,
                        SimSpeed::X10,
                        SimSpeed::X5,
                        SimSpeed::X2,
                        SimSpeed::X1,
                    ] {
                        let active = app.speed == spd;
                        if ui.add(theme::gold_button(spd.label(), active)).clicked() {
                            app.speed = spd;
                        }
                    }
                    let pause_label = if app.speed == SimSpeed::Paused { "Play" } else { "Pause" };
                    if ui.add(theme::gold_button(pause_label, app.speed == SimSpeed::Paused)).clicked() {
                        if app.speed == SimSpeed::Paused {
                            app.speed = if app.prev_speed == SimSpeed::Paused {
                                SimSpeed::X1
                            } else {
                                app.prev_speed
                            };
                        } else {
                            app.prev_speed = app.speed;
                            app.speed = SimSpeed::Paused;
                        }
                    }

                    ui.separator();

                    // Auto-slow filter gear button + toggle
                    if ui
                        .add(theme::gold_button("Filter", app.show_auto_slow_popover))
                        .on_hover_text("Auto-slow event filter")
                        .clicked()
                    {
                        app.show_auto_slow_popover = !app.show_auto_slow_popover;
                    }
                    let auto_label = if compact_mode {
                        if app.world.auto_slow_enabled { "Slow:On" } else { "Slow:Off" }
                    } else if app.world.auto_slow_enabled {
                        "Auto-slow on"
                    } else {
                        "Auto-slow off"
                    };
                    if ui.add(theme::gold_button(auto_label, app.world.auto_slow_enabled)).clicked() {
                        let next_enabled = !app.world.auto_slow_enabled;
                        let filter = app.world.auto_slow_filter;
                        app.execute_cmd(PlayerCommand::SetAutoSlow {
                            enabled: next_enabled,
                            filter,
                        });
                    }

                    // Prayers button with live unanswered badge + Divine Favour & Aspect
                    let pending_prayers = app
                        .world
                        .prayers
                        .iter()
                        .filter(|p| p.answered.is_none())
                        .count();
                    let aspect_lbl = match app.world.divine_aspect {
                        genesis_sim::DivineAspect::Merciful => "Merciful",
                        genesis_sim::DivineAspect::Wrathful => "Wrathful",
                        genesis_sim::DivineAspect::Arcane => "Arcane",
                    };
                    let prayer_text = if compact_mode {
                        if pending_prayers > 0 {
                            format!("Pray ({}) · {}", pending_prayers, app.world.divine_favour)
                        } else {
                            format!("Pray · {}", app.world.divine_favour)
                        }
                    } else if pending_prayers > 0 {
                        format!(
                            "Prayers ({}) · Favour {} ({})",
                            pending_prayers, app.world.divine_favour, aspect_lbl
                        )
                    } else {
                        format!(
                            "Prayers · Favour {} ({})",
                            app.world.divine_favour, aspect_lbl
                        )
                    };
                    if ui
                        .add(theme::gold_button(
                            prayer_text,
                            app.active_modal == ActiveModal::Prayers || pending_prayers > 0,
                        ))
                        .clicked()
                    {
                        app.active_modal = if app.active_modal == ActiveModal::Prayers {
                            ActiveModal::None
                        } else {
                            ActiveModal::Prayers
                        };
                    }
                });
            });
        });

    // Auto-slow filter popover cleanly anchored below Top Bar (auto-hidden when modals open!)
    if app.show_auto_slow_popover && !app.is_modal_blocking_overlays() {
        egui::Area::new(egui::Id::new("auto_slow_popover"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::new((screen_w * 0.42).max(160.0), 38.0))
            .show(ctx, |ui| {
                theme::modal_frame().inner_margin(Margin::same(8)).show(ui, |ui| {
                    ui.set_width(220.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Auto-Slow Filter").color(theme::GOLD).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("X").clicked() {
                                app.show_auto_slow_popover = false;
                            }
                        });
                    });
                    ui.separator();
                    let filters = [
                        (AutoSlowFilter::MyHouse, "My House & Bloodline"),
                        (AutoSlowFilter::MyRealmAndWars, "My Realm & Wars"),
                        (AutoSlowFilter::MythicAndOmens, "Mythic Sites & Omens"),
                        (AutoSlowFilter::AllMajorWorld, "All Major World Events"),
                    ];
                    for (flt, label) in filters {
                        let sel = app.world.auto_slow_filter == flt;
                        if ui.selectable_label(sel, label).clicked() {
                            app.execute_cmd(PlayerCommand::SetAutoSlow {
                                enabled: true,
                                filter: flt,
                            });
                            app.show_auto_slow_popover = false;
                        }
                    }
                });
            });
    }
}

pub fn draw_floating_hud(app: &mut GenesisApp, ctx: &egui::Context) {
    let modal_blocking = app.is_modal_blocking_overlays();
    let canvas = app.world_canvas_rect;

    // 1. Inhabit Mode Strip (cleanly docked directly below Top Bar on top-left)
    if let Some(pid) = app.world.inhabited_person {
        draw_inhabit_strip(app, ctx, pid, canvas);
    }

    // 2. Auto-Slow Alert Strip
    if !modal_blocking && app.world.auto_slow_alert.is_some() {
        draw_auto_slow_alert(app, ctx, canvas);
    }

    // 3. Top-Center 3-Line Causal Chronicle Ticker (shifted clear of Right Inspector & hidden under modals!)
    if !modal_blocking {
        draw_chronicle_ticker(app, ctx, canvas);
    }

    // 4. Pinboard (`* Pin`) Compact Side Chip (watch_pins + pinned_entities)
    if !modal_blocking && (!app.world.watch_pins.is_empty() || !app.world.pinned_entities.is_empty()) {
        draw_watchlist_chip(app, ctx, canvas);
    }

    // 5. Bottom-Left Map Modes + Minimap + Region Hover + Contextual Legend (Legend auto-hidden under modals!)
    draw_bottom_left_panel(app, ctx, canvas, modal_blocking);

    // 6. Bottom-Center 12 God Powers / Contextual Role Action Bar (Tooltips strictly ABOVE bar!)
    if !modal_blocking {
        draw_bottom_action_bar(app, ctx, canvas);
    }

    // 6a. Opt-in Hands of Fate God Tools Bar (ONLY rendered when rules.god_tools_enabled == true)
    if !modal_blocking && app.world.rules.god_tools_enabled {
        draw_hands_of_fate_bar(app, ctx, canvas);
    }

    // 6b. Rich Unity-Style Tile / Farm / Building / Site / Ruin Hover Tooltip
    if !modal_blocking {
        draw_rich_tile_tooltip(app, ctx, canvas);
    }

    // 7. Toast Feedback Stack
    draw_toasts(app, ctx, canvas);
}

fn draw_hands_of_fate_bar(app: &mut GenesisApp, ctx: &egui::Context, canvas: Rect) {
    let selected_town = match app.selection {
        Selection::Town(tid) => Some(tid),
        Selection::Person(pid) => app.world.person(pid).map(|p| p.home_town),
        _ => None,
    }
    .or_else(|| app.world.towns.iter().find(|t| t.alive).map(|t| t.id));
    let other_town = selected_town.and_then(|st| {
        app.world
            .towns
            .iter()
            .find(|t| t.alive && t.id != st)
            .map(|t| t.id)
    });

    egui::Area::new(egui::Id::new("hands_of_fate_bar"))
        .order(Order::Middle)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(Pos2::new(canvas.center().x, (canvas.max.y - 68.0).max(120.0)))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(44, 18, 52, 238))
                .stroke(Stroke::new(1.2_f32, Color32::from_rgb(220, 120, 255)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.label(
                            RichText::new("Hands of Fate")
                                .color(Color32::from_rgb(245, 190, 255))
                                .strong()
                                .size(11.0),
                        );
                        if let Some(tid) = selected_town {
                            if ui
                                .add(theme::gold_button("Bless Town", false))
                                .on_hover_text("God Tool: Bless the selected town")
                                .clicked()
                            {
                                app.execute_cmd(PlayerCommand::GodToolBlessTown { town_id: tid });
                            }
                            if ui
                                .add(theme::gold_button("Drought", false))
                                .on_hover_text("God Tool: Trigger a drought in the selected town")
                                .clicked()
                            {
                                app.execute_cmd(PlayerCommand::GodToolTriggerDrought { town_id: tid });
                            }
                            if ui
                                .add(theme::gold_button("Prophet", false))
                                .on_hover_text("God Tool: Inspire a prophet in the selected town")
                                .clicked()
                            {
                                app.execute_cmd(PlayerCommand::GodToolInspireProphet { town_id: tid });
                            }
                            if let Some(tb) = other_town {
                                if ui
                                    .add(theme::gold_button("Border Feud", false))
                                    .on_hover_text("God Tool: Spark a border feud between two towns")
                                    .clicked()
                                {
                                    app.execute_cmd(PlayerCommand::GodToolSparkBorderFeud {
                                        town_a: tid,
                                        town_b: tb,
                                    });
                                }
                            }
                        }
                        ui.separator();
                        for card in genesis_sim::ShockCard::ALL {
                            if ui
                                .small_button(card.label())
                                .on_hover_text("God Tool: Trigger Black Swan Shock Card")
                                .clicked()
                            {
                                app.execute_cmd(PlayerCommand::GodToolTriggerShock { card });
                            }
                        }
                    });
                });
        });
}

fn draw_inhabit_strip(app: &mut GenesisApp, ctx: &egui::Context, pid: genesis_sim::PersonId, canvas: Rect) {
    let Some(person) = app.world.person(pid).cloned() else {
        return;
    };
    let full_name = app.world.full_name(pid);
    let house_name = app
        .world
        .house(person.house_id)
        .map(|h| h.name.clone())
        .unwrap_or_default();
    let title_prefix = titles::primary_title(&app.world, pid)
        .map(|tid| format!("{} ", crate::inspector::displayed_person_title(&app.world, pid, tid)))
        .unwrap_or_default();

    let active_scheme = app
        .world
        .schemes
        .iter()
        .find(|s| s.active && s.owner_id == pid)
        .map(|s| format!("{} ({}%)", s.kind.label(), s.progress));

    let strip_w = (canvas.width() - 16.0).clamp(320.0, 920.0);
    egui::Area::new(egui::Id::new("inhabit_mode_strip"))
        .order(Order::Middle)
        .fixed_pos(Pos2::new(canvas.min.x + 8.0, canvas.min.y + 4.0))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(28, 34, 48, 245))
                .stroke(Stroke::new(1.2_f32, theme::GOLD))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_max_width(strip_w);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let name_label = if house_name.is_empty() {
                            format!("Inhabiting {}{}", title_prefix, full_name)
                        } else {
                            format!("Inhabiting {}{} of House {}", title_prefix, full_name, house_name)
                        };
                        if ui
                            .link(RichText::new(name_label).color(theme::GOLD_BRIGHT).strong().size(12.5))
                            .clicked()
                        {
                            app.select_person(pid, true);
                        }

                        // Compact Stress bar 0..=100
                        let stress = person.stress;
                        let s_col = theme::stress_color(stress);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new(format!("Stress {}/100", stress)).color(s_col).size(11.5));
                            let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 9.0), Sense::hover());
                            ui.painter().rect_filled(bar_rect, CornerRadius::same(2), theme::BG_DARK);
                            let fill_w = bar_rect.width() * (stress as f32 / 100.0).clamp(0.0, 1.0);
                            let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                            ui.painter().rect_filled(fill_rect, CornerRadius::same(2), s_col);
                            ui.painter().rect_stroke(bar_rect, CornerRadius::same(2), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);
                        });

                        if let Some(sch) = active_scheme {
                            ui.label(RichText::new(format!("Scheme: {}", sch)).color(theme::INTRIGUE_MAGENTA).size(11.5));
                        }

                        // Daily Order selector
                        let mut current_order = person.daily_order;
                        let order_label = daily_order_label(current_order);
                        egui::ComboBox::from_id_salt("inhabit_daily_order")
                            .width(86.0)
                            .selected_text(RichText::new(order_label).size(11.5))
                            .show_ui(ui, |ui| {
                                for ord in [
                                    DailyOrder::WorkFocus,
                                    DailyOrder::TrainCraft,
                                    DailyOrder::MarketTrade,
                                    DailyOrder::SocializeTavern,
                                    DailyOrder::TendHearth,
                                    DailyOrder::RestRecover,
                                ] {
                                    if ui.selectable_value(&mut current_order, ord, daily_order_label(ord)).changed() {
                                        app.execute_cmd(PlayerCommand::SetDailyOrder(ord));
                                    }
                                }
                            });

                        // Camera Follow / Free toggle
                        let following = app.follow_person == Some(pid);
                        let cam_text = if following { "Camera: Follow" } else { "Camera: Free" };
                        if ui.add(theme::gold_button(cam_text, following)).clicked() {
                            app.follow_person = if following { None } else { Some(pid) };
                        }

                        // Optional Click-to-Walk toggle (emits PlayerCommand::WalkToTile)
                        if ui
                            .add(theme::gold_button(
                                if app.pending_walk_click { "Walk: Click Map" } else { "Walk" },
                                app.pending_walk_click,
                            ))
                            .on_hover_text("Click to arm Walk-to-Tile (or Shift+Click any land tile) to walk your inhabited character there.")
                            .clicked()
                        {
                            app.pending_walk_click = !app.pending_walk_click;
                            if app.pending_walk_click {
                                app.push_toast(true, "Click any walkable land tile to walk there (Right-click or Esc to cancel).");
                            }
                        }

                        // Ascend to God Mode
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Ascend to God Mode").color(theme::GOLD_BRIGHT).strong().size(11.5))
                                    .fill(Color32::from_rgb(46, 38, 24))
                                    .stroke(Stroke::new(1.0_f32, theme::GOLD))
                                    .corner_radius(CornerRadius::same(3)),
                            )
                            .clicked()
                        {
                            app.follow_person = None;
                            app.execute_cmd(PlayerCommand::AscendToGodMode);
                        }
                    });
                });
        });
}

fn draw_auto_slow_alert(app: &mut GenesisApp, ctx: &egui::Context, canvas: Rect) {
    let Some(alert) = app.world.auto_slow_alert.clone() else {
        return;
    };
    let top_y = if app.world.inhabited_person.is_some() {
        canvas.min.y + 42.0
    } else {
        canvas.min.y + 6.0
    };
    egui::Area::new(egui::Id::new("auto_slow_alert_banner"))
        .order(Order::Foreground)
        .fixed_pos(Pos2::new(canvas.min.x + 12.0, top_y))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(46, 36, 22, 244))
                .stroke(Stroke::new(1.4_f32, theme::GOLD_BRIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Auto-Slow:").color(theme::GOLD_BRIGHT).strong().size(12.0));
                        ui.label(RichText::new(&alert.headline).color(theme::TEXT_PRIMARY).size(12.0));
                        if let Some(tile) = alert.tile {
                            if ui.small_button("Jump").clicked() {
                                app.focus_tile(tile, Some(1.8));
                            }
                        }
                        if ui.small_button("Dismiss").clicked() {
                            app.execute_cmd(PlayerCommand::DismissAutoSlowAlert);
                        }
                    });
                });
        });
}

fn draw_chronicle_ticker(app: &mut GenesisApp, ctx: &egui::Context, canvas: Rect) {
    if app.world.chronicle.is_empty() {
        return;
    }
    // Strictly centered within free canvas space (ALWAYS clear of Right Inspector, Inhabit Strip, AND Auto-Slow alert!)
    let ticker_w = (canvas.width() - 28.0).clamp(240.0, 560.0);
    let ticker_x = canvas.center().x - ticker_w * 0.5;
    let mut ticker_y = canvas.min.y + 6.0;
    if app.world.inhabited_person.is_some() {
        ticker_y += 42.0;
    }
    if app.world.auto_slow_alert.is_some() {
        ticker_y += 38.0;
    }

    let line_count = if app.ticker_expanded { 10 } else { 3 };
    let recent: Vec<_> = app.world.chronicle.iter().rev().take(line_count).cloned().collect();
    type JumpTarget = (Option<genesis_sim::TownId>, Option<(u16, u16)>, String);
    let mut jump_target: Option<JumpTarget> = None;
    let mut toggle_expand = false;
    let mut open_full_log = false;

    egui::Area::new(egui::Id::new("chronicle_ticker"))
        .order(Order::Middle)
        .fixed_pos(Pos2::new(ticker_x, ticker_y))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(20, 24, 36, 232))
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_width(ticker_w);
                    for (idx, entry) in recent.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let tag = format!("Y{} {}", entry.year, entry.season.short());
                            ui.label(RichText::new(tag).color(theme::TEXT_MUTED).size(11.0));
                            let col = theme::category_color(entry.category);
                            // Reserve space for `More`/`Less` + `Log` buttons + 8px gap on row 0 so long headlines cleanly truncate with `...`
                            let right_reserve = if idx == 0 { 96.0_f32 } else { 8.0_f32 };
                            let headline_max_w = (ui.available_width() - right_reserve).max(48.0_f32);
                            let resp = ui.allocate_ui_with_layout(
                                Vec2::new(headline_max_w, 17.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_max_width(headline_max_w);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.headline).color(col).size(11.5),
                                        )
                                        .truncate()
                                        .sense(Sense::click()),
                                    )
                                },
                            )
                            .inner;
                            if resp.clicked() {
                                jump_target = Some((entry.town_id, entry.tile, entry.headline.clone()));
                                app.selected_chronicle = Some(entry.id);
                            }
                            if !entry.why.is_empty() {
                                resp.on_hover_text(format!("Why: {} (click to jump & drop pulsing pin)", entry.why));
                            } else {
                                resp.on_hover_text("Click to jump camera & drop a pulsing gold pin");
                            }

                            if idx == 0 {
                                ui.add_space(8.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new("Log").color(theme::TEXT_MUTED).size(10.5))
                                                .fill(theme::BG_CARD)
                                                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                                .corner_radius(CornerRadius::same(3)),
                                        )
                                        .on_hover_text("Open full Chronicle & causal History")
                                        .clicked()
                                    {
                                        open_full_log = true;
                                    }
                                    let exp_lbl = if app.ticker_expanded { "Less" } else { "More" };
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(exp_lbl).color(theme::GOLD_BRIGHT).strong().size(11.0))
                                                .fill(theme::BG_CARD)
                                                .stroke(Stroke::new(1.0_f32, theme::BORDER_GOLD))
                                                .corner_radius(CornerRadius::same(3)),
                                        )
                                        .clicked()
                                    {
                                        toggle_expand = true;
                                    }
                                });
                            }
                        });
                    }
                });
        });

    if toggle_expand {
        app.ticker_expanded = !app.ticker_expanded;
    } else if open_full_log {
        app.active_modal = ActiveModal::History(HistoryTab::Timeline);
    } else if let Some((tid_opt, tile_opt, headline)) = jump_target {
        if let Some(tid) = tid_opt {
            if let Some(t) = app.world.town(tid) {
                let c = t.center;
                app.select_town(tid, false);
                app.drop_pin(c, headline);
            }
        } else if let Some(tile) = tile_opt {
            app.drop_pin(tile, headline);
        }
    }
}

fn draw_watchlist_chip(app: &mut GenesisApp, ctx: &egui::Context, canvas: Rect) {
    let top_y = if app.world.inhabited_person.is_some() {
        canvas.min.y + 114.0
    } else {
        canvas.min.y + 82.0
    };

    let pins: Vec<WatchPin> = app.world.watch_pins.iter().copied().collect();
    let pinned_ents: Vec<genesis_sim::PinnedEntity> = app.world.pinned_entities.iter().copied().collect();
    let total_pins = pins.len() + pinned_ents.len();
    let mut unpin: Option<WatchPin> = None;
    let mut unpin_ent: Option<genesis_sim::PinnedEntity> = None;
    let mut click_person: Option<genesis_sim::PersonId> = None;
    let mut click_town: Option<genesis_sim::TownId> = None;
    let mut click_house: Option<genesis_sim::HouseId> = None;
    let mut click_culture: Option<genesis_sim::CultureId> = None;
    let mut click_faith: Option<genesis_sim::FaithId> = None;

    egui::Area::new(egui::Id::new("watchlist_chip"))
        .order(Order::Middle)
        .fixed_pos(Pos2::new(canvas.min.x + 8.0, top_y))
        .show(ctx, |ui| {
            theme::hud_bar_frame().show(ui, |ui| {
                ui.set_max_width(220.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("★ Pinboard ({})", total_pins)).color(theme::GOLD).strong().size(11.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle = if app.watchlist_collapsed { "+" } else { "-" };
                        if ui.small_button(toggle).clicked() {
                            app.watchlist_collapsed = !app.watchlist_collapsed;
                        }
                    });
                });
                if !app.watchlist_collapsed {
                    ui.separator();
                    for pin in pins.iter().take(6) {
                        ui.horizontal(|ui| {
                            let (label, color) = match *pin {
                                WatchPin::Person(pid) => {
                                    let alive = app.world.person(pid).is_some_and(|p| p.alive);
                                    let nm = app.world.full_name(pid);
                                    (
                                        if alive { nm } else { format!("+ {}", nm) },
                                        if alive { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED },
                                    )
                                }
                                WatchPin::House(hid) => {
                                    let nm = app
                                        .world
                                        .house(hid)
                                        .map(|h| format!("House {}", h.name))
                                        .unwrap_or_else(|| "House".to_string());
                                    (nm, theme::GOLD_BRIGHT)
                                }
                                WatchPin::Town(tid) => {
                                    let nm = app
                                        .world
                                        .town(tid)
                                        .map(|t| t.name.clone())
                                        .unwrap_or_else(|| "Town".to_string());
                                    (nm, theme::GOOD_GREEN)
                                }
                                WatchPin::Artifact(aid) => {
                                    let nm = app
                                        .world
                                        .artifacts
                                        .get(aid.index())
                                        .map(|a| format!("[Artifact] {}", a.name))
                                        .unwrap_or_else(|| "Artifact".to_string());
                                    (nm, theme::MYTHIC_CYAN)
                                }
                            };
                            let resp = ui.link(RichText::new(label.clone()).color(color).size(11.0));
                            if resp.hovered() {
                                let hover_tile = match *pin {
                                    WatchPin::Person(pid) => app.world.person(pid).map(|p| p.tile),
                                    WatchPin::Town(tid) => app.world.town(tid).map(|t| t.center),
                                    WatchPin::House(hid) => app.world.house(hid).and_then(|h| h.head_id).and_then(|pid| app.world.person(pid)).map(|p| p.tile),
                                    WatchPin::Artifact(aid) => app.world.artifacts.get(aid.index()).and_then(|a| a.owner_id).and_then(|oid| app.world.person(oid)).map(|p| p.tile),
                                };
                                if let Some(ht) = hover_tile {
                                    app.pulse_hover_tile(ht, label);
                                }
                            }
                            if resp.clicked() {
                                match *pin {
                                    WatchPin::Person(pid) => click_person = Some(pid),
                                    WatchPin::Town(tid) => click_town = Some(tid),
                                    WatchPin::House(hid) => click_house = Some(hid),
                                    WatchPin::Artifact(aid) => {
                                        if let Some(owner) = app.world.artifacts.get(aid.index()).and_then(|a| a.owner_id) {
                                            click_person = Some(owner);
                                        }
                                    }
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("x").clicked() {
                                    unpin = Some(*pin);
                                }
                            });
                        });
                    }
                    for ent in pinned_ents.iter().take(8) {
                        ui.horizontal(|ui| {
                            let (label, color) = match *ent {
                                genesis_sim::PinnedEntity::Person(pid) => {
                                    let alive = app.world.person(pid).is_some_and(|p| p.alive);
                                    let nm = app.world.full_name(pid);
                                    (if alive { nm } else { format!("+ {}", nm) }, if alive { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED })
                                }
                                genesis_sim::PinnedEntity::Town(tid) => {
                                    let nm = app.world.town(tid).map(|t| t.name.clone()).unwrap_or_else(|| "Town".to_string());
                                    (nm, theme::GOOD_GREEN)
                                }
                                genesis_sim::PinnedEntity::Title(rid) => {
                                    let nm = app.world.title(rid).map(|t| titles::strip_tier_prefix(&t.name)).unwrap_or_else(|| "Realm".to_string());
                                    (format!("Realm: {}", nm), theme::GOLD_BRIGHT)
                                }
                                genesis_sim::PinnedEntity::Artifact(aid) => {
                                    let nm = app.world.artifacts.get(aid.index()).map(|a| a.name.clone()).unwrap_or_else(|| "Artifact".to_string());
                                    (format!("Relic: {}", nm), theme::MYTHIC_CYAN)
                                }
                                genesis_sim::PinnedEntity::Culture(cid) => {
                                    let nm = app.world.culture(cid).map(|c| c.name.clone()).unwrap_or_else(|| "Culture".to_string());
                                    (format!("Culture: {}", nm), theme::GOLD)
                                }
                                genesis_sim::PinnedEntity::Faith(fid) => {
                                    let nm = app.world.faith(fid).map(|f| f.name.clone()).unwrap_or_else(|| "Faith".to_string());
                                    (format!("Faith: {}", nm), theme::FAITH_VIOLET)
                                }
                            };
                            let resp = ui.link(RichText::new(label.clone()).color(color).size(11.0));
                            if resp.hovered() {
                                let hover_tile = match *ent {
                                    genesis_sim::PinnedEntity::Person(pid) => app.world.person(pid).map(|p| p.tile),
                                    genesis_sim::PinnedEntity::Town(tid) => app.world.town(tid).map(|t| t.center),
                                    genesis_sim::PinnedEntity::Title(rid) => app.world.title(rid).and_then(|t| t.capital_town).and_then(|ct| app.world.town(ct)).map(|t| t.center),
                                    genesis_sim::PinnedEntity::Artifact(aid) => app.world.artifacts.get(aid.index()).and_then(|a| a.owner_id).and_then(|oid| app.world.person(oid)).map(|p| p.tile),
                                    genesis_sim::PinnedEntity::Culture(cid) => app.world.culture(cid).and_then(|c| app.world.town(c.homeland_town)).map(|t| t.center),
                                    genesis_sim::PinnedEntity::Faith(fid) => app.world.faith(fid).and_then(|f| f.holy_site_town).and_then(|tid| app.world.town(tid)).map(|t| t.center),
                                };
                                if let Some(ht) = hover_tile {
                                    app.pulse_hover_tile(ht, label);
                                }
                            }
                            if resp.clicked() {
                                match *ent {
                                    genesis_sim::PinnedEntity::Person(pid) => click_person = Some(pid),
                                    genesis_sim::PinnedEntity::Town(tid) => click_town = Some(tid),
                                    genesis_sim::PinnedEntity::Title(rid) => {
                                        if let Some(cap) = app.world.title(rid).and_then(|t| t.capital_town) {
                                            click_town = Some(cap);
                                        }
                                    }
                                    genesis_sim::PinnedEntity::Artifact(aid) => {
                                        if let Some(owner) = app.world.artifacts.get(aid.index()).and_then(|a| a.owner_id) {
                                            click_person = Some(owner);
                                        }
                                    }
                                    genesis_sim::PinnedEntity::Culture(cid) => click_culture = Some(cid),
                                    genesis_sim::PinnedEntity::Faith(fid) => click_faith = Some(fid),
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("x").clicked() {
                                    unpin_ent = Some(*ent);
                                }
                            });
                        });
                    }
                }
            });
        });

    if let Some(p) = unpin {
        app.execute_cmd(PlayerCommand::ToggleWatchPin(p));
    }
    if let Some(ent) = unpin_ent {
        app.toggle_pinned_entity(ent);
    }
    if let Some(pid) = click_person {
        app.select_person(pid, true);
    } else if let Some(tid) = click_town {
        app.select_town(tid, true);
    } else if let Some(hid) = click_house {
        app.open_dynasty_tree(hid);
    } else if let Some(cid) = click_culture {
        app.select_culture(cid);
    } else if let Some(fid) = click_faith {
        app.select_faith(fid);
    }
}

fn draw_bottom_left_panel(app: &mut GenesisApp, ctx: &egui::Context, _canvas: Rect, modal_blocking: bool) {
    let minimap_w: u32 = 216;
    let minimap_h: u32 = 152;

    // 1. Independent fixed-anchor Region Readout (hovering under the legend NEVER shifts/flickers the legend!)
    let show_legend = !modal_blocking && app.opts.map_mode != ArtMapMode::Terrain;
    let show_region = !modal_blocking && app.hovered_region_name.is_some();
    let mut jump_town: Option<genesis_sim::TownId> = None;
    let mut jump_culture: Option<genesis_sim::CultureId> = None;
    let mut jump_faith: Option<genesis_sim::FaithId> = None;

    if show_region {
        if let Some(region_name) = app.hovered_region_name.clone() {
            egui::Area::new(egui::Id::new("bottom_left_region_readout"))
                .order(Order::Middle)
                .movable(false)
                .anchor(Align2::LEFT_BOTTOM, Vec2::new(8.0, -238.0))
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(20, 24, 36, 232))
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_GOLD))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.set_min_width(minimap_w as f32);
                            ui.label(RichText::new(region_name).color(theme::GOLD_BRIGHT).size(11.5));
                        });
                });
        }
    }

    // 1b. Independent fixed-anchor Clickable Map-Mode Legend (`max_height = 195.0` so all 6 Trade lines fit unclipped!)
    app.legend_rect = None;
    if show_legend {
        let resp = egui::Area::new(egui::Id::new("bottom_left_legend_only"))
            .order(Order::Middle)
            .movable(false)
            .anchor(Align2::LEFT_BOTTOM, Vec2::new(8.0, -268.0))
            .show(ctx, |ui| {
                theme::hud_bar_frame().inner_margin(Margin::same(6)).show(ui, |ui| {
                    ui.set_width(minimap_w as f32 + 4.0);
                    ui.label(
                        RichText::new(format!("{} Legend", map_mode_label(app.opts.map_mode)))
                            .color(theme::GOLD)
                            .strong()
                            .size(11.5),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt(("map_mode_legend_scroll", app.opts.map_mode as u8))
                        .max_height(195.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| match app.opts.map_mode {
                            ArtMapMode::Realms => {
                                let mut realm_counts: std::collections::BTreeMap<genesis_sim::TitleId, (usize, Option<genesis_sim::TownId>)> =
                                    std::collections::BTreeMap::new();
                                for town in &app.world.towns {
                                    if !town.alive {
                                        continue;
                                    }
                                    let top = titles::top_liege(&app.world, town.barony_title);
                                    let entry = realm_counts.entry(top).or_insert((0, None));
                                    entry.0 += 1;
                                    if entry.1.is_none() {
                                        entry.1 = Some(town.id);
                                    }
                                }
                                let mut sorted: Vec<(genesis_sim::TitleId, usize, Option<genesis_sim::TownId>)> = realm_counts
                                    .into_iter()
                                    .map(|(r, (c, t))| (r, c, t))
                                    .collect();
                                sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

                                let mut shown = 0;
                                for (rid, town_cnt, fallback_tid) in sorted {
                                    if let Some(t) = app.world.title(rid) {
                                        if t.dissolved_year.is_none() && t.de_facto_liege.is_none() {
                                            let lbl = format!("{} ({})", t.name, town_cnt);
                                            if legend_swatch_clickable(ui, theme::palette_color32(t.color_idx), &lbl) {
                                                jump_town = t.capital_town.or(fallback_tid);
                                            }
                                            shown += 1;
                                        }
                                    }
                                }
                                if shown == 0 {
                                    ui.label(RichText::new("Independent settlements").color(theme::TEXT_MUTED).size(10.5));
                                }
                            }
                            ArtMapMode::Peoples => {
                                for c in &app.world.cultures {
                                    if legend_swatch_clickable(ui, theme::palette_color32(c.color_idx), &c.name) {
                                        jump_culture = Some(c.id);
                                    }
                                }
                            }
                            ArtMapMode::Faiths => {
                                if app.world.faiths.is_empty() {
                                    ui.label(RichText::new("Folk shrines (no organized faiths yet)").color(theme::TEXT_MUTED).size(10.5));
                                } else {
                                    for f in &app.world.faiths {
                                        if legend_swatch_clickable(ui, theme::faith_color32(f.color_idx), &f.name) {
                                            jump_faith = Some(f.id);
                                        }
                                    }
                                }
                            }
                            ArtMapMode::Trade => {
                                let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
                                legend_swatch(ui, rgb(genesis_art::economy_heat_rgb(80)), "Booming / Trade Hub");
                                legend_swatch(ui, rgb(genesis_art::economy_heat_rgb(60)), "Prosperous");
                                legend_swatch(ui, rgb(genesis_art::economy_heat_rgb(40)), "Steady");
                                legend_swatch(ui, rgb(genesis_art::economy_heat_rgb(15)), "Crisis / Blockaded");
                                legend_swatch(ui, theme::GOLD, "Gold line: land route (caravans)");
                                legend_swatch(ui, theme::MYTHIC_CYAN, "Cyan line: sea route (merchant ships)");
                                let mut hubs: Vec<_> = app.world.towns.iter().filter(|t| t.alive).collect();
                                hubs.sort_by_key(|a| std::cmp::Reverse(a.economy.score));
                                for t in hubs.into_iter().take(2) {
                                    if legend_swatch_clickable(ui, rgb(genesis_art::economy_heat_rgb(t.economy.score)), &format!("Hub: {} ({})", t.name, t.economy.score)) {
                                        jump_town = Some(t.id);
                                    }
                                }
                            }
                            ArtMapMode::Unrest => {
                                let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
                                legend_swatch(ui, rgb(genesis_art::unrest_heat_rgb(10, false)), "Calm (0-25)");
                                legend_swatch(ui, rgb(genesis_art::unrest_heat_rgb(45, false)), "Restless (26-60)");
                                legend_swatch(ui, rgb(genesis_art::unrest_heat_rgb(75, false)), "Riot / Revolt / Siege");
                                legend_swatch(ui, rgb(genesis_art::unrest_heat_rgb(40, true)), "Plague Outbreak");
                                let mut crisis: Vec<_> = app
                                    .world
                                    .towns
                                    .iter()
                                    .filter(|t| t.alive && (t.unrest >= 30 || t.in_riot || t.in_revolt || t.under_siege.is_some() || t.plague_id.is_some()))
                                    .collect();
                                crisis.sort_by_key(|a| std::cmp::Reverse(a.unrest));
                                for t in crisis.into_iter().take(2) {
                                    let display_unrest = if t.in_riot || t.in_revolt || t.under_siege.is_some() { t.unrest.max(70) } else { t.unrest };
                                    let col = rgb(genesis_art::unrest_heat_rgb(display_unrest, t.plague_id.is_some()));
                                    if legend_swatch_clickable(ui, col, &format!("Alert: {} ({})", t.name, t.unrest)) {
                                        jump_town = Some(t.id);
                                    }
                                }
                            }
                            ArtMapMode::Terrain => {}
                        });
                });
            });
        app.legend_rect = Some(resp.response.rect);
    }

    if let Some(tid) = jump_town {
        app.select_town(tid, true);
    } else if let Some(cid) = jump_culture {
        app.select_culture(cid);
    } else if let Some(fid) = jump_faith {
        app.select_faith(fid);
    }

    // 2. FIXED-POSITION, FIXED-HEIGHT Bottom-Left Map Modes + Cached Base Minimap
    egui::Area::new(egui::Id::new("bottom_left_minimap"))
        .order(Order::Middle)
        .movable(false)
        .anchor(Align2::LEFT_BOTTOM, Vec2::new(8.0, -8.0))
        .show(ctx, |ui| {
            theme::hud_bar_frame().inner_margin(Margin::same(5)).show(ui, |ui| {
                ui.set_width(minimap_w as f32 + 2.0);
                egui::Grid::new("map_mode_grid")
                    .num_columns(3)
                    .spacing(Vec2::new(3.0, 3.0))
                    .show(ui, |ui| {
                        for (idx, mode) in ALL_ART_MAP_MODES.iter().copied().enumerate() {
                            let active = app.opts.map_mode == mode;
                            let btn = theme::gold_button(map_mode_label(mode), active)
                                .min_size(Vec2::new(69.0, 22.0));
                            if ui.add(btn).clicked() {
                                app.opts.map_mode = mode;
                            }
                            if idx == 2 {
                                ui.end_row();
                            }
                        }
                    });

                if app.show_minimap {
                    ui.add_space(3.0);
                    let world_w = app.world.width.max(1) as f32;
                    let world_h = app.world.height.max(1) as f32;
                    let max_mm_zoom = (world_w / 140.0).clamp(1.0, 14.0);
                    app.minimap_zoom = app.minimap_zoom.clamp(1.0, max_mm_zoom);

                    // Minimap Zoom controls (- / + / Fit World)
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let span_pct = (100.0 / app.minimap_zoom).round() as u32;
                        ui.label(
                            RichText::new(if app.minimap_zoom <= 1.02 {
                                "Map: Full World".to_string()
                            } else {
                                format!("Map: {:.1}x ({}%)", app.minimap_zoom, span_pct)
                            })
                            .color(theme::TEXT_MUTED)
                            .size(10.0),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Fit").on_hover_text("Zoom minimap out to full world").clicked() {
                                app.minimap_zoom = 1.0;
                            }
                            if ui.small_button("+").on_hover_text("Zoom minimap in").clicked() {
                                app.minimap_zoom = (app.minimap_zoom * 1.45).clamp(1.0, max_mm_zoom);
                            }
                            if ui.small_button("-").on_hover_text("Zoom minimap out").clicked() {
                                app.minimap_zoom = (app.minimap_zoom / 1.45).clamp(1.0, max_mm_zoom);
                            }
                        });
                    });

                    // Compute minimap viewing window in world tiles (centered on camera, clamped inside world!)
                    let mm_view_w = (world_w / app.minimap_zoom).clamp(1.0, world_w);
                    let mm_view_h = (world_h / app.minimap_zoom).clamp(1.0, world_h);
                    let mm_x0 = (app.cam.center_x - mm_view_w * 0.5).clamp(0.0, (world_w - mm_view_w).max(0.0));
                    let mm_y0 = (app.cam.center_y - mm_view_h * 0.5).clamp(0.0, (world_h - mm_view_h).max(0.0));

                    let qx = (mm_x0 * 0.5).round() as i32;
                    let qy = (mm_y0 * 0.5).round() as i32;
                    let qz = (app.minimap_zoom * 20.0).round() as u16;
                    let cache_key = (
                        app.opts.map_mode,
                        app.world.clock.season as u8,
                        app.world.clock.total_days,
                        app.world.topology.topology_version,
                        app.world.living_town_count(),
                        qx,
                        qy,
                        qz,
                    );
                    if app.minimap_tex.is_none() || app.minimap_cache_key != Some(cache_key) {
                        let mm_buf = if app.minimap_zoom <= 1.02 {
                            app.art.render_minimap_base(&app.world, app.opts.map_mode, minimap_w, minimap_h)
                        } else {
                            app.art.render_minimap_base_region(
                                &app.world,
                                app.opts.map_mode,
                                mm_x0,
                                mm_y0,
                                mm_view_w,
                                mm_view_h,
                                minimap_w,
                                minimap_h,
                            )
                        };
                        let mm_img = rgba_to_color_image(&mm_buf);
                        match &mut app.minimap_tex {
                            Some(handle) => handle.set(mm_img, TextureOptions::NEAREST),
                            None => {
                                app.minimap_tex = Some(ctx.load_texture(
                                    "world_minimap",
                                    mm_img,
                                    TextureOptions::NEAREST,
                                ));
                            }
                        }
                        app.minimap_cache_key = Some(cache_key);
                    }

                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(minimap_w as f32, minimap_h as f32),
                        Sense::click_and_drag(),
                    );
                    if resp.hovered() {
                        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                        if scroll_y.abs() > 0.1 {
                            let factor = (1.0 + scroll_y * 0.002).clamp(0.75, 1.35);
                            app.minimap_zoom = (app.minimap_zoom * factor).clamp(1.0, max_mm_zoom);
                        }
                    }
                    if let Some(tex) = &app.minimap_tex {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    // Crisp 60 FPS camera viewport rectangle inside zoomed minimap window!
                    let (vw, vh) = app.last_world_buf_size;
                    let tile_px = (crate::app::TILE_BASE_PX * app.cam.zoom).max(0.001);
                    let half_tiles_w = (vw as f32 * 0.5) / tile_px;
                    let half_tiles_h = (vh as f32 * 0.5) / tile_px;
                    let x0 = ((app.cam.center_x - half_tiles_w - mm_x0) / mm_view_w).clamp(0.0, 1.0);
                    let y0 = ((app.cam.center_y - half_tiles_h - mm_y0) / mm_view_h).clamp(0.0, 1.0);
                    let x1 = ((app.cam.center_x + half_tiles_w - mm_x0) / mm_view_w).clamp(0.0, 1.0);
                    let y1 = ((app.cam.center_y + half_tiles_h - mm_y0) / mm_view_h).clamp(0.0, 1.0);
                    let cam_rect = Rect::from_min_max(
                        Pos2::new(rect.min.x + x0 * rect.width(), rect.min.y + y0 * rect.height()),
                        Pos2::new(rect.min.x + x1 * rect.width(), rect.min.y + y1 * rect.height()),
                    );
                    ui.painter().rect_stroke(
                        cam_rect,
                        CornerRadius::ZERO,
                        Stroke::new(1.6_f32, theme::GOLD_BRIGHT),
                        StrokeKind::Inside,
                    );

                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(2),
                        Stroke::new(1.0_f32, theme::BORDER),
                        StrokeKind::Inside,
                    );

                    // Pulsing gold pin overlay inside the current minimap window
                    if let Some(pin) = &app.map_pin {
                        let nx = (pin.tile.0 as f32 + 0.5 - mm_x0) / mm_view_w;
                        let ny = (pin.tile.1 as f32 + 0.5 - mm_y0) / mm_view_h;
                        if (0.0..=1.0).contains(&nx) && (0.0..=1.0).contains(&ny) {
                            let p_pos = Pos2::new(
                                rect.min.x + nx * rect.width(),
                                rect.min.y + ny * rect.height(),
                            );
                            let pulse = ((app.elapsed_secs() - pin.created_at) as f32 * 2.4).fract();
                            let ring_r = 3.0 + pulse * 10.0;
                            let alpha = ((1.0 - pulse) * 240.0) as u8;
                            ui.painter().circle_stroke(
                                p_pos,
                                ring_r,
                                Stroke::new(1.6_f32, Color32::from_rgba_unmultiplied(240, 202, 108, alpha)),
                            );
                            ui.painter().circle_filled(p_pos, 2.8, theme::GOLD_BRIGHT);
                        }
                    }

                    // Click or drag inside minimap to pan world camera within the active minimap window
                    if resp.clicked() || resp.dragged() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            let nx = ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                            let ny = ((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                            app.follow_person = None;
                            app.cam.center_x = mm_x0 + nx * mm_view_w;
                            app.cam.center_y = mm_y0 + ny * mm_view_h;
                            app.clamp_camera();
                        }
                    }
                }
            });
        });
}

fn legend_swatch(ui: &mut egui::Ui, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(2), color);
        ui.label(RichText::new(label).color(theme::TEXT_PRIMARY).size(10.5));
    });
}

fn legend_swatch_clickable(ui: &mut egui::Ui, color: Color32, label: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(2), color);
        if ui.link(RichText::new(label).color(theme::TEXT_PRIMARY).size(10.5)).clicked() {
            clicked = true;
        }
    });
    clicked
}

struct ActionTooltip {
    anchor_top_center: Pos2,
    title: String,
    body: String,
    is_warning: bool,
}

fn draw_bottom_action_bar(app: &mut GenesisApp, ctx: &egui::Context, canvas: Rect) {
    // STRICT horizontal span: [minimap_right + 12, inspector_left (= canvas.max.x) - 12]
    // Uses CENTER_BOTTOM pivot + horizontal_wrapped so Ruler/Commoner/God bars wrap cleanly upward
    // and NEVER overlap the Minimap OR the Right Inspector footer!
    let bar_left = canvas.min.x + 244.0;
    let bar_right = (canvas.max.x - 10.0).max(bar_left + 160.0);
    let max_bar_w = (bar_right - bar_left - 12.0).max(150.0);
    let center_x = (bar_left + bar_right) * 0.5;
    let bar_bottom_y = canvas.max.y - 8.0;

    let mut hovered_tooltip: Option<ActionTooltip> = None;

    if let Some(pid) = app.world.inhabited_person {
        // --- INHABIT MODE CONTEXTUAL ROLE ACTION BAR ---
        let role_bar = app.world.inhabit_role_bar_kind(pid);
        let at_war_count = inhabited_realm_active_wars(app, pid).len();
        let role_heading = match role_bar {
            RoleBarKind::ChildLocked => "Youth",
            RoleBarKind::Ruler => "Ruler",
            RoleBarKind::Noble => "Noble",
            RoleBarKind::Clergy => "Clergy",
            RoleBarKind::CommonerBurgher => "Folk",
            RoleBarKind::LandlessCamp => "Camp",
        };

        egui::Area::new(egui::Id::new("bottom_role_bar"))
            .order(Order::Middle)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(center_x, bar_bottom_y))
            .show(ctx, |ui| {
                theme::hud_bar_frame().show(ui, |ui| {
                    ui.set_max_width(max_bar_w);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
                        ui.label(RichText::new(role_heading).color(theme::GOLD).strong().size(11.5));
                        ui.separator();

                        match role_bar {
                            RoleBarKind::ChildLocked => {
                                for (lbl, why) in [
                                    ("War & Diplomacy", "Too young (under 16) to command realms or diplomacy."),
                                    ("Council & Laws", "Too young (under 16); a Regent governs until age 16."),
                                    ("Schemes", "Too young (under 16) to orchestrate court schemes."),
                                    ("Property", "Too young (under 16) to own workshops or estates."),
                                    ("Delve", "Too young (under 16) to lead field expeditions."),
                                ] {
                                    let resp = ui.add(
                                        egui::Button::new(RichText::new(lbl).color(theme::TEXT_MUTED).size(11.5))
                                            .fill(theme::BG_DARK)
                                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                                            .corner_radius(CornerRadius::same(3)),
                                    );
                                    if resp.hovered() {
                                        hovered_tooltip = Some(ActionTooltip {
                                            anchor_top_center: resp.rect.center_top(),
                                            title: format!("{} (Locked)", lbl),
                                            body: why.to_string(),
                                            is_warning: true,
                                        });
                                    }
                                    if resp.clicked() {
                                        app.push_toast(false, why);
                                    }
                                }
                                let study_resp = ui.add(theme::gold_button("Study / Train", false));
                                if study_resp.hovered() {
                                    hovered_tooltip = Some(ActionTooltip {
                                        anchor_top_center: study_resp.rect.center_top(),
                                        title: "Study & Train with Mentor".to_string(),
                                        body: "Focus daily routine on training craft and scholarship until coming of age at 16.".to_string(),
                                        is_warning: false,
                                    });
                                }
                                if study_resp.clicked() {
                                    app.execute_cmd(PlayerCommand::SetDailyOrder(DailyOrder::TrainCraft));
                                }
                            }
                            RoleBarKind::Ruler => {
                                let gate = |a| genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, a);
                                let war_lbl = if at_war_count > 0 {
                                    format!("War & Peace ({})", at_war_count)
                                } else {
                                    "War & Peace".to_string()
                                };
                                let war_tip = if at_war_count > 0 {
                                    "Inspect active wars, offer peace to named enemies, or press new claims."
                                } else {
                                    "Currently at peace. Choose a known rival realm to declare war (Offer Peace hidden while at peace)."
                                };
                                if role_btn_gated(ui, &war_lbl, at_war_count > 0, war_tip, gate(genesis_sim::InhabitGateAction::WarAndPeace), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::WarAndPeace);
                                }
                                if role_btn(ui, "Taxes & Laws", false, "Adjust Realm Taxation, Levies, Crown Authority, Succession Law, and Quarantine.", &mut hovered_tooltip) {
                                    app.target_picker_state.synced_laws_realm = None;
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::RealmLaws);
                                }
                                if role_btn_gated(ui, "Vassal Charter", false, "Grant Duchies or Vassal Kingdoms and manage feudal obligations.", gate(genesis_sim::InhabitGateAction::VassalCharter), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::VassalCharter);
                                }
                                if role_btn_gated(ui, "Send Envoy", false, "Dispatch a diplomatic envoy to forge Alliances, Non-Aggression, or Trade Charters.", gate(genesis_sim::InhabitGateAction::SendEnvoy), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SendEnvoy);
                                }
                                if role_btn(ui, "Council & Works", false, "Set Town Research Focus, launch Communal Great Works, or sponsor Culture acceptance.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::CouncilAndResearch);
                                }
                                if role_btn_gated(ui, "War Directive", false, "Direct realm armies: Besiege, Relieve, Blockade Port, Defend Capital, or Lead Host.", gate(genesis_sim::InhabitGateAction::WarDirective), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::WarDirective);
                                }
                                if role_btn_gated(ui, "Culture", false, "Promote Cultural Acceptance or form a Hybrid Culture (45 yrs + 50% acceptance).", gate(genesis_sim::InhabitGateAction::CultureHybrid), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::CultureAction);
                                }
                                if role_btn_gated(ui, "Sponsor Delve", false, "Sponsor an expedition to a Mythic Site of Power or Historical Ruin.", gate(genesis_sim::InhabitGateAction::Delve), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn(ui, "Signature Orders", false, "Issue unique realm-defining orders: Bribe Senate, Charter Enclave, Privateers, Raids, Honor Duel, Excommunicate, or Missionaries.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SignatureOrders);
                                }
                                if role_btn(ui, "Found Outpost/Colony", false, "Dispatch settlers to charted inland sites (Resource/Trade Outpost, Fortress, Shrine) or overseas colonies.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::FoundColonyOrOutpost);
                                }
                            }
                            RoleBarKind::Noble => {
                                let gate = |a| genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, a);
                                if role_btn(ui, "Sway / Bribe", false, "Build alliances and court leverage by swaying or gifting gold to nobles and rulers.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwayOrBribe);
                                }
                                if role_btn_gated(ui, "Plot / Challenge", false, "Launch a hostile scheme, pry secrets, or challenge a rival to an honour duel.", gate(genesis_sim::InhabitGateAction::RivalAction), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::PlotOrChallenge);
                                }
                                if role_btn_gated(ui, "Swear Vengeance", false, "Swear a blood oath against a rival (blocked if already sworn against that target).", gate(genesis_sim::InhabitGateAction::RivalAction), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwearVengeance);
                                }
                                if role_btn_gated(ui, "Sponsor Delve", false, "Sponsor a younger knight or adventurer to delve a Mythic Site or Historical Ruin.", gate(genesis_sim::InhabitGateAction::Delve), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn(ui, "Life Path", false, "Choose or view your 5-step Life Path (Craft, Sword, Shadow, or Faith).", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::LifePathSelect);
                                }
                            }
                            RoleBarKind::Clergy => {
                                let gate = |a| genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, a);
                                if role_btn(ui, "Preach & Sway", false, "Sway local souls, demand conversion, or mediate bitter feuds.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwayOrBribe);
                                }
                                if role_btn_gated(ui, "Delve Relics", false, "Seek ancient codices and relics in Mythic Sites or Historical Ruins.", gate(genesis_sim::InhabitGateAction::Delve), &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn(ui, "Study & Tend", false, "Dedicate daily routine to scholarship, tending plagues, and temple duties.", &mut hovered_tooltip) {
                                    app.execute_cmd(PlayerCommand::SetDailyOrder(DailyOrder::TrainCraft));
                                }
                                if role_btn(ui, "Faith Path", false, "Advance your 5-step Faith Life Path toward reforming or leading the Faith.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::LifePathSelect);
                                }
                            }
                            RoleBarKind::CommonerBurgher => {
                                let g_trade = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::TradeTrip);
                                let g_rival = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::RivalAction);
                                let g_delve = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::Delve);
                                let g_colony = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::FoundColony);
                                if role_btn(ui, "Work & Craft", false, "Focus your locked occupation on daily craft production and mastery.", &mut hovered_tooltip) {
                                    app.execute_cmd(PlayerCommand::SetDailyOrder(DailyOrder::WorkFocus));
                                }
                                if role_btn(ui, "Property & Guild", false, "Commission, buy, or upgrade property in visited towns, or purchase a Trade Cog.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::BuyOrUpgradeProperty);
                                }
                                if role_btn_gated(ui, "Trade & Guild", false, "Focus on market trading and local merchant contacts.", g_trade, &mut hovered_tooltip) {
                                    app.execute_cmd(PlayerCommand::SetDailyOrder(DailyOrder::MarketTrade));
                                }
                                if role_btn_gated(ui, "Swear Vengeance", false, "Swear vengeance against an enemy (blocked if already sworn against them).", g_rival, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwearVengeance);
                                }
                                if role_btn_gated(ui, "Delve Site", false, "Venture into a Mythic Site of Power or Historical Ruin for glory and artifacts.", g_delve, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn_gated(ui, "Found Outpost/Colony", false, "Lead a frontier settler expedition to a charted inland site or overseas colony.", g_colony, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::FoundColonyOrOutpost);
                                }
                                if role_btn(ui, "Life Path", false, "Choose or track your 5-step Life Path progression.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::LifePathSelect);
                                }
                            }
                            RoleBarKind::LandlessCamp => {
                                let g_conq = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::LeadSettlers);
                                let g_delve = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::Delve);
                                let g_rival = genesis_sim::inhabit::inhabit_button_gate(&app.world, pid, genesis_sim::InhabitGateAction::RivalAction);
                                if role_btn(ui, "Move Camp", app.pending_move_camp_click, "Click a land tile on the map; your captain and entire band march there together.", &mut hovered_tooltip) {
                                    app.pending_move_camp_click = !app.pending_move_camp_click;
                                    if app.pending_move_camp_click {
                                        app.push_toast(true, "Click any walkable land tile on the map to relocate your camp.");
                                    }
                                }
                                if role_btn_gated(ui, "Conquest Adventure", false, "Launch a fought Conquest Adventure against a frontier town.", g_conq, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::ConquestAdventure);
                                }
                                if role_btn_gated(ui, "Delve Site", false, "Lead your band to delve a Mythic Site of Power or Historical Ruin.", g_delve, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn_gated(ui, "Swear Vengeance", false, "Mark an enemy for vengeance (blocked if already sworn).", g_rival, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwearVengeance);
                                }
                                if role_btn(ui, "Life Path", false, "Track your 5-step Sword & Adventurer or Shadow Life Path.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::LifePathSelect);
                                }
                            }
                        }
                    });
                });
            });
    } else {
        // --- GOD MODE: 12 DIVINE POWERS BAR ---
        let mut bar_top_y = bar_bottom_y - 36.0;
        egui::Area::new(egui::Id::new("bottom_god_bar"))
            .order(Order::Middle)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(center_x, bar_bottom_y))
            .show(ctx, |ui| {
                let resp = theme::hud_bar_frame().show(ui, |ui| {
                    ui.set_max_width(max_bar_w);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(3.0, 3.0);
                        for power in GodPower::ALL {
                            let active = app.active_god_power == Some(power);
                            let resp = ui.add(theme::gold_button(power.label(), active));
                            if resp.hovered() {
                                hovered_tooltip = Some(ActionTooltip {
                                    anchor_top_center: resp.rect.center_top(),
                                    title: format!("Divine Power: {}", power.label()),
                                    body: god_power_description(power).to_string(),
                                    is_warning: false,
                                });
                            }
                            if resp.clicked() {
                                if active {
                                    app.active_god_power = None;
                                } else {
                                    app.active_god_power = Some(power);
                                    app.push_toast(
                                        true,
                                        format!("{} brush armed - click on the map to cast (Right-click or Esc to cancel).", power.label()),
                                    );
                                }
                            }
                        }
                    });
                }).response;
                bar_top_y = resp.rect.min.y;
            });

        // Active God Power Brush hint strictly above bar (when not hovering a button tooltip)
        if hovered_tooltip.is_none() {
            if let Some(power) = app.active_god_power {
                egui::Area::new(egui::Id::new("active_brush_hint"))
                    .order(Order::Foreground)
                    .pivot(Align2::CENTER_BOTTOM)
                    .fixed_pos(Pos2::new(center_x, bar_top_y - 6.0))
                    .show(ctx, |ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgba_unmultiplied(36, 30, 18, 236))
                            .stroke(Stroke::new(1.0_f32, theme::GOLD))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(10, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Active Power: {} - click map to cast | Right-click or Esc to cancel",
                                        power.label()
                                    ))
                                    .color(theme::GOLD_BRIGHT)
                                    .size(11.5),
                                );
                            });
                    });
            }
        }
    }

    // STRICTLY ABOVE-THE-BAR TOOLTIP RENDERER (never covers adjacent buttons or Dilemma Cards!)
    if let Some(tip) = hovered_tooltip {
        let clamped_x = tip.anchor_top_center.x.clamp(canvas.min.x + 145.0, canvas.max.x - 145.0);
        let tip_bottom_y = (tip.anchor_top_center.y - 8.0).max(canvas.min.y + 70.0);
        egui::Area::new(egui::Id::new("bottom_bar_above_tooltip"))
            .order(Order::Tooltip)
            .interactable(false)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(Pos2::new(clamped_x, tip_bottom_y))
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(20, 24, 36, 248))
                    .stroke(Stroke::new(
                        1.2_f32,
                        if tip.is_warning { theme::BAD_RED } else { theme::GOLD },
                    ))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_max_width(270.0);
                        ui.label(
                            RichText::new(tip.title)
                                .color(if tip.is_warning { theme::BAD_RED } else { theme::GOLD_BRIGHT })
                                .strong()
                                .size(12.0),
                        );
                        ui.label(RichText::new(tip.body).color(theme::TEXT_PRIMARY).size(11.5));
                    });
            });
    }
}

fn role_btn_gated(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    tooltip: &str,
    gate: Result<(), &'static str>,
    hovered_tooltip: &mut Option<ActionTooltip>,
) -> bool {
    match gate {
        Ok(()) => role_btn(ui, label, active, tooltip, hovered_tooltip),
        Err(reason) => {
            let btn = egui::Button::new(RichText::new(label).color(theme::TEXT_MUTED).size(11.5))
                .fill(theme::BG_DARK)
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(54, 60, 76)));
            let resp = ui.add_enabled(false, btn);
            if resp.hovered() {
                *hovered_tooltip = Some(ActionTooltip {
                    anchor_top_center: resp.rect.center_top(),
                    title: format!("{} (Locked)", label),
                    body: reason.to_string(),
                    is_warning: true,
                });
            }
            false
        }
    }
}

fn role_btn(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    tooltip: &str,
    hovered_tooltip: &mut Option<ActionTooltip>,
) -> bool {
    let resp = ui.add(theme::gold_button(label, active));
    if resp.hovered() {
        *hovered_tooltip = Some(ActionTooltip {
            anchor_top_center: resp.rect.center_top(),
            title: label.to_string(),
            body: tooltip.to_string(),
            is_warning: false,
        });
    }
    resp.clicked()
}

fn human_terrain_label(t: genesis_sim::TerrainKind) -> &'static str {
    use genesis_sim::TerrainKind::*;
    match t {
        DeepOcean => "Deep Ocean",
        ShallowWater => "Coastal Shallows",
        River => "River",
        Lake => "Lake",
        BeachSand => "Sandy Shore",
        Plains => "Plains",
        FertileFloodplain => "Fertile Floodplain",
        Forest => "Woodland",
        DenseDeepwoods => "Dense Deepwoods",
        Hills => "Rolling Hills",
        Mountain => "Mountain",
        MountainPass => "Mountain Pass",
        Marsh => "Marshland",
        Steppe => "Open Steppe",
        Desert => "Desert",
        Oasis => "Oasis",
        Tundra => "Frozen Tundra",
        SaltFlat => "Salt Flat",
        Jungle => "Tropical Jungle",
        Savanna => "Savanna",
        Taiga => "Boreal Taiga",
        SnowPeak => "Snow-Capped Peak",
    }
}

fn human_ship_label(k: genesis_sim::ShipKind) -> &'static str {
    use genesis_sim::ShipKind::*;
    match k {
        FishingBoat => "Fishing Boat",
        TradeCog => "Trade Cog",
        ExplorerCaravel => "Explorer Caravel",
        WarGalley => "War Galley",
        TroopTransport => "Troop Transport",
        CorsairRaider => "Corsair Raider",
    }
}

fn human_camp_label(k: genesis_sim::CampKind) -> &'static str {
    use genesis_sim::CampKind::*;
    match k {
        MercenaryCompany => "Mercenary Company",
        AdventurerBand => "Adventurer Band",
        OutlawBand => "Outlaw Band",
    }
}

fn human_wall_label(w: genesis_sim::WallKind) -> &'static str {
    use genesis_sim::WallKind::*;
    match w {
        None => "Open",
        TimberPalisade => "Timber Palisade",
        TimberGate => "Timber Palisade Gate",
        TimberTower => "Wooden Watchtower",
        StoneWall => "Stone Wall",
        Gatehouse => "Stone Gatehouse",
        WaterGate => "Water Gate",
        Watchtower => "Stone Watchtower",
    }
}

fn human_road_label(r: genesis_sim::RoadTier) -> &'static str {
    use genesis_sim::RoadTier::*;
    match r {
        None => "Trackless",
        Dirt => "Dirt Road",
        Cobble => "Cobblestone Road",
        PavedHighway => "Paved Highway",
    }
}

fn draw_rich_tile_tooltip(app: &GenesisApp, ctx: &egui::Context, canvas: Rect) {
    if !app.map_hovered {
        return;
    }
    let (Some((tx, ty)), Some(cursor)) = (app.opts.hovered_tile, app.hovered_screen_pos) else {
        return;
    };
    if app.legend_rect.is_some_and(|r| r.contains(cursor))
        || app.hud_exclusion_rects().iter().any(|r| r.contains(cursor))
        || cursor.y >= canvas.max.y - 58.0
    {
        return;
    }
    if !app.world.in_bounds(tx as i32, ty as i32) {
        return;
    }

    let tile = app.world.tile(tx, ty);
    let mut heading = String::new();
    let mut lines: Vec<(String, Color32)> = Vec::new();
    let mut accent = theme::GOLD_BRIGHT;

    // 1. Hovered living villager / explorer / merchant takes priority
    if let Some(pid) = app.opts.hovered_person {
        if let Some(p) = app.world.person(pid) {
            let active_caravan = app
                .world
                .caravans
                .iter()
                .find(|c| c.active && c.merchant_id == Some(pid));
            if let Some(c) = active_caravan {
                let origin = app.world.town(c.origin_town).map(|t| t.name.as_str()).unwrap_or("Origin");
                let target = app.world.town(c.target_town).map(|t| t.name.as_str()).unwrap_or("Destination");
                let leg = if c.returning { "Returning Home" } else { "Outbound" };
                let mount_tag = if c.mounted { " [Mounted]" } else { "" };
                let escort_tag = if c.escort_guards > 0 {
                    format!(" [Escort: {}]", c.escort_guards)
                } else {
                    String::new()
                };
                let smug_tag = if c.is_smuggler { " [SMUGGLER +65%]" } else { "" };
                heading = format!("{} - Caravan ({}){}{}{}", app.world.full_name(pid), leg, mount_tag, escort_tag, smug_tag);
                if c.returning {
                    lines.push((format!("Returning: {} -> {}", target, origin), theme::GOLD));
                    let sold_txt = match c.sold_good {
                        Some(sg) if c.sold_amount > 0 => {
                            if c.return_cargo_cost > 0 {
                                format!(
                                    "Sold {} {} (+{}g) | Bought {} {} (-{}g)",
                                    c.sold_amount, sg.label(), c.profit_earned,
                                    c.amount, c.good.label(), c.return_cargo_cost
                                )
                            } else {
                                format!("Sold {} {} (+{}g)", c.sold_amount, sg.label(), c.profit_earned)
                            }
                        }
                        _ => format!("Carrying {}g trade earnings", c.gold_carried),
                    };
                    lines.push((sold_txt, theme::GOOD_GREEN));
                    lines.push((
                        format!(
                            "Purse: {}g ({}g adv, -{}g tolls/losses) | Splits on arrival",
                            c.gold_carried, c.starting_purse, c.tolls_and_losses
                        ),
                        theme::TEXT_PRIMARY,
                    ));
                } else {
                    lines.push((format!("Route: {} -> {}", origin, target), theme::GOLD));
                    lines.push((
                        format!(
                            "Cargo: {} {} | Purse: {}g ({}g adv, -{}g tolls)",
                            c.amount, c.good.label(), c.gold_carried, c.starting_purse, c.tolls_and_losses
                        ),
                        theme::TEXT_PRIMARY,
                    ));
                }
                lines.push((
                    format!(
                        "Needs: Food {}% Water {}% Rest {}% Company {}% Health {}",
                        p.hunger, p.thirst, p.energy, p.company, p.health
                    ),
                    theme::TEXT_MUTED,
                ));
                accent = theme::GOLD;
            } else {
                let role = crate::inspector::format_social_role(&app.world, p);
                let act = match &p.activity {
                    genesis_sim::ActivityMode::InTown { .. } => {
                        genesis_sim::people::describe_villager_live_action(&app.world, pid)
                    }
                    _ => crate::inspector::describe_activity(&app.world, p),
                };
                let carry_str = match p.carrying {
                    genesis_sim::CarryKind::None => "",
                    genesis_sim::CarryKind::Timber => " | Carrying timber",
                    genesis_sim::CarryKind::Stone => " | Carrying stone",
                    genesis_sim::CarryKind::Grain => " | Carrying grain",
                    genesis_sim::CarryKind::Scroll => " | Carrying dispatch",
                    genesis_sim::CarryKind::Torch => " | Torch",
                };
                let nomad_band = app
                    .world
                    .wanderer_bands
                    .iter()
                    .find(|b| b.is_nomadic && b.founded_town.is_none() && b.members.contains(&pid));
                let mounted_tag = if p.cooldowns.contains_key("mounted_steed") {
                    " [Mounted]"
                } else {
                    ""
                };
                let escort_tag = if p.cooldowns.contains_key("hired_escort") {
                    " [Escorted]"
                } else {
                    ""
                };
                heading = format!(
                    "{} | {} (Age {}){}{}",
                    app.world.full_name(pid),
                    role,
                    p.age,
                    mounted_tag,
                    escort_tag
                );
                if nomad_band.is_some() {
                    lines.push((
                        "Nomadic Band (tracking wild game & frontier raids)".to_string(),
                        theme::WARN_AMBER,
                    ));
                } else {
                    lines.push((format!("{}{}", act, carry_str), theme::TEXT_PRIMARY));
                }
                if let Some(&(m_tech, m_dest)) = app.world.economy_ledger.scholar_manuscripts.get(&pid) {
                    let dname = app.world.town(m_dest).map(|t| t.name.as_str()).unwrap_or("destination");
                    lines.push((
                        format!("Carrying {} manuscript -> {}", m_tech.label(), dname),
                        theme::MYTHIC_CYAN,
                    ));
                }
                if let genesis_sim::ActivityMode::InFieldMission { mission } = &p.activity {
                    let (r_txt, r_col) = if mission.rations_days == 0 {
                        ("Rations: 0d (Starving / Exposure risk!)".to_string(), theme::BAD_RED)
                    } else if mission.rations_days <= 4 {
                        (format!("Rations: {}d (Low — foraging/seeking town)", mission.rations_days), theme::WARN_AMBER)
                    } else {
                        (format!("Rations: {}d{}", mission.rations_days, if mission.camped_tonight { " | Camped" } else { "" }), theme::GOOD_GREEN)
                    };
                    lines.push((r_txt, r_col));
                }
                lines.push((
                    format!(
                        "Needs: Food {}% Water {}% Rest {}% Company {}% Health {} | {}g",
                        p.hunger, p.thirst, p.energy, p.company, p.health, p.wealth
                    ),
                    theme::TEXT_MUTED,
                ));
                accent = theme::GOLD_BRIGHT;
            }
        }
    }

    // 1b. Active Caravan
    if heading.is_empty() {
        if let Some(cidx) = app.pick_caravan_at(cursor) {
            let c = &app.world.caravans[cidx];
            let trader = c
                .merchant_id
                .map(|m| app.world.full_name(m))
                .unwrap_or_else(|| "Merchant".to_string());
            let origin = app.world.town(c.origin_town).map(|t| t.name.as_str()).unwrap_or("Origin");
            let target = app.world.town(c.target_town).map(|t| t.name.as_str()).unwrap_or("Destination");
            let leg = if c.returning { "Returning Home" } else { "Outbound" };
            let mount_tag = if c.mounted { " [Mounted]" } else { "" };
            let escort_tag = if c.escort_guards > 0 {
                format!(" [Escort: {}]", c.escort_guards)
            } else {
                String::new()
            };
            let smug_tag = if c.is_smuggler { " [SMUGGLER +65%]" } else { "" };
            heading = format!("{} - Caravan ({}){}{}{}", trader, leg, mount_tag, escort_tag, smug_tag);
            if c.returning {
                lines.push((format!("Returning: {} -> {}", target, origin), theme::GOLD));
                let sold_txt = match c.sold_good {
                    Some(sg) if c.sold_amount > 0 => {
                        if c.return_cargo_cost > 0 {
                            format!(
                                "Sold {} {} (+{}g) | Bought {} {} (-{}g)",
                                c.sold_amount, sg.label(), c.profit_earned,
                                c.amount, c.good.label(), c.return_cargo_cost
                            )
                        } else {
                            format!("Sold {} {} (+{}g)", c.sold_amount, sg.label(), c.profit_earned)
                        }
                    }
                    _ => format!("Carrying {}g trade earnings", c.gold_carried),
                };
                lines.push((sold_txt, theme::GOOD_GREEN));
                lines.push((
                    format!(
                        "Purse: {}g ({}g adv, -{}g tolls/losses) | Splits on arrival",
                        c.gold_carried, c.starting_purse, c.tolls_and_losses
                    ),
                    theme::TEXT_PRIMARY,
                ));
            } else {
                lines.push((format!("Route: {} -> {}", origin, target), theme::GOLD));
                lines.push((
                    format!(
                        "Cargo: {} {} | Purse: {}g ({}g adv, -{}g tolls)",
                        c.amount, c.good.label(), c.gold_carried, c.starting_purse, c.tolls_and_losses
                    ),
                    theme::TEXT_PRIMARY,
                ));
            }
            accent = theme::GOLD;
        }
    }

    // 1c. Active Army
    if heading.is_empty() {
        if let Some(aidx) = app.pick_army_at(cursor) {
            let a = self_army_ref(&app.world, aidx);
            let rname = app.world.title(a.realm_id).map(|t| t.name.as_str()).unwrap_or("Realm");
            let cmdr = a
                .commander
                .map(|cid| app.world.full_name(cid))
                .unwrap_or_else(|| "Captain".to_string());
            heading = format!("{} Host ({} soldiers)", rname, a.soldiers.len());
            lines.push((
                format!(
                    "Commander: {} | Gear: {} | Inf {} / Cav {} / Arch {}",
                    cmdr,
                    a.gear_tier.short_label(),
                    a.composition.infantry,
                    a.composition.cavalry,
                    a.composition.archers_marines
                ),
                theme::TEXT_PRIMARY,
            ));
            if a.engaged_with.is_some() {
                let ph_lbl = match a.battle_phase {
                    1 => "Phase 1/3: Skirmish",
                    2 => "Phase 2/3: Main Clash",
                    _ => "Phase 3/3: Rout & Pursuit",
                };
                lines.push((format!("IN BATTLE ({})", ph_lbl), theme::BAD_RED));
            }
            if crate::app::is_liberation_assault(&app.world, a) {
                let tname = a
                    .target_town
                    .and_then(|tid| app.world.town(tid))
                    .map(|t| t.name.as_str())
                    .unwrap_or("occupied town");
                lines.push((format!("LIBERATION ASSAULT — retaking {}", tname), theme::GOOD_GREEN));
            }
            lines.push((
                format!("Morale: {}% | Rations: {}d", a.morale, a.rations_days),
                theme::TEXT_MUTED,
            ));
            accent = theme::BAD_RED;
        }
    }

    // 1d. Active Ship (rich caravan-style tooltip)
    if heading.is_empty() {
        if let Some(sidx) = app.pick_ship_at(cursor) {
            let s = &app.world.ships[sidx];
            let owner_town_name = s
                .owner_town
                .and_then(|tid| app.world.town(tid))
                .map(|t| t.name.as_str())
                .unwrap_or("Independent");
            let realm_name = s
                .realm_id
                .and_then(|rid| app.world.title(rid))
                .map(|t| t.name.as_str())
                .unwrap_or("");
            let cap = s
                .captain_id
                .map(|cid| app.world.full_name(cid))
                .unwrap_or_else(|| "Skipper".to_string());
            let leg = if s.returning { "Returning" } else { "Outbound" };
            heading = if realm_name.is_empty() {
                format!("{} of {} ({}, Hull {}%)", human_ship_label(s.kind), owner_town_name, leg, s.hull)
            } else {
                format!("{} of {} [{}] ({}, Hull {}%)", human_ship_label(s.kind), owner_town_name, realm_name, leg, s.hull)
            };
            lines.push((
                format!("Captain: {} | Crew: {} sailors", cap, s.crew_count),
                theme::TEXT_PRIMARY,
            ));
            if let Some(dest_id) = s.target_town {
                let dest_name = app
                    .world
                    .town(dest_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Open Sea");
                let route = if s.returning {
                    format!("Route: {} -> {}", dest_name, owner_town_name)
                } else {
                    format!("Route: {} -> {}", owner_town_name, dest_name)
                };
                lines.push((route, theme::GOLD));
            }
            if let Some(g) = s.cargo_good {
                lines.push((format!("Cargo: {} {}", s.cargo_amount, g.label()), theme::GOLD));
            }
            if let Some(btid) = s.blockading_town {
                let bname = app
                    .world
                    .town(btid)
                    .map(|t| t.name.as_str())
                    .unwrap_or("port");
                lines.push((format!("BLOCKADING harbor of {}", bname), theme::BAD_RED));
            }
            if let Some(aid) = s.carrying_army {
                let soldiers = app
                    .world
                    .armies
                    .get(aid.index())
                    .map(|a| a.soldiers.len())
                    .unwrap_or(0);
                lines.push((
                    format!("Embarked Army: {} soldiers aboard", soldiers),
                    theme::WARN_AMBER,
                ));
            } else if !s.carrying_settlers.is_empty() {
                lines.push((
                    format!("Carrying {} settlers", s.carrying_settlers.len()),
                    theme::GOOD_GREEN,
                ));
            }
            accent = if s.blockading_town.is_some() {
                theme::BAD_RED
            } else {
                theme::MYTHIC_CYAN
            };
        }
    }

    // 1e. Active Landless Camp
    if heading.is_empty() {
        if let Some(cidx) = app.pick_camp_at(cursor) {
            let camp = &app.world.camps[cidx];
            heading = format!("{} ({})", camp.name, human_camp_label(camp.kind));
            lines.push((
                format!("Captain: {} | {} members", app.world.full_name(camp.leader_id), camp.members.len()),
                theme::TEXT_PRIMARY,
            ));
            lines.push((format!("Camp Treasury: {}g", camp.treasury), theme::TEXT_MUTED));
            accent = theme::WARN_AMBER;
        }
    }

    // 1f. Active Scaffold (`progress < 100`)
    if heading.is_empty() {
        if let Some(sc) = app
            .world
            .scaffolds
            .iter()
            .find(|s| s.progress < 100 && s.tile == (tx, ty))
        {
            let tn = app.world.town(sc.town_id).map(|t| t.name.as_str()).unwrap_or("Town");
            heading = format!("Building {} of {} ({}%)", sc.kind.label(), tn, sc.progress);
            lines.push((
                format!(
                    "Timber {}/{} | Stone {}/{}",
                    sc.timber_delivered, sc.timber_needed, sc.stone_delivered, sc.stone_needed
                ),
                theme::TEXT_PRIMARY,
            ));
            accent = theme::WARN_AMBER;
        }
    }

    // 1g. Wildlife (Deer Herd / Grazing Livestock / Wild Predator)
    if heading.is_empty() {
        if let Some(hit) = app.pick_wildlife_at(cursor) {
            match hit {
                crate::app::WildlifeHit::Deer(idx) => {
                    let herd = &app.world.deer_herds[idx];
                    heading = format!("Wild Deer Herd ({} deer)", herd.count);
                    lines.push((
                        if herd.vis.fleeing {
                            "Startled and fleeing nearby movement.".to_string()
                        } else {
                            "Grazing peacefully in the wild.".to_string()
                        },
                        theme::TEXT_PRIMARY,
                    ));
                    accent = theme::GOOD_GREEN;
                }
                crate::app::WildlifeHit::Livestock(idx) => {
                    let a = &app.world.ambient_life.livestock[idx];
                    let kind = if a.is_cow { "Cattle" } else { "Sheep" };
                    heading = format!("Grazing {}", kind);
                    lines.push(("Town pasture livestock (milk, wool & meat).".to_string(), theme::TEXT_PRIMARY));
                    accent = theme::GOLD;
                }
                crate::app::WildlifeHit::Predator(_) => {
                    heading = "Forest Wolf".to_string();
                    lines.push(("Wild predator prowling the deep woods.".to_string(), theme::TEXT_PRIMARY));
                    accent = theme::BAD_RED;
                }
            }
        }
    }

    // 2. Building / House / FarmPlot / Workshop / Civic / Great Work / Abandoned Home
    if heading.is_empty() {
        if let Some(bid) = tile.building {
            if let Some(b) = app.world.buildings.get(bid.index()) {
                let town_name = app
                    .world
                    .town(b.town_id)
                    .map(|t| t.name.as_str())
                    .unwrap_or("Settlement");
                let prop = b
                    .property_id
                    .and_then(|pid| app.world.properties.get(pid.index()));

                if let Some(gw) = b.great_work {
                    heading = format!("{} of {}", gw.label(), town_name);
                    lines.push(("Communal Great Work landmark.".to_string(), theme::TEXT_PRIMARY));
                    accent = theme::GOLD_BRIGHT;
                } else if b.abandoned_years > 0 {
                    heading = format!("Overgrown {} of {}", b.kind.tier_label(b.tier), town_name);
                    lines.push((
                        format!("All that is left of an old building (abandoned {}y).", b.abandoned_years),
                        theme::TEXT_MUTED,
                    ));
                    accent = theme::TEXT_MUTED;
                } else if b.kind == genesis_sim::BuildingKind::FarmPlot {
                    heading = format!("{} Field of {}", b.crop_kind.label(), town_name);
                    let growth_txt = if app.world.clock.season == genesis_sim::Season::Winter {
                        "Fallow in Winter".to_string()
                    } else {
                        format!("Growth {}% ({})", b.crop_growth, app.world.clock.season.label())
                    };
                    let worth = prop.map(|p| p.estimated_value).unwrap_or(20);
                    lines.push((format!("{} | Soil {}% | Worth {}g", growth_txt, b.soil_health, worth), theme::TEXT_PRIMARY));
                    let landlord = prop
                        .and_then(|p| p.owner_id)
                        .and_then(|oid| {
                            let o = app.world.person(oid)?;
                            let h = app.world.house(o.house_id);
                            if let Some(hs) = h {
                                if matches!(o.role, genesis_sim::SocialRole::LandedNoble { .. } | genesis_sim::SocialRole::Ruler { .. }) {
                                    return Some(format!("House {}", hs.name));
                                }
                            }
                            Some(format!("Freehold: {}", app.world.full_name(oid)))
                        })
                        .unwrap_or_else(|| "Town Commons".to_string());
                    let is_freehold_owner = prop
                        .and_then(|p| p.owner_id)
                        .and_then(|oid| app.world.person(oid))
                        .is_some_and(|o| {
                            !matches!(
                                o.role,
                                genesis_sim::SocialRole::LandedNoble { .. }
                                    | genesis_sim::SocialRole::Ruler { .. }
                            )
                        });
                    let tenant = prop
                        .filter(|p| !p.tenants.is_empty())
                        .map(|p| {
                            p.tenants
                                .iter()
                                .take(2)
                                .map(|&tid| app.world.full_name(tid))
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_else(|| {
                            if is_freehold_owner {
                                "Owner-Worked".to_string()
                            } else {
                                "Unworked".to_string()
                            }
                        });
                    lines.push((format!("Landlord: {} | Tenant: {}", landlord, tenant), theme::TEXT_MUTED));
                    accent = theme::GOOD_GREEN;
                } else if b.kind == genesis_sim::BuildingKind::Dwelling {
                    heading = format!("{} of {}", b.kind.tier_label(b.tier), town_name);
                    if let Some(pr) = prop {
                        let owner = pr
                            .owner_id
                            .map(|oid| app.world.full_name(oid))
                            .unwrap_or_else(|| "Town Commons".to_string());
                        let residents: Vec<String> = app
                            .world
                            .people
                            .iter()
                            .filter(|p| p.alive && p.home_property == Some(pr.id))
                            .take(4)
                            .map(|p| app.world.full_name(p.id))
                            .collect();
                        let res_txt = if residents.is_empty() {
                            "Empty".to_string()
                        } else {
                            residents.join(", ")
                        };
                        lines.push((format!("Residents: {}", res_txt), theme::TEXT_PRIMARY));
                        lines.push((
                            format!("Owner: {} | Worth {}g | Cond {}%", owner, pr.estimated_value, b.condition),
                            theme::TEXT_MUTED,
                        ));
                    } else {
                        lines.push((format!("Condition {}% | Dwelling in {}", b.condition, town_name), theme::TEXT_MUTED));
                    }
                    accent = theme::GOLD;
                } else if b.kind == genesis_sim::BuildingKind::TownHall {
                    if let Some(tw) = app.world.town(b.town_id) {
                        let top = titles::top_liege(&app.world, tw.barony_title);
                        let cap_tag = if titles::realm_capital_town(&app.world, top) == Some(tw.id) {
                            match app.world.title(top).map(|t| t.tier) {
                                Some(genesis_sim::TitleTier::Empire) => " [Imperial Capital]",
                                Some(genesis_sim::TitleTier::Kingdom) => " [Royal Capital]",
                                Some(genesis_sim::TitleTier::Duchy) => " [Ducal Seat]",
                                _ => "",
                            }
                        } else {
                            ""
                        };
                        let river_tag = if tw.port_tile.is_some_and(|(px, py)| {
                            app.world.tile(px, py).terrain == genesis_sim::TerrainKind::River
                        }) {
                            " [River Port]"
                        } else {
                            ""
                        };
                        heading = format!("{} of {}{}{}", b.kind.tier_label(b.tier), town_name, cap_tag, river_tag);
                        let mut nobles = 0usize;
                        let mut burghers = 0usize;
                        let mut workers = 0usize;
                        let mut clergy = 0usize;
                        for &pid in &tw.residents {
                            if let Some(rp) = app.world.person(pid) {
                                if rp.alive && rp.age >= 16 {
                                    match rp.role {
                                        genesis_sim::SocialRole::Ruler { .. }
                                        | genesis_sim::SocialRole::LandedNoble { .. } => nobles += 1,
                                        genesis_sim::SocialRole::Burgher { .. } => burghers += 1,
                                        genesis_sim::SocialRole::Clergy { .. } => clergy += 1,
                                        _ => workers += 1,
                                    }
                                }
                            }
                        }
                        lines.push((
                            format!(
                                "Classes: {} Nobles | {} Burghers | {} Workers | {} Clergy",
                                nobles, burghers, workers, clergy
                            ),
                            theme::TEXT_PRIMARY,
                        ));
                        let trib = tw.seasonal_ledger.vassal_tribute;
                        let trib_note = if trib != 0 {
                            format!(" | Tribute {:+}g", trib)
                        } else {
                            String::new()
                        };
                        lines.push((
                            format!(
                                "Dev {} | Treasury {}g{} | Econ {} ({})",
                                tw.development,
                                tw.treasury,
                                trib_note,
                                tw.economy.score,
                                tw.economy.tier.label()
                            ),
                            theme::GOLD,
                        ));
                        for fac in app
                            .world
                            .factions
                            .iter()
                            .filter(|f| f.active && f.target_realm == top)
                            .take(2)
                        {
                            lines.push((
                                format!(
                                    "Faction: {} ({}% pwr, {}% discontent)",
                                    fac.name, fac.power_pct_of_crown, fac.discontent
                                ),
                                theme::WARN_AMBER,
                            ));
                        }
                    } else {
                        heading = format!("{} of {}", b.kind.tier_label(b.tier), town_name);
                    }
                    accent = theme::GOLD_BRIGHT;
                } else if b.kind == genesis_sim::BuildingKind::Library {
                    heading = format!("{} of {}", b.kind.tier_label(b.tier), town_name);
                    if let Some(tw) = app.world.town(b.town_id) {
                        let scholars: Vec<String> = tw
                            .residents
                            .iter()
                            .copied()
                            .filter(|&pid| {
                                app.world.person(pid).is_some_and(|p| {
                                    p.alive
                                        && matches!(
                                            p.role,
                                            genesis_sim::SocialRole::Burgher {
                                                craft: genesis_sim::CraftKind::Scholar,
                                                ..
                                            }
                                        )
                                })
                            })
                            .take(4)
                            .map(|pid| app.world.full_name(pid))
                            .collect();
                        let study_tech = tw.active_research_focus.or_else(|| {
                            genesis_sim::TechId::ALL
                                .iter()
                                .copied()
                                .find(|tech| !tw.known_techs.contains(tech) && tech.era() <= tw.era)
                        });
                        if let Some(tech) = study_tech {
                            let prog = tw.tech_progress.get(&tech).copied().unwrap_or(0);
                            let pct = ((prog as u32 * 100) / tech.cost().max(1) as u32).min(99);
                            lines.push((
                                format!("Researching: {} ({}%)", tech.label(), pct),
                                theme::MYTHIC_CYAN,
                            ));
                        }
                        let sch_str = if scholars.is_empty() {
                            "No resident scholars yet".to_string()
                        } else {
                            format!("Scholars ({}): {}", scholars.len(), scholars.join(", "))
                        };
                        lines.push((sch_str, theme::TEXT_PRIMARY));
                    }
                    accent = theme::MYTHIC_CYAN;
                } else if b.kind == genesis_sim::BuildingKind::Temple {
                    heading = format!("{} of {}", b.kind.tier_label(b.tier), town_name);
                    if let Some(fid) = app.world.town(b.town_id).and_then(|t| t.faith_id) {
                        if let Some(f) = app.world.faith(fid) {
                            let c_gold = app
                                .world
                                .economy_ledger
                                .faith_treasuries
                                .get(&fid)
                                .copied()
                                .unwrap_or(0);
                            lines.push((
                                format!("Faith: {} | Church Treasury: {}g | Fervor {}%", f.name, c_gold, f.fervor),
                                theme::FAITH_VIOLET,
                            ));
                            if let Some(act) = app.world.economy_ledger.faith_last_spend.get(&fid) {
                                lines.push((format!("Church Action: {}", act), theme::TEXT_PRIMARY));
                            }
                        }
                    } else {
                        lines.push(("Local folk shrine (no organized faith yet)".to_string(), theme::TEXT_MUTED));
                    }
                    accent = theme::FAITH_VIOLET;
                } else {
                    heading = format!("{} of {}", b.kind.tier_label(b.tier), town_name);
                    if let Some(pr) = prop {
                        let owner = pr
                            .owner_id
                            .map(|oid| app.world.full_name(oid))
                            .unwrap_or_else(|| "Town Hall".to_string());
                        lines.push((
                            format!("Owner: {} | Worth {}g | Cond {}%", owner, pr.estimated_value, b.condition),
                            theme::TEXT_PRIMARY,
                        ));
                        lines.push((
                            format!("Workers/Tenants: {} | Apprentices: {}", pr.tenants.len(), pr.apprentices.len()),
                            theme::TEXT_MUTED,
                        ));
                    } else {
                        lines.push((
                            format!("Civic building of {} | Condition {}%", town_name, b.condition),
                            theme::TEXT_PRIMARY,
                        ));
                    }
                    accent = theme::GOLD;
                }
            }
        }
    }

    // 3. Mythic Site of Power (STRICTLY checked BEFORE Walls so sites near walls are always hoverable!)
    if heading.is_empty() {
        if let Some(sid) = tile.site {
            if let Some(site) = app.world.mythic_sites.get(sid.index()) {
                heading = format!("{} (Mythic Site)", site.kind.name());
                lines.push((site.kind.effect_summary().to_string(), theme::TEXT_PRIMARY));
                let owner = site
                    .controlling_town
                    .and_then(|tid| app.world.town(tid))
                    .map(|t| t.name.as_str())
                    .unwrap_or("Unclaimed");
                let cd_txt = if site.cooldown_until_year > app.world.clock.year {
                    format!(" | Cooldown until Y{}", site.cooldown_until_year)
                } else {
                    String::new()
                };
                lines.push((format!("Controlled by: {} | Delves: {}{}", owner, site.delves_completed, cd_txt), theme::TEXT_MUTED));
                lines.push(("Click to inspect site lore & effects.".to_string(), theme::MYTHIC_CYAN));
                accent = theme::MYTHIC_CYAN;
            }
        }
    }

    // 3b. World Landmark hover tooltip (within 2 tiles)
    if heading.is_empty() {
        if let Some(lm) = app.world.landmarks.iter().find(|lm| {
            let dx = (lm.tile.0 as i32 - tx as i32).abs();
            let dy = (lm.tile.1 as i32 - ty as i32).abs();
            dx <= 2 && dy <= 2
        }) {
            heading = format!("{} ({})", lm.name, lm.kind.label());
            if let Some(dy) = lm.discovered_year {
                lines.push((format!("Discovered: Year {}", dy), theme::TEXT_PRIMARY));
            }
            if let Some(owner_id) = lm.owner_realm {
                let oname = app
                    .world
                    .title(owner_id)
                    .map(|t| titles::strip_tier_prefix(&t.name))
                    .unwrap_or_else(|| "Unknown Realm".to_string());
                lines.push((format!("Controlled by: {}", oname), theme::GOLD_BRIGHT));
            }
            lines.push(("Click to inspect this landmark.".to_string(), theme::MYTHIC_CYAN));
            accent = theme::GOLD_BRIGHT;
        }
    }

    // 3c. Historic Site hover tooltip (within 2 tiles)
    if heading.is_empty() {
        if let Some(hs) = app.world.historic_sites.iter().find(|hs| {
            let dx = (hs.tile.0 as i32 - tx as i32).abs();
            let dy = (hs.tile.1 as i32 - ty as i32).abs();
            dx <= 2 && dy <= 2
        }) {
            heading = format!("{} (Historic Site, Y{})", hs.name, hs.year);
            if !hs.description.is_empty() {
                lines.push((hs.description.clone(), theme::TEXT_PRIMARY));
            }
            if hs.casualties > 0 {
                lines.push((format!("Casualties: {}", hs.casualties), theme::BAD_RED));
            }
            lines.push(("Click to inspect this historic site.".to_string(), theme::GOLD));
            accent = theme::GOLD;
        }
    }

    // 4. Walls / Palisades / Gates / Watchtowers / WaterGates
    if heading.is_empty() && tile.wall != genesis_sim::WallKind::None {
        let tn = tile
            .wall_owner_town
            .and_then(|tid| app.world.town(tid))
            .map(|t| t.name.as_str())
            .unwrap_or("Settlement");
        heading = format!("{} of {}", human_wall_label(tile.wall), tn);
        lines.push((
            match tile.wall {
                genesis_sim::WallKind::TimberPalisade => "Wooden defensive stockade ring.".to_string(),
                genesis_sim::WallKind::TimberGate => "Wooden palisade gate; watchmen check travellers.".to_string(),
                genesis_sim::WallKind::TimberTower => "Elevated wooden watchtower watching the approaches.".to_string(),
                genesis_sim::WallKind::StoneWall => "Masonry curtain wall defending the town.".to_string(),
                genesis_sim::WallKind::Gatehouse => "Fortified stone entrance gate; guards check travellers.".to_string(),
                genesis_sim::WallKind::WaterGate => "Fortified river/canal chain gate.".to_string(),
                genesis_sim::WallKind::Watchtower => "Elevated stone lookout tower watching the approaches.".to_string(),
                genesis_sim::WallKind::None => String::new(),
            },
            theme::TEXT_PRIMARY,
        ));
        accent = theme::TEXT_PRIMARY;
    }

    // 5. Bridges
    if heading.is_empty() && tile.bridge != genesis_sim::BridgeMaterial::None {
        let mat = match tile.bridge {
            genesis_sim::BridgeMaterial::Timber => "Timber Bridge",
            genesis_sim::BridgeMaterial::TimberBurned => "Burned Timber Bridge",
            genesis_sim::BridgeMaterial::StoneArch => "Stone Arch Bridge",
            genesis_sim::BridgeMaterial::None => "Bridge",
        };
        heading = mat.to_string();
        if let Some(br) = app.world.bridges.iter().find(|b| b.tiles.contains(&(tx, ty))) {
            lines.push((
                format!("Tolls: {}g this yr ({}g last yr)", br.tolls_this_year, br.tolls_last_year),
                theme::GOLD,
            ));
            if let Some(owner_t) = app.world.town(br.town_id) {
                let top_r = titles::top_liege(&app.world, owner_t.barony_title);
                let embargoes: Vec<&str> = app
                    .world
                    .town_locks
                    .trade_embargo_until
                    .iter()
                    .filter(|(&(by, _), &u)| by == top_r && u > app.world.clock.year)
                    .filter_map(|(&(_, tgt), _)| app.world.title(tgt).map(|t| t.name.as_str()))
                    .take(3)
                    .collect();
                if !embargoes.is_empty() {
                    lines.push((
                        format!("Embargoing: {}", embargoes.join(", ")),
                        theme::BAD_RED,
                    ));
                }
            }
        } else {
            lines.push(("Water crossing connecting nearby roads.".to_string(), theme::TEXT_PRIMARY));
        }
        accent = theme::GOLD;
    }

    // 6. Historical Ruin
    if heading.is_empty() {
        if let Some(rid) = tile.ruin {
            if let Some(ruin) = app.world.ruins.get(rid.index()) {
                heading = format!("Ruins of {} (Y{}-Y{})", ruin.old_town_name, ruin.founded_year, ruin.fell_year);
                lines.push((format!("Fell due to: {}", ruin.fall_cause), theme::TEXT_PRIMARY));
                lines.push((
                    format!("Buried wealth: {}g | Lost techs: {}", ruin.buried_gold, ruin.lost_techs.len()),
                    theme::TEXT_MUTED,
                ));
                accent = theme::WARN_AMBER;
            }
        }
    }

    // 7. Infrastructure / Wilderness Terrain fallback
    if heading.is_empty() {
        let region_name = app
            .world
            .regions
            .get(tile.region_id.index())
            .map(|r| r.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Wilderness");
        let terrain_str = human_terrain_label(tile.terrain);
        if tile.road != genesis_sim::RoadTier::None {
            heading = format!("{} - {}", human_road_label(tile.road), region_name);
        } else {
            heading = format!("{} ({})", region_name, terrain_str);
        }
        let mut infra: Vec<&str> = Vec::new();
        if tile.has_canal {
            infra.push("Canal");
        }
        if tile.has_levee {
            infra.push("Levee");
        }
        if !infra.is_empty() {
            lines.push((format!("Works: {}", infra.join(", ")), theme::GOLD));
        }
        if let Some(oid) = tile.owner_town {
            if let Some(t) = app.world.town(oid) {
                let top_r = titles::top_liege(&app.world, t.barony_title);
                let rname = app.world.title(top_r).map(|rt| rt.name.as_str()).unwrap_or(t.name.as_str());
                lines.push((format!("Territory: {} ({})", t.name, rname), theme::GOLD_BRIGHT));
            }
        }
        if tile.terrain.is_walkable_land() {
            lines.push((
                format!(
                    "Weather: {} | Fertility {}% | Woods {}% | Ore {}%",
                    app.world.climate.global_weather.label(),
                    tile.fertility,
                    tile.forest_density,
                    tile.ore_richness
                ),
                theme::TEXT_MUTED,
            ));
        } else if tile.terrain.is_mountain() {
            let mdesc = if tile.terrain == genesis_sim::TerrainKind::SnowPeak {
                "Impassable alpine peaks"
            } else {
                "Impassable mountain peaks"
            };
            lines.push((
                format!("Weather: {} | {}", app.world.climate.global_weather.label(), mdesc),
                theme::TEXT_MUTED,
            ));
        } else if tile.terrain.is_water() {
            lines.push((
                format!("Weather: {} | Navigable waters", app.world.climate.global_weather.label()),
                theme::TEXT_MUTED,
            ));
        } else {
            lines.push((
                format!("Weather: {} | Impassable terrain", app.world.climate.global_weather.label()),
                theme::TEXT_MUTED,
            ));
        }
        accent = theme::TEXT_PRIMARY;
    }

    // Smart flipping placement: auto-sized height, flip LEFT near right edge,
    // ABOVE near bottom edge, strictly clamped ABOVE bottom Role/God Bar!
    let tip_w = 310.0_f32;
    let est_tip_h = (32.0 + lines.len() as f32 * 15.5).clamp(48.0, 140.0);
    let bottom_bar_ceiling = (canvas.max.y - 62.0).max(canvas.min.y + 42.0);
    let flip_left = cursor.x + 18.0 + tip_w > canvas.max.x - 8.0;
    let flip_above = cursor.y + 18.0 + est_tip_h > bottom_bar_ceiling;
    let tip_x = if flip_left {
        (cursor.x - tip_w - 14.0).max(canvas.min.x + 8.0)
    } else {
        cursor.x + 18.0
    };
    let tip_y = if flip_above {
        (cursor.y - est_tip_h - 14.0).max(canvas.min.y + 42.0)
    } else {
        (cursor.y + 16.0).min((bottom_bar_ceiling - est_tip_h).max(canvas.min.y + 42.0))
    };

    egui::Area::new(egui::Id::new("rich_tile_hover_tooltip"))
        .order(Order::Tooltip)
        .interactable(false)
        .movable(false)
        .fixed_pos(Pos2::new(tip_x, tip_y))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 245))
                .stroke(Stroke::new(1.1_f32, accent))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_width(tip_w);
                    ui.label(RichText::new(heading).color(accent).strong().size(11.5));
                    for (txt, col) in lines {
                        ui.label(RichText::new(txt).color(col).size(10.5));
                    }
                });
        });
}

#[inline]
fn self_army_ref(world: &genesis_sim::SimWorld, idx: usize) -> &genesis_sim::Army {
    &world.armies[idx]
}

fn draw_toasts(app: &GenesisApp, ctx: &egui::Context, canvas: Rect) {
    if app.toasts.is_empty() {
        return;
    }
    egui::Area::new(egui::Id::new("toast_stack"))
        .order(Order::Foreground)
        .interactable(false)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(Pos2::new(canvas.max.x - 12.0, canvas.max.y - 54.0))
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                for toast in &app.toasts {
                    let stroke = if toast.ok { theme::GOLD } else { theme::BAD_RED };
                    let text_col = if toast.ok { theme::TEXT_PRIMARY } else { Color32::from_rgb(255, 190, 190) };
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(22, 26, 38, 240))
                        .stroke(Stroke::new(1.1_f32, stroke))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_max_width(340.0);
                            ui.label(RichText::new(&toast.text).color(text_col).size(12.0));
                        });
                }
            });
        });
}

fn daily_order_label(order: DailyOrder) -> &'static str {
    match order {
        DailyOrder::WorkFocus => "Work",
        DailyOrder::TrainCraft => "Train",
        DailyOrder::MarketTrade => "Market",
        DailyOrder::SocializeTavern => "Tavern",
        DailyOrder::TendHearth => "Hearth",
        DailyOrder::RestRecover => "Rest",
    }
}

fn god_power_description(power: GodPower) -> &'static str {
    match power {
        GodPower::Bless => "Bestows divine blessing on a soul or town: boosts vitality, crop fortune, and prestige.",
        GodPower::Heal => "Mends wounds, cures plague carriers, and lifts Stress in the target area.",
        GodPower::Afflict => "Strikes a mortal or settlement with illness, dread, and unrest.",
        GodPower::Genius => "Awakens extraordinary scholarship and mastery in a chosen mortal.",
        GodPower::Rain => "Summons gentle nourishing rains, restoring soil fertility and quenching drought.",
        GodPower::Drought => "Parches fields and drains granaries, straining local food security.",
        GodPower::Plague => "Seeds a carrier-borne epidemic in a settlement that spreads along trade routes.",
        GodPower::Deer => "Populates nearby woods and meadows with thriving wild deer herds.",
        GodPower::Wisdom => "Accelerates scholarly research and experiential technology discovery in a town.",
        GodPower::Migrate => "Inspires a settlement to dispatch a settler expedition toward open frontiers.",
        GodPower::Discord => "Sows bitter rivalry and war fever between neighbouring realms.",
        GodPower::Concord => "Calms feuds, lifts unrest, and fosters goodwill and peace between realms.",
    }
}

pub fn inhabited_realm_active_wars(app: &GenesisApp, pid: genesis_sim::PersonId) -> Vec<genesis_sim::WarId> {
    let Some(primary) = titles::primary_title(&app.world, pid) else {
        return Vec::new();
    };
    let top = titles::top_liege(&app.world, primary);
    app.world
        .active_wars
        .iter()
        .filter(|w| w.involves(top) || w.involves(primary))
        .map(|w| w.id)
        .collect()
}
