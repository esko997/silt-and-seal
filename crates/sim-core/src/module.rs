use crate::world::{EventBus, WorldState};
use policy_dsl::PolicyAction;
use protocol::{ModuleSchema, Order, OrderOutcome};
use rand_chacha::ChaCha8Rng;

pub struct LegendsCtx<'a> {
    pub rng: &'a mut ChaCha8Rng,
    pub world: &'a mut WorldState,
    pub bus: &'a mut EventBus,
}

pub struct TickCtx<'a> {
    pub tick: u64,
    pub rng: &'a mut ChaCha8Rng,
    pub world: &'a mut WorldState,
    pub bus: &'a mut EventBus,
}

pub struct OrderCtx<'a> {
    pub tick: u64,
    pub rng: &'a mut ChaCha8Rng,
    pub world: &'a mut WorldState,
    pub bus: &'a mut EventBus,
}

pub struct PolicyCtx<'a> {
    pub tick: u64,
    pub rng: &'a mut ChaCha8Rng,
    pub world: &'a mut WorldState,
    pub bus: &'a mut EventBus,
}

/// Pluggable domain simulation module.
/// Owns its own strongly typed private state and communicates with the kernel
/// and sibling modules via `WorldState`, `TruthRegistry`, and `EventBus`.
pub trait SimModule: Send + Sync {
    fn schema(&self) -> ModuleSchema;

    fn init_legends(&mut self, ctx: &mut LegendsCtx);

    fn tick(&mut self, ctx: &mut TickCtx);

    fn handle_order(&mut self, _order: &Order, _ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        None
    }

    fn apply_policy_action(&mut self, _action: &PolicyAction, _ctx: &mut PolicyCtx) -> bool {
        false
    }

    fn publish_truth(&self, world: &mut WorldState);

    fn save_state(&self) -> serde_json::Value;

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String>;
}
