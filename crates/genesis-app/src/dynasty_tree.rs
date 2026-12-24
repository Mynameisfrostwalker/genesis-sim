//! Interactive Pannable & Zoomable Visual Dynasty Tree (`egui::Painter` Canvas):
//! - Clean `40px` vertical padding below the `Bloodline & Legacy` header bar so top ancestor
//!   nodes NEVER overlap header text!
//! - Orthogonal parent-child & horizontal marriage connector lines
//! - Crisp `32x32` procedural portraits via `ArtEngine::render_portrait`, ruler crowns,
//!   `[MYTHIC]` / Child of Prophecy markers, life dates, living/dead markers, and cadet branch links
//! - Clicking any node opens their Character Sheet in the Right Inspector!

use crate::app::{ActiveModal, GenesisApp, Selection};
use crate::theme;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Order, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, Vec2,
};
use genesis_sim::{titles, ActivityMode, HouseId, PersonId};
use std::collections::{BTreeMap, BTreeSet};

pub const HEADER_TO_TREE_GAP_PX: f32 = 40.0;
const NODE_W: f32 = 164.0;
const NODE_H: f32 = 76.0;
const HORIZ_SPACING: f32 = 24.0;
const VERT_SPACING: f32 = 46.0;

#[derive(Clone, Debug)]
pub struct DynastyTreeState {
    pub house_id: Option<HouseId>,
    pub pan: Vec2,
    pub zoom: f32,
}

