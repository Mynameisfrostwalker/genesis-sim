//! God Mode: All 12 Divine Powers (Bless, Heal, Afflict, Genius, Rain, Drought, Plague, Deer,
//! Wisdom, Migrate, Discord, Concord), Interactive Mortal Prayers, Divine Favour, and Aspect.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{PersonId, PrayerId, RelicId, TownId};
use crate::types::{
    ActivityMode, BloodlineKind, ChronicleCategory, CommandResult, DeerHerd, DeerVisState,
    DivineAspect, FieldMissionKind, GodPower, OpinionModifier, PrayerKind, PrayerRequest, Relic,
    Season, TechId, Trait, VisualScene, VisualSceneKind, WarOutcome, WeatherKind, MIN_TOWN_SPACING,
};
use crate::world::SimWorld;

/// Daily mortal prayer generation, expiry, and **earned** seasonal Divine Favour
/// (from completed Great Cathedrals, high-fervor Temples, enshrined Relics, and active Pilgrims).
pub fn step_day_prayers(world: &mut SimWorld) {
    // Earned Divine Favour once per season (replaces the unconditional daily passive faucet!).
    if world.clock.day_in_season == 1 {
        let cathedral_gain = (world
            .towns
            .iter()
            .filter(|t| {
                t.alive
                    && t.completed_great_works
                        .contains(&crate::types::GreatWorkKind::GreatCathedral)
            })
            .count() as u32)
            .saturating_mul(3)
            .min(9);
        let devout_temple_gain = (world
            .buildings
            .iter()
            .filter(|b| {
                b.kind == crate::types::BuildingKind::Temple
                    && world.town(b.town_id).is_some_and(|t| {
                        t.alive
                            && t.faith_id
                                .and_then(|fid| world.faith(fid))
                                .is_some_and(|f| f.fervor >= 60)
                    })
            })
            .count() as u32)
            .min(4);
        let enshrined_relic_gain = (world
            .relics
            .iter()
            .filter(|r| world.town(r.housed_in_town).is_some_and(|t| t.alive))
            .count() as u32)
            .min(4);
        let active_pilgrim_gain = (world
            .field_traveler_cache
            .iter()
            .filter(|&&idx| {
                world.people.get(idx).is_some_and(|p| {
                    p.alive
                        && matches!(
                            &p.activity,
                            ActivityMode::InFieldMission { mission }
                            if matches!(mission.kind, FieldMissionKind::Pilgrimage(_))
                        )
                })
            })
            .count() as u32)
            .saturating_mul(2)
            .min(4);

        let earned = cathedral_gain + devout_temple_gain + enshrined_relic_gain + active_pilgrim_gain;
        if earned > 0 {
            world.divine_favour = world.divine_favour.saturating_add(earned).min(500);
        }
    }

    // Expire unanswered prayers older than 3 years.
    let year = world.clock.year;
    for pr in &mut world.prayers {
        if pr.answered.is_none() && year > pr.year.saturating_add(3) {
            pr.answered = Some(false);
        }
    }

    // Generate grounded mortal prayers when active open prayers < 4 (every ~12 days).
    let open_count = world.prayers.iter().filter(|p| p.answered.is_none()).count();
    if open_count >= 4 || !world.rng.chance_pct(8) {
        return;
    }

    let living_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && !t.residents.is_empty())
        .map(|t| t.id)
        .collect();
    if living_towns.is_empty() {
        return;
    }

    let town_id = living_towns[world.rng.gen_range_usize(living_towns.len())];
    let Some((tname, plagued, low_food, high_unrest, barony, residents)) =
        world.town(town_id).map(|t| {
            (
                t.name.clone(),
                t.plague_id.is_some(),
                t.granary_food < 35,
                t.unrest >= 45,
                t.barony_title,
                t.residents.clone(),
            )
        })
    else {
        return;
    };

    let top = crate::titles::top_liege(world, barony);
    let at_war = crate::war::is_realm_at_war(world, top);
    let petitioner = world
        .title(barony)
        .and_then(|ti| ti.holder)
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
        .or_else(|| {
            residents
                .iter()
                .copied()
                .find(|&pid| world.person(pid).is_some_and(|p| p.alive && p.age >= 16))
        });
    let Some(pet_id) = petitioner else {
        return;
    };

    let (kind, text, cost) = if plagued {
        (
            PrayerKind::HealPlague,
            format!("Mercy upon {}! Spare our hearths from this pestilence.", tname),
            30,
        )
    } else if low_food {
        (
            PrayerKind::RainForCrops,
            format!("Send gentle rain to {} before our granaries run dry.", tname),
            25,
        )
    } else if at_war {
        (
            PrayerKind::VictoryInWar,
            format!("Grant strength to the banners of {} in this bitter war.", tname),
            35,
        )
    } else if high_unrest {
        (
            PrayerKind::SmiteTyrant,
            format!("Hear the oppressed of {} and humble our harsh lords.", tname),
            30,
        )
    } else if world.rng.chance_pct(50) {
        (
            PrayerKind::InsightWisdom,
            format!("Illuminate the scholars of {} with timeless craft and lore.", tname),
            25,
        )
    } else {
        (
            PrayerKind::BlessHeir,
            format!("Bless the children and future line of {}.", tname),
            25,
        )
    };

    let id = PrayerId(world.prayers.len() as u32);
    world.prayers.push(PrayerRequest {
        id,
        petitioner: pet_id,
        town_id,
        kind,
        text,
        year,
        favour_cost: cost,
        answered: None,
    });
}

