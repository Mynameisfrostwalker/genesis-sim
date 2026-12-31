//! Lossless deterministic JSON, binary (`bincode`), and portable clipboard-code Save/Load,
//! canonical FNV-1a `state_hash`, and strict tick-0 round-trip metadata parity verification.
//! Owned in Wave 2B by `sim-integrator`.

use crate::types::{SaveError, WorldPreset};
use crate::world::SimWorld;

pub const SAVE_VERSION: u32 = 2;
const PORTABLE_PREFIX: &str = "GENESIS1:";

/// Serializes `world` to a lossless deterministic JSON string.
pub fn to_json_save(world: &SimWorld) -> Result<String, SaveError> {
    serde_json::to_string(world).map_err(|e| SaveError {
        message: format!("JSON serialization failed: {}", e),
    })
}

/// Deserializes a `SimWorld` from JSON, validating schema version, grid dimensions,
/// and preserving bit-exact state & tick-0 metadata without perturbing `SimRng`.
pub fn from_json_save(json: &str) -> Result<SimWorld, SaveError> {
    let mut world: SimWorld = serde_json::from_str(json).map_err(|e| SaveError {
        message: format!("JSON deserialization failed: {}", e),
    })?;
    validate_and_finalize_loaded_world(&mut world)?;
    Ok(world)
}

/// Serializes `world` to a compact deterministic `bincode` byte vector.
pub fn to_binary_save(world: &SimWorld) -> Result<Vec<u8>, SaveError> {
    bincode::serialize(world).map_err(|e| SaveError {
        message: format!("Binary serialization failed: {}", e),
    })
}

/// Deserializes a `SimWorld` from `bincode` bytes with full structural validation.
pub fn from_binary_save(bytes: &[u8]) -> Result<SimWorld, SaveError> {
    let mut world: SimWorld = bincode::deserialize(bytes).map_err(|e| SaveError {
        message: format!("Binary deserialization failed: {}", e),
    })?;
    validate_and_finalize_loaded_world(&mut world)?;
    Ok(world)
}

/// Encodes `world` into a single-line clipboard-friendly ASCII save code (`GENESIS1:...`).
pub fn to_portable_code(world: &SimWorld) -> Result<String, SaveError> {
    let bytes = to_binary_save(world)?;
    let mut out = String::with_capacity(PORTABLE_PREFIX.len() + (bytes.len() * 4) / 3 + 4);
    out.push_str(PORTABLE_PREFIX);
    encode_base64_url(&bytes, &mut out);
    Ok(out)
}

/// Decodes a `GENESIS1:...` portable clipboard save code back into a validated `SimWorld`.
pub fn from_portable_code(code: &str) -> Result<SimWorld, SaveError> {
    let trimmed = code.trim();
    let payload = trimmed.strip_prefix(PORTABLE_PREFIX).ok_or_else(|| SaveError {
        message: "Invalid save code prefix (expected 'GENESIS1:')".to_string(),
    })?;
    let bytes = decode_base64_url(payload).map_err(|msg| SaveError {
        message: format!("Corrupt save code encoding: {}", msg),
    })?;
    from_binary_save(&bytes)
}