impl Default for DynastyTreeState {
    fn default() -> Self {
        Self {
            house_id: None,
            pan: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl DynastyTreeState {
    pub fn reset_for_house(&mut self, house_id: HouseId) {
        self.house_id = Some(house_id);
        self.pan = Vec2::ZERO;
        self.zoom = 1.0;
    }
}

#[derive(Clone, Debug)]
struct LayoutNode {
    person_id: PersonId,
    pos: Pos2, // World coordinates in tree-space (top-left of card)
}

pub fn draw_dynasty_tree_modal(app: &mut GenesisApp, ctx: &egui::Context, house_id: HouseId) {
    let Some(house) = app.world.house(house_id).cloned() else {
        app.active_modal = ActiveModal::None;
        return;
    };

    // Dimmed backdrop
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("dynasty_tree_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_rect(screen, Sense::click());
            ui.painter().rect_filled(
                screen,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(10, 12, 18, 175),
            );
        });

    let win_w = (screen.width() - 64.0).clamp(680.0, 1140.0);
    let win_h = (screen.height() - 68.0).clamp(480.0, 740.0);

    let mut close = false;
    let mut jump_house: Option<HouseId> = None;
    let mut clicked_person: Option<PersonId> = None;

    // Collect members belonging to this house (plus married spouses for clear family lines)
    let members: Vec<PersonId> = app
        .world
        .people
        .iter()
        .filter(|p| p.house_id == house_id)
        .map(|p| p.id)
        .collect();
    let living_count = members
        .iter()
        .filter(|&&pid| app.world.person(pid).is_some_and(|p| p.alive))
        .count();

    // Cadet branches spawned from this house
    let cadet_houses: Vec<(HouseId, String)> = app
        .world
        .houses
        .iter()
        .filter(|h| h.parent_house == Some(house_id))
        .map(|h| (h.id, h.name.clone()))
        .collect();

    egui::Window::new("dynasty_tree_window")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(win_w, win_h))
        .frame(theme::modal_frame())
        .show(ctx, |ui| {
            // --- Header Band (House Identity + Bloodline & Legacy + Cadet Links + Zoom Controls) ---
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        let col = theme::palette_color32(house.color_idx);
                        ui.label(
                            RichText::new(format!("House {}", house.name))
                                .color(col)
                                .strong()
                                .size(19.0),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Founded Y{} | {} living / {} total | Prestige {}",
                                house.founded_year,
                                living_count,
                                members.len(),
                                house.prestige
                            ))
                            .color(theme::TEXT_MUTED)
                            .size(12.0),
                        );
                    });

                    // Bloodline & Legacy line (strictly separated by 40px below from top ancestor nodes!)
                    ui.horizontal_wrapped(|ui| {
                        if let Some(bl_id) = house.bloodline {
                            if let Some(bl) = app.world.bloodlines.get(bl_id.index()) {
                                let bcol = if bl.kind.is_curse() {
                                    theme::BAD_RED
                                } else {
                                    theme::MYTHIC_CYAN
                                };
                                let state = if bl.lifted_year.is_some() { " (Lifted)" } else { "" };
                                ui.label(
                                    RichText::new(format!("Bloodline: {}{}", bl.kind.label(), state))
                                        .color(bcol)
                                        .strong()
                                        .size(12.0),
                                );
                            }
                        } else {
                            ui.label(
                                RichText::new("Bloodline: None yet")
                                    .color(theme::TEXT_MUTED)
                                    .size(11.5),
                            );
                        }

                        if !house.unlocked_legacies.is_empty() {
                            let legs: Vec<&str> = house.unlocked_legacies.iter().map(|l| l.label()).collect();
                            ui.label(
                                RichText::new(format!("| Legacies: {}", legs.join(", ")))
                                    .color(theme::GOLD_BRIGHT)
                                    .size(11.5),
                            );
                        }

                        if let Some(parent_hid) = house.parent_house {
                            if let Some(ph) = app.world.house(parent_hid) {
                                ui.label(RichText::new("| Cadet of:").color(theme::TEXT_MUTED).size(11.5));
                                if ui.link(RichText::new(format!("House {}", ph.name)).size(11.5)).clicked() {
                                    jump_house = Some(parent_hid);
                                }
                            }
                        }
                        if !cadet_houses.is_empty() {
                            ui.label(RichText::new("| Cadet Branches:").color(theme::TEXT_MUTED).size(11.5));
                            for (cid, cname) in cadet_houses.iter().take(4) {
                                if ui.link(RichText::new(format!("House {}", cname)).size(11.5)).clicked() {
                                    jump_house = Some(*cid);
                                }
                            }
                        }
                        if !house.blood_feuds.is_empty() {
                            let feuds: Vec<String> = house
                                .blood_feuds
                                .iter()
                                .filter_map(|fid| app.world.house(*fid).map(|fh| fh.name.clone()))
                                .collect();
                            ui.label(
                                RichText::new(format!("| Blood Feuds: {}", feuds.join(", ")))
                                    .color(theme::BAD_RED)
                                    .size(11.5),
                            );
                        }
                    });
                });

                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("X").strong().size(13.0)).min_size(Vec2::new(26.0, 24.0)))
                        .clicked()
                    {
                        close = true;
                    }
                    if ui.small_button("Reset").clicked() {
                        app.dynasty_view.pan = Vec2::ZERO;
                        app.dynasty_view.zoom = 1.0;
                    }
                    if ui.small_button("+").clicked() {
                        app.dynasty_view.zoom = (app.dynasty_view.zoom * 1.15).clamp(0.45, 2.0);
                    }
                    if ui.small_button("-").clicked() {
                        app.dynasty_view.zoom = (app.dynasty_view.zoom / 1.15).clamp(0.45, 2.0);
                    }
                });
            });

            ui.separator();

            // --- Interactive Pannable / Zoomable Canvas ---
            let canvas_rect = ui.available_rect_before_wrap();
            let resp = ui.allocate_rect(canvas_rect, Sense::click_and_drag());

            // Drag to pan
            if resp.dragged() {
                app.dynasty_view.pan += resp.drag_delta();
            }
            // Scroll wheel to zoom
            if resp.hovered() {
                let scroll = ctx.input(|i| i.raw_scroll_delta.y);
                if scroll.abs() > 0.1 {
                    let factor = (1.0 + scroll * 0.0014).clamp(0.80, 1.25);
                    app.dynasty_view.zoom = (app.dynasty_view.zoom * factor).clamp(0.45, 2.0);
                }
            }

            let painter = ui.painter().with_clip_rect(canvas_rect);
            painter.rect_filled(canvas_rect, CornerRadius::same(4), theme::BG_DARK);
            painter.rect_stroke(canvas_rect, CornerRadius::same(4), Stroke::new(1.0_f32, theme::BORDER), StrokeKind::Inside);

            let (nodes, node_map) = compute_dynasty_layout(&app.world, &members, house.founder_id);

            let zoom = app.dynasty_view.zoom;
            // Origin places top ancestor generation strictly 40px below header separator!
            let origin = Pos2::new(
                canvas_rect.center().x + app.dynasty_view.pan.x,
                canvas_rect.min.y + HEADER_TO_TREE_GAP_PX + app.dynasty_view.pan.y,
            );

            let to_screen = |tree_pt: Pos2| -> Pos2 {
                Pos2::new(origin.x + tree_pt.x * zoom, origin.y + tree_pt.y * zoom)
            };

            // 1. Draw Horizontal Marriage Connectors
            let mut drawn_spouses: BTreeSet<(PersonId, PersonId)> = BTreeSet::new();
            for node in &nodes {
                if let Some(p) = app.world.person(node.person_id) {
                    if let Some(sp) = p.spouse {
                        if let Some(sp_node) = node_map.get(&sp) {
                            let pair = if node.person_id < sp {
                                (node.person_id, sp)
                            } else {
                                (sp, node.person_id)
                            };
                            if drawn_spouses.insert(pair) {
                                let a = to_screen(Pos2::new(node.pos.x + NODE_W * 0.5, node.pos.y + NODE_H * 0.5));
                                let b = to_screen(Pos2::new(sp_node.pos.x + NODE_W * 0.5, sp_node.pos.y + NODE_H * 0.5));
                                painter.line_segment([a, b], Stroke::new((1.6 * zoom).max(1.0), theme::GOLD));
                            }
                        }
                    }
                }
            }

            // 2. Draw Orthogonal Parent-Child Connectors (vertical -> horizontal -> vertical)
            for node in &nodes {
                let Some(p) = app.world.person(node.person_id) else {
                    continue;
                };
                let parent_node = p
                    .father
                    .and_then(|f| node_map.get(&f))
                    .or_else(|| p.mother.and_then(|m| node_map.get(&m)));
                if let Some(par) = parent_node {
                    let p_bot = to_screen(Pos2::new(par.pos.x + NODE_W * 0.5, par.pos.y + NODE_H));
                    let c_top = to_screen(Pos2::new(node.pos.x + NODE_W * 0.5, node.pos.y));
                    let mid_y = (p_bot.y + c_top.y) * 0.5;
                    let stroke = Stroke::new((1.4 * zoom).max(1.0), Color32::from_rgb(104, 118, 148));
                    painter.line_segment([p_bot, Pos2::new(p_bot.x, mid_y)], stroke);
                    painter.line_segment([Pos2::new(p_bot.x, mid_y), Pos2::new(c_top.x, mid_y)], stroke);
                    painter.line_segment([Pos2::new(c_top.x, mid_y), c_top], stroke);
                }
            }

            // 3. Draw Person Cards with 32x32 Procedural Portraits, Crowns, Dates & Status Markers
            let click_pos = if resp.clicked() {
                resp.interact_pointer_pos()
            } else {
                None
            };

            for node in &nodes {
                let top_left = to_screen(node.pos);
                let card_size = Vec2::new(NODE_W * zoom, NODE_H * zoom);
                let rect = Rect::from_min_size(top_left, card_size);
                if !canvas_rect.intersects(rect) {
                    continue;
                }

                let Some(p) = app.world.person(node.person_id).cloned() else {
                    continue;
                };
                let tex_id = app.get_portrait_texture(ctx, p.id);
                let is_ruler = titles::is_sitting_ruler(&app.world, p.id);
                let is_inhabited = app.world.inhabited_person == Some(p.id);
                let is_selected = app.selection == Selection::Person(p.id);
                let has_mythic = p.artifacts.iter().any(|aid| {
                    app.world.artifacts.get(aid.index()).is_some_and(|a| a.is_mythic)
                });

                let bg = if !p.alive {
                    Color32::from_rgb(24, 27, 36)
                } else if is_inhabited {
                    Color32::from_rgb(46, 42, 30)
                } else {
                    theme::BG_PANEL
                };
                let border_col = if is_inhabited || is_selected {
                    theme::GOLD_BRIGHT
                } else if p.child_of_prophecy {
                    theme::MYTHIC_CYAN
                } else if is_ruler {
                    theme::GOLD
                } else if p.alive {
                    theme::BORDER
                } else {
                    Color32::from_rgb(44, 48, 60)
                };

                painter.rect(
                    rect,
                    CornerRadius::same((4.0 * zoom).clamp(2.0, 6.0) as u8),
                    bg,
                    Stroke::new(if is_inhabited || is_ruler { 1.8_f32 } else { 1.0_f32 }, border_col),
                    StrokeKind::Inside,
                );

                // 32x32 NEAREST portrait thumbnail on left
                let pad = 6.0 * zoom;
                let p_sz = (46.0 * zoom).max(16.0);
                let p_rect = Rect::from_min_size(
                    Pos2::new(rect.min.x + pad, rect.center().y - p_sz * 0.5),
                    Vec2::splat(p_sz),
                );
                painter.image(
                    tex_id,
                    p_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    if p.alive { Color32::WHITE } else { Color32::from_rgb(160, 160, 170) },
                );
                painter.rect_stroke(p_rect, CornerRadius::same(2), Stroke::new(1.0_f32, border_col), StrokeKind::Inside);

                // Name, badges & life dates on right
                let text_x = p_rect.max.x + 6.0 * zoom;
                let mut badge = String::new();
                if is_ruler {
                    badge.push_str("[R] ");
                }
                if p.child_of_prophecy {
                    badge.push_str("* ");
                }
                if has_mythic {
                    badge.push_str("[M] ");
                }
                let name_line = format!("{}{}", badge, p.first_name);
                painter.text(
                    Pos2::new(text_x, rect.min.y + 8.0 * zoom),
                    Align2::LEFT_TOP,
                    name_line,
                    FontId::proportional((12.0 * zoom).clamp(8.5, 16.0)),
                    if p.alive { theme::TEXT_PRIMARY } else { theme::TEXT_MUTED },
                );

                let dates = match &p.activity {
                    ActivityMode::Dead { year, .. } => format!("+ Y{}-Y{} ({})", p.birth_year, year, p.age),
                    _ => format!("Y{}-present ({})", p.birth_year, p.age),
                };
                painter.text(
                    Pos2::new(text_x, rect.min.y + 26.0 * zoom),
                    Align2::LEFT_TOP,
                    dates,
                    FontId::proportional((10.0 * zoom).clamp(7.5, 13.0)),
                    theme::TEXT_MUTED,
                );

                let role_lbl = titles::primary_title(&app.world, p.id)
                    .map(|tid| titles::displayed_ruler_title(&app.world, tid).to_string())
                    .unwrap_or_else(|| if p.alive { "Living".to_string() } else { "Deceased".to_string() });
                painter.text(
                    Pos2::new(text_x, rect.min.y + 44.0 * zoom),
                    Align2::LEFT_TOP,
                    role_lbl,
                    FontId::proportional((10.0 * zoom).clamp(7.5, 13.0)),
                    if is_ruler { theme::GOLD_BRIGHT } else if p.alive { theme::GOOD_GREEN } else { theme::TEXT_MUTED },
                );

                if let Some(cp) = click_pos {
                    if rect.contains(cp) {
                        clicked_person = Some(p.id);
                    }
                }
            }

            // Subtle canvas hint at bottom-left
            painter.text(
                Pos2::new(canvas_rect.min.x + 10.0, canvas_rect.max.y - 10.0),
                Align2::LEFT_BOTTOM,
                "Drag to pan | Scroll to zoom | Click any family member to inspect | [R] Ruler | * Prophecy | [M] Mythic Artifact",
                FontId::proportional(11.0),
                theme::TEXT_MUTED,
            );
        });

    if let Some(pid) = clicked_person {
        app.select_person(pid, false);
        app.active_modal = ActiveModal::None;
    } else if let Some(hid) = jump_house {
        app.open_dynasty_tree(hid);
    } else if close {
        app.active_modal = ActiveModal::None;
    }
}