/// Executes one of the 12 God Mode divine powers at `tile` (or targeted person/town).
pub fn cast_god_power(
    world: &mut SimWorld,
    power: GodPower,
    tile: (u16, u16),
    target_person: Option<PersonId>,
    target_town: Option<TownId>,
) -> CommandResult {
    let resolved_town = target_town.or_else(|| find_nearest_town(world, tile));
    let resolved_person = target_person.or_else(|| find_nearest_living_person(world, tile));
    let is_benevolent = matches!(
        power,
        GodPower::Bless
            | GodPower::Heal
            | GodPower::Genius
            | GodPower::Rain
            | GodPower::Deer
            | GodPower::Wisdom
            | GodPower::Migrate
            | GodPower::Concord
    );
    apply_mortal_religious_interpretation(world, resolved_town, power, is_benevolent);

    match power {
        GodPower::Bless => {
            world.divine_aspect = DivineAspect::Merciful;
            world.push_visual_scene(VisualScene {
                kind: VisualSceneKind::MiracleRing,
                tile,
                secondary_tile: None,
                realm_color: 0,
                participants: resolved_person.into_iter().collect(),
                ttl_subticks: 18,
                label: "Divine Blessing".to_string(),
            });
            if let Some(pid) = resolved_person {
                let bless_until = world.clock.year + 15;
                if let Some(p) = world.person_mut(pid) {
                    p.blessed_until_year = Some(bless_until);
                    p.health = 100;
                    p.stress = p.stress.saturating_sub(35);
                    p.prestige += 25;
                }
                if world.rules.mysticism.allows_mythic() && world.rng.chance_pct(25) {
                    crate::mystic::found_bloodline(
                        world,
                        pid,
                        BloodlineKind::MiracleBorn,
                        "a Divine Blessing",
                    );
                }
                let name = world.full_name(pid);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::God,
                    false,
                    format!("A divine blessing shone upon {}", name),
                    "Radiant grace mended their health, calmed stress, and raised their standing."
                        .to_string(),
                    world.person(pid).map(|p| p.home_town),
                    Some(tile),
                    vec![pid],
                    None,
                );
                CommandResult::ok(format!("Blessed {}.", name))
            } else if let Some(tid) = resolved_town {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_sub(25);
                    t.granary_food = t.granary_food.saturating_add(20);
                }
                CommandResult::ok("Blessed the settlement.")
            } else {
                CommandResult::err("No living soul or town nearby to bless.")
            }
        }
        GodPower::Heal => {
            world.divine_aspect = DivineAspect::Merciful;
            world.push_visual_scene(VisualScene {
                kind: VisualSceneKind::MiracleRing,
                tile,
                secondary_tile: None,
                realm_color: 0,
                participants: Vec::new(),
                ttl_subticks: 18,
                label: "Miraculous Healing".to_string(),
            });
            if let Some(tid) = resolved_town {
                let plague_opt = world.town(tid).and_then(|t| t.plague_id);
                if let Some(pid_plague) = plague_opt {
                    if let Some(t) = world.town_mut(tid) {
                        t.plague_id = None;
                        t.plague_severity = 0;
                        t.gates_quarantined = false;
                    }
                    if let Some(w) = world.plagues.get_mut(pid_plague.index()) {
                        w.active_towns.remove(&tid);
                        if w.active_towns.is_empty() {
                            w.active = false;
                        }
                    }
                }
                let res = world
                    .town(tid)
                    .map(|t| t.residents.clone())
                    .unwrap_or_default();
                for pid in res {
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.health = 100;
                            if let Some(pl) = plague_opt {
                                p.plague_immune.insert(pl);
                            }
                        }
                    }
                }
                let tname = world
                    .town(tid)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "the town".to_string());
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::God,
                    plague_opt.is_some(),
                    format!("Miraculous healing swept through {}", tname),
                    "Sickbeds emptied and fever vanished beneath a gentle golden light.".to_string(),
                    Some(tid),
                    Some(tile),
                    Vec::new(),
                    None,
                );
                CommandResult::ok(format!("Healed {}.", tname))
            } else if let Some(pid) = resolved_person {
                if let Some(p) = world.person_mut(pid) {
                    p.health = 100;
                }
                CommandResult::ok(format!("Healed {}.", world.full_name(pid)))
            } else {
                CommandResult::err("No living target found to heal.")
            }
        }
        GodPower::Afflict => {
            world.divine_aspect = DivineAspect::Wrathful;
            if let Some(pid) = resolved_person {
                if let Some(p) = world.person_mut(pid) {
                    p.health = p.health.saturating_sub(40).max(5);
                    p.stress = p.stress.saturating_add(30).min(100);
                }
                let name = world.full_name(pid);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::God,
                    false,
                    format!("A dark affliction struck {}", name),
                    "Wrathful omens sapped their vigour and troubled their mind.".to_string(),
                    world.person(pid).map(|p| p.home_town),
                    Some(tile),
                    vec![pid],
                    None,
                );
                if let Some(tid) = resolved_town {
                    maybe_spark_doomsaying_heresy(world, tid, "wrathful affliction");
                }
                CommandResult::ok(format!("Afflicted {}.", name))
            } else if let Some(tid) = resolved_town {
                if let Some(t) = world.town_mut(tid) {
                    t.unrest = t.unrest.saturating_add(20).min(100);
                }
                maybe_spark_doomsaying_heresy(world, tid, "wrathful affliction");
                CommandResult::ok("Afflicted the town with unrest.")
            } else {
                CommandResult::err("No living target nearby.")
            }
        }
        GodPower::Genius => {
            world.divine_aspect = DivineAspect::Arcane;
            let Some(pid) = resolved_person else {
                return CommandResult::err("No living person nearby to inspire with Genius.");
            };
            if let Some(p) = world.person_mut(pid) {
                p.skills.scholarship = p.skills.scholarship.saturating_add(22).min(100);
                p.skills.diplomacy = p.skills.diplomacy.saturating_add(18).min(100);
                p.skills.crafting = p.skills.crafting.saturating_add(18).min(100);
                p.skills.leadership = p.skills.leadership.saturating_add(15).min(100);
                if p.traits.len() < 3 && !p.traits.contains(&Trait::Diligent) {
                    p.traits.push(Trait::Diligent);
                }
                p.prestige += 20;
            }
            let name = world.full_name(pid);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::God,
                false,
                format!("{} was touched by radiant Genius", name),
                "Sudden mastery of lore, statecraft, and craft amazed all witnesses.".to_string(),
                world.person(pid).map(|p| p.home_town),
                Some(tile),
                vec![pid],
                None,
            );
            CommandResult::ok(format!("Bestowed Genius upon {}.", name))
        }
        GodPower::Rain => {
            world.divine_aspect = DivineAspect::Merciful;
            world.push_visual_scene(VisualScene {
                kind: VisualSceneKind::MiracleRing,
                tile,
                secondary_tile: None,
                realm_color: 0,
                participants: Vec::new(),
                ttl_subticks: 18,
                label: "Blessed Rain".to_string(),
            });
            // STRICT Season-Locked Weather Invariant (`WeatherKind::is_valid_for_season`)!
            let season_weather = match world.clock.season {
                Season::Spring => WeatherKind::SpringRain,
                Season::Summer => WeatherKind::SummerStorm,
                Season::Autumn => WeatherKind::AutumnGale,
                Season::Winter => WeatherKind::WinterSnow,
            };
            world.climate.global_weather = season_weather;
            for dy in -6i32..=6 {
                for dx in -6i32..=6 {
                    let nx = tile.0 as i32 + dx;
                    let ny = tile.1 as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let t = world.tile_mut(nx as u16, ny as u16);
                        t.fertility = t.fertility.saturating_add(15).min(100);
                    }
                }
            }
            if let Some(tid) = resolved_town {
                if let Some(t) = world.town_mut(tid) {
                    t.weather = season_weather;
                    t.granary_food = t.granary_food.saturating_add(30);
                }
            }
            CommandResult::ok(format!(
                "Called {} over the region, restoring fertility and granaries.",
                season_weather.label()
            ))
        }
        GodPower::Drought => {
            world.divine_aspect = DivineAspect::Wrathful;
            // STRICT Season-Locked Weather Invariant!
            let season_weather = match world.clock.season {
                Season::Summer | Season::Autumn => WeatherKind::DroughtHeat,
                Season::Spring | Season::Winter => WeatherKind::Clear,
            };
            world.climate.global_weather = season_weather;
            for dy in -6i32..=6 {
                for dx in -6i32..=6 {
                    let nx = tile.0 as i32 + dx;
                    let ny = tile.1 as i32 + dy;
                    if world.in_bounds(nx, ny) {
                        let t = world.tile_mut(nx as u16, ny as u16);
                        t.fertility = t.fertility.saturating_sub(25);
                    }
                }
            }
            if let Some(tid) = resolved_town {
                if let Some(t) = world.town_mut(tid) {
                    t.weather = season_weather;
                    t.granary_food = (t.granary_food * 65) / 100;
                }
                maybe_spark_doomsaying_heresy(world, tid, "scorching drought");
            }
            CommandResult::ok("Parched the region with scorching drought.")
        }
        GodPower::Plague => {
            world.divine_aspect = DivineAspect::Wrathful;
            let Some(tid) = resolved_town else {
                return CommandResult::err("No living town nearby to strike with Plague.");
            };
            crate::plague::spawn_plague_at_town(
                world,
                tid,
                Some("The Divine Blight".to_string()),
                42,
                "A sudden unnatural pestilence descended upon the settlement.",
            );
            maybe_spark_doomsaying_heresy(world, tid, "sudden pestilence");
            CommandResult::ok("Unleashed a carrier-driven plague wave.")
        }
        GodPower::Deer => {
            world.divine_aspect = DivineAspect::Merciful;
            let land_tile = if world.in_bounds(tile.0 as i32, tile.1 as i32)
                && crate::topology::is_passable_on_foot(world, tile.0, tile.1)
            {
                tile
            } else if let Some(tid) = resolved_town {
                crate::travel::find_outside_town_walkable_tile(world, tid, 2)
            } else {
                return CommandResult::err("Cannot summon deer on impassable water or peaks.");
            };
            world.deer_herds.push(DeerHerd {
                tile: land_tile,
                prev_tile: land_tile,
                count: 6,
                vis: DeerVisState::default(),
            });
            if let Some(tid) = resolved_town {
                if let Some(t) = world.town_mut(tid) {
                    t.granary_food = t.granary_food.saturating_add(15);
                }
            }
            CommandResult::ok("Summoned a roaming herd of deer.")
        }
        GodPower::Wisdom => {
            world.divine_aspect = DivineAspect::Arcane;
            let Some(tid) = resolved_town else {
                return CommandResult::err("No town nearby to receive Divine Wisdom.");
            };
            let unlocked: Option<TechId> = if let Some(t) = world.town_mut(tid) {
                let focus = t.active_research_focus.unwrap_or_else(|| {
                    TechId::ALL
                        .iter()
                        .copied()
                        .find(|tech| !t.known_techs.contains(tech))
                        .unwrap_or(TechId::Agriculture)
                });
                let entry = t.tech_progress.entry(focus).or_insert(0);
                *entry = (*entry).saturating_add(450).min(1000);
                if *entry >= 1000 {
                    t.known_techs.insert(focus);
                    Some(focus)
                } else {
                    None
                }
            } else {
                None
            };
            let msg = match unlocked {
                Some(tech) => format!("Divine Wisdom unlocked {}!", tech.label()),
                None => "Divine Wisdom accelerated local scholarship (+450 progress).".to_string(),
            };
            CommandResult::ok(msg)
        }
        GodPower::Migrate => {
            world.divine_aspect = DivineAspect::Arcane;
            let Some(origin) = resolved_town else {
                return CommandResult::err("No town nearby to inspire migration.");
            };
            let dest = if world.in_bounds(tile.0 as i32, tile.1 as i32)
                && crate::topology::is_passable_on_foot(world, tile.0, tile.1)
                && world.towns.iter().all(|t| {
                    !t.alive || crate::travel::chebyshev_dist(t.center, tile) >= MIN_TOWN_SPACING
                }) {
                tile
            } else {
                crate::travel::find_outside_town_walkable_tile(world, origin, 24)
            };
            let settler = world.town(origin).and_then(|t| {
                t.residents.iter().copied().find(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && world.person(pid).is_some_and(|p| {
                            p.alive && p.age >= 16 && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
            });
            if let Some(pid) = settler {
                crate::travel::start_field_mission(
                    world,
                    pid,
                    FieldMissionKind::SettlerExpedition,
                    origin,
                    dest,
                    None,
                );
                CommandResult::ok("Inspired a pioneer expedition toward open frontier.")
            } else {
                CommandResult::err("No available pioneer in town.")
            }
        }
        GodPower::Discord => {
            world.divine_aspect = DivineAspect::Wrathful;
            let Some(tid) = resolved_town else {
                return CommandResult::err("No town nearby to sow Discord.");
            };
            let barony = world.town(tid).map(|t| t.barony_title);
            if let Some(t) = world.town_mut(tid) {
                t.unrest = t.unrest.saturating_add(25).min(100);
            }
            if let Some(bt) = barony {
                let top = crate::titles::top_liege(world, bt);
                if let Some(r_a) = world.title(top).and_then(|t| t.holder) {
                    let neighbor = world.town(tid).and_then(|t| {
                        t.known_towns.iter().find_map(|&other| {
                            let ot = world.town(other)?;
                            let otop = crate::titles::top_liege(world, ot.barony_title);
                            if otop != top {
                                world.title(otop).and_then(|ti| ti.holder)
                            } else {
                                None
                            }
                        })
                    });
                    if let Some(r_b) = neighbor {
                        let exp_yr = world.clock.year + 10;
                        if let Some(pa) = world.person_mut(r_a) {
                            pa.opinion_modifiers
                                .entry(r_b)
                                .or_default()
                                .push(OpinionModifier {
                                    label: "Divine Discord".to_string(),
                                    value: -35,
                                    expires_year: Some(exp_yr),
                                });
                        }
                    }
                }
            }
            CommandResult::ok("Sowed bitter discord and unrest.")
        }
        GodPower::Concord => {
            world.divine_aspect = DivineAspect::Merciful;
            let Some(tid) = resolved_town else {
                return CommandResult::err("No town nearby to bless with Concord.");
            };
            let barony = world.town(tid).map(|t| t.barony_title);
            if let Some(t) = world.town_mut(tid) {
                t.unrest = t.unrest.saturating_sub(35);
                t.in_riot = false;
            }
            // If this realm is in an active war, Divine Concord brokers an immediate White Peace!
            if let Some(bt) = barony {
                let top = crate::titles::top_liege(world, bt);
                let war_id = world
                    .active_wars
                    .iter()
                    .find(|w| w.involves(top))
                    .map(|w| w.id);
                if let Some(wid) = war_id {
                    crate::war::end_war(world, wid, WarOutcome::WhitePeace);
                    return CommandResult::ok(
                        "Divine Concord calmed hearts and sealed a White Peace!",
                    );
                }
            }
            CommandResult::ok("Calmed unrest and restored harmony.")
        }
    }
}

/// Accepts or ignores an active mortal prayer request, spending Divine Favour, shifting Aspect,
/// executing the real miracle (including lifting curses or inspiring non-remains Miracle Relics!).
pub fn answer_prayer(world: &mut SimWorld, prayer_id: PrayerId, accept: bool) -> CommandResult {
    let Some((petitioner, town_id, kind, cost, already_answered)) =
        world.prayers.get(prayer_id.index()).map(|p| {
            (
                p.petitioner,
                p.town_id,
                p.kind,
                p.favour_cost as u32,
                p.answered.is_some(),
            )
        })
    else {
        return CommandResult::err("Unknown prayer request.");
    };
    if already_answered {
        return CommandResult::err("That prayer has already been answered.");
    }

    if !accept {
        if let Some(pr) = world.prayers.get_mut(prayer_id.index()) {
            pr.answered = Some(false);
        }
        world.divine_favour = world.divine_favour.saturating_add(5).min(500);
        return CommandResult::ok("Left the mortal prayer unanswered.");
    }

    if world.divine_favour < cost {
        return CommandResult::err(format!(
            "Insufficient Divine Favour (need {}, have {}).",
            cost, world.divine_favour
        ));
    }

    world.divine_favour = world.divine_favour.saturating_sub(cost);
    if let Some(pr) = world.prayers.get_mut(prayer_id.index()) {
        pr.answered = Some(true);
    }

    let center = world.town(town_id).map(|t| t.center).unwrap_or((4, 4));
    let outcome_msg = match kind {
        PrayerKind::RainForCrops => {
            cast_god_power(world, GodPower::Rain, center, None, Some(town_id)).message
        }
        PrayerKind::HealPlague => {
            cast_god_power(world, GodPower::Heal, center, None, Some(town_id)).message
        }
        PrayerKind::BlessHeir => {
            let res = cast_god_power(world, GodPower::Bless, center, Some(petitioner), Some(town_id));
            // Answered Prayer also lifts any active Bloodline Curse on petitioner!
            crate::mystic::lift_bloodline_curse(world, petitioner, "an Answered Prayer");
            res.message
        }
        PrayerKind::VictoryInWar => {
            world.divine_aspect = DivineAspect::Wrathful;
            let realm = world
                .town(town_id)
                .map(|t| crate::titles::top_liege(world, t.barony_title));
            if let Some(r) = realm {
                for a in &mut world.armies {
                    if a.active && a.realm_id == r {
                        a.morale = 100;
                        a.rations_days = a.rations_days.saturating_add(8);
                    }
                }
            }
            "Rallied the realm's armies with sacred resolve.".to_string()
        }
        PrayerKind::InsightWisdom => {
            cast_god_power(world, GodPower::Wisdom, center, Some(petitioner), Some(town_id)).message
        }
        PrayerKind::SmiteTyrant => {
            world.divine_aspect = DivineAspect::Wrathful;
            if let Some(t) = world.town_mut(town_id) {
                t.unrest = t.unrest.saturating_sub(20);
            }
            "Humbled harsh rule and eased the people's burden.".to_string()
        }
    };

    // Boost local faith fervor & (outside strictly grounded Historical mode) occasionally enshrine a Miracle Relic!
    if let Some(fid) = world.town(town_id).and_then(|t| t.faith_id) {
        if let Some(f) = world.faiths.get_mut(fid.index()) {
            f.fervor = f.fervor.saturating_add(8).min(100);
        }
        if world.rules.mysticism.allows_mythic() && world.rng.chance_pct(20) {
            let rid = RelicId(world.relics.len() as u32);
            let tname = world
                .town(town_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| "the shrine".to_string());
            world.relics.push(Relic {
                id: rid,
                name: format!("Miracle Chalice of {}", tname),
                faith_id: fid,
                subject_person: None, // Non-remains miracle relic (`living_ashes_relics == 0`)!
                is_remains: false,
                housed_in_town: town_id,
                created_year: world.clock.year,
            });
            if let Some(t) = world.town_mut(town_id) {
                t.relics.push(rid);
            }
            // Consecrating a new Miracle Relic earns a small devotion surge.
            world.divine_favour = world.divine_favour.saturating_add(5).min(500);
        }
    }

    CommandResult::ok(format!("Answered prayer: {}", outcome_msg))
}

/// Applies mortal religious interpretation when a God Power touches a settlement:
/// - In `Historical` mode, stays strictly grounded (modest natural providence/calamity reaction,
///   never claiming supernatural miracles or spawning mythic relics).
/// - In `LowFantasy` / `HighMythic`, benevolent signs stir devout fervor & pilgrim reverence,
///   while wrathful signs provoke penitential preaching or apocalyptic dread.
fn apply_mortal_religious_interpretation(
    world: &mut SimWorld,
    town_id: Option<TownId>,
    power: GodPower,
    benevolent: bool,
) {
    let Some(tid) = town_id else {
        return;
    };
    let Some((tname, center, faith_opt)) = world
        .town(tid)
        .filter(|t| t.alive)
        .map(|t| (t.name.clone(), t.center, t.faith_id))
    else {
        return;
    };
    if !world.rules.mysticism.allows_mythic() {
        // Strictly grounded Historical mode: mortal clergy interpret fortune/calamity naturally.
        if let Some(fid) = faith_opt {
            if let Some(f) = world.faiths.get_mut(fid.index()) {
                if benevolent {
                    f.fervor = f.fervor.saturating_add(2).min(100);
                } else {
                    f.fervor = f.fervor.saturating_sub(2);
                }
            }
        }
        return;
    }

    if let Some(fid) = faith_opt {
        if let Some(f) = world.faiths.get_mut(fid.index()) {
            if benevolent {
                f.fervor = f.fervor.saturating_add(5).min(100);
            } else {
                f.fervor = f.fervor.saturating_add(2).min(100);
            }
        }
    }
    if benevolent {
        if let Some(t) = world.town_mut(tid) {
            t.unrest = t.unrest.saturating_sub(4);
        }
        world.divine_favour = world.divine_favour.saturating_add(2).min(500);
        if matches!(power, GodPower::Heal | GodPower::Rain | GodPower::Concord)
            && world.rng.chance_pct(35)
        {
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Faith,
                false,
                format!("Clergy in {} hailed a sign of heavenly grace", tname),
                "Devout townsfolk gathered in thanksgiving at the local shrine.".to_string(),
                Some(tid),
                Some(center),
                Vec::new(),
                None,
            );
        }
    }
}

