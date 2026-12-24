//! Strongly-typed, deterministic, Copy/Ord/Serde entity IDs for Genesis: Civilisation Simulator.
//!
//! All entity collections in `SimWorld` use dense `Vec<T>` indexed by `id.0 as usize` or
//! `BTreeMap<Id, T>` to guarantee 100% deterministic iteration across Windows, Linux, and WASM.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! define_id {
    ($($name:ident),* $(,)?) => {
        $(
            #[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default, Serialize, Deserialize)]
            #[repr(transparent)]
            pub struct $name(pub u32);

            impl $name {
                #[inline]
                pub const fn new(raw: u32) -> Self {
                    Self(raw)
                }

                #[inline]
                pub const fn index(self) -> usize {
                    self.0 as usize
                }
            }

            impl fmt::Debug for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    write!(f, "{}({})", stringify!($name), self.0)
                }
            }

            impl fmt::Display for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    write!(f, "#{}", self.0)
                }
            }
        )*
    };
}

define_id!(
    PersonId,
    TownId,
    TitleId,
    HouseId,
    CultureId,
    FaithId,
    WarId,
    ArmyId,
    ShipId,
    SiteId,
    ArtifactId,
    FactionId,
    BloodlineId,
    RuinId,
    SchemeId,
    SecretId,
    HookId,
    GuildId,
    OrderId,
    CampId,
    PrayerId,
    BuildingId,
    PropertyId,
    ChronicleId,
    BridgeId,
    CaravanId,
    ScaffoldId,
    PlagueId,
    RegionId,
    GatheringId,
    BetrothalId,
    LoanId,
    PactId,
    TruceId,
    RelicId,
);
