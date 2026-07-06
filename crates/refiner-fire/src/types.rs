use eframe::egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    Iron,
    Bronze,
    Silver,
    Gold,
    Platinum,
    Ruby,
    Firstfruit,
}

impl Tier {
    pub fn label(&self) -> &'static str {
        match self {
            Tier::Iron => "Iron",
            Tier::Bronze => "Bronze",
            Tier::Silver => "Silver",
            Tier::Gold => "Gold",
            Tier::Platinum => "Platinum",
            Tier::Ruby => "Ruby",
            Tier::Firstfruit => "Firstfruit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysetPhase {
    Active,
    Melting,
    Expired,
}

#[derive(Debug, Clone)]
pub struct TrancheInfo {
    pub tier: Tier,
    pub difficulty_min: u64,
    pub difficulty_max: u64,
    pub payout_multiplier: f64,
}

#[derive(Debug, Clone)]
pub struct KeysetState {
    pub keyset_id: String,
    pub phase: KeysetPhase,
    pub balance: u64,
    pub tranche: TrancheInfo,
    /// Seconds since this keyset entered its current phase.
    pub phase_age_secs: u64,
    /// Seconds until expiry (0 if already expired).
    pub secs_until_expiry: u64,
    /// Maximum lifetime in seconds (for computing freshness ratio).
    pub max_lifetime_secs: u64,
}

impl KeysetState {
    pub fn freshness(&self) -> f32 {
        if self.max_lifetime_secs == 0 {
            return 0.0;
        }
        let remaining = self.secs_until_expiry as f32;
        let total = self.max_lifetime_secs as f32;
        (remaining / total).clamp(0.0, 1.0)
    }

    pub fn display_name(&self) -> String {
        let stone = crate::naming::breastplate_name(&self.keyset_id);
        format!("{} {}", self.tranche.tier.label(), stone)
    }
}

#[derive(Debug, Clone)]
pub struct WalletSnapshot {
    pub total_balance: u64,
    pub keysets: Vec<KeysetState>,
    /// Previous total balance (for animation delta).
    pub previous_balance: Option<u64>,
    /// Whether data is still loading.
    pub loading: bool,
}

impl Default for WalletSnapshot {
    fn default() -> Self {
        Self {
            total_balance: 0,
            keysets: Vec::new(),
            previous_balance: None,
            loading: true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ForgeEvent {
    MeltRequested {
        keyset_id: String,
        amount: u64,
        invoice: String,
    },
    RefreshRequested,
}

/// Melt dialog state tracked internally by the forge view.
#[derive(Debug, Clone, Default)]
pub struct MeltDialog {
    pub keyset_id: Option<String>,
    pub amount_str: String,
    pub invoice: String,
    pub open: bool,
}

/// Color palette for a tier — base color plus alpha variants.
#[derive(Debug, Clone, Copy)]
pub struct TierPalette {
    pub base: Color32,
    pub glow: Color32,
    pub dim: Color32,
}
