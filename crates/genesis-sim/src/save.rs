//! Lossless deterministic JSON and binary (`bincode`) Save/Load plus canonical FNV-1a `state_hash`.
//! Owned in Wave 2B by `sim-integrator`.

use crate::types::SaveError;
use crate::world::SimWorld;

pub const SAVE_VERSION: u32 = 1;

pub fn to_json_save(world: &SimWorld) -> Result<String, SaveError> {
    serde_json::to_string(world).map_err(|e| SaveError {
        message: format!("JSON serialization failed: {}", e),
    })
}

pub fn from_json_save(json: &str) -> Result<SimWorld, SaveError> {
    let mut world: SimWorld = serde_json::from_str(json).map_err(|e| SaveError {
        message: format!("JSON deserialization failed: {}", e),
    })?;
    if world.save_version != SAVE_VERSION {
        return Err(SaveError {
            message: format!(
                "Unsupported save version {} (expected {})",
                world.save_version, SAVE_VERSION
            ),
        });
    }
    world.sync_derived_state();
    Ok(world)
}

pub fn to_binary_save(world: &SimWorld) -> Result<Vec<u8>, SaveError> {
    bincode::serialize(world).map_err(|e| SaveError {
        message: format!("Binary serialization failed: {}", e),
    })
}

pub fn from_binary_save(bytes: &[u8]) -> Result<SimWorld, SaveError> {
    let mut world: SimWorld = bincode::deserialize(bytes).map_err(|e| SaveError {
        message: format!("Binary deserialization failed: {}", e),
    })?;
    if world.save_version != SAVE_VERSION {
        return Err(SaveError {
            message: format!(
                "Unsupported save version {} (expected {})",
                world.save_version, SAVE_VERSION
            ),
        });
    }
    world.sync_derived_state();
    Ok(world)
}

/// Deterministic 64-bit FNV-1a hash over canonical `bincode` serialization of `SimWorld`
/// (guarantees bit-exact `Save -> Reload -> Resume` determinism verification!).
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
