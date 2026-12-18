//! Shims that keep SRP's host calls working on the stock Horizon mod API.
//!
//! The first builds of this mod ran against a locally extended Horizon tree
//! that had added a few host methods (`read_block_state`, `place_block`,
//! `living_hurt`, `place_structure_template`, mob age/in-love, goal climb
//! state, ...). Upstream horizon-rust/horizon does not have those; most of
//! them compose from methods stock already exposes, so the call sites stay
//! unchanged through the extension traits below. What stock cannot express
//! (mob in-love state, forcing the climbing flag) is marked at its call site.

use mod_api::{BlockState, EntityRef, GoalContext, Host, LivingRef, MobRef, ServerHost};

/// Block-state facts that stock exposes through `host.block_states()`.
pub trait StockHostExt {
    /// `BlockState.getDestroySpeed`.
    fn block_state_destroy_speed(&self, state: BlockState) -> Option<f32>;
    /// `BlockState.getLightEmission`.
    fn block_state_light_emission(&self, state: BlockState) -> Option<u8>;
}

impl StockHostExt for dyn Host + '_ {
    fn block_state_destroy_speed(&self, state: BlockState) -> Option<f32> {
        use mod_api::HostBlockStates;
        self.block_states().destroy_speed(state)
    }
    fn block_state_light_emission(&self, state: BlockState) -> Option<u8> {
        use mod_api::HostBlockStates;
        self.block_states().light_emission(state)
    }
}

/// Server-side calls the local engine added, rebuilt from stock handles.
pub trait StockServerHostExt {
    /// Hurt a living entity through the engine's hurt path.
    fn living_hurt(
        &mut self,
        living: LivingRef,
        amount: f32,
        damage_type: &str,
        source: Option<EntityRef>,
    ) -> bool;
    /// The block state at `pos` in the level being ticked.
    fn read_block_state(&self, dimension: &str, pos: [i32; 3]) -> Option<BlockState>;
    /// Write one block in the level being ticked.
    fn place_block(
        &mut self,
        dimension: &str,
        pos: [i32; 3],
        state: BlockState,
    ) -> Result<bool, String>;
    /// Write a structure snapshot's blocks as one strict bulk edit.
    fn place_structure_template(
        &mut self,
        dimension: &str,
        snapshot: &mod_api::StructureTemplateSnapshot,
    ) -> Result<u64, String>;
}

impl StockServerHostExt for dyn ServerHost + '_ {
    fn living_hurt(
        &mut self,
        living: LivingRef,
        amount: f32,
        damage_type: &str,
        source: Option<EntityRef>,
    ) -> bool {
        // The local endpoint refused non-finite and non-positive amounts.
        if !amount.is_finite() || amount <= 0.0 {
            return false;
        }
        // It passed `source` as both the direct and the causing entity.
        living
            .entity()
            .hurt(self, damage_type, amount, source, source)
            .unwrap_or(false)
    }

    fn read_block_state(&self, dimension: &str, pos: [i32; 3]) -> Option<BlockState> {
        let level = self.level(dimension)?;
        // The local endpoint answered only for the level being ticked.
        let host: &dyn Host = self;
        if !level.in_place(host) {
            return None;
        }
        level.block_state(host, pos)
    }

    fn place_block(
        &mut self,
        dimension: &str,
        pos: [i32; 3],
        state: BlockState,
    ) -> Result<bool, String> {
        let level = self
            .level(dimension)
            .ok_or_else(|| format!("{dimension} is not the level being ticked"))?;
        {
            let host: &dyn Host = self;
            if !level.in_place(host) {
                return Err(format!("{dimension} is not the level being ticked"));
            }
        }
        // No neighbour notification, clients get the block: the old
        // edit-based write.
        level
            .set_block(self, pos, state, mod_api::BlockUpdateFlags::CLIENTS)
            .map_err(|error| format!("{error:?}"))
    }

    fn place_structure_template(
        &mut self,
        dimension: &str,
        snapshot: &mod_api::StructureTemplateSnapshot,
    ) -> Result<u64, String> {
        let mut palette: Vec<BlockState> = Vec::new();
        let mut runs = Vec::with_capacity(snapshot.blocks.len());
        for block in &snapshot.blocks {
            let index = match palette.iter().position(|state| state == &block.state) {
                Some(index) => index,
                None => {
                    palette.push(block.state.clone());
                    palette.len() - 1
                }
            };
            let [x, y, z] = block.pos;
            runs.push(mod_api::BlockRun {
                x,
                z,
                y,
                height: 1,
                surface: None,
                block: index as u32,
                only: None,
            });
        }
        let edit = mod_api::BlockEdit {
            palette,
            filters: Vec::new(),
            runs,
        };
        self.edit_blocks(dimension, &edit)
    }
}

/// Goal-context reads the local engine added.
pub trait StockGoalContextExt {
    /// The mob's current attack target.
    fn attack_target(&self) -> Option<LivingRef>;
    /// Whether the mob is on a climbable block this tick.
    fn is_climbing(&self) -> bool;
}

impl StockGoalContextExt for GoalContext<'_> {
    fn attack_target(&self) -> Option<LivingRef> {
        self.mob().target(self.host())
    }
    fn is_climbing(&self) -> bool {
        self.host()
            .living(self.mob().entity())
            .and_then(|living| living.is_climbing(self.host()))
            .unwrap_or(false)
    }
}

/// The mob's age the way stock can tell it: 0 for an adult, 1 for a baby.
///
/// Stock Horizon has no `Mob.getAge` read, only `LivingEntity.isBaby`; the
/// exact age (breeding cooldown, growth timer) is not available.
pub fn mob_age(host: &dyn Host, mob: MobRef) -> Option<i32> {
    host.living(mob.entity())
        .and_then(|living| living.baby(host))
        .map(|baby| i32::from(baby))
}