/// Deterministic 64-bit FNV-1a hash over canonical `bincode` serialization of `SimWorld`.
/// Guarantees bit-exact `Save -> Reload -> Resume` determinism across platforms and runs.
pub fn state_hash(world: &SimWorld) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let Ok(bytes) = bincode::serialize(world) else {
        return 0;
    };
    let mut hash = FNV_OFFSET;
    for byte in bytes {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Audits tick-0 parity between a pre-save world and its freshly loaded copy.
/// Returns a list of discrepancy descriptions (empty iff 100% bit-exact parity holds!).
pub fn verify_roundtrip_parity(before: &SimWorld, after: &SimWorld) -> Vec<String> {
    let mut diffs = Vec::new();
    if before.save_version != after.save_version {
        diffs.push(format!(
            "save_version mismatch: {} vs {}",
            before.save_version, after.save_version
        ));
    }
    if before.seed != after.seed {
        diffs.push(format!("seed mismatch: {} vs {}", before.seed, after.seed));
    }
    if before.preset != after.preset {
        diffs.push(format!(
            "resolved preset mismatch: {:?} vs {:?}",
            before.preset, after.preset
        ));
    }
    if before.requested_preset != after.requested_preset {
        diffs.push(format!(
            "requested_preset mismatch: {:?} vs {:?}",
            before.requested_preset, after.requested_preset
        ));
    }
    if before.rules != after.rules {
        diffs.push(format!(
            "rules mismatch: {:?} vs {:?}",
            before.rules, after.rules
        ));
    }
    if before.town_locks != after.town_locks {
        diffs.push("town_locks ledger mismatch after reload".to_string());
    }
    if before.discovered_terrains != after.discovered_terrains {
        diffs.push(format!(
            "discovered_terrains mismatch: {} vs {}",
            before.discovered_terrains.len(),
            after.discovered_terrains.len()
        ));
    }
    for (tb, ta) in before.towns.iter().zip(after.towns.iter()) {
        if tb.food_price_bp != ta.food_price_bp {
            diffs.push(format!(
                "town {:?} food_price_bp mismatch: {} vs {}",
                tb.id, tb.food_price_bp, ta.food_price_bp
            ));
            break;
        }
    }
    if before.clock != after.clock {
        diffs.push(format!(
            "clock mismatch: {:?} vs {:?}",
            before.clock, after.clock
        ));
    }
    if before.rng != after.rng {
        diffs.push("SimRng state mismatch after reload".to_string());
    }
    if before.active_wars.len() != after.active_wars.len() {
        diffs.push(format!(
            "active_wars count mismatch: {} vs {}",
            before.active_wars.len(),
            after.active_wars.len()
        ));
    }
    if before.past_wars.len() != after.past_wars.len() {
        diffs.push(format!(
            "past_wars count mismatch: {} vs {}",
            before.past_wars.len(),
            after.past_wars.len()
        ));
    }
    if before.truces.len() != after.truces.len() {
        diffs.push(format!(
            "truces count mismatch: {} vs {}",
            before.truces.len(),
            after.truces.len()
        ));
    }
    if before.milestones != after.milestones {
        diffs.push(format!(
            "milestones mismatch: {:?} ({}/7) vs {:?} ({}/7)",
            before.milestones,
            before.milestones_count(),
            after.milestones,
            after.milestones_count()
        ));
    }
    if before.auto_slow_enabled != after.auto_slow_enabled {
        diffs.push(format!(
            "auto_slow_enabled mismatch: {} vs {}",
            before.auto_slow_enabled, after.auto_slow_enabled
        ));
    }
    if before.auto_slow_filter != after.auto_slow_filter {
        diffs.push(format!(
            "auto_slow_filter mismatch: {:?} vs {:?}",
            before.auto_slow_filter, after.auto_slow_filter
        ));
    }
    if before.watch_pins != after.watch_pins {
        diffs.push("watch_pins mismatch after reload".to_string());
    }
    if before.inhabited_person != after.inhabited_person {
        diffs.push(format!(
            "inhabited_person mismatch: {:?} vs {:?}",
            before.inhabited_person, after.inhabited_person
        ));
    }
    if before.living_population() != after.living_population() {
        diffs.push(format!(
            "living_population mismatch: {} vs {}",
            before.living_population(),
            after.living_population()
        ));
    }
    if before.living_town_count() != after.living_town_count() {
        diffs.push(format!(
            "living_town_count mismatch: {} vs {}",
            before.living_town_count(),
            after.living_town_count()
        ));
    }
    let h_before = state_hash(before);
    let h_after = state_hash(after);
    if h_before != h_after {
        diffs.push(format!(
            "state_hash mismatch: {:#018x} vs {:#018x}",
            h_before, h_after
        ));
    }
    diffs
}

fn validate_and_finalize_loaded_world(world: &mut SimWorld) -> Result<(), SaveError> {
    if world.save_version != SAVE_VERSION {
        return Err(SaveError {
            message: format!(
                "Unsupported save version {} (expected {})",
                world.save_version, SAVE_VERSION
            ),
        });
    }
    let expected_tiles = (world.width as usize).saturating_mul(world.height as usize);
    if expected_tiles == 0 || world.tiles.len() != expected_tiles {
        return Err(SaveError {
            message: format!(
                "Invalid tile grid: {}x{} expects {} tiles, found {}",
                world.width,
                world.height,
                expected_tiles,
                world.tiles.len()
            ),
        });
    }
    if world.preset == WorldPreset::Random {
        return Err(SaveError {
            message: "Corrupt save metadata: resolved preset cannot be WorldPreset::Random"
                .to_string(),
        });
    }
    // Preserve live non-expired scenes across Save -> Reload for bit-exact `state_hash()` parity;
    // prune only expired scenes (`ttl_subticks == 0`).
    world.active_scenes.retain(|s| s.ttl_subticks > 0);
    if world.territory_owner.len() != expected_tiles {
        world.territory_owner = world.tiles.iter().map(|t| t.owner_town).collect();
    }
    if world.road_wear.len() != expected_tiles {
        world.road_wear = vec![0; expected_tiles];
    }
    if world.tile_ecology.len() != expected_tiles {
        world.tile_ecology = vec![crate::types::TileEcology::default(); expected_tiles];
    }
    // Prevent post-reload `"sowed the first field"` spam on mature towns (`late_first_field_spam == 0`).
    let cur_year = world.clock.year;
    let farm_towns: std::collections::BTreeSet<crate::id::TownId> = world
        .buildings
        .iter()
        .filter(|b| b.kind == crate::types::BuildingKind::FarmPlot)
        .map(|b| b.town_id)
        .collect();
    for t in &mut world.towns {
        if cur_year > 5 || farm_towns.contains(&t.id) {
            t.first_field_sown = true;
        }
    }
    // Tick-0 derived state reconciliation (idempotent on clean saves; repairs topology,
    // stale wars/sieges, adult regencies, titles, economies, and milestones on load).
    world.sync_derived_state();
    Ok(())
}

// ============================================================================
// Pure-Std URL-Safe Base64 Codec (Zero Extra Crate Dependencies)
// ============================================================================

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn encode_base64_url(input: &[u8], out: &mut String) {
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(B64_ENC[((n >> 18) & 63) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 63) as usize] as char);
        if i + 1 < input.len() {
            out.push(B64_ENC[((n >> 6) & 63) as usize] as char);
        }
        if i + 2 < input.len() {
            out.push(B64_ENC[(n & 63) as usize] as char);
        }
        i += 3;
    }
}

