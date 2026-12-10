use serde::Deserialize;

/// How a unit fights. Drives combat targeting, projectiles, and AI counters.
/// RON spelling: `Melee`, `Ranged`, `Siege`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum WeaponKind {
    Melee,
    Ranged,
    Siege,
}

/// Tactical role used by the AI counter-picker and unit-card labels.
/// RON spelling: `Infantry`, `Skirmisher`, `Archer`, `Reach`, `Cavalry`,
/// `Tank`, `Behemoth`, `Mage`, `Siege`, `Breacher`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum UnitRole {
    Infantry,
    Skirmisher,
    Archer,
    Reach,
    Cavalry,
    Tank,
    Behemoth,
    Mage,
    Siege,
    Breacher,
}

/// One of the 36 units. Slot 1..=6; slots 1–2 are free, 3–6 cost `unlock_gold`.
#[derive(Debug, Clone, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    pub slot: usize,
    pub role: UnitRole,
    pub weapon: WeaponKind,
    pub hp: f32,
    pub armor: f32,
    pub attack: f32,
    pub armor_piercing: bool,
    /// Same-lane attack reach in px (melee ~24–74, ranged 240–660).
    pub weapon_range: f32,
    pub speed: f32,
    pub cooldown_sec: f32,
    pub breach_weight: f32,
    pub bounty_gold: u32,
    pub unlock_gold: u32,
    /// Seconds of attack windup before damage lands.
    pub windup_sec: f32,
    /// Seconds of recovery after a swing before the next windup.
    pub recover_sec: f32,
    /// Backward shove applied to the victim on hit (px).
    pub knockback: f32,
    /// 0.0..1.0 fraction of incoming knockback ignored.
    pub knockback_resist: f32,
}

impl UnitDef {
    /// Tier 5/6 heavies charge in staggered lanes instead of all 8.
    pub fn is_colossal(&self) -> bool {
        self.slot >= 5
    }
}

/// Kill reward in gold. SPEC leaves this open; this formula is the locked
/// convention shared by sim, HUD, and campaign banking:
/// bounty = max(2, round(breach_weight * 1.5)) + 2 * (slot - 1).
pub fn bounty_for(breach_weight: f32, slot: usize) -> u32 {
    (breach_weight * 1.5).round().max(2.0) as u32 + 2 * slot.saturating_sub(1) as u32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactionTrait {
    ShieldWall,
    AmbushVolley,
    Bloodlust,
    SeismicStomp,
    NecroticTide,
    HellfireDetonation,
}

impl FactionTrait {
    pub fn from_faction_id(id: &str) -> Option<Self> {
        match id {
            "iron_crown" => Some(Self::ShieldWall),
            "verdant_wardens" => Some(Self::AmbushVolley),
            "frostfang_clans" => Some(Self::Bloodlust),
            "cragborn_host" => Some(Self::SeismicStomp),
            "ashen_covenant" => Some(Self::NecroticTide),
            "cinderborn_pact" => Some(Self::HellfireDetonation),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ShieldWall => "Shield Wall",
            Self::AmbushVolley => "Ambush Volley",
            Self::Bloodlust => "Bloodlust",
            Self::SeismicStomp => "Seismic Stomp",
            Self::NecroticTide => "Necrotic Tide",
            Self::HellfireDetonation => "Hellfire Detonation",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::ShieldWall => "+2.0 Armor and +45% Knockback Resist when within 65px of a lane ally.",
            Self::AmbushVolley => "First strike deals +45% damage; unthreatened ranged units fire 20% faster.",
            Self::Bloodlust => "Kills heal 10% Max HP and grant +9% Atk Speed / +8% Move Speed (2x max).",
            Self::SeismicStomp => "Every 3rd melee hit slams for 45% AoE damage + knockback (adjacent lanes for Tier 5+).",
            Self::NecroticTide => "Every 2nd enemy slain rises on the spot as a free Risen Thrall (70% HP).",
            Self::HellfireDetonation => "Hits apply 4.5 DPS Hellfire for 3s; burning foes explode for 18 AoE on death.",
        }
    }
}

/// One of the 6 playable factions.
#[derive(Debug, Clone, Deserialize)]
pub struct FactionDef {
    pub id: String,
    pub name: String,
    pub tagline: String,
    /// RGB accent bytes, e.g. [43, 76, 126] cobalt.
    pub color: [u8; 3],
    /// Secondary heraldry accent RGB bytes.
    pub accent: [u8; 3],
    /// Exactly 6 units ordered by slot.
    pub units: Vec<UnitDef>,
}

impl FactionDef {
    pub fn faction_trait(&self) -> Option<FactionTrait> {
        FactionTrait::from_faction_id(&self.id)
    }
}
