use serde::Deserialize;

/// Biome backdrop id — matches `assets/backgrounds/<id>.png` when present.
pub type BiomeId = String;

/// One of the 18 territories of The Shattered Marches.
#[derive(Debug, Clone, Deserialize)]
pub struct TerritoryDef {
    pub id: String,
    pub name: String,
    /// Owning faction id (initial owner at campaign start).
    pub faction: String,
    pub biome: BiomeId,
    /// World-map position in logical 1280×720 space.
    pub map_pos: [f32; 2],
    /// Bidirectional road links (territory ids).
    pub neighbors: Vec<String>,
    /// 1 = Borderland, 2 = Heartland, 3 = Citadel.
    pub tier: u8,
    /// Enemy garrison: unit slots the defender may deploy (subset of 1..=6).
    pub garrison_slots: Vec<usize>,
    /// Enemy War Camp upgrade level (0..=4) applied to all five upgrades.
    pub upgrade_level: u8,
}

/// The full campaign graph. Exactly 18 territories, 3 per faction.
#[derive(Debug, Clone, Deserialize)]
pub struct CampaignGraph {
    pub territories: Vec<TerritoryDef>,
}