fn maybe_spark_doomsaying_heresy(world: &mut SimWorld, town_id: TownId, calamity: &str) {
    let Some((tname, center, faith_opt)) = world
        .town(town_id)
        .filter(|t| t.alive)
        .map(|t| (t.name.clone(), t.center, t.faith_id))
    else {
        return;
    };
    if let Some(t) = world.town_mut(town_id) {
        t.unrest = t.unrest.saturating_add(12).min(100);
    }
    if let Some(fid) = faith_opt {
        if let Some(f) = world.faiths.get_mut(fid.index()) {
            f.fervor = f.fervor.saturating_sub(8);
        }
    }
    if world.rng.chance_pct(45) {
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Faith,
            false,
            format!("Doomsaying preachers stirred scapegoating riots in {}", tname),
            format!(
                "Panic after {} sparked apocalyptic whispers and fierce heresy accusations.",
                calamity
            ),
            Some(town_id),
            Some(center),
            Vec::new(),
            None,
        );
    }
}

fn find_nearest_town(world: &SimWorld, tile: (u16, u16)) -> Option<TownId> {
    world
        .towns
        .iter()
        .filter(|t| t.alive)
        .min_by_key(|t| crate::travel::chebyshev_dist(t.center, tile))
        .map(|t| t.id)
}

fn find_nearest_living_person(world: &SimWorld, tile: (u16, u16)) -> Option<PersonId> {
    world
        .people
        .iter()
        .filter(|p| p.alive)
        .min_by_key(|p| crate::travel::chebyshev_dist(p.tile, tile))
        .map(|p| p.id)
}
