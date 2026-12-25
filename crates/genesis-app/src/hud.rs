//! Responsive Zero-Overlap CK3 HUD:
//! - Auto-responsive Top Bar (zero clipping down to 800px width)
//! - Inhabit Mode Strip (Title, Stress bar, Active Scheme, Daily Order, Follow/Free, Ascend)
//! - Top-Center 3-Line Causal Chronicle Ticker (shifted clear of Right Inspector & hidden behind modals)
//! - Watchlist (`* Pin`) Side Chip
//! - Bottom-Left 2x3 Map Modes + Live Clickable/Draggable Minimap + Contextual Legend (auto-hidden under modals)
//! - Bottom-Center 12 God Powers / Contextual Inhabit Role Action Bar with tooltips STRICTLY ABOVE the bar!

use crate::app::{
    map_mode_label, rgba_to_color_image, ActiveModal, GenesisApp, HistoryTab, PlacesTab, SimSpeed,
    TargetPickerKind, ALL_ART_MAP_MODES,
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

                    // Prayers button with live unanswered badge
                    let pending_prayers = app
                        .world
                        .prayers
                        .iter()
                        .filter(|p| p.answered.is_none())
                        .count();
                    let prayer_text = if pending_prayers > 0 {
                        format!("Prayers ({})", pending_prayers)
                    } else {
                        "Prayers".to_string()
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

    // Auto-slow filter popover cleanly anchored below Top Bar
    if app.show_auto_slow_popover {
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

    // 4. Watchlist (`* Pin`) Compact Side Chip
    if !modal_blocking && !app.world.watch_pins.is_empty() {
        draw_watchlist_chip(app, ctx, canvas);
    }

    // 5. Bottom-Left Map Modes + Minimap + Region Hover + Contextual Legend (Legend auto-hidden under modals!)
    draw_bottom_left_panel(app, ctx, canvas, modal_blocking);

    // 6. Bottom-Center 12 God Powers / Contextual Role Action Bar (Tooltips strictly ABOVE bar!)
    if !modal_blocking {
        draw_bottom_action_bar(app, ctx, canvas);
    }

    // 6b. Rich Unity-Style Tile / Farm / Building / Site / Ruin Hover Tooltip
    if !modal_blocking {
        draw_rich_tile_tooltip(app, ctx, canvas);
    }

    // 7. Toast Feedback Stack
    draw_toasts(app, ctx, canvas);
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
        .map(|tid| format!("{} ", titles::displayed_ruler_title(&app.world, tid)))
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
    let mut jump_target: Option<(Option<genesis_sim::TownId>, Option<(u16, u16)>, String)> = None;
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
    let mut unpin: Option<WatchPin> = None;
    let mut click_person: Option<genesis_sim::PersonId> = None;
    let mut click_town: Option<genesis_sim::TownId> = None;
    let mut click_house: Option<genesis_sim::HouseId> = None;

    egui::Area::new(egui::Id::new("watchlist_chip"))
        .order(Order::Middle)
        .fixed_pos(Pos2::new(canvas.min.x + 8.0, top_y))
        .show(ctx, |ui| {
            theme::hud_bar_frame().show(ui, |ui| {
                ui.set_max_width(210.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("* Watchlist ({})", pins.len())).color(theme::GOLD).strong().size(11.5));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle = if app.watchlist_collapsed { "+" } else { "-" };
                        if ui.small_button(toggle).clicked() {
                            app.watchlist_collapsed = !app.watchlist_collapsed;
                        }
                    });
                });
                if !app.watchlist_collapsed {
                    ui.separator();
                    for pin in pins.iter().take(8) {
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
                                        .map(|a| format!("[MYTHIC] {}", a.name))
                                        .unwrap_or_else(|| "Artifact".to_string());
                                    (nm, theme::MYTHIC_CYAN)
                                }
                            };
                            if ui.link(RichText::new(label).color(color).size(11.0)).clicked() {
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
                }
            });
        });

    if let Some(p) = unpin {
        app.execute_cmd(PlayerCommand::ToggleWatchPin(p));
    }
    if let Some(pid) = click_person {
        app.select_person(pid, true);
    } else if let Some(tid) = click_town {
        app.select_town(tid, true);
    } else if let Some(hid) = click_house {
        app.open_dynasty_tree(hid);
    }
}

