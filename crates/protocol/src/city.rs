use crate::economy::Profession;
use crate::ids::RegionId;
use serde::{Deserialize, Serialize};

/// Urban planning governance mode for a regional settlement's 16x16 district grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UrbanCharter {
    OrganicSprawl,
    PlannedGrid,
}

impl Default for UrbanCharter {
    fn default() -> Self {
        UrbanCharter::OrganicSprawl
    }
}

/// Physical structures and infrastructure laid out on a region's 16x16 isometric district grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistrictTileKind {
    Road,
    Canal,
    Hold,
    Granary,
    FarmTerrace,
    Quarry,
    Bazaar,
    Tenement,
    Workshop,
    Archive,
    Sluice,
    Shrine,
    Ruin,
    Vault,
}

impl DistrictTileKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            DistrictTileKind::Road => "road",
            DistrictTileKind::Canal => "canal",
            DistrictTileKind::Hold => "hold",
            DistrictTileKind::Granary => "granary",
            DistrictTileKind::FarmTerrace => "farm_terrace",
            DistrictTileKind::Quarry => "quarry",
            DistrictTileKind::Bazaar => "bazaar",
            DistrictTileKind::Tenement => "tenement",
            DistrictTileKind::Workshop => "workshop",
            DistrictTileKind::Archive => "archive",
            DistrictTileKind::Sluice => "sluice",
            DistrictTileKind::Shrine => "shrine",
            DistrictTileKind::Ruin => "ruin",
            DistrictTileKind::Vault => "vault",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "road" | "street" | "causeway" => Some(DistrictTileKind::Road),
            "canal" | "aqueduct" => Some(DistrictTileKind::Canal),
            "hold" | "keep" => Some(DistrictTileKind::Hold),
            "granary" | "silo" => Some(DistrictTileKind::Granary),
            "farm" | "farm_terrace" | "terrace" => Some(DistrictTileKind::FarmTerrace),
            "quarry" | "mine" | "stone" => Some(DistrictTileKind::Quarry),
            "bazaar" | "market" => Some(DistrictTileKind::Bazaar),
            "tenement" | "housing" | "house" => Some(DistrictTileKind::Tenement),
            "workshop" | "craft" => Some(DistrictTileKind::Workshop),
            "archive" | "scriptorium" => Some(DistrictTileKind::Archive),
            "sluice" => Some(DistrictTileKind::Sluice),
            "shrine" => Some(DistrictTileKind::Shrine),
            "ruin" => Some(DistrictTileKind::Ruin),
            "vault" => Some(DistrictTileKind::Vault),
            _ => None,
        }
    }

    pub fn work_required(&self) -> u8 {
        match self {
            DistrictTileKind::Road => 4,
            DistrictTileKind::Canal => 6,
            DistrictTileKind::FarmTerrace | DistrictTileKind::Tenement => 6,
            DistrictTileKind::Quarry | DistrictTileKind::Workshop | DistrictTileKind::Bazaar => 8,
            DistrictTileKind::Granary | DistrictTileKind::Shrine => 10,
            DistrictTileKind::Archive | DistrictTileKind::Sluice | DistrictTileKind::Vault => 14,
            DistrictTileKind::Hold | DistrictTileKind::Ruin => 16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuilderOrigin {
    LegendsAncient,
    CivilianEnterprise,
    SovereignDecree,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictCell {
    pub x: u8,
    pub y: u8,
    pub kind: DistrictTileKind,
    pub tier: u8,
    pub progress: u8,
    pub total_work: u8,
    pub builder: BuilderOrigin,
    #[serde(default)]
    pub owner_profession: Option<Profession>,
}

impl DistrictCell {
    pub fn completed(
        x: u8,
        y: u8,
        kind: DistrictTileKind,
        builder: BuilderOrigin,
        owner_profession: Option<Profession>,
    ) -> Self {
        let w = kind.work_required();
        Self {
            x,
            y,
            kind,
            tier: 1,
            progress: w,
            total_work: w,
            builder,
            owner_profession,
        }
    }

    pub fn under_construction(
        x: u8,
        y: u8,
        kind: DistrictTileKind,
        builder: BuilderOrigin,
        owner_profession: Option<Profession>,
    ) -> Self {
        Self {
            x,
            y,
            kind,
            tier: 1,
            progress: 0,
            total_work: kind.work_required(),
            builder,
            owner_profession,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.progress >= self.total_work
    }
}

/// Persistent 16x16 SimCity-style isometric settlement layout for a region.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DistrictGrid {
    pub region_id: RegionId,
    pub width: u8,
    pub height: u8,
    pub charter: UrbanCharter,
    pub cells: Vec<DistrictCell>,
}

impl DistrictGrid {
    pub fn new(region_id: RegionId, charter: UrbanCharter) -> Self {
        Self {
            region_id,
            width: 16,
            height: 16,
            charter,
            cells: Vec::new(),
        }
    }

    pub fn get(&self, x: u8, y: u8) -> Option<&DistrictCell> {
        self.cells.iter().find(|c| c.x == x && c.y == y)
    }

    pub fn is_occupied(&self, x: u8, y: u8) -> bool {
        self.get(x, y).is_some()
    }

    pub fn set_cell(&mut self, cell: DistrictCell) {
        if let Some(slot) = self.cells.iter_mut().find(|c| c.x == cell.x && c.y == cell.y) {
            *slot = cell;
        } else {
            self.cells.push(cell);
            self.cells.sort_by_key(|c| (c.y, c.x));
        }
    }

    pub fn count_completed(&self, kind: DistrictTileKind) -> usize {
        self.cells
            .iter()
            .filter(|c| c.kind == kind && c.is_complete())
            .count()
    }

    pub fn active_construction_count(&self) -> usize {
        self.cells.iter().filter(|c| !c.is_complete()).count()
    }

    pub fn has_adjacent_kind(&self, x: u8, y: u8, kind: DistrictTileKind) -> bool {
        let dirs: [(i8, i8); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        dirs.iter().any(|(dx, dy)| {
            let nx = x as i8 + dx;
            let ny = y as i8 + dy;
            if nx < 0 || ny < 0 || nx >= self.width as i8 || ny >= self.height as i8 {
                return false;
            }
            self.get(nx as u8, ny as u8)
                .map(|c| c.kind == kind && c.is_complete())
                .unwrap_or(false)
        })
    }
}
