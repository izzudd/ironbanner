//! Standalone structural validator for the campaign content files.
//!
//!     cargo run --example validate_campaign
//!
//! Reads `assets/data/upgrades.ron` and `assets/data/campaign.ron`, then
//! enforces every invariant the campaign map depends on: upgrade shape and
//! cost curve, territory count and faction spread, road bidirectionality,
//! difficulty tiers, garrison slots and world-map bounds.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use ironbanner::data::{CampaignGraph, UpgradeDef, MAX_UPGRADE_LEVEL};

/// Gold cost of upgrade levels 1..=10 (SPEC §5.2).
const COST_CURVE: [u32; MAX_UPGRADE_LEVEL] =
    [250, 500, 900, 1400, 2100, 3000, 4100, 5400, 6900, 8600];

/// Logical world-map viewport, in pixels.
const MAP_W: f32 = 1280.0;
const MAP_H: f32 = 720.0;

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/data")
}

fn read_ron<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = data_dir().join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    ron::from_str(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

fn validate_upgrades(upgrades: &[UpgradeDef]) -> Result<(), String> {
    if upgrades.len() != 5 {
        return Err(format!("expected 5 upgrades, got {}", upgrades.len()));
    }
    let mut seen = BTreeSet::new();
    for up in upgrades {
        if up.id.trim().is_empty() || up.name.trim().is_empty() || up.description.trim().is_empty() {
            return Err(format!("upgrade {} has an empty id/name/description", up.id));
        }
        if !seen.insert(up.id.as_str()) {
            return Err(format!("duplicate upgrade id {}", up.id));
        }
        if up.levels.len() != MAX_UPGRADE_LEVEL {
            return Err(format!(
                "upgrade {} must have {} levels, got {}",
                up.id,
                MAX_UPGRADE_LEVEL,
                up.levels.len()
            ));
        }
        for (i, level) in up.levels.iter().enumerate() {
            if level.cost_gold != COST_CURVE[i] {
                return Err(format!(
                    "upgrade {} level {} costs {}, expected {}",
                    up.id,
                    i + 1,
                    level.cost_gold,
                    COST_CURVE[i]
                ));
            }
            if level.effects.is_empty() {
                return Err(format!("upgrade {} level {} has no effects", up.id, i + 1));
            }
            for (key, value) in &level.effects {
                if !value.is_finite() || *value <= 0.0 {
                    return Err(format!(
                        "upgrade {} level {} effect {key} is not a positive finite value",
                        up.id,
                        i + 1
                    ));
                }
            }
        }
        // Per-level multipliers must be identical across levels; the engine
        // multiplies once per purchased level.
        let baseline = &up.levels[0].effects;
        for (i, level) in up.levels.iter().enumerate().skip(1) {
            if level.effects.len() != baseline.len()
                || baseline.iter().any(|(k, v)| level.effects.get(k) != Some(v))
            {
                return Err(format!(
                    "upgrade {} level {} effects differ from level 1",
                    up.id,
                    i + 1
                ));
            }
        }
    }
    Ok(())
}

fn validate_campaign(graph: &CampaignGraph) -> Result<(), String> {
    let terrs = &graph.territories;
    if terrs.len() != 18 {
        return Err(format!("expected 18 territories, got {}", terrs.len()));
    }

    let mut by_id: HashMap<&str, &ironbanner::data::TerritoryDef> = HashMap::new();
    let mut per_faction: HashMap<&str, usize> = HashMap::new();
    let mut per_tier: HashMap<u8, usize> = HashMap::new();

    for t in terrs {
        if t.id.trim().is_empty() {
            return Err("territory with empty id".to_string());
        }
        let snake = t
            .name
            .to_lowercase()
            .replace(['\'', '&'], "")
            .replace([' ', ',', '.'], "_");
        let snake = snake.split('_').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("_");
        if t.id != snake {
            return Err(format!("territory {} id is not snake_case of name {}", t.id, t.name));
        }
        if by_id.insert(t.id.as_str(), t).is_some() {
            return Err(format!("duplicate territory id {}", t.id));
        }
        if !(1..=3).contains(&t.tier) {
            return Err(format!("territory {} has tier {}, expected 1..=3", t.id, t.tier));
        }
        *per_faction.entry(t.faction.as_str()).or_insert(0) += 1;
        *per_tier.entry(t.tier).or_insert(0) += 1;

        let expected_slots: usize = t.tier as usize * 2;
        if t.garrison_slots.len() != expected_slots {
            return Err(format!(
                "territory {} (tier {}) has {} garrison slots, expected {}",
                t.id,
                t.tier,
                t.garrison_slots.len(),
                expected_slots
            ));
        }
        for slot in &t.garrison_slots {
            if !(1..=6).contains(slot) {
                return Err(format!("territory {} has garrison slot {slot}, expected 1..=6", t.id));
            }
        }
        if t.garrison_slots.windows(2).any(|w| w[0] >= w[1]) {
            return Err(format!("territory {} garrison slots must be strictly ascending", t.id));
        }
        if t.upgrade_level > 4 {
            return Err(format!("territory {} upgrade_level {} exceeds 4", t.id, t.upgrade_level));
        }
        let expected_upgrade = (t.tier - 1) * 2;
        if t.upgrade_level != expected_upgrade {
            return Err(format!(
                "territory {} (tier {}) has upgrade_level {}, expected {}",
                t.id, t.tier, t.upgrade_level, expected_upgrade
            ));
        }

        let [x, y] = t.map_pos;
        if !x.is_finite() || !y.is_finite() || x <= 0.0 || x >= MAP_W || y <= 0.0 || y >= MAP_H {
            return Err(format!("territory {} map_pos [{x}, {y}] is outside {MAP_W}x{MAP_H}", t.id));
        }
        if t.neighbors.is_empty() {
            return Err(format!("territory {} is unreachable (no neighbors)", t.id));
        }
        let mut unique = BTreeSet::new();
        for n in &t.neighbors {
            if n == &t.id {
                return Err(format!("territory {} lists itself as a neighbor", t.id));
            }
            if !unique.insert(n.as_str()) {
                return Err(format!("territory {} lists neighbor {n} twice", t.id));
            }
        }
    }

    if per_tier.get(&1).copied() != Some(6)
        || per_tier.get(&2).copied() != Some(6)
        || per_tier.get(&3).copied() != Some(6)
    {
        return Err(format!("expected 6 borderlands, 6 heartlands, 6 citadels; got {per_tier:?}"));
    }

    for t in terrs {
        for n in &t.neighbors {
            let Some(other) = by_id.get(n.as_str()) else {
                return Err(format!("territory {} references unknown neighbor {n}", t.id));
            };
            if !other.neighbors.iter().any(|back| back == &t.id) {
                return Err(format!("road {} -> {n} is not bidirectional", t.id));
            }
        }
    }

    // Every faction owns exactly three territories.
    let mut factions: Vec<(&str, usize)> = per_faction.into_iter().collect();
    factions.sort_unstable();
    if factions.len() != 6 {
        return Err(format!("expected 6 factions on the map, got {}", factions.len()));
    }
    for (faction, count) in &factions {
        if *count != 3 {
            return Err(format!("faction {faction} owns {count} territories, expected 3"));
        }
    }

    // The graph must be one connected continent.
    let start = terrs[0].id.as_str();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(t) = by_id.get(id) {
            for n in &t.neighbors {
                if !seen.contains(n.as_str()) {
                    stack.push(n.as_str());
                }
            }
        }
    }
    if seen.len() != terrs.len() {
        return Err(format!(
            "campaign graph is split: reachable {} of {} territories",
            seen.len(),
            terrs.len()
        ));
    }

    Ok(())
}

fn main() {
    let upgrades: Vec<UpgradeDef> = read_ron("upgrades.ron");
    let campaign: CampaignGraph = read_ron("campaign.ron");

    if let Err(e) = validate_upgrades(&upgrades) {
        eprintln!("upgrades.ron INVALID: {e}");
        std::process::exit(1);
    }
    if let Err(e) = validate_campaign(&campaign) {
        eprintln!("campaign.ron INVALID: {e}");
        std::process::exit(1);
    }

    println!(
        "campaign.ron OK: {} territories, upgrades.ron OK: {} upgrades",
        campaign.territories.len(),
        upgrades.len()
    );
}