fn draw_bottom_left_panel(app: &mut GenesisApp, ctx: &egui::Context, _canvas: Rect, modal_blocking: bool) {
    let minimap_w: u32 = 216;
    let minimap_h: u32 = 152;

    // 1. Separate floating area for Region Readout + Map-Mode Legend anchored cleanly ABOVE the fixed minimap!
    //    Separating this guarantees the Minimap NEVER shifts/jitters when region text or legend toggles.
    let show_legend = !modal_blocking && app.opts.map_mode != ArtMapMode::Terrain;
    let show_region = !modal_blocking && app.hovered_region_name.is_some();
    if show_legend || show_region {
        egui::Area::new(egui::Id::new("bottom_left_legend_and_region"))
            .order(Order::Middle)
            .movable(false)
            .anchor(Align2::LEFT_BOTTOM, Vec2::new(8.0, -238.0))
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    if show_legend {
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
                                .max_height(124.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| match app.opts.map_mode {
                                    ArtMapMode::Realms => {
                                        // STRICT Realms legend filter: ONLY living independent top-level realms holding >= 1 living town!
                                        let mut realm_counts: std::collections::BTreeMap<genesis_sim::TitleId, usize> =
                                            std::collections::BTreeMap::new();
                                        for town in &app.world.towns {
                                            if !town.alive {
                                                continue;
                                            }
                                            let top = titles::top_liege(&app.world, town.barony_title);
                                            *realm_counts.entry(top).or_insert(0) += 1;
                                        }
                                        let mut sorted: Vec<(genesis_sim::TitleId, usize)> = realm_counts.into_iter().collect();
                                        sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

                                        let mut shown = 0;
                                        for (rid, town_cnt) in sorted {
                                            if let Some(t) = app.world.title(rid) {
                                                if t.dissolved_year.is_none() && t.de_facto_liege.is_none() {
                                                    let lbl = format!("{} ({})", t.name, town_cnt);
                                                    legend_swatch(ui, theme::palette_color32(t.color_idx), &lbl);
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
                                            legend_swatch(ui, theme::palette_color32(c.color_idx), &c.name);
                                        }
                                    }
                                    ArtMapMode::Faiths => {
                                        if app.world.faiths.is_empty() {
                                            ui.label(RichText::new("Folk shrines (no organized faiths yet)").color(theme::TEXT_MUTED).size(10.5));
                                        } else {
                                            for f in &app.world.faiths {
                                                legend_swatch(ui, theme::palette_color32(f.color_idx), &f.name);
                                            }
                                        }
                                    }
                                    ArtMapMode::Trade => {
                                        legend_swatch(ui, theme::GOLD_BRIGHT, "Booming / Trade Hub");
                                        legend_swatch(ui, theme::GOOD_GREEN, "Prosperous");
                                        legend_swatch(ui, Color32::from_rgb(120, 175, 220), "Steady");
                                        legend_swatch(ui, theme::BAD_RED, "Crisis / Blockaded");
                                    }
                                    ArtMapMode::Unrest => {
                                        legend_swatch(ui, theme::GOOD_GREEN, "Calm (0-25)");
                                        legend_swatch(ui, theme::WARN_AMBER, "Restless (26-60)");
                                        legend_swatch(ui, theme::BAD_RED, "Riot / Revolt / Siege");
                                        legend_swatch(ui, theme::FAITH_VIOLET, "Plague Outbreak");
                                    }
                                    ArtMapMode::Terrain => {}
                                });
                        });
                        ui.add_space(3.0);
                    }

                    if show_region {
                        if let Some(region_name) = &app.hovered_region_name {
                            egui::Frame::NONE
                                .fill(Color32::from_rgba_unmultiplied(20, 24, 36, 232))
                                .stroke(Stroke::new(1.0_f32, theme::BORDER_GOLD))
                                .corner_radius(CornerRadius::same(3))
                                .inner_margin(Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.set_min_width(minimap_w as f32);
                                    ui.label(RichText::new(region_name).color(theme::GOLD_BRIGHT).size(11.5));
                                });
                        }
                    }
                });
            });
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
                    ui.add_space(4.0);
                    // Re-render & re-upload base minimap ONLY when map data actually changes (zero 60 FPS flicker!)
                    let cache_key = (
                        app.opts.map_mode,
                        app.world.clock.season as u8,
                        app.world.clock.total_days,
                        app.world.topology.topology_version,
                        app.world.living_town_count(),
                    );
                    if app.minimap_tex.is_none() || app.minimap_cache_key != Some(cache_key) {
                        let mm_buf = app.art.render_minimap_base(
                            &app.world,
                            app.opts.map_mode,
                            minimap_w,
                            minimap_h,
                        );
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
                    if let Some(tex) = &app.minimap_tex {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    // Crisp 60 FPS camera viewport rectangle painted directly over cached minimap!
                    let (vw, vh) = app.last_world_buf_size;
                    let tile_px = (crate::app::TILE_BASE_PX * app.cam.zoom).max(0.001);
                    let half_tiles_w = (vw as f32 * 0.5) / tile_px;
                    let half_tiles_h = (vh as f32 * 0.5) / tile_px;
                    let world_w = app.world.width.max(1) as f32;
                    let world_h = app.world.height.max(1) as f32;
                    let x0 = ((app.cam.center_x - half_tiles_w) / world_w).clamp(0.0, 1.0);
                    let y0 = ((app.cam.center_y - half_tiles_h) / world_h).clamp(0.0, 1.0);
                    let x1 = ((app.cam.center_x + half_tiles_w) / world_w).clamp(0.0, 1.0);
                    let y1 = ((app.cam.center_y + half_tiles_h) / world_h).clamp(0.0, 1.0);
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

                    // Pulsing gold pin overlay on the Minimap matching Chronicle jump!
                    if let Some(pin) = &app.map_pin {
                        let nx = (pin.tile.0 as f32 + 0.5) / world_w;
                        let ny = (pin.tile.1 as f32 + 0.5) / world_h;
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

                    // Click or drag inside minimap to pan world camera directly
                    if resp.clicked() || resp.dragged() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            let nx = ((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                            let ny = ((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                            app.follow_person = None;
                            app.cam.center_x = nx * app.world.width as f32;
                            app.cam.center_y = ny * app.world.height as f32;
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
                                if role_btn(ui, &war_lbl, at_war_count > 0, war_tip, &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::WarAndPeace);
                                }
                                if role_btn(ui, "Taxes & Laws", false, "Adjust Realm Taxation, Levies, Crown Authority, Succession Law, and Quarantine.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::RealmLaws);
                                }
                                if role_btn(ui, "Vassal Charter", false, "Grant Duchies or Vassal Kingdoms and manage feudal obligations.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::VassalCharter);
                                }
                                if role_btn(ui, "Send Envoy", false, "Dispatch a diplomatic envoy to forge Alliances, Non-Aggression, or Trade Charters.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SendEnvoy);
                                }
                                if role_btn(ui, "Council & Works", false, "Set Town Research Focus, launch Communal Great Works, or sponsor Culture acceptance.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::CouncilAndResearch);
                                }
                                if role_btn(ui, "War Directive", false, "Direct realm armies: Besiege, Relieve, Blockade Port, Defend Capital, or Lead Host.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::WarDirective);
                                }
                                if role_btn(ui, "Culture", false, "Promote Cultural Acceptance or form a Hybrid Culture (45 yrs + 50% acceptance).", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::CultureAction);
                                }
                                if role_btn(ui, "Sponsor Delve", false, "Sponsor an expedition to a Mythic Site of Power or Historical Ruin.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                            }
                            RoleBarKind::Noble => {
                                if role_btn(ui, "Sway / Bribe", false, "Build alliances and court leverage by swaying or gifting gold to nobles and rulers.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwayOrBribe);
                                }
                                if role_btn(ui, "Plot / Challenge", false, "Launch a hostile scheme, pry secrets, or challenge a rival to an honour duel.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::PlotOrChallenge);
                                }
                                if role_btn(ui, "Swear Vengeance", false, "Swear a blood oath against a rival (blocked if already sworn against that target).", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwearVengeance);
                                }
                                if role_btn(ui, "Sponsor Delve", false, "Sponsor a younger knight or adventurer to delve a Mythic Site or Historical Ruin.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn(ui, "Life Path", false, "Choose or view your 5-step Life Path (Craft, Sword, Shadow, or Faith).", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::LifePathSelect);
                                }
                            }
                            RoleBarKind::Clergy => {
                                if role_btn(ui, "Preach & Sway", false, "Sway local souls, demand conversion, or mediate bitter feuds.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwayOrBribe);
                                }
                                if role_btn(ui, "Delve Relics", false, "Seek ancient codices and relics in Mythic Sites or Historical Ruins.", &mut hovered_tooltip) {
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
                                if role_btn(ui, "Work & Craft", false, "Focus your locked occupation on daily craft production and mastery.", &mut hovered_tooltip) {
                                    app.execute_cmd(PlayerCommand::SetDailyOrder(DailyOrder::WorkFocus));
                                }
                                if role_btn(ui, "Buy Property", false, "Purchase a Cottage, Workshop, Ship, or Estate to climb the social ladder.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::BuyOrUpgradeProperty);
                                }
                                if role_btn(ui, "Trade & Guild", false, "Focus on market trading and local merchant contacts.", &mut hovered_tooltip) {
                                    app.execute_cmd(PlayerCommand::SetDailyOrder(DailyOrder::MarketTrade));
                                }
                                if role_btn(ui, "Swear Vengeance", false, "Swear vengeance against an enemy (blocked if already sworn against them).", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::SwearVengeance);
                                }
                                if role_btn(ui, "Delve Site", false, "Venture into a Mythic Site of Power or Historical Ruin for glory and artifacts.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn(ui, "Found Colony", false, "Lead an overcrowded frontier settler expedition to found a new town.", &mut hovered_tooltip) {
                                    app.execute_cmd(PlayerCommand::FoundFrontierTown {
                                        origin: genesis_sim::FoundingOrigin::OvercrowdedColony,
                                    });
                                }
                                if role_btn(ui, "Life Path", false, "Choose or track your 5-step Life Path progression.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::LifePathSelect);
                                }
                            }
                            RoleBarKind::LandlessCamp => {
                                if role_btn(ui, "Move Camp", app.pending_move_camp_click, "Click a land tile on the map; your captain and entire band march there together.", &mut hovered_tooltip) {
                                    app.pending_move_camp_click = !app.pending_move_camp_click;
                                    if app.pending_move_camp_click {
                                        app.push_toast(true, "Click any walkable land tile on the map to relocate your camp.");
                                    }
                                }
                                if role_btn(ui, "Conquest Adventure", false, "Launch a fought Conquest Adventure against a frontier town.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::ConquestAdventure);
                                }
                                if role_btn(ui, "Delve Site", false, "Lead your band to delve a Mythic Site of Power or Historical Ruin.", &mut hovered_tooltip) {
                                    app.active_modal = ActiveModal::TargetPicker(TargetPickerKind::DelveSiteOrRuin);
                                }
                                if role_btn(ui, "Swear Vengeance", false, "Mark an enemy for vengeance (blocked if already sworn).", &mut hovered_tooltip) {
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

fn draw_rich_tile_tooltip(app: &GenesisApp, ctx: &egui::Context, canvas: Rect) {
    if !app.map_hovered || ctx.is_pointer_over_area() {
        return;
    }
    let (Some((tx, ty)), Some(cursor)) = (app.opts.hovered_tile, app.hovered_screen_pos) else {
        return;
    };
    if !app.world.in_bounds(tx as i32, ty as i32) {
        return;
    }

    let tile = app.world.tile(tx, ty);
    let mut heading = String::new();
    let mut subline = String::new();
    let mut accent = theme::GOLD_BRIGHT;

    // 1. Hovered living villager takes crisp priority if zoomed in
    if let Some(pid) = app.opts.hovered_person {
        if let Some(p) = app.world.person(pid) {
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
                genesis_sim::CarryKind::Scroll => " | Dispatch",
                genesis_sim::CarryKind::Torch => " | Torch",
            };
            heading = format!("{} · {} (Age {})", app.world.full_name(pid), role, p.age);
            subline = format!("{}{} | {}g", act, carry_str, p.wealth);
            accent = theme::GOLD_BRIGHT;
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
            heading = format!("Trader {} - Caravan ({} -> {})", trader, origin, target);
            subline = format!("Cargo: {} {} | Purse: {}g", c.amount, c.good.label(), c.gold_carried);
            accent = theme::GOLD;
        }
    }

    // 1c. Active Army
    if heading.is_empty() {
        if let Some(aidx) = app.pick_army_at(cursor) {
            let a = &self_army_ref(&app.world, aidx);
            let rname = app.world.title(a.realm_id).map(|t| t.name.as_str()).unwrap_or("Realm");
            let cmdr = a
                .commander
                .map(|cid| app.world.full_name(cid))
                .unwrap_or_else(|| "Captain".to_string());
            heading = format!("{} Host ({} soldiers)", rname, a.soldiers.len());
            subline = format!("Led by {} | {} | Morale {}%", cmdr, a.gear_tier.short_label(), a.morale);
            accent = theme::BAD_RED;
        }
    }

    // 1d. Active Ship
    if heading.is_empty() {
        if let Some(sidx) = app.pick_ship_at(cursor) {
            let s = &app.world.ships[sidx];
            let owner = s
                .owner_town
                .and_then(|tid| app.world.town(tid))
                .map(|t| t.name.as_str())
                .unwrap_or("Independent");
            let cap = s
                .captain_id
                .map(|cid| app.world.full_name(cid))
                .unwrap_or_else(|| "Skipper".to_string());
            heading = format!("{:?} of {} (Hull {}%)", s.kind, owner, s.hull);
            if let Some(g) = s.cargo_good {
                subline = format!("Captain {} | Cargo: {} {}", cap, s.cargo_amount, g.label());
            } else {
                subline = format!("Captain {}", cap);
            }
            accent = theme::MYTHIC_CYAN;
        }
    }

    // 1e. Active Landless Camp
    if heading.is_empty() {
        if let Some(cidx) = app.pick_camp_at(cursor) {
            let camp = &app.world.camps[cidx];
            heading = format!("{} ({:?})", camp.name, camp.kind);
            subline = format!(
                "Captain {} | {} members | Treasury {}g",
                app.world.full_name(camp.leader_id),
                camp.members.len(),
                camp.treasury
            );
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
            subline = format!(
                "Timber {}/{} | Stone {}/{}",
                sc.timber_delivered, sc.timber_needed, sc.stone_delivered, sc.stone_needed
            );
            accent = theme::WARN_AMBER;
        }
    }

    // 2. Building / FarmPlot / Great Work / Abandoned Home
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
                    subline = "Communal Great Work landmark".to_string();
                    accent = theme::GOLD_BRIGHT;
                } else if b.abandoned_years > 0 {
                    heading = format!("Overgrown {} of {}", b.kind.tier_label(b.tier), town_name);
                    subline = format!(
                        "All that is left of an old building (abandoned {}y)",
                        b.abandoned_years
                    );
                    accent = theme::TEXT_MUTED;
                } else if b.kind == genesis_sim::BuildingKind::FarmPlot {
                    heading = format!("Wheat Field of {}", town_name);
                    let worth = prop.map(|p| p.estimated_value).unwrap_or(20);
                    let landlord = prop
                        .and_then(|p| p.owner_id)
                        .and_then(|oid| app.world.person(oid))
                        .and_then(|o| app.world.house(o.house_id))
                        .map(|h| format!("House {}", h.name))
                        .unwrap_or_else(|| "Town Commons".to_string());
                    let tenant = prop
                        .and_then(|p| p.tenants.first().copied())
                        .map(|tid| app.world.full_name(tid))
                        .unwrap_or_else(|| "Freeholder".to_string());
                    subline = format!(
                        "Growing {}%, soil {}% | worth {}g | Landlord: {} | Tenant: {}",
                        b.crop_growth, b.soil_health, worth, landlord, tenant
                    );
                    accent = theme::GOOD_GREEN;
                } else {
                    heading = format!("{} of {}", b.kind.tier_label(b.tier), town_name);
                    if let Some(pr) = prop {
                        let owner = pr
                            .owner_id
                            .map(|oid| app.world.full_name(oid))
                            .unwrap_or_else(|| "Town Hall".to_string());
                        subline = format!(
                            "worth {}g | Owner: {} | Tenants: {} | Apprentices: {}",
                            pr.estimated_value,
                            owner,
                            pr.tenants.len(),
                            pr.apprentices.len()
                        );
                    } else {
                        subline = format!("Condition {}% | Public building of {}", b.condition, town_name);
                    }
                    accent = theme::GOLD;
                }
            }
        }
    }

    // 3. Mythic Site of Power
    if heading.is_empty() {
        if let Some(sid) = tile.site {
            if let Some(site) = app.world.mythic_sites.get(sid.index()) {
                heading = format!("{} (Mythic Site)", site.kind.name());
                subline = format!("{} | Delves: {}", site.kind.effect_summary(), site.delves_completed);
                accent = theme::MYTHIC_CYAN;
            }
        }
    }

    // 4. Historical Ruin
    if heading.is_empty() {
        if let Some(rid) = tile.ruin {
            if let Some(ruin) = app.world.ruins.get(rid.index()) {
                heading = format!("Ruins of {} (Y{}-Y{})", ruin.old_town_name, ruin.founded_year, ruin.fell_year);
                subline = format!(
                    "{} | Buried: {}g, {} lost techs",
                    ruin.fall_cause,
                    ruin.buried_gold,
                    ruin.lost_techs.len()
                );
                accent = theme::WARN_AMBER;
            }
        }
    }

    // 5. Wilderness Terrain fallback
    if heading.is_empty() {
        let region_name = app
            .world
            .regions
            .get(tile.region_id.index())
            .map(|r| r.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Wilderness");
        let terrain_str = format!("{:?}", tile.terrain);
        heading = format!("{} ({})", region_name, terrain_str);
        if tile.terrain.is_walkable_land() {
            subline = format!(
                "Fertility {}% | Woods {}% | Ore {}%",
                tile.fertility, tile.forest_density, tile.ore_richness
            );
        } else {
            subline = "Navigable waters".to_string();
        }
        accent = theme::TEXT_PRIMARY;
    }

    // Smart flipping placement: flip LEFT of cursor near right edge, ABOVE cursor near bottom edge,
    // and strictly clamped ABOVE the bottom Role/God Bar (`y_max` guard) with zero hover flicker!
    let tip_w = 295.0_f32;
    let tip_h = 62.0_f32;
    let bottom_bar_ceiling = (canvas.max.y - 62.0).max(canvas.min.y + 42.0);
    let flip_left = cursor.x + 18.0 + tip_w > canvas.max.x - 8.0;
    let flip_above = cursor.y + 18.0 + tip_h > bottom_bar_ceiling;
    let tip_x = if flip_left {
        (cursor.x - tip_w - 14.0).max(canvas.min.x + 8.0)
    } else {
        cursor.x + 18.0
    };
    let tip_y = if flip_above {
        (cursor.y - tip_h - 14.0).max(canvas.min.y + 42.0)
    } else {
        (cursor.y + 16.0).min((bottom_bar_ceiling - tip_h).max(canvas.min.y + 42.0))
    };

    egui::Area::new(egui::Id::new("rich_tile_hover_tooltip"))
        .order(Order::Tooltip)
        .interactable(false)
        .movable(false)
        .fixed_pos(Pos2::new(tip_x, tip_y))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(18, 22, 34, 242))
                .stroke(Stroke::new(1.1_f32, accent))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_width(tip_w);
                    ui.label(RichText::new(heading).color(accent).strong().size(11.5));
                    if !subline.is_empty() {
                        ui.label(RichText::new(subline).color(theme::TEXT_PRIMARY).size(10.5));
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