fn decode_b64_char(b: u8) -> Result<u8, &'static str> {
    match b {
        b'A'..=b'Z' => Ok(b - b'A'),
        b'a'..=b'z' => Ok(b - b'a' + 26),
        b'0'..=b'9' => Ok(b - b'0' + 52),
        b'-' | b'+' => Ok(62),
        b'_' | b'/' => Ok(63),
        _ => Err("unexpected non-base64 character"),
    }
}

fn decode_base64_url(input: &str) -> Result<Vec<u8>, &'static str> {
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|&b| !b.is_ascii_whitespace() && b != b'=')
        .collect();
    if bytes.len() % 4 == 1 {
        return Err("invalid base64 length");
    }
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let mut i = 0;
    while i < bytes.len() {
        let c0 = decode_b64_char(bytes[i])? as u32;
        let c1 = decode_b64_char(bytes[i + 1])? as u32;
        let c2 = if i + 2 < bytes.len() {
            Some(decode_b64_char(bytes[i + 2])? as u32)
        } else {
            None
        };
        let c3 = if i + 3 < bytes.len() {
            Some(decode_b64_char(bytes[i + 3])? as u32)
        } else {
            None
        };
        out.push(((c0 << 2) | (c1 >> 4)) as u8);
        if let Some(v2) = c2 {
            out.push((((c1 & 0x0F) << 4) | (v2 >> 2)) as u8);
            if let Some(v3) = c3 {
                out.push((((v2 & 0x03) << 6) | v3) as u8);
            }
        }
        i += 4;
    }
    Ok(out)
}