fn compute_dynasty_layout(
    world: &genesis_sim::SimWorld,
    members: &[PersonId],
    founder_id: PersonId,
) -> (Vec<LayoutNode>, BTreeMap<PersonId, LayoutNode>) {
    let member_set: BTreeSet<PersonId> = members.iter().copied().collect();
    let mut gen_map: BTreeMap<PersonId, usize> = BTreeMap::new();

    // Compute generation depth cleanly from oldest ancestor upward (cycle-safe!)
    for &pid in members {
        let mut depth = 0usize;
        let mut cur = pid;
        let mut visited = BTreeSet::new();
        while visited.insert(cur) && depth < 16 {
            let Some(p) = world.person(cur) else { break };
            let next_parent = p
                .father
                .filter(|f| member_set.contains(f))
                .or_else(|| p.mother.filter(|m| member_set.contains(m)));
            match next_parent {
                Some(par) => {
                    depth += 1;
                    cur = par;
                }
                None => break,
            }
        }
        gen_map.insert(pid, depth);
    }

    // Group by generation, sorting siblings beside their parents & founder first
    let mut by_gen: BTreeMap<usize, Vec<PersonId>> = BTreeMap::new();
    for (&pid, &g) in &gen_map {
        by_gen.entry(g).or_default().push(pid);
    }
    for row in by_gen.values_mut() {
        row.sort_by_key(|&pid| {
            let is_founder = if pid == founder_id { 0u8 } else { 1u8 };
            let birth = world.person(pid).map(|p| p.birth_year).unwrap_or(9999);
            let parent_key = world
                .person(pid)
                .and_then(|p| p.father.or(p.mother))
                .map(|x| x.0)
                .unwrap_or(0);
            (is_founder, parent_key, birth, pid.0)
        });
    }

    let mut nodes = Vec::with_capacity(members.len());
    let mut map = BTreeMap::new();
    for (gen_idx, row) in by_gen {
        let count = row.len();
        let row_w = (count as f32) * NODE_W + (count.saturating_sub(1) as f32) * HORIZ_SPACING;
        let start_x = -row_w * 0.5;
        let y = (gen_idx as f32) * (NODE_H + VERT_SPACING);
        for (i, pid) in row.into_iter().enumerate() {
            let x = start_x + (i as f32) * (NODE_W + HORIZ_SPACING);
            let ln = LayoutNode {
                person_id: pid,
                pos: Pos2::new(x, y),
            };
            map.insert(pid, ln.clone());
            nodes.push(ln);
        }
    }
    (nodes, map)
}
