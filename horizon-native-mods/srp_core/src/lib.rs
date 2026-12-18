//! Scape and Run: Parasites (SRP) - behavior-core rewrite for Horizon dd67b76.
//!
//! Implemented (within dd67b76 mod API / engine constraints):
//! - Evolution phases 0..=8 from overworld day, plus kill-point bonus (capped).
//! - 25+ declared SRP entity types (template-cloned) with phase scaling.
//! - Assimilation of vanilla hostile mobs on spawn (stats/name/tags).
//! - Death spread/reinforcement, player-death conversion.
//! - Damage adaptation lite by damage type (memory-bounded).
//! - Player debuff when hit by parasite (command-based).
//! - Block infection spread around parasite deaths / periodic nests (vanilla blocks).
//! - Periodic horde/beacon pressure events.
//!
//! Not feasible without deeper engine/content work:
//! - SRP-original models/animations/AI goals, full block/item registry, dimensions,
//!   full node/beckon COTH system, full damage-adaptation per body part, GUIs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

mod srp_attributes;
mod srp_beckon_tables;
mod srp_hud;
mod srp_infuser;
mod srp_nexus_tables;
mod srp_orb_effects;
mod srp_scent_tables;
mod srp_skill_tables;
mod srp_stock_compat;
mod srp_structures;
mod srp_tiers;
use srp_stock_compat::*;
use srp_structures::SRP_STRUCTURES;

use mod_api::{
    self, ActiveEffect, AttachmentCodec, AttachmentType, BreakBlockEvent, Command,
    CommandArgumentValue, Compound, CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind,
    EntityJoinLevelEvent, EntityPart, ExplosionInteraction, ExplosionSettings, FinalizeSpawnEvent,
    Flow, GeneralEntityCategory, GeneralSavePolicy, Goal, GoalContext, GoalFlags, GoalRegistrar,
    Holder, Hooks, Host, Identifier, ItemStack, LevelRandomHost, LivingDamagePreEvent,
    LivingDeathEvent, LootConditionEvent, ParticleOptions, PlayerBedEnterEvent,
    PlayerLoggedInEvent, RandomSource, RegisterCommandsEvent, Registrar, RegistrationContext,
    RunModCommandEvent, ServerHost, ServerStoppingEvent, ServerTickEvent, ServerTickPhase, SoundSource, Tag, Text,
};

/// Loader for the 11 recovered Java recipe facts. The reference defines these
/// as custom furnace/brewing classes, not vanilla crafting grid recipes; the
/// exact facts are published through the recipe loader without inventing a grid
/// shape. Read-only by design (`matches` is false, `assemble` is None).
struct RecoveredRecipe;

impl CraftingRecipeKind for RecoveredRecipe {
    type Value = String;
    fn codec(&self) -> Option<CraftingRecipeCodec<Self::Value>> {
        Some(CraftingRecipeCodec::wire())
    }
    fn decode(&self, json: &str) -> Result<Self::Value, String> {
        Ok(json.to_owned())
    }
    fn write(&self, value: &Self::Value) -> Result<String, String> {
        Ok(value.clone())
    }
    fn matches(&self, _value: &Self::Value, _grid: CraftingGrid) -> bool {
        false
    }
    fn assemble(&self, _value: &Self::Value, _grid: CraftingGrid) -> Option<ItemStack> {
        None
    }
    fn remaining_items(
        &self,
        _value: &Self::Value,
        _grid: CraftingGrid,
    ) -> Option<Vec<Option<ItemStack>>> {
        None
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum SrpIntent {
    Melee,
    Leap,
    Ranged,
    Dig,
    Climb,
    Breed,
    Wander,
    Look,
    HurtBy,
    Target,
    Summon,
    Infect,
    Flee,
    NexusGrow,
    FlightLimit,
    Residue,
    LeshCombine,
}
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum GoalSelectorKind {
    Goal,
    Target,
}

// Generated from /tmp/srp-ref/spec/entities.json ai_goals; reference classes -> SrpIntent.
static SRP_GOAL_TABLE: &[(&str, &[(SrpIntent, i32, GoalSelectorKind)])] = &[
    (
        "abo_bodies",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "abo_head",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_longarms",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_manducater",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_summoner",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_reeker",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 1, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_yelloweye",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 1, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_bolster",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_arachnida",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_devourer",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_vermin",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 7, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_tozoon",
        &[
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 2, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_burrower",
        &[
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 2, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "pri_viscera",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "host",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "hostii",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "crux",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "crux_incomplete",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
        ],
    ),
    (
        "heed",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "thrall",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "carrier_worm",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 2, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "airscrew",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_bear",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_squid",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_enderman",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_endermanhead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_adventurer",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_adventurerhead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_bigspider",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_human",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 4, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Goal),
            (SrpIntent::Look, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_humanhead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_villager",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_villagerhead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_cow",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_cowhead",
        &[
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_horse",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_horsehead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_pig",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_pighead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_sheep",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_sheephead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "sim_wolf",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_wolfhead",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "incompleteform_medium",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "incompleteform_small",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_dragone",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sim_dragonehead",
        &[
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "mar_bear",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "mar_enderman",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "mar_human",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "mar_villager",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "mar_cow",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "mar_sheep",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_cow",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_bear",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_enderman",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_human",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_horse",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_sheep",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_pig",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_villager",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "fer_wolf",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "hi_blaze",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 1, GoalSelectorKind::Goal),
        ],
    ),
    (
        "hi_golem",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "hi_skeleton",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "overseer",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Summon, 5, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 1, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "bomber_light",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "carrier_heavy",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Look, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "carrier_light",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Look, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "buglin",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "mangler",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
        ],
    ),
    (
        "gnat",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "lice",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "worker",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "carrier_flying",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "rupter",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Infect, 2, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 4, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 5, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
        ],
    ),
    (
        "beckon_si",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "beckon_sii",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "beckon_siii",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "beckon_siv",
        &[(SrpIntent::HurtBy, 1, GoalSelectorKind::Target)],
    ),
    (
        "warden",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "marauder",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "monarch",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "grunt",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "sentry",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Ranged, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "kyphosis",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "dispatcherten",
        &[(SrpIntent::Look, 8, GoalSelectorKind::Goal)],
    ),
    (
        "dispatcher_si",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "dispatcher_sii",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "dispatcher_siii",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "dispatcher_siv",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Summon, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "rooter_si",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "rooter_sii",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "rooter_siii",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::NexusGrow, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "rooter_siv",
        &[(SrpIntent::HurtBy, 1, GoalSelectorKind::Target)],
    ),
    (
        "seizer",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
        ],
    ),
    (
        "bomber_heavy",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "carrier_colony",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "wraith",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "bogle",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "haunter",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "succor",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "seeker",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "architect",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "dredge",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "draconite",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 5, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "kirin",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "anc_dreadnaut",
        &[
            (SrpIntent::Wander, 2, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::Summon, 4, GoalSelectorKind::Goal),
            (SrpIntent::FlightLimit, 4, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 5, GoalSelectorKind::Goal),
        ],
    ),
    (
        "anc_overlord",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "vigilante",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "movingflesh",
        &[
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::LeshCombine, 1, GoalSelectorKind::Goal),
            (SrpIntent::Target, 3, GoalSelectorKind::Target),
            (SrpIntent::Flee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_longarms",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_summoner",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 4, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_manducater",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_reeker",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
            (SrpIntent::Flee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_yelloweye",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 4, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 1, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_bolster",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_arachnida",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 6, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_devourer",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 2, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_vermin",
        &[
            (SrpIntent::FlightLimit, 3, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Ranged, 5, GoalSelectorKind::Goal),
            (SrpIntent::Wander, 7, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_tozoon",
        &[
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 2, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_burrower",
        &[
            (SrpIntent::Wander, 1, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 2, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
        ],
    ),
    (
        "ada_viscera",
        &[
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Residue, 9, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    ("wave", &[(SrpIntent::Melee, 3, GoalSelectorKind::Goal)]),
    (
        "waveshock",
        &[(SrpIntent::Melee, 3, GoalSelectorKind::Goal)],
    ),
    // Recovered from CFR 0.152 sources; see BEHAVIOR-PARITY.md for class:line evidence.
    (
        "anc_dreadnaut_ten",
        &[
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 5, GoalSelectorKind::Goal),
            (SrpIntent::Summon, 5, GoalSelectorKind::Goal),
        ],
    ),
    (
        "anc_pod",
        &[
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 5, GoalSelectorKind::Goal),
        ],
    ),
    (
        "rooterball",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Dig, 7, GoalSelectorKind::Goal),
        ],
    ),
    (
        "worm",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Dig, 7, GoalSelectorKind::Goal),
            (SrpIntent::Summon, 4, GoalSelectorKind::Goal),
        ],
    ),
    (
        "done",
        &[
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::Target, 4, GoalSelectorKind::Target),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Target, 6, GoalSelectorKind::Goal),
        ],
    ),
    (
        "beckon_sv",
        &[(SrpIntent::HurtBy, 1, GoalSelectorKind::Target)],
    ),
    (
        "sim_dragonhead",
        &[
            (SrpIntent::Ranged, 6, GoalSelectorKind::Goal),
            (SrpIntent::HurtBy, 1, GoalSelectorKind::Target),
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Look, 8, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 2, GoalSelectorKind::Goal),
            (SrpIntent::Melee, 3, GoalSelectorKind::Goal),
            (SrpIntent::Target, 5, GoalSelectorKind::Target),
        ],
    ),
    (
        "tendril",
        &[
            (SrpIntent::Wander, 0, GoalSelectorKind::Goal),
            (SrpIntent::Leap, 5, GoalSelectorKind::Goal),
        ],
    ),
];
// Recovered numeric literals from SRP decompiled goal classes; order of literals is source order.
// Recovered numeric literals from SRP decompiled goal classes; order of literals is source order.
static SRP_GOAL_PARAMS: &[(&str, &[f64])] = &[
    ("melee", &[3.0, 4.0, 7.0, 2.0]),
    ("leap", &[1.0, 2.0, 0.07, 10.0]),
    ("ranged", &[1.0, 3.0, 10.0, 2.0]),
    ("dig", &[]),
    ("climb", &[]),
    ("breed", &[]),
    ("wander", &[4.0, 25.0, 1.0, 0.8]),
    ("look", &[]),
    ("hurt-by", &[]),
    ("target", &[20.0, 1.0, 2.0, 31.0]),
    ("summon", &[1.0, 2.0, 5.0, 20.0]),
    ("infect", &[20.0, 1.0, 2.0, 3.0]),
    ("flee", &[1.0, 3.0, 5.0, 225.0]),
];
/// EntityAIGiveEffectsArea constructor arguments, recovered from the entity
/// constructors and SRPConfigMobs defaults: cooldown in ticks, range in
/// blocks, and the config's "seconds;amplifier;effect" rows. Reference effect
/// ids are `srparasites:*`; the port registers them as `srp_core:*`.
static SRP_AREA_EFFECT_GOALS: &[(&str, i32, f64, &[&str])] = &[
    ("pri_bolster", 600, 16.0, &["30;1;minecraft:regeneration"]),
    ("ada_bolster", 1200, 24.0, &["30;3;minecraft:regeneration"]),
    (
        "carrier_colony",
        600,
        60.0,
        &[
            "30;3;minecraft:regeneration",
            "60;2;srp_core:foster",
            "10;1;srp_core:link",
        ],
    ),
];

/// `"seconds;amplifier;effect"` exactly as EntityAIGiveEffectsArea splits it.
fn parse_area_effect(raw: &str) -> Option<(i32, i32, &str)> {
    let mut parts = raw.split(';');
    let seconds: i32 = parts.next()?.parse().ok()?;
    let amplifier: i32 = parts.next()?.parse().ok()?;
    let effect = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some((seconds * 20, amplifier, effect))
}

/// EntityAIFlightLimits rows: (entity, priority, limit, ceiling). `ceiling`
/// is the Java `fLimit`: true caps the height above the ground, false keeps a
/// minimum height. Recovered from the constructors and SRPConfigMobs defaults
/// (every maxY config default is 256; Buthol's goal is not added at 256).
static SRP_FLIGHT_LIMITS: &[(&str, i32, i32, bool)] = &[
    ("pri_yelloweye", 3, 256, true),
    ("pri_vermin", 3, 256, true),
    ("anc_dreadnaut", 4, 7, false),
    ("hi_blaze", 3, 256, true),
    ("overseer", 3, 256, true),
    ("bomber_light", 3, 256, true),
    ("bomber_light", 4, 7, false),
    ("bomber_light", 4, 20, true),
    ("seeker", 3, 256, true),
    ("wraith", 4, 10, false),
    ("wraith", 4, 30, true),
    ("succor", 3, 256, true),
    ("bomber_heavy", 3, 256, true),
    ("bomber_heavy", 4, 10, false),
    ("bogle", 4, 10, false),
    ("bogle", 4, 30, true),
    ("architect", 3, 256, true),
    ("ada_yelloweye", 3, 256, true),
    ("ada_vermin", 3, 256, true),
    ("airscrew", 3, 256, true),
    ("airscrew", 4, 5, false),
];

/// EntityAIFlightLimits.howMuchNeg: true when more than `limit` air blocks
/// lie below `y` before any solid one.
fn flight_how_much_neg(y: i32, count: i32, limit: i32, air: &dyn Fn(i32) -> bool) -> bool {
    if y < 1 {
        return false;
    }
    if count <= limit {
        if air(y) {
            return flight_how_much_neg(y - 1, count + 1, limit, air);
        }
        return false;
    }
    true
}

/// EntityAIFlightLimits.howMuchPos: true when a solid block lies at most
/// `limit` blocks below `y`.
fn flight_how_much_pos(y: i32, count: i32, limit: i32, air: &dyn Fn(i32) -> bool) -> bool {
    if y < 1 {
        return false;
    }
    if count <= limit {
        if air(y) {
            return flight_how_much_pos(y - 1, count + 1, limit, air);
        }
        return true;
    }
    count <= limit
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum UnrecoveredKind {
    ProjectileNoGoals,
    MobNeedsDecomp,
    ReferenceOnlyNeedsDecomp,
    AmbiguousNeedsDecision,
}

#[derive(Copy, Clone, Debug)]
#[allow(dead_code)]
struct UnrecoveredRecord {
    id: &'static str,
    kind: UnrecoveredKind,
    note: &'static str,
}

// Formerly 10 projectile_no_goals records; all now have implemented conservative
// projectile behavior (projectile_kind != Other) and are no longer unrecovered.
#[allow(dead_code)]
static SRP_UNRECOVERED: &[UnrecoveredRecord] = &[];

// Generated from /tmp/srp-ref/spec/entities.json ranged goals; ids declared in data/srp_core/horizon/entity_type.
static SRP_RANGED_PROJECTILES: &[(&str, &str)] = &[
    ("pri_summoner", "srp_core:cloudtoxic"),
    ("pri_yelloweye", "srp_core:orbscary"),
    ("pri_vermin", "srp_core:bomb"),
    ("host", "srp_core:wave"),
    ("hostii", "srp_core:orbscary"),
    ("sim_bigspider", "srp_core:orbscary"),
    ("sim_dragone", "srp_core:orbscary"),
    ("sim_dragonehead", "srp_core:orbscary"),
    ("mar_villager", "srp_core:orbscary"),
    ("mar_cow", "srp_core:cloudtoxic"),
    ("mar_sheep", "srp_core:bomb"),
    ("hi_blaze", "srp_core:orbscary"),
    ("hi_skeleton", "srp_core:orbscary"),
    ("overseer", "srp_core:orbscary"),
    ("monarch", "srp_core:orbscary"),
    ("sentry", "srp_core:orbscary"),
    ("wraith", "srp_core:orbscary"),
    ("bogle", "srp_core:orbscary"),
    ("haunter", "srp_core:orbscary"),
    ("draconite", "srp_core:orbscary"),
    ("anc_dreadnaut", "srp_core:orbscary"),
    ("anc_overlord", "srp_core:orbscary"),
    ("vigilante", "srp_core:orbscary"),
    ("ada_summoner", "srp_core:cloudtoxic"),
    ("ada_yelloweye", "srp_core:orbscary"),
    ("ada_vermin", "srp_core:bomb"),
];
// Recovered projectile behavior: fuse/blast/cloud values are from the CFR
// classes listed in BEHAVIOR-PARITY.md. Values not recovered stay at defaults.
#[derive(Copy, Clone, Debug)]
struct ProjectileTuning {
    power: f32,
    inaccuracy: f32,
    offset: f32,
    fuse: u32,
    blast: f32,
    damage_scale: f32,
    cooldown_ticks: u64,
}
const DEFAULT_TUNING: ProjectileTuning = ProjectileTuning {
    power: 1.0,
    inaccuracy: 0.0,
    offset: 0.0,
    fuse: 0,
    blast: 0.0,
    damage_scale: 0.0,
    cooldown_ticks: 10,
};
const BOMB_TUNING: ProjectileTuning = ProjectileTuning {
    power: 1.0,
    inaccuracy: 0.0,
    offset: 0.0,
    fuse: 80,
    blast: 4.0,
    damage_scale: 1.0,
    cooldown_ticks: 10,
};
const ORB_TUNING: ProjectileTuning = ProjectileTuning {
    power: 1.0,
    inaccuracy: 0.0,
    offset: 0.0,
    fuse: 7,
    blast: 2.0,
    damage_scale: 5.0,
    cooldown_ticks: 10,
};
const CLOUD_TUNING: ProjectileTuning = ProjectileTuning {
    power: 1.0,
    inaccuracy: 0.0,
    offset: 0.0,
    fuse: 0,
    blast: 0.0,
    damage_scale: 0.0,
    cooldown_ticks: 10,
};
const DRAKE_TUNING: ProjectileTuning = ProjectileTuning {
    power: 1.0,
    inaccuracy: 0.0,
    offset: 0.0,
    fuse: 0,
    blast: 0.0,
    damage_scale: 0.0,
    cooldown_ticks: 15,
};
static SRP_PROJECTILE_TUNING: &[(&str, ProjectileTuning)] = &[
    ("bomb", BOMB_TUNING),
    ("pri_vermin", BOMB_TUNING),
    ("ada_vermin", BOMB_TUNING),
    ("mar_sheep", BOMB_TUNING),
    ("orbscary", ORB_TUNING),
    ("orbvoid", ORB_TUNING),
    ("orbboom", ORB_TUNING),
    ("pri_yelloweye", ORB_TUNING),
    ("hostii", ORB_TUNING),
    ("sim_bigspider", ORB_TUNING),
    ("sim_dragone", ORB_TUNING),
    ("sim_dragonehead", ORB_TUNING),
    ("mar_villager", ORB_TUNING),
    ("hi_blaze", ORB_TUNING),
    ("hi_skeleton", ORB_TUNING),
    ("overseer", ORB_TUNING),
    ("monarch", ORB_TUNING),
    ("sentry", ORB_TUNING),
    ("wraith", ORB_TUNING),
    ("bogle", ORB_TUNING),
    ("haunter", ORB_TUNING),
    ("draconite", ORB_TUNING),
    ("anc_dreadnaut", ORB_TUNING),
    ("anc_overlord", ORB_TUNING),
    ("vigilante", ORB_TUNING),
    ("ada_yelloweye", ORB_TUNING),
    ("cloudtoxic", CLOUD_TUNING),
    ("pri_summoner", CLOUD_TUNING),
    ("ada_summoner", CLOUD_TUNING),
    ("mar_cow", CLOUD_TUNING),
    ("missile", DRAKE_TUNING),
    ("sim_dragonhead", DRAKE_TUNING),
];
#[derive(Clone, Copy, Debug)]
struct LaunchedProjectile {
    spawned_tick: u64,
    owner: u32,
    fuse: u32,
    blast: f32,
    damage: f32,
    kind: SrpProjectile,
    // Reference motion: gravity/drag for bomb+gore, acceleration for meteor.
    vel: [f64; 3],
    accel: [f64; 3],
    stage: u8,
    last_tick: u64,
    ground_ticks: u32,
    // Orb lifecycle (EntityOrbScary/OrbBoom/OrbVoid): wait `start`, ignite `fuse`,
    // then burst pulses until `burst` ticks elapse.
    start: u32,
    burst: u32,
    // Scent: the one parasite host tagged by SCENT_HOST_TAG (0 until selected).
    host_id: u32,
    // Lifetime in ticks when the spawner recovered one (waves); 0 keeps the
    // per-kind constant.
    life_ticks: u64,
    // Biomass: the parasite it hatches (EntityBiomass.setParasite).
    payload: &'static str,
}
static LAUNCHED_PROJECTILES: OnceLock<Mutex<HashMap<u32, LaunchedProjectile>>> = OnceLock::new();
static LAST_RANGED_TICK: OnceLock<Mutex<HashMap<u32, u64>>> = OnceLock::new();
fn launched_projectiles() -> &'static Mutex<HashMap<u32, LaunchedProjectile>> {
    LAUNCHED_PROJECTILES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn last_ranged_ticks() -> &'static Mutex<HashMap<u32, u64>> {
    LAST_RANGED_TICK.get_or_init(|| Mutex::new(HashMap::new()))
}
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
// Non-living records with no goals (SRP_UNRECOVERED). Each maps to a CFR class, not a goal list.
enum SrpProjectile {
    Other,
    Biomass,
    Bomb,
    CloudToxic,
    Gore,
    Meteor,
    Nade,
    OrbBoom,
    OrbScary,
    OrbVoid,
    Remain,
    Scent,
    Wave,
    WaveShock,
}

fn projectile_kind(id: &str) -> SrpProjectile {
    match id.rsplit(':').next().unwrap_or(id) {
        "biomass" => SrpProjectile::Biomass,
        "bomb" => SrpProjectile::Bomb,
        "cloudtoxic" => SrpProjectile::CloudToxic,
        "gore" => SrpProjectile::Gore,
        "meteor" => SrpProjectile::Meteor,
        "nade" => SrpProjectile::Nade,
        "wave" => SrpProjectile::Wave,
        "waveshock" => SrpProjectile::WaveShock,
        "orbboom" => SrpProjectile::OrbBoom,
        "orbscary" => SrpProjectile::OrbScary,
        "orbvoid" => SrpProjectile::OrbVoid,
        "remain" => SrpProjectile::Remain,
        "scent" => SrpProjectile::Scent,
        _ => SrpProjectile::Other,
    }
}

/// (wait, burst) for the orb lifecycle; `fuse` (ignition) is 7 for all three.
/// EntityOrbScary.java:109-240, EntityOrbBoom.java:107-212, EntityOrbVoid.java:141-275.
/// (wait, ignite, burst) for the orb lifecycle. Start/ignite come from the
/// owner's EntityP* tier (EntityPPrimitive.java:98-101, EntityPAdapted.java:84-87,
/// EntityPFocused.java:46-49, EntityPDerived.java:46-49, EntityPPure.java:107-110,
/// EntityPPreeminent.java:101-104); burst from the orb class.
fn orb_lifecycle(kind: SrpProjectile, owner_kind: &str) -> (u32, u32, u32) {
    let (start, ignite) = if owner_kind == "srp_core:kirin" {
        // EntityKirin.java:464: new EntityOrbVoid(world, this, 8, 80, true);
        // the constructor is (world, owner, fuse, waitStart, stayPY), so the
        // orb waits 80 ticks and then ignites for 8.
        (80, 8)
    } else {
        match srp_tiers::category_for(owner_kind) {
            Some("EntityPPrimitive") => (11, 30),
            Some("EntityPAdapted") => (16, 15),
            Some("EntityPFocused") | Some("EntityPDerived") | Some("EntityPPreeminent") => (13, 15),
            Some("EntityPPure") => (23, 5),
            _ => (40, 7),
        }
    };
    let burst = match kind {
        SrpProjectile::OrbScary => 45,
        SrpProjectile::OrbBoom => 5,
        SrpProjectile::OrbVoid => 90,
        _ => 0,
    };
    (start, ignite, burst)
}

fn projectile_tuning(kind: &str, projectile: &str) -> ProjectileTuning {
    let owner = kind.rsplit(':').next().unwrap_or(kind);
    let declared = SRP_PROJECTILE_TUNING
        .iter()
        .find(|(id, _)| *id == owner)
        .or_else(|| {
            SRP_PROJECTILE_TUNING
                .iter()
                .find(|(id, _)| *id == projectile)
        })
        .map_or(DEFAULT_TUNING, |(_, tuning)| *tuning);
    let mut tuned = declared;
    match projectile_kind(projectile) {
        // EntityBomb.java:38-39,66: fuse 80, strength 4.
        SrpProjectile::Bomb => {
            tuned.fuse = BOMB_TUNING.fuse;
            tuned.blast = BOMB_TUNING.blast;
            tuned.damage_scale = BOMB_TUNING.damage_scale;
        }
        // EntityOrbScary.java:182-193 / EntityOrbBoom.java:146-158: fuse from the owner.
        SrpProjectile::OrbScary | SrpProjectile::OrbBoom => {
            tuned.fuse = ORB_TUNING.fuse;
            tuned.blast = ORB_TUNING.blast;
            tuned.damage_scale = ORB_TUNING.damage_scale;
        }
        // EntityKirin.java:464: new EntityOrbVoid(world, this, 8, 80, true).
        SrpProjectile::OrbVoid => {
            tuned.fuse = 8;
            tuned.blast = ORB_TUNING.blast;
            tuned.damage_scale = ORB_TUNING.damage_scale;
        }
        // EntityToxicCloud.java:66,156: 5 ticks wait + 60 ticks duration.
        SrpProjectile::CloudToxic => {
            tuned.fuse = 65;
            tuned.blast = 4.0;
            tuned.damage_scale = 0.0;
        }
        // EntityGore.java:79-96,136-181: 200-tick cap, grounded landing.
        SrpProjectile::Gore => {
            tuned.fuse = 200;
            tuned.blast = 0.0;
            tuned.damage_scale = 0.0;
        }
        // EntityMeteor.java:109-135: 1200-tick cap, y<=0 impact.
        SrpProjectile::Meteor => {
            tuned.fuse = u32::MAX;
            tuned.blast = 8.0;
            tuned.damage_scale = 0.0;
        }
        // EntityBiomass.java:185-195: 80 grounded ticks, applyCOTH every 10 ticks.
        SrpProjectile::Biomass => {
            tuned.fuse = u32::MAX;
            tuned.blast = 0.0;
            tuned.damage_scale = 0.0;
        }
        // EntityParasiticScent.java:115,142: 600-tick life.
        SrpProjectile::Scent => {
            tuned.fuse = 600;
            tuned.blast = 0.0;
            tuned.damage_scale = 0.0;
        }
        // EntityRemain.java:45-59: growth counter; DEBAR is 400 ticks on resurrection.
        SrpProjectile::Remain => {
            tuned.fuse = 400;
            tuned.blast = 0.0;
            tuned.damage_scale = 0.0;
        }
        // EntityNade.java:55-58: fuse 3, start 10; ticks > 3 repeat the burst.
        SrpProjectile::Nade => {
            tuned.fuse = u32::MAX;
            tuned.blast = 0.0;
            tuned.damage_scale = 1.0;
        }
        // EntityHost.java:536-540 / EntityShyco.java:398: 60 / 12*20 tick lifetimes.
        SrpProjectile::Wave => {
            tuned.fuse = WAVE_LIFE_TICKS as u32;
            tuned.blast = 0.0;
            tuned.damage_scale = 0.3;
        }
        SrpProjectile::WaveShock => {
            tuned.fuse = WAVE_SHOCK_LIFE_TICKS as u32;
            tuned.blast = 0.0;
            tuned.damage_scale = 0.3;
        }
        SrpProjectile::Other => {}
    }
    tuned
}
// Commander-driven spawn for the ten typed projectiles. The owner is the nearest
// SRP entity (falling back to the first player) so the reference "exclude the
// owner and its own kind" damage rule has a real source.
fn spawn_srp_projectile(
    host: &mut dyn ServerHost,
    id: &str,
    at: [f64; 3],
    dim: &str,
) -> Option<u32> {
    let behavior = projectile_kind(id);
    if behavior == SrpProjectile::Other {
        return None;
    }
    let plain = id.rsplit(':').next().unwrap_or(id);
    let eid = host.summon(dim, &format!("srp_core:{plain}"), at, Compound::new())?;
    let entity = host.entity(eid)?;
    let tuning = projectile_tuning("", plain);
    let mut owner = host
        .players()
        .server_players()
        .first()
        .map(|p| p.entity().id());
    let mut target = [at[0], at[1], at[2] + 32.0];
    if let Some(level) = host.level(dim) {
        for affected in entities_near(host, level, at, 32.0) {
            let kind = kind_str(host as &dyn Host, affected);
            let Some(other_at) = affected.position(host as &dyn Host) else {
                continue;
            };
            if kind.starts_with("srp_core:") {
                if owner.is_none() {
                    owner = Some(affected.id());
                }
            } else if other_at[0] != at[0] || other_at[2] != at[2] {
                target = other_at;
            }
        }
    }
    let owner_id = owner.unwrap_or(eid);
    let owner_kind = host
        .entity(owner_id)
        .map(|e| kind_str(host as &dyn Host, e))
        .unwrap_or_default();
    let (orb_start, orb_ignite, orb_burst) = orb_lifecycle(behavior, &owner_kind);
    if matches!(
        behavior,
        SrpProjectile::OrbBoom | SrpProjectile::OrbScary | SrpProjectile::OrbVoid
    ) {
        if let Some(level) = host.level(dim) {
            play_sound_at(
                host,
                level,
                at,
                "srp_core:orb.attack.summon",
                SoundSource::Hostile,
                1.0,
                1.0,
            );
        }
    }
    let (vel, accel) = launch_motion(behavior, TICK.load(Ordering::Relaxed), owner_id, at, target);
    if let Some(projectile) = host.projectile(entity) {
        report_bool(
            "projectile.set_base_damage",
            projectile.set_base_damage(host, tuning.blast as f64),
        );
    }
    if vel != [0.0; 3] {
        report_bool(
            "entity.set_velocity(launch)",
            entity.set_velocity(host, vel),
        );
    }
    if let Ok(mut state) = launched_projectiles().lock() {
        state.insert(
            eid,
            LaunchedProjectile {
                spawned_tick: TICK.load(Ordering::Relaxed),
                owner: owner_id,
                // EntityParasiticScent.java:45,140-143: dangerToUs starts at 100.
                fuse: if behavior == SrpProjectile::Scent {
                    SCENT_DANGER_LIMIT as u32
                } else if matches!(
                    behavior,
                    SrpProjectile::OrbBoom | SrpProjectile::OrbScary | SrpProjectile::OrbVoid
                ) {
                    orb_ignite
                } else {
                    tuning.fuse
                },
                blast: tuning.blast,
                damage: if matches!(
                    behavior,
                    SrpProjectile::OrbBoom | SrpProjectile::OrbScary | SrpProjectile::OrbVoid
                ) {
                    orb_damage_value(owner_minimum_damage(host, owner_id))
                } else if matches!(behavior, SrpProjectile::Wave | SrpProjectile::WaveShock) {
                    // EntityHost.java:539 / EntityShyco.java:398: setDamages(owner damage * 0.3, ...).
                    (owner_minimum_damage(host, owner_id) * 0.3).max(0.1)
                } else {
                    tuning.blast
                },
                kind: behavior,
                vel,
                accel,
                stage: if behavior == SrpProjectile::Gore {
                    1
                } else {
                    0
                },
                last_tick: 0,
                ground_ticks: 0,
                start: orb_start,
                burst: orb_burst,
                host_id: 0,
                life_ticks: 0,
                payload: "",
            },
        );
    }
    Some(eid)
}

fn command_dimension(host: &mut dyn ServerHost) -> String {
    host.players()
        .server_players()
        .first()
        .and_then(|p| p.dimension(host as &dyn Host).map(|d| d.to_string()))
        .unwrap_or_else(|| "minecraft:overworld".to_string())
}

fn command_origin(host: &mut dyn ServerHost) -> [f64; 3] {
    host.players()
        .server_players()
        .first()
        .and_then(|p| host.entity(p.entity().id()))
        .and_then(|e| e.position(host as &dyn Host))
        .unwrap_or([0.0, 64.0, 0.0])
}

fn command_int(event: &RunModCommandEvent<'_>, name: &str) -> Option<i32> {
    match event.command.argument(name)? {
        CommandArgumentValue::Integer(i) => Some(*i),
        CommandArgumentValue::Number(f) => Some(*f as i32),
        _ => None,
    }
}

fn projectile_due(now: u64, spawned: u64, fuse: u32) -> bool {
    fuse != u32::MAX && now.saturating_sub(spawned) >= fuse as u64
}
static LAST_ANNOUNCED_PHASE: AtomicI32 = AtomicI32::new(-1);
static TICK: AtomicU64 = AtomicU64::new(0);
static KILL_POINTS: AtomicI32 = AtomicI32::new(0);
/// `SRPWorldEntitySpawner.choiceNUMBER` (default 1): world-mode EP multiplier
/// and the only thing that bypasses the post-transition cooldown at 3
/// (SRPSaveData.java:765-781,805-808).
static EVOLUTION_CHOICE: AtomicI32 = AtomicI32::new(1);
static EVOLUTION_STATE: OnceLock<Mutex<HashMap<String, EvolutionState>>> = OnceLock::new();
static ORIGINS: OnceLock<Mutex<HashMap<String, Vec<Origin>>>> = OnceLock::new();
/// One worm body link. `following` is the predecessor's saved UUID
/// (EntityWymo.java:382-393); `pred_id` is its live entity id, resolved by the
/// server tick because UUID lookup is ServerHost-only. `number`/`tail` mirror
/// the NBT wormpart/wormtail fields (EntityWymo.java:260-278).
#[derive(Clone, Debug, PartialEq)]
struct WormBodyState {
    uuid: u128,
    following: u128,
    pred_id: u32,
    number: u8,
    tail: bool,
    can_f: bool,
    digging: bool,
    bodies_t: u32,
    kills: u32,
    dig_target: [i32; 3],
    /// movement-speed base the goal wants applied; -1.0 means no pending write.
    speed_to: f64,
}
impl WormBodyState {
    fn head(uuid: u128) -> Self {
        Self {
            uuid,
            following: 0,
            pred_id: 0,
            number: 0,
            tail: false,
            can_f: true,
            digging: false,
            bodies_t: 0,
            kills: 0,
            dig_target: [0; 3],
            speed_to: -1.0,
        }
    }
}
static WORM_BODIES: OnceLock<Mutex<HashMap<u32, WormBodyState>>> = OnceLock::new();
/// Records read from the state file, linked to live ids on the first server tick.
static WORM_PENDING: OnceLock<Mutex<Vec<WormBodyState>>> = OnceLock::new();
/// Guards against a freshly summoned body starting its own chain at its join.
static WORM_SPAWN_DEPTH: AtomicU32 = AtomicU32::new(0);

fn worm_bodies() -> &'static Mutex<HashMap<u32, WormBodyState>> {
    WORM_BODIES.get_or_init(|| Mutex::new(HashMap::new()))
}
fn worm_pending() -> &'static Mutex<Vec<WormBodyState>> {
    WORM_PENDING.get_or_init(|| Mutex::new(Vec::new()))
}

/// FollowBodies constructor rows: EntityWymo.java:124, EntityZaa.java:116,
/// EntityWymoAdapted.java:124, EntityZaaAdapted.java:116, EntityQuac.java:152.
/// adaptedKills = 30.0 (SRPConfig.java:167), body lengths from each
/// getBodyLength() (Wymo/Zaa 2, adapted/Quac 4).
fn follow_bodies_spec(
    key: &str,
) -> Option<(f64, f64, u32, f64, u32, usize, Option<&'static str>)> {
    match key {
        "pri_burrower" => Some((1.75, 0.26, 7, 30.0, 140, 2, Some("srp_core:ada_burrower"))),
        "pri_tozoon" => Some((1.7, 0.26, 10, 30.0, 200, 2, Some("srp_core:ada_tozoon"))),
        "ada_burrower" => Some((1.9, 0.32, 5, 10000.0, 80, 4, None)),
        "ada_tozoon" => Some((1.9, 0.32, 5, 10000.0, 140, 4, None)),
        "carrier_worm" => Some((1.9, 0.33, 7, 10000.0, 120, 4, None)),
        _ => None,
    }
}

fn worm_state_line(st: &WormBodyState) -> String {
    format!(
        "worm={:032x},{:032x},{},{},{},{},{},{}",
        st.uuid,
        st.following,
        st.number,
        if st.tail { 1 } else { 0 },
        if st.can_f { 1 } else { 0 },
        if st.digging { 1 } else { 0 },
        st.bodies_t,
        st.kills,
    )
}

fn parse_worm_state_line(line: &str) -> Option<WormBodyState> {
    let v = line.strip_prefix("worm=")?;
    let p: Vec<&str> = v.split(',').collect();
    if p.len() != 8 {
        return None;
    }
    let flag = |s: &str| match s.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    Some(WormBodyState {
        uuid: u128::from_str_radix(p[0].trim(), 16).ok()?,
        following: u128::from_str_radix(p[1].trim(), 16).ok()?,
        pred_id: 0,
        number: p[2].trim().parse::<u8>().ok()?,
        tail: flag(p[3])?,
        can_f: flag(p[4])?,
        digging: flag(p[5])?,
        bodies_t: p[6].trim().parse::<u32>().ok()?,
        kills: p[7].trim().parse::<u32>().ok()?,
        dig_target: [0; 3],
        speed_to: -1.0,
    })
}

fn worm_record_kill(killer: u32) {
    if let Ok(mut map) = worm_bodies().lock() {
        if let Some(st) = map.get_mut(&killer) {
            st.kills = st.kills.saturating_add(1);
        }
    }
}

static DECL_OK: AtomicI32 = AtomicI32::new(0);
static DECL_ERR: AtomicI32 = AtomicI32::new(0);
static NODES_PLACED: AtomicI32 = AtomicI32::new(0);
static SCENT_LEVEL: AtomicI32 = AtomicI32::new(0);
static STATE_LOADED: AtomicI32 = AtomicI32::new(0);
static DEMO_DONE: AtomicI32 = AtomicI32::new(0);
static ADAPT: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();

/// Per-dimension evolution record: the port of SRPSaveData's parallel
/// `dimEP*` lists (SRPSaveData.java:82-94, persisted at :354-560).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EvolutionState {
    phase: i32,
    points: i32,
    cooldown_until: u64,
    can_gain: bool,
    can_loss: bool,
    eiv_health: i32,
    eiv_area: i32,
    generation: i32,
    generation_time: i64,
}

impl Default for EvolutionState {
    fn default() -> Self {
        // SRPConfigSystems.java:475-476 (phase -1, points -300) and
        // SRPSaveData.java:338-342 (gain/loss enabled by default).
        Self {
            phase: -1,
            points: -300,
            cooldown_until: 0,
            can_gain: true,
            can_loss: true,
            eiv_health: 0,
            eiv_area: 0,
            generation: 0,
            generation_time: 0,
        }
    }
}

/// One Emerging Infestation Vector: an entry of SRPWorldData's origin
/// x/y/z/radius/health lists (SRPWorldData.java:42-51).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Origin {
    pos: [i32; 3],
    radius: i32,
    health: i32,
}

/// Per-entity COTH conversion key, the port of `srpcothimmunity` NBT
/// (ParasiteEventEntity.java:531-659). Horizon persists attachments in the
/// entity NBT under `horizon:attachments`.
static COTH_KEY_ATTACH: AttachmentType<i32> = AttachmentType {
    namespace: "srp_core",
    name: "coth_key",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |v| {
            let mut c = Compound::new();
            c.insert("key".into(), Tag::Int(*v));
            Ok(c)
        },
        decode: |c| match c.get(&"key".into()) {
            Some(Tag::Int(v)) => Ok(*v),
            _ => Err(mod_api::AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

#[derive(Clone, Debug, Default, PartialEq)]
struct AdaptationData {
    points: Vec<(String, u32)>,
    last_tick: u64,
}

/// EntityPMalleable's `resistanceS/I` + `damagetypecap` NBT, persisted as a
/// Horizon attachment (cached in ADAPT between flushes).
static ADAPTATION_ATTACH: AttachmentType<AdaptationData> = AttachmentType {
    namespace: "srp_core",
    name: "adaptation",
    default: AdaptationData::default,
    codec: Some(AttachmentCodec {
        encode: |v| {
            let mut c = Compound::new();
            let points = v
                .points
                .iter()
                .map(|(k, n)| format!("{k}={n}"))
                .collect::<Vec<_>>()
                .join(";");
            c.insert("points".into(), Tag::String(points.as_str().into()));
            c.insert("last_tick".into(), Tag::Long(v.last_tick as i64));
            Ok(c)
        },
        decode: |c| {
            let mut out = AdaptationData::default();
            if let Some(Tag::String(s)) = c.get(&"points".into()) {
                for row in s.to_string_lossy().split(';').filter(|r| !r.is_empty()) {
                    if let Some((k, n)) = row.rsplit_once('=') {
                        if let Ok(n) = n.parse() {
                            out.points.push((k.to_string(), n));
                        }
                    }
                }
            }
            if let Some(Tag::Long(v)) = c.get(&"last_tick".into()) {
                out.last_tick = *v as u64;
            }
            Ok(out)
        },
    }),
    copy_on_death: false,
    sync: false,
};

#[derive(Clone, Debug, Default, PartialEq)]
struct HuntData {
    start: u64,
    count: u32,
}

/// HuntSeasonAdvancement's player counters (`srpHuntStart`/`srpHuntCount`).
static HUNT_ATTACH: AttachmentType<HuntData> = AttachmentType {
    namespace: "srp_core",
    name: "hunt",
    default: HuntData::default,
    codec: Some(AttachmentCodec {
        encode: |v| {
            let mut c = Compound::new();
            c.insert("start".into(), Tag::Long(v.start as i64));
            c.insert("count".into(), Tag::Int(v.count as i32));
            Ok(c)
        },
        decode: |c| match (c.get(&"start".into()), c.get(&"count".into())) {
            (Some(Tag::Long(s)), Some(Tag::Int(n))) => Ok(HuntData {
                start: *s as u64,
                count: *n as u32,
            }),
            _ => Err(mod_api::AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};

/// RupterKillMilestoneAdvancement's lifetime counter (`srpRupterKills`).
static RUPTER_ATTACH: AttachmentType<i32> = AttachmentType {
    namespace: "srp_core",
    name: "rupter_kills",
    default: || 0,
    codec: Some(AttachmentCodec {
        encode: |v| {
            let mut c = Compound::new();
            c.insert("kills".into(), Tag::Int(*v));
            Ok(c)
        },
        decode: |c| match c.get(&"kills".into()) {
            Some(Tag::Int(v)) => Ok(*v),
            _ => Err(mod_api::AttachmentError::Decode),
        },
    }),
    copy_on_death: false,
    sync: false,
};
static ADAPT_LAST: OnceLock<Mutex<HashMap<u32, u64>>> = OnceLock::new();
static ADAPT_KEYS: OnceLock<Mutex<HashMap<u32, HashSet<String>>>> = OnceLock::new();
static NODE_POS: OnceLock<Mutex<Vec<HeartNode>>> = OnceLock::new();
static NODE_OK: OnceLock<Mutex<Vec<bool>>> = OnceLock::new();
/// Storage cap for loaded records; creation is capped at `NODE_MAX_COUNT`.
const NODE_POS_CAP: usize = 64;
/// `SRPConfigWorld.maximumNumberNodes` (SRPConfigWorld.java:58).
const NODE_MAX_COUNT: usize = 20;
/// `SRPConfigWorld.minimumDistanceBetweenNodes` (SRPConfigWorld.java:59).
const NODE_MIN_DISTANCE: i64 = 10_000;
/// `timeNeedeToNodeTwo` / `timeNeedeToNodeThree` (SRPConfigWorld.java:85-86).
/// `timeNeedeToNodeOne` (8) is declared but `convertDayToAgeNode` never reads it.
const NODE_AGE_TWO_DAYS: i64 = 10;
const NODE_AGE_THREE_DAYS: i64 = 40;
/// `nodeRangeSpreadOne/Two/Three` (SRPConfigWorld.java:76-78).
const NODE_SPREAD_RADIUS: [i32; 3] = [200, 800, 4000];
/// `nodeRangeEffectsOne/Two/Three` (SRPConfigWorld.java:79-81).
const NODE_EFFECT_RADIUS: [i32; 3] = [400, 1600, 8000];
const BIOME_HEART_BLOCK: &str = "srp_core:biomeheart";
/// `SRPConfigWorld.biomeRegster` / `nodesActivated` defaults
/// (SRPConfigWorld.java:56-57); the port has no world config file.
const NODES_ACTIVATED: bool = true;
const BIOME_REGISTER: bool = true;
/// `SRPConfigWorld.venkrolNode` default (SRPConfigWorld.java:67).
const VENKROL_NODE: bool = true;
/// `SRPConfigSystems.evolutionNodeUnlock` (SRPConfigSystems.java:120).
const NODE_PHASE_UNLOCK: i32 = 11;
/// `SRPConfigSystems.deveNodesUse` (SRPConfigSystems.java:582). The port keeps
/// no development level, so this only documents the reference disjunction.
const DEVE_NODES_USE: i32 = 4;
/// `SRPConfigWorld.blackListedDimensionsNodes` default {0,1,-1}
/// (SRPConfigWorld.java:61), expressed as the port's dimension names.
const NODE_DIM_WHITELIST: [&str; 3] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
];
/// `SRPConfigWorld` colony defaults (SRPConfigWorld.java:137-149,167;
/// SRPConfigSystems.java:121,581).
const COLONIES_ACTIVATED: bool = true;
const DOD_COLONY: bool = true;
const COLONY_MAX_COUNT: usize = 20;
const COLONY_MIN_DISTANCE: i64 = 2000;
const COLONY_GRID: i32 = 26;
const COLONY_PHASE_UNLOCK: i32 = 11;
const DEVE_COLONIES_USE: i32 = 4;
const COLONY_DIM_WHITELIST: [&str; 3] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
];
/// `SRPConfig.BlockInfestedLimit` / `BlockInfestedLimitCD` (SRPConfig.java:68,70),
/// reset in SRPEventHandlerBus.java:1463-1468.
const BLOCK_INFESTED_LIMIT: i32 = 1000;
const BLOCK_INFESTED_LIMIT_CD: u64 = 300;
static BLOCK_INFESTED_COUNT: AtomicI32 = AtomicI32::new(0);
static BLOCK_INFESTED_COOLDOWN_START: AtomicU64 = AtomicU64::new(u64::MAX);
/// Last world day the heart records were aged to (`SRPWorldData.updateDays`).
static HEART_LAST_DAY: AtomicI64 = AtomicI64::new(i64::MIN);
static BLOCK_FAILS: OnceLock<Mutex<HashSet<(String, [i32; 3])>>> = OnceLock::new();
static EDIT_FAILS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static ATTR_FAILS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn state_path() -> &'static str {
    "srp_core_state.txt"
}

fn load_state() {
    if STATE_LOADED.swap(1, Ordering::Relaxed) == 1 {
        return;
    }
    let mut old_evo_points: Option<i32> = None;
    let mut old_evo_phase: Option<i32> = None;
    let mut overworld_from_dim = false;
    let mut loaded_origins: Vec<(String, Origin)> = Vec::new();
    if let Ok(txt) = std::fs::read_to_string(state_path()) {
        for line in txt.lines() {
            if let Some(v) = line.strip_prefix("kill_points=") {
                if let Ok(n) = v.trim().parse::<i32>() {
                    KILL_POINTS.store(n.clamp(0, 50000), Ordering::Relaxed);
                }
            }
            if let Some(v) = line.strip_prefix("nodes=") {
                if let Ok(n) = v.trim().parse::<i32>() {
                    let n = n.clamp(0, 8) as usize;
                    NODES_PLACED.store(n as i32, Ordering::Relaxed);
                    if let Ok(mut ok) = node_ok().lock() {
                        ok.clear();
                        ok.resize(n, true);
                    }
                }
            }
            if let Some(v) = line.strip_prefix("evo_points=") {
                if let Ok(n) = v.trim().parse::<i32>() {
                    // Old single-counter format: migrate into the overworld record.
                    old_evo_points = Some(n);
                }
            }
            if let Some(v) = line.strip_prefix("phase=") {
                if let Ok(n) = v.trim().parse::<i32>() {
                    old_evo_phase = Some(n);
                }
            }
            if line.starts_with("dim=") {
                if let Some((dim, mut st)) = parse_evolution_state_line(line) {
                    // `cooldown` is stored as remaining ticks (see evolution_state_line).
                    st.cooldown_until = st
                        .cooldown_until
                        .saturating_add(TICK.load(Ordering::Relaxed));
                    if dim == EVOLUTION_DEFAULT_DIM {
                        overworld_from_dim = true;
                    }
                    evolution_state_map()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(dim, st);
                }
            }
            if line.starts_with("origin=") {
                if let Some(entry) = parse_origin_state_line(line) {
                    loaded_origins.push(entry);
                }
            }
            if let Some(v) = line.strip_prefix("scent=") {
                if let Ok(n) = v.trim().parse::<i32>() {
                    SCENT_LEVEL.store(n.clamp(0, 10000), Ordering::Relaxed);
                }
            }
            if let Some(v) = line.strip_prefix("demo_done=") {
                if let Ok(n) = v.trim().parse::<i32>() {
                    DEMO_DONE.store(if n != 0 { 1 } else { 0 }, Ordering::Relaxed);
                }
            }
            if let Some(st) = line.strip_prefix("worm=").and_then(parse_worm_state_line) {
                worm_pending()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(st);
            }
            if line.starts_with("node=") || line.starts_with("heart=") {
                if let Some(node) = parse_node_state_line(line) {
                    push_node(node);
                }
            }
            if let Some(v) = line.strip_prefix("heart_day=") {
                if let Ok(day) = v.trim().parse::<i64>() {
                    HEART_LAST_DAY.store(day, Ordering::Relaxed);
                }
            }
            let state = natural_state();
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(v) = line.strip_prefix("world_seed=") {
                if let Ok(seed) = v.trim().parse::<i64>() {
                    guard.seed = seed;
                    guard.configured = true;
                }
            }
            if let Some(v) = line.strip_prefix("natural_region=") {
                let parts: Vec<i32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if parts.len() == 2 {
                    guard.evaluated.insert((parts[0], parts[1]));
                }
            }
            if let Some(v) = line.strip_prefix("natural_structure=") {
                let parts: Vec<&str> = v.split(',').collect();
                if parts.len() == 7 {
                    let nums: Vec<i32> = parts[1..]
                        .iter()
                        .filter_map(|x| x.trim().parse().ok())
                        .collect();
                    if nums.len() == 6 {
                        guard.placed.push(PlacedStructure {
                            id: parts[0].to_string(),
                            region: [nums[0], nums[1]],
                            origin: [nums[2], nums[3], nums[4]],
                            rot: nums[5] as u32,
                        });
                    }
                }
            }
        }
    }
    // `nodes=` in an old file is only a count; the records themselves are the
    // authority once any `node=`/`heart=` line was read.
    if let Ok(nodes) = node_positions().lock() {
        if !nodes.is_empty() {
            NODES_PLACED.store(nodes.len() as i32, Ordering::Relaxed);
        }
    }
    // Old single-counter files become the overworld record (SRPSaveData.java:82-94).
    if !overworld_from_dim && (old_evo_points.is_some() || old_evo_phase.is_some()) {
        let migrated = evolution_migrate_overworld(old_evo_points, old_evo_phase);
        evolution_state_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(EVOLUTION_DEFAULT_DIM.to_string(), migrated);
    }
    if !loaded_origins.is_empty() {
        let mut map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        for (dim, origin) in loaded_origins {
            map.entry(dim).or_default().push(origin);
        }
    }
}

fn save_state() {
    let kp = KILL_POINTS.load(Ordering::Relaxed);
    let now = TICK.load(Ordering::Relaxed);
    let scent = SCENT_LEVEL.load(Ordering::Relaxed);
    let demo_done = DEMO_DONE.load(Ordering::Relaxed);
    let nps = node_positions()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    // Per-dimension evolution records (SRPSaveData.java:82-94) plus the EIV
    // origin lists (SRPWorldData.java:42-51). Configured starts are always
    // written so a fresh save carries every reference dimension row.
    let mut dims: Vec<String> = {
        let map = evolution_state_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        map.keys().cloned().collect()
    };
    for d in evolution_configured_dims() {
        if !dims.iter().any(|x| x == d) {
            dims.push(d.to_string());
        }
    }
    dims.sort();
    let evo_lines: String = {
        let map = evolution_state_map()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        dims.iter()
            .map(|d| {
                let st = map
                    .get(d)
                    .copied()
                    .unwrap_or_else(|| evolution_configured_start(d));
                evolution_state_line(d, &st, now)
            })
            .collect()
    };
    let origin_lines: String = {
        let map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        let mut keys: Vec<&String> = map.keys().collect();
        keys.sort();
        let mut out = String::new();
        for key in keys {
            if let Some(list) = map.get(key) {
                for origin in list {
                    out.push_str(&origin_state_line(key, origin));
                }
            }
        }
        out
    };
    // New format: `heart=` records carry dimension/position/age/type/active.
    // `nodes=` stays as a count for older readers; `node=` lines still load.
    let mut out = format!(
        "kill_points={kp}
nodes={}
{evo_lines}scent={scent}
demo_done={demo_done}
",
        nps.len()
    );
    for n in nps.iter() {
        out.push_str(&node_state_line(n));
    }
    let last_day = HEART_LAST_DAY.load(Ordering::Relaxed);
    if last_day != i64::MIN {
        out.push_str(&format!("heart_day={last_day}\n"));
    }
    out.push_str(&origin_lines);
    let state = natural_state();
    let guard = state.lock().unwrap_or_else(|e| e.into_inner());
    if guard.configured {
        out.push_str(&format!("world_seed={}\n", guard.seed));
    }
    for &(rx, rz) in guard.evaluated.iter() {
        out.push_str(&format!("natural_region={rx},{rz}\n"));
    }
    for entry in guard.placed.iter() {
        out.push_str(&format!(
            "natural_structure={},{},{},{},{},{},{}\n",
            entry.id,
            entry.region[0],
            entry.region[1],
            entry.origin[0],
            entry.origin[1],
            entry.origin[2],
            entry.rot
        ));
    }
    drop(guard);
    {
        let mut rows: Vec<String> = Vec::new();
        if let Ok(map) = worm_bodies().lock() {
            let mut ids: Vec<u32> = map.keys().copied().collect();
            ids.sort_unstable();
            for id in ids {
                rows.push(worm_state_line(&map[&id]));
            }
        }
        if let Ok(pending) = worm_pending().lock() {
            rows.extend(pending.iter().map(worm_state_line));
        }
        rows.sort();
        for row in rows {
            out.push_str(&row);
            out.push('\n');
        }
    }
    let path = std::path::PathBuf::from(state_path());
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, &out).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

// ---- Deterministic mod-side natural structure placement -------------------
// The engine exposes structure templates read-only, so a region is materialised
// from the parsed NBT cells when a player first visits its 8x8-chunk area. The
// world seed, evaluated regions and placed structures persist in the mod state
// file; seed + region + chunk always pick the same id, site and rotation.
const NATURAL_REGION_SPAN: i32 = 8;
const NATURAL_SPACING: i32 = NATURAL_REGION_SPAN * 16;
const NATURAL_MIN_DISTANCE: i32 = 48;
const NATURAL_MAX_DISTANCE: i32 = 128;
const NATURAL_ATTEMPTS: u32 = 8;
const NATURAL_PLACED_CAP: usize = 256;
const NATURAL_EVALUATED_CAP: usize = 2048;
const NATURAL_IDS: &[&str] = &[
    "srp_core:harlequin_bush_00",
    "srp_core:harlequin_bush_01",
    "srp_core:harlequin_bush_02",
    "srp_core:harlequin_rock_01",
    "srp_core:harlequin_rock_02",
    "srp_core:harlequin_rock_03",
    "srp_core:harlequin_rock_04",
    "srp_core:harlequin_rock_05",
    "srp_core:harlequin_rock_06",
    "srp_core:harlequin_rock_07",
    "srp_core:harlequin_ruin_01",
    "srp_core:harlequin_ruin_02",
    "srp_core:harlequin_ruin_03",
    "srp_core:harlequin_tree_01",
    "srp_core:harlequin_tree_02",
    "srp_core:harlequin_tree_03",
    "srp_core:harlequin_tree_05",
    "srp_core:harlequin_tree_07",
    "srp_core:deadhead_tree_large_1",
    "srp_core:deadhead_tree_large_2",
    "srp_core:beckon_2x2_1",
    "srp_core:beckon_3x3_2",
    "srp_core:box",
    "srp_core:dh_village_well",
];
const NATURAL_DIRS: &[(i32, i32)] = &[
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

#[derive(Clone, PartialEq, Eq, Debug)]
struct PlacedStructure {
    id: String,
    region: [i32; 2],
    origin: [i32; 3],
    rot: u32,
}
struct NaturalState {
    seed: i64,
    configured: bool,
    evaluated: HashSet<(i32, i32)>,
    placed: Vec<PlacedStructure>,
}
static NATURAL_STATE: OnceLock<Mutex<NaturalState>> = OnceLock::new();
fn natural_state() -> &'static Mutex<NaturalState> {
    NATURAL_STATE.get_or_init(|| {
        Mutex::new(NaturalState {
            seed: 0,
            configured: false,
            evaluated: HashSet::new(),
            placed: Vec::new(),
        })
    })
}

fn natural_mix(mut h: u64) -> u64 {
    h = h.wrapping_add(0x9e3779b97f4a7c15);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d049bb133111eb);
    h ^ (h >> 31)
}
fn natural_key(seed: i64, rx: i32, rz: i32, salt: u64) -> u64 {
    let mut h = (seed as u64).wrapping_mul(0x9e3779b97f4a7c15);
    h ^= (rx as i64 as u64).wrapping_mul(0xd1b54a32d192ed03);
    h ^= (rz as i64 as u64).wrapping_mul(0xa0761d6478bd642f);
    natural_mix(h ^ salt.wrapping_mul(0xff51afd7ed558ccd))
}
fn natural_should_generate(seed: i64, rx: i32, rz: i32) -> bool {
    natural_key(seed, rx, rz, 0) % 3 != 0
}
fn natural_rotation(key: u64) -> u32 {
    ((key >> 11) & 3) as u32
}
fn natural_structure_id(key: u64) -> &'static str {
    NATURAL_IDS[((key >> 19) as usize) % NATURAL_IDS.len()]
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct NaturalCandidate {
    id: &'static str,
    rot: u32,
    origin: [i32; 3],
    size: [i32; 3],
}
/// Deterministic site in the 48-128 block annulus around a player chunk.
fn natural_candidate(seed: i64, chunk: [i32; 2], attempt: u32) -> Option<NaturalCandidate> {
    let key = natural_key(seed, chunk[0], chunk[1], attempt as u64 + 1);
    let dir = NATURAL_DIRS[(key & 7) as usize];
    let reach = 4 + ((key >> 3) & 3) as i32;
    let site = [chunk[0] + dir.0 * reach, chunk[1] + dir.1 * reach];
    let dx = (site[0] - chunk[0]) * 16;
    let dz = (site[1] - chunk[1]) * 16;
    let distance_sq = dx * dx + dz * dz;
    if distance_sq < NATURAL_MIN_DISTANCE * NATURAL_MIN_DISTANCE
        || distance_sq > NATURAL_MAX_DISTANCE * NATURAL_MAX_DISTANCE
    {
        return None;
    }
    let id = natural_structure_id(key);
    let def = find_structure(id)?;
    Some(NaturalCandidate {
        id,
        rot: natural_rotation(key),
        origin: [
            site[0] * 16 + 8 - def.size[0] / 2,
            0,
            site[1] * 16 + 8 - def.size[2] / 2,
        ],
        size: def.size,
    })
}
fn natural_spacing_ok(placed: &[PlacedStructure], origin: [i32; 3]) -> bool {
    placed.iter().all(|p| {
        (p.origin[0] - origin[0]).abs() >= NATURAL_SPACING
            || (p.origin[2] - origin[2]).abs() >= NATURAL_SPACING
    })
}
fn natural_air_like(name: &str) -> bool {
    name.ends_with(":air") || name.ends_with(":cave_air") || name.ends_with(":void_air")
}
fn natural_liquid(name: &str) -> bool {
    name.contains("water") || name.contains("lava")
}
fn natural_block_name(host: &dyn ServerHost, dim: &str, pos: [i32; 3]) -> Option<String> {
    let state = host.read_block_state(dim, pos)?;
    host.block_state_string(state)
}
fn natural_biome_ok(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> bool {
    // Reference generation is surface-biome gated; no SRP-specific biome table
    // survives in the recovered data, so only aquatic/void surfaces are excluded.
    match level.biome_at(host, pos) {
        None => true,
        Some(biome) => {
            let lower = biome.to_ascii_lowercase();
            ![
                "ocean",
                "river",
                "beach",
                "deep_dark",
                "the_void",
                "nether",
                "the_end",
            ]
            .iter()
            .any(|part| lower.contains(part))
        }
    }
}
enum SiteCheck {
    Ready(i32),
    Unloaded,
    Rejected,
}
fn natural_surface(
    host: &mut dyn ServerHost,
    dim: &str,
    x: i32,
    z: i32,
    top: i32,
    bottom: i32,
) -> SiteCheck {
    for y in (bottom..=top).rev() {
        let Some(name) = natural_block_name(host, dim, [x, y, z]) else {
            return SiteCheck::Unloaded;
        };
        if natural_air_like(&name) || natural_liquid(&name) {
            continue;
        }
        return SiteCheck::Ready(y + 1);
    }
    SiteCheck::Rejected
}
fn natural_check_site(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    dim: &str,
    candidate: &NaturalCandidate,
) -> SiteCheck {
    let rotated = candidate.rot % 2 == 1;
    let width = if rotated {
        candidate.size[2]
    } else {
        candidate.size[0]
    };
    let depth = if rotated {
        candidate.size[0]
    } else {
        candidate.size[2]
    };
    let origin = candidate.origin;
    for dx in [0, width - 1] {
        for dz in [0, depth - 1] {
            if !level.is_loaded(host, [origin[0] + dx, 64, origin[2] + dz]) {
                return SiteCheck::Unloaded;
            }
        }
    }
    let (min_y, height) = level.height(host).unwrap_or((-64, 384));
    let max_y = min_y.saturating_add(height).saturating_sub(1);
    let top = (max_y - 2).min(200);
    let bottom = min_y.max(-64);
    let ground = match natural_surface(
        host,
        dim,
        origin[0] + width / 2,
        origin[2] + depth / 2,
        top,
        bottom,
    ) {
        SiteCheck::Ready(y) => y,
        other => return other,
    };
    if ground < min_y || ground + candidate.size[1] > max_y {
        return SiteCheck::Rejected;
    }
    if !natural_biome_ok(
        host as &dyn Host,
        level,
        [origin[0] + width / 2, ground, origin[2] + depth / 2],
    ) {
        return SiteCheck::Rejected;
    }
    // Occupied and liquid cells are skipped by the filtered palette writer.
    SiteCheck::Ready(ground)
}
enum NaturalAttempt {
    Placed(PlacedStructure),
    Rejected,
    Deferred,
}
fn natural_try_region(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    dim: &str,
    seed: i64,
    region: [i32; 2],
    chunk: [i32; 2],
) -> NaturalAttempt {
    let mut saw_unloaded = false;
    for attempt in 0..NATURAL_ATTEMPTS {
        let Some(mut candidate) = natural_candidate(seed, chunk, attempt) else {
            continue;
        };
        {
            let state = natural_state();
            let guard = state.lock().unwrap_or_else(|e| e.into_inner());
            if !natural_spacing_ok(&guard.placed, candidate.origin) {
                continue;
            }
        }
        match natural_check_site(host, level, dim, &candidate) {
            SiteCheck::Ready(ground) => {
                candidate.origin[1] = ground;
                let (written, failed) = place_structure_filtered(
                    host,
                    dim,
                    candidate.id,
                    candidate.origin,
                    candidate.rot,
                    true,
                );
                if written == 0 {
                    continue;
                }
                // Any cell that changed under us was air; a partial write is a
                // real structure (later cells may be protected terrain).
                let _ = failed;
                return NaturalAttempt::Placed(PlacedStructure {
                    id: candidate.id.to_string(),
                    region,
                    origin: candidate.origin,
                    rot: candidate.rot,
                });
            }
            SiteCheck::Unloaded => saw_unloaded = true,
            SiteCheck::Rejected => {}
        }
    }
    if saw_unloaded {
        NaturalAttempt::Deferred
    } else {
        NaturalAttempt::Rejected
    }
}
fn natural_tick(host: &mut dyn ServerHost, level: mod_api::LevelRef, tick: u64) {
    if tick % 20 != 0 {
        return;
    }
    // The mod API exposes the level seed. If a host ever withholds it, fold
    // the dimension id into a stable substitute so placement stays repeatable.
    let seed = level.seed(host).unwrap_or_else(|| {
        let name = level.dimension_id();
        let mut h = 0xcbf29ce484222325u64;
        for byte in name.bytes() {
            h = (h ^ byte as u64).wrapping_mul(0x100000001b3);
        }
        h as i64
    });
    {
        let state = natural_state();
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.configured || guard.seed != seed {
            guard.seed = seed;
            guard.configured = true;
            guard.evaluated.clear();
            guard.placed.clear();
            drop(guard);
            save_state();
            eprintln!("SRP: natural_structure index reset for seed={seed}");
        }
    }
    let players = host.players().server_players();
    let dim = "minecraft:overworld";
    let mut changed = false;
    for player in players {
        let Some(pos) = host
            .entity(player.entity().id())
            .and_then(|e| e.position(host as &dyn Host))
        else {
            continue;
        };
        let chunk = [(pos[0].floor() as i32) >> 4, (pos[2].floor() as i32) >> 4];
        let region = [chunk[0] >> 3, chunk[1] >> 3];
        // Evaluate the current region and its immediate neighbours: exploring
        // one new region brings the surrounding 3x3 area into view.
        for drx in -1..=1 {
            for drz in -1..=1 {
                let area = [region[0] + drx, region[1] + drz];
                let key = (area[0], area[1]);
                {
                    let state = natural_state();
                    let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.evaluated.contains(&key) {
                        continue;
                    }
                }
                let attempt = if natural_should_generate(seed, area[0], area[1]) {
                    natural_try_region(host, level, dim, seed, area, chunk)
                } else {
                    NaturalAttempt::Rejected
                };
                match attempt {
                    NaturalAttempt::Placed(entry) => {
                        eprintln!(
                            "SRP: natural_structure id={} at=({}, {}, {}) chunk=({}, {}) region=({}, {}) rot={}",
                            entry.id, entry.origin[0], entry.origin[1], entry.origin[2],
                            chunk[0], chunk[1], area[0], area[1], entry.rot
                        );
                        let state = natural_state();
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.placed.push(entry);
                        if guard.placed.len() > NATURAL_PLACED_CAP {
                            guard.placed.remove(0);
                        }
                        guard.evaluated.insert(key);
                        changed = true;
                    }
                    NaturalAttempt::Rejected => {
                        let state = natural_state();
                        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.evaluated.insert(key);
                        changed = true;
                    }
                    NaturalAttempt::Deferred => {}
                }
            }
        }
    }
    if changed {
        let state = natural_state();
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        while guard.evaluated.len() > NATURAL_EVALUATED_CAP {
            if let Some(key) = guard.evaluated.iter().next().copied() {
                guard.evaluated.remove(&key);
            }
        }
        drop(guard);
        save_state();
    }
}

#[derive(Default)]
struct Mod;

fn adapt_map() -> &'static Mutex<HashMap<String, u32>> {
    ADAPT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn adapt_last() -> &'static Mutex<HashMap<u32, u64>> {
    ADAPT_LAST.get_or_init(|| Mutex::new(HashMap::new()))
}

fn adapt_keys() -> &'static Mutex<HashMap<u32, HashSet<String>>> {
    ADAPT_KEYS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Load a persisted adaptation record into the in-memory cache.
fn load_adaptation(host: &mut dyn ServerHost, entity_id: u32) {
    let Ok(data) = ADAPTATION_ATTACH.get(&mut *host, Holder::Entity(entity_id)) else {
        return;
    };
    if data.points.is_empty() && data.last_tick == 0 {
        return;
    }
    if let Ok(mut map) = adapt_map().lock() {
        for (damage, points) in &data.points {
            map.insert(format!("{entity_id}\0{damage}"), *points);
        }
    }
    if let Ok(mut keys) = adapt_keys().lock() {
        let set = keys.entry(entity_id).or_default();
        for (damage, _) in &data.points {
            set.insert(damage.clone());
        }
    }
    if let Ok(mut last) = adapt_last().lock() {
        last.insert(entity_id, data.last_tick);
    }
}

/// Write the in-memory adaptation record for one entity back to its attachment.
fn flush_adaptation(host: &mut dyn ServerHost, entity_id: u32) {
    let prefix = format!("{entity_id}\0");
    let points: Vec<(String, u32)> = adapt_map()
        .lock()
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|d| (d.to_string(), *v)))
                .collect()
        })
        .unwrap_or_default();
    let last_tick = adapt_last()
        .lock()
        .ok()
        .and_then(|m| m.get(&entity_id).copied())
        .unwrap_or(0);
    if points.is_empty() {
        let _ = ADAPTATION_ATTACH.remove(&mut *host, Holder::Entity(entity_id));
    } else {
        let _ = ADAPTATION_ATTACH.set(
            &mut *host,
            Holder::Entity(entity_id),
            AdaptationData { points, last_tick },
        );
    }
}

fn forget_adaptation(entity_id: u32) {
    let prefix = format!("{entity_id}\0");
    if let Ok(mut map) = adapt_map().lock() {
        map.retain(|k, _| !k.starts_with(&prefix));
    }
    if let Ok(mut keys) = adapt_keys().lock() {
        keys.remove(&entity_id);
    }
    if let Ok(mut last) = adapt_last().lock() {
        last.remove(&entity_id);
    }
}

fn forget_entity_runtime_state(entity_id: u32) {
    if let Some(m) = HURT_BY.get() {
        if let Ok(mut map) = m.lock() {
            map.remove(&entity_id);
            map.retain(|_, attacker| *attacker != entity_id);
        }
    }
    if let Some(m) = LAUNCHED_PROJECTILES.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = LAST_RANGED_TICK.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = SWELL.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = LEAP.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = SPECIAL.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = SUMMON_CHILDREN.get() {
        if let Ok(mut map) = m.lock() {
            map.remove(&entity_id);
            for children in map.values_mut() {
                children.retain(|(child, _)| *child != entity_id);
            }
            map.retain(|_, children| !children.is_empty());
        }
    }
    if let Some(m) = KIRIN_PENDING.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = PULL_STATES.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = PARASITE_STATUS.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = ATTACK_COOLDOWN_ANI.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = BECKON_CA.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = SUMMON_LIFE.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = NEXUS_SIV.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = DISPATCHER_RT.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = DOD_TEN.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = DOD_SIV_PLACE.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = LESH_TIMES.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = WORM_BODIES.get() {
        if let Ok(mut map) = m.lock() {
            map.remove(&entity_id);
            for st in map.values_mut() {
                if st.pred_id == entity_id {
                    st.pred_id = 0;
                    st.following = 0;
                }
            }
        }
    }
    if let Some(m) = SCENT_HOST_BUFF.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = SCENT_ACTIVE.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = PARASITE_LEADER.get() {
        if let Ok(mut map) = m.lock() {
            map.remove(&entity_id);
            map.retain(|_, leader| *leader != entity_id);
        }
    }
    if let Some(m) = BECKON_POINTS.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = NEXUS_GROW.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = NEXUS_TRACKED.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    if let Some(m) = COTH_WATCH.get() {
        if let Ok(mut map) = m.lock() { map.remove(&entity_id); }
    }
    // NEXUS_BARS is cleaned by update_nexus_bars() so the boss bar is removed from host.
}

fn id(s: &str) -> Option<Identifier> {
    Identifier::parse(s).ok()
}

fn overworld_day(host: &dyn Host) -> i64 {
    let Some(level) = host.level("minecraft:overworld") else {
        return 0;
    };
    (level.day_time(host).unwrap_or(0) / 24000).max(0)
}

/// Reference SRPSystem.EvolutionPhaseThresholds: EP>800/1600/5000/30000/200000/5e6/2.5e7/5e8/1e9/1.8e9.
const PHASE_THRESHOLDS: [i64; 10] = [
    800,
    1_600,
    5_000,
    30_000,
    200_000,
    5_000_000,
    25_000_000,
    500_000_000,
    1_000_000_000,
    1_800_000_000,
];

fn phase_from_points(ep: i64) -> i32 {
    // Phase -1 is the pre-emergence state (SRPConfigSystems.java:475).
    if ep < 0 {
        return -1;
    }
    PHASE_THRESHOLDS.iter().filter(|t| ep > **t).count() as i32
}

/// Lowest EP that still keeps `phase` (advance is strict `>`).
#[allow(dead_code)]
fn phase_min_points(phase: i32) -> i64 {
    if phase <= 0 {
        i64::MIN
    } else {
        PHASE_THRESHOLDS[(phase - 1) as usize] + 1
    }
}

fn evolution_state_map() -> &'static Mutex<HashMap<String, EvolutionState>> {
    EVOLUTION_STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn origins_map() -> &'static Mutex<HashMap<String, Vec<Origin>>> {
    ORIGINS.get_or_init(|| Mutex::new(HashMap::new()))
}

const EVOLUTION_DEFAULT_DIM: &str = "minecraft:overworld";

/// `SRPConfigSystems.evolutionDimStart` (SRPConfigSystems.java:152) is
/// `-1;-1;50`, `0;0;0`, `1;-1;100`, `270;-1;300` in reference dimension ids.
/// A phase -1 dimension starts at `-points` (SRPSaveData.java:298-312), so the
/// values below are negated. `dim:270` has no named dimension in the port; it is
/// kept so the configured row persists, but no host call maps to it.
fn evolution_configured_start(dim: &str) -> EvolutionState {
    let (phase, points) = match dim {
        "minecraft:the_nether" => (-1, -50), // reference dim -1
        "minecraft:overworld" => (0, 0),     // reference dim 0
        "minecraft:the_end" => (-1, -100),   // reference dim 1
        "dim:270" => (-1, -300),             // reference dim 270
        _ => return EvolutionState::default(),
    };
    let mut st = EvolutionState::default();
    st.phase = phase;
    st.points = points;
    // SRPSaveData.java:303-307: phase -2 disables both directions.
    if phase == -2 {
        st.can_gain = false;
        st.can_loss = false;
    }
    st
}

/// The configured dimension ids, used so a save always writes every start row.
fn evolution_configured_dims() -> [&'static str; 4] {
    [
        "minecraft:overworld",
        "minecraft:the_nether",
        "minecraft:the_end",
        "dim:270",
    ]
}

fn evolution_state(dim: &str) -> EvolutionState {
    let map = evolution_state_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.get(dim)
        .copied()
        .unwrap_or_else(|| evolution_configured_start(dim))
}

fn evolution_update<R>(dim: &str, f: impl FnOnce(&mut EvolutionState) -> R) -> R {
    let mut map = evolution_state_map()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let st = map
        .entry(dim.to_string())
        .or_insert_with(|| evolution_configured_start(dim));
    f(st)
}

/// `SRPConfigSystems.generationTime1..5`.
static GENERATION_TIME: [i32; 5] = [25_000, 45_000, 72_000, 72_000, 72_000];
/// Phases a generation still advances in (`SRPConfigSystems.generationPhases1..5`).
static GENERATION_PHASES: [&[i32]; 5] = [
    &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
    &[3, 4, 5, 6, 7, 8, 9, 10],
    &[5, 6, 7, 8, 9, 10],
    &[7, 8, 9, 10],
    &[9, 10],
];
/// The 10 gene flags per generation (`SRPConfigSystems.generation*0..5`):
/// min damage, damage cap, look walls, sprinting, water leap, special moves,
/// adaptation, block search, residue, orb box.
static GENERATION_GENES: [[bool; 10]; 6] = [
    [false, false, false, false, false, false, false, false, false, false],
    [false, false, false, false, false, false, false, false, false, false],
    [true, false, false, true, false, false, false, false, false, false],
    [true, true, false, true, true, false, true, false, false, false],
    [true, true, true, true, true, true, true, false, true, false],
    [true, true, true, true, true, true, true, true, true, true],
];

fn generation_phase_needed(generation: i32, phase: i32) -> bool {
    GENERATION_PHASES
        .get(generation.max(0) as usize)
        .is_some_and(|phases| phases.contains(&phase))
}

/// `SRPSaveData.getGenerationNeededTime`: the generation's configured time,
/// times the 1.5 phase penalty when the phase is not accepted.
fn generation_needed_time(generation: i32, phase: i32) -> i64 {
    let base = GENERATION_TIME
        .get(generation.max(0) as usize)
        .copied()
        .unwrap_or(0) as f32;
    let needed = if generation_phase_needed(generation, phase) {
        base
    } else {
        base * 1.5
    };
    needed as i64
}

/// `SRPSaveData.checkGeneration`: strictly past the needed time advances one
/// generation and resets the timer to the world time.
fn check_generation(st: &mut EvolutionState, game_time: i64) -> bool {
    if st.generation >= 5 {
        return false;
    }
    let timer = game_time - st.generation_time;
    if timer <= generation_needed_time(st.generation, st.phase) {
        return false;
    }
    st.generation += 1;
    st.generation_time = game_time;
    true
}

/// `getGeneMod(id)` for a dimension's current generation (6-9 are the
/// `EntityPMalleable` extension).
fn generation_gene(dim: &str, id: usize) -> bool {
    let st = evolution_state(dim);
    GENERATION_GENES
        .get(st.generation.max(0) as usize)
        .and_then(|genes| genes.get(id))
        .copied()
        .unwrap_or(false)
}

fn advance_generations(host: &dyn Host) {
    for dim in evolution_configured_dims() {
        let Some(level) = host.level(dim) else {
            continue;
        };
        let Some(now) = level.game_time(host) else {
            continue;
        };
        evolution_update(dim, |st| check_generation(st, now));
    }
}

/// Dimension a host-only call belongs to. The Host surface has no "current
/// dimension" accessor (`LevelsHost` only resolves a level by id), so this
/// defaults to the overworld; call sites that know their dimension use the
/// `_in_dim` helpers instead.

fn evolution_choice() -> i32 {
    EVOLUTION_CHOICE.load(Ordering::Relaxed)
}

fn phase_for_dim(dim: &str) -> i32 {
    evolution_state(dim).phase
}

/// Phase is state, not a pure function of EP (SRPSaveData.java:82-94); this
/// host-only path has no dimension, so it reads the overworld record.
fn phase_for_world(_host: &dyn Host) -> i32 {
    phase_for_dim(EVOLUTION_DEFAULT_DIM)
}

/// Legacy name kept for call sites; now EP-driven.
fn phase_from_day(_day: i64) -> i32 {
    phase_for_world_via_points()
}

fn phase_for_world_via_points() -> i32 {
    phase_for_dim(EVOLUTION_DEFAULT_DIM)
}

/// `phaseDelayTicksN` in seconds (SRPConfigSystems.java:202-471), used as
/// `phaseDelayTicksN * 20` ticks after a phase change (SRPSaveData.java:857-891).
fn phase_delay_seconds(phase: i32) -> i32 {
    match phase {
        1 => 4000,
        2 => 4800,
        3 => 4700,
        4 => 4500,
        5 => 4200,
        6 => 3800,
        7 => 3700,
        8 => 3700,
        9 => 3800,
        10 => 6000,
        _ => 0,
    }
}

/// `SRPCommandEvolution.getNeededPoints` (SRPCommandEvolution.java:373-407).
fn needed_points(phase: i32) -> i32 {
    match phase {
        1..=10 => PHASE_THRESHOLDS[(phase - 1) as usize] as i32,
        _ => 0,
    }
}

/// `SRPCommandEvolution.getVectorPointCap` (SRPCommandEvolution.java:409-446).
fn phase_vector_point_cap(phase: i32) -> i32 {
    match phase {
        -1 => 50, // phaseVectorPointCapZero / 2
        0 => 100,
        1 => 200,
        2 => 600,
        3 => 3500,
        4 => 25_000,
        5 => 500_000,
        6 => 3_000_000,
        7 => 50_000_000,
        8 => 100_000_000,
        9 => 150_000_000,
        _ => i32::MAX, // phase 10 falls through the reference switch
    }
}

/// EIV cap per phase, `phaseOriginN` (SRPConfigSystems.java:160-445).
fn phase_origin_cap(phase: i32) -> i32 {
    match phase {
        -1 => 1,
        0 => 1,
        1 => 2,
        2 => 2,
        3 => 3,
        4 => 3,
        5 => 4,
        6 => 4,
        7 => 4,
        8 => 5,
        9 => 5,
        10 => 5,
        _ => 0, // phase -2: no origins (SRPWorldData.java:467-468)
    }
}

fn phase_origin_size_bonus(phase: i32) -> f64 {
    match phase {
        1 => 0.005,
        2 => 0.01,
        3 => 0.02,
        4 => 0.05,
        5 => 0.1,
        6 => 0.2,
        7 => 0.3,
        8 => 0.4,
        9 => 0.5,
        10 => 0.65,
        _ => 0.0,
    }
}

fn phase_origin_health_bonus(phase: i32) -> f64 {
    match phase {
        1 => 0.01,
        2 => 0.02,
        3 => 0.05,
        4 => 0.1,
        5 => 0.2,
        6 => 0.3,
        7 => 0.4,
        8 => 0.5,
        9 => 0.6,
        10 => 0.7,
        _ => 0.0,
    }
}

/// SRPSaveData.checkKills (SRPSaveData.java:893-1018): the single phase
/// transition. Advance is a strict `>` over the next threshold, regression is
/// `>=` of the current phase's threshold, and a promotion re-runs the next
/// phase (upward cascade, :1013-1015). Phase -2 never changes.
fn evolution_check_kills(st: &mut EvolutionState, points: i32, now: u64) -> bool {
    let start = st.phase;
    let mut phase = st.phase;
    loop {
        let next = match phase {
            -2 => -2, // locked (:801-804)
            -1 => {
                if points > 0 {
                    0
                } else {
                    -1
                }
            }
            0 => {
                if points > PHASE_THRESHOLDS[0] as i32 {
                    1
                } else {
                    0
                }
            }
            n @ 1..=9 => {
                let n = n as usize;
                if points as i64 > PHASE_THRESHOLDS[n] {
                    (n + 1) as i32
                } else if points as i64 >= PHASE_THRESHOLDS[n - 1] {
                    n as i32
                } else {
                    (n - 1) as i32
                }
            }
            10 => {
                if points as i64 >= PHASE_THRESHOLDS[9] {
                    10
                } else {
                    9
                }
            }
            other => other,
        };
        let promoted = next > phase;
        phase = next;
        if !promoted {
            break;
        }
    }
    if phase == start {
        return false;
    }
    // setEvolutionPhase resets the timer on every change (:1030-1032); the
    // delay is the new phase's phaseDelayTicksN (:857-891).
    let delay = phase_delay_seconds(phase);
    st.cooldown_until = if delay > 0 {
        now.saturating_add(delay as u64 * 20)
    } else {
        0
    };
    st.phase = phase;
    true
}

/// The rejection gates of `setTotalKills`, in reference order
/// (SRPSaveData.java:791-808).
fn evolution_reject(
    st: &EvolutionState,
    delta: i32,
    choice: i32,
    now: u64,
) -> Option<&'static str> {
    if !st.can_gain && delta > 0 {
        return Some("GAIN_DISABLED");
    }
    if !st.can_loss && delta < 0 {
        return Some("LOSS_DISABLED");
    }
    if st.phase == -2 {
        return Some("PHASE_NEGATIVE_TWO");
    }
    if phase_delay_seconds(st.phase) != 0 && choice != 3 && now < st.cooldown_until {
        return Some("COOLDOWN");
    }
    None
}

/// One `setTotalKills` call (SRPSaveData.java:753-855) on a local record.
/// `difficulty_cap` is the world difficulty's per-award cap (:786-789),
/// skipped for sleep/EIV awards. `choice` is `SRPWorldEntitySpawner.choiceNUMBER`
/// (:765-781): 0 halves, 2 triples as sleep, 3 tenfolds as sleep and bypasses
/// the cooldown. The no-player multiplier (:783-785, default false) needs a
/// player list the `&dyn Host` surface does not expose; it is left out.
fn evolution_apply(
    st: &mut EvolutionState,
    delta: i32,
    can_change_phase: bool,
    is_from_sleep: bool,
    difficulty_cap: Option<i32>,
    choice: i32,
    now: u64,
) -> bool {
    let mut d = delta;
    let mut sleep = is_from_sleep;
    if d > 0 {
        match choice {
            0 => d = (d as f64 * 0.5) as i32,
            2 => {
                d = d.saturating_mul(3);
                sleep = true;
            }
            3 => {
                d = d.saturating_mul(10);
                sleep = true;
            }
            _ => {}
        }
    }
    if let Some(cap) = difficulty_cap {
        if !sleep && d > 0 {
            d = d.min(cap);
        }
    }
    if evolution_reject(st, d, choice, now).is_some() {
        return false;
    }
    if d < 0 && st.phase < 0 {
        // SRPSaveData.java:821-823: a loss below phase 0 is refused.
        return false;
    }
    let mut kills = st.points as i64 + d as i64;
    // The reference's overflow revert (:828-830) is unreachable in i64.
    if !can_change_phase && st.phase >= 0 {
        let lower = needed_points(st.phase) as i64;
        if kills < lower {
            kills = lower; // :831-833
        }
    }
    if kills < 0 && st.phase >= 0 {
        kills = 0; // :834-836
    }
    let kills = kills.clamp(i32::MIN as i64, EVOLUTION_POINT_CAP as i64) as i32; // :837-839
    evolution_check_kills(st, kills, now);
    st.points = kills;
    true
}

fn evolution_add_in_dim(
    dim: &str,
    delta: i32,
    can_change_phase: bool,
    is_from_sleep: bool,
    difficulty_cap: Option<i32>,
) -> bool {
    let now = TICK.load(Ordering::Relaxed);
    let choice = evolution_choice();
    evolution_update(dim, |st| {
        evolution_apply(
            st,
            delta,
            can_change_phase,
            is_from_sleep,
            difficulty_cap,
            choice,
            now,
        )
    })
}

/// Reference point cap: SRPConfigSystems.java:473 (2_100_000_000).
const EVOLUTION_POINT_CAP: i32 = 2_100_000_000;
const EVOLUTION_POINT_FLOOR: i32 = -1_000_000;

/// Apply EP delta with the reference difficulty cap for positive gains.

fn add_evolution_points_capped_in_dim(host: &dyn Host, dim: &str, delta: i32) {
    if delta == 0 {
        return;
    }
    let cap = difficulty_cap_gain(host);
    let _ = evolution_add_in_dim(dim, delta, true, false, Some(cap));
}

fn add_evolution_points(delta: i32) {
    // Uncapped internal helper (used for admin/compat); prefer add_evolution_points_capped.
    let _ = evolution_add_in_dim(EVOLUTION_DEFAULT_DIM, delta, true, false, None);
}

fn add_evolution_points_in_dim(dim: &str, delta: i32) {
    let _ = evolution_add_in_dim(dim, delta, true, false, None);
}

fn add_evolution_points_from_sleep(dim: &str, delta: i32) {
    // SRPEventHandlerBus.java:2168 passes isFromSleep=true (difficulty cap off).
    let _ = evolution_add_in_dim(dim, delta, true, true, None);
}

/// A death penalty never regresses the current phase
/// (EntityParasiteBase.java:1287-1289 passes `canChangePhase=false`).

fn add_evolution_points_no_regress_in_dim(dim: &str, delta: i32) {
    let _ = evolution_add_in_dim(dim, delta, false, false, None);
}

/// Direct set used by the admin command: stores the points and re-evaluates
/// the phase once (SRPSaveData.java:846-848 stores without checkKills, but the
/// port command has always reported the resulting phase).
fn evolution_set_points(dim: &str, points: i32) {
    let now = TICK.load(Ordering::Relaxed);
    evolution_update(dim, |st| {
        let points = points.clamp(i32::MIN, EVOLUTION_POINT_CAP);
        evolution_check_kills(st, points, now);
        st.points = points;
    });
}

/// SRPSaveData.setEvolutionPhase with `override=true` plus checkPhase
/// (SRPSaveData.java:1020-1101): set the phase, snap the points to the phase's
/// threshold, and restart the cooldown timer.
fn evolution_set_phase(dim: &str, phase: i32) {
    let now = TICK.load(Ordering::Relaxed);
    evolution_update(dim, |st| {
        st.phase = phase.clamp(-2, 10);
        st.points = match st.phase {
            0 => 0,
            n @ 1..=10 => needed_points(n),
            // setphase -2 first does setTotalKills(-200); checkPhase has no -2
            // case, and phase -1 snaps to -10 (SRPCommandEvolution.java:302-310;
            // SRPSaveData.java:1053-1055).
            -2 => -200,
            _ => -10,
        };
        st.cooldown_until = now.saturating_add(phase_delay_seconds(st.phase) as u64 * 20);
    });
}

/// One persisted dimension record. `cooldown` is written as remaining ticks
/// (not an absolute time) so it survives a server restart, where the port's
/// tick counter starts again at 0.
fn evolution_state_line(dim: &str, st: &EvolutionState, now: u64) -> String {
    format!(
        "dim={dim};phase={};points={};cooldown={};gain={};loss={};eiv_health={};eiv_area={};generation={};gen_time={}\n",
        st.phase,
        st.points,
        st.cooldown_until.saturating_sub(now),
        st.can_gain as i32,
        st.can_loss as i32,
        st.eiv_health,
        st.eiv_area,
        st.generation,
        st.generation_time
    )
}

fn parse_evolution_state_line(line: &str) -> Option<(String, EvolutionState)> {
    let mut dim: Option<String> = None;
    let mut st = EvolutionState::default();
    for part in line.split(';') {
        let (key, value) = part.split_once('=')?;
        let value = value.trim();
        match key.trim() {
            "dim" => dim = Some(value.to_string()),
            "phase" => st.phase = value.parse().ok()?,
            "points" => st.points = value.parse().ok()?,
            "cooldown" => st.cooldown_until = value.parse().ok()?,
            "gain" => st.can_gain = value != "0",
            "loss" => st.can_loss = value != "0",
            "eiv_health" => st.eiv_health = value.parse().ok()?,
            "eiv_area" => st.eiv_area = value.parse().ok()?,
            // Absent in records written before the generation model.
            "generation" => {
                if let Ok(v) = value.parse() {
                    st.generation = v;
                }
            }
            "gen_time" => {
                if let Ok(v) = value.parse() {
                    st.generation_time = v;
                }
            }
            _ => {}
        }
    }
    Some((dim?, st))
}

fn origin_state_line(dim: &str, o: &Origin) -> String {
    format!(
        "origin={dim};{};{};{};{};{}\n",
        o.pos[0], o.pos[1], o.pos[2], o.radius, o.health
    )
}

fn parse_origin_state_line(line: &str) -> Option<(String, Origin)> {
    let rest = line.strip_prefix("origin=")?;
    let parts: Vec<&str> = rest.split(';').collect();
    if parts.len() != 6 {
        return None;
    }
    Some((
        parts[0].to_string(),
        Origin {
            pos: [
                parts[1].parse().ok()?,
                parts[2].parse().ok()?,
                parts[3].parse().ok()?,
            ],
            radius: parts[4].parse().ok()?,
            health: parts[5].parse().ok()?,
        },
    ))
}

/// Migration for files written before the per-dimension format: the old
/// single `evo_points=` (and optional `phase=`) become the overworld record.
fn evolution_migrate_overworld(points: Option<i32>, phase: Option<i32>) -> EvolutionState {
    let mut st = evolution_configured_start(EVOLUTION_DEFAULT_DIM);
    if let Some(p) = points {
        // Reference cap: SRPConfigSystems.java:473 (2_100_000_000).
        st.points = p.clamp(EVOLUTION_POINT_FLOOR, EVOLUTION_POINT_CAP);
    }
    st.phase = phase.unwrap_or_else(|| phase_from_points(st.points as i64));
    st
}

// ---------------------------------------------------------------------------
// Emerging Infestation Vectors (EIV / "origin"), SRPWorldData.java:398-710.
// ---------------------------------------------------------------------------

/// SRPWorldData.canOriginBeMade (:471-479): a new origin must be farther than
/// `originMinimumDistance` (10000) from every existing one (inclusive reject).
fn origin_can_place(list: &[Origin], pos: [i32; 3]) -> bool {
    let min = 10_000i64;
    !list.iter().any(|o| {
        let dx = (o.pos[0] - pos[0]) as i64;
        let dy = (o.pos[1] - pos[1]) as i64;
        let dz = (o.pos[2] - pos[2]) as i64;
        dx * dx + dy * dy + dz * dz <= min * min
    })
}

/// SRPWorldData.nearestInfectionIndex (:556-573): is `pos` inside an origin?
fn origin_within(list: &[Origin], pos: [f64; 3]) -> bool {
    list.iter().any(|o| {
        let dx = pos[0] - o.pos[0] as f64;
        let dy = pos[1] - o.pos[1] as f64;
        let dz = pos[2] - o.pos[2] as f64;
        dx * dx + dy * dy + dz * dz <= (o.radius as f64) * (o.radius as f64)
    })
}

/// SRPWorldData.setEIVHealthToData (:593-601): origin totals feeding SRPSaveData.
fn origin_sum(list: &[Origin]) -> (i32, i32) {
    let mut health: i64 = 0;
    let mut area: i64 = 0;
    for o in list {
        health += o.health as i64;
        area += o.radius as i64;
    }
    (
        health.min(i32::MAX as i64) as i32,
        area.min(i32::MAX as i64) as i32,
    )
}

/// SRPWorldData.updateOriginValues (:575-591): one day of growth. The size is
/// reassigned before health is computed, so health grows from the new size.
/// SRPSaveData.addUpdateNumber (:644-649) repeats this on the aggregate with
/// the old size; the aggregate here is derived from the origin list, so that
/// mirror is not duplicated.
fn origin_grow(o: &mut Origin, phase: i32) {
    let size = (o.radius as f64 + o.radius as f64 * (1.35 + phase_origin_size_bonus(phase)))
        .min(200_000.0); // SRPConfigWorld.originRadiusCap (:178)
    let health = (o.health as f64 + size * (0.3 + phase_origin_health_bonus(phase)))
        .clamp(0.0, 2_000_000_000.0); // SRPConfigWorld.originHealthCap (:179)
    o.radius = size as i32;
    o.health = health as i32;
}

fn origin_sync_state(dim: &str, list: &[Origin]) {
    let (health, area) = origin_sum(list);
    evolution_update(dim, |st| {
        st.eiv_health = health;
        st.eiv_area = area;
    });
}

/// SRPWorldData.setOrigin (:398-424). Returns the reference code: 1 placed,
/// 2 placed during phase -1 (outbreak), 6 too close, 7 at cap, 10 duplicate.
fn origin_add(dim: &str, pos: [i32; 3], radius: i32, health: i32) -> i32 {
    let phase = phase_for_dim(dim);
    let cap = phase_origin_cap(phase);
    let (code, snapshot) = {
        let mut map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        let list = map.entry(dim.to_string()).or_default();
        if !origin_can_place(list, pos) {
            (6, None)
        } else if list.len() as i32 >= cap {
            (7, None)
        } else if list.iter().any(|o| o.pos == pos) {
            (10, None)
        } else {
            list.push(Origin {
                pos,
                radius,
                health,
            });
            (1, Some(list.clone()))
        }
    };
    if let Some(list) = snapshot {
        origin_sync_state(dim, &list);
    }
    if phase == -1 {
        // SRPWorldData.java:420-422: any placement in phase -1 is an outbreak.
        return 2;
    }
    code
}

/// A [0,1) deterministic stand-in for `world.rand.nextDouble()`.
fn unit01(tick: u64, owner: u32) -> f64 {
    let bits = tick
        .wrapping_mul(6364136223846793005)
        .wrapping_add(owner as u64 * 1442695040888963407);
    ((bits >> 11) as f64) / ((1u64 << 53) as f64)
}

/// EIVUtil.createRandomOrigin (EIVUtil.java:21-52) with SRPConfigWorld.java:174-198:
/// 1/10 chance (1/3 with no origin yet), 1000-10000 blocks from a random player.
fn origin_random_create(host: &mut dyn ServerHost, dim: &str) {
    let count = {
        let map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        map.get(dim).map_or(0, |l| l.len()) as u64
    };
    let denom = if count == 0 { 3 } else { 10 };
    let tick = TICK.load(Ordering::Relaxed);
    if unit01(tick, count as u32 ^ 0xE17) * denom as f64 >= 1.0 {
        return;
    }
    let players = host.players().server_players();
    let candidates: Vec<_> = players
        .iter()
        .filter(|p| {
            p.dimension(host as &dyn Host)
                .map(|d| d.to_string())
                .as_deref()
                == Some(dim)
        })
        .copied()
        .collect();
    if candidates.is_empty() {
        return;
    }
    let p = candidates[(tick as usize) % candidates.len()];
    let pid = p.entity().id();
    let Some(ent) = host.entity(pid) else {
        return;
    };
    let Some(ppos) = ent.position(host as &dyn Host) else {
        return;
    };
    let distance = 1000.0 + unit01(tick, pid) * (10_000.0 - 1000.0);
    let angle = unit_rand(tick, pid);
    let pos = [
        ppos[0] as i32 + (angle.cos() * distance).round() as i32,
        ppos[1] as i32 + 64, // EIVUtil.java:41 adds 64 to the player's y
        ppos[2] as i32 + (angle.sin() * distance).round() as i32,
    ];
    // SRPConfigWorld.originHealth / originRadius (:176-177).
    let _ = origin_add(dim, pos, 200, 350);
}

/// The daily origin update (SRPEventHandlerBus.java:1482-1490 with
/// SRPConfig.java:36): grow every origin, mirror its totals, award
/// `EIVHealth * 0.15` (0.01 at phase -1) as sleep-bypass EP capped by the
/// phase's vector cap (SRPSaveData.java:632-659), then try a random origin.
fn evolution_daily_tick(host: &mut dyn ServerHost) {
    let dims: Vec<String> = {
        let map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        map.keys().cloned().collect()
    };
    for dim in dims {
        let phase = phase_for_dim(&dim);
        let list = {
            let mut map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
            let Some(list) = map.get_mut(&dim) else {
                continue;
            };
            for o in list.iter_mut() {
                origin_grow(o, phase);
            }
            list.clone()
        };
        origin_sync_state(&dim, &list);
        let (health, _area) = origin_sum(&list);
        // SRPSaveData.java:653-656: factor 0.15, or 0.01 when phase == -1.
        let factor = if phase == -1 { 0.01 } else { 0.15 };
        let points = ((health as f64 * factor) as i32).min(phase_vector_point_cap(phase));
        if points != 0 {
            let _ = evolution_add_in_dim(&dim, points, true, true, None);
        }
    }
    let mut player_dims: Vec<String> = Vec::new();
    for p in host.players().server_players() {
        if let Some(d) = p.dimension(host as &dyn Host) {
            let d = d.to_string();
            if !player_dims.contains(&d) {
                player_dims.push(d);
            }
        }
    }
    for dim in player_dims {
        origin_random_create(host, &dim);
    }
}

/// A heart's spread radius counts like a colony for the spawn envelope
/// (SRPWorldParasiteSpawner.java:354-378 checks colonies as well as origins).
fn heart_within(dim: &str, pos: [f64; 3]) -> bool {
    let nodes = node_positions().lock().unwrap_or_else(|e| e.into_inner());
    nodes.iter().any(|n| {
        if n.dimension != dim {
            return false;
        }
        let r = node_spread_radius(node_age_tier(n.age_days)) as f64;
        let dx = pos[0] - n.pos[0] as f64;
        let dy = pos[1] - n.pos[1] as f64;
        let dz = pos[2] - n.pos[2] as f64;
        dx * dx + dy * dy + dz * dz <= r * r
    })
}

/// SRPWorldParasiteSpawner.isPosWithinOrigin (:441-453). The port has no
/// meteor trigger flag, so `!originsExist && !getTriggerMet()` is just
/// `!originsExist`; phase -1 additionally requires an EIV
/// (SRPSpawning.java:328-330).
fn origin_spawn_allowed(dim: &str, pos: [f64; 3], phase: i32) -> bool {
    let origins_exist = {
        let map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        map.get(dim).is_some_and(|l| !l.is_empty())
    };
    if phase == -1 {
        return origins_exist && {
            let map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
            map.get(dim).is_some_and(|l| origin_within(l, pos))
        };
    }
    if !origins_exist {
        return true;
    }
    let within = {
        let map = origins_map().lock().unwrap_or_else(|e| e.into_inner());
        map.get(dim).is_some_and(|l| origin_within(l, pos))
    };
    within || heart_within(dim, pos)
}

fn srp_spawn_category(path: &str) -> GeneralEntityCategory {
    // All SRP parasites are hostile; natural spawning uses the monster pass.
    // (Reference parasite biome uses MONSTER for all parasite entries except venkrol;
    // we have no venkrol natural-spawn entry.)
    let _ = path;
    GeneralEntityCategory::Misc
}

fn difficulty_id(host: &dyn Host) -> String {
    host.level("minecraft:overworld")
        .and_then(|l| l.difficulty(host))
        .unwrap_or("normal")
        .to_string()
}

fn difficulty_cap_gain(host: &dyn Host) -> i32 {
    // SRPSaveData.java:786-789: difficulty.id / 2 * evolutionPointCap(10)
    // -> Peaceful 0, Easy 0, Normal 10, Hard 10.
    match difficulty_id(host).as_str() {
        "peaceful" => 0,
        "easy" => 0,
        "normal" => 10,
        "hard" => 10,
        _ => 10,
    }
}

fn phase_name(phase: i32) -> &'static str {
    match phase {
        -2 => "Locked",
        -1 => "Outbreak",
        0 => "Dormant",
        1 => "Stirring",
        2 => "Emergence",
        3 => "Spread",
        4 => "Infestation",
        5 => "Dominance",
        6 => "Overrun",
        7 => "Cataclysm",
        8 => "Apocalypse",
        9 => "Extinction",
        _ => "Total Assimilation",
    }
}

// Reference has beckon_si..sv; beckon_siv is declared (goal table+SRP_DECLARED)
// but was never spawned. Stage V remains an explicit exception (unrecovered).
#[allow(dead_code)]
fn beckon_stage_for_phase(phase: i32) -> &'static str {
    match phase {
        6 => "srp_core:beckon_si",
        7 => "srp_core:beckon_sii",
        _ => "srp_core:beckon_siv", // phase>=8: highest declared, recovered stage
    }
}

fn coth_pressure_kind_for_phase(phase: i32) -> &'static str {
    match phase {
        2..=3 => "srp_core:pri_vermin",
        4..=5 => "srp_core:rupter",
        6..=7 => "srp_core:sim_human",
        _ => "srp_core:beckon_siv",
    }
}

/// Exact `COTHVictimParasite` table from SRPConfigSystems.java:89 (SRP 1.10.9).
/// Unmatched victims become `incompleteform_small/medium` in the reference
/// (ParasiteEventEntity.java:661-721); fallback via spawn_incompleteform.
fn coth_conversion_target(kind: &str) -> Option<&'static str> {
    match kind {
        "minecraft:pig" => Some("srp_core:sim_pig"),
        "minecraft:cow" => Some("srp_core:sim_cow"),
        "minecraft:sheep" => Some("srp_core:sim_sheep"),
        "minecraft:wolf" => Some("srp_core:sim_wolf"),
        "minecraft:horse" => Some("srp_core:sim_horse"),
        "minecraft:zombie" | "minecraft:husk" => Some("srp_core:sim_human"),
        "minecraft:zombie_villager" | "minecraft:villager" => Some("srp_core:sim_villager"),
        "minecraft:polar_bear" => Some("srp_core:sim_bear"),
        "minecraft:enderman" => Some("srp_core:sim_enderman"),
        "minecraft:squid" => Some("srp_core:sim_squid"),
        // Compatibility rows for the Wyrmsofnyrus mobs named in the reference table.
        "wyrmsofnyrus:creepedhumanoid" => Some("srp_core:sim_human"),
        "wyrmsofnyrus:creepedbiter" | "wyrmsofnyrus:minos" => Some("srp_core:sim_cow"),
        "wyrmsofnyrus:crawler" => Some("srp_core:sim_bigspider"),
        "wyrmsofnyrus:prime" => Some("srp_core:crux"),
        _ => None,
    }
}

/// PotionCOTH.effectCOTHextendDuration (:97-127) for a mob holder: refresh
/// COTH to 3600 with amp+1 capped at 2, award valueCOTH EP and step the key
/// from the dehiding phase. A key-0 holder loses COTH.
fn coth_extend(
    host: &mut dyn ServerHost,
    entity: mod_api::EntityRef,
    entity_id: u32,
    st: &CothWatch,
    amplifier: i32,
    duration: i32,
) {
    if duration >= 200 {
        return;
    }
    let holder = Holder::Entity(entity_id);
    let key = match COTH_KEY_ATTACH.get(&mut *host, holder) {
        Ok(key) => key,
        Err(_) => {
            // A tag missing on a loaded entity seeds like the join tag.
            let _ = COTH_KEY_ATTACH.set(&mut *host, holder, 1);
            1
        }
    };
    if key == 0 {
        if let (Some(living), Some(coth_key)) = (host.living(entity), COTH_KEY.get().copied()) {
            let _ = living.remove_effect(host, coth_key);
        }
        return;
    }
    apply_effect(host, entity, "srp_core:coth", 3600, (amplifier + 1).min(2));
    // PotionCOTH.java:110-114: valueCOTH (6 EP) per extension. The origin HP
    // write (originActivated) is not modelled yet.
    add_evolution_points_capped_in_dim(host, &st.dimension, 6);
    if phase_for_dim(&st.dimension) >= 9 {
        let _ = COTH_KEY_ATTACH.set(&mut *host, holder, key + 1);
    }
}

/// SRPEffectBase.InfectNearby (:123-134): COTH 4800/0 to every living entity
/// in the holder's box expanded by cothAura, skipping holders and repel.
fn coth_infect_nearby(host: &mut dyn ServerHost, source: mod_api::EntityRef, range: i32) {
    if range <= 0 {
        return;
    }
    let (Some(pos), Some(level)) = (
        source.position(host as &dyn Host),
        source.level(host as &dyn Host),
    ) else {
        return;
    };
    let range = range as f64;
    let nearby = level
        .entities_in(
            host as &dyn Host,
            [pos[0] - range, pos[1] - range, pos[2] - range],
            [pos[0] + 1.0 + range, pos[1] + 1.0 + range, pos[2] + 1.0 + range],
        )
        .unwrap_or_default();
    for mob in nearby {
        if mob.id() == source.id() {
            continue;
        }
        let Some(living) = host.living(mob) else {
            continue;
        };
        let has_coth = COTH_KEY
            .get()
            .is_some_and(|key| living.potion_affected(host, *key));
        let has_repel = host
            .effect_key("srp_core:repel")
            .is_some_and(|key| living.potion_affected(host, key));
        if has_coth || has_repel {
            continue;
        }
        apply_effect(host, mob, "srp_core:coth", 4800, 0);
    }
}

/// Per-entity COTH effect state, filled by the apply_effect_tick hook
/// (PotionCOTH.java:44-149). The pass below runs the write side (extension,
/// key steps, conversion) once per 20-tick flag.
#[derive(Clone)]
struct CothWatch {
    ticks: i32,
    last_seen: u64,
    health: f32,
    max_health: f32,
    is_player: bool,
    dimension: String,
}

static COTH_WATCH: OnceLock<Mutex<HashMap<u32, CothWatch>>> = OnceLock::new();

fn coth_watch() -> &'static Mutex<HashMap<u32, CothWatch>> {
    COTH_WATCH.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The write side of the reference COTH machine (PotionCOTH.java:44-149 +
/// ParasiteEventEntity.java:531-659), driven per watched holder: extension and
/// aura on the 20-tick flag, the player reset branch, then the conversion
/// body. Still approximated/missing: feral fallback at phase 7, dislo tiers,
/// generation HP scaling, COTH popping, hidden/unhide and the origin HP write.
fn tick_coth_assimilation(host: &mut dyn ServerHost, tick: u64) {
    let Some(coth_key) = COTH_KEY.get().copied() else {
        return;
    };
    let entries: Vec<(u32, CothWatch)> = match coth_watch().lock() {
        Ok(mut map) => {
            map.retain(|_, st| tick.saturating_sub(st.last_seen) <= 2);
            map.iter().map(|(id, st)| (*id, st.clone())).collect()
        }
        Err(_) => return,
    };
    let mut converted = 0i32;
    for (entity_id, st) in entries {
        // PotionCOTH.java:80-91: the machine runs on ticksExisted % 20 == 0.
        let tick_flag = st.ticks % 20 == 0;
        let Some(e) = host.entity(entity_id) else {
            continue;
        };
        let ks = kind_str(host as &dyn Host, e);
        if ks.is_empty() || ks.starts_with("srp_core:") {
            continue;
        }
        let Some(living) = host.living(e) else {
            continue;
        };
        let Some(effect) = living.effect(host, coth_key) else {
            continue;
        };
        let (duration, amplifier) = (effect.duration, effect.amplifier);
        if st.is_player || ks == "minecraft:player" {
            // PotionCOTH.java:99-103: players always get the 3600 reset.
            if duration < 200 {
                apply_effect(host, e, "srp_core:coth", 3600, (amplifier + 1).min(2));
            }
            continue;
        }
        if amplifier == 0 {
            // PotionCOTH.java:82-84: amp 0 extends on every tick.
            coth_extend(host, e, entity_id, &st, amplifier, duration);
            continue;
        }
        if tick_flag {
            // PotionCOTH.java:86-90: aura, then extension.
            coth_infect_nearby(host, e, 3);
            coth_extend(host, e, entity_id, &st, amplifier, duration);
        } else {
            continue;
        }
        if coth_immune(&ks) {
            let _ = living.remove_effect(host, coth_key);
            continue;
        }
        let holder = Holder::Entity(entity_id);
        let key = COTH_KEY_ATTACH
            .get(&mut *host, holder)
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        let _ = COTH_KEY_ATTACH.set(&mut *host, holder, key);
        // ParasiteEventEntity.java:550: nausea on every conversion step.
        apply_effect_flags(host, e, "minecraft:nausea", 100, 3, false, false);
        if key < 3 {
            continue;
        }
        if key >= 10 {
            apply_effect(host, e, "srp_core:repel", 600, 0);
        }
        let epos = e.position(host as &dyn Host);
        if let Some(target) = coth_conversion_target(&ks) {
            let Some(epos) = epos else {
                continue;
            };
            let _ = summon_srp(host, &st.dimension, target, epos);
            let _ = e.discard(host);
            coth_chain(host, epos, entity_id);
            converted += 1;
            if converted >= 6 {
                return;
            }
        } else if let Some(level) = e.level(host as &dyn Host) {
            spawn_incompleteform(host, e, level);
        }
        let _ = COTH_KEY_ATTACH.remove(&mut *host, Holder::Entity(entity_id));
    }
}
/// SRPConfigSystems.java:93-94: whole-mod entries (`wyrmsofnyrus`) and exact ids.
fn coth_immune(kind: &str) -> bool {
    const IMMUNE: &[&str] = &[
        "minecraft:villager_golem",
        "minecraft:vex",
        "minecraft:creeper",
        "minecraft:slime",
        "minecraft:blaze",
        "minecraft:guardian",
        "minecraft:elder_guardian",
        "minecraft:stray",
        "minecraft:skeleton",
        "minecraft:skeleton_horse",
        "minecraft:wither_skeleton",
        "minecraft:magma_cube",
        "minecraft:ghast",
        "minecraft:shulker",
        "minecraft:snowman",
        "minecraft:snow_golem",
        "wyrmsofnyrus",
        "srrevenants",
    ];
    let namespace = kind.split(':').next().unwrap_or(kind);
    IMMUNE
        .iter()
        .any(|entry| *entry == kind || (!entry.contains(':') && *entry == namespace))
}

/// ParasiteEventEntity.java:625-629: after a conversion, nearby COTH amp>1 mobs
/// with key 1 step to 2 in a 14-block box.
fn coth_chain(host: &mut dyn ServerHost, at: [f64; 3], exclude: u32) {
    let Some(level) = host.level("minecraft:overworld") else {
        return;
    };
    for other in entities_near(host, level, at, 14.0) {
        if other.id() == exclude || kind_str(host as &dyn Host, other).starts_with("srp_core:") {
            continue;
        }
        if effect_amplifier(host, other, "srp_core:coth").unwrap_or(0) <= 1 {
            continue;
        }
        let holder = Holder::Entity(other.id());
        if COTH_KEY_ATTACH.get(&mut *host, holder).unwrap_or(0) == 1 {
            let _ = COTH_KEY_ATTACH.set(&mut *host, holder, 2);
        }
    }
}

/// ParasiteEventEntity.spawnInsider (661-721): an unmapped COTH victim becomes
/// incompleteform_small/medium by entity area, capped at 10 nearby.
fn spawn_incompleteform(
    host: &mut dyn ServerHost,
    entity: mod_api::EntityRef,
    level: mod_api::LevelRef,
) {
    let Some(pos) = entity.position(host as &dyn Host) else {
        return;
    };
    let count = level
        .entities_in(
            host as &dyn Host,
            [pos[0] - 32.0, pos[1] - 16.0, pos[2] - 32.0],
            [pos[0] + 32.0, pos[1] + 16.0, pos[2] + 32.0],
        )
        .map(|list| {
            list.iter()
                .filter(|e| kind_str(host as &dyn Host, **e).contains("incompleteform"))
                .count()
        })
        .unwrap_or(0);
    if count > 10 {
        let _ = entity.discard(host);
        return;
    }
    let area = entity
        .dimensions(host as &dyn Host)
        .map(|d| d[0] * d[0] * d[1])
        .unwrap_or(0.0);
    let kind = if area > 0.517 {
        "srp_core:incompleteform_medium"
    } else {
        "srp_core:incompleteform_small"
    };
    let _ = summon_srp(host, "minecraft:overworld", kind, pos);
    let _ = entity.discard(host);
}

#[allow(dead_code)]
fn node_pressure_kind_for_phase(phase: i32) -> &'static str {
    match phase {
        2..=3 => "srp_core:rupter",
        4..=5 => "srp_core:fer_wolf",
        6 => "srp_core:sim_human",
        _ => "srp_core:beckon_siv",
    }
}

fn stable_pct(kind: &str, seed: [u64; 3]) -> u32 {
    let mut h: u64 = 1469598103934665603;
    for b in kind.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    for s in seed {
        h ^= s;
        h = h.wrapping_mul(1099511628211);
    }
    (h % 100) as u32
}

#[derive(Clone, Copy)]
struct ParasiteProfile {
    name: &'static str,
    hp: f64,
    dmg: f64,
    speed: f64,
    base_chance: u32,
    per_phase: u32,
}

const SRP_DECLARED: &[(&str, &str, f64, f64, f64, f64, f64)] = &[
    // Generated from /tmp/srp-ref/spec/entities.json (SRP 1.10.9 / MC 1.12.2); 143 reference ids.
    // Columns: (path, template, hp, dmg, speed, width, height). Namespace srp_core: is prepended by the engine.
    // Null/unrecovered reference attributes use documented MC 1.12.2 vanilla defaults, not silent zeros:
    //   hp=20.0 (EntityLiving MAX_HEALTH), dmg=2.0 (EntityCreature ATTACK_DAMAGE),
    //   speed=0.1 (SharedMonsterAttributes.MOVEMENT_SPEED), size=0.6 x 1.95 (vanilla humanoid fallback).
    // Template column is a deterministic vanilla template that exists in this build (see template_for()).
    ("scent", "minecraft:zombie", 20.0, 2.0, 0.1, 0.6, 1.95),
    (
        "abo_bodies",
        "minecraft:zombie",
        17.0,
        9.0,
        0.211037,
        1.95154,
        2.95,
    ),
    (
        "abo_head",
        "minecraft:zombie",
        17.0,
        9.0,
        0.272037,
        1.954,
        2.73,
    ),
    (
        "pri_longarms",
        "minecraft:enderman",
        45.0,
        15.0,
        0.3,
        0.6,
        3.2,
    ),
    (
        "pri_manducater",
        "minecraft:ravager",
        30.0,
        12.0,
        0.35,
        1.3,
        1.7,
    ),
    (
        "pri_summoner",
        "minecraft:evoker",
        40.0,
        15.0,
        0.28,
        1.2,
        1.8,
    ),
    (
        "pri_reeker",
        "minecraft:creeper",
        40.0,
        12.0,
        0.31234,
        0.9,
        2.6,
    ),
    (
        "pri_yelloweye",
        "minecraft:zombie",
        30.0,
        3.5,
        0.1,
        0.4,
        1.5,
    ),
    ("pri_bolster", "minecraft:zombie", 35.0, 6.0, 0.19, 0.9, 2.9),
    (
        "pri_arachnida",
        "minecraft:spider",
        35.0,
        15.0,
        0.33,
        0.9,
        2.7,
    ),
    (
        "pri_devourer",
        "minecraft:hoglin",
        60.0,
        20.0,
        0.0,
        1.3,
        1.8,
    ),
    (
        "pri_vermin",
        "minecraft:silverfish",
        45.0,
        0.0,
        0.1,
        1.1,
        1.4,
    ),
    (
        "pri_tozoon",
        "minecraft:zombie",
        45.0,
        15.0,
        0.26,
        0.978,
        1.2,
    ),
    (
        "pri_burrower",
        "minecraft:zombie",
        45.0,
        15.0,
        0.26,
        1.0,
        0.25,
    ),
    (
        "pri_viscera",
        "minecraft:zombie",
        45.0,
        15.0,
        0.33,
        1.211,
        2.351,
    ),
    ("host", "minecraft:zombie", 50.0, 10.0, 0.12, 0.9, 0.25),
    ("hostii", "minecraft:zombie", 140.0, 18.0, 0.12, 1.5, 0.25),
    ("crux", "minecraft:zombie", 70.0, 20.0, 0.24, 1.13333, 3.3),
    (
        "crux_incomplete",
        "minecraft:zombie",
        21.0,
        6.0,
        0.28,
        1.31,
        1.1,
    ),
    ("heed", "minecraft:zombie", 50.0, 15.0, 0.32, 0.9, 1.9),
    ("thrall", "minecraft:zombie", 40.0, 13.0, 0.4, 0.8, 3.05),
    ("done", "minecraft:zombie", 20.0, 2.0, 0.1, 0.6, 1.95),
    (
        "carrier_worm",
        "minecraft:creeper",
        50.0,
        15.0,
        0.33,
        1.321,
        1.2,
    ),
    ("airscrew", "minecraft:zombie", 50.0, 15.0, 0.1, 2.1, 7.1),
    (
        "sim_bear",
        "minecraft:polar_bear",
        40.0,
        13.0,
        0.25,
        1.3,
        1.4,
    ),
    ("sim_squid", "minecraft:zombie", 15.0, 7.0, 0.25, 0.9, 0.9),
    (
        "sim_enderman",
        "minecraft:enderman",
        55.0,
        11.0,
        0.3,
        0.6,
        2.3,
    ),
    (
        "sim_endermanhead",
        "minecraft:enderman",
        0.0,
        0.0,
        0.4,
        0.7,
        0.9,
    ),
    (
        "sim_adventurer",
        "minecraft:zombie",
        15.0,
        9.0,
        0.230000004172325,
        0.6,
        1.95,
    ),
    (
        "sim_adventurerhead",
        "minecraft:zombie",
        4.5,
        2.0,
        0.3,
        0.7,
        0.9,
    ),
    (
        "sim_bigspider",
        "minecraft:spider",
        22.0,
        9.0,
        0.27,
        1.9,
        2.1,
    ),
    (
        "sim_human",
        "minecraft:zombie",
        15.0,
        9.0,
        0.230000004172325,
        0.6,
        1.95,
    ),
    ("sim_humanhead", "minecraft:zombie", 0.0, 0.0, 0.3, 0.7, 0.8),
    (
        "sim_villager",
        "minecraft:zombie",
        16.0,
        10.0,
        0.230000004172325,
        0.6,
        1.95,
    ),
    (
        "sim_villagerhead",
        "minecraft:zombie",
        0.0,
        0.0,
        0.3,
        0.7,
        0.8,
    ),
    ("sim_cow", "minecraft:ravager", 18.0, 7.0, 0.2, 0.9, 1.4),
    ("sim_cowhead", "minecraft:ravager", 0.0, 0.0, 0.3, 0.7, 0.9),
    (
        "sim_horse",
        "minecraft:zombie",
        24.0,
        7.5,
        0.26999999701976773,
        1.3964844,
        1.6,
    ),
    ("sim_horsehead", "minecraft:zombie", 0.0, 0.0, 0.3, 0.7, 0.9),
    ("sim_pig", "minecraft:hoglin", 9.0, 3.5, 0.25, 0.9, 0.9),
    ("sim_pighead", "minecraft:hoglin", 0.0, 0.0, 0.3, 0.7, 0.9),
    ("sim_sheep", "minecraft:zombie", 13.0, 6.0, 0.23, 0.9, 1.3),
    ("sim_sheephead", "minecraft:zombie", 0.0, 0.0, 0.3, 0.7, 0.7),
    ("sim_wolf", "minecraft:wolf", 10.0, 10.5, 0.3, 0.6, 0.85),
    ("sim_wolfhead", "minecraft:wolf", 0.0, 0.0, 0.3, 0.7, 0.6),
    (
        "incompleteform_medium",
        "minecraft:zombie",
        14.0,
        11.0,
        0.15,
        0.6,
        1.95,
    ),
    (
        "incompleteform_small",
        "minecraft:zombie",
        9.0,
        8.0,
        0.12,
        0.6,
        0.85,
    ),
    (
        "sim_dragone",
        "minecraft:zombie",
        260.0,
        30.0,
        0.27,
        1.9,
        3.8,
    ),
    (
        "sim_dragonehead",
        "minecraft:zombie",
        0.0,
        0.0,
        0.3,
        1.75,
        1.95,
    ),
    (
        "mar_bear",
        "minecraft:polar_bear",
        38.0,
        15.0,
        0.25,
        1.3,
        1.4,
    ),
    (
        "mar_enderman",
        "minecraft:enderman",
        80.0,
        21.0,
        0.1496,
        0.6,
        2.9,
    ),
    ("mar_human", "minecraft:zombie", 24.0, 15.0, 0.27, 0.6, 1.95),
    (
        "mar_villager",
        "minecraft:zombie",
        27.0,
        17.0,
        0.225,
        0.6,
        2.75,
    ),
    ("mar_cow", "minecraft:ravager", 38.0, 15.0, 0.2, 0.9, 1.4),
    (
        "mar_sheep",
        "minecraft:zombie",
        27.0,
        17.0,
        0.1725,
        0.7566,
        2.85,
    ),
    (
        "fer_cow",
        "minecraft:ravager",
        38.0,
        15.0,
        0.23000000298023224,
        0.9,
        1.4,
    ),
    (
        "fer_bear",
        "minecraft:polar_bear",
        38.0,
        15.0,
        0.28,
        1.3,
        1.4,
    ),
    (
        "fer_enderman",
        "minecraft:enderman",
        80.0,
        21.0,
        0.330000011920929,
        0.6,
        2.9,
    ),
    (
        "fer_human",
        "minecraft:zombie",
        24.0,
        15.0,
        0.260000004172325,
        0.6,
        1.95,
    ),
    (
        "fer_horse",
        "minecraft:zombie",
        37.0,
        16.0,
        0.27749999701976774,
        1.3964844,
        1.75,
    ),
    (
        "fer_sheep",
        "minecraft:zombie",
        21.0,
        12.0,
        0.2600000041723251,
        0.9,
        1.3,
    ),
    ("fer_pig", "minecraft:hoglin", 16.0, 13.0, 0.28, 0.9, 0.9),
    (
        "fer_villager",
        "minecraft:zombie",
        27.0,
        17.0,
        0.260000004172325,
        0.6,
        1.95,
    ),
    (
        "fer_wolf",
        "minecraft:wolf",
        16.0,
        15.0,
        0.230000004172325,
        0.6,
        1.95,
    ),
    ("hi_blaze", "minecraft:zombie", 30.0, 3.5, 0.1, 0.6, 0.95),
    (
        "hi_golem",
        "minecraft:zombie",
        150.0,
        40.0,
        0.2725,
        1.1,
        2.7,
    ),
    (
        "hi_skeleton",
        "minecraft:skeleton",
        27.0,
        17.0,
        0.205,
        0.6,
        1.95,
    ),
    ("overseer", "minecraft:zombie", 80.0, 22.0, 0.1, 1.9, 2.6),
    ("bomber_light", "minecraft:zombie", 75.0, 2.0, 0.1, 1.7, 2.4),
    (
        "carrier_heavy",
        "minecraft:creeper",
        30.0,
        25.0,
        0.2,
        1.3,
        3.1,
    ),
    (
        "carrier_light",
        "minecraft:creeper",
        30.0,
        25.0,
        0.2,
        0.85,
        2.3,
    ),
    ("buglin", "minecraft:zombie", 7.0, 3.0, 0.2, 0.5, 0.3),
    ("mangler", "minecraft:zombie", 17.0, 9.0, 0.37, 1.0, 1.0),
    ("gnat", "minecraft:zombie", 5.0, 5.0, 0.34559, 0.85, 1.0),
    ("lice", "minecraft:zombie", 12.0, 11.0, 0.34559, 0.85, 1.0),
    ("worker", "minecraft:silverfish", 7.0, 3.0, 0.3, 0.65, 0.65),
    (
        "carrier_flying",
        "minecraft:creeper",
        20.0,
        15.0,
        0.1,
        1.4,
        2.4,
    ),
    ("rupter", "minecraft:creeper", 10.0, 5.0, 0.3, 0.85, 1.0),
    ("beckon_si", "minecraft:warden", 25.0, 2.5, 0.0, 0.5, 1.5),
    ("beckon_sii", "minecraft:warden", 60.0, 6.0, 0.0, 0.6, 2.8),
    (
        "beckon_siii",
        "minecraft:warden",
        110.0,
        13.0,
        0.0,
        0.7,
        5.1,
    ),
    ("beckon_siv", "minecraft:warden", 220.0, 20.0, 0.0, 0.8, 6.9),
    ("beckon_sv", "minecraft:warden", 20.0, 2.0, 0.1, 0.6, 1.95),
    ("warden", "minecraft:zombie", 80.0, 25.0, 0.27, 0.901, 4.2),
    (
        "marauder",
        "minecraft:zombie",
        120.0,
        40.0,
        0.255,
        0.901,
        4.2,
    ),
    (
        "monarch",
        "minecraft:zombie",
        75.0,
        25.0,
        0.2775,
        1.901,
        4.1,
    ),
    (
        "grunt",
        "minecraft:zombie",
        20.0,
        13.0,
        0.274172325,
        0.7666,
        1.95,
    ),
    ("sentry", "minecraft:zombie", 30.0, 5.0, 0.0, 0.7, 4.1),
    ("kyphosis", "minecraft:zombie", 50.0, 15.0, 0.0, 0.7, 4.5),
    (
        "dispatcherten",
        "minecraft:warden",
        10.0,
        2.0,
        0.0,
        0.7,
        2.5,
    ),
    (
        "dispatcher_si",
        "minecraft:warden",
        33.0,
        3.0,
        0.0,
        2.7,
        2.5,
    ),
    (
        "dispatcher_sii",
        "minecraft:warden",
        70.0,
        7.0,
        0.0,
        3.2,
        3.6,
    ),
    (
        "dispatcher_siii",
        "minecraft:warden",
        130.0,
        14.0,
        0.0,
        3.9,
        4.8,
    ),
    (
        "dispatcher_siv",
        "minecraft:warden",
        250.0,
        22.0,
        0.0,
        4.7,
        5.5,
    ),
    ("rooter_si", "minecraft:zombie", 25.0, 2.5, 0.0, 1.2, 2.8),
    ("rooter_sii", "minecraft:zombie", 60.0, 6.0, 0.0, 1.2, 5.2),
    (
        "rooter_siii",
        "minecraft:zombie",
        110.0,
        13.0,
        0.0,
        1.5,
        5.2,
    ),
    ("rooter_siv", "minecraft:zombie", 220.0, 20.0, 0.0, 1.7, 5.4),
    ("rooterball", "minecraft:zombie", 20.0, 2.0, 0.0, 1.4, 1.4),
    ("seizer", "minecraft:zombie", 15.0, 6.0, 0.0, 0.7, 2.5),
    (
        "bomber_heavy",
        "minecraft:zombie",
        420.0,
        33.0,
        0.1,
        3.7,
        4.4,
    ),
    (
        "carrier_colony",
        "minecraft:creeper",
        390.0,
        45.0,
        0.242,
        1.75,
        3.6,
    ),
    ("wraith", "minecraft:zombie", 310.0, 2.0, 0.1, 4.0, 4.0),
    ("bogle", "minecraft:zombie", 310.0, 2.0, 0.1, 4.0, 4.0),
    ("haunter", "minecraft:zombie", 360.0, 110.0, 0.283, 2.0, 3.6),
    ("succor", "minecraft:zombie", 85.0, 1.0, 0.1, 1.2, 1.2),
    ("seeker", "minecraft:zombie", 80.0, 22.0, 0.1, 1.9, 2.6),
    ("architect", "minecraft:zombie", 80.0, 22.0, 0.1, 1.9, 2.6),
    ("dredge", "minecraft:zombie", 50.0, 15.0, 0.4, 0.8, 3.4),
    (
        "sim_dragonhead",
        "minecraft:zombie",
        20.0,
        2.0,
        0.1,
        0.6,
        1.95,
    ),
    (
        "draconite",
        "minecraft:zombie",
        525.0,
        210.0,
        0.27,
        2.4,
        3.8,
    ),
    (
        "kirin",
        "minecraft:zombie",
        410.0,
        155.0,
        0.24,
        2.1271334,
        8.85,
    ),
    (
        "anc_dreadnaut",
        "minecraft:warden",
        200.0,
        2.0,
        0.1,
        4.0,
        4.0,
    ),
    (
        "anc_overlord",
        "minecraft:warden",
        250.0,
        20.0,
        0.23,
        2.4,
        2.9,
    ),
    ("vigilante", "minecraft:zombie", 70.0, 23.0, 0.2, 1.6, 3.1),
    ("movingflesh", "minecraft:slime", 15.0, 0.0, 0.23, 0.7, 0.5),
    ("tendril", "minecraft:zombie", 20.0, 2.0, 0.1, 1.0, 1.0),
    ("anc_pod", "minecraft:warden", 45.0, 2.0, 0.1, 1.0, 2.0),
    ("biomass", "minecraft:zombie", 15.0, 0.0, 0.0, 0.98, 0.98),
    ("gore", "minecraft:slime", 20.0, 2.0, 0.1, 0.4, 0.4),
    (
        "ada_longarms",
        "minecraft:enderman",
        45.0,
        15.0,
        0.3,
        0.901,
        3.5,
    ),
    (
        "ada_summoner",
        "minecraft:evoker",
        40.0,
        15.0,
        0.29,
        1.3,
        3.3,
    ),
    (
        "ada_manducater",
        "minecraft:ravager",
        30.0,
        12.0,
        0.35,
        1.4,
        2.7,
    ),
    (
        "ada_reeker",
        "minecraft:creeper",
        40.0,
        12.0,
        0.31234,
        1.3,
        3.3,
    ),
    (
        "ada_yelloweye",
        "minecraft:zombie",
        30.0,
        0.0,
        0.1,
        1.3,
        2.9,
    ),
    ("ada_bolster", "minecraft:zombie", 35.0, 6.0, 0.22, 1.3, 3.8),
    (
        "ada_arachnida",
        "minecraft:spider",
        35.0,
        15.0,
        0.33,
        1.901,
        2.85,
    ),
    (
        "ada_devourer",
        "minecraft:hoglin",
        60.0,
        20.0,
        0.0,
        0.901,
        3.5,
    ),
    (
        "ada_vermin",
        "minecraft:silverfish",
        0.0,
        0.0,
        0.1,
        1.1,
        1.4,
    ),
    (
        "ada_tozoon",
        "minecraft:zombie",
        45.0,
        15.0,
        0.32,
        1.321,
        1.2,
    ),
    (
        "ada_burrower",
        "minecraft:zombie",
        45.0,
        15.0,
        0.32,
        1.321,
        1.2,
    ),
    (
        "ada_viscera",
        "minecraft:zombie",
        45.0,
        15.0,
        0.33,
        1.511,
        3.655,
    ),
    ("wave", "minecraft:zombie", 1.0, 2.0, 0.45, 1.5, 0.2),
    ("waveshock", "minecraft:zombie", 1.0, 2.0, 0.5, 3.1, 0.2),
    ("worm", "minecraft:zombie", 100.0, 2.0, 0.0, 1.5, 4.6),
    (
        "anc_dreadnaut_ten",
        "minecraft:warden",
        50.0,
        2.0,
        0.0,
        1.0,
        0.7,
    ),
    ("remain", "minecraft:zombie", 20.0, 2.0, 0.1, 0.5, 0.5),
    ("meteor", "minecraft:zombie", 20.0, 2.0, 0.1, 4.5, 4.5),
    ("cloudtoxic", "minecraft:zombie", 20.0, 2.0, 0.1, 0.6, 1.95),
    ("orbscary", "minecraft:zombie", 20.0, 2.0, 0.1, 0.5, 0.5),
    ("orbboom", "minecraft:zombie", 20.0, 2.0, 0.1, 0.5, 0.5),
    ("orbvoid", "minecraft:zombie", 20.0, 2.0, 0.1, 0.5, 0.5),
    ("bomb", "minecraft:zombie", 20.0, 2.0, 0.1, 0.68, 0.68),
];

fn declared_profile(k: &str) -> Option<ParasiteProfile> {
    let rec = SRP_DECLARED.iter().find(|entry| entry.0 == k)?;
    let (path, _, hp, dmg, speed, _, _) = *rec;
    // Documented stand-in spawn weights for registry-complete but behavior-unported types.
    Some(ParasiteProfile {
        name: path,
        hp,
        dmg,
        speed,
        base_chance: 3,
        per_phase: 2,
    })
}

fn is_nexus_kind(path: &str) -> bool {
    path.starts_with("beckon_")
        || path.starts_with("dispatcher")
        || path == "dispatcherten"
        || path.starts_with("anc_")
}

fn template_for(kind: &str) -> &'static str {
    let k = kind.rsplit(':').next().unwrap_or(kind);
    if k.contains("arachnida") || k.contains("spider") {
        "minecraft:spider"
    } else if k.contains("reeker") || k.contains("carrier") || k.contains("rupter") {
        "minecraft:creeper"
    } else if k.contains("enderman") || k.contains("longarms") {
        "minecraft:enderman"
    } else if k.contains("skeleton") {
        "minecraft:skeleton"
    } else if k.contains("flying") || k.contains("phantom") {
        "minecraft:phantom"
    } else if k.contains("manducater") || k.contains("cow") || k.contains("ravager") {
        "minecraft:ravager"
    } else if is_nexus_kind(k) {
        "minecraft:warden"
    } else if k.contains("dreadnaut") || k.contains("overlord") {
        "minecraft:iron_golem"
    } else if k.contains("summoner") {
        "minecraft:evoker"
    } else if k.contains("devourer") || k.contains("pig") {
        "minecraft:hoglin"
    } else if k.contains("wolf") || k.contains("predator") {
        "minecraft:wolf"
    } else if k.contains("bear") {
        "minecraft:polar_bear"
    } else if k.contains("vermin") || k.contains("worker") {
        "minecraft:silverfish"
    } else if k.contains("flesh") || k.contains("gore") {
        "minecraft:slime"
    } else if k.contains("tentacle") {
        "minecraft:guardian"
    } else {
        "minecraft:zombie"
    }
}

fn profile_for(kind: &str) -> Option<ParasiteProfile> {
    let k = kind.rsplit(':').next().unwrap_or(kind);
    Some(match k {
        "zombie"
        | "husk"
        | "drowned"
        | "zombie_villager"
        | "assimilated_human"
        | "assimilated_villager" => ParasiteProfile {
            name: "Assimilated Human",
            hp: 30.0,
            dmg: 4.5,
            speed: 0.26,
            base_chance: 20,
            per_phase: 8,
        },
        "adapted_human" | "pure_human" => ParasiteProfile {
            name: "Adapted Human",
            hp: 45.0,
            dmg: 7.0,
            speed: 0.28,
            base_chance: 12,
            per_phase: 7,
        },
        "skeleton" | "stray" | "wither_skeleton" | "assimilated_skeleton" => ParasiteProfile {
            name: "Assimilated Skeleton",
            hp: 26.0,
            dmg: 4.0,
            speed: 0.27,
            base_chance: 15,
            per_phase: 7,
        },
        "spider" | "cave_spider" | "primitive_arachnid" => ParasiteProfile {
            name: "Primitive Arachnid",
            hp: 24.0,
            dmg: 4.0,
            speed: 0.32,
            base_chance: 15,
            per_phase: 6,
        },
        "adapted_arachnid" | "pure_arachnid" => ParasiteProfile {
            name: "Adapted Arachnid",
            hp: 38.0,
            dmg: 6.0,
            speed: 0.36,
            base_chance: 10,
            per_phase: 6,
        },
        "creeper" | "volatile_carrier" | "rupter_stand_in" | "primitive_reeker" => {
            ParasiteProfile {
                name: "Rupter",
                hp: 28.0,
                dmg: 3.0,
                speed: 0.28,
                base_chance: 10,
                per_phase: 5,
            }
        }
        "adapted_reeker" => ParasiteProfile {
            name: "Adapted Reeker",
            hp: 42.0,
            dmg: 5.0,
            speed: 0.30,
            base_chance: 8,
            per_phase: 5,
        },
        "enderman" | "assimilated_enderman" => ParasiteProfile {
            name: "Assimilated Enderman",
            hp: 50.0,
            dmg: 8.0,
            speed: 0.31,
            base_chance: 5,
            per_phase: 4,
        },
        "adapted_enderman" => ParasiteProfile {
            name: "Adapted Enderman",
            hp: 70.0,
            dmg: 11.0,
            speed: 0.33,
            base_chance: 4,
            per_phase: 4,
        },
        "pillager" | "vindicator" | "witch" | "assimilated_raider" | "assimilated_witch" => {
            ParasiteProfile {
                name: "Assimilated Raider",
                hp: 32.0,
                dmg: 5.0,
                speed: 0.29,
                base_chance: 12,
                per_phase: 6,
            }
        }
        "piglin" | "piglin_brute" | "zombified_piglin" | "hoglin" | "zoglin"
        | "assimilated_beast" | "assimilated_pig" => ParasiteProfile {
            name: "Assimilated Beast",
            hp: 36.0,
            dmg: 6.0,
            speed: 0.28,
            base_chance: 10,
            per_phase: 6,
        },
        "phantom" | "slime" | "silverfish" | "primitive_vermin" | "worker_parasite" | "gore"
        | "flying_carrier" => ParasiteProfile {
            name: "Primitive Vermin",
            hp: 20.0,
            dmg: 3.0,
            speed: 0.32,
            base_chance: 12,
            per_phase: 6,
        },
        "wolf" | "feral_predator" | "assimilated_wolf" => ParasiteProfile {
            name: "Feral Predator",
            hp: 28.0,
            dmg: 5.5,
            speed: 0.33,
            base_chance: 10,
            per_phase: 6,
        },
        "goat" | "sheep" | "assimilated_sheep" => ParasiteProfile {
            name: "Assimilated Herd",
            hp: 24.0,
            dmg: 4.0,
            speed: 0.27,
            base_chance: 12,
            per_phase: 6,
        },
        "polar_bear" | "assimilated_bear" => ParasiteProfile {
            name: "Assimilated Bear",
            hp: 55.0,
            dmg: 9.0,
            speed: 0.26,
            base_chance: 8,
            per_phase: 5,
        },
        "ravager" | "iron_golem" | "assimilated_cow" | "heavy_carrier" | "primitive_manducater" => {
            ParasiteProfile {
                name: "Heavy Carrier",
                hp: 70.0,
                dmg: 11.0,
                speed: 0.24,
                base_chance: 6,
                per_phase: 5,
            }
        }
        "adapted_manducater" => ParasiteProfile {
            name: "Adapted Manducater",
            hp: 90.0,
            dmg: 14.0,
            speed: 0.26,
            base_chance: 5,
            per_phase: 5,
        },
        "primitive_longarms" | "adapted_longarms" => ParasiteProfile {
            name: "Longarms",
            hp: 45.0,
            dmg: 7.0,
            speed: 0.31,
            base_chance: 8,
            per_phase: 5,
        },
        "primitive_summoner" | "adapted_summoner" => ParasiteProfile {
            name: "Summoner",
            hp: 40.0,
            dmg: 5.0,
            speed: 0.25,
            base_chance: 6,
            per_phase: 5,
        },
        "primitive_bolster" | "adapted_bolster" => ParasiteProfile {
            name: "Bolster",
            hp: 42.0,
            dmg: 6.0,
            speed: 0.25,
            base_chance: 8,
            per_phase: 5,
        },
        "primitive_devourer" => ParasiteProfile {
            name: "Devourer",
            hp: 50.0,
            dmg: 8.0,
            speed: 0.29,
            base_chance: 7,
            per_phase: 5,
        },
        "warden"
        | "beckon_stage1"
        | "beckon_stage2"
        | "beckon_stage3"
        | "beckon_stage4"
        | "dispatcher_stage1"
        | "dispatcher_stage2"
        | "dispatcher_stage3"
        | "dispatcher_tentacle" => ParasiteProfile {
            name: "Nexus Parasite",
            hp: 140.0,
            dmg: 16.0,
            speed: 0.28,
            base_chance: 3,
            per_phase: 4,
        },
        "ancient_dreadnaut" | "ancient_overlord" => ParasiteProfile {
            name: "Ancient Parasite",
            hp: 180.0,
            dmg: 22.0,
            speed: 0.25,
            base_chance: 2,
            per_phase: 3,
        },
        _ => return declared_profile(k),
    })
}

fn scale_by_phase(base: f64, phase: i32, per_phase: f64) -> f64 {
    base + per_phase * phase as f64
}

fn note_edit_fail(detail: &str) {
    let Ok(mut seen) = EDIT_FAILS.get_or_init(|| Mutex::new(HashSet::new())).lock() else {
        return;
    };
    if seen.len() >= 64 {
        return;
    }
    if seen.insert(detail.to_string()) {
        eprintln!("SRP: spawn edit failed: {detail}");
    }
}

fn attributes_ok(kind: &str) -> bool {
    let key = match kind.rsplit(':').next() {
        Some(k) => k,
        None => kind,
    };
    let Ok(failed) = ATTR_FAILS.get_or_init(|| Mutex::new(HashSet::new())).lock() else {
        return true;
    };
    !failed.contains(key)
}

fn apply_stand_in(event: &mut FinalizeSpawnEvent<'_>, phase: i32, prof: ParasiteProfile) {
    let hp = scale_by_phase(prof.hp, phase, 2.5);
    let dmg = scale_by_phase(prof.dmg, phase, 0.6);
    let speed = (prof.speed + 0.005 * phase as f64).min(0.42);
    // A refused declaration leaves no attribute row to edit; skip rather than
    // repeating the same failing write for every spawn of this type.
    if attributes_ok(event.kind) {
        for (name, value) in [
            ("minecraft:max_health", hp),
            ("minecraft:attack_damage", dmg),
            ("minecraft:movement_speed", speed),
        ] {
            if let Some(attr) = id(name) {
                if let Err(err) = event.edits.set_attribute_base(event.mob, &attr, value) {
                    note_edit_fail(&format!("{name} on {}: {err:?}", event.kind));
                }
            }
        }
    }
    for tag in ["srp_parasite".to_string(), format!("srp_phase_{phase}")] {
        if let Err(err) = event.edits.add_tag(event.mob, &tag) {
            note_edit_fail(&format!("tag {tag}: {err:?}"));
        }
    }
    if let Err(err) = event.edits.set_custom_name(
        event.mob,
        Some(Text::literal(format!("§c[SRP P{}] {}", phase, prof.name))),
    ) {
        note_edit_fail(&format!("name: {err:?}"));
    }
}

/// The reference has no global evolution boss bar: only Nexus SIV entities
/// carry a `ServerBossEvent` (EntityVenkrolSIV.java:72, EntityDodSIV.java:57).
/// A bar an older port build created is removed at login/phase change.
fn retire_evolution_boss_bar(host: &mut dyn ServerHost) {
    if let Some(bar) = host.boss_bar("srp_core:evolution") {
        let _ = bar.remove(host);
    }
}

fn is_nexus_siv(kind: &str) -> bool {
    matches!(
        kind.rsplit(':').next().unwrap_or(kind),
        "beckon_siv" | "dispatcher_siv" | "rooter_siv"
    )
}

fn nexus_bar_id(entity: u32) -> String {
    format!("srp_core:nexus_{entity}")
}

fn nexus_bars() -> &'static Mutex<HashMap<u32, (mod_api::BossBarRef, f32)>> {
    NEXUS_BARS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Per-entity bar for a Nexus SIV, the closest mod-facing equivalent of the
/// reference's mob-bound `ServerBossEvent`.
fn start_nexus_bar(host: &mut dyn ServerHost, entity_id: u32, kind: &str) {
    let Some(entity) = host.entity(entity_id) else {
        return;
    };
    let Some(living) = host.living(entity) else {
        return;
    };
    let health = living.health(host).unwrap_or(100.0).max(1.0);
    let id = nexus_bar_id(entity_id);
    let name = Text::literal(format!(
        "§4SRP§r {}",
        kind.rsplit(':').next().unwrap_or(kind).replace('_', " ")
    ));
    let bar = match host.boss_bar(&id) {
        Some(b) => b,
        None => match host.create_boss_bar(&id, name.clone()) {
            Ok(Some(b)) => b,
            _ => return,
        },
    };
    let _ = bar.set_name(host, name);
    let _ = bar.set_color(host, mod_api::BossBarColor::Red);
    let _ = bar.set_overlay(host, mod_api::BossBarOverlay::Progress);
    let _ = bar.set_max(host, 100);
    let _ = bar.set_value(host, 100);
    let _ = bar.set_visible(host, true);
    for p in host.players().server_players() {
        let _ = bar.add_player(host, p);
    }
    if let Ok(mut bars) = nexus_bars().lock() {
        bars.insert(entity_id, (bar, health));
    }
}

/// Refresh tracked Nexus bars and drop the ones whose mob is gone.
fn update_nexus_bars(host: &mut dyn ServerHost) {
    let tracked: Vec<(u32, mod_api::BossBarRef, f32)> = {
        let Ok(bars) = nexus_bars().lock() else {
            return;
        };
        bars.iter()
            .map(|(id, (bar, max))| (*id, *bar, *max))
            .collect()
    };
    let mut gone = Vec::new();
    for (entity_id, bar, max) in tracked {
        let health = host
            .entity(entity_id)
            .and_then(|e| host.living(e))
            .and_then(|l| l.health(host));
        match health {
            Some(hp) => {
                let value = ((hp / max) * 100.0).clamp(0.0, 100.0) as i32;
                let _ = bar.set_value(host, value);
            }
            None => {
                let _ = bar.remove(host);
                gone.push(entity_id);
            }
        }
    }
    if !gone.is_empty() {
        if let Ok(mut bars) = nexus_bars().lock() {
            for id in gone {
                bars.remove(&id);
            }
        }
    }
}

fn announce_phase(host: &mut dyn ServerHost, phase: i32, day: i64) {
    let ok = DECL_OK.load(Ordering::Relaxed);
    let err = DECL_ERR.load(Ordering::Relaxed);
    let kp = KILL_POINTS.load(Ordering::Relaxed);
    let gtd = mod_api::__private::general_entity_type_declarations().len();
    let ead = mod_api::__private::entity_attribute_declarations().len();
    let extra = format!(" §7[kp={kp} decl={ok}/{} gtd={gtd} ead={ead}]", ok + err);
    eprintln!(
        "SRP: phase_transition phase={phase} name={} day={day} kp={kp} ep={}",
        phase_name(phase),
        evolution_state(EVOLUTION_DEFAULT_DIM).points
    );
    let _ = host.messages().broadcast(Text::literal(format!(
        "§4[SRP]§r Evolution Phase §c{}§r ({}) — day {}. Parasites grow stronger.{}",
        phase,
        phase_name(phase),
        day,
        extra
    )));
    // Reference phase-change cues (assets/srp_core/sounds.json evolution.phase*).
    const PHASE_SOUNDS: [&str; 10] = [
        "srp_core:evolution.phaseone",
        "srp_core:evolution.phasetwo",
        "srp_core:evolution.phasethree",
        "srp_core:evolution.phasefour",
        "srp_core:evolution.phasefive",
        "srp_core:evolution.phasesix",
        "srp_core:evolution.phaseseven",
        "srp_core:evolution.phaseeight",
        "srp_core:evolution.phasenine",
        "srp_core:evolution.phaseten",
    ];
    if (1..=10).contains(&phase) {
        if let Some(level) = host.level("minecraft:overworld") {
            let at = command_origin(host);
            play_sound_at(
                host,
                level,
                at,
                PHASE_SOUNDS[(phase - 1) as usize],
                SoundSource::Hostile,
                1.0,
                1.0,
            );
        }
    }
}

fn note_block_fail(name: &str, pos: [i32; 3], detail: &str) {
    let Ok(mut seen) = BLOCK_FAILS
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
    else {
        return;
    };
    if seen.len() >= 128 {
        return;
    }
    if seen.insert((name.to_string(), pos)) {
        eprintln!("SRP: block write skipped for {name} at {pos:?}: {detail}");
    }
}

// True only when the engine actually wrote the block. Failures are logged once
// per block/position so a refused write cannot storm the log or count as rooting.
fn set_block_safe(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], name: &str) -> bool {
    let Some(state) = host.block_state_id(name) else {
        note_block_fail(name, pos, "unknown block state");
        return false;
    };
    match host.place_block(dim, pos, state) {
        Ok(true) => true,
        Ok(false) => {
            note_block_fail(name, pos, "write refused or state unchanged");
            false
        }
        Err(err) => {
            note_block_fail(name, pos, &err);
            false
        }
    }
}

fn find_structure(id: &str) -> Option<&'static srp_structures::StructureDef> {
    let plain = id.rsplit(':').next().unwrap_or(id);
    SRP_STRUCTURES
        .iter()
        .find(|def| def.id == id || def.id.rsplit(':').next() == Some(plain))
}

// Clockwise quarter-turns around +Y, Minecraft structure-block convention.
fn structure_rotation_pos(size: [i32; 3], x: u16, y: u16, z: u16, rot: u32) -> [i32; 3] {
    let (x, y, z) = (x as i32, y as i32, z as i32);
    match rot % 4 {
        1 => [size[2] - 1 - z, y, x],
        2 => [size[0] - 1 - x, y, size[2] - 1 - z],
        3 => [z, y, size[0] - 1 - x],
        _ => [x, y, z],
    }
}

fn centered_structure_origin(id: &str, center: [f64; 3]) -> [i32; 3] {
    let Some(def) = find_structure(id) else {
        return [
            center[0].floor() as i32,
            center[1].floor() as i32,
            center[2].floor() as i32,
        ];
    };
    [
        center[0].floor() as i32 - def.size[0] / 2,
        center[1].floor() as i32 - def.size[1] / 2,
        center[2].floor() as i32 - def.size[2] / 2,
    ]
}

// Writes every parsed cell with the matching rotated palette state. No NBT is
// invented: coordinates, size and palette are read from reference/structures/*.nbt.
// Forced placement routes through the engine's StructureTemplateSnapshot path so block-entity
// NBT is written when present. Natural placement keeps per-cell occupancy filtering.
fn place_structure(
    host: &mut dyn ServerHost,
    dim: &str,
    id: &str,
    origin: [i32; 3],
    rot: u32,
) -> (usize, usize) {
    place_structure_filtered(host, dim, id, origin, rot, false)
}
/// The same palette writer; natural placement refuses any cell that is occupied, liquid or
/// unloaded instead of overwriting it.
fn place_structure_filtered(
    host: &mut dyn ServerHost,
    dim: &str,
    id: &str,
    origin: [i32; 3],
    rot: u32,
    skip_occupied: bool,
) -> (usize, usize) {
    let Some(def) = find_structure(id) else {
        return (0, 0);
    };
    let rot = rot % 4;
    let palette = def.palettes[rot as usize];
    let (mut written, mut failed) = (0usize, 0usize);
    if !skip_occupied {
        let mut blocks: Vec<mod_api::StructureTemplateBlock> = Vec::with_capacity(def.blocks.len());
        for &(x, y, z, state) in def.blocks {
            let rel = structure_rotation_pos(def.size, x, y, z, rot);
            let pos = [origin[0] + rel[0], origin[1] + rel[1], origin[2] + rel[2]];
            let name = palette[state as usize];
            if name.is_empty() {
                failed += 1;
                continue;
            }
            let Some(block_state) = host.block_state_id(name) else {
                note_block_fail(name, pos, "unknown block state");
                failed += 1;
                continue;
            };
            blocks.push(mod_api::StructureTemplateBlock::new(pos, block_state, None));
        }
        let rotated_size = match rot % 4 {
            1 | 3 => [def.size[2], def.size[1], def.size[0]],
            _ => def.size,
        };
        let snapshot = mod_api::StructureTemplateSnapshot::new(rotated_size, blocks);
        match host.place_structure_template(dim, &snapshot) {
            Ok(changed) => {
                written = changed as usize;
            }
            Err(err) => {
                eprintln!("SRP: structure place {id} failed: {err}");
                failed += snapshot.blocks.len();
            }
        }
        return (written, failed);
    }
    for &(x, y, z, state) in def.blocks {
        let rel = structure_rotation_pos(def.size, x, y, z, rot);
        let pos = [origin[0] + rel[0], origin[1] + rel[1], origin[2] + rel[2]];
        let current = host
            .read_block_state(dim, pos)
            .and_then(|state| host.block_state_string(state));
        match current {
            Some(name) if natural_air_like(&name) => {}
            _ => {
                failed += 1;
                continue;
            }
        }
        let name = palette[state as usize];
        if !name.is_empty() && set_block_safe(host, dim, pos, name) {
            written += 1;
        } else {
            failed += 1;
        }
    }
    (written, failed)
}


// ---- Heart / node world data ----------------------------------------------
// SRPWorldData keeps one record per heart: dimension (one SRPWorldData per
// world), position, age in world days, type and the BlockBiomeCore ACTIVE
// meta. The port persists the same record as
// `heart=<dim>,<x>,<y>,<z>,<age>,<type>,<active>` and still reads the old
// position-only `node=<x>,<y>,<z>` lines.

/// One SRP heart node (`SRPWorldData.nodeX/Y/Z/A/T`, SRPWorldData.java:42-46).
#[derive(Clone, Debug, PartialEq, Eq)]
struct HeartNode {
    /// Dimension id the heart lives in. The reference keeps one SRPWorldData
    /// per world/dimension, so every node query below is same-dimension.
    dimension: String,
    pos: [i32; 3],
    /// World days since creation; `nodeA` starts at 1 (SRPWorldData.java:775).
    age_days: i64,
    /// `nodeT`: biome/type byte.
    kind: i32,
    /// `BlockBiomeCore.ACTIVE` (0..3); 0 means inactive.
    active: i32,
}

impl HeartNode {
    fn new(dimension: &str, pos: [i32; 3], kind: i32) -> Self {
        Self {
            dimension: dimension.to_string(),
            pos,
            age_days: 1,
            kind,
            active: 1,
        }
    }
}

/// `SRPWorldData.convertDayToAgeNode` (SRPWorldData.java:878-887).
fn node_age_tier(age_days: i64) -> i32 {
    if age_days >= NODE_AGE_THREE_DAYS {
        3
    } else if age_days >= NODE_AGE_TWO_DAYS {
        2
    } else {
        1
    }
}

/// `SRPWorldData.getDistanceSpreadByAge` (SRPWorldData.java:889-911).
fn node_spread_radius(tier: i32) -> i32 {
    NODE_SPREAD_RADIUS[(tier.clamp(1, 3) - 1) as usize]
}

/// `SRPWorldData.getDistanceEffectByAge` (SRPWorldData.java:913-935).
fn node_effect_radius(tier: i32) -> i32 {
    NODE_EFFECT_RADIUS[(tier.clamp(1, 3) - 1) as usize]
}

fn node_distance_sq(a: [i32; 3], b: [i32; 3]) -> i64 {
    let dx = (a[0] - b[0]) as i64;
    let dy = (a[1] - b[1]) as i64;
    let dz = (a[2] - b[2]) as i64;
    dx * dx + dy * dy + dz * dz
}

/// `SRPWorldData.nearestHeartAge` (SRPWorldData.java:816-835): the nearest
/// node in the same dimension inside its own age-scaled radius (spread or
/// effects), radius inclusive, the earlier node kept on ties.
fn nearest_node_index(
    nodes: &[HeartNode],
    dimension: &str,
    pos: [i32; 3],
    spread: bool,
) -> Option<(usize, i32, i64)> {
    let mut best: Option<(usize, i32, i64)> = None;
    for (i, n) in nodes.iter().enumerate() {
        if n.dimension != dimension {
            continue;
        }
        let d2 = node_distance_sq(n.pos, pos);
        let tier = node_age_tier(n.age_days);
        let radius = if spread {
            node_spread_radius(tier)
        } else {
            node_effect_radius(tier)
        } as i64;
        if d2 > radius * radius {
            continue;
        }
        match best {
            None => best = Some((i, tier, d2)),
            Some((_, _, bd)) if bd <= d2 => {}
            _ => best = Some((i, tier, d2)),
        }
    }
    best
}

/// `SRPWorldData.canNodeBeMade` (SRPWorldData.java:782-790): no same-dimension
/// node within `minimumDistanceBetweenNodes` (inclusive).
fn can_place_node(nodes: &[HeartNode], dimension: &str, pos: [i32; 3]) -> bool {
    let limit = NODE_MIN_DISTANCE * NODE_MIN_DISTANCE;
    !nodes
        .iter()
        .any(|n| n.dimension == dimension && node_distance_sq(n.pos, pos) <= limit)
}

/// `SRPWorldData.setNode` (SRPWorldData.java:755-780): 1 added, 8 too close,
/// 9 at the cap, 10 already present.
fn register_node(nodes: &mut Vec<HeartNode>, node: HeartNode) -> i32 {
    if !can_place_node(nodes, &node.dimension, node.pos) {
        return 8;
    }
    if nodes.len() >= NODE_MAX_COUNT {
        return 9;
    }
    if let Some(i) = nodes
        .iter()
        .position(|n| n.dimension == node.dimension && n.pos == node.pos)
    {
        // setNode removes an aged duplicate and adds it back; the fresh record
        // replaces it here with the same "already present" answer.
        if nodes[i].age_days != 1 {
            nodes[i] = node;
        }
        return 10;
    }
    nodes.push(node);
    1
}

/// `SRPWorldData.removeNode` (SRPWorldData.java:792-804).
fn remove_node_at(nodes: &mut Vec<HeartNode>, dimension: &str, pos: [i32; 3]) -> bool {
    let before = nodes.len();
    nodes.retain(|n| !(n.dimension == dimension && n.pos == pos));
    nodes.len() != before
}

/// `SRPWorldData.updateDays` (SRPWorldData.java:1186-1198): `nodeA` grows by
/// the world days elapsed since the last update.
fn age_nodes(nodes: &mut [HeartNode], days: i64) {
    if days <= 0 {
        return;
    }
    for n in nodes.iter_mut() {
        n.age_days = n.age_days.saturating_add(days);
    }
}

/// `SRPWorldData.checkHeartExistance` (SRPWorldData.java:937-949): a node
/// stays only while a loaded heart block with ACTIVE > 0 stands at its
/// position. `probe` answers `Some(true)` for that, `Some(false)` when the
/// heart is gone/inactive, and `None` when the position cannot be read.
fn prune_nodes_by(
    nodes: &mut Vec<HeartNode>,
    mut probe: impl FnMut(&HeartNode) -> Option<bool>,
) -> usize {
    let before = nodes.len();
    let mut i = 0;
    while i < nodes.len() {
        match probe(&nodes[i]) {
            Some(true) => i += 1,
            Some(false) => {
                nodes.remove(i);
            }
            None => i += 1,
        }
    }
    before - nodes.len()
}

/// The `active` property out of a serialized block state, if it has one.
fn heart_active_property(state: &str) -> Option<i32> {
    let (_, props) = state.split_once('[')?;
    for pair in props.trim_end_matches(']').split(',') {
        if let Some(v) = pair.trim().strip_prefix("active=") {
            return v.parse().ok();
        }
    }
    None
}

fn node_state_line(n: &HeartNode) -> String {
    format!(
        "heart={},{},{},{},{},{},{}\n",
        n.dimension, n.pos[0], n.pos[1], n.pos[2], n.age_days, n.kind, n.active
    )
}

/// Reads both the new `heart=` format and the old `node=` format.
fn parse_node_state_line(line: &str) -> Option<HeartNode> {
    if let Some(v) = line.strip_prefix("heart=") {
        let parts: Vec<&str> = v.trim().split(',').collect();
        if parts.len() != 7 {
            return None;
        }
        let dimension = parts[0].trim();
        if dimension.is_empty() {
            return None;
        }
        let num = |i: usize| parts[i].trim().parse::<i64>().ok();
        return Some(HeartNode {
            dimension: dimension.to_string(),
            pos: [num(1)? as i32, num(2)? as i32, num(3)? as i32],
            age_days: num(4)?.max(1),
            kind: num(5)? as i32,
            active: (num(6)? as i32).clamp(0, 3),
        });
    }
    if let Some(v) = line.strip_prefix("node=") {
        // Legacy position-only records: the old pulse only wrote overworld
        // positions and kept no age/type/active. Age starts at 1 like a fresh
        // node; type 0 is what placeHeartInWorld forces
        // (ParasiteEventWorld.java:88-89); active 1 is assumed live and the
        // block check prunes it when no heart stands there.
        let parts: Vec<i32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if parts.len() == 3 {
            return Some(HeartNode {
                dimension: "minecraft:overworld".to_string(),
                pos: [parts[0], parts[1], parts[2]],
                age_days: 1,
                kind: 0,
                active: 1,
            });
        }
    }
    None
}

fn register_heart(dimension: &str, pos: [i32; 3], kind: i32) -> i32 {
    let mut nodes = match node_positions().lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    };
    let code = register_node(&mut nodes, HeartNode::new(dimension, pos, kind));
    if code == 1 {
        NODES_PLACED.store(nodes.len() as i32, Ordering::Relaxed);
    }
    code
}

/// Removes the record of a broken heart. `BreakBlockEvent` carries no
/// dimension; `read_block_state` answers only for the level being ticked, so
/// it identifies which dimension's heart was broken. If no record's block can
/// be read there, every record at the exact position is removed.
fn remove_broken_heart(host: &dyn ServerHost, pos: [i32; 3]) -> usize {
    let candidates: Vec<String> = {
        let nodes = match node_positions().lock() {
            Ok(n) => n,
            Err(e) => e.into_inner(),
        };
        nodes
            .iter()
            .filter(|n| n.pos == pos)
            .map(|n| n.dimension.clone())
            .collect()
    };
    let matched = candidates.into_iter().find(|dim| {
        host.read_block_state(dim, pos)
            .and_then(|s| host.block_state_string(s))
            .map(|name| name.starts_with(BIOME_HEART_BLOCK))
            .unwrap_or(false)
    });
    let mut nodes = match node_positions().lock() {
        Ok(n) => n,
        Err(e) => e.into_inner(),
    };
    let before = nodes.len();
    match matched {
        Some(dim) => {
            remove_node_at(&mut nodes, &dim, pos);
        }
        None => nodes.retain(|n| n.pos != pos),
    }
    let removed = before - nodes.len();
    if removed > 0 {
        NODES_PLACED.store(nodes.len() as i32, Ordering::Relaxed);
    }
    removed
}

// ---- Heart / colony creation ----------------------------------------------

fn air_like(name: &str) -> bool {
    natural_air_like(name)
}

/// `ParasiteEventWorld.java:104-110`: nodes unlock at `evolutionNodeUnlock`
/// (11) or `deveNodesUse` (4); with evolution off, `venkrolNode` decides. The
/// port is always in evolution mode and tracks no development level, so the
/// config default `venkrolNode` stands in for the development branch.
fn node_creation_unlocked(phase: i32, deve_level: i32) -> bool {
    if phase >= NODE_PHASE_UNLOCK || deve_level >= DEVE_NODES_USE {
        return true;
    }
    VENKROL_NODE
}

/// The colony counterpart (ParasiteEventWorld.java:184-190):
/// `evolutionColonyUnlock` (11) or `deveColoniesUse` (4), else `dodColony`.
fn colony_creation_unlocked(phase: i32, deve_level: i32) -> bool {
    if phase >= COLONY_PHASE_UNLOCK || deve_level >= DEVE_COLONIES_USE {
        return true;
    }
    DOD_COLONY
}

/// `ParasiteEventEntity.getFloor` (ParasiteEventEntity.java:929-941): walk down
/// from an air cell to the first air position with a non-air block below, or up
/// out of a solid cell, within `budget` steps.
fn floor_within(
    host: &mut dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
    budget: i32,
) -> Option<[i32; 3]> {
    let mut p = pos;
    let mut left = budget;
    while left > 0 {
        left -= 1;
        let here = host
            .read_block_state(dim, p)
            .and_then(|s| host.block_state_string(s));
        let below = host
            .read_block_state(dim, [p[0], p[1] - 1, p[2]])
            .and_then(|s| host.block_state_string(s));
        let (Some(here), Some(below)) = (here, below) else {
            return None;
        };
        if air_like(&here) {
            if !air_like(&below) {
                return Some(p);
            }
            p[1] -= 1;
        } else {
            p[1] += 1;
        }
        if p[1] < -64 || p[1] > 320 {
            return None;
        }
    }
    None
}

/// Caller-side biome type (EntityVenkrolSIV.java:315-319): 3 for cold/dry
/// biomes, else 1. The six reference `Biomes` fields are obfuscated in the
/// corpus, so the names are matched by their cold/dry biome families.
fn heart_biome_type(cold_or_dry: bool) -> i32 {
    if cold_or_dry {
        3
    } else {
        1
    }
}

fn biome_is_cold_or_dry(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "frozen", "ice", "snow", "cold", "taiga", "desert", "mesa", "badlands", "savanna",
    ]
    .iter()
    .any(|k| n.contains(k))
}

/// `ParasiteEventWorld.placeHeartInWorld` (ParasiteEventWorld.java:88-121):
/// returns 1 on placement and the reference's refusal codes otherwise. The
/// node record is registered before any block is written, exactly like
/// `SRPWorldData.setNode`.
fn place_heart_in_world(
    host: &mut dyn ServerHost,
    dim: &str,
    pos: [i32; 3],
    caller_type: i32,
) -> i32 {
    if !NODES_ACTIVATED {
        return 3; // ParasiteEventWorld.java:90-92
    }
    if !BIOME_REGISTER {
        return 4; // ParasiteEventWorld.java:93-95
    }
    if !NODE_DIM_WHITELIST.contains(&dim) {
        return 2; // ParasiteEventWorld.java:97-99
    }
    // ParasiteEventWorld.java:100-102 checks the distance from the world spawn
    // point; ServerHost exposes no world spawn origin, and the default minimum
    // distance is 1 block (SRPConfigWorld.java:60), so the gate is left as an
    // exception rather than guessed from a player position.
    let phase = phase_for_world(host as &dyn Host);
    if !node_creation_unlocked(phase, 0) {
        return 6;
    }
    let Some(floor) = floor_within(host, dim, pos, 100) else {
        return 7; // ParasiteEventWorld.java:111-113
    };
    // ParasiteEventWorld.java:89 discards the caller's biome type.
    let node_type = 0;
    let code = register_heart(dim, floor, node_type);
    if code != 1 {
        return code; // 8 too close, 9 cap, 10 already present
    }
    place_node_core_stage1(host, dim, floor);
    spread_biome_at(host, dim, floor, node_type);
    eprintln!(
        "SRP: node_placed dim={dim} pos={floor:?} type={node_type} caller_type={caller_type}"
    );
    let _ = host.messages().broadcast(Text::literal(
        "§4[SRP]§r A Node has taken root. The parasite biome spreads.".to_string(),
    ));
    1
}

/// Compact clean-room rendering of `WorldGenParasiteNodeCore` stage 1
/// (WorldGenParasiteNodeCore.java:46-233,274-292): a trunk/stain taproot under
/// the heart, two denser rings, four surface root arms with side branches, the
/// feeler ring and finally the `BiomeHeart` block with ACTIVE=1 (`placeCore`,
/// :42,282-284). The reference is a large procedural generator; this keeps its
/// shape and block vocabulary, not its exact random cells.
fn place_node_core_stage1(host: &mut dyn ServerHost, dim: &str, at: [i32; 3]) {
    let trunk = "srp_core:infestedrubble";
    let dirt = "srp_core:parasitestain_dirt";
    let feeler = "srp_core:parasitestain_feeler";
    let dirs = [(1, 0), (0, 1), (-1, 0), (0, -1)];

    let mut helper = at;
    // Five deep trunk layers, each a 3x3 cap with a 4-way root ending in stain.
    for _ in 0..5 {
        helper[1] -= 1;
        if helper[1] < 1 {
            break;
        }
        let _ = set_block_safe(host, dim, helper, trunk);
        for dx in -1..=1 {
            for dz in -1..=1 {
                let _ = set_block_safe(
                    host,
                    dim,
                    [helper[0] + dx, helper[1], helper[2] + dz],
                    trunk,
                );
            }
        }
        for (dx, dz) in dirs {
            for len in 1..=3 {
                let _ = set_block_safe(
                    host,
                    dim,
                    [helper[0] + dx * len, helper[1], helper[2] + dz * len],
                    trunk,
                );
            }
            let _ = set_block_safe(
                host,
                dim,
                [helper[0] + dx * 4, helper[1], helper[2] + dz * 4],
                dirt,
            );
        }
    }
    // Two more layers only stain the ring around the trunk.
    for _ in 0..2 {
        helper[1] -= 1;
        if helper[1] < 1 {
            break;
        }
        let _ = set_block_safe(host, dim, helper, trunk);
        for dx in -1..=1 {
            for dz in -1..=1 {
                let _ =
                    set_block_safe(host, dim, [helper[0] + dx, helper[1], helper[2] + dz], dirt);
            }
        }
    }
    let _ = set_block_safe(host, dim, [at[0], at[1] - 1, at[2]], dirt);

    // Four surface root arms, three segments each with perpendicular branches
    // (WorldGenParasiteNodeCore.java:126-173).
    for (dx, dz) in dirs {
        let mut p = at;
        for _ in 0..3 {
            p = [p[0] + dx, p[1], p[2] + dz];
            let _ = set_block_safe(host, dim, [p[0], p[1] - 1, p[2]], trunk);
            let _ = set_block_safe(host, dim, p, trunk);
            for (sx, sz) in [(dz, dx), (-dz, -dx)] {
                let s = [p[0] + sx, p[1], p[2] + sz];
                let _ = set_block_safe(host, dim, [s[0], s[1] - 1, s[2]], trunk);
                let _ = set_block_safe(host, dim, s, trunk);
            }
        }
    }

    // Feeler crown and the heart column; placeCore writes the heart last.
    let _ = set_block_safe(host, dim, at, trunk);
    for (dx, dz) in dirs {
        let _ = set_block_safe(host, dim, [at[0] + dx, at[1], at[2] + dz], feeler);
        let _ = set_block_safe(host, dim, [at[0] + dx * 2, at[1], at[2] + dz * 2], trunk);
    }
    let _ = set_block_safe(host, dim, [at[0], at[1] + 1, at[2]], trunk);
    let heart = if host
        .block_state_id("srp_core:biomeheart[active=1]")
        .is_some()
    {
        "srp_core:biomeheart[active=1]"
    } else {
        BIOME_HEART_BLOCK
    };
    let _ = set_block_safe(host, dim, at, heart);
}

/// `BlockParasiteSpreading.SpreadBiome` stand-in. The reference rewrites biome
/// ids block by block; the port exposes `LevelRef::set_biome` and the
/// block-conversion path in `infect_block_near`, so both are used around the
/// fresh heart.
fn spread_biome_at(host: &mut dyn ServerHost, dim: &str, at: [i32; 3], node_type: i32) {
    let biome = if node_type == 3 {
        "srp_core:biomeparasite_harlequin"
    } else {
        "srp_core:biomeparasite_shrouded"
    };
    if let Some(level) = host.level(dim) {
        let _ = level.set_biome(host, at, biome);
    }
    infect_block_near(host, dim, at, 0, at[0] as u64 ^ at[2] as u64);
}

/// `ParasiteEventWorld.findNumberMultipleOf` (ParasiteEventWorld.java:215-230).
fn find_number_multiple_of(n: i32, x: i32) -> i32 {
    let neg = n < 0;
    let mut n = n.abs();
    n += x / 2;
    n -= n % x;
    if neg {
        n = -n;
    }
    n
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ColonyNode {
    dimension: String,
    pos: [i32; 3],
}

static COLONIES: OnceLock<Mutex<Vec<ColonyNode>>> = OnceLock::new();

fn colonies() -> &'static Mutex<Vec<ColonyNode>> {
    COLONIES.get_or_init(|| Mutex::new(Vec::new()))
}

/// `SRPWorldData.canColonyBeMade` / `setColony` (SRPWorldData.java:992-1026).
fn can_place_colony(nodes: &[ColonyNode], dimension: &str, pos: [i32; 3]) -> bool {
    let limit = COLONY_MIN_DISTANCE * COLONY_MIN_DISTANCE;
    !nodes
        .iter()
        .any(|n| n.dimension == dimension && node_distance_sq(n.pos, pos) <= limit)
}

fn register_colony(nodes: &mut Vec<ColonyNode>, node: ColonyNode) -> i32 {
    if !can_place_colony(nodes, &node.dimension, node.pos) {
        return 6;
    }
    if nodes.len() >= COLONY_MAX_COUNT {
        return 7;
    }
    if nodes
        .iter()
        .any(|n| n.dimension == node.dimension && n.pos == node.pos)
    {
        return 10;
    }
    nodes.push(node);
    1
}

/// `ParasiteEventWorld.placeColonyInWorld` (ParasiteEventWorld.java:175-205).
/// The 26-block grid snap and all gates are reproduced; the colony generator is
/// reduced to its heart block because no `WorldGenParasiteColonyCore` cells are
/// published as a structure the port can place.
fn place_colony_in_world(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3]) -> i32 {
    if !COLONIES_ACTIVATED {
        return 3;
    }
    if !COLONY_DIM_WHITELIST.contains(&dim) {
        return 2;
    }
    let phase = phase_for_world(host as &dyn Host);
    if !colony_creation_unlocked(phase, 0) {
        return 4;
    }
    let snapped = [
        find_number_multiple_of(pos[0], COLONY_GRID),
        pos[1],
        find_number_multiple_of(pos[2], COLONY_GRID),
    ];
    let Some(floor) = floor_within(host, dim, snapped, 100) else {
        return 5;
    };
    let mut nodes = match colonies().lock() {
        Ok(n) => n,
        Err(e) => e.into_inner(),
    };
    let key = register_colony(
        &mut nodes,
        ColonyNode {
            dimension: dim.to_string(),
            pos: floor,
        },
    );
    drop(nodes);
    if key == 1 {
        // WorldGenParasiteColonyCore.java:33-84 builds a much larger DNA-helix
        // structure; only the colony heart is placed here.
        let _ = set_block_safe(host, dim, floor, "srp_core:colonyheart");
        eprintln!("SRP: colony_placed dim={dim} pos={floor:?}");
        let _ = host.messages().broadcast(Text::literal(
            "§4[SRP]§r A Colony has taken root.".to_string(),
        ));
    }
    key
}

/// The reference creates hearts from SIV ticks and admin/item paths
/// (`EntityVenkrolSIV.placeBiome`, `ParasiteEventWorld.placeHeartInWorld`),
/// not from a phase pulse. The port keeps the name and only mirrors the
/// persisted record into the count the commands report.
fn place_phase_nodes(_host: &mut dyn ServerHost, _phase: i32) {
    let len = match node_positions().lock() {
        Ok(nodes) => nodes.len(),
        Err(e) => e.into_inner().len(),
    };
    NODES_PLACED.store(len as i32, Ordering::Relaxed);
}

/// Ages the heart records once per world day (`SRPWorldData.updateDays`),
/// mirrors each heart's age into the block's ACTIVE property
/// (`BlockBiomeCore.java:84-108`) and prunes records whose heart is gone
/// (`SRPWorldData.checkHeartExistance`).
fn node_tick(host: &mut dyn ServerHost, _phase: i32, tick: u64) {
    let day = overworld_day(host as &dyn Host);
    let last = HEART_LAST_DAY.load(Ordering::Relaxed);
    let mut day_changed = false;
    if last == i64::MIN {
        HEART_LAST_DAY.store(day, Ordering::Relaxed);
    } else if day > last {
        if let Ok(mut nodes) = node_positions().lock() {
            age_nodes(&mut nodes, day - last);
        }
        HEART_LAST_DAY.store(day, Ordering::Relaxed);
        day_changed = true;
    }
    // The reference prunes on explosions; a periodic pass keeps the record
    // honest without reading every heart every tick.
    if !day_changed && tick % 200 != 0 {
        return;
    }
    let active_supported = host
        .block_state_id("srp_core:biomeheart[active=1]")
        .is_some();
    let len;
    let removed;
    {
        let mut nodes = match node_positions().lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        removed = prune_nodes_by(&mut nodes, |n| {
            // read_block_state answers only for the level the server is
            // ticking; another dimension reads as None and is kept.
            match host
                .read_block_state(&n.dimension, n.pos)
                .and_then(|s| host.block_state_string(s))
            {
                None => None,
                Some(name) if name.starts_with(BIOME_HEART_BLOCK) => {
                    match heart_active_property(&name) {
                        Some(0) => Some(false),
                        Some(_) => Some(true),
                        None => Some(false),
                    }
                }
                Some(_) => Some(false),
            }
        });
        if active_supported {
            for n in nodes.iter_mut() {
                let Some(name) = host
                    .read_block_state(&n.dimension, n.pos)
                    .and_then(|s| host.block_state_string(s))
                else {
                    continue;
                };
                if !name.starts_with(BIOME_HEART_BLOCK) {
                    continue;
                }
                let Some(active) = heart_active_property(&name) else {
                    continue;
                };
                n.active = active;
                let tier = node_age_tier(n.age_days);
                // BlockBiomeCore only upgrades (age > ACTIVE), never downgrades.
                if tier > active && host.set_block_property(n.pos, "active", &tier.to_string()) {
                    n.active = tier;
                }
            }
        }
        len = nodes.len();
    }
    NODES_PLACED.store(len as i32, Ordering::Relaxed);
    if removed > 0 {
        eprintln!("SRP: node_prune removed={removed} remaining={len}");
    }
}

/// Neighbour order of `BlockParasiteSpreading.directionToSpread`
/// (BlockParasiteSpreading.java:222-243): north, east, west, south, up, down.
const INFEST_DIRS: [[i32; 3]; 6] = [
    [0, 0, -1],
    [1, 0, 0],
    [-1, 0, 0],
    [0, 0, 1],
    [0, 1, 0],
    [0, -1, 0],
];

/// `SRPConfig.BlockInfestedLimit` gate and its 300-tick reset
/// (SRPEventHandlerBus.java:1463-1468).
fn infestation_budget_allows(tick: u64) -> bool {
    if BLOCK_INFESTED_COUNT.load(Ordering::Relaxed) <= BLOCK_INFESTED_LIMIT {
        return true;
    }
    let start = BLOCK_INFESTED_COOLDOWN_START.load(Ordering::Relaxed);
    if start == u64::MAX {
        BLOCK_INFESTED_COOLDOWN_START.store(tick, Ordering::Relaxed);
        return false;
    }
    if tick.saturating_sub(start) > BLOCK_INFESTED_LIMIT_CD {
        BLOCK_INFESTED_COUNT.store(0, Ordering::Relaxed);
        BLOCK_INFESTED_COOLDOWN_START.store(u64::MAX, Ordering::Relaxed);
        return true;
    }
    false
}

/// `BeckonBlockInfestation.blockConversions` (BeckonBlockInfestation.java:315-418),
/// name-based because the mod API exposes no `Block`/`Material` classes.
/// Order follows the reference: specific block checks first, then
/// `blockException`, then the Material conversion cache
/// (BeckonBlockInfestation.java:591-599).
fn infested_conversion(block_name: &str) -> Option<&'static str> {
    if block_name.starts_with("srp_core:") {
        return None;
    }
    let name = block_name.strip_prefix("minecraft:").unwrap_or(block_name);
    if name.contains("cobblestone") && !name.contains("wall") && !name.contains("stairs") {
        return Some("srp_core:infested_cobblestone");
    }
    if name.contains("path") {
        return Some("srp_core:infestedsand");
    }
    if name.contains("planks") || name.ends_with("_plank") || name.contains("wood_plank") {
        return Some("srp_core:infested_planks");
    }
    if name.contains("pane") {
        return Some("srp_core:infested_glass_pane");
    }
    if name.contains("glass") {
        return Some("srp_core:infested_glass");
    }
    if name.contains("furnace") {
        return Some("srp_core:infested_furnace");
    }
    if name.contains("stairs") {
        if name.contains("oak")
            || name.contains("spruce")
            || name.contains("birch")
            || name.contains("jungle")
            || name.contains("acacia")
            || name.contains("dark_oak")
            || name.contains("wood")
            || name.contains("crimson")
            || name.contains("warped")
            || name.contains("bamboo")
            || name.contains("cherry")
            || name.contains("mangrove")
        {
            return Some("srp_core:infested_planks_stairs");
        }
        if name.contains("stone")
            || name.contains("brick")
            || name.contains("sandstone")
            || name.contains("quartz")
            || name.contains("deepslate")
            || name.contains("blackstone")
            || name.contains("prismarine")
            || name.contains("purpur")
            || name.contains("granite")
            || name.contains("diorite")
            || name.contains("andesite")
            || name.contains("tuff")
            || name.contains("calcite")
        {
            return Some("srp_core:infested_stone_stairs");
        }
    }
    if name.ends_with("_log")
        || name.contains("_log_")
        || name.ends_with("_wood")
        || name.contains("_wood_")
    {
        return Some("srp_core:infestedtrunk");
    }
    // BeckonBlockInfestation.isFenceBlock -> InfestedFence is not in the
    // landed table; fences fall through to the material rules below.
    // SRP (non-infested) blocks take the reference's staged-meta path
    // (BeckonBlockInfestation.java:390-410); that path is not landed and
    // every srp_core block was skipped above.
    if infest_name_skipped(name) {
        return None;
    }
    // Material cache: grass/ground -> InfestedStain, sand -> InfestedSand,
    // rock -> InfestedRubble (BeckonBlockInfestation.java:591-599).
    if name.contains("grass")
        || name.contains("dirt")
        || name.contains("podzol")
        || name.contains("mycelium")
    {
        return Some("srp_core:infestedstain");
    }
    if name.contains("sand") && !name.contains("sandstone") {
        return Some("srp_core:infestedsand");
    }
    if is_rock_name(name) {
        return Some("srp_core:infestedrubble");
    }
    None
}

/// The `blockException` part (ParasiteEventWorld.java:60-73) a block name can
/// tell: the blacklist is empty by default, and hardness is checked by the
/// caller from the real block state. Bedrock is unbreakable, containers and
/// blocks with block entities hold data, and plants are not full blocks.
fn infest_name_skipped(name: &str) -> bool {
    if matches!(
        name,
        "air" | "cave_air" | "void_air" | "water" | "lava" | "bedrock"
    ) {
        return true;
    }
    // `rsBlockIMaxH = 4.5` (SRPConfigSystems.java:42): the host API exposes no
    // BlockState destroy speed to mods, so the hardest common blocks are
    // skipped by name instead.
    const HARD: &[&str] = &[
        "obsidian",
        "ancient_debris",
        "netherite",
        "respawn_anchor",
        "reinforced_deepslate",
    ];
    if HARD.iter().any(|s| name.contains(s)) {
        return true;
    }
    const SKIP: &[&str] = &[
        "chest",
        "barrel",
        "hopper",
        "dispenser",
        "dropper",
        "shulker_box",
        "brewing_stand",
        "beacon",
        "enchanting_table",
        "anvil",
        "spawner",
        "ore",
        "sapling",
        "flower",
        "bush",
        "fern",
        "tall_grass",
        "short_grass",
        "wheat",
        "crop",
        "vine",
        "cactus",
        "bamboo",
        "sugar_cane",
        "lily_pad",
        "dead_bush",
        "sign",
        "banner",
        "skull",
        "head",
        "command_block",
        "jukebox",
        "beehive",
        "bee_nest",
        "conduit",
        "lectern",
        "campfire",
        // `!state.isFullBlock()` stand-ins, by name.
        "torch",
        "rail",
        "button",
        "pressure_plate",
        "lever",
        "door",
        "trapdoor",
        "fence_gate",
        "bed",
        "carpet",
    ];
    SKIP.iter().any(|s| name.contains(s))
}

/// The `Material.rock` part of the conversion cache, by name.
fn is_rock_name(name: &str) -> bool {
    if name.contains("redstone") {
        return false;
    }
    const ROCK: &[&str] = &[
        "stone",
        "deepslate",
        "granite",
        "diorite",
        "andesite",
        "tuff",
        "calcite",
        "basalt",
        "blackstone",
        "brick",
        "sandstone",
        "quartz",
        "netherrack",
        "end_stone",
        "prismarine",
        "terracotta",
        "hardened_clay",
        "obsidian",
        "magma",
        "purpur",
    ];
    ROCK.iter().any(|s| name.contains(s))
}

/// Six-neighbour infestation around `base` (`BeckonBlockInfestation.blockConversions`).
/// It runs only inside a heart's spread radius (`isInRangeOfHeart`) and under
/// the 1000-block / 300-tick budget. The reference's `stage` is the Beckon
/// stage, not the evolution phase, so the stage-4/5 branch (convert the block
/// under the beckon, place `InfestRemain` above), the per-stage meta gate and
/// `generateInfestationFeatures` are not landed; `phase` and `seed` are kept
/// for the call sites.
fn infect_block_near(
    host: &mut dyn ServerHost,
    dim: &str,
    base: [i32; 3],
    phase: i32,
    seed: u64,
) {
    infect_block_near_staged(host, dim, base, 0, phase, seed);
}

/// `infect_block_near` with the reference stage applied to converted states
/// (`BeckonBlockInfestation.createStagedState`).
fn infect_block_near_staged(
    host: &mut dyn ServerHost,
    dim: &str,
    base: [i32; 3],
    stage: i32,
    _phase: i32,
    _seed: u64,
) {
    // No conversion outside a heart radius (SRPWorldData.isInRangeOfHeart,
    // SRPWorldData.java:806-814, called from BlockParasiteSpreading.java:130-146).
    // isInRangeOfHeart widens by 1 and compares strictly (<); this uses
    // nearestHeartAge's inclusive radius from the same age table.
    let in_range = match node_positions().lock() {
        Ok(nodes) => nearest_node_index(&nodes, dim, base, true).is_some(),
        Err(e) => nearest_node_index(&e.into_inner(), dim, base, true).is_some(),
    };
    if !in_range {
        return;
    }
    if !infestation_budget_allows(tick_seed()) {
        return;
    }
    let mut converted = 0;
    for dir in INFEST_DIRS {
        let p = [base[0] + dir[0], base[1] + dir[1], base[2] + dir[2]];
        let Some(state) = host.read_block_state(dim, p) else {
            continue;
        };
        let Some(name) = host.block_state_string(state) else {
            continue;
        };
        if name.starts_with("srp_core:") {
            continue;
        }
        // Hardness is approximated by name in infested_conversion: the host
        // API exposes no BlockState destroy speed to mods.
        let Some(target) = infested_conversion(&name) else {
            continue;
        };
        let target = if stage > 0 {
            format!("{target}[stage={stage}]")
        } else {
            target.to_string()
        };
        if set_block_safe(host, dim, p, &target) {
            converted += 1;
            // BeckonBlockInfestation.java:154-160: each conversion is +valueBlock (6 EP).
            add_evolution_points_capped_in_dim(host, dim, 6);
        }
    }
    if converted > 0 {
        BLOCK_INFESTED_COUNT.fetch_add(converted, Ordering::Relaxed);
    }
}

fn build_nest(host: &mut dyn ServerHost, dim: &str, center: [i32; 3], phase: i32) {
    let r = (2 + phase / 2).min(5);
    for dx in -r..=r {
        for dy in -1..=2 {
            for dz in -r..=r {
                let d2 = dx * dx + dy * dy * 2 + dz * dz;
                if d2 > r * r + 2 {
                    continue;
                }
                let p = [center[0] + dx, center[1] + dy, center[2] + dz];
                let b = if d2 >= r * r - 1 {
                    "srp_core:infestedrubble"
                } else if dy == -1 {
                    "srp_core:parasitestain_flesh"
                } else if (dx + dz) % 3 == 0 {
                    "srp_core:parasitic_colony_core_slab"
                } else {
                    "minecraft:air"
                };
                if b != "minecraft:air" || dy >= 0 {
                    let _ = set_block_safe(host, dim, p, b);
                }
            }
        }
    }
    let _ = set_block_safe(
        host,
        dim,
        [center[0], center[1] + 1, center[2]],
        "srp_core:node_redstone_lamp",
    );
    // Real heart: register first as setNode does, then place the block only
    // when the record was accepted (ParasiteEventWorld.placeHeartInWorld:115-121).
    // The shell above is a Horizon stand-in for WorldGenParasiteNodeCore.
    let code = register_heart(dim, center, 0);
    if code == 1 {
        let heart = if host
            .block_state_id("srp_core:biomeheart[active=1]")
            .is_some()
        {
            "srp_core:biomeheart[active=1]"
        } else {
            BIOME_HEART_BLOCK
        };
        let _ = set_block_safe(host, dim, center, heart);
        if let Some(level) = host.level(dim) {
            play_sound_at(
                host,
                level,
                [
                    center[0] as f64 + 0.5,
                    center[1] as f64 + 0.5,
                    center[2] as f64 + 0.5,
                ],
                "srp_core:biome.heart",
                SoundSource::Blocks,
                1.0,
                1.0,
            );
        }
    } else {
        eprintln!("SRP: heart at {center:?} refused (setNode code {code})");
    }
}

fn entity_dim_name(host: &dyn ServerHost, entity: u32) -> String {
    let Some(e) = host.entity(entity) else {
        return "minecraft:overworld".to_string();
    };
    if let Some(level) = e.level(host as &dyn Host) {
        return level.dimension_id().to_string();
    }
    let Some(lvl) = e.level(host as &dyn Host) else {
        return "minecraft:overworld".to_string();
    };
    if host.level("minecraft:the_nether") == Some(lvl) {
        "minecraft:the_nether".to_string()
    } else if host.level("minecraft:the_end") == Some(lvl) {
        "minecraft:the_end".to_string()
    } else {
        "minecraft:overworld".to_string()
    }
}

/// Map a /srp summon argument to a registered srp_core entity type.
///
/// Bare reference ids come from SRP_DECLARED (generated from reference/registry/entity-ids.txt).
/// The descriptive aliases are the ones profile_for() uses; their targets follow the
/// reference lang names (pri_=Primitive, ada_=Adapted, sim_=Assimilated, fer_=Feral).
/// An unresolved name is reported, never silently replaced by a vanilla fallback.
fn resolve_summon_kind(input: &str) -> Option<String> {
    let raw = input.trim();
    if raw.is_empty() {
        return None;
    }
    let declared = |path: &str| SRP_DECLARED.iter().any(|(p, ..)| *p == path);
    if let Some((namespace, path)) = raw.split_once(':') {
        if namespace == "srp_core" && !declared(path) {
            return None;
        }
        return Some(raw.to_string());
    }
    if declared(raw) {
        return Some(format!("srp_core:{raw}"));
    }
    let alias = match raw {
        "rupter_stand_in" | "volatile_carrier" => "rupter",
        "primitive_arachnid" => "pri_arachnida",
        "adapted_arachnid" => "ada_arachnida",
        "primitive_vermin" => "pri_vermin",
        "flying_carrier" => "carrier_flying",
        "heavy_carrier" => "carrier_heavy",
        "worker_parasite" => "worker",
        "assimilated_human" => "sim_human",
        "assimilated_villager" => "sim_villager",
        "assimilated_enderman" => "sim_enderman",
        "assimilated_skeleton" => "hi_skeleton",
        "assimilated_wolf" => "fer_wolf",
        "assimilated_bear" => "sim_bear",
        "assimilated_cow" => "sim_cow",
        "assimilated_pig" => "sim_pig",
        "assimilated_sheep" => "sim_sheep",
        "assimilated_horse" => "sim_horse",
        "adapted_human" | "pure_human" => "mar_human",
        "adapted_villager" | "pure_villager" => "mar_villager",
        _ => {
            let mapped = if let Some(rest) = raw.strip_prefix("primitive_") {
                format!("pri_{rest}")
            } else if let Some(rest) = raw.strip_prefix("adapted_") {
                format!("ada_{rest}")
            } else if let Some(rest) = raw.strip_prefix("assimilated_") {
                format!("sim_{rest}")
            } else {
                return None;
            };
            if !declared(&mapped) {
                return None;
            }
            return Some(format!("srp_core:{mapped}"));
        }
    };
    if !declared(alias) {
        return None;
    }
    Some(format!("srp_core:{alias}"))
}

fn summon_srp(host: &mut dyn ServerHost, dim: &str, kind: &str, pos: [f64; 3]) -> bool {
    if host.summon(dim, kind, pos, Compound::new()).is_some() {
        return true;
    }
    let fb = template_for(kind);

    host.summon(dim, fb, pos, Compound::new()).is_some()
}

fn is_srp_kind_name(kind: &str) -> bool {
    parasite_killed_player_or_mob(kind)
}

fn tier_loss_for_kind(kind: &str) -> i32 {
    // Exact per-entity valueEvDeath recovered from the reference classes
    // (tools/recover_entity_tiers.py -> src/srp_tiers.rs).
    if let Some(value) = srp_tiers::death_penalty_for(kind) {
        return value;
    }
    // Fallback for ids outside the reference registry (port-only aliases).
    let key = kind.rsplit(':').next().unwrap_or(kind);
    if key.starts_with("beckon") || key.starts_with("dispatcher") || key.starts_with("bogle") {
        200
    } else if key.starts_with("anc_") || key.starts_with("nexus") {
        10
    } else if key.starts_with("ada_") || key.starts_with("pri_") || key.starts_with("thrall") {
        5
    } else {
        1
    }
}

/// EP delta for a parasite death: the reference subtracts the victim's tier
/// value for every parasite death (SRPConfig.java tiers, EntityParasiteBase.java:1287-1289).
/// DEBAR suppression is decided by the caller, which can read the effect.
fn parasite_death_ep_delta(victim_kind: &str) -> i32 {
    -tier_loss_for_kind(victim_kind)
}

fn parasite_killed_player_or_mob(event_kind: &str) -> bool {
    event_kind.starts_with("srp_core:") || profile_for(event_kind).is_some()
}

const GOAL_SIGNAL_CAP: usize = 32;
static GOAL_SIGNALS: OnceLock<Mutex<VecDeque<GoalSignal>>> = OnceLock::new();
static HURT_BY: OnceLock<Mutex<HashMap<u32, u32>>> = OnceLock::new();
static NEXUS_BARS: OnceLock<Mutex<HashMap<u32, (mod_api::BossBarRef, f32)>>> = OnceLock::new();
static NEXUS_GROW: OnceLock<Mutex<HashMap<u32, u32>>> = OnceLock::new();
static SCENT_HOST_BUFF: OnceLock<Mutex<HashMap<u32, f64>>> = OnceLock::new();
static BECKON_POINTS: OnceLock<Mutex<HashMap<u32, (i32, u64)>>> = OnceLock::new();
static PARASITE_LEADER: OnceLock<Mutex<HashMap<u32, u32>>> = OnceLock::new();
static SCENT_ACTIVE: OnceLock<Mutex<HashMap<u32, u32>>> = OnceLock::new();
static NEXUS_TRACKED: OnceLock<Mutex<HashMap<u32, (String, u64)>>> = OnceLock::new();
static SMOKE_KEY: OnceLock<mod_api::ParticleKey> = OnceLock::new();
static DUST_KEY: OnceLock<mod_api::ParticleKey> = OnceLock::new();
static PORTAL_KEY: OnceLock<mod_api::ParticleKey> = OnceLock::new();
static FLAME_KEY: OnceLock<mod_api::ParticleKey> = OnceLock::new();
static SPELL_KEY: OnceLock<mod_api::ParticleKey> = OnceLock::new();
static COTH_KEY: OnceLock<mod_api::EffectKey> = OnceLock::new();
static VIRAL_KEY: OnceLock<mod_api::EffectKey> = OnceLock::new();
static UNMAPPED_RANGED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn unmapped_ranged() -> &'static Mutex<HashSet<String>> {
    UNMAPPED_RANGED.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GoalSignalKind {
    Melee,
    Ranged,
    Infect,
    Summon,
    Dig,
    Breed,
    Upgrade,
    AreaEffect,
    SpecialAreaEffect,
    Velocity,
    BreakProgress,
    DestroyBlock,
    Sound,
    ResidueBlock,
    BlockInfest,
    Teleport,
    SetHealth,
    SwellBurst,
    LeapImpact,
    AoeAttack,
    SelfEffect,
    SpawnWave,
    SummonBiomass,
    PullBall,
    ThrownBlock,
    OrbScary,
}
#[derive(Clone, Copy)]
struct GoalSignal {
    kind: GoalSignalKind,
    entity: u32,
    target: u32,
    payload: &'static str,
    pos: [i32; 3],
    value: i32,
    /// A velocity delta this signal adds, when nonzero (goal motion writes).
    vec: [f64; 3],
}

fn goal_signals() -> &'static Mutex<VecDeque<GoalSignal>> {
    GOAL_SIGNALS.get_or_init(|| Mutex::new(VecDeque::new()))
}

// Bounded at 32 signals. A duplicate same-kind/same-entity/same-target signal is
// dropped; a full queue evicts the oldest signal of that kind first (else the
// oldest overall), keeping queued intents from starving.
fn push_goal_signal(kind: GoalSignalKind, entity: u32, target: u32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == kind && s.entity == entity && s.target == target)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        if let Some(i) = q.iter().rposition(|s| s.kind == kind) {
            q.remove(i);
        } else {
            q.pop_front();
        }
    }
    q.push_back(GoalSignal {
        kind,
        entity,
        target,
        payload: "",
        pos: [0; 3],
        value: 0,
        vec: [0.0; 3],
    });
}

/// Upgrade a Nexus entity into the next stage; the handler summons `to` at the
/// old entity's position and discards it.
fn push_upgrade_signal(entity: u32, to: &'static str) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == GoalSignalKind::Upgrade && s.entity == entity && s.payload == to)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::Upgrade,
        entity,
        target: 0,
        payload: to,
        pos: [0; 3],
        value: 0,
        vec: [0.0; 3],
    });
}

/// Queue a vertical velocity nudge (+/-0.04) for the server handler.
fn push_velocity_signal(entity: u32, delta: f64) {
    let payload: &'static str = if delta < 0.0 { "-0.04" } else { "0.04" };
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::Velocity && s.entity == entity && s.payload == payload
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::Velocity,
        entity,
        target: entity,
        payload,
        pos: [0; 3],
        value: 0,
        vec: [0.0; 3],
    });
}

/// Queue a full velocity delta (motion writes a goal makes directly in the
/// reference). One signal per entity per tick: later pushes in the same tick
/// accumulate into the queued one.
fn push_velocity_vec_signal(entity: u32, delta: [f64; 3]) {
    if delta == [0.0; 3] {
        return;
    }
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if let Some(slot) = q
        .iter_mut()
        .find(|s| s.kind == GoalSignalKind::Velocity && s.entity == entity && s.vec != [0.0; 3])
    {
        for (dst, add) in slot.vec.iter_mut().zip(delta) {
            *dst += add;
        }
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::Velocity,
        entity,
        target: entity,
        payload: "",
        pos: [0; 3],
        value: 0,
        vec: delta,
    });
}

/// Queue a wave projectile at an exact position: payload is the kind and
/// value its lifetime in ticks.
fn push_spawn_wave_signal(
    entity: u32,
    at: [f64; 3],
    projectile: &'static str,
    life_ticks: u64,
) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::SpawnWave && s.entity == entity && s.payload == projectile
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::SpawnWave,
        entity,
        target: entity,
        payload: projectile,
        pos: [0; 3],
        value: life_ticks.min(i32::MAX as u64) as i32,
        vec: at,
    });
}

/// Queue a species-special area hit: center block, horizontal radius, the
/// vertical offsets of the box, and a signed knockback strength (positive
/// pushes away from the center, negative toward it, matching each reference
/// call's argument order).
fn push_aoe_attack_signal(
    entity: u32,
    pos: [i32; 3],
    radius: i32,
    y_min: f64,
    y_max: f64,
    strength: f64,
) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::AoeAttack && s.entity == entity && s.pos == pos
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::AoeAttack,
        entity,
        target: entity,
        payload: "",
        pos,
        value: radius,
        vec: [y_min, y_max, strength],
    });
}

/// Queue one potion effect on the mob itself.
fn push_self_effect_signal(
    entity: u32,
    effect: &'static str,
    duration: i32,
    amplifier: i32,
) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::SelfEffect && s.entity == entity && s.payload == effect
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::SelfEffect,
        entity,
        target: entity,
        payload: effect,
        pos: [0; 3],
        value: duration,
        vec: [amplifier as f64, 0.0, 0.0],
    });
}

/// Queue one pullball flight from `owner` toward `target`.
fn push_pullball_signal(
    owner: u32,
    target: u32,
    nausea_amp: i32,
    nausea_duration: i32,
    factor: f64,
) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::PullBall && s.entity == owner && s.target == target
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::PullBall,
        entity: owner,
        target,
        payload: "",
        pos: [0; 3],
        value: nausea_amp,
        vec: [factor, nausea_duration as f64, 0.0],
    });
}

/// Queue one fireball flight from `owner` toward `target`; the payload
/// selects the impact behavior (alafha, dragon, or the pullball).
fn push_fireball_signal(owner: u32, target: u32, payload: &'static str) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::PullBall
            && s.entity == owner
            && s.payload == payload
            && s.target == target
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::PullBall,
        entity: owner,
        target,
        payload,
        pos: [0; 3],
        value: 0,
        vec: [0.0, 0.0, 0.0],
    });
}

/// Queue a one-shot area potion effect from a species special: every SRP
/// parasite except the caster inside the box gets `effect` for `duration`
/// ticks at `amplifier`. `range` is horizontal, `y_range` vertical.
fn push_special_area_signal(
    entity: u32,
    pos: [i32; 3],
    effect: &'static str,
    duration: i32,
    amplifier: i32,
    range: f64,
    y_range: f64,
) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::SpecialAreaEffect && s.entity == entity && s.payload == effect
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::SpecialAreaEffect,
        entity,
        target: entity,
        payload: effect,
        pos,
        value: duration,
        vec: [amplifier as f64, range, y_range],
    });
}

/// Queue one vomited biomass projectile (EntityBiomass) carrying `mob` and
/// its summon cost. `pos` is the exact spawn point.
fn push_summon_biomass_signal(entity: u32, pos: [f64; 3], mob: &'static str, points: i32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::SummonBiomass && s.entity == entity && s.payload == mob
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::SummonBiomass,
        entity,
        target: entity,
        payload: mob,
        pos: [
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ],
        value: points,
        vec: pos,
    });
}

/// Queue the landing area hit of a skill leap (position, jump damage range).
fn push_leap_impact_signal(entity: u32, pos: [i32; 3], range: i32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| {
        s.kind == GoalSignalKind::LeapImpact && s.entity == entity && s.pos == pos
    }) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::LeapImpact,
        entity,
        target: entity,
        payload: "",
        pos,
        value: range,
        vec: [0.0; 3],
    });
}

/// Queue the death burst of a swell mob, run by the server handler where the
/// corpse is still reachable and the host is mutable.
fn push_swell_burst_signal(entity: u32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter().any(|s| s.kind == GoalSignalKind::SwellBurst && s.entity == entity) {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::SwellBurst,
        entity,
        target: entity,
        payload: "",
        pos: [0; 3],
        value: 0,
        vec: [0.0; 3],
    });
}

/// Queue a teleport to a block position (the server handler adds the 0.5
/// x/z offset the reference passes to setPositionAndUpdate).
fn push_teleport_signal(entity: u32, pos: [i32; 3]) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == GoalSignalKind::Teleport && s.entity == entity && s.pos == pos)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::Teleport,
        entity,
        target: entity,
        payload: "",
        pos,
        value: 0,
        vec: [0.0; 3],
    });
}

/// Queue an absolute health write (the server handler owns the mutable host).
fn push_set_health_signal(entity: u32, health: f32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == GoalSignalKind::SetHealth && s.entity == entity)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::SetHealth,
        entity,
        target: entity,
        payload: "",
        pos: [0; 3],
        value: 0,
        vec: [health as f64, 0.0, 0.0],
    });
}

/// Queue a sound event with explicit volume and pitch (the reference plays
/// these with values other than the default 2.0/1.0).
fn push_sound_signal_at(entity: u32, sound: &'static str, volume: f32, pitch: f32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == GoalSignalKind::Sound && s.entity == entity && s.payload == sound)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::Sound,
        entity,
        target: entity,
        payload: sound,
        pos: [0; 3],
        value: 0,
        vec: [volume as f64, pitch as f64, 0.0],
    });
}

/// Queue a sound event played at the entity.
fn push_sound_signal(entity: u32, sound: &'static str) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == GoalSignalKind::Sound && s.entity == entity && s.payload == sound)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::Sound,
        entity,
        target: entity,
        payload: sound,
        pos: [0; 3],
        value: 0,
        vec: [0.0; 3],
    });
}

/// Queue a block-position signal (break progress, block destruction).
fn push_block_signal(kind: GoalSignalKind, entity: u32, pos: [i32; 3], value: i32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.iter()
        .any(|s| s.kind == kind && s.entity == entity && s.pos == pos && s.value == value)
    {
        return;
    }
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind,
        entity,
        target: entity,
        payload: "",
        pos,
        value,
        vec: [0.0; 3],
    });
}

fn hurt_by_map() -> &'static Mutex<HashMap<u32, u32>> {
    HURT_BY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn hurt_attacker(entity: u32) -> Option<u32> {
    let map = hurt_by_map().lock().ok()?;
    map.get(&entity).copied()
}

fn declared_damage_and_speed(kind: &str) -> (f32, f64) {
    let key = kind.rsplit(':').next().unwrap_or(kind);
    SRP_DECLARED
        .iter()
        .find(|(path, ..)| *path == key)
        .map_or((2.0, 0.1), |(_, _, _, dmg, speed, _, _)| {
            (*dmg as f32, *speed)
        })
}

fn goal_params(intent: &str) -> &'static [f64] {
    SRP_GOAL_PARAMS
        .iter()
        .find(|(name, _)| *name == intent)
        .map_or(&[], |(_, values)| *values)
}

fn ranged_projectile_for(kind: &str) -> Option<&'static str> {
    let key = kind.rsplit(':').next().unwrap_or(kind);
    SRP_RANGED_PROJECTILES
        .iter()
        .find(|(id, _)| *id == key)
        .map(|(_, projectile)| *projectile)
}

fn attackable_kind_flags(
    is_player: bool,
    is_parasite: bool,
    is_animal: bool,
    is_villager: bool,
    is_aquatic: bool,
) -> bool {
    // EntityAINearestAttackableTargetStatus + EntityPStationary: players always;
    // with mobattacking (default true) no parasites, animals, water mobs or villagers.
    is_player || !(is_parasite || is_animal || is_villager || is_aquatic)
}

fn attackable_kind(host: &dyn Host, kind: &str) -> bool {
    if kind == "minecraft:player" {
        return true;
    }
    attackable_kind_flags(
        false,
        kind.starts_with("srp_core:"),
        host.entity_type_in_tag(kind, "minecraft:animals"),
        host.entity_type_in_tag(kind, "minecraft:villagers"),
        host.entity_type_in_tag(kind, "minecraft:aquatic"),
    )
}

fn nearest_attackable(
    cx: &GoalContext<'_>,
    max_sq: f64,
) -> Option<(mod_api::LivingRef, u32, [f64; 3])> {
    let me = cx.mob().entity();
    let pos = me.position(cx.host())?;
    let level = me.level(cx.host())?;
    let r = max_sq.sqrt().ceil() + 1.0;
    let list = level.entities_in(
        cx.host(),
        [pos[0] - r, pos[1] - 8.0, pos[2] - r],
        [pos[0] + r, pos[1] + 8.0, pos[2] + r],
    )?;
    let mut best: Option<(mod_api::LivingRef, u32, [f64; 3])> = None;
    let mut best_sq = max_sq;
    for ent in list {
        if ent.id() == me.id() {
            continue;
        }
        let kind = kind_str(cx.host(), ent);
        if !attackable_kind(cx.host(), &kind) {
            continue;
        }
        let Some(living) = cx.host().living(ent) else {
            continue;
        };
        let Some(at) = ent.position(cx.host()) else {
            continue;
        };
        let dx = at[0] - pos[0];
        let dy = at[1] - pos[1];
        let dz = at[2] - pos[2];
        let sq = dx * dx + dy * dy + dz * dz;
        if sq < best_sq {
            best_sq = sq;
            best = Some((living, ent.id(), at));
        }
    }
    best
}

fn goal_target(cx: &mut GoalContext<'_>) -> Option<(u32, [f64; 3])> {
    if let Some(living) = cx.attack_target() {
        let ent = living.entity();
        if let Some(pos) = ent.position(cx.host()) {
            return Some((ent.id(), pos));
        }
    }
    // The target goal writes the selection through GoalContext::set_target;
    // all other attack intents read the same attack target.
    let (living, id, pos) = nearest_attackable(cx, gp("target", 0, 400.0))?;
    let _ = cx.set_target(Some(living));
    Some((id, pos))
}

fn valid_breed_pair(
    self_id: u32,
    partner_id: u32,
    self_kind: &str,
    partner_kind: &str,
    self_age: Option<i32>,
    partner_age: Option<i32>,
) -> bool {
    self_id != partner_id
        && self_kind == partner_kind
        && self_age == Some(0)
        && partner_age == Some(0)
}

fn nearest_breed_partner(cx: &GoalContext<'_>, max_sq: f64) -> Option<(u32, [f64; 3])> {
    let me = cx.mob().entity();
    let my_kind = kind_str(cx.host(), me);
    let my_age = cx.host().mob(me).and_then(|mob| mob_age(cx.host(), mob));
    let pos = me.position(cx.host())?;
    let level = me.level(cx.host())?;
    let r = max_sq.sqrt().ceil() + 1.0;
    let list = level.entities_in(
        cx.host(),
        [pos[0] - r, pos[1] - 8.0, pos[2] - r],
        [pos[0] + r, pos[1] + 8.0, pos[2] + r],
    )?;
    let mut best: Option<(u32, [f64; 3])> = None;
    let mut best_sq = max_sq;
    for ent in list {
        let partner_kind = kind_str(cx.host(), ent);
        let partner_age = cx.host().mob(ent).and_then(|mob| mob_age(cx.host(), mob));
        if !valid_breed_pair(
            me.id(),
            ent.id(),
            &my_kind,
            &partner_kind,
            my_age,
            partner_age,
        ) {
            continue;
        }
        if let Some(at) = ent.position(cx.host()) {
            let dx = at[0] - pos[0];
            let dy = at[1] - pos[1];
            let dz = at[2] - pos[2];
            let sq = dx * dx + dy * dy + dz * dz;
            if sq < best_sq {
                best_sq = sq;
                best = Some((ent.id(), at));
            }
        }
    }
    best
}

fn gp(intent: &str, index: usize, fallback: f64) -> f64 {
    goal_params(intent).get(index).copied().unwrap_or(fallback)
}

fn nearest_player(cx: &GoalContext<'_>, max_sq: f64) -> Option<(u32, [f64; 3])> {
    let me = cx.mob().entity();
    let pos = me.position(cx.host())?;
    let level = me.level(cx.host())?;
    let r = max_sq.sqrt().ceil() as f64 + 1.0;
    let list = level.entities_in(
        cx.host(),
        [pos[0] - r, pos[1] - 8.0, pos[2] - r],
        [pos[0] + r, pos[1] + 8.0, pos[2] + r],
    )?;
    let mut best: Option<(u32, [f64; 3])> = None;
    let mut best_sq = max_sq;
    for ent in list {
        if kind_str(cx.host(), ent) != "minecraft:player" {
            continue;
        }
        if let Some(vpos) = ent.position(cx.host()) {
            let dx = vpos[0] - pos[0];
            let dy = vpos[1] - pos[1];
            let dz = vpos[2] - pos[2];
            let sq = dx * dx + dy * dy + dz * dz;
            if sq < best_sq {
                best_sq = sq;
                best = Some((ent.id(), vpos));
            }
        }
    }
    best
}


// minecraft:dust is a vanilla particle type accepted by particle_key; the
// registered smoke key remains the fallback if resolution never publishes it.
fn node_particle_options() -> Option<ParticleOptions> {
    let dust = DUST_KEY.get().copied().filter(|key| {
        matches!(
            mod_api::__private::particle_kind(*key),
            Some(mod_api::__private::ParticleKind::Vanilla(_))
        )
    });
    dust.or_else(|| SMOKE_KEY.get().copied())
        .map(ParticleOptions::simple)
}

// ServerHost really does expose the writes the old parity record called blocked:
// LevelRef::explode / add_particle, EntityRef::set_velocity / teleport_to / discard,
// LivingRef::add_effect and ProjectileRef::set_base_damage (see ENGINE-CLOSURE.md).
const ORB_PULSE_TICKS: u64 = 10;
// EntityHost.java:536-540 and EntityTonro.java:234: durationF 60 ticks.
const WAVE_LIFE_TICKS: u64 = 60;
// EntityShyco.java:398 and EntityShycoAdapted.java:559: durationF 12 * 20 ticks.
const WAVE_SHOCK_LIFE_TICKS: u64 = 240;
// EntityParasiticScent.java:45,108-146: 600-tick phase I, 100 danger decrements, then phase II.
const SCENT_DANGER_LIMIT: u32 = 100;
const SCENT_LIFE_TICKS: u32 = 600;
const SCENT_HOST_STAGE_TICK: u64 = 300;
const SCENT_BLINDNESS_AMPLIFIER: i32 = 3;
const VOID_PULL_STRENGTH: f64 = 0.2;
const VOID_PULL_RADIUS: f64 = 40.0;
const VOID_DAMAGE_RADIUS: f64 = 25.0;

fn report_bool(op: &str, ok: bool) -> bool {
    if !ok {
        eprintln!("SRP WARN: {op} was refused by the host");
    }
    ok
}
fn dimension_or_fallback(found: Option<String>, entity_id: u32) -> String {
    found.unwrap_or_else(|| {
        eprintln!("SRP WARN: entity #{entity_id} has no dimension id; using minecraft:overworld");
        "minecraft:overworld".to_string()
    })
}
fn dimension_of(host: &dyn Host, entity: mod_api::EntityRef) -> String {
    let id = entity.id();
    dimension_or_fallback(entity.level(host).map(|level| level.dimension_id().to_string()), id)
}
fn report_result<T, E: std::fmt::Debug>(op: &str, result: Result<T, E>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("SRP WARN: {op}: {error:?}");
            None
        }
    }
}
/// `EntityAIVenkrolSummon.java:96-101`: nearby same-stage beckons give a
/// collective-attack flag (count >= CA minimum) and an extra budget
/// `floor(count * CA extra)`. The lock/unlock handshake itself is
/// `beckon_ca_tick` below.
fn beckon_ca_extra(host: &mut dyn ServerHost, at: [f64; 3], stage: u8) -> i32 {
    let count = nexus_nearby_same_stage(host, 0, at, stage);
    let cfg = beckon_stage_config(stage);
    if count < cfg.ca_min {
        0
    } else {
        (count as f64 * cfg.ca_extra).floor() as i32
    }
}

fn beckon_points() -> &'static Mutex<HashMap<u32, (i32, u64)>> {
    BECKON_POINTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Pick a stage summon from the reference table with a per-beckon point budget
/// (SRPConfigMobs stage totals 4/9/12/12, refilled every 30 s). The
/// collective-attack limit/cooldown handshake is `beckon_ca_tick`; this keeps
/// the point-budget half of `ParasiteEventWorld.spawnBiomassFromBeckon`
/// (ParasiteEventEntity.java:409-460).
fn beckon_pick(
    stage: u8,
    entity_id: u32,
    now: u64,
    air: bool,
    ca_extra: i32,
) -> Option<&'static str> {
    let entries = srp_beckon_tables::beckon_entries(stage)?;
    let mut pool: Vec<_> = entries.iter().filter(|e| e.air == air).collect();
    if pool.is_empty() {
        pool = entries.iter().collect();
    }
    if pool.is_empty() {
        return None;
    }
    let total = beckon_stage_config(stage.clamp(1, 4)).total + ca_extra;
    let mut map = beckon_points().lock().unwrap_or_else(|e| e.into_inner());
    let state = map.entry(entity_id).or_insert((0, now));
    if now.saturating_sub(state.1) > 600 {
        *state = (0, now);
    }
    let idx = ((now / 20 + entity_id as u64) % pool.len() as u64) as usize;
    let entry = pool[idx];
    // Deterministic chance gate (reference: mob entry chance/weight).
    let roll = ((now ^ (entity_id as u64).wrapping_mul(2654435761)) % 1000) as f64 / 1000.0;
    if roll >= entry.chance {
        return None;
    }
    if state.0 + entry.points > total {
        return None;
    }
    state.0 += entry.points;
    Some(entry.mob)
}

fn scent_active() -> &'static Mutex<HashMap<u32, u32>> {
    SCENT_ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn scent_nearest_player(
    host: &mut dyn ServerHost,
    at: [f64; 3],
    radius: f64,
) -> Option<(u32, [f64; 3])> {
    let mut best: Option<(u32, [f64; 3], f64)> = None;
    for p in host.players().server_players() {
        if let Some(pos) = host
            .entity(p.entity().id())
            .and_then(|e| e.position(host as &dyn Host))
        {
            let dx = pos[0] - at[0];
            let dy = pos[1] - at[1];
            let dz = pos[2] - at[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= radius * radius && best.map_or(true, |(_, _, b)| d2 < b) {
                best = Some((p.entity().id(), pos, d2));
            }
        }
    }
    best.map(|(id, pos, _)| (id, pos))
}

fn scent_host_buff() -> &'static Mutex<HashMap<u32, f64>> {
    SCENT_HOST_BUFF.get_or_init(|| Mutex::new(HashMap::new()))
}

/// EntityParasiticScent.java:777-798: the buffed host gets its original max
/// health back when the scent dies.
fn restore_scent_host(host: &mut dyn ServerHost, host_id: u32) {
    if host_id == 0 {
        return;
    }
    let original = scent_host_buff()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&host_id));
    let Some(original) = original else {
        return;
    };
    if let Some(living) = host.entity(host_id).and_then(|e| host.living(e)) {
        let _ = living.set_attribute_base(host, "minecraft:max_health", original);
        let health = living.health(host).unwrap_or(1.0);
        let _ = living.set_health(host, health.min(original as f32).max(1.0));
    }
}

fn scent_should_select_host(age: u64, current_host: u32) -> bool {
    current_host == 0
        && age >= SCENT_HOST_STAGE_TICK
        && age % 20 == 0
        && age < SCENT_LIFE_TICKS as u64
}
fn orb_damage_value(owner_damage: f32) -> f32 {
    owner_damage * 5.0
}
fn scent_blindness_duration(age: u64) -> i32 {
    age as i32
}
fn owner_minimum_damage(host: &mut dyn ServerHost, owner: u32) -> f32 {
    host.entity(owner)
        .map(|e| kind_str(host as &dyn Host, e))
        .map(|kind| declared_damage_and_speed(&kind).0)
        .unwrap_or(1.0)
}

fn emit_particle(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    slot: &OnceLock<mod_api::ParticleKey>,
    at: [f64; 3],
    velocity: [f64; 3],
) {
    if let Some(key) = slot.get().copied() {
        report_bool(
            "level.add_particle",
            level.send_particles(host, &ParticleOptions::simple(key), None, at, velocity, 0.0, 0),
        );
    }
}

/// Queue a mod sound event (`assets/srp_core/sounds.json`) at `at`.
/// True means queued, not heard (host levels.rs `level_play_sound`).
fn play_sound_at(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    at: [f64; 3],
    sound: &str,
    source: SoundSource,
    volume: f32,
    pitch: f32,
) -> bool {
    level.play_sound(host, sound, at, source, volume, pitch)
}

/// The reference advancements are granted by Java listeners; Horizon's
/// vanilla `advancement` command is the exact effect (grant one criterion).
fn grant_advancement(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    advancement: &str,
    criterion: &str,
) {
    let Some(name) = player.name(host as &dyn Host) else {
        return;
    };
    let command = format!("advancement grant {name} only {advancement} {criterion}");
    let _ = host.commands().run_command(&command);
}

fn players_within(
    host: &mut dyn ServerHost,
    center: [f64; 3],
    radius: f64,
) -> Vec<mod_api::PlayerRef> {
    let r2 = radius * radius;
    let mut out = Vec::new();
    for p in host.players().server_players() {
        if let Some(at) = host
            .entity(p.entity().id())
            .and_then(|e| e.position(host as &dyn Host))
        {
            let dx = at[0] - center[0];
            let dy = at[1] - center[1];
            let dz = at[2] - center[2];
            if dx * dx + dy * dy + dz * dz <= r2 {
                out.push(p);
            }
        }
    }
    out
}

/// HuntSeasonAdvancement.java:31-77: a fixed 24000-tick window from the first
/// kill, not a sliding one; the count is kept after a grant.
fn hunt_after_kill(state: Option<(u64, u32)>, now: u64) -> (u64, u32) {
    match state {
        Some((start, count)) if now.saturating_sub(start) <= 24_000 => (start, count + 1),
        _ => (now, 1),
    }
}

/// BeckonStage4DetectedAdvancement / DispatcherStage4DetectedAdvancement.
fn advancement_for_nexus_join(kind: &str) -> Option<(&'static str, &'static str)> {
    match kind.rsplit(':').next().unwrap_or(kind) {
        "beckon_siv" => Some(("srp_core:monument", "detected_beckon_siv")),
        "dispatcher_siv" => Some(("srp_core:qliphoth_overload", "detected_dispatcher_siv")),
        _ => None,
    }
}

fn apply_effect_flags(
    host: &mut dyn ServerHost,
    entity: mod_api::EntityRef,
    name: &str,
    duration: i32,
    amplifier: i32,
    ambient: bool,
    visible: bool,
) {
    let Some(living) = host.living(entity) else {
        eprintln!("SRP WARN: effect {name}: target is not living");
        return;
    };
    let Some(key) = host.effect_key(name) else {
        eprintln!("SRP WARN: effect {name}: no registered key");
        return;
    };
    let effect = ActiveEffect::new(key, duration, amplifier, ambient, visible, true);
    report_bool(
        &format!("living.add_effect {name}"),
        living.add_effect(host, &effect),
    );
}

fn apply_effect(
    host: &mut dyn ServerHost,
    entity: mod_api::EntityRef,
    name: &str,
    duration: i32,
    amplifier: i32,
) {
    apply_effect_flags(host, entity, name, duration, amplifier, false, true);
}

/// The current amplifier of `name` on `entity`, if the effect is present.
fn effect_amplifier(
    host: &mut dyn ServerHost,
    entity: mod_api::EntityRef,
    name: &str,
) -> Option<i32> {
    let key = host.effect_key(name)?;
    let living = host.living(entity)?;
    living.effect(host, key).map(|e| e.amplifier)
}

/// `ParasiteEventEntity.orbApplyEffects` (SRP 1.10.9, util/ParasiteEventEntity.java:207-243).
/// Rows are already data (src/srp_orb_effects.rs); `mobs` is the living count in the orb AABB.
fn orb_apply_effects(
    host: &mut dyn ServerHost,
    target: mod_api::EntityRef,
    father: u32,
    effects: &[srp_orb_effects::OrbEffect],
    mobs: usize,
) {
    let target_is_parasite = kind_str(host as &dyn Host, target).starts_with("srp_core:");
    for e in effects {
        let recipient = match e.target {
            1 => match host.entity(father) {
                Some(f) => f,
                None => continue,
            },
            2 => {
                if !target_is_parasite {
                    continue;
                }
                target
            }
            _ => {
                if target_is_parasite {
                    continue;
                }
                target
            }
        };
        let duration = e.duration_seconds * 20
            + if e.enemies_d != 0 {
                (mobs as i32 / e.enemies_d) * 20
            } else {
                0
            };
        let amplifier = e.amplifier
            + if e.enemies_a != 0 {
                mobs as i32 / e.enemies_a
            } else {
                0
            };
        // `applyStackPotion` for target 1 is ambient and particle-less.
        let (ambient, visible) = if e.target == 1 {
            (false, false)
        } else {
            (false, true)
        };
        apply_effect_flags(
            host, recipient, e.effect, duration, amplifier, ambient, visible,
        );
    }
}

fn entities_near(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    center: [f64; 3],
    radius: f64,
) -> Vec<mod_api::EntityRef> {
    level
        .entities_in(
            host as &dyn Host,
            [center[0] - radius, center[1] - radius, center[2] - radius],
            [center[0] + radius, center[1] + radius, center[2] + radius],
        )
        .unwrap_or_default()
}

fn block_id_at(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
) -> Option<String> {
    let state = level.block_state(host as &dyn Host, pos)?;
    Some(state.block().id(host as &dyn Host).to_string())
}

fn is_grounded(host: &mut dyn ServerHost, level: mod_api::LevelRef, at: [f64; 3]) -> bool {
    let below = [
        at[0].floor() as i32,
        at[1].floor() as i32 - 1,
        at[2].floor() as i32,
    ];
    block_id_at(host, level, below).map_or(false, |id| id != "minecraft:air")
}

fn area_damage(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    center: [f64; 3],
    radius: f64,
    damage: f32,
    owner: u32,
) -> Vec<mod_api::EntityRef> {
    let mut hit = Vec::new();
    if damage <= 0.0 || radius <= 0.0 {
        return hit;
    }
    let attacker = host.entity(owner);
    for affected in entities_near(host, level, center, radius + 1.0) {
        if affected.id() == owner || kind_str(host as &dyn Host, affected).starts_with("srp_core:")
        {
            continue;
        }
        let Some(at) = affected.position(host as &dyn Host) else {
            continue;
        };
        let dx = at[0] - center[0];
        let dy = at[1] - center[1];
        let dz = at[2] - center[2];
        let scaled =
            damage * (1.0 - ((dx * dx + dy * dy + dz * dz) / (radius * radius)).min(1.0) as f32);
        if scaled <= 0.0 {
            continue;
        }
        if let Some(victim) = host.living(affected) {
            if host.living_hurt(victim, scaled, "minecraft:explosion", attacker) {
                hit.push(affected);
            }
        }
    }
    hit
}

fn cloud_tick(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    center: [f64; 3],
    radius: f64,
    owner: u32,
    age: u64,
) {
    if age % 5 != 0 {
        return;
    }
    let attacker = host.entity(owner);
    let mini = owner_minimum_damage(host, owner);
    // EntityToxicCloud.java:303-311 re-applies potions per entity at most every
    // 20 ticks (approximated by the cloud's own age cadence).
    let apply_potions = age % 20 == 0;
    for affected in entities_near(host, level, center, radius) {
        if kind_str(host as &dyn Host, affected).starts_with("srp_core:") {
            continue;
        }
        let Some(at) = affected.position(host as &dyn Host) else {
            continue;
        };
        let dx = at[0] - center[0];
        let dy = at[1] - center[1];
        let dz = at[2] - center[2];
        if dx * dx + dy * dy + dz * dz > radius * radius {
            continue;
        }
        if let Some(victim) = host.living(affected) {
            // EntityToxicCloud.java:278-303: owner miniDamage/2, then 10.0 magic
            // for non-cosmical victims.
            report_bool(
                "living_hurt(cloud)",
                host.living_hurt(victim, mini / 2.0, "minecraft:mob_attack", attacker),
            );
            report_bool(
                "living_hurt(cloud magic)",
                host.living_hurt(victim, 10.0, "minecraft:magic", attacker),
            );
            if apply_potions {
                apply_effect(host, affected, "minecraft:wither", 300, 0);
                apply_effect(host, affected, "srp_core:coth", 3600, 0);
                apply_effect(host, affected, "srp_core:viral", 3600, 0);
            }
        }
    }
}

fn spawn_cloud(host: &mut dyn ServerHost, dim: &str, center: [f64; 3], owner: u32, radius: f32) {
    let Some(eid) = host.summon(dim, "srp_core:cloudtoxic", center, Compound::new()) else {
        eprintln!("SRP WARN: summon cloud refused");
        return;
    };
    if let Ok(mut state) = launched_projectiles().lock() {
        state.insert(
            eid,
            LaunchedProjectile {
                spawned_tick: TICK.load(Ordering::Relaxed),
                owner,
                fuse: 65,
                blast: radius,
                damage: 0.0,
                kind: SrpProjectile::CloudToxic,
                vel: [0.0; 3],
                accel: [0.0; 3],
                stage: 0,
                last_tick: 0,
                ground_ticks: 0,
                start: 0,
                burst: 0,
                host_id: 0,
                life_ticks: 0,
                payload: "",
            },
        );
    }
}

fn detonate_projectile(host: &mut dyn ServerHost, entity_id: u32, p: LaunchedProjectile) {
    let Some(entity) = host.entity(entity_id) else {
        return;
    };
    let Some(center) = entity.position(host as &dyn Host) else {
        return;
    };
    let Some(level) = entity.level(host as &dyn Host) else {
        return;
    };
    let dim = dimension_of(host as &dyn Host, entity);
    match p.kind {
        SrpProjectile::Bomb => {
            // EntityBomb.java:148-180: blast, direct damage + VIRA, then a cloud.
            let settings = ExplosionSettings::default();
            let attacker = host.entity(p.owner);
            report_result(
                "level.explode(bomb)",
                level.explode(
                    host,
                    attacker,
                    center,
                    p.blast,
                    false,
                    ExplosionInteraction::Mob,
                    settings,
                ),
            );
            let hit = area_damage(host, level, center, p.blast as f64, p.damage, p.owner);
            // EntityBomb.java:186-189: VIRA only on mobs that were actually damaged.
            for affected in hit {
                apply_effect(host, affected, "srp_core:viral", 300, 0);
            }
            spawn_cloud(host, &dim, center, p.owner, p.blast);
        }
        SrpProjectile::OrbBoom | SrpProjectile::OrbScary | SrpProjectile::OrbVoid => {
            // EntityOrbScary.java:196-221 / OrbBoom.java:160-195 / OrbVoid.java:229-258:
            // owner minimum damage x5, no block griefing.
            let damage = if p.damage > 0.0 {
                p.damage
            } else {
                orb_damage_value(owner_minimum_damage(host, p.owner))
            };
            let _ = area_damage(host, level, center, p.blast as f64 + 1.0, damage, p.owner);
            emit_particle(host, level, &SMOKE_KEY, center, [0.0; 3]);
            play_sound_at(
                host,
                level,
                center,
                "srp_core:orb.e",
                SoundSource::Hostile,
                1.0,
                1.0,
            );
        }
        SrpProjectile::Gore => {
            // EntityGore.java:139-181: landing places a gore block (type 1..6).
            // EntityGore.java:143-170 and 301-325: family by type, first free neighbour.
            let block = gore_block_for_type(p.stage);
            let at = [
                center[0].floor() as i32,
                center[1].floor() as i32,
                center[2].floor() as i32,
            ];
            let occupied = block_id_at(host, level, at)
                .map_or(false, |id| !natural_air_like(&id) && !id.contains("bush"));
            let pos = gore_placement_cell(at, occupied, entity_id as u64);
            let _ = set_block_safe(host, &dim, pos, block);
        }
        SrpProjectile::Biomass => {
            // EntityBiomass.java:258-291: COTH then spawn the configured parasite.
            for affected in entities_near(host, level, center, 2.0) {
                apply_effect(host, affected, "srp_core:coth", 200, 1);
            }
            // EntityBiomass.java:267-268: the parasite and its cost come from the
            // summoner's recovered config list (SRPConfigMobs.canra*MobList).
            if !p.payload.is_empty() {
                let _ = summon_srp(host, &dim, p.payload, center);
            }
        }
        SrpProjectile::Meteor => {
            // EntityMeteor.java:158-190: falloff damage, COTH, crater generator, orb.
            // EntityMeteor.java:276-283,167-173: damage = 450 * (1 - d^2/max^2).
            // 400 is the player-shake reach in line 167; the damage reach is config.
            for affected in entities_near(host, level, center, 800.0) {
                if let Some(other_at) = affected.position(host as &dyn Host) {
                    let dx = other_at[0] - center[0];
                    let dy = other_at[1] - center[1];
                    let dz = other_at[2] - center[2];
                    let dist_sq = dx * dx + dy * dy + dz * dz;
                    let damage = (meteor_damage_factor(dist_sq, 400.0) * 450.0) as f32;
                    if damage > 0.0 {
                        if let Some(victim) = host.living(affected) {
                            report_bool(
                                "living_hurt(meteor falloff)",
                                host.living_hurt(
                                    victim,
                                    damage,
                                    "minecraft:mob_attack",
                                    host.entity(p.owner),
                                ),
                            );
                        }
                    }
                    // EntityMeteor.java:173-175: COTH 1200/0 beyond 0.5 falloff.
                    if meteor_damage_factor(dist_sq, 800.0) > 0.5 {
                        apply_effect(host, affected, "srp_core:coth", 1200, 0);
                    }
                }
            }
            let settings = ExplosionSettings::default();
            let attacker = host.entity(p.owner);
            report_result(
                "level.explode(meteor)",
                level.explode(
                    host,
                    attacker,
                    center,
                    p.blast,
                    false,
                    ExplosionInteraction::Block,
                    settings,
                ),
            );
            let origin = centered_structure_origin("srp_core:meteor", center);
            let (_, failed) = place_structure(
                host,
                &dim,
                "srp_core:meteor",
                origin,
                (tick_seed() % 4) as u32,
            );
            if failed > 0 {
                eprintln!("SRP WARN: meteor structure: {failed} cells refused");
            }
        }
        SrpProjectile::Other => {
            let _ = area_damage(host, level, center, p.blast as f64, p.damage, p.owner);
        }
        SrpProjectile::CloudToxic
        | SrpProjectile::Remain
        | SrpProjectile::Scent
        | SrpProjectile::Nade
        | SrpProjectile::Wave
        | SrpProjectile::WaveShock => {}
    }
    report_bool("entity.discard(detonate)", entity.discard(host));
}

// Returns false only when the entity is gone or has detonated itself.
fn tick_launched_projectile(
    host: &mut dyn ServerHost,
    entity_id: u32,
    p: &mut LaunchedProjectile,
    now: u64,
) -> bool {
    let Some(entity) = host.entity(entity_id) else {
        return false;
    };
    let Some(at) = entity.position(host as &dyn Host) else {
        return true;
    };
    let Some(level) = entity.level(host as &dyn Host) else {
        return true;
    };
    let age = now.saturating_sub(p.spawned_tick);
    let grounded = is_grounded(host, level, at);
    match p.kind {
        SrpProjectile::Bomb | SrpProjectile::Gore => {
            // EntityBomb.java:90-105 / EntityGore.java:78-96: -0.04 gravity, 0.98 drag,
            // ground bounce (x/z *0.7, y *-0.5), all written back through set_velocity.
            let mut v = p.vel;
            if !grounded {
                v[1] -= 0.04;
            }
            v[0] *= 0.98;
            v[1] *= 0.98;
            v[2] *= 0.98;
            // EntityGore.java:87-90 has no vertical bounce; EntityBomb.java:106-109 does.
            if grounded {
                v[0] *= 0.7;
                v[2] *= 0.7;
                if p.kind == SrpProjectile::Bomb {
                    v[1] *= -0.5;
                }
            }
            report_bool(
                "entity.set_velocity(ballistic)",
                entity.set_velocity(host, v),
            );
            p.vel = v;
            if p.kind == SrpProjectile::Gore {
                if age % 5 == 0 && !grounded {
                    emit_particle(host, level, &SPELL_KEY, at, [0.0; 3]);
                }
                let cell = [
                    at[0].floor() as i32,
                    at[1].floor() as i32,
                    at[2].floor() as i32,
                ];
                if age % 20 == 0
                    && block_id_at(host, level, cell).map_or(false, |id| id.contains("water"))
                {
                    report_bool("entity.discard(gore water)", entity.discard(host));
                    return false;
                }
                // EntityGore.java:133-165: the first grounded tick places the gore block.
                if grounded {
                    p.ground_ticks = p.ground_ticks.saturating_add(1);
                    if p.ground_ticks >= 1 {
                        detonate_projectile(host, entity_id, *p);
                        return false;
                    }
                }
            }
        }
        SrpProjectile::Meteor => {
            // EntityMeteor.java:71-74,114-135: normalized acceleration 0.1, velocity
            // damping 0.95, impact at y<=0 or after 1200 ticks.
            let mut v = p.vel;
            v[0] = v[0] * 0.95 + p.accel[0];
            v[1] = v[1] * 0.95 + p.accel[1];
            v[2] = v[2] * 0.95 + p.accel[2];
            report_bool("entity.set_velocity(meteor)", entity.set_velocity(host, v));
            p.vel = v;
            if age % 4 == 0 {
                emit_particle(
                    host,
                    level,
                    &SMOKE_KEY,
                    [at[0], at[1] + 0.5, at[2]],
                    [0.0; 3],
                );
            }
            if at[1] <= 0.0 || age >= 1200 {
                detonate_projectile(host, entity_id, *p);
                return false;
            }
        }
        SrpProjectile::OrbScary | SrpProjectile::OrbBoom | SrpProjectile::OrbVoid => {
            // EntityOrbVoid.java:144-160: follow a living owner at owner y+height+offset.
            if let Some(owner) = host.entity(p.owner) {
                if let Some(owner_at) = owner.position(host as &dyn Host) {
                    let offset = if p.kind == SrpProjectile::OrbVoid {
                        owner.dimensions(host as &dyn Host).map_or(10.0, |d| d[1]) + 10.0
                    } else {
                        0.0
                    };
                    let target = [owner_at[0], owner_at[1] + offset, owner_at[2]];
                    report_bool(
                        "entity.teleport_to(orb follow)",
                        entity.teleport_to(host, target, None),
                    );
                }
            }
            emit_particle(host, level, &PORTAL_KEY, at, [0.0; 3]);
            // EntityOrbBoom.java:199-220 / EntityOrbScary.java:224-253: a 10-tick
            // pulse once ignition is over.
            let ignition = age.saturating_sub(p.start as u64).min(p.fuse as u64) as f64;
            let orb_ignited = age >= (p.start + p.fuse) as u64;
            if orb_ignited && age % ORB_PULSE_TICKS == 0 {
                let mini = owner_minimum_damage(host, p.owner);
                let owner_kind = host
                    .entity(p.owner)
                    .map(|e| kind_str(host as &dyn Host, e))
                    .unwrap_or_default();
                let effects = srp_orb_effects::orb_effects_for(&owner_kind);
                // EntityOrbVoid.java:63,288 scans a 40-block AABB; the others use
                // their grown bounding box.
                let scan_radius = if p.kind == SrpProjectile::OrbVoid {
                    VOID_PULL_RADIUS
                } else {
                    // EntityOrbBoom.java:161-173 grows the AABB during ignition.
                    p.blast as f64 + 1.0 + ignition
                };
                let nearby = entities_near(host, level, at, scan_radius);
                let mobs = nearby.len();
                for affected in nearby {
                    if affected.id() == p.owner {
                        continue;
                    }
                    let is_parasite =
                        kind_str(host as &dyn Host, affected).starts_with("srp_core:");
                    match p.kind {
                        SrpProjectile::OrbBoom => {
                            // EntityOrbBoom.java:225-234: father attack, else flat 10 magic.
                            if !is_parasite {
                                let damage = if host.entity(p.owner).is_some() {
                                    mini
                                } else {
                                    10.0
                                };
                                if let Some(victim) = host.living(affected) {
                                    report_bool(
                                        "living_hurt(orbboom pulse)",
                                        host.living_hurt(
                                            victim,
                                            damage,
                                            "minecraft:mob_attack",
                                            host.entity(p.owner),
                                        ),
                                    );
                                }
                            }
                        }
                        SrpProjectile::OrbScary => {
                            // EntityPMalleable.java:523-552: miniDamage*0.5 attack,
                            // then COTH 1200/3 + wither 100/0 even on parasites.
                            if !is_parasite {
                                if let Some(victim) = host.living(affected) {
                                    report_bool(
                                        "living_hurt(orbscary pulse)",
                                        host.living_hurt(
                                            victim,
                                            mini * 0.5,
                                            "minecraft:mob_attack",
                                            host.entity(p.owner),
                                        ),
                                    );
                                }
                            }
                            apply_effect(host, affected, "srp_core:coth", 1200, 3);
                            apply_effect(host, affected, "minecraft:wither", 100, 0);
                            // EntityOrbScary.java:252-265: with no father the held
                            // item takes a 100-tick cooldown.
                            if !is_parasite && host.entity(p.owner).is_none() {
                                let affected_id = affected.id();
                                for pl in host.players().server_players() {
                                    if pl.entity().id() != affected_id {
                                        continue;
                                    }
                                    if let Some(slot) = pl.selected_slot(host as &dyn Host) {
                                        let stack = pl
                                            .inventory_slots(host as &dyn Host)
                                            .and_then(|slots| {
                                                slots
                                                    .into_iter()
                                                    .find(|(index, _)| *index == slot as u32)
                                            })
                                            .map(|(_, stack)| stack);
                                        if let Some(stack) = stack {
                                            let group = host.item_cooldown_group(&stack);
                                            let _ = pl.set_item_cooldown(host, &group, 100);
                                        }
                                    }
                                    break;
                                }
                            }
                            if let Some(effects) = effects {
                                orb_apply_effects(host, affected, p.owner, effects, mobs);
                            }
                        }
                        SrpProjectile::OrbVoid => {
                            // EntityOrbVoid.java:303-328: pull, teleport under
                            // squared distance 4, damage under squared distance 25.
                            let Some(other_at) = affected.position(host as &dyn Host) else {
                                continue;
                            };
                            let dx = at[0] - other_at[0];
                            let dy = at[1] - other_at[1];
                            let dz = at[2] - other_at[2];
                            let dist_sq = dx * dx + dy * dy + dz * dz;
                            let distance = dist_sq.sqrt();
                            if dist_sq < 4.0 {
                                report_bool(
                                    "entity.teleport_to(void pull)",
                                    affected.teleport_to(host, at, None),
                                );
                                report_bool(
                                    "entity.set_velocity(void pull zero)",
                                    affected.set_velocity(host, [0.0; 3]),
                                );
                            } else if distance > 0.0 {
                                let velocity =
                                    affected.velocity(host as &dyn Host).unwrap_or([0.0; 3]);
                                let pull = [
                                    velocity[0] + dx / distance * VOID_PULL_STRENGTH,
                                    velocity[1] + dy / distance * VOID_PULL_STRENGTH,
                                    velocity[2] + dz / distance * VOID_PULL_STRENGTH,
                                ];
                                report_bool(
                                    "entity.set_velocity(void pull)",
                                    affected.set_velocity(host, pull),
                                );
                            }
                            if dist_sq < VOID_DAMAGE_RADIUS && host.entity(p.owner).is_some() {
                                if let Some(victim) = host.living(affected) {
                                    report_bool(
                                        "living_hurt(void pull)",
                                        host.living_hurt(
                                            victim,
                                            mini / 10.0,
                                            "minecraft:mob_attack",
                                            host.entity(p.owner),
                                        ),
                                    );
                                    report_bool(
                                        "living_hurt(void magic)",
                                        host.living_hurt(
                                            victim,
                                            10.0,
                                            "minecraft:magic",
                                            host.entity(p.owner),
                                        ),
                                    );
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        SrpProjectile::CloudToxic => {
            let radius = (p.blast as f64 - age as f64 * (p.blast as f64 / 60.0)).max(0.5);
            cloud_tick(host, level, at, radius, p.owner, age);
            if age % 2 == 0 {
                emit_particle(host, level, &SPELL_KEY, at, [0.0; 3]);
            }
        }
        SrpProjectile::Biomass => {
            // EntityBiomass.java:181-196: COTH 200/1 every 10 ticks, fuse only on ground.
            if age % 10 == 0 {
                for affected in entities_near(host, level, at, 2.0) {
                    apply_effect(host, affected, "srp_core:coth", 200, 1);
                }
            }
            if grounded {
                p.ground_ticks += 1;
            }
            // EntityBiomass.java:185-195: after tick 200 the fuse also drains while airborne.
            if age >= 200 {
                p.ground_ticks += 1;
            }
            if p.ground_ticks >= 80 {
                detonate_projectile(host, entity_id, *p);
                return false;
            }
        }
        SrpProjectile::Scent => {
            // EntityParasiticScent.java:114-147: SCENT_HOST_TAG makes the choice
            // once (currentL % 20 == 0 && >= 300); the host is not re-selected or
            // re-buffed each pulse, and dies with the scent. currentL is the age.
            // EntityParasiticScent.java:108-146: currentL, not wall age, drives the phases.
            if p.ground_ticks < SCENT_LIFE_TICKS {
                p.ground_ticks += 1;
            }
            let (phase_i, danger) = scent_phase(p.ground_ticks, p.fuse, p.stage == 0);
            p.fuse = danger;
            if !phase_i {
                p.stage = 5;
                p.ground_ticks = p.ground_ticks.saturating_sub(20);
            }
            if p.ground_ticks == 0 {
                restore_scent_host(host, p.host_id);
                report_bool("entity.discard(scent life)", entity.discard(host));
                return false;
            }
            if scent_should_select_host(p.ground_ticks as u64, p.host_id) {
                let hosts: Vec<_> = entities_near(host, level, at, 80.0)
                    .into_iter()
                    .filter(|e| kind_str(host as &dyn Host, *e).starts_with("srp_core:"))
                    .collect();
                if let Some(host_parasite) = hosts.first() {
                    p.host_id = host_parasite.id();
                    apply_effect(
                        host,
                        *host_parasite,
                        "minecraft:blindness",
                        scent_blindness_duration(p.ground_ticks as u64),
                        SCENT_BLINDNESS_AMPLIFIER,
                    );
                    // EntityParasiticScent.java:145-159: max health x10 and a
                    // full heal, restored when the scent goes.
                    if let Some(living) = host.living(*host_parasite) {
                        if let Some(max) = living.max_health(host) {
                            let original = max as f64;
                            if living.set_attribute_base(
                                host,
                                "minecraft:max_health",
                                original * 10.0,
                            ) {
                                let _ = living.set_health(host, (original * 10.0) as f32);
                                if let Ok(mut map) = scent_host_buff().lock() {
                                    map.insert(p.host_id, original);
                                }
                            }
                        }
                    }
                } else {
                    eprintln!("SRP WARN: scent #{entity_id} found no parasite host at age {age}");
                }
            }
            if p.host_id != 0
                && host
                    .entity(p.host_id)
                    .and_then(|e| host.living(e))
                    .is_none()
            {
                eprintln!(
                    "SRP WARN: scent #{entity_id} host #{} died; despawning",
                    p.host_id
                );
                restore_scent_host(host, p.host_id);
                report_bool("entity.discard(scent host dead)", entity.discard(host));
                return false;
            }
            // Phase II: activity rises with a nearby target and waves spawn once
            // it reaches scentSpawnWaves (12) (EntityParasiticScent.java:289-331,
            // 555-596). The reference wave table is not carried yet; the phase
            // spawn table stands in.
            if p.stage == 5 {
                let target = scent_nearest_player(host, at, 64.0);
                let active = {
                    let mut map = scent_active().lock().unwrap_or_else(|e| e.into_inner());
                    let a = map.entry(entity_id).or_insert(0);
                    if target.is_some() {
                        *a = (*a + 1).min(50);
                    } else if age % 80 == 0 {
                        *a = a.saturating_sub(1);
                    }
                    *a
                };
                if active >= 12 && age % 40 == 0 {
                    if let Some((_, target_at)) = target {
                        // EntityParasiticScent.java:555-596: level from danger,
                        // min..max mobs per wave, 7..16 blocks from the target.
                        // Waves are collapsed into one trigger (no deferred scheduler),
                        // but min/max wave counts scale the total spawn.
                        let level = srp_scent_tables::level_for_danger(p.fuse as i32);
                        let span = (level.max_mobs - level.min_mobs + 1).max(1) as u64;
                        let waves_span = (level.max_waves - level.min_waves + 1).max(1) as u64;
                        let waves = level.min_waves as u64 + (age / 40 + entity_id as u64) % waves_span;
                        let count_per_wave = level.min_mobs as u64 + (age / 40 + entity_id as u64) % span;
                        let total = (count_per_wave * waves).min(24);
                        if level.level <= 8 {
                            for i in 0..total {
                                let mob = level.mobs[((age / 40 + i) as usize) % level.mobs.len()];
                                let angle = (entity_id as f64) * 0.7 + i as f64;
                                let dist = 7.0 + ((entity_id as u64 + i) % 10) as f64;
                                let _ = summon_srp(
                                    host,
                                    "minecraft:overworld",
                                    mob,
                                    [
                                        target_at[0] + angle.cos() * dist,
                                        target_at[1],
                                        target_at[2] + angle.sin() * dist,
                                    ],
                                );
                            }
                        }
                    }
                }
            }
        }
        SrpProjectile::Remain => {
            // EntityRemain.java:45-59: every 20 ticks the remain requires a gore block
            // and a configured parasite id. The growth constants are config keys
            // (canraadaptedremainplus/goal), not literals in the CFR corpus.
            if age % 20 == 0 {
                let cell = [
                    at[0].floor() as i32,
                    at[1].floor() as i32,
                    at[2].floor() as i32,
                ];
                let on_gore =
                    block_id_at(host, level, cell).map_or(false, |id| id.contains("gore"));
                if !on_gore {
                    report_bool("entity.discard(remain no gore)", entity.discard(host));
                    return false;
                }
            }
        }
        SrpProjectile::Nade => {
            // EntityNade.java:78-85,137-160,178-194: after tick 3 a burst repeats
            // each tick until timerDDD > startState (60 default).
            if nade_should_burst(age, p.stage) {
                let damage = owner_minimum_damage(host, p.owner) + p.damage.max(0.0);
                // AABB half-width grows 0.8/tick during ignition (half of it per side).
                let radius = 0.5 + age.saturating_sub(3) as f64 * 0.4;
                for affected in entities_near(host, level, at, radius) {
                    if kind_str(host as &dyn Host, affected).starts_with("srp_core:") {
                        continue;
                    }
                    if let Some(victim) = host.living(affected) {
                        report_bool(
                            "living_hurt(nade burst)",
                            host.living_hurt(
                                victim,
                                damage,
                                "minecraft:explosion",
                                host.entity(p.owner),
                            ),
                        );
                    }
                }
                p.stage = p.stage.saturating_add(1);
            }
            if age > 60 {
                report_bool("entity.discard(nade)", entity.discard(host));
                return false;
            }
        }
        SrpProjectile::Wave | SrpProjectile::WaveShock => {
            // EntityWave.java:85-106 and EntityWaveShock.java:117-140: the AABB is
            // width/2 + expansion; only non-parasite lives are hit. setDamages uses
            // owner attack * 0.3 (EntityHost.java:539, EntityShyco.java:398).
            let life = if p.life_ticks > 0 {
                p.life_ticks
            } else if p.kind == SrpProjectile::Wave {
                WAVE_LIFE_TICKS
            } else {
                WAVE_SHOCK_LIFE_TICKS
            };
            let radius = if p.kind == SrpProjectile::Wave {
                1.15
            } else {
                3.05
            };
            if age > life {
                report_bool("entity.discard(wave lifetime)", entity.discard(host));
                return false;
            }
            let speed = entity.velocity(host as &dyn Host).unwrap_or([0.0; 3]);
            let stationary = speed[0].abs() < 1e-6 && speed[2].abs() < 1e-6;
            if stationary && age > 20 {
                report_bool("entity.discard(wave stationary)", entity.discard(host));
                return false;
            }
            for affected in entities_near(host, level, at, radius) {
                if kind_str(host as &dyn Host, affected).starts_with("srp_core:") {
                    continue;
                }
                if let Some(victim) = host.living(affected) {
                    report_bool(
                        "living_hurt(wave)",
                        host.living_hurt(
                            victim,
                            p.damage,
                            "minecraft:mob_attack",
                            host.entity(p.owner),
                        ),
                    );
                }
            }
        }
        SrpProjectile::Other => {}
    }
    p.last_tick = now;
    true
}

fn resolve_due_projectiles(host: &mut dyn ServerHost) {
    let now = TICK.load(Ordering::Relaxed);
    let all: Vec<(u32, LaunchedProjectile)> = {
        let Ok(mut state) = launched_projectiles().lock() else {
            return;
        };
        let entries: Vec<_> = state.iter().map(|(id, p)| (*id, *p)).collect();
        state.clear();
        entries
    };
    for (entity_id, mut launched) in all {
        let age = now.saturating_sub(launched.spawned_tick);
        // The scent's fuse field carries dangerToUs; its life is the tick-side phase machine.
        // Orbs live through wait(start) -> ignite(fuse) -> burst(burst).
        let due = if matches!(
            launched.kind,
            SrpProjectile::OrbScary | SrpProjectile::OrbBoom | SrpProjectile::OrbVoid
        ) {
            age >= (launched.start + launched.fuse + launched.burst) as u64
        } else {
            launched.kind != SrpProjectile::Scent
                && projectile_due(now, launched.spawned_tick, launched.fuse)
        };
        if due {
            detonate_projectile(host, entity_id, launched);
            continue;
        }
        if tick_launched_projectile(host, entity_id, &mut launched, now) {
            if let Ok(mut state) = launched_projectiles().lock() {
                state.insert(entity_id, launched);
            }
        }
    }
}

/// EntityCruxA.throwBlock (:398-467) throws a floor block as an
/// EntityFallingBlock followed by an EntityDamage (10 + hardness). The port
/// keeps the flight (gravity 0.04, drag 0.98) and applies the damage on impact.
struct ThrownBlock {
    dim: String,
    pos: [f64; 3],
    vel: [f64; 3],
    damage: f32,
    owner: u32,
    age: i32,
}

static THROWN_BLOCKS: OnceLock<Mutex<Vec<ThrownBlock>>> = OnceLock::new();

fn thrown_blocks() -> &'static Mutex<Vec<ThrownBlock>> {
    THROWN_BLOCKS.get_or_init(|| Mutex::new(Vec::new()))
}

fn push_thrown_block_signal(owner: u32, target: u32, pos: [i32; 3], damage: f32) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::ThrownBlock,
        entity: owner,
        target,
        payload: "",
        pos,
        value: 0,
        vec: [damage as f64, 0.0, 0.0],
    });
}

fn push_orb_scary_signal(owner: u32, target: u32, payload: &'static str) {
    let Ok(mut q) = goal_signals().lock() else {
        return;
    };
    if q.len() >= GOAL_SIGNAL_CAP {
        q.pop_front();
    }
    q.push_back(GoalSignal {
        kind: GoalSignalKind::OrbScary,
        entity: owner,
        target,
        payload,
        pos: [0; 3],
        value: 0,
        vec: [0.0; 3],
    });
}

/// One tick of each thrown block: the falling block's gravity and drag, then
/// the EntityDamage impact on the first solid cell or living non-parasite.
fn tick_thrown_blocks(host: &mut dyn ServerHost) {
    let all: Vec<ThrownBlock> = {
        let Ok(mut list) = thrown_blocks().lock() else {
            return;
        };
        std::mem::take(&mut *list)
    };
    if all.is_empty() {
        return;
    }
    let mut kept = Vec::with_capacity(all.len());
    for mut b in all {
        let Some(level) = host.level(&b.dim) else {
            continue;
        };
        b.vel[1] -= 0.04;
        b.vel[0] *= 0.98;
        b.vel[1] *= 0.98;
        b.vel[2] *= 0.98;
        b.pos[0] += b.vel[0];
        b.pos[1] += b.vel[1];
        b.pos[2] += b.vel[2];
        b.age += 1;
        let cell = [
            b.pos[0].floor() as i32,
            b.pos[1].floor() as i32,
            b.pos[2].floor() as i32,
        ];
        let solid = block_id_at(host, level, cell).map_or(false, |id| !is_air_name(&id));
        let hit_mob = entities_near(host, level, b.pos, 0.7)
            .iter()
            .any(|e| {
                e.id() != b.owner
                    && host.living(*e).is_some()
                    && !kind_str(host as &dyn Host, *e).starts_with("srp_core:")
            });
        if solid || hit_mob || b.age > 100 {
            let attacker = host.entity(b.owner);
            let victims = entities_near(host, level, b.pos, 1.0);
            for affected in victims {
                if kind_str(host as &dyn Host, affected).starts_with("srp_core:") {
                    continue;
                }
                if let Some(victim) = host.living(affected) {
                    let _ = host.living_hurt(victim, b.damage, "minecraft:mob_attack", attacker);
                }
            }
            continue;
        }
        kept.push(b);
    }
    if let Ok(mut list) = thrown_blocks().lock() {
        list.extend(kept);
    }
}

fn drain_goal_signals(host: &mut dyn ServerHost) {
    resolve_due_projectiles(host);
    tick_thrown_blocks(host);
    let signals: Vec<GoalSignal> = {
        let Ok(mut q) = goal_signals().lock() else {
            return;
        };
        q.drain(..).collect()
    };
    for signal in signals {
        let Some(ent) = host.entity(signal.entity) else {
            continue;
        };
        let Some(target) = host.entity(signal.target) else {
            continue;
        };
        let kind = kind_str(host as &dyn Host, ent);
        let Some(pos) = target.position(host as &dyn Host) else {
            continue;
        };
        match signal.kind {
            GoalSignalKind::Melee => {
                let (base_dmg, _) = declared_damage_and_speed(&kind);
                // EntityParasiteBase.java:892-894: VIRA multiplies parasite melee
                // damage by (amplifier+1).
                let vira = effect_amplifier(host, ent, "srp_core:viral").map_or(1, |a| a + 1);
                let dmg = base_dmg * vira as f32;
                if let (Some(attacker), Some(victim)) = (host.living(ent), host.living(target)) {
                    let _ = host.living_hurt(
                        victim,
                        dmg,
                        "minecraft:mob_attack",
                        Some(attacker.entity()),
                    );
                }
            }
            GoalSignalKind::Ranged => {
                let Some(projectile) = ranged_projectile_for(&kind) else {
                    if let Ok(mut seen) = unmapped_ranged().lock() {
                        if seen.insert(kind.clone()) {
                            eprintln!("SRP: no ranged projectile mapping for {kind}; skipping");
                        }
                    }
                    continue;
                };
                let tuning = projectile_tuning(&kind, projectile);
                let now = TICK.load(Ordering::Relaxed);
                if let Ok(last) = last_ranged_ticks().lock() {
                    if let Some(previous) = last.get(&signal.entity) {
                        if now.saturating_sub(*previous) < tuning.cooldown_ticks {
                            continue;
                        }
                    }
                }
                if let (Ok(id), Ok(snowball), Some(owner)) = (
                    Identifier::parse(projectile),
                    Identifier::parse("minecraft:snowball"),
                    host.living(ent),
                ) {
                    if let Some(key) = host.item_key(&snowball) {
                        let stack = ItemStack::of(key);
                        if let Some(shot) = host.spawn_projectile_from_rotation(
                            owner,
                            &id,
                            &stack,
                            tuning.offset,
                            tuning.power,
                            tuning.inaccuracy,
                        ) {
                            if let Ok(mut last) = last_ranged_ticks().lock() {
                                last.insert(signal.entity, now);
                            }
                            if tuning.fuse > 0
                                || projectile_kind(projectile) == SrpProjectile::Meteor
                                || projectile_kind(projectile) == SrpProjectile::Biomass
                            {
                                let (damage, _) = declared_damage_and_speed(&kind);
                                let behavior = projectile_kind(projectile);
                                let (orb_start, orb_ignite, orb_burst) =
                                    orb_lifecycle(behavior, &kind);
                                let from = ent.position(host as &dyn Host).unwrap_or(pos);
                                let (vel, accel) =
                                    launch_motion(behavior, now, signal.entity, from, pos);
                                if let Ok(mut state) = launched_projectiles().lock() {
                                    state.insert(
                                        shot.entity().id(),
                                        LaunchedProjectile {
                                            spawned_tick: now,
                                            owner: signal.entity,
                                            fuse: if matches!(
                                                behavior,
                                                SrpProjectile::OrbBoom
                                                    | SrpProjectile::OrbScary
                                                    | SrpProjectile::OrbVoid
                                            ) {
                                                orb_ignite
                                            } else {
                                                tuning.fuse
                                            },
                                            blast: tuning.blast,
                                            damage: damage * tuning.damage_scale,
                                            kind: behavior,
                                            vel,
                                            accel,
                                            stage: if behavior == SrpProjectile::Gore {
                                                1
                                            } else {
                                                0
                                            },
                                            last_tick: now,
                                            ground_ticks: 0,
                                            start: orb_start,
                                            burst: orb_burst,
                                            host_id: 0,
                                            life_ticks: 0,
                                            payload: "",
                                        },
                                    );
                                }
                                if vel != [0.0; 3] {
                                    report_bool(
                                        "entity.set_velocity(ranged launch)",
                                        shot.entity().set_velocity(host, vel),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            GoalSignalKind::Infect => {
                let dim = entity_dim_name(host, signal.entity);
                let block = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                let _ = set_block_safe(host, &dim, block, "srp_core:infestedrubble");
            }
            GoalSignalKind::Summon => {
                let dim = entity_dim_name(host, signal.entity);
                let mob = if kind
                    .rsplit(':')
                    .next()
                    .unwrap_or(&kind)
                    .starts_with("beckon")
                {
                    let stage = nexus_stage(&kind).unwrap_or(1);
                    let owner_at = host
                        .entity(signal.entity)
                        .and_then(|e| e.position(host as &dyn Host))
                        .unwrap_or(pos);
                    let ca = beckon_ca_extra(host, owner_at, stage);
                    match beckon_pick(
                        stage,
                        signal.entity,
                        TICK.load(Ordering::Relaxed),
                        owner_at[1] + 3.0 <= pos[1],
                        ca,
                    ) {
                        Some(mob) => mob,
                        None => continue,
                    }
                } else {
                    "srp_core:pri_vermin"
                };
                let _ = summon_srp(host, &dim, mob, pos);
            }
            GoalSignalKind::Upgrade => {
                let dim = entity_dim_name(host, signal.entity);
                if !signal.payload.is_empty() && summon_srp(host, &dim, signal.payload, pos) {
                    if let Some(old) = host.entity(signal.entity) {
                        let _ = old.discard(host);
                    }
                }
            }
            GoalSignalKind::Dig => {
                let block = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                if let Some(level) = host
                    .entity(signal.entity)
                    .and_then(|entity| entity.level(host as &dyn Host))
                {
                    let _ = level.destroy_block(host, block, true, None, false);
                }
            }
            GoalSignalKind::AreaEffect => {
                let key = kind.rsplit(':').next().unwrap_or(&kind);
                let Some((_, _, range, effects)) =
                    SRP_AREA_EFFECT_GOALS.iter().find(|(id, ..)| *id == key)
                else {
                    continue;
                };
                let block = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                let Some(level) = ent.level(host as &dyn Host) else {
                    continue;
                };
                let range = *range;
                let nearby = level
                    .entities_in(
                        host as &dyn Host,
                        [
                            block[0] as f64 - range,
                            block[1] as f64 - range,
                            block[2] as f64 - range,
                        ],
                        [
                            block[0] as f64 + 1.0 + range,
                            block[1] as f64 + 1.0 + range,
                            block[2] as f64 + 1.0 + range,
                        ],
                    )
                    .unwrap_or_default();
                for other in nearby {
                    if other.id() == ent.id()
                        || !kind_str(host as &dyn Host, other).starts_with("srp_core:")
                        || host.living(other).is_none()
                    {
                        continue;
                    }
                    for raw in *effects {
                        if let Some((duration, amplifier, effect)) = parse_area_effect(raw) {
                            apply_effect_flags(
                                host, other, effect, duration, amplifier, false, false,
                            );
                        }
                    }
                }
            }
            GoalSignalKind::SpecialAreaEffect => {
                let block = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                let range = signal.vec[1];
                let y_range = signal.vec[2];
                let Some(level) = ent.level(host as &dyn Host) else {
                    continue;
                };
                let nearby = level
                    .entities_in(
                        host as &dyn Host,
                        [
                            block[0] as f64 - range,
                            block[1] as f64 - y_range,
                            block[2] as f64 - range,
                        ],
                        [
                            block[0] as f64 + 1.0 + range,
                            block[1] as f64 + 1.0 + y_range,
                            block[2] as f64 + 1.0 + range,
                        ],
                    )
                    .unwrap_or_default();
                for other in nearby {
                    if other.id() == ent.id()
                        || !kind_str(host as &dyn Host, other).starts_with("srp_core:")
                        || host.living(other).is_none()
                    {
                        continue;
                    }
                    apply_effect_flags(
                        host,
                        other,
                        signal.payload,
                        signal.value,
                        signal.vec[0] as i32,
                        false,
                        false,
                    );
                }
            }
            GoalSignalKind::Velocity => {
                let delta: f64 = signal.payload.parse().unwrap_or(0.0);
                let add = if signal.vec != [0.0; 3] {
                    signal.vec
                } else {
                    [0.0, delta, 0.0]
                };
                if add != [0.0; 3] {
                    if let Some(v) = ent.velocity(host as &dyn Host) {
                        let _ = ent.set_velocity(host, [
                            v[0] + add[0],
                            v[1] + add[1],
                            v[2] + add[2],
                        ]);
                    }
                }
            }
            GoalSignalKind::BreakProgress => {
                let Some(level) = ent.level(host as &dyn Host) else {
                    continue;
                };
                let _ = level.set_break_progress(host, ent.id() as i32, signal.pos, signal.value);
            }
            GoalSignalKind::DestroyBlock => {
                let Some(level) = ent.level(host as &dyn Host) else {
                    continue;
                };
                let _ = level.destroy_block(host, signal.pos, true, None, false);
            }
            GoalSignalKind::Sound => {
                let (volume, pitch) = if signal.vec[0] != 0.0 {
                    (signal.vec[0] as f32, signal.vec[1] as f32)
                } else {
                    (2.0, 1.0)
                };
                let _ = ent.play_sound(host, signal.payload, volume, pitch);
            }
            GoalSignalKind::LeapImpact => {
                let (base_dmg, _) = declared_damage_and_speed(&kind);
                // EntityParasiteBase.java:892-894: VIRA multiplies melee damage.
                let vira = effect_amplifier(host, ent, "srp_core:viral").map_or(1, |a| a + 1);
                let dmg = base_dmg * vira as f32;
                let Some(level) = ent.level(host as &dyn Host) else {
                    continue;
                };
                let Some(attacker) = host.living(ent) else {
                    continue;
                };
                let center = [
                    signal.pos[0] as f64,
                    signal.pos[1] as f64,
                    signal.pos[2] as f64,
                ];
                let r = signal.value as f64;
                let victims = level
                    .entities_in(
                        host as &dyn Host,
                        [center[0] - r, center[1] - 2.0, center[2] - r],
                        [center[0] + 1.0 + r, center[1] + 3.0, center[2] + 1.0 + r],
                    )
                    .unwrap_or_default();
                for mob in victims {
                    if mob.id() == signal.entity
                        || kind_str(host as &dyn Host, mob).starts_with("srp_core:")
                    {
                        continue;
                    }
                    let Some(vpos) = mob.position(host as &dyn Host) else {
                        continue;
                    };
                    let Some(victim) = host.living(mob) else {
                        continue;
                    };
                    // LivingEntity.knockback: halve the motion, then push
                    // away from the attacker and up by the strength.
                    let strength = 2.5f64;
                    let x_ratio = center[0] - vpos[0];
                    let z_ratio = center[2] - vpos[2];
                    let f = (x_ratio * x_ratio + z_ratio * z_ratio).sqrt();
                    if f > 0.0 {
                        if let Some(v) = mob.velocity(host as &dyn Host) {
                            let mut next = [v[0] / 2.0, v[1] / 2.0, v[2] / 2.0];
                            next[0] -= x_ratio / f * strength;
                            next[1] += strength;
                            next[2] -= z_ratio / f * strength;
                            next[1] = next[1].min(0.4);
                            let _ = mob.set_velocity(host, next);
                        }
                    }
                    let _ = host.living_hurt(
                        victim,
                        dmg,
                        "minecraft:mob_attack",
                        Some(attacker.entity()),
                    );
                }
            }
            GoalSignalKind::SummonBiomass => {
                let dim = entity_dim_name(host, signal.entity);
                let Some(eid) = host.summon(
                    &dim,
                    "srp_core:biomass",
                    signal.vec,
                    Compound::new(),
                ) else {
                    eprintln!("SRP WARN: summon biomass refused");
                    continue;
                };
                let tuning = projectile_tuning("", "biomass");
                let now = TICK.load(Ordering::Relaxed);
                if let Ok(mut state) = launched_projectiles().lock() {
                    state.insert(
                        eid,
                        LaunchedProjectile {
                            spawned_tick: now,
                            owner: signal.entity,
                            fuse: 80,
                            blast: tuning.blast,
                            damage: tuning.blast,
                            kind: SrpProjectile::Biomass,
                            vel: [0.0; 3],
                            accel: [0.0; 3],
                            stage: 0,
                            last_tick: now,
                            ground_ticks: 0,
                            start: 0,
                            burst: 0,
                            host_id: 0,
                            life_ticks: 0,
                            payload: signal.payload,
                        },
                    );
                }
                if let Ok(mut map) = summon_children().lock() {
                    map.entry(signal.entity)
                        .or_default()
                        .push((eid, signal.value));
                }
            }
            GoalSignalKind::PullBall => {
                let Some(owner) = host.entity(signal.entity) else {
                    continue;
                };
                let Some(target) = host.entity(signal.target) else {
                    continue;
                };
                let (Some(op), Some(tp), Some(obox), Some(tbox)) = (
                    owner.position(host as &dyn Host),
                    target.position(host as &dyn Host),
                    owner.bounding_box(host as &dyn Host),
                    target.bounding_box(host as &dyn Host),
                ) else {
                    continue;
                };
                let eye = [op[0], op[1] + (obox[1][1] - obox[0][1]) * 0.85, op[2]];
                let center = [
                    tp[0],
                    tp[1] + (tbox[1][1] - tbox[0][1]) * 0.5,
                    tp[2],
                ];
                let dx = center[0] - eye[0];
                let dy = center[1] - eye[1];
                let dz = center[2] - eye[2];
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                if len < 1.0e-4 {
                    continue;
                }
                let id = PULL_NEXT_ID.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut map) = pull_balls().lock() {
                    map.insert(
                        id,
                        PullBall {
                            owner: signal.entity,
                            pos: eye,
                            motion: [0.0; 3],
                            accel: [dx / len * 0.1, dy / len * 0.1, dz / len * 0.1],
                            age: 0,
                            factor: signal.vec[0],
                            nausea_amp: signal.value,
                            nausea_duration: signal.vec[1] as i32,
                            kind: match signal.payload {
                                "alafha" => FireballKind::Alafha,
                                "dragon" => FireballKind::DragonE,
                                _ => FireballKind::Pull,
                            },
                        },
                    );
                }
            }
            GoalSignalKind::SpawnWave => {
                let dim = entity_dim_name(host, signal.entity);
                let behavior = projectile_kind(signal.payload);
                if behavior == SrpProjectile::Other {
                    continue;
                }
                let Some(eid) = host.summon(
                    &dim,
                    &format!("srp_core:{}", signal.payload),
                    signal.vec,
                    Compound::new(),
                ) else {
                    eprintln!("SRP WARN: summon {} refused", signal.payload);
                    continue;
                };
                let tuning = projectile_tuning("", signal.payload);
                let owner_kind = host
                    .entity(signal.entity)
                    .map(|e| kind_str(host as &dyn Host, e))
                    .unwrap_or_default();
                let (orb_start, orb_ignite, orb_burst) = orb_lifecycle(behavior, &owner_kind);
                let now = TICK.load(Ordering::Relaxed);
                if let Ok(mut state) = launched_projectiles().lock() {
                    state.insert(
                        eid,
                        LaunchedProjectile {
                            spawned_tick: now,
                            owner: signal.entity,
                            fuse: if matches!(
                                behavior,
                                SrpProjectile::OrbBoom
                                    | SrpProjectile::OrbScary
                                    | SrpProjectile::OrbVoid
                            ) {
                                orb_ignite
                            } else {
                                tuning.fuse
                            },
                            blast: tuning.blast,
                            // EntityHost.java:539 / EntityShyco.java:398.
                            damage: (owner_minimum_damage(host, signal.entity) * 0.3).max(0.1),
                            kind: behavior,
                            vel: [0.0; 3],
                            accel: [0.0; 3],
                            stage: 0,
                            last_tick: now,
                            ground_ticks: 0,
                            start: orb_start,
                            burst: orb_burst,
                            host_id: 0,
                            life_ticks: signal.value.max(0) as u64,
                            payload: "",
                        },
                    );
                }
            }
            GoalSignalKind::AoeAttack => {
                let (base_dmg, _) = declared_damage_and_speed(&kind);
                let vira = effect_amplifier(host, ent, "srp_core:viral").map_or(1, |a| a + 1);
                let dmg = base_dmg * vira as f32;
                let Some(level) = ent.level(host as &dyn Host) else {
                    continue;
                };
                let Some(attacker) = host.living(ent) else {
                    continue;
                };
                let center = [
                    signal.pos[0] as f64,
                    signal.pos[1] as f64,
                    signal.pos[2] as f64,
                ];
                let r = signal.value as f64;
                let (y_min, y_max, signed) = (signal.vec[0], signal.vec[1], signal.vec[2]);
                let strength = signed.abs();
                let victims = level
                    .entities_in(
                        host as &dyn Host,
                        [center[0] - r, center[1] + y_min, center[2] - r],
                        [center[0] + 1.0 + r, center[1] + y_max, center[2] + 1.0 + r],
                    )
                    .unwrap_or_default();
                for mob in victims {
                    if mob.id() == signal.entity
                        || kind_str(host as &dyn Host, mob).starts_with("srp_core:")
                    {
                        continue;
                    }
                    if host
                        .living(ent)
                        .and_then(|l| l.has_line_of_sight(host as &dyn Host, mob))
                        != Some(true)
                    {
                        continue;
                    }
                    let Some(vpos) = mob.position(host as &dyn Host) else {
                        continue;
                    };
                    let Some(victim) = host.living(mob) else {
                        continue;
                    };
                    let (x_ratio, z_ratio) = if signed >= 0.0 {
                        (center[0] - vpos[0], center[2] - vpos[2])
                    } else {
                        (vpos[0] - center[0], vpos[2] - center[2])
                    };
                    let f = (x_ratio * x_ratio + z_ratio * z_ratio).sqrt();
                    if f > 0.0 {
                        if let Some(v) = mob.velocity(host as &dyn Host) {
                            let mut next = [v[0] / 2.0, v[1] / 2.0, v[2] / 2.0];
                            next[0] -= x_ratio / f * strength;
                            next[1] += strength;
                            next[2] -= z_ratio / f * strength;
                            next[1] = next[1].min(0.4);
                            let _ = mob.set_velocity(host, next);
                        }
                    }
                    let _ = host.living_hurt(
                        victim,
                        dmg,
                        "minecraft:mob_attack",
                        Some(attacker.entity()),
                    );
                }
            }
            GoalSignalKind::SelfEffect => {
                apply_effect_flags(
                    host,
                    ent,
                    signal.payload,
                    signal.value,
                    signal.vec[0] as i32,
                    false,
                    false,
                );
            }
            GoalSignalKind::SwellBurst => {
                let kind = kind_str(host as &dyn Host, ent);
                let key = kind.rsplit(':').next().unwrap_or(&kind).to_string();
                swell_death_burst(host, ent, &key);
            }
            GoalSignalKind::ThrownBlock => {
                let (Some(mpos), Some(tpos)) = (
                    ent.position(host as &dyn Host),
                    target.position(host as &dyn Host),
                ) else {
                    continue;
                };
                let d0 = tpos[0] - mpos[0];
                let d1 = tpos[2] - mpos[2];
                let f = (d0 * d0 + d1 * d1).sqrt().max(1.0e-4);
                let dy = tpos[1] - mpos[1];
                let mott = d0 * d0 + dy * dy + d1 * d1;
                let mut vy = 0.0;
                if tpos[1] >= mpos[1] + 2.0 {
                    vy += 0.5;
                }
                if tpos[1] <= mpos[1] - 2.0 {
                    vy -= 0.5;
                }
                let speed = mott * 0.009 * 0.9;
                if let Ok(mut list) = thrown_blocks().lock() {
                    if list.len() < 64 {
                        list.push(ThrownBlock {
                            dim: entity_dim_name(host, signal.entity),
                            pos: [
                                signal.pos[0] as f64 + 0.5,
                                signal.pos[1] as f64 + 0.5,
                                signal.pos[2] as f64 + 0.5,
                            ],
                            vel: [d0 / f * speed, vy, d1 / f * speed],
                            damage: signal.vec[0] as f32,
                            owner: signal.entity,
                            age: 0,
                        });
                    }
                }
            }
            GoalSignalKind::OrbScary => {
                let dim = entity_dim_name(host, signal.entity);
                // EntityPCosmical.cosmicOrb places the orb at the target minus
                // its eye height; EntityPMalleable.scaryOrb places it at itself.
                let at = if signal.payload == "target" {
                    let eye = target
                        .bounding_box(host as &dyn Host)
                        .map_or(1.5, |b| (b[1][1] - b[0][1]) * 0.85);
                    [pos[0], pos[1] - eye, pos[2]]
                } else {
                    ent.position(host as &dyn Host).unwrap_or(pos)
                };
                let Some(eid) = host.summon(&dim, "srp_core:orbscary", at, Compound::new()) else {
                    continue;
                };
                let (orb_start, orb_ignite, orb_burst) =
                    orb_lifecycle(SrpProjectile::OrbScary, &kind);
                let now = TICK.load(Ordering::Relaxed);
                if let Ok(mut state) = launched_projectiles().lock() {
                    state.insert(
                        eid,
                        LaunchedProjectile {
                            spawned_tick: now,
                            owner: signal.entity,
                            fuse: orb_ignite,
                            blast: ORB_TUNING.blast,
                            damage: 0.0,
                            kind: SrpProjectile::OrbScary,
                            vel: [0.0; 3],
                            accel: [0.0; 3],
                            stage: 0,
                            last_tick: now,
                            ground_ticks: 0,
                            start: orb_start,
                            burst: orb_burst,
                            host_id: 0,
                            life_ticks: 0,
                            payload: "",
                        },
                    );
                }
            }
            GoalSignalKind::Teleport => {
                let at = [
                    signal.pos[0] as f64 + 0.5,
                    signal.pos[1] as f64,
                    signal.pos[2] as f64 + 0.5,
                ];
                let _ = ent.teleport_to(host, at, None);
            }
            GoalSignalKind::SetHealth => {
                if let Some(living) = host.living(ent) {
                    let _ = living.set_health(host, signal.vec[0] as f32);
                }
            }
            GoalSignalKind::BlockInfest => {
                let dim = entity_dim_name(host, signal.entity);
                infect_block_near_staged(host, &dim, signal.pos, signal.value, 0, 0);
            }
            GoalSignalKind::ResidueBlock => {
                let dim = entity_dim_name(host, signal.entity);
                let _ = set_block_safe(host, &dim, signal.pos, "srp_core:infestremain[source=1]");
            }
            GoalSignalKind::Breed => {
                // Two distinct adults of the same kind; no self-love.
                if let (Some(self_mob), Some(partner)) = (host.mob(ent), host.mob(target)) {
                    let partner_kind = kind_str(host as &dyn Host, target);
                    if valid_breed_pair(
                        ent.id(),
                        target.id(),
                        &kind,
                        &partner_kind,
                        mob_age(host as &dyn Host, self_mob),
                        mob_age(host as &dyn Host, partner),
                    ) {
                        // Stock Horizon has no mob in-love read or write, so
                        // the pair is only validated (upstream mod-API gap).
                    }
                }
            }
        }
    }
}

// ---- Parasite swell / death burst (EntityAIAttackSwell family) ----

/// Per-entity swell record: the port of EntityParasiteBase's selfeState,
/// timeSinceIgnited, fuseTime and lastActiveTime (EntityParasiteBase.java:1139,
/// 1405-1420). Transient like the reference fields; only Gothol/Rathol Fuse is
/// saved in the reference NBT and the port keeps the constant default.
#[derive(Clone, Copy, Default)]
struct SwellState {
    state: i32,
    time: i32,
    fuse: i32,
    last_active: i32,
}

static SWELL: OnceLock<Mutex<HashMap<u32, SwellState>>> = OnceLock::new();

fn swell_map() -> &'static Mutex<HashMap<u32, SwellState>> {
    SWELL.get_or_init(|| Mutex::new(HashMap::new()))
}

fn swell_get(id: u32) -> SwellState {
    swell_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&id).copied())
        .unwrap_or_default()
}

fn swell_update<R>(id: u32, f: impl FnOnce(&mut SwellState) -> R) -> R {
    let mut map = swell_map().lock().unwrap_or_else(|e| e.into_inner());
    f(map.entry(id).or_default())
}

fn swell_forget(id: u32) {
    if let Ok(mut m) = swell_map().lock() {
        m.remove(&id);
    }
}

/// (registry id, fuse, burst value): EntityButhol.java:116 fuse 30 value 1;
/// EntityGothol.java:94 and EntityRathol.java:94 fuse 70 value 2;
/// EntityInfHorse.java:90 fuse 70 value 1.
static SWELL_KINDS: &[(&str, i32, i32)] = &[
    ("carrier_flying", 30, 1),
    ("carrier_light", 70, 2),
    ("carrier_heavy", 70, 2),
    ("sim_horse", 70, 1),
];

fn swell_kind(key: &str) -> Option<(&'static str, i32, i32)> {
    SWELL_KINDS.iter().find(|(id, ..)| *id == key).copied()
}

/// EntityInfHorse.setSelfeState (EntityInfHorse.java:216-220) only forwards the
/// write at or below half health.
fn swell_set_state(host: &dyn Host, entity: mod_api::EntityRef, state: i32) {
    let kind = kind_str(host, entity);
    if kind.rsplit(':').next() == Some("sim_horse") {
        let Some(living) = host.living(entity) else {
            return;
        };
        let health = living.health(host).unwrap_or(0.0);
        let max = living.max_health(host).unwrap_or(health);
        if health as f64 > max as f64 * 0.5 {
            return;
        }
    }
    swell_update(entity.id(), |s| s.state = state);
}

/// EntityAIAttackSwell: with a target in range and sight the mob swells;
/// otherwise the state clears to -1.
struct SrpAttackSwellGoal {
    distance: f64,
    move_flag: bool,
    target: Option<u32>,
}

impl Goal for SrpAttackSwellGoal {
    fn flags(&self) -> GoalFlags {
        if self.move_flag {
            GoalFlags::MOVE
        } else {
            GoalFlags::NONE
        }
    }
    fn name(&self) -> &'static str {
        "SrpAttackSwell"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let me = cx.mob().entity();
        if swell_get(me.id()).state > 0 {
            return true;
        }
        let Some(target) = cx.attack_target() else {
            return false;
        };
        let (Some(mp), Some(tp)) = (
            me.position(cx.host()),
            target.entity().position(cx.host()),
        ) else {
            return false;
        };
        let dx = tp[0] - mp[0];
        let dy = tp[1] - mp[1];
        let dz = tp[2] - mp[2];
        dx * dx + dy * dy + dz * dz < self.distance
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
        self.target = cx.attack_target().map(|t| t.entity().id());
    }
    fn stop(&mut self, _cx: &mut GoalContext<'_>) {
        self.target = None;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let target = self
            .target
            .and_then(|id| cx.host().entity(id))
            .and_then(|e| cx.host().living(e));
        let state = match target {
            None => -1,
            Some(t) => match (
                me.position(cx.host()),
                t.entity().position(cx.host()),
            ) {
                (Some(mp), Some(tp)) => {
                    let dx = tp[0] - mp[0];
                    let dy = tp[1] - mp[1];
                    let dz = tp[2] - mp[2];
                    if dx * dx + dy * dy + dz * dz > 49.0 {
                        -1
                    } else if cx
                        .host()
                        .living(me)
                        .and_then(|l| l.has_line_of_sight(cx.host(), t.entity()))
                        != Some(true)
                    {
                        -1
                    } else {
                        1
                    }
                }
                _ => -1,
            },
        };
        swell_set_state(cx.host(), me, state);
    }
}

/// One swell step. Returns true when the fuse reached its end.
fn swell_step(st: &mut SwellState, value: i32) -> bool {
    st.time += st.state * value;
    if st.time < 0 {
        st.time = 0;
    }
    if st.time >= st.fuse {
        st.time = st.fuse;
        true
    } else {
        false
    }
}

/// Per-tick burst for a live or dying swell mob. The reference runs this from
/// EntityButhol/Gothol/Rathol/InfHorse onUpdate and onDeathUpdate.
fn swell_tick_entity(
    host: &mut dyn ServerHost,
    entity: mod_api::EntityRef,
    key: &'static str,
    fuse: i32,
    value: i32,
) {
    let id = entity.id();
    let health = host
        .living(entity)
        .and_then(|l| l.health(host as &dyn Host));
    let alive = health.is_some_and(|h| h > 0.0);
    if !alive {
        // onDeathUpdate: a burning corpse keeps the vanilla update.
        if entity.fire_ticks(host as &dyn Host).map(|t| t > 0).unwrap_or(false) {
            return;
        }
        swell_update(id, |s| {
            if s.fuse == 0 {
                s.fuse = fuse;
            }
            s.state = 1;
        });
    } else {
        swell_update(id, |s| {
            if s.fuse == 0 {
                s.fuse = fuse;
            }
            s.last_active = s.time;
        });
        // EntityGothol/Rathol.onUpdate: below 5% health the swell starts.
        if matches!(key, "carrier_light" | "carrier_heavy") {
            if let Some(h) = health {
                let max = host
                    .living(entity)
                    .and_then(|l| l.max_health(host as &dyn Host))
                    .unwrap_or(h);
                if (h as f64) < (max as f64) * 0.05 {
                    swell_update(id, |s| s.state = 1);
                }
            }
        }
    }
    let exploded = swell_update(id, |s| swell_step(s, value));
    if exploded {
        swell_self_explode(host, entity, key);
        swell_forget(id);
    }
}

/// Runs the burst for every swell mob in each configured dimension.
fn swell_tick(host: &mut dyn ServerHost) {
    for dim in evolution_configured_dims() {
        let Some(level) = host.level(dim) else {
            continue;
        };
        let Some(entities) = level.all_entities(host as &dyn Host) else {
            continue;
        };
        for entity in entities {
            let kind = kind_str(host as &dyn Host, entity);
            let key = kind.rsplit(':').next().unwrap_or(&kind).to_string();
            let Some((short, fuse, value)) = swell_kind(&key) else {
                continue;
            };
            swell_tick_entity(host, entity, short, fuse, value);
        }
    }
}

/// Finish a swell mob's death burst at death, where the port cannot rely on
/// the corpse staying for the reference's onDeathUpdate steps. The explosion
/// itself is the same one the per-tick path reaches.
fn swell_death_burst(host: &mut dyn ServerHost, entity: mod_api::EntityRef, key: &str) {
    let Some((short, fuse, value)) = swell_kind(key) else {
        return;
    };
    if entity.fire_ticks(host as &dyn Host).map(|t| t > 0).unwrap_or(false) {
        swell_forget(entity.id());
        return;
    }
    swell_update(entity.id(), |s| {
        if s.fuse == 0 {
            s.fuse = fuse;
        }
        s.state = 1;
    });
    for _ in 0..=fuse.max(1) {
        let exploded = swell_update(entity.id(), |s| swell_step(s, value));
        if exploded {
            swell_self_explode(host, entity, short);
            break;
        }
    }
    swell_forget(entity.id());
}

fn swell_self_explode(host: &mut dyn ServerHost, entity: mod_api::EntityRef, key: &'static str) {
    let Some(pos) = entity.position(host as &dyn Host) else {
        return;
    };
    let Some(level) = entity.level(host as &dyn Host) else {
        return;
    };
    let dim = dimension_of(host as &dyn Host, entity);
    let attacker = host.entity(entity.id());
    match key {
        "carrier_flying" => buthol_explode(host, level, entity, pos, attacker),
        "carrier_light" | "carrier_heavy" => {
            gothol_explode(host, level, entity, pos, attacker, &dim, key)
        }
        "sim_horse" => infhorse_explode(host, level, entity, pos, attacker),
        _ => {}
    }
}

fn swell_explosion(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    attacker: Option<mod_api::EntityRef>,
    pos: [f64; 3],
    griefing: bool,
) {
    let interaction = if griefing {
        ExplosionInteraction::Mob
    } else {
        ExplosionInteraction::None
    };
    let _ = level.explode(
        host,
        attacker,
        pos,
        SWELL_EXPLOSION_RADIUS,
        false,
        interaction,
        ExplosionSettings::default(),
    );
}

const SWELL_EXPLOSION_RADIUS: f32 = 4.0;

/// Living entities in the reference box [pos, pos+1] grown by radius.
fn swell_victims(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [f64; 3],
    radius: f64,
) -> Vec<mod_api::EntityRef> {
    level
        .entities_in(
            host as &dyn Host,
            [pos[0] - radius, pos[1] - radius, pos[2] - radius],
            [pos[0] + 1.0 + radius, pos[1] + 1.0 + radius, pos[2] + 1.0 + radius],
        )
        .unwrap_or_default()
        .into_iter()
        .filter(|e| host.living(*e).is_some())
        .collect()
}

fn swell_attack_damage(host: &mut dyn ServerHost, entity: mod_api::EntityRef) -> f32 {
    host.living(entity)
        .and_then(|l| l.attribute_value(host as &dyn Host, "minecraft:attack_damage"))
        .unwrap_or(0.0) as f32
}

/// EntityButhol.selfExplode (:198-238). ButholGriefing defaults false.
fn buthol_explode(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    entity: mod_api::EntityRef,
    pos: [f64; 3],
    attacker: Option<mod_api::EntityRef>,
) {
    swell_explosion(host, level, attacker, pos, false);
    let damage = swell_attack_damage(host, entity);
    let victims = swell_victims(host, level, pos, SWELL_EXPLOSION_RADIUS as f64);
    for mob in victims {
        if mob.id() == entity.id() || kind_str(host as &dyn Host, mob).starts_with("srp_core:") {
            continue;
        }
        if let Some(living) = host.living(mob) {
            // DamageSource.field_82727_n: read as magic (same source the reference
            // potion effect damage uses); the obfuscated field has no recovered name.
            let _ = host.living_hurt(living, damage, "minecraft:magic", attacker);
            apply_effect_flags(host, mob, "srp_core:viral", 400, 1, false, true);
            apply_effect_flags(host, mob, "srp_core:vomit", 400, 0, false, true);
        }
    }
    play_sound_at(
        host,
        level,
        pos,
        "srp_core:buthol.boom",
        SoundSource::Hostile,
        1.0,
        1.0,
    );
    let _ = entity.discard(host);
    // spawnLingeringCloud: the host has no spawn of a configured area-effect cloud.
}

/// EntityGothol/EntityRathol.selfExplode (:178-235 / :178-230).
fn gothol_explode(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    entity: mod_api::EntityRef,
    pos: [f64; 3],
    attacker: Option<mod_api::EntityRef>,
    dim: &str,
    key: &'static str,
) {
    // InfestRemain[source=1] grid: 7x7 at floor(y+0.1), getFloor(...,3), 1/2 chance.
    let base_y = (pos[1] + 0.1).floor() as i32;
    for k in -3..=3 {
        for l in -3..=3 {
            let from = [pos[0].floor() as i32 + k, base_y, pos[2].floor() as i32 + l];
            let Some(floor) = parasite_get_floor(host, dim, from, 3) else {
                continue;
            };
            // world.rand.nextInt(2) != 0: the server tick host has no level
            // random stream, so the project's deterministic stand-in is used.
            let roll = unit_rand(
                tick_seed()
                    ^ ((from[0] as u64) << 40)
                    ^ ((from[1] as u64) << 20)
                    ^ from[2] as u64,
                entity.id(),
            );
            if roll < 0.5 {
                continue;
            }
            let _ = set_block_safe(host, dim, floor, "srp_core:infestremain[source=1]");
        }
    }
    swell_explosion(host, level, attacker, pos, false);
    let damage = swell_attack_damage(host, entity);
    let victims = swell_victims(host, level, pos, 7.0);
    for mob in victims {
        if mob.id() == entity.id() || kind_str(host as &dyn Host, mob).starts_with("srp_core:") {
            continue;
        }
        if let Some(living) = host.living(mob) {
            let _ = host.living_hurt(
                living,
                damage,
                "minecraft:magic",
                attacker,
            );
            apply_effect_flags(host, mob, "srp_core:viral", 400, 2, false, true);
            apply_effect_flags(host, mob, "srp_core:vomit", 500, 0, false, true);
        }
    }
    play_sound_at(
        host,
        level,
        pos,
        "srp_core:rathol.boom",
        SoundSource::Hostile,
        2.0,
        1.0,
    );
    let _ = entity.discard(host);
    // spawnLingeringCloud: exception, as above.
    if key == "carrier_light" {
        gothol_summon(host, dim, pos, entity.id());
    }
}

/// EntityGothol.selfExplode tail: ParasiteSummon.spawnM with gotholMobs
/// (SRPConfigMobs.java:108 defaults). Java draws from a fresh Random; the port
/// uses its deterministic tick/owner stand-in.
fn gothol_summon(host: &mut dyn ServerHost, dim: &str, pos: [f64; 3], owner: u32) {
    let table: &[(&str, i32, i32)] = &[
        ("srp_core:rupter", 3, 2),
        ("srp_core:buglin", 4, 3),
        ("srp_core:gnat", 5, 3),
    ];
    let tick = TICK.load(Ordering::Relaxed);
    for (index, (kind, max, min)) in table.iter().enumerate() {
        let u = unit_rand(tick, owner ^ index as u32) as f64;
        let total = if min == max {
            *min
        } else {
            *min + (u * ((max - min + 1) as f64)) as i32
        };
        for n in 0..total {
            let at = [pos[0], pos[1] + 0.5 + n as f64 * 0.1, pos[2]];
            let _ = summon_srp(host, dim, kind, at);
        }
    }
}

/// ParasiteEventEntity.getFloor (ParasiteEventEntity.java:929-941).
fn parasite_get_floor(
    host: &mut dyn ServerHost,
    dim: &str,
    mut pos: [i32; 3],
    mut loops: i32,
) -> Option<[i32; 3]> {
    while loops > 0 {
        loops -= 1;
        let here = host.read_block_state(dim, pos)?;
        let name = host.block_state_string(here)?;
        if is_air_name(&name) {
            let below = host.read_block_state(dim, [pos[0], pos[1] - 1, pos[2]])?;
            let below_name = host.block_state_string(below)?;
            if !is_air_name(&below_name) {
                return Some(pos);
            }
            pos[1] -= 1;
        } else {
            pos[1] += 1;
        }
    }
    None
}

/// EntityInfHorse.selfExplode (:230-244). infhorseExplotionMult defaults 2.0
/// (SRPConfigMobs.java:426).
fn infhorse_explode(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    entity: mod_api::EntityRef,
    pos: [f64; 3],
    attacker: Option<mod_api::EntityRef>,
) {
    let damage = swell_attack_damage(host, entity) * 2.0;
    let victims = swell_victims(host, level, pos, 3.5);
    for mob in victims {
        if mob.id() == entity.id() || kind_str(host as &dyn Host, mob).starts_with("srp_core:") {
            continue;
        }
        if let Some(living) = host.living(mob) {
            // DamageSource.field_76377_j: generic (the field the reference also
            // passes for a body's own death).
            let _ = host.living_hurt(living, damage, "minecraft:generic", attacker);
        }
    }
    play_sound_at(
        host,
        level,
        pos,
        "srp_core:infectedhorse.sa2",
        SoundSource::Hostile,
        2.0,
        1.0,
    );
    let _ = entity.discard(host);
    // spawnLingeringCloud / spawnGore: exceptions (no configured cloud or gore spawn).
}

/// Entity-level leap state: EntityParasiteBase.attacking/targetX/targetZ
/// (EntityParasiteBase.java:2171-2221), shared by skill 14 across skill goals.
#[derive(Clone, Copy, Default)]
struct LeapState {
    attacking: i32,
    target_x: f64,
    target_z: f64,
}

static LEAP: OnceLock<Mutex<HashMap<u32, LeapState>>> = OnceLock::new();

fn leap_map() -> &'static Mutex<HashMap<u32, LeapState>> {
    LEAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn leap_get(id: u32) -> LeapState {
    leap_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&id).copied())
        .unwrap_or_default()
}

fn leap_set(id: u32, st: LeapState) {
    if let Ok(mut m) = leap_map().lock() {
        m.insert(id, st);
    }
}

fn leap_forget(id: u32) {
    if let Ok(mut m) = leap_map().lock() {
        m.remove(&id);
    }
}

/// setskillLeapValues rows from the species constructors:
/// (registry id, leapMotionY, jumpSpeed, jumpR).
static SRP_LEAP_VALUES: &[(&str, f32, f64, i32)] = &[
    ("gnat", 0.4, 1.0, 0),
    ("rupter", 0.7, 2.5, 0),
    ("mangler", 0.8, 2.0, 0),
    ("sim_cowhead", 0.7, 2.5, 0),
    ("sim_endermanhead", 0.7, 2.5, 0),
    ("sim_horsehead", 0.7, 2.5, 0),
    ("sim_humanhead", 0.7, 2.5, 0),
    ("sim_pighead", 0.7, 2.5, 0),
    ("sim_adventurerhead", 0.7, 2.5, 0),
    ("sim_sheephead", 0.7, 2.5, 0),
    ("sim_villagerhead", 0.7, 2.5, 0),
    ("sim_wolfhead", 0.7, 2.5, 0),
    ("marauder", 1.2, 2.5, 7),
    ("grunt", 1.1, 3.5, 0),
    ("warden", 1.2, 2.5, 5),
    ("monarch", 0.5, 3.5, 4),
];

fn leap_values(key: &str) -> Option<(f32, f64, i32)> {
    SRP_LEAP_VALUES
        .iter()
        .find(|(id, ..)| *id == key)
        .map(|(_, y, speed, range)| (*y, *speed, *range))
}

/// One skillLeap step over the entity-level state: starts on a valid target,
/// launches at attacking == 2 on the ground, hits after that on landing.
/// skillBreakBlocks is a no-op there (getBlockH() == 0).
fn leap_step(
    st: &mut LeapState,
    target_pos: Option<[f64; 3]>,
    slowed: bool,
    status: u8,
    on_ground: bool,
) -> (bool, bool) {
    if let Some(tp) = target_pos {
        if !slowed && status <= 2 && st.attacking == 0 {
            st.attacking += 1;
            st.target_x = tp[0];
            st.target_z = tp[2];
        }
    }
    let mut launch = false;
    let mut impact = false;
    if st.attacking >= 1 {
        st.attacking += 1;
        if st.attacking == 2 && on_ground {
            launch = true;
        }
        if st.attacking > 2 && on_ground {
            impact = true;
        }
    }
    (launch, impact)
}

/// EntityAIAttackMeleeStatus status writes (:98-102, :144-150): while the
/// status is still an attack state, gene 3 gives the approach state 2 (and
/// clears the attack cooldown), otherwise the in-range state 1. The goal's
/// blockDistance constructor argument is not in the port table; 0 makes the
/// distance half of the condition always true, as on every recovered row
/// checked so far.
#[derive(Clone, Copy, PartialEq)]
enum ShockwaveCheck {
    None,
    LosYRange,
    YEqual,
}

/// The shockwave special shared by Shyco/Host/Tonro (EntityShyco.java:357-380,
/// EntityHostII.java:580-600, EntityTonro.java:211-240): a windup sound, then a
/// border counter advanced once per second that spawns wave projectiles.
#[derive(Clone, Copy)]
struct ShockwaveSpec {
    projectile: &'static str,
    offset: f64,
    duration_seconds: i32,
    spawn_borders: &'static [i32],
    finish_above: i32,
    status_each_tick: bool,
    ground_abort: bool,
    check: ShockwaveCheck,
    windup_sound: &'static str,
    pitch_base: f32,
    pitch_spread: f32,
    pitch_two_draws: bool,
    collides: bool,
}

fn shockwave_spec(key: &str) -> Option<ShockwaveSpec> {
    match key {
        "pri_longarms" => Some(ShockwaveSpec {
            projectile: "waveshock",
            offset: 0.0,
            duration_seconds: 60,
            spawn_borders: &[4],
            finish_above: 5,
            status_each_tick: true,
            ground_abort: true,
            check: ShockwaveCheck::LosYRange,
            windup_sound: "srp_core:shyco.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: true,
            collides: true,
        }),
        "ada_longarms" => Some(ShockwaveSpec {
            projectile: "waveshock",
            offset: 0.0,
            duration_seconds: 60,
            spawn_borders: &[4],
            finish_above: 5,
            status_each_tick: true,
            ground_abort: true,
            check: ShockwaveCheck::LosYRange,
            windup_sound: "srp_core:ashyco.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: true,
            collides: true,
        }),
        "host" | "hostii" => Some(ShockwaveSpec {
            projectile: "wave",
            offset: 3.0,
            duration_seconds: 60,
            spawn_borders: &[2],
            finish_above: 3,
            status_each_tick: false,
            ground_abort: false,
            check: ShockwaveCheck::None,
            windup_sound: "srp_core:host.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: false,
            collides: false,
        }),
        "kyphosis" => Some(ShockwaveSpec {
            projectile: "wave",
            offset: 2.0,
            duration_seconds: 12,
            spawn_borders: &[3, 5],
            finish_above: 6,
            status_each_tick: true,
            ground_abort: false,
            check: ShockwaveCheck::YEqual,
            windup_sound: "srp_core:tonro.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: false,
            collides: true,
        }),
        _ => None,
    }
}

fn species_shockwave(cx: &mut GoalContext<'_>) {
    let me = cx.mob().entity();
    let id = me.id();
    let kind = kind_str(cx.host(), me);
    let key = kind.rsplit(':').next().unwrap_or(&kind).to_string();
    let Some(spec) = shockwave_spec(&key) else {
        return;
    };
    if spec.ground_abort && !me.on_ground(cx.host()).unwrap_or(false) {
        special_update(id, |s| {
            s.skill_enraged = true;
            s.border = 0;
        });
        set_parasite_status(id, 0);
        return;
    }
    if spec.status_each_tick {
        set_parasite_status(id, 10);
    }
    cx.stop_navigation();
    if special_get(id).border == 0 {
        let pitch = if spec.pitch_two_draws {
            (cx.random().next_float() - cx.random().next_float()) * spec.pitch_spread
                + spec.pitch_base
        } else {
            cx.random().next_float() * spec.pitch_spread + spec.pitch_base
        };
        push_sound_signal_at(id, spec.windup_sound, 4.0, pitch);
        special_update(id, |s| s.border = 1);
        return;
    }
    // border <= 2: world event 100 (the attack animation) is client-side.
    // The reference gates on the entity age; the port counts the special's own
    // ticks, which keeps the once-per-second cadence from the first second on.
    let timer = special_update(id, |s| {
        s.timer += 1;
        s.timer
    });
    if timer % 20 != 0 {
        return;
    }
    special_update(id, |s| s.border += 1);
    let border = special_get(id).border;
    let mut finished = false;
    let mut spawn_at: Option<[f64; 3]> = None;
    match cx.attack_target() {
        None => finished = true,
        Some(t) => match (me.position(cx.host()), t.entity().position(cx.host())) {
            (Some(mp), Some(tp)) => {
                let blocked = match spec.check {
                    ShockwaveCheck::None => false,
                    ShockwaveCheck::LosYRange => {
                        let los = cx
                            .mob()
                            .living()
                            .has_line_of_sight(cx.host(), t.entity())
                            .unwrap_or(false);
                        !los || tp[1] >= mp[1] + 4.0 || tp[1] < mp[1] - 2.0
                    }
                    ShockwaveCheck::YEqual => tp[1] != mp[1],
                };
                if blocked {
                    finished = true;
                } else if spec.spawn_borders.contains(&border) {
                    let mut at = mp;
                    if spec.offset > 0.0 {
                        // EntityHostII.spawnShock: the yaw toward the target.
                        let yaw = (-(tp[0] - mp[0])).atan2(tp[2] - mp[2]);
                        let f16 = 0.17453292f64.cos();
                        at[0] += -(yaw.sin() * spec.offset * f16);
                        at[2] += yaw.cos() * spec.offset * f16;
                    }
                    spawn_at = Some(at);
                }
            }
            _ => finished = true,
        },
    }
    if let Some(at) = spawn_at {
        let collides = if spec.collides {
            let (w, h) = if spec.projectile == "waveshock" {
                (3.1, 0.2)
            } else {
                (1.5, 0.2)
            };
            let aabb = [
                at[0] - w / 2.0,
                at[1],
                at[2] - w / 2.0,
                at[0] + w / 2.0,
                at[1] + h,
                at[2] + w / 2.0,
            ];
            me.level(cx.host())
                .and_then(|level| level.collision_boxes(cx.host(), aabb))
                .is_some_and(|boxes| !boxes.is_empty())
        } else {
            false
        };
        if collides {
            finished = true;
        } else {
            push_spawn_wave_signal(
                id,
                at,
                spec.projectile,
                (spec.duration_seconds * 20) as u64,
            );
        }
    }
    if finished || border > spec.finish_above {
        special_update(id, |s| {
            s.skill_enraged = true;
            s.border = 0;
        });
        if spec.status_each_tick {
            set_parasite_status(id, 0);
        }
    }
}

fn melee_status_write(cx: &mut GoalContext<'_>) {
    let me = cx.mob().entity();
    let id = me.id();
    if parasite_status(id) > 2 {
        return;
    }
    let gene3 = me
        .level(cx.host())
        .map(|level| generation_gene(level.dimension_id(), 3))
        .unwrap_or(false);
    if gene3 {
        set_parasite_status(id, 2);
        set_attack_cooldown_ani(id, 0);
    } else {
        set_parasite_status(id, 1);
    }
}

/// Per-entity state of the species special (skill 1): EntityParasiteBase's
/// border and skillEnraged plus a scratch timer and the last target position.
#[derive(Clone, Copy, Default)]
struct SpecialState {
    border: i32,
    skill_enraged: bool,
    timer: i32,
    limit: i32,
    target_x: f64,
    target_y: f64,
    target_z: f64,
    attacking: i32,
    prev_x: f64,
    prev_z: f64,
    queued: bool,
    has_dest: bool,
    dest_cool: i32,
    time_grab: i32,
    aim_min_y: f64,
    aim_height: f64,
    mott_y: f64,
}

static SPECIAL: OnceLock<Mutex<HashMap<u32, SpecialState>>> = OnceLock::new();

fn special_map() -> &'static Mutex<HashMap<u32, SpecialState>> {
    SPECIAL.get_or_init(|| Mutex::new(HashMap::new()))
}

fn special_get(id: u32) -> SpecialState {
    special_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&id).copied())
        .unwrap_or_default()
}

fn special_update<R>(id: u32, f: impl FnOnce(&mut SpecialState) -> R) -> R {
    let mut map = special_map().lock().unwrap_or_else(|e| e.into_inner());
    f(map.entry(id).or_default())
}

/// Biomass spawned by each summoner, as (entity id, points); the reference
/// keeps the same pairs in Canra's `mobID`/`mobPT` arrays.
static SUMMON_CHILDREN: OnceLock<Mutex<HashMap<u32, Vec<(u32, i32)>>>> = OnceLock::new();

fn summon_children() -> &'static Mutex<HashMap<u32, Vec<(u32, i32)>>> {
    SUMMON_CHILDREN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// EntityCanra.checkID: refund the points of biomass that no longer exists and
/// return the points still committed.
fn check_summon_children(host: &dyn Host, id: u32) -> i32 {
    let Ok(mut map) = summon_children().lock() else {
        return 0;
    };
    let Some(children) = map.get_mut(&id) else {
        return 0;
    };
    children.retain(|(child, _)| host.entity(*child).is_some());
    children.iter().map(|(_, points)| *points).sum()
}

struct SummonMob {
    id: &'static str,
    chance: f64,
    points: i32,
}

struct CanraSummonSpec {
    limit: i32,
    total: i32,
    mobs: &'static [SummonMob],
    sound: &'static str,
    eye: f64,
}

static CANRA_SUMMON_MOBS: &[SummonMob] = &[SummonMob {
    id: "srp_core:rupter",
    chance: 1.0,
    points: 1,
}];

static CANRA_ADAPTED_SUMMON_MOBS: &[SummonMob] = &[
    SummonMob { id: "srp_core:rupter", chance: 0.1, points: 1 },
    SummonMob { id: "srp_core:sim_human", chance: 0.3, points: 2 },
    SummonMob { id: "srp_core:sim_cow", chance: 0.3, points: 2 },
    SummonMob { id: "srp_core:sim_wolf", chance: 0.3, points: 2 },
];

/// SRPConfigMobs defaults: canraLimit 2 / canraTotalActiveMobs 4 with one
/// rupter entry; canraadaptedlimit 1 / canraadaptedtotalactivemobs 6 with the
/// four adapted entries. The reference `func_70047_e` is 0.9 / 1.8.
fn canra_summon_spec(key: &str) -> Option<CanraSummonSpec> {
    match key {
        "pri_summoner" => Some(CanraSummonSpec {
            limit: 2,
            total: 4,
            mobs: CANRA_SUMMON_MOBS,
            sound: "srp_core:canra.special",
            eye: 0.9,
        }),
        "ada_summoner" => Some(CanraSummonSpec {
            limit: 1,
            total: 6,
            mobs: CANRA_ADAPTED_SUMMON_MOBS,
            sound: "srp_core:acanra.special",
            eye: 1.8,
        }),
        _ => None,
    }
}

/// A species smash. EntityBanoAdapted.smash (:411-450) and
/// EntityEsor.smash (:456-506) share the border machine; the reach, the
/// border-2 sound and the closing rage aura differ.
struct SmashSpec {
    range: i32,
    sound: &'static str,
    pitch_base: f32,
    pitch_spread: f32,
    pitch_two_draws: bool,
    final_rage: bool,
}

fn smash_spec(key: &str) -> Option<SmashSpec> {
    match key {
        "ada_bolster" => Some(SmashSpec {
            range: 7,
            sound: "srp_core:attack.bano",
            pitch_base: 1.0,
            pitch_spread: 0.4,
            pitch_two_draws: false,
            final_rage: false,
        }),
        "marauder" => Some(SmashSpec {
            range: 6,
            sound: "srp_core:esor.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: true,
            final_rage: true,
        }),
        _ => None,
    }
}

/// A species charge. EntityInfCow.charge (:279-329), EntityGanro.charge
/// (:412-467), EntityNoglaAdapted.charge (:387-442) and EntityNogla.charge
/// (:546-600) share the windup/charge/impact machine; the constants differ.
struct ChargeSpec {
    windup: i32,
    speed: f64,
    reach: i32,
    end_tick: i32,
    end_status: u8,
    sound: &'static str,
    pitch_base: f32,
    pitch_spread: f32,
    pitch_two_draws: bool,
    abort_height: f64,
    abort_needs_ground: bool,
    // HiGolem: dash toward a destination.
    destination: bool,
}

fn charge_spec(key: &str) -> Option<ChargeSpec> {
    match key {
        // EntityInfCow.java:279-329: no sound, ends at 80, status 2.
        "sim_cow" => Some(ChargeSpec {
            windup: 40,
            speed: 2.0,
            reach: 1,
            end_tick: 80,
            end_status: 2,
            sound: "",
            pitch_base: 0.0,
            pitch_spread: 0.0,
            pitch_two_draws: false,
            abort_height: 0.0,
            abort_needs_ground: false,
            destination: false,
        }),
        // EntityGanro.java:412-467: generic hurt, speed 3.0, ends at 60.
        "warden" => Some(ChargeSpec {
            windup: 20,
            speed: 3.0,
            reach: 2,
            end_tick: 60,
            end_status: 2,
            sound: "minecraft:entity.generic.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: true,
            abort_height: 0.0,
            abort_needs_ground: true,
            destination: false,
        }),
        // EntityNoglaAdapted.java:387-442: ATTACKNOGLA, single pitch draw.
        "ada_reeker" => Some(ChargeSpec {
            windup: 20,
            speed: 3.0,
            reach: 2,
            end_tick: 60,
            end_status: 2,
            sound: "srp_core:attack.nogla",
            pitch_base: 1.0,
            pitch_spread: 0.4,
            pitch_two_draws: false,
            abort_height: 0.0,
            abort_needs_ground: true,
            destination: false,
        }),
        // EntityNogla.java:546-600: generic hurt, speed 2.5.
        "pri_reeker" => Some(ChargeSpec {
            windup: 20,
            speed: 2.5,
            reach: 2,
            end_tick: 60,
            end_status: 2,
            sound: "minecraft:entity.generic.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: true,
            abort_height: 0.0,
            abort_needs_ground: true,
            destination: false,
        }),
        // EntityHiGolem.java:299-408: dash to a destination, grab the target.
        "hi_golem" => Some(ChargeSpec {
            windup: 20,
            speed: 0.35,
            reach: 2,
            end_tick: 60,
            end_status: 1,
            sound: "minecraft:entity.generic.hurt",
            pitch_base: 2.0,
            pitch_spread: 0.4,
            pitch_two_draws: true,
            abort_height: 3.0,
            abort_needs_ground: false,
            destination: true,
        }),
        _ => None,
    }
}

/// A pulling special: EntityLeer.pullingE (:447-493) and
/// EntitySpeBear.pullingE (:447-495).
struct PullSpec {
    max_border: i32,
    ground_abort: bool,
    can_pull_gate: bool,
    look: bool,
    nausea_amp: i32,
    nausea_duration: i32,
    factor: f64,
    extra_shots: i32,
    border_sound: &'static str,
}

fn pull_spec(key: &str) -> Option<PullSpec> {
    match key {
        // EntityLeer.java:447-493: status 11, shoots the target and two
        // nearby mobs, ends after border 5.
        "airscrew" => Some(PullSpec {
            max_border: 5,
            ground_abort: false,
            can_pull_gate: false,
            look: false,
            nausea_amp: 3,
            nausea_duration: 60,
            factor: 2.0,
            extra_shots: 2,
            border_sound: "",
        }),
        // EntitySpeBear.java:447-495: needs ground and canPull, looks at the
        // target, ends after border 6.
        "mar_bear" => Some(PullSpec {
            max_border: 6,
            ground_abort: true,
            can_pull_gate: true,
            look: true,
            nausea_amp: 1,
            nausea_duration: 60,
            factor: 1.0,
            extra_shots: 0,
            border_sound: "",
        }),
        // EntityRanracAdapted.java:463-530: ATTACKRANRAC at border 2, ends
        // after border 6.
        "ada_arachnida" => Some(PullSpec {
            max_border: 6,
            ground_abort: true,
            can_pull_gate: true,
            look: true,
            nausea_amp: 5,
            nausea_duration: 100,
            factor: 4.0,
            extra_shots: 0,
            border_sound: "srp_core:attack.ranrac",
        }),
        // EntityRanrac.java:431-498: ends after border 5.
        "pri_arachnida" => Some(PullSpec {
            max_border: 5,
            ground_abort: true,
            can_pull_gate: true,
            look: true,
            nausea_amp: 3,
            nausea_duration: 60,
            factor: 2.0,
            extra_shots: 0,
            border_sound: "",
        }),
        _ => None,
    }
}

/// EntityHiGolem.getChargeDestination (:357-383). The target's look vector is
/// not exposed by the mod API; the direction from the target's eye to the
/// golem's eye stands in for it (documented approximation).
fn hi_golem_destination(
    cx: &mut GoalContext<'_>,
    target: mod_api::LivingRef,
    distance: f64,
) -> Option<[f64; 3]> {
    let me = cx.mob().entity();
    let tp = target.entity().position(cx.host())?;
    let mp = me.position(cx.host())?;
    let d0 = (tp[0] - mp[0]).powi(2) + (tp[1] - mp[1]).powi(2) + (tp[2] - mp[2]).powi(2);
    special_update(me.id(), |s| s.time_grab = d0.sqrt() as i32);
    let los = cx
        .host()
        .living(target.entity())
        .and_then(|l| l.has_line_of_sight(cx.host(), me))
        .unwrap_or(false);
    if d0 < 9.0 || d0 >= 256.0 || !los {
        return None;
    }
    if tp[1] > mp[1] + 2.0 {
        return None;
    }
    let tbox = target.entity().bounding_box(cx.host())?;
    let mbox = me.bounding_box(cx.host())?;
    let start = [tp[0], tp[1] + (tbox[1][1] - tbox[0][1]) * 0.85, tp[2]];
    let mut look = [
        mp[0] - start[0],
        mp[1] + (mbox[1][1] - mbox[0][1]) * 0.85 - start[1],
        mp[2] - start[2],
    ];
    let len = (look[0] * look[0] + look[1] * look[1] + look[2] * look[2]).sqrt();
    if len < 1.0e-4 {
        look = [0.0, 0.0, 1.0];
    } else {
        look = [look[0] / len, look[1] / len, look[2] / len];
    }
    Some([
        (start[0] + look[0] * distance).floor(),
        (start[1] + look[1] * distance).floor(),
        (start[2] + look[2] * distance).floor(),
    ])
}

/// Bano smash border progression: the hit phase starts at 20 and the special
/// ends after 100 (EntityBanoAdapted.smash).
fn smash_border_next(border: i32) -> (i32, bool, bool) {
    let next = border + 1;
    (next, next >= 20, next > 100)
}

#[derive(Default)]
struct SrpMeleeGoal {
    ticks: u32,
}
impl Goal for SrpMeleeGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::LOOK.union(GoalFlags::MOVE)
    }
    fn name(&self) -> &'static str {
        "SrpMelee"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        goal_target(cx).is_some()
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        self.ticks = 20;
        melee_status_write(cx);
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((id, pos)) = goal_target(cx) {
            let ent = cx.mob().entity();
            let kind = kind_str(cx.host(), ent);
            let (_, speed) = declared_damage_and_speed(&kind);
            cx.look_at(pos);
            let _ = cx.move_to(pos, gp("melee", 3, speed) * speed);
            push_goal_signal(GoalSignalKind::Melee, ent.id(), id);
            melee_status_write(cx);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0 && goal_target(cx).is_some()
    }
}

#[derive(Default)]
struct SrpHurtByGoal {
    ticks: u32,
}
impl Goal for SrpHurtByGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::LOOK
    }
    fn name(&self) -> &'static str {
        "SrpHurtBy"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        hurt_attacker(cx.mob().entity().id()).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 40;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let id = cx.mob().entity().id();
        if let Some(attacker) = hurt_attacker(id) {
            if let Some(ent) = cx.host().entity(attacker) {
                if let Some(pos) = ent.position(cx.host()) {
                    cx.look_at(pos);
                    let living = cx.host().living(ent);
                    let _ = cx.set_target(living);
                }
            }
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0 && hurt_attacker(cx.mob().entity().id()).is_some()
    }
}

#[derive(Default)]
struct SrpRangedGoal {
    ticks: u32,
}
impl Goal for SrpRangedGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::LOOK
    }
    fn name(&self) -> &'static str {
        "SrpRanged"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        goal_target(cx).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 40;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((id, pos)) = goal_target(cx) {
            cx.look_at(pos);
            push_goal_signal(GoalSignalKind::Ranged, cx.mob().entity().id(), id);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0 && goal_target(cx).is_some()
    }
}

#[derive(Default)]
struct SrpLeapGoal {
    ticks: u32,
}
impl Goal for SrpLeapGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::JUMP.union(GoalFlags::MOVE)
    }
    fn name(&self) -> &'static str {
        "SrpLeap"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_player(cx, 100.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = gp("leap", 3, 10.0) as u32;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((_, pos)) = nearest_player(cx, 100.0) {
            cx.look_at(pos);
            if !cx.is_climbing() {
                cx.jump();
            }
            let _ = cx.move_to(pos, gp("leap", 0, 1.0));
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

#[derive(Default)]
struct SrpFleeGoal {
    ticks: u32,
}
impl Goal for SrpFleeGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn name(&self) -> &'static str {
        "SrpFlee"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_player(cx, 225.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = gp("flee", 2, 5.0) as u32 * 20;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        if let (Some(here), Some((_, threat))) = (me.position(cx.host()), nearest_player(cx, 225.0))
        {
            let r = gp("flee", 1, 3.0);
            let away = [
                here[0] + (here[0] - threat[0]) * r,
                here[1],
                here[2] + (here[2] - threat[2]) * r,
            ];
            let _ = cx.move_to(away, gp("flee", 0, 1.0));
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

#[derive(Default)]
struct SrpLookGoal {
    ticks: u32,
}
impl Goal for SrpLookGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::LOOK
    }
    fn name(&self) -> &'static str {
        "SrpLook"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_player(cx, 256.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 20;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((_, pos)) = nearest_player(cx, 256.0) {
            cx.look_at(pos);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

#[derive(Default)]
struct SrpWanderGoal {
    ticks: u32,
}
impl Goal for SrpWanderGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn name(&self) -> &'static str {
        "SrpWander"
    }
    fn can_use(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        true
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = gp("wander", 1, 25.0) as u32;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some(here) = cx.mob().entity().position(cx.host()) {
            let r = gp("wander", 0, 4.0);
            let dx = cx.random().next_int_bound(6).unwrap_or(0) as f64 - 3.0;
            let dz = cx.random().next_int_bound(6).unwrap_or(0) as f64 - 3.0;
            let _ = cx.move_to(
                [here[0] + dx * r, here[1], here[2] + dz * r],
                gp("wander", 3, 0.8),
            );
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

fn leader_map() -> &'static Mutex<HashMap<u32, u32>> {
    PARASITE_LEADER.get_or_init(|| Mutex::new(HashMap::new()))
}

/// EntityAIParasiteFollow.java:46-90: keep within a min..max distance band of
/// the assigned leader. Exact min/max/speed are config in the reference; the
/// defaults here are documented approximations.
#[derive(Default)]
struct SrpParasiteFollowGoal;

impl Goal for SrpParasiteFollowGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn name(&self) -> &'static str {
        "SrpParasiteFollow"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let id = cx.mob().entity().id();
        leader_map()
            .lock()
            .map(|m| m.get(&id).copied())
            .unwrap_or(None)
            .and_then(|leader| cx.host().entity(leader))
            .is_some()
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let id = cx.mob().entity().id();
        let Some(leader_id) = leader_map().lock().ok().and_then(|m| m.get(&id).copied()) else {
            return;
        };
        let Some(leader_at) = cx
            .host()
            .entity(leader_id)
            .and_then(|e| e.position(cx.host()))
        else {
            return;
        };
        let Some(here) = cx.mob().entity().position(cx.host()) else {
            return;
        };
        let dx = leader_at[0] - here[0];
        let dy = leader_at[1] - here[1];
        let dz = leader_at[2] - here[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        // Band: outside 10 follow, closer than 3 back off, otherwise hold.
        if dist > 10.0 {
            let _ = cx.move_to(leader_at, 1.0);
        } else if dist < 3.0 && dist > 0.01 {
            let _ = cx.move_to(
                [here[0] - dx, here[1], here[2] - dz],
                0.8,
            );
        }
    }
}

/// EntityAIGetFollowers.java:29-90: assign nearby leaderless parasites to this
/// entity. The reference filters by tier band; the port assigns same-namespace
/// parasites up to 5 followers.
#[derive(Default)]
struct SrpGetFollowersGoal {
    cooldown: u32,
}

impl Goal for SrpGetFollowersGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpGetFollowers"
    }
    fn can_use(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        true
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        self.cooldown = 20;
        let me = cx.mob().entity().id();
        let Some(pos) = cx.mob().entity().position(cx.host()) else {
            return;
        };
        let Some(level) = cx.mob().entity().level(cx.host()) else {
            return;
        };
        let nearby = level
            .entities_in(
                cx.host(),
                [pos[0] - 16.0, pos[1] - 8.0, pos[2] - 16.0],
                [pos[0] + 16.0, pos[1] + 8.0, pos[2] + 16.0],
            )
            .unwrap_or_default();
        let mut assigned = 0;
        let mut map = leader_map().lock().unwrap_or_else(|e| e.into_inner());
        for other in nearby {
            if other.id() == me || !kind_str(cx.host(), other).starts_with("srp_core:") {
                continue;
            }
            if map.contains_key(&other.id()) {
                continue;
            }
            if assigned >= 5 {
                break;
            }
            map.insert(other.id(), me);
            assigned += 1;
        }
    }
}

/// EntityAICircleGroup (EntityInfHuman.java:179): infected humans orbit the
/// centre of their group. Constructor args are the reference literals
/// (speed 1.15, min group 8, radii 4..10, scan 16, same group =
/// EntityInfHuman, the registry id 'sim_human'; the head class is not one).
/// Java also writes body yaw; the goal API exposes head look only, so body
/// yaw is the one recorded exception here.
struct SrpCircleGroupGoal {
    tick_age: i32,
    seed_f: f32,
    speed_mul: f32,
    eff_speed: f64,
    sm_center_x: f64,
    sm_center_z: f64,
    sm_radius: f64,
    sm_target_x: f64,
    sm_target_y: f64,
    sm_target_z: f64,
    sm_yaw: f32,
    my_angle: f32,
    dir_sign: i32,
    recalc_center_ticker: i32,
    recalc_waypoint_ticker: i32,
    center_x: f64,
    center_z: f64,
    radius: f64,
    group: Vec<(u32, [f64; 3])>,
    me_index: usize,
}

const CIRCLE_SPEED: f64 = 1.15;
const CIRCLE_MIN_GROUP: usize = 8;
const CIRCLE_MIN_RADIUS: f64 = 4.0;
const CIRCLE_MAX_RADIUS: f64 = 10.0;
const CIRCLE_SCAN_RADIUS: f64 = 16.0;
const CIRCLE_LAP_TICKS: f32 = 100.0;
const CIRCLE_KIND: &str = "srp_core:sim_human";
const CIRCLE_WOBBLE_A: f32 = 0.8;
const CIRCLE_WOBBLE_F: f32 = 0.06;
const CIRCLE_WANDER_A: f32 = 0.6;
const CIRCLE_WANDER_F: f32 = 0.09;
const CIRCLE_ANG_JITTER_AMP: f32 = 0.010_471_976; // (float) Math.toRadians(0.6)
const CIRCLE_ANG_JITTER_FREQ: f32 = 0.07;
const CIRCLE_TANGENT_PUSH: f64 = 0.03;

impl Default for SrpCircleGroupGoal {
    fn default() -> Self {
        Self {
            tick_age: 0,
            seed_f: 0.0,
            speed_mul: 1.0,
            eff_speed: 0.0,
            sm_center_x: 0.0,
            sm_center_z: 0.0,
            sm_radius: 0.0,
            sm_target_x: 0.0,
            sm_target_y: 0.0,
            sm_target_z: 0.0,
            sm_yaw: 0.0,
            my_angle: 0.0,
            dir_sign: 0,
            recalc_center_ticker: 0,
            recalc_waypoint_ticker: 0,
            center_x: 0.0,
            center_z: 0.0,
            radius: 0.0,
            group: Vec::new(),
            me_index: 0,
        }
    }
}

fn circle_normalize_angle(a: f32) -> f32 {
    let mut a = a as f64;
    while a < -std::f64::consts::PI {
        a += std::f64::consts::TAU;
    }
    while a > std::f64::consts::PI {
        a -= std::f64::consts::TAU;
    }
    a as f32
}

/// EntityAICircleGroup.approachAngle: the delta wraps to (-180, 180], is
/// clamped, and the result is not re-normalised (yaw may leave the range).
fn circle_approach_angle(current: f32, target: f32, max_step: f32) -> f32 {
    let mut delta = target - current;
    while delta < -180.0 {
        delta += 360.0;
    }
    while delta > 180.0 {
        delta -= 360.0;
    }
    delta = delta.clamp(-max_step, max_step);
    current + delta
}

/// EntityAICircleGroup.estimateCenterAndRadius over a nonempty snapshot.
fn circle_estimate(group: &[[f64; 3]]) -> (f64, f64, f64) {
    if group.is_empty() {
        return (0.0, 0.0, CIRCLE_MIN_RADIUS);
    }
    let n = group.len() as f64;
    let (mut sx, mut sz) = (0.0, 0.0);
    for p in group {
        sx += p[0];
        sz += p[2];
    }
    let (cx, cz) = (sx / n, sz / n);
    let mut r = 0.0;
    for p in group {
        let dx = p[0] - cx;
        let dz = p[2] - cz;
        r += (dx * dx + dz * dz).sqrt();
    }
    r /= n;
    if r < CIRCLE_MIN_RADIUS * 0.6 {
        r = CIRCLE_MIN_RADIUS.max(CIRCLE_MAX_RADIUS.min(1.2 * n.sqrt()));
    }
    (cx, cz, r.clamp(CIRCLE_MIN_RADIUS, CIRCLE_MAX_RADIUS))
}

impl SrpCircleGroupGoal {
    fn snapshot(&mut self, cx: &mut GoalContext<'_>) {
        self.group.clear();
        let me = cx.mob().entity();
        let Some(pos) = me.position(cx.host()) else {
            return;
        };
        let Some(level) = me.level(cx.host()) else {
            return;
        };
        self.group.push((me.id(), pos));
        let nearby = level
            .entities_in(
                cx.host(),
                [
                    pos[0] - CIRCLE_SCAN_RADIUS,
                    pos[1] - 8.0,
                    pos[2] - CIRCLE_SCAN_RADIUS,
                ],
                [
                    pos[0] + CIRCLE_SCAN_RADIUS,
                    pos[1] + 8.0,
                    pos[2] + CIRCLE_SCAN_RADIUS,
                ],
            )
            .unwrap_or_default();
        for other in nearby {
            if other.id() == me.id() || kind_str(cx.host(), other) != CIRCLE_KIND {
                continue;
            }
            if let Some(p) = other.position(cx.host()) {
                self.group.push((other.id(), p));
            }
        }
        self.group.sort_by_key(|(id, _)| *id);
        self.me_index = self
            .group
            .iter()
            .position(|(id, _)| *id == me.id())
            .unwrap_or(0);
    }

    fn estimate(&mut self, fallback: [f64; 3]) {
        if self.group.is_empty() {
            self.center_x = fallback[0];
            self.center_z = fallback[2];
            self.radius = 3.0_f64.clamp(CIRCLE_MIN_RADIUS, CIRCLE_MAX_RADIUS);
            return;
        }
        let positions: Vec<[f64; 3]> = self.group.iter().map(|(_, p)| *p).collect();
        let (cx, cz, r) = circle_estimate(&positions);
        self.center_x = cx;
        self.center_z = cz;
        self.radius = r;
    }

    fn assign_initial_angle(&mut self) {
        let n = self.group.len().max(1) as f64;
        let base = self.me_index as f64 * (std::f64::consts::TAU / n);
        self.my_angle = circle_normalize_angle(base as f32);
    }

    /// EntityAICircleGroup.findGroundY: the column's top solid-or-liquid block,
    /// accepted only within 6 blocks of the mob's y. The goal host has no
    /// heightmap read, so the same column is scanned over exactly that
    /// acceptance window; a hit at the window's top edge is ambiguous (the
    /// real top may lie above) and falls back, as an out-of-window height would.
    fn find_ground_y(&self, cx: &mut GoalContext<'_>, x: f64, z: f64, fallback: f64) -> f64 {
        let Some(level) = cx.mob().entity().level(cx.host()) else {
            return fallback;
        };
        let (bx, bz) = (x.floor() as i32, z.floor() as i32);
        let base = fallback.floor() as i32;
        for y in (base - 6..=base + 6).rev() {
            let Some(state) = level.block_state(cx.host(), [bx, y, bz]) else {
                continue;
            };
            let Some(name) = cx.host().block_state_string(state) else {
                continue;
            };
            if matches!(
                name.as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            ) {
                continue;
            }
            if y == base + 6 {
                return fallback;
            }
            return y as f64 + 0.2;
        }
        fallback
    }
}

impl Goal for SrpCircleGroupGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn name(&self) -> &'static str {
        "SrpCircleGroup"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let me = cx.mob().entity();
        if me.vehicle(cx.host()).is_some()
            || cx.attack_target().is_some()
            || me.is_in_water(cx.host()).unwrap_or(false)
        {
            return false;
        }
        self.snapshot(cx);
        if self.group.len() < CIRCLE_MIN_GROUP {
            return false;
        }
        let fallback = me.position(cx.host()).unwrap_or([0.0; 3]);
        self.estimate(fallback);
        self.assign_initial_angle();
        true
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        if cx.attack_target().is_some() {
            return false;
        }
        self.snapshot(cx);
        self.group.len() >= CIRCLE_MIN_GROUP.saturating_sub(2).max(2)
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        self.tick_age = 0;
        let id = cx.mob().entity().id();
        self.seed_f = (id % 997) as f32 * 0.73;
        let s = (id as i32)
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345);
        let mixed = (s ^ (((s as u32) >> 16) as i32)) & i32::MAX;
        let u01 = mixed as f32 / 2.147_483_65e9;
        self.speed_mul = 0.65 + 0.35 * u01;
        self.eff_speed = CIRCLE_SPEED * self.speed_mul as f64;
        self.sm_center_x = self.center_x;
        self.sm_center_z = self.center_z;
        self.sm_radius = self.radius;
        if let Some(p) = cx.mob().entity().position(cx.host()) {
            self.sm_target_x = p[0];
            self.sm_target_y = p[1];
            self.sm_target_z = p[2];
        }
        self.sm_yaw = 0.0;
        self.recalc_center_ticker = 0;
        self.recalc_waypoint_ticker = 0;
    }
    fn stop(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        self.tick_age = self.tick_age.wrapping_add(1);
        self.recalc_center_ticker += 1;
        if self.recalc_center_ticker >= 10 {
            self.recalc_center_ticker = 0;
            self.snapshot(cx);
            let fallback = cx.mob().entity().position(cx.host()).unwrap_or([0.0; 3]);
            self.estimate(fallback);
        }
        self.sm_center_x += (self.center_x - self.sm_center_x) * 0.15;
        self.sm_center_z += (self.center_z - self.sm_center_z) * 0.15;
        self.sm_radius += (self.radius - self.sm_radius) * 0.2;
        let id = cx.mob().entity().id();
        self.dir_sign = if id & 1 == 0 { 1 } else { -1 };
        let w_max = std::f32::consts::TAU / CIRCLE_LAP_TICKS;
        let angular_vel = self.dir_sign as f32 * w_max * self.speed_mul;
        let age = self.tick_age as f32;
        let jitter = CIRCLE_ANG_JITTER_AMP
            * (0.5 * ((age + self.seed_f) * CIRCLE_ANG_JITTER_FREQ).sin()
                + 0.5
                    * ((age * 0.73 + self.seed_f) * CIRCLE_ANG_JITTER_FREQ * 0.7).sin());
        self.my_angle = circle_normalize_angle(self.my_angle + (angular_vel + jitter));
        let r_eff = self.sm_radius
            + (CIRCLE_WOBBLE_A * ((age + self.seed_f) * CIRCLE_WOBBLE_F).sin()) as f64;
        let nx = self.my_angle.cos() as f64;
        let nz = self.my_angle.sin() as f64;
        let tnx = -(self.my_angle.sin() as f64) * self.dir_sign as f64;
        let tnz = self.my_angle.cos() as f64 * self.dir_sign as f64;
        let side = CIRCLE_WANDER_A as f64
            * ((age + self.seed_f * 3.0) * CIRCLE_WANDER_F).sin() as f64;
        let raw_x = self.sm_center_x + nx * r_eff + tnx * side;
        let raw_z = self.sm_center_z + nz * r_eff + tnz * side;
        let mob_y = cx
            .mob()
            .entity()
            .position(cx.host())
            .map_or(self.sm_target_y, |p| p[1]);
        let raw_y = self.find_ground_y(cx, raw_x, raw_z, mob_y);
        self.sm_target_x += (raw_x - self.sm_target_x) * 0.35;
        self.sm_target_z += (raw_z - self.sm_target_z) * 0.35;
        let dy = (raw_y - self.sm_target_y).clamp(-0.4, 0.4);
        self.sm_target_y += dy;
        let pos = cx
            .mob()
            .entity()
            .position(cx.host())
            .unwrap_or([self.sm_target_x, self.sm_target_y, self.sm_target_z]);
        let dx = self.sm_target_x - pos[0];
        let dz = self.sm_target_z - pos[2];
        self.recalc_waypoint_ticker += 1;
        if dx * dx + dz * dz > 4.0 || self.recalc_waypoint_ticker >= 8 {
            self.recalc_waypoint_ticker = 0;
            let _ = cx.move_to(
                [self.sm_target_x, self.sm_target_y, self.sm_target_z],
                self.eff_speed,
            );
        }
        let target_yaw = (tnz.atan2(tnx) * 57.295_779_513_082_32) as f32 - 90.0;
        self.sm_yaw = circle_approach_angle(self.sm_yaw, target_yaw, 20.0);
        // EntityLivingBase.getEyeHeight: height * 0.85.
        let eye = cx
            .mob()
            .entity()
            .bounding_box(cx.host())
            .map_or(1.62, |b| (b[1][1] - b[0][1]) * 0.85);
        cx.look_at([self.sm_target_x, self.sm_target_y + eye, self.sm_target_z]);
        let mut push = [tnx * CIRCLE_TANGENT_PUSH, 0.0, tnz * CIRCLE_TANGENT_PUSH];
        let me = cx.mob().entity();
        if let (Some(p), Some(level)) = (me.position(cx.host()), me.level(cx.host())) {
            let dims = me
                .bounding_box(cx.host())
                .map(|b| [b[1][0] - b[0][0], b[1][1] - b[0][1], b[1][2] - b[0][2]])
                .unwrap_or([0.6, 1.95, 0.6]);
            let (hw, hh) = (dims[0] * 0.5 + 0.6, dims[1] * 0.5 + 0.2);
            let crowd = level
                .entities_in(
                    cx.host(),
                    [p[0] - hw, p[1] - hh, p[2] - hw],
                    [p[0] + hw, p[1] + hh, p[2] + hw],
                )
                .unwrap_or_default();
            for other in crowd {
                if other.id() == me.id() || cx.host().living(other).is_none() {
                    continue;
                }
                if let Some(op) = other.position(cx.host()) {
                    let ddx = p[0] - op[0];
                    let ddz = p[2] - op[2];
                    let d2 = ddx * ddx + ddz * ddz + 0.001;
                    let strength = 0.035_f64.min(0.02 / d2);
                    push[0] += (ddx * 0.5 + tnx * 0.5) * strength;
                    push[2] += (ddz * 0.5 + tnz * 0.5) * strength;
                }
            }
        }
        push_velocity_vec_signal(id, push);
    }
}

// ---- Kirin judgement cuts (EntityKirin.java:325-440,
// EntityProjectileKirinSlash.java:45-365) ----
//
// The reference slash is an invisible, non-colliding entity whose only
// client-visible part is its model; all gameplay is the server-side segment
// test. The port keeps that simulation in KIRIN_SLASHES without a world
// entity, so damage, hit ordering and lifetimes match while the slash
// rendering and redstone particles stay client-side exceptions.

struct KirinPendingSlash {
    target: u32,
    delay: i32,
    dir_x: f64,
    dir_z: f64,
    before: f64,
    side: f64,
    vert: f64,
    yaw: f32,
    pitch: f32,
    length: f32,
    damage: f32,
    grow: i32,
    life: i32,
}

struct KirinSlash {
    owner: u32,
    start: [f64; 3],
    max_length: f32,
    damage: f32,
    grow: i32,
    life: i32,
    age: i32,
    hit_pop: i32,
    yaw: f32,
    pitch: f32,
    hit: HashSet<u32>,
}

static KIRIN_PENDING: OnceLock<Mutex<HashMap<u32, Vec<KirinPendingSlash>>>> = OnceLock::new();
static KIRIN_SLASHES: OnceLock<Mutex<HashMap<u64, KirinSlash>>> = OnceLock::new();
static KIRIN_NEXT_SLASH: AtomicU64 = AtomicU64::new(1);

fn kirin_pending() -> &'static Mutex<HashMap<u32, Vec<KirinPendingSlash>>> {
    KIRIN_PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn kirin_slashes() -> &'static Mutex<HashMap<u64, KirinSlash>> {
    KIRIN_SLASHES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn kirin_signed_range(random: &mut mod_api::LegacyRandom, min: f64, max: f64) -> f64 {
    let value = min + random.next_double() * (max - min);
    if random.next_boolean() {
        value
    } else {
        -value
    }
}

/// EntityKirin.spawnJudgementCuts (:352-396): 42 pending slashes around the
/// target, drawing the entity RNG in the reference order.
fn queue_judgement_cuts(cx: &mut GoalContext<'_>, target: mod_api::LivingRef) {
    let id = cx.mob().entity().id();
    let target_id = target.entity().id();
    let is_player = kind_str(cx.host(), target.entity()) == "minecraft:player";
    let height = target
        .entity()
        .bounding_box(cx.host())
        .map_or(1.8, |b| b[1][1] - b[0][1]) as f64;
    let charge_pitch = 0.95 + cx.random().next_float() * 0.08;
    push_sound_signal_at(id, "srp_core:kirin.projectile_charge", 4.0, charge_pitch);
    let count = 42;
    let damage = if is_player { 8.0f32 } else { 10.0 };
    let charge_delay = 60;
    let mut list = Vec::with_capacity(count as usize);
    for i in 0..count {
        let pass_angle = cx.random().next_double() * std::f64::consts::PI * 2.0;
        let dir_x = pass_angle.cos();
        let dir_z = pass_angle.sin();
        let before = 22.0 + cx.random().next_double() * 16.0;
        let side;
        let vert;
        if is_player {
            let close = cx.random().next_float();
            side = if close < 0.55 {
                kirin_signed_range(cx.random(), 2.4, 5.2)
            } else if close < 0.88 {
                kirin_signed_range(cx.random(), 5.5, 10.0)
            } else {
                kirin_signed_range(cx.random(), 10.0, 22.0)
            };
            let roll = cx.random().next_float();
            vert = if roll < 0.62 {
                (cx.random().next_double() - 0.5) * 2.2
            } else if roll < 0.9 {
                (cx.random().next_double() - 0.5) * 5.0
            } else {
                (cx.random().next_double() - 0.5) * 9.0
            };
        } else {
            let close = cx.random().next_float();
            side = if close < 0.7 {
                (cx.random().next_double() - 0.5) * 1.2
            } else if close < 0.92 {
                (cx.random().next_double() - 0.5) * 3.0
            } else {
                kirin_signed_range(cx.random(), 4.0, 8.0)
            };
            let roll = cx.random().next_float();
            vert = if roll < 0.75 {
                (cx.random().next_double() - 0.5) * (height * 0.45).max(1.0)
            } else if roll < 0.94 {
                (cx.random().next_double() - 0.5) * (height * 0.8).max(2.0)
            } else {
                (cx.random().next_double() - 0.5) * (height * 1.2).max(3.0)
            };
        }
        let yaw = dir_x.atan2(dir_z).to_degrees() as f32;
        let pitch = if is_player {
            if cx.random().next_float() < 0.1 {
                -60.0 + cx.random().next_float() * 120.0
            } else {
                -14.0 + cx.random().next_float() * 28.0
            }
        } else if cx.random().next_float() < 0.08 {
            -35.0 + cx.random().next_float() * 70.0
        } else {
            -8.0 + cx.random().next_float() * 16.0
        };
        // Roll is client-side only, but its draw stays in the sequence.
        let _roll = cx.random().next_double() * 360.0;
        let length = 110.0 + cx.random().next_float() * 75.0;
        let delay = charge_delay + i as i32 + cx.random().next_int_bound(5).unwrap_or(0);
        let grow = 4 + cx.random().next_int_bound(8).unwrap_or(0);
        let life = 55 + cx.random().next_int_bound(18).unwrap_or(0);
        list.push(KirinPendingSlash {
            target: target_id,
            delay,
            dir_x,
            dir_z,
            before,
            side,
            vert,
            yaw,
            pitch,
            length,
            damage,
            grow,
            life,
        });
    }
    if let Ok(mut map) = kirin_pending().lock() {
        map.insert(id, list);
    }
}

/// EntityProjectileKirinSlash.getSlashDirection (:336-347).
fn kirin_slash_dir(yaw: f32, pitch: f32) -> [f64; 3] {
    let yaw_rad = yaw as f64 * std::f64::consts::PI / 180.0;
    let pitch_rad = pitch as f64 * std::f64::consts::PI / 180.0;
    let dir = [
        yaw_rad.sin() * pitch_rad.cos(),
        -pitch_rad.sin(),
        yaw_rad.cos() * pitch_rad.cos(),
    ];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1.0e-4 {
        [0.0, 0.0, 1.0]
    } else {
        [dir[0] / len, dir[1] / len, dir[2] / len]
    }
}

fn kirin_point_in_box(p: [f64; 3], b: [f64; 6]) -> bool {
    p[0] >= b[0]
        && p[0] <= b[3]
        && p[1] >= b[1]
        && p[1] <= b[4]
        && p[2] >= b[2]
        && p[2] <= b[5]
}

/// Pending slash spawning (EntityKirin.updatePendingJudgementCuts :398-424)
/// and the slash simulation (EntityProjectileKirinSlash :160-365).
fn tick_kirin(host: &mut dyn ServerHost) {
    let ready: Vec<(u32, KirinPendingSlash)> = {
        let Ok(mut map) = kirin_pending().lock() else {
            return;
        };
        let owners: Vec<u32> = map.keys().copied().collect();
        for owner in owners {
            let alive = host.entity(owner).and_then(|e| host.living(e)).is_some();
            if !alive {
                map.remove(&owner);
            }
        }
        let mut ready = Vec::new();
        for (owner, list) in map.iter_mut() {
            let mut i = 0;
            while i < list.len() {
                list[i].delay -= 1;
                if list[i].delay > 0 {
                    i += 1;
                    continue;
                }
                ready.push((*owner, list.remove(i)));
            }
        }
        ready
    };
    for (owner, s) in ready {
        let Some(target) = host.entity(s.target) else {
            continue;
        };
        if host.living(target).is_none() {
            continue;
        }
        let (Some(tpos), Some(tbox)) = (
            target.position(host as &dyn Host),
            target.bounding_box(host as &dyn Host),
        ) else {
            continue;
        };
        let cy = tbox[0][1] + (tbox[1][1] - tbox[0][1]) * 0.55;
        let at = [
            tpos[0] - s.dir_x * s.before - s.dir_z * s.side,
            cy + s.vert,
            tpos[2] - s.dir_z * s.before + s.dir_x * s.side,
        ];
        let dim = entity_dim_name(host, owner);
        if let Some(level) = host.level(&dim) {
            // The reference pitch is a fresh random draw; fixed here.
            play_sound_at(
                host,
                level,
                at,
                "srp_core:kirin.projectile_summon",
                SoundSource::Hostile,
                0.85,
                0.9,
            );
        }
        let sid = KIRIN_NEXT_SLASH.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut map) = kirin_slashes().lock() {
            map.insert(
                sid,
                KirinSlash {
                    owner,
                    start: at,
                    max_length: s.length,
                    damage: s.damage,
                    grow: s.grow,
                    life: s.life,
                    age: 0,
                    hit_pop: -1,
                    yaw: s.yaw,
                    pitch: s.pitch,
                    hit: HashSet::new(),
                },
            );
        }
    }
    let ids: Vec<u64> = match kirin_slashes().lock() {
        Ok(map) => map.keys().copied().collect(),
        Err(_) => return,
    };
    for sid in ids {
        let mut s = match kirin_slashes().lock() {
            Ok(mut map) => match map.remove(&sid) {
                Some(s) => s,
                None => continue,
            },
            Err(_) => return,
        };
        let mut discard = false;
        s.age += 1;
        if host.entity(s.owner).and_then(|e| host.living(e)).is_none() {
            discard = true;
        }
        if !discard && s.hit_pop >= 0 {
            s.hit_pop += 1;
            if s.hit_pop >= 6 {
                discard = true;
            }
        }
        if !discard && s.hit_pop < 0 && s.age > s.life {
            discard = true;
        }
        if !discard && s.hit_pop < 0 && s.age >= 0 {
            let raw = (s.age as f64 / s.grow.max(1) as f64).clamp(0.0, 1.0);
            let growth = (1.0 - (1.0 - raw) * (1.0 - raw)) as f32;
            if growth > 0.0 {
                let len = (s.max_length * growth).max(1.0) as f64;
                let dir = kirin_slash_dir(s.yaw, s.pitch);
                let a = s.start;
                let b = [
                    a[0] + dir[0] * len,
                    a[1] + dir[1] * len,
                    a[2] + dir[2] * len,
                ];
                let ey = (len * 0.25).max(4.0);
                if let Some(level) = host
                    .entity(s.owner)
                    .and_then(|e| e.level(host as &dyn Host))
                {
                    let victims = level
                        .entities_in(
                            host as &dyn Host,
                            [a[0] - len, a[1] - ey, a[2] - len],
                            [a[0] + 0.25 + len, a[1] + 0.25 + ey, a[2] + 0.25 + len],
                        )
                        .unwrap_or_default();
                    for mob in victims {
                        if mob.id() == s.owner || s.hit.contains(&mob.id()) {
                            continue;
                        }
                        if kind_str(host as &dyn Host, mob).starts_with("srp_core:") {
                            continue;
                        }
                        let Some(mbox) = mob.bounding_box(host as &dyn Host) else {
                            continue;
                        };
                        let hb = [
                            mbox[0][0] - 0.35,
                            mbox[0][1] - 0.25,
                            mbox[0][2] - 0.35,
                            mbox[1][0] + 0.35,
                            mbox[1][1] + 0.25,
                            mbox[1][2] + 0.35,
                        ];
                        if !kirin_segment_hits_box(a, b, hb)
                            && !kirin_point_in_box(a, hb)
                            && !kirin_point_in_box(b, hb)
                        {
                            continue;
                        }
                        let Some(victim) = host.living(mob) else {
                            continue;
                        };
                        s.hit.insert(mob.id());
                        s.hit_pop = 0;
                        if let Some(mpos) = mob.position(host as &dyn Host) {
                            if let Some(level) = host
                                .entity(s.owner)
                                .and_then(|e| e.level(host as &dyn Host))
                            {
                                // The reference pitch is a fresh random draw; fixed here.
                                play_sound_at(
                                    host,
                                    level,
                                    [
                                        mpos[0],
                                        mpos[1] + (mbox[1][1] - mbox[0][1]) * 0.5,
                                        mpos[2],
                                    ],
                                    "srp_core:kirin.projectile_impact",
                                    SoundSource::Hostile,
                                    0.45,
                                    1.0,
                                );
                            }
                        }
                        let attacker = host.entity(s.owner);
                        if kind_str(host as &dyn Host, mob) == "minecraft:player" {
                            // The reference writes exactly 2.0 health through
                            // forceExactHealthDamage; the SDK exposes no
                            // current-health read, so this is a 2.0 hurt
                            // (armor may reduce it): recorded exception.
                            let _ =
                                host.living_hurt(victim, 2.0, "minecraft:mob_attack", attacker);
                        } else {
                            let _ =
                                host.living_hurt(victim, s.damage, "minecraft:mob_attack", attacker);
                        }
                        break;
                    }
                }
            }
        }
        if discard {
            continue;
        }
        if let Ok(mut map) = kirin_slashes().lock() {
            map.insert(sid, s);
        }
    }
}

// ---- Pullball (EntityProjectilePullball.java:31-103) and the pulling
// specials (EntityLeer.java:447-493, EntitySpeBear.java:447-495) ----
//
// The reference pullball is a fireball entity; the port simulates its straight
// accelerated flight server-side (no world entity) and hands the first valid
// target to the spider, which then pulls it toward itself every tick.

#[derive(Clone, Copy, PartialEq)]
enum FireballKind {
    Pull,
    Alafha,
    DragonE,
}

struct PullBall {
    owner: u32,
    pos: [f64; 3],
    motion: [f64; 3],
    accel: [f64; 3],
    age: i32,
    factor: f64,
    nausea_amp: i32,
    nausea_duration: i32,
    kind: FireballKind,
}

#[derive(Clone, Copy)]
struct PullState {
    targeted: u32,
    pulling: i32,
    can_pull: bool,
}

static PULL_BALLS: OnceLock<Mutex<HashMap<u64, PullBall>>> = OnceLock::new();
static PULL_STATES: OnceLock<Mutex<HashMap<u32, PullState>>> = OnceLock::new();
static PULL_NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn pull_balls() -> &'static Mutex<HashMap<u64, PullBall>> {
    PULL_BALLS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pull_states() -> &'static Mutex<HashMap<u32, PullState>> {
    PULL_STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pull_state_target(id: u32) -> u32 {
    pull_states()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).map(|st| st.targeted))
        .unwrap_or(0)
}

fn pull_state_can_pull(id: u32) -> bool {
    pull_states()
        .lock()
        .ok()
        .and_then(|map| map.get(&id).map(|st| st.can_pull))
        .unwrap_or(true)
}

/// EntityProjectilePullball (:31-103): a fireball-like straight flight that
/// latches onto the first valid living target and hands it to the spider.
fn tick_pullballs(host: &mut dyn ServerHost) {
    let ids: Vec<u64> = match pull_balls().lock() {
        Ok(map) => map.keys().copied().collect(),
        Err(_) => return,
    };
    for id in ids {
        let mut ball = match pull_balls().lock() {
            Ok(mut map) => match map.remove(&id) {
                Some(ball) => ball,
                None => continue,
            },
            Err(_) => return,
        };
        ball.age += 1;
        // :76-79: at age 5 the horizontal acceleration is scaled.
        if ball.age == 5 {
            ball.accel[0] *= ball.factor;
            ball.accel[2] *= ball.factor;
        }
        for i in 0..3 {
            ball.motion[i] += ball.accel[i];
            ball.pos[i] += ball.motion[i];
        }
        let Some(level) = host
            .entity(ball.owner)
            .and_then(|e| e.level(host as &dyn Host))
        else {
            continue;
        };
        // EntityFireball ray trace: approximated by the cell's block.
        let cell = [
            ball.pos[0].floor() as i32,
            ball.pos[1].floor() as i32,
            ball.pos[2].floor() as i32,
        ];
        let block = level
            .block_state(host as &dyn Host, cell)
            .and_then(|s| host.block_state_string(s));
        if block.is_some_and(|name| !natural_air_like(&name)) {
            let dim = entity_dim_name(host, ball.owner);
            match ball.kind {
                FireballKind::Alafha => alafha_impact(host, &dim, ball.pos, ball.owner),
                FireballKind::DragonE => dragon_impact(host, &dim, ball.pos, ball.owner),
                FireballKind::Pull => place_pull_webs(host, &dim, level, ball.pos, id),
            }
            continue;
        }
        // :84-99: 2-block scan for a valid living target.
        let nearby = level
            .entities_in(
                host as &dyn Host,
                [ball.pos[0] - 2.0, ball.pos[1] - 2.0, ball.pos[2] - 2.0],
                [ball.pos[0] + 2.3, ball.pos[1] + 2.3, ball.pos[2] + 2.3],
            )
            .unwrap_or_default();
        let owner = host.entity(ball.owner);
        let mut consumed = false;
        if ball.kind != FireballKind::Pull {
            // EntityFireball ray trace hits the first living entity; the port
            // approximates it by proximity to the ball.
            let close = nearby.iter().copied().find(|mob| {
                mob.id() != ball.owner
                    && host.living(*mob).is_some()
                    && mob.position(host as &dyn Host).is_some_and(|p| {
                        (p[0] - ball.pos[0]).abs() < 0.7
                            && (p[1] - ball.pos[1]).abs() < 1.7
                            && (p[2] - ball.pos[2]).abs() < 0.7
                    })
            });
            if close.is_some() {
                let dim = entity_dim_name(host, ball.owner);
                match ball.kind {
                    FireballKind::Alafha => alafha_impact(host, &dim, ball.pos, ball.owner),
                    FireballKind::DragonE => dragon_impact(host, &dim, ball.pos, ball.owner),
                    FireballKind::Pull => {}
                }
                continue;
            }
        }
        for mob in nearby {
            let ks = kind_str(host as &dyn Host, mob);
            if ks.starts_with("srp_core:") || host.living(mob).is_none() {
                continue;
            }
            // checkAttackTarget (EntitySpeBear.java:279-281,
            // EntityLeer.java:344-352) is approximated by the owner's LoS.
            let los = owner
                .and_then(|o| host.living(o))
                .and_then(|l| l.has_line_of_sight(host as &dyn Host, mob))
                .unwrap_or(false);
            if !los {
                continue;
            }
            apply_effect(host, mob, "minecraft:nausea", ball.nausea_duration, ball.nausea_amp);
            set_parasite_status(ball.owner, 3);
            if let Ok(mut map) = pull_states().lock() {
                map.insert(
                    ball.owner,
                    PullState {
                        targeted: mob.id(),
                        pulling: 0,
                        can_pull: true,
                    },
                );
            }
            consumed = true;
            break;
        }
        if !consumed {
            if let Ok(mut map) = pull_balls().lock() {
                map.insert(id, ball);
            }
        }
    }
}

/// EntityProjectileAlafhaBall.onImpact (:53-66): 3-block AoE, needler 300/0,
/// ALAFHA_ATTACK_DAMAGE (30), the toxic cloud and (for Heblu) an OrbBoom.
fn alafha_impact(host: &mut dyn ServerHost, dim: &str, at: [f64; 3], owner: u32) {
    let Some(level) = host.level(dim) else {
        return;
    };
    let attacker = host.entity(owner);
    for affected in entities_near(host, level, at, 3.0) {
        if kind_str(host as &dyn Host, affected).starts_with("srp_core:") {
            continue;
        }
        apply_effect(host, affected, "srp_core:needler", 300, 0);
        if let Some(victim) = host.living(affected) {
            let _ = host.living_hurt(victim, 30.0, "minecraft:mob_attack", attacker);
        }
    }
    spawn_cloud(host, dim, at, owner, 5.0);
    // EntityHeblu.java:749-751: EntityOrbBoom(world, owner, fuse 15, waitStart 1).
    if let Some(eid) = host.summon(dim, "srp_core:orbboom", at, Compound::new()) {
        if let Ok(mut map) = launched_projectiles().lock() {
            map.insert(
                eid,
                LaunchedProjectile {
                    spawned_tick: TICK.load(Ordering::Relaxed),
                    owner,
                    fuse: 15,
                    blast: ORB_TUNING.blast,
                    damage: 0.0,
                    kind: SrpProjectile::OrbBoom,
                    vel: [0.0; 3],
                    accel: [0.0; 3],
                    stage: 0,
                    last_tick: 0,
                    ground_ticks: 0,
                    start: 1,
                    burst: 5,
                    host_id: 0,
                    life_ticks: 0,
                    payload: "",
                },
            );
        }
    }
}

/// EntityProjectileDragonE.onImpact (:60-82): 4-block AoE, VIRA 200/1,
/// INFDRAGONE_RANGED_ATTACK_DAMAGE (20) and a dragon-breath cloud.
fn dragon_impact(host: &mut dyn ServerHost, dim: &str, at: [f64; 3], owner: u32) {
    let Some(level) = host.level(dim) else {
        return;
    };
    let attacker = host.entity(owner);
    for affected in entities_near(host, level, at, 4.0) {
        if kind_str(host as &dyn Host, affected).starts_with("srp_core:") {
            continue;
        }
        apply_effect(host, affected, "srp_core:viral", 200, 1);
        if let Some(victim) = host.living(affected) {
            let _ = host.living_hurt(victim, 20.0, "minecraft:mob_attack", attacker);
        }
    }
    // The reference cloud adds levitation 300/0 and instant health 1/1; the
    // generic cloud applies its own effect set (recorded approximation).
    spawn_cloud(host, dim, at, owner, 3.5);
}

/// EntityProjectilePullball.setWebsAround (:91-102): 1..3 webs in air cells
/// around the impact. java.util.Random is replaced by a deterministic
/// xorshift seeded with the ball id.
fn place_pull_webs(
    host: &mut dyn ServerHost,
    dim: &str,
    level: mod_api::LevelRef,
    pos: [f64; 3],
    seed: u64,
) {
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = |bound: u32| -> u32 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as u32
    };
    let offsets = [-1, 0, 1];
    let total = next(3) + 1;
    for _ in 0..total {
        let ox = offsets[next(3) as usize];
        let oy = offsets[next(3) as usize];
        let oz = offsets[next(3) as usize];
        let p = [
            pos[0].floor() as i32 + ox,
            pos[1].floor() as i32 + oy,
            pos[2].floor() as i32 + oz,
        ];
        let air = level
            .block_state(host as &dyn Host, p)
            .and_then(|s| host.block_state_string(s))
            .is_some_and(|name| name == "minecraft:air");
        if air {
            // SRPBlocks.SRPWeb default state; the port has three web variants.
            let _ = set_block_safe(host, dim, p, "srp_core:srpweb_one");
        }
    }
}

/// The spider-side pull (EntitySpeBear.java:141-200): the targeted entity is
/// drawn toward the spider and debuffed, for at most 200 ticks.
fn tick_pulls(host: &mut dyn ServerHost) {
    let entries: Vec<(u32, PullState)> = match pull_states().lock() {
        Ok(map) => map.iter().map(|(id, st)| (*id, *st)).collect(),
        Err(_) => return,
    };
    for (spider, mut st) in entries {
        if !st.can_pull {
            st.pulling -= 1;
            if st.pulling == 0 {
                st.can_pull = true;
            }
        }
        if st.targeted != 0 {
            let owner = host.entity(spider);
            let target = host.entity(st.targeted);
            match (owner, target) {
                (Some(owner), Some(target)) => {
                    if let (Some(op), Some(tp)) = (
                        owner.position(host as &dyn Host),
                        target.position(host as &dyn Host),
                    ) {
                        let delta = [op[0] - tp[0], op[1] - tp[1], op[2] - tp[2]];
                        let dist = (delta[0] * delta[0]
                            + delta[1] * delta[1]
                            + delta[2] * delta[2])
                            .sqrt();
                        if dist != 0.0 {
                            if let Some(v) = target.velocity(host as &dyn Host) {
                                let _ = target.set_velocity(
                                    host,
                                    [
                                        v[0] + delta[0] / dist * 0.1,
                                        v[1] + delta[1] / dist * 0.1,
                                        v[2] + delta[2] / dist * 0.1,
                                    ],
                                );
                            }
                        }
                        // EntitySpeBear.java:159-161 while pulling.
                        apply_effect(host, target, "minecraft:nausea", 20, 1);
                        apply_effect(host, target, "minecraft:weakness", 20, 1);
                    }
                    st.pulling += 1;
                    if st.pulling > 200 {
                        st.targeted = 0;
                        st.can_pull = false;
                    }
                }
                _ => st.targeted = 0,
            }
        }
        if let Ok(mut map) = pull_states().lock() {
            if st.targeted == 0 && st.can_pull && st.pulling <= 0 {
                map.remove(&spider);
            } else {
                map.insert(spider, st);
            }
        }
    }
}

/// EntityAIKirinBlink (EntityKirin.java:184, priority 2): charge for 60 ticks,
/// then teleport next to a far visible target and steal half of a nearby
/// non-parasite's health. The client charge field (setBlinkCharge) and the
/// obfuscated vanilla charge sound are recorded exceptions; the static
/// tryBlinkToNearbyLand recovery is driven by kirin tick state the port has
/// no field for.
struct SrpKirinBlinkGoal {
    target_pos: Option<[i32; 3]>,
    charge_ticks: i32,
    next_allowed_tick: i32,
}

impl Default for SrpKirinBlinkGoal {
    fn default() -> Self {
        Self {
            target_pos: None,
            charge_ticks: 0,
            next_allowed_tick: 0,
        }
    }
}

const KIRIN_CHARGE_TIME: i32 = 60;
const KIRIN_COOLDOWN_TICKS: i32 = 200;
const KIRIN_MIN_FAR_DIST_SQ: f64 = 256.0;

fn kirin_eye_height(cx: &mut GoalContext<'_>) -> f64 {
    cx.mob()
        .entity()
        .bounding_box(cx.host())
        .map_or(1.62, |b| (b[1][1] - b[0][1]) * 0.85)
}

fn kirin_can_see_sky(cx: &mut GoalContext<'_>, pos: [i32; 3]) -> bool {
    let Some(level) = cx.mob().entity().level(cx.host()) else {
        return false;
    };
    level.brightness(cx.host(), mod_api::LightLayer::Sky, pos) == Some(15)
}

fn kirin_spot_valid(cx: &mut GoalContext<'_>, p: [i32; 3]) -> bool {
    let Some(level) = cx.mob().entity().level(cx.host()) else {
        return false;
    };
    if !level.is_loaded(cx.host(), p) {
        return false;
    }
    // new AxisAlignedBB(p).shrink(0.05)
    let aabb = [
        p[0] as f64 + 0.05,
        p[1] as f64 + 0.05,
        p[2] as f64 + 0.05,
        p[0] as f64 + 0.95,
        p[1] as f64 + 0.95,
        p[2] as f64 + 0.95,
    ];
    if level
        .collision_boxes(cx.host(), aabb)
        .is_some_and(|b| !b.is_empty())
    {
        return false;
    }
    let below = [
        p[0] as f64,
        p[1] as f64 - 1.0,
        p[2] as f64,
        p[0] as f64 + 1.0,
        p[1] as f64,
        p[2] as f64 + 1.0,
    ];
    level
        .collision_boxes(cx.host(), below)
        .is_some_and(|b| !b.is_empty())
}

/// EntityAIKirinBlink.hasLineOfSight: the destination is not blocked by a
/// collider, then the mob's own entity senses see the target.
fn kirin_has_los(
    cx: &mut GoalContext<'_>,
    target: mod_api::LivingRef,
    to: [i32; 3],
) -> bool {
    let me = cx.mob().entity();
    let Some(pos) = me.position(cx.host()) else {
        return false;
    };
    let eye = kirin_eye_height(cx);
    let from = [pos[0], pos[1] + eye, pos[2]];
    let dest = [to[0] as f64 + 0.5, to[1] as f64 + 0.5, to[2] as f64 + 0.5];
    if kirin_ray_blocked(cx, from, dest) {
        return false;
    }
    cx.host()
        .living(me)
        .and_then(|l| l.has_line_of_sight(cx.host(), target.entity()))
        .unwrap_or(false)
}

/// Level.rayTraceBlocks(from, to, stopOnLiquid=false,
/// ignoreBlockWithoutBoundingBox=true, returnLastUncollidableBlock=false)
/// over collider shapes: walk the voxels the segment enters and report the
/// first collision box it meets.
fn kirin_ray_blocked(cx: &mut GoalContext<'_>, from: [f64; 3], to: [f64; 3]) -> bool {
    let Some(level) = cx.mob().entity().level(cx.host()) else {
        return false;
    };
    let dir = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    if dir == [0.0; 3] {
        return false;
    }
    let mut pos = [
        from[0].floor() as i32,
        from[1].floor() as i32,
        from[2].floor() as i32,
    ];
    let end = [
        to[0].floor() as i32,
        to[1].floor() as i32,
        to[2].floor() as i32,
    ];
    let step = [
        if dir[0] > 0.0 { 1 } else { -1 },
        if dir[1] > 0.0 { 1 } else { -1 },
        if dir[2] > 0.0 { 1 } else { -1 },
    ];
    let mut t_max = [f64::INFINITY; 3];
    let mut t_delta = [f64::INFINITY; 3];
    for axis in 0..3 {
        if dir[axis] != 0.0 {
            let face = (pos[axis] + i32::from(step[axis] > 0)) as f64;
            t_max[axis] = (face - from[axis]) / dir[axis];
            t_delta[axis] = (1.0 / dir[axis]).abs();
        }
    }
    let max_steps = (end[0] - pos[0]).abs()
        + (end[1] - pos[1]).abs()
        + (end[2] - pos[2]).abs()
        + 3;
    for _ in 0..max_steps {
        let aabb = [
            pos[0] as f64,
            pos[1] as f64,
            pos[2] as f64,
            pos[0] as f64 + 1.0,
            pos[1] as f64 + 1.0,
            pos[2] as f64 + 1.0,
        ];
        if let Some(boxes) = level.collision_boxes(cx.host(), aabb) {
            if boxes.iter().any(|b| kirin_segment_hits_box(from, to, *b)) {
                return true;
            }
        }
        if pos == end {
            break;
        }
        let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
            0
        } else if t_max[1] <= t_max[2] {
            1
        } else {
            2
        };
        pos[axis] += step[axis];
        t_max[axis] += t_delta[axis];
    }
    false
}

fn kirin_segment_hits_box(from: [f64; 3], to: [f64; 3], b: [f64; 6]) -> bool {
    let mut tmin = 0.0f64;
    let mut tmax = 1.0f64;
    for axis in 0..3 {
        let d = to[axis] - from[axis];
        if d.abs() < 1e-9 {
            if from[axis] < b[axis] || from[axis] > b[axis + 3] {
                return false;
            }
        } else {
            let t1 = (b[axis] - from[axis]) / d;
            let t2 = (b[axis + 3] - from[axis]) / d;
            let (lo, hi) = if t1 < t2 { (t1, t2) } else { (t2, t1) };
            tmin = tmin.max(lo);
            tmax = tmax.min(hi);
            if tmin > tmax {
                return false;
            }
        }
    }
    true
}

fn kirin_is_indoors(cx: &mut GoalContext<'_>, target: mod_api::LivingRef) -> bool {
    let Some(tpos) = target.entity().position(cx.host()) else {
        return true;
    };
    let eye = target
        .entity()
        .bounding_box(cx.host())
        .map_or(1.62, |b| (b[1][1] - b[0][1]) * 0.85);
    let head = [
        tpos[0].floor() as i32,
        (tpos[1] + eye).floor() as i32,
        tpos[2].floor() as i32,
    ];
    for i in 0..3 {
        if kirin_can_see_sky(cx, [head[0], head[1] + i, head[2]]) {
            return false;
        }
    }
    true
}

fn kirin_find_blink_spot(cx: &mut GoalContext<'_>, target: mod_api::LivingRef) -> Option<[i32; 3]> {
    let tpos = target.entity().position(cx.host())?;
    let tp = [
        tpos[0].floor() as i32,
        tpos[1].floor() as i32,
        tpos[2].floor() as i32,
    ];
    for _ in 0..64 {
        let r = 1.5 + cx.random().next_double() * 22.5;
        let a = cx.random().next_double() * std::f64::consts::TAU;
        let x = (tp[0] as f64 + 0.5 + r * a.cos()).floor() as i32;
        let z = (tp[2] as f64 + 0.5 + r * a.sin()).floor() as i32;
        for y in [
            tp[1],
            tp[1] + 1,
            tp[1] - 1,
            tp[1] + 2,
            tp[1] - 2,
            tp[1] + 3,
            tp[1] - 3,
            tp[1] + 4,
            tp[1] - 4,
            tp[1] + 6,
            tp[1] - 6,
            tp[1] + 8,
            tp[1] - 8,
        ] {
            let p = [x, y, z];
            if !kirin_spot_valid(cx, p)
                || !kirin_can_see_sky(cx, [x, y + 1, z])
                || !kirin_has_los(cx, target, p)
            {
                continue;
            }
            return Some(p);
        }
    }
    None
}

fn kirin_blink_lifesteal(cx: &mut GoalContext<'_>) {
    let me = cx.mob().entity();
    let Some(pos) = me.position(cx.host()) else {
        return;
    };
    let Some(level) = me.level(cx.host()) else {
        return;
    };
    let radius = 5.0;
    let nearby = level
        .entities_in(
            cx.host(),
            [pos[0] - radius, pos[1] - radius, pos[2] - radius],
            [pos[0] + radius, pos[1] + radius, pos[2] + radius],
        )
        .unwrap_or_default();
    let mut victim = None;
    for other in nearby {
        if other.id() == me.id()
            || cx.host().living(other).is_none()
            || kind_str(cx.host(), other).starts_with("srp_core:")
        {
            continue;
        }
        victim = Some(other);
        break;
    }
    let Some(victim) = victim else {
        let pitch = 0.9 + cx.random().next_float() * 0.2;
        push_sound_signal_at(me.id(), "srp_core:alafha.hurt", 0.7, pitch);
        return;
    };
    let Some(vliving) = cx.host().living(victim) else {
        return;
    };
    let current = vliving.health(cx.host()).unwrap_or(0.0);
    if current <= 0.0 {
        return;
    }
    let stolen = current * 0.5;
    push_set_health_signal(victim.id(), (current - stolen).max(0.0));
    // forceHurtAnim writes the hurt-time fields; no goal/host surface exposes them.
    let pitch = 0.8 + cx.random().next_float() * 0.4;
    push_sound_signal_at(victim.id(), "srp_core:crux.hurt", 1.0, pitch);
    if stolen > 0.0 {
        let Some(kliving) = cx.host().living(me) else {
            return;
        };
        let health = kliving.health(cx.host()).unwrap_or(0.0);
        let max = kliving.max_health(cx.host()).unwrap_or(health);
        push_set_health_signal(me.id(), (health + stolen).min(max));
    }
}

impl Goal for SrpKirinBlinkGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn name(&self) -> &'static str {
        "SrpKirinBlink"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn is_interruptable(&self) -> bool {
        false
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let now = TICK.load(Ordering::Relaxed) as i32;
        if now < self.next_allowed_tick || parasite_status(cx.mob().entity().id()) >= 3 {
            return false;
        }
        let Some(target) = cx.attack_target() else {
            return false;
        };
        if cx
            .host()
            .living(cx.mob().entity())
            .and_then(|l| l.has_line_of_sight(cx.host(), target.entity()))
            != Some(true)
        {
            return false;
        }
        if kirin_is_indoors(cx, target) {
            return false;
        }
        let (Some(mpos), Some(tpos)) = (
            cx.mob().entity().position(cx.host()),
            target.entity().position(cx.host()),
        ) else {
            return false;
        };
        let dx = tpos[0] - mpos[0];
        let dy = tpos[1] - mpos[1];
        let dz = tpos[2] - mpos[2];
        if dx * dx + dy * dy + dz * dz <= KIRIN_MIN_FAR_DIST_SQ {
            return false;
        }
        let Some(pos) = kirin_find_blink_spot(cx, target) else {
            return false;
        };
        self.target_pos = Some(pos);
        true
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.charge_ticks > 0
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        self.charge_ticks = KIRIN_CHARGE_TIME;
        cx.stop_navigation();
        let me = cx.mob().entity();
        if let Some(v) = me.velocity(cx.host()) {
            push_velocity_vec_signal(me.id(), [-v[0], -v[1], -v[2]]);
        }
        // setBlinkCharge(targetPos, chargeTicks) is a client render field: exception.
        push_sound_signal_at(me.id(), "srp_core:omboo.death", 1.0, 0.9);
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let Some(target_pos) = self.target_pos else {
            self.charge_ticks = 0;
            return;
        };
        cx.stop_navigation();
        let me = cx.mob().entity();
        if let Some(v) = me.velocity(cx.host()) {
            push_velocity_vec_signal(me.id(), [-v[0], -v[1], -v[2]]);
        }
        // Charge sound: SoundEvents.field_187685_dH has no recovered name.
        self.charge_ticks -= 1;
        if self.charge_ticks > 0 {
            return;
        }
        push_teleport_signal(me.id(), target_pos);
        push_sound_signal_at(me.id(), "srp_core:infectedenderman.portal", 1.0, 1.0);
        kirin_blink_lifesteal(cx);
        self.next_allowed_tick = TICK.load(Ordering::Relaxed) as i32 + KIRIN_COOLDOWN_TICKS;
        self.target_pos = None;
        self.charge_ticks = 0;
    }
}

/// EntityAIGiveEffectsArea: every 60 ticks it buffs nearby parasites with
/// the configured effects, then waits out its cooldown. The reference
/// subtracts the whole cooldown from a 60-tick timer, so the first buff is
/// always at tick 60 and later ones are `cooldown` ticks apart.
struct SrpAreaEffectGoal {
    cooldown: i32,
    timer: i32,
}

impl SrpAreaEffectGoal {
    fn tick_timer(&mut self) -> bool {
        self.timer += 1;
        if self.timer >= 60 {
            self.timer -= self.cooldown;
            return true;
        }
        false
    }
}

impl Goal for SrpAreaEffectGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpAreaEffect"
    }
    fn can_use(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        true
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if self.tick_timer() {
            let me = cx.mob().entity().id();
            push_goal_signal(GoalSignalKind::AreaEffect, me, me);
        }
    }
}

/// EntityAIFlightLimits: every tick it nudges vertical velocity by 0.04
/// toward the allowed altitude band. The goal only reads the world; the
/// velocity write runs in the server signal handler.
struct SrpFlightLimitsGoal {
    limit: i32,
    ceiling: bool,
}

impl Goal for SrpFlightLimitsGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpFlightLimits"
    }
    fn can_use(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        true
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let Some(pos) = me.position(cx.host()) else {
            return;
        };
        let Some(level) = me.level(cx.host()) else {
            return;
        };
        let [bx, by, bz] = [
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ];
        let air = |y: i32| -> bool {
            level
                .block_state(cx.host(), [bx, y, bz])
                .and_then(|state| cx.host().block_state_string(state))
                .is_some_and(|name| {
                    matches!(
                        name.as_str(),
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
                })
        };
        let delta = if self.ceiling {
            match cx
                .attack_target()
                .and_then(|t| t.entity().position(cx.host()))
            {
                Some(target) if target[1] + self.limit as f64 > pos[1] => -0.04,
                Some(_) => 0.0,
                None if flight_how_much_neg(by - 1, 1, self.limit, &air) => -0.04,
                None => 0.0,
            }
        } else if flight_how_much_pos(by - 1, 1, self.limit, &air) {
            0.04
        } else {
            0.0
        };
        if delta != 0.0 {
            push_velocity_signal(me.id(), delta);
        }
    }
}

/// EntityAIBlockLight is constructed once, by EntityPMalleable.java:127,
/// with range 20 and light trigger 5. These are the 66 registered ids whose
/// hierarchy keeps it after constructor removals.
static SRP_BLOCK_LIGHT_ENTITIES: &[&str] = &[
    "ada_arachnida",
    "ada_bolster",
    "ada_burrower",
    "ada_devourer",
    "ada_longarms",
    "ada_manducater",
    "ada_reeker",
    "ada_summoner",
    "ada_tozoon",
    "ada_vermin",
    "ada_viscera",
    "ada_yelloweye",
    "anc_dreadnaut",
    "anc_overlord",
    "architect",
    "beckon_si",
    "beckon_sii",
    "beckon_siii",
    "beckon_siv",
    "bogle",
    "bomber_heavy",
    "bomber_light",
    "carrier_colony",
    "dispatcher_si",
    "dispatcher_sii",
    "dispatcher_siii",
    "dispatcher_siv",
    "dispatcherten",
    "draconite",
    "dredge",
    "grunt",
    "haunter",
    "host",
    "hostii",
    "kirin",
    "kyphosis",
    "mangler",
    "marauder",
    "monarch",
    "overseer",
    "pri_arachnida",
    "pri_bolster",
    "pri_burrower",
    "pri_devourer",
    "pri_longarms",
    "pri_manducater",
    "pri_reeker",
    "pri_summoner",
    "pri_tozoon",
    "pri_vermin",
    "pri_viscera",
    "pri_yelloweye",
    "rooter_si",
    "rooter_sii",
    "rooter_siii",
    "rooter_siv",
    "rooterball",
    "seeker",
    "seizer",
    "sentry",
    "succor",
    "thrall",
    "vigilante",
    "warden",
    "worm",
    "wraith",
];

/// `Material.PLANTS`, the one material EntityAIBlockLight lets through its
/// light check. The host has no material query, so the block name decides.
fn block_light_plant(name: &str) -> bool {
    const PARTS: &[&str] = &[
        "flower", "sapling", "grass", "fern", "bush", "vine", "tallgrass", "mushroom", "crop",
        "wheat", "carrot", "potato", "beetroot", "stem", "kelp", "seagrass", "cactus", "reeds",
        "sugar_cane", "lily", "chorus_plant", "bamboo",
    ];
    PARTS.iter().any(|part| name.contains(part))
}

fn block_name_only(name: &str) -> &str {
    name.split('[').next().unwrap_or(name)
}

/// The block-name part of `findSource`'s skip chain. The griefing blacklist
/// and whitelist are empty at their reference defaults. The host has no material
/// query: `Material.field_151567_E` (FIRE) is only `minecraft:fire`.
fn block_light_skipped(name: &str, emission: u8, light_trigger: i32) -> bool {
    if matches!(
        block_name_only(name),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:fire"
    ) {
        return true;
    }
    if name.starts_with("srp_core:") {
        return true;
    }
    if name.contains("water") || name.contains("lava") {
        return true;
    }
    if matches!(
        name,
        "minecraft:nether_portal"
            | "minecraft:end_portal"
            | "minecraft:end_gateway"
            | "minecraft:end_portal_frame"
    ) {
        return true;
    }
    (emission as i32) < light_trigger && !block_light_plant(name)
}

/// EntityAIBlockLight: finds a nearby light source (or plant), walks to it and
/// breaks it.
struct SrpBlockLightGoal {
    range: i32,
    light_trigger: i32,
    ticks: i32,
    target: Option<[i32; 3]>,
    progress_b: i32,
    idle: i32,
    needed_time: i32,
    block: Option<String>,
    disss: i32,
    prev_progress_b: i32,
    cant: Vec<[i32; 3]>,
}

impl SrpBlockLightGoal {
    fn new() -> Self {
        Self {
            range: 20,
            light_trigger: 5,
            ticks: 0,
            target: None,
            progress_b: 0,
            idle: 0,
            needed_time: 0,
            block: None,
            disss: 0,
            prev_progress_b: -1,
            cant: Vec::new(),
        }
    }

    fn find_source(&self, cx: &mut GoalContext<'_>) -> Option<[i32; 3]> {
        let me = cx.mob().entity();
        let pos = me.position(cx.host())?;
        let level = me.level(cx.host())?;
        let base = [
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ];
        if level
            .brightness(cx.host(), mod_api::LightLayer::Block, base)
            .unwrap_or(0)
            < self.light_trigger
            && cx.random().next_int_bound(3).unwrap_or(0) != 0
        {
            return None;
        }
        if me.vehicle(cx.host()).is_some() {
            return None;
        }
        // Entity.height (field_70131_O) is the entity dimensions' height.
        let height = me
            .dimensions(cx.host())
            .map(|d| d[1].floor() as i32)
            .unwrap_or(2);
        let mut best = 40000.0f64;
        let mut found = None;
        for i in -self.range..=self.range {
            for j in -4..=height {
                for k in -self.range..=self.range {
                    let at = [base[0] + i, base[1] + j, base[2] + k];
                    let Some(state) = level.block_state(cx.host(), at) else {
                        continue;
                    };
                    let Some(name) = cx.host().block_state_string(state) else {
                        continue;
                    };
                    let emission = cx.host().block_state_light_emission(state).unwrap_or(0);
                    if block_light_skipped(&name, emission, self.light_trigger) {
                        continue;
                    }
                    if self.cant.contains(&at) {
                        continue;
                    }
                    let dx = at[0] as f64 + 0.5 - pos[0];
                    let dy = at[1] as f64 + 0.5 - pos[1];
                    let dz = at[2] as f64 + 0.5 - pos[2];
                    let d = dx * dx + dy * dy + dz * dz;
                    if d < best {
                        best = d;
                        found = Some(at);
                    }
                }
            }
        }
        found
    }
}

impl Goal for SrpBlockLightGoal {
    fn flags(&self) -> GoalFlags {
        // EntityAIBase.setMutexBits(3): MOVE | LOOK.
        GoalFlags::MOVE.union(GoalFlags::LOOK)
    }
    fn name(&self) -> &'static str {
        "SrpBlockLight"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.ticks += 1;
        let me = cx.mob().entity();
        let Some(level) = me.level(cx.host()) else {
            return false;
        };
        if !generation_gene(level.dimension_id(), 7) {
            return false;
        }
        if self.ticks < 40 {
            return false;
        }
        self.ticks = 0;
        let grief = matches!(
            level.game_rule(cx.host(), "mobGriefing"),
            Ok(Some(mod_api::GameRuleValue::Bool(true)))
        );
        if !grief || cx.attack_target().is_some() {
            return false;
        }
        match self.find_source(cx) {
            Some(at) => {
                self.target = Some(at);
                true
            }
            None => false,
        }
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let Some(target) = self.target else {
            return false;
        };
        if cx.attack_target().is_some() {
            return false;
        }
        let me = cx.mob().entity();
        let Some(level) = me.level(cx.host()) else {
            return false;
        };
        let Some(state) = level.block_state(cx.host(), target) else {
            return false;
        };
        let Some(name) = cx.host().block_state_string(state) else {
            return false;
        };
        self.block
            .as_deref()
            .is_some_and(|b| block_name_only(b) == block_name_only(&name))
    }
    fn start(&mut self, cx: &mut GoalContext<'_>) {
        self.progress_b = 0;
        self.idle = 0;
        let Some(target) = self.target else {
            return;
        };
        let me = cx.mob().entity();
        let Some(level) = me.level(cx.host()) else {
            return;
        };
        let Some(state) = level.block_state(cx.host(), target) else {
            return;
        };
        self.block = cx.host().block_state_string(state);
        let hardness = cx.host().block_state_destroy_speed(state).unwrap_or(0.0);
        self.needed_time = (hardness * 10.0).max(0.0) as i32;
    }
    fn stop(&mut self, cx: &mut GoalContext<'_>) {
        cx.stop_navigation();
        self.prev_progress_b = -1;
        self.target = None;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let Some(target) = self.target else {
            return;
        };
        let me = cx.mob().entity();
        let Some(pos) = me.position(cx.host()) else {
            return;
        };
        let center = [
            target[0] as f64 + 0.5,
            target[1] as f64 + 0.5,
            target[2] as f64 + 0.5,
        ];
        let dx = center[0] - pos[0];
        let dy = center[1] - pos[1];
        let dz = center[2] - pos[2];
        let distance = dx * dx + dy * dy + dz * dz;
        if distance > 5.0 {
            let _ = cx.move_to([target[0] as f64, target[1] as f64, target[2] as f64], 1.1);
        }
        if me.vehicle(cx.host()).is_some() {
            self.stop(cx);
            return;
        }
        self.idle += 1;
        if distance.round() as i32 == self.disss {
            self.idle += 1;
        } else {
            self.idle = 0;
        }
        if self.idle == 120 {
            // EntityParasiteBase.skillBreakBlocks returns at once while
            // getBlockH() == 0, and nothing in the port sets those values.
        }
        if self.idle >= 240 {
            if !self.cant.contains(&target) {
                self.cant.push(target);
            }
            self.stop(cx);
            self.ticks += 30;
            return;
        }
        self.disss = distance.round() as i32;
        if distance <= 5.0 {
            let _ = cx.move_to([target[0] as f64, target[1] as f64, target[2] as f64], 0.0);
            self.progress_b += 1;
            self.idle = 0;
            // The reference divides by neededTime here; a zero-hardness light
            // source would throw. Break it on the first tick instead, with no
            // synthetic progress value.
            let i = if self.needed_time > 0 {
                self.progress_b / self.needed_time
            } else {
                -1
            };
            if i != self.prev_progress_b {
                push_block_signal(
                    GoalSignalKind::BreakProgress,
                    me.id(),
                    target,
                    i,
                );
                self.prev_progress_b = i;
            }
            if self.progress_b >= self.needed_time {
                push_block_signal(GoalSignalKind::DestroyBlock, me.id(), target, 0);
                self.progress_b = 0;
                self.ticks += 30;
            }
        }
    }
}

/// EntityAIBlockResidue constructor ranges, recovered per registered entity.
static SRP_BLOCK_RESIDUE_RANGES: &[(&str, i32)] = &[
    ("ada_bolster", 3),
    ("ada_summoner", 2),
    ("ada_viscera", 2),
    ("ada_manducater", 2),
    ("ada_reeker", 2),
    ("ada_arachnida", 2),
    ("ada_longarms", 2),
];

/// ParasiteEventEntity.getFloor (:929-941): the first air cell whose block
/// below is solid, walking at most `steps` cells up or down.
fn floor_pos(
    host: &dyn Host,
    level: mod_api::LevelRef,
    start: [i32; 3],
    steps: i32,
) -> Option<[i32; 3]> {
    let mut pos = start;
    let mut left = steps;
    while left > 0 {
        left -= 1;
        let name = level
            .block_state(host, pos)
            .and_then(|s| host.block_state_string(s))?;
        if is_air_name(&name) {
            let below = [pos[0], pos[1] - 1, pos[2]];
            let below_air = level
                .block_state(host, below)
                .and_then(|s| host.block_state_string(s))
                .map_or(false, |n| is_air_name(&n));
            if !below_air {
                return Some(pos);
            }
            pos = below;
        } else {
            pos = [pos[0], pos[1] + 1, pos[2]];
        }
    }
    None
}

fn is_air_name(name: &str) -> bool {
    matches!(
        block_name_only(name),
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
    )
}

/// `Block.isFullBlock`: the block's collision shape covers its whole cube.
fn block_is_full_cube(host: &dyn Host, level: mod_api::LevelRef, at: [i32; 3]) -> bool {
    let aabb = [
        at[0] as f64,
        at[1] as f64,
        at[2] as f64,
        at[0] as f64 + 1.0,
        at[1] as f64 + 1.0,
        at[2] as f64 + 1.0,
    ];
    let Some(boxes) = level.collision_boxes(host, aabb) else {
        return false;
    };
    boxes
        .iter()
        .any(|b| b.iter().zip(aabb.iter()).all(|(v, w)| (v - w).abs() < 1e-6))
}

/// EntityAIBlockResidue: a 160-tick countdown (shrinking one tick in five)
/// then a 100-tick sequence that infests the ground with InfestRemain.
struct SrpBlockResidueGoal {
    range: i32,
    counter: i32,
}

impl SrpBlockResidueGoal {
    fn new(range: i32) -> Self {
        Self {
            range,
            counter: 160,
        }
    }

    fn infest_ground(&self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let Some(pos) = me.position(cx.host()) else {
            return;
        };
        let Some(level) = me.level(cx.host()) else {
            return;
        };
        let y = (pos[1] + 0.1).floor() as i32;
        for dx in -self.range..=self.range {
            for dz in -self.range..=self.range {
                let at = [pos[0].floor() as i32 + dx, y, pos[2].floor() as i32 + dz];
                let Some(here) = level.block_state(cx.host(), at) else {
                    continue;
                };
                let Some(here_name) = cx.host().block_state_string(here) else {
                    continue;
                };
                let below = [at[0], at[1] - 1, at[2]];
                let Some(down) = level.block_state(cx.host(), below) else {
                    continue;
                };
                let Some(down_name) = cx.host().block_state_string(down) else {
                    continue;
                };
                if !is_air_name(&here_name)
                    || is_air_name(&down_name)
                    || block_name_only(&down_name) == "srp_core:infestedstain"
                    || !block_is_full_cube(cx.host(), level, below)
                    || cx.random().next_int_bound(2).unwrap_or(0) != 0
                {
                    continue;
                }
                push_block_signal(GoalSignalKind::ResidueBlock, me.id(), at, 0);
            }
        }
    }
}

impl Goal for SrpBlockResidueGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpBlockResidue"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let me = cx.mob().entity();
        let Some(level) = me.level(cx.host()) else {
            return false;
        };
        if !generation_gene(level.dimension_id(), 8) {
            return false;
        }
        if cx.attack_target().is_some() {
            return false;
        }
        !me.is_in_water(cx.host()).unwrap_or(false)
    }
    fn stop(&mut self, _cx: &mut GoalContext<'_>) {
        self.counter = 160;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if self.counter > 0 {
            if cx.random().next_int_bound(5).unwrap_or(1) == 0 {
                self.counter -= 1;
            }
            return;
        }
        self.counter -= 1;
        let me = cx.mob().entity();
        if self.counter == -1 {
            cx.stop_navigation();
            push_sound_signal(me.id(), "srp_core:adapted.v");
        }
        if self.counter == -40 {
            push_sound_signal(me.id(), "srp_core:adapted.v");
        }
        if self.counter == -60 {
            self.infest_ground(cx);
        }
        if self.counter == -100 {
            self.counter = 200;
        }
    }
}

// ---------------------------------------------------------------------------
// Parasite attack state (EntityParasiteBase SPECIAL / attackCooldownAni).
// ---------------------------------------------------------------------------

static PARASITE_STATUS: OnceLock<Mutex<HashMap<u32, u8>>> = OnceLock::new();
static ATTACK_COOLDOWN_ANI: OnceLock<Mutex<HashMap<u32, i32>>> = OnceLock::new();
static SKILL_EXCEPTIONS: OnceLock<Mutex<HashSet<(String, i32)>>> = OnceLock::new();

fn parasite_status_map() -> &'static Mutex<HashMap<u32, u8>> {
    PARASITE_STATUS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn attack_cooldown_map() -> &'static Mutex<HashMap<u32, i32>> {
    ATTACK_COOLDOWN_ANI.get_or_init(|| Mutex::new(HashMap::new()))
}

fn parasite_status(id: u32) -> u8 {
    parasite_status_map()
        .lock()
        .map(|m| m.get(&id).copied().unwrap_or(0))
        .unwrap_or(0)
}

fn set_parasite_status(id: u32, value: u8) {
    if let Ok(mut m) = parasite_status_map().lock() {
        if value == 0 {
            m.remove(&id);
        } else {
            m.insert(id, value);
        }
    }
}


fn set_attack_cooldown_ani(id: u32, value: i32) {
    if let Ok(mut m) = attack_cooldown_map().lock() {
        if value == 0 {
            m.remove(&id);
        } else {
            m.insert(id, value);
        }
    }
}

/// `EntityParasiteBase.handleParasiteStatus` decay half: one per tick while set.
fn decay_attack_cooldowns() {
    if let Ok(mut m) = attack_cooldown_map().lock() {
        for value in m.values_mut() {
            if *value != 0 {
                *value -= 1;
            }
        }
        m.retain(|_, value| *value != 0);
    }
}

/// `EntityAISkill.canUse`.
fn skill_can_use(
    status: u8,
    attacking: i32,
    gene_special: bool,
    attack_id: i32,
    ignore_status: bool,
) -> bool {
    if ignore_status {
        return true;
    }
    if attack_id == 13 || attack_id == 31 {
        return true;
    }
    ((status > 0 && status < 3) || attacking >= 1) && gene_special
}

/// `EntityAISkill`'s attack-timer step: one per tick in range with the target
/// visible, plus one for rage.
fn skill_timer_step(timer: i32, in_range: bool, visible: bool, rage: bool) -> i32 {
    let mut timer = timer;
    if in_range && visible {
        timer += 1;
    }
    if rage {
        timer += 1;
    }
    timer
}

struct SrpSkillGoal {
    cooldown: i32,
    min_sq: f64,
    max_sq: f64,
    need_visual: bool,
    attack_id: i32,
    ignore_status: bool,
    attack_timer: i32,
    attacking: i32,
    finished: bool,
}

impl SrpSkillGoal {
    /// EntityParasiteBase.skillLeap (EntityParasiteBase.java:2171-2221): a
    /// three-stage entity-level leap, launched on the ground and hitting on
    /// landing. Species leap values come from setskillLeapValues.
    fn skill_leap(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        let kind = kind_str(cx.host(), me);
        let key = kind.rsplit(':').next().unwrap_or(&kind).to_string();
        let Some((leap_y, jump_speed, jump_r)) = leap_values(&key) else {
            return;
        };
        if leap_y == 0.0 {
            return;
        }
        let on_ground = me.on_ground(cx.host()).unwrap_or(false);
        let slowed = cx.host().effect_key("minecraft:slowness").is_some_and(|k| {
            cx.host()
                .living(me)
                .is_some_and(|l| l.effect(cx.host(), k).is_some())
        });
        let status = parasite_status(id);
        let target_pos = cx
            .attack_target()
            .and_then(|t| t.entity().position(cx.host()));
        let mpos = me.position(cx.host());
        let vel = me.velocity(cx.host()).unwrap_or([0.0; 3]);
        let mut st = leap_get(id);
        // shouldWorkTask() is canWorkTask, true by default; the port has no
        // goal that clears it.
        let (launch, impact) = leap_step(&mut st, target_pos, slowed, status, on_ground);
        leap_set(id, st);
        if launch {
            set_parasite_status(id, 10);
            cx.stop_navigation();
            if let Some(mp) = mpos {
                let d0 = st.target_x - mp[0];
                let d1 = st.target_z - mp[2];
                let f = (d0 * d0 + d1 * d1).sqrt();
                if f > 0.0 {
                    push_velocity_vec_signal(id, [
                        d0 / f * jump_speed * 0.9 + vel[0] * 0.3,
                        leap_y as f64 - vel[1],
                        d1 / f * jump_speed * 0.9 + vel[2] * 0.3,
                    ]);
                }
            }
        }
        if impact {
            if jump_r != 0 {
                if let Some(mp) = mpos {
                    push_leap_impact_signal(id, [mp[0].floor() as i32, mp[1].floor() as i32, mp[2].floor() as i32], jump_r);
                }
            }
            set_parasite_status(id, 0);
            leap_forget(id);
            // HITGROUND at type >= 31 and height > 2: the numeric type field has
            // no recovered port counterpart.
            self.finished = true;
        }
    }

    /// Skill 1: the species' own special. Each override has its own finished
    /// flag; the shared skillEnraged field is the port's stand-in.
    fn species_special(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let kind = kind_str(cx.host(), me);
        let key = kind.rsplit(':').next().unwrap_or(&kind).to_string();
        match key.as_str() {
            "ada_bolster" | "marauder" => {
                if let Some(spec) = smash_spec(&key) {
                    self.smash(cx, spec);
                }
            }
            "heed" => self.throw_block(cx),
            "kirin" => self.kirin_summon(cx),
            "crux" => self.crux_throw(cx),
            "sim_dragone" => self.head_flame(cx),
            "airscrew" | "mar_bear" | "ada_arachnida" | "pri_arachnida" => {
                if let Some(spec) = pull_spec(&key) {
                    self.pull_skill(cx, spec);
                }
            }
            "sim_cow" | "warden" | "ada_reeker" | "pri_reeker" | "hi_golem" => {
                if let Some(spec) = charge_spec(&key) {
                    self.charge(cx, spec);
                }
            }
            "pri_summoner" | "ada_summoner" => {
                if let Some(spec) = canra_summon_spec(&key) {
                    self.canra_summon(cx, spec);
                }
            }
            "pri_longarms" | "ada_longarms" | "host" | "hostii" | "kyphosis" => {
                species_shockwave(cx)
            }
            other => {
                let log = SKILL_EXCEPTIONS.get_or_init(|| Mutex::new(HashSet::new()));
                if let Ok(mut seen) = log.lock() {
                    if seen.insert((kind, 1)) {
                        eprintln!("SRP SPECIAL UNSUPPORTED: {other}");
                    }
                }
            }
        }
        if special_get(me.id()).skill_enraged {
            // setFinished(1, false)
            special_update(me.id(), |s| s.skill_enraged = false);
            self.finished = true;
        }
    }

    /// EntityBanoAdapted.smash (:411-450): a 20-tick windup (status 25, self
    /// slowness, animation event) then a repeating 7-block swipe / 2-block
    /// knockback every tick until border 100.
    fn smash(&mut self, cx: &mut GoalContext<'_>, spec: SmashSpec) {
        let me = cx.mob().entity();
        let id = me.id();
        if !me.on_ground(cx.host()).unwrap_or(false) {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
            });
            set_parasite_status(id, 0);
            return;
        }
        let border = special_get(id).border;
        if border == 2 {
            let pitch = if spec.pitch_two_draws {
                (cx.random().next_float() - cx.random().next_float()) * spec.pitch_spread
                    + spec.pitch_base
            } else {
                cx.random().next_float() * spec.pitch_spread + spec.pitch_base
            };
            push_sound_signal_at(id, spec.sound, 4.0, pitch);
        }
        if border < 20 {
            // world event 100 (the smash animation) is client-side: exception.
            set_parasite_status(id, 25);
            cx.stop_navigation();
            push_self_effect_signal(id, "minecraft:slowness", 110, 100);
        }
        let (next, hit, done) = smash_border_next(border);
        special_update(id, |s| s.border = next);
        if hit {
            set_parasite_status(id, 3);
            if next % 7 == 0 {
                push_sound_signal_at(id, "srp_core:mob.swipe", 5.0, 1.0);
            }
            if let Some(pos) = me.position(cx.host()) {
                push_aoe_attack_signal(
                    id,
                    [
                        pos[0].floor() as i32,
                        pos[1].floor() as i32,
                        pos[2].floor() as i32,
                    ],
                    spec.range,
                    -3.0,
                    4.0,
                    -2.0,
                );
            }
        }
        if done {
            if spec.final_rage {
                if let Some(pos) = me.position(cx.host()) {
                    push_special_area_signal(
                        id,
                        [
                            pos[0].floor() as i32,
                            pos[1].floor() as i32,
                            pos[2].floor() as i32,
                        ],
                        "srp_core:rage",
                        1200,
                        1,
                        24.0,
                        5.0,
                    );
                }
            }
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
            });
            set_parasite_status(id, 0);
        }
    }

    /// EntityHeed.throwBlock (:203-214): rage to nearby parasites, then end.
    fn throw_block(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        if let Some(pos) = me.position(cx.host()) {
            push_special_area_signal(
                id,
                [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ],
                "srp_core:rage",
                1200,
                0,
                1.5,
                1.5,
            );
        }
        special_update(id, |s| {
            s.skill_enraged = true;
            s.border = 0;
        });
        set_parasite_status(id, 0);
    }

    /// EntityCanra.summon (EntityCanra.java:405-435) and
    /// EntityCanraAdapted.summon (:513-545): every 20 ticks vomit one biomass
    /// from the recovered config list while points and the per-use limit last.
    fn canra_summon(&mut self, cx: &mut GoalContext<'_>, spec: CanraSummonSpec) {
        let me = cx.mob().entity();
        let id = me.id();
        set_parasite_status(id, 10);
        cx.stop_navigation();
        // The reference gates on the entity age; the port counts the special's
        // own ticks, as in the shockwave special.
        let timer = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if timer % 20 != 0 {
            return;
        }
        special_update(id, |s| s.border += 1);
        if let Some(p) = me.position(cx.host()) {
            let block = [
                p[0].floor() as i32,
                p[1].floor() as i32,
                p[2].floor() as i32,
            ];
            let liquid = me
                .level(cx.host())
                .and_then(|level| level.block_state(cx.host(), block))
                .and_then(|state| cx.host().block_state_string(state))
                .is_some_and(|name| natural_liquid(&name));
            if liquid {
                special_update(id, |s| {
                    s.skill_enraged = true;
                    s.border = 0;
                    s.limit = 0;
                });
                set_parasite_status(id, 0);
                return;
            }
        }
        let actual = check_summon_children(cx.host(), id);
        let limit = special_get(id).limit;
        if actual < spec.total && limit < spec.limit {
            push_sound_signal_at(id, spec.sound, 3.0, 1.0);
            if self.spawn_biomass(cx, &spec, actual) {
                special_update(id, |s| {
                    s.limit += 1;
                    s.border -= 1;
                });
            }
        } else {
            special_update(id, |s| s.border += 1);
        }
        let state = special_get(id);
        if state.limit >= spec.limit || state.border > 4 {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
                s.limit = 0;
            });
            set_parasite_status(id, 0);
        }
    }

    /// ParasiteEventEntity.spawnBiomassFromVomit (:339-398). Returns whether
    /// the biomass was queued; the reference discards it when the block three
    /// ahead at eye height is not air.
    fn spawn_biomass(
        &mut self,
        cx: &mut GoalContext<'_>,
        spec: &CanraSummonSpec,
        actual: i32,
    ) -> bool {
        let me = cx.mob().entity();
        let id = me.id();
        let Some(p) = me.position(cx.host()) else {
            return false;
        };
        let mut index = cx.random().next_int_bound(spec.mobs.len() as i32).unwrap_or(0) as usize;
        let mut wraps = 0;
        loop {
            if index >= spec.mobs.len() {
                index = 0;
                wraps += 1;
            }
            if wraps == 2 {
                return false;
            }
            let mob = &spec.mobs[index];
            // The reference constructs a fresh java.util.Random here; the
            // port uses the goal's seeded source instead.
            if cx.random().next_double() <= mob.chance {
                if spec.total - actual < mob.points {
                    index += 1;
                    continue;
                }
                // The mod API exposes no entity yaw, so the vomit direction
                // is the facing implied by the attack target (documented
                // approximation; 0 degrees without one).
                let (ox, oz) = cx
                    .attack_target()
                    .and_then(|t| t.entity().position(cx.host()))
                    .map(|tp| {
                        let dx = tp[0] - p[0];
                        let dz = tp[2] - p[2];
                        let d = (dx * dx + dz * dz).sqrt();
                        if d > 0.0 {
                            (dx / d, dz / d)
                        } else {
                            (0.0, 1.0)
                        }
                    })
                    .unwrap_or((0.0, 1.0));
                let f16 = 0.17453292f64.cos();
                let at = [
                    p[0] + ox * 3.0 * f16,
                    p[1] + spec.eye,
                    p[2] + oz * 3.0 * f16,
                ];
                let block = [
                    at[0].floor() as i32,
                    at[1].floor() as i32,
                    at[2].floor() as i32,
                ];
                let air = me
                    .level(cx.host())
                    .and_then(|level| level.block_state(cx.host(), block))
                    .and_then(|state| cx.host().block_state_string(state))
                    .is_some_and(|name| name == "minecraft:air");
                if !air {
                    return false;
                }
                push_summon_biomass_signal(id, at, mob.id, mob.points);
                return true;
            }
            index += 1;
        }
    }

    /// The shared charge machine (EntityInfCow.charge :279-329 and the
    /// Nogla/Ganro variants): wind up toward the target, then dash and hit
    /// every tick with the EntityDamage volume.
    fn charge(&mut self, cx: &mut GoalContext<'_>, spec: ChargeSpec) {
        let me = cx.mob().entity();
        let id = me.id();
        let attacking = special_update(id, |s| {
            s.attacking += 1;
            s.attacking
        });
        let pos = me.position(cx.host());
        let on_ground = me.on_ground(cx.host()).unwrap_or(false);
        if attacking < spec.windup {
            // world event 100 (the charge animation) is client-side: exception.
            if attacking == 2 && !spec.sound.is_empty() {
                let pitch = if spec.pitch_two_draws {
                    (cx.random().next_float() - cx.random().next_float()) * spec.pitch_spread
                        + spec.pitch_base
                } else {
                    cx.random().next_float() * spec.pitch_spread + spec.pitch_base
                };
                push_sound_signal_at(id, spec.sound, 4.0, pitch);
            }
            let mut abort = !on_ground;
            let in_water = pos
                .and_then(|p| {
                    me.level(cx.host())
                        .and_then(|level| {
                            level.block_state(
                                cx.host(),
                                [
                                    p[0].floor() as i32,
                                    p[1].floor() as i32,
                                    p[2].floor() as i32,
                                ],
                            )
                        })
                        .and_then(|state| cx.host().block_state_string(state))
                })
                .is_some_and(|name| name.contains("water"));
            abort |= in_water;
            let mut target_pos = None;
            match cx.attack_target() {
                None => abort = true,
                Some(t) => {
                    target_pos = t.entity().position(cx.host());
                    // The SDK exposes no liveness read for a target; the
                    // target goal already drops dead entities (exception).
                    if let Some(tp) = target_pos {
                        let mp = pos.unwrap_or([0.0; 3]);
                        let dy = tp[1] - mp[1];
                        if spec.abort_needs_ground {
                            abort |= dy > spec.abort_height
                                && t.entity().on_ground(cx.host()).unwrap_or(false);
                        } else {
                            abort |= dy > spec.abort_height;
                        }
                    } else {
                        abort = true;
                    }
                }
            }
            if abort {
                special_update(id, |s| {
                    s.skill_enraged = true;
                    s.attacking = 0;
                    s.border = 0;
                });
                set_parasite_status(id, 0);
                return;
            }
            set_parasite_status(id, 3);
            cx.stop_navigation();
            if !spec.destination {
                if let (Some(mp), Some(tp)) = (pos, target_pos) {
                    let dis = ((tp[0] - mp[0]).powi(2)
                        + (tp[1] - mp[1]).powi(2)
                        + (tp[2] - mp[2]).powi(2))
                    .sqrt();
                    if dis > 0.0 {
                        special_update(id, |s| {
                            s.target_x = mp[0] + 15.0 * (tp[0] - mp[0]) / dis;
                            s.target_y = mp[1] + 15.0 * (tp[1] - mp[1]) / dis;
                            s.target_z = mp[2] + 15.0 * (tp[2] - mp[2]) / dis;
                        });
                    }
                }
            }
            return;
        }
        if spec.destination {
            if attacking == spec.windup {
                // EntityHiGolem.java:344-346: positi = getChargeDestination(...).
                let dest = cx
                    .attack_target()
                    .and_then(|t| hi_golem_destination(cx, t, 0.5));
                special_update(id, |s| {
                    s.has_dest = dest.is_some();
                    s.dest_cool = 0;
                    if let Some(d) = dest {
                        s.target_x = d[0];
                        s.target_y = d[1];
                        s.target_z = d[2];
                    }
                });
            }
            if attacking > spec.windup && special_get(id).has_dest {
                self.hi_golem_move(cx);
            }
        }
        if attacking == spec.windup && !spec.destination {
            let st = special_get(id);
            let _ = cx.move_to([st.target_x, st.target_y, st.target_z], spec.speed);
        }
        // attacking >= windup: EntityDamage hits every tick.
        if let Some(mp) = pos {
            let height = me
                .bounding_box(cx.host())
                .map(|b| b[1][1] - b[0][1])
                .unwrap_or(1.8);
            push_aoe_attack_signal(
                id,
                [
                    mp[0].floor() as i32,
                    mp[1].floor() as i32,
                    mp[2].floor() as i32,
                ],
                spec.reach,
                0.0,
                height,
                0.5,
            );
        }
        // skillBreakBlocks is a no-op: no charge entity sets break values.
        if !on_ground {
            if let Some(v) = me.velocity(cx.host()) {
                push_velocity_vec_signal(id, [v[0] * 0.7 - v[0], 0.0, v[2] * 0.7 - v[2]]);
            }
        }
        if attacking >= spec.end_tick && (!spec.destination || !special_get(id).has_dest) {
            if let Some(c) = pos {
                let st = special_get(id);
                if c[0] == st.prev_x && c[2] == st.prev_z {
                    special_update(id, |s| {
                        s.skill_enraged = true;
                        s.attacking = 0;
                        s.border = 0;
                    });
                    set_parasite_status(id, spec.end_status);
                }
            }
        }
        if let Some(c) = pos {
            special_update(id, |s| {
                s.prev_x = c[0];
                s.prev_z = c[2];
            });
        }
    }

    /// EntityKirin.summonJudgementCutsOnly (:325-350): status 30, queue the
    /// 42 pending slashes once, then finish after 80 ticks.
    fn kirin_cuts(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        set_parasite_status(id, 30);
        cx.stop_navigation();
        // :326-327: motionY = 0 and Y pinned to the previous tick's.
        if let Some(v) = me.velocity(cx.host()) {
            push_velocity_vec_signal(id, [0.0, -v[1], 0.0]);
        }
        let queued = special_get(id).queued;
        match cx.attack_target() {
            None => {
                special_update(id, |s| {
                    s.skill_enraged = true;
                    s.queued = false;
                });
                set_parasite_status(id, 0);
            }
            Some(t) => {
                if !queued {
                    queue_judgement_cuts(cx, t);
                    special_update(id, |s| s.queued = true);
                }
                let ticks = special_update(id, |s| {
                    s.border += 1;
                    s.border
                });
                if ticks > 80 {
                    special_update(id, |s| {
                        s.skill_enraged = true;
                        s.border = 0;
                        s.queued = false;
                    });
                    set_parasite_status(id, 0);
                }
            }
        }
    }

    /// EntityKirin.summon (:445-474): status 30, an OrbVoid 10 above at the
    /// third 20-tick step plus a judgement-cut volley, ends after border 12.
    fn kirin_summon(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        set_parasite_status(id, 30);
        cx.stop_navigation();
        if let Some(v) = me.velocity(cx.host()) {
            push_velocity_vec_signal(id, [0.0, -v[1], 0.0]);
        }
        // The reference gates on the entity age; the port counts the
        // special's own ticks, as in the other species specials.
        let timer = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if timer % 20 != 0 {
            return;
        }
        // world event 100 (the summon animation) is client-side: exception.
        let border = special_update(id, |s| {
            s.border += 1;
            s.border
        });
        let target = cx.attack_target();
        if target.is_none() {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
            });
            set_parasite_status(id, 0);
            return;
        }
        if border == 3 {
            if let Some(t) = target {
                if let Some(pos) = me.position(cx.host()) {
                    let height = me
                        .bounding_box(cx.host())
                        .map(|b| b[1][1] - b[0][1])
                        .unwrap_or(1.8);
                    push_spawn_wave_signal(
                        id,
                        [pos[0], pos[1] + height + 10.0, pos[2]],
                        "orbvoid",
                        0,
                    );
                }
                let pitch =
                    (cx.random().next_float() - cx.random().next_float()) * 0.2 + 1.0;
                push_sound_signal_at(id, "srp_core:kirin.shoot", 2.0, pitch);
                queue_judgement_cuts(cx, t);
            }
        }
        if border > 12 {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
            });
            set_parasite_status(id, 0);
        }
    }

    /// EntityHiGolem.chargeMoving (:384-408): accelerate toward the stored
    /// destination, grab a close target, retarget at cool 2, drop after
    /// timeGrab + 50.
    fn hi_golem_move(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        set_parasite_status(id, 3);
        let cool = special_update(id, |s| {
            s.dest_cool += 1;
            s.dest_cool
        });
        let st = special_get(id);
        let dest = [st.target_x, st.target_y, st.target_z];
        if let Some(mp) = me.position(cx.host()) {
            let delta = [dest[0] - mp[0], dest[1] - mp[1], dest[2] - mp[2]];
            let distance =
                (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
            if distance > 0.0 {
                push_velocity_vec_signal(
                    id,
                    [
                        delta[0] / distance * 0.35,
                        delta[1] / distance * 0.35,
                        delta[2] / distance * 0.35,
                    ],
                );
            }
            cx.look_at(dest);
            if cool == 2 {
                // :402-403: positi = getChargeDestination(this, 1000.0); the
                // self look vector is approximated by the current heading.
                let len = distance.max(1.0e-4);
                let look = [delta[0] / len, delta[1] / len, delta[2] / len];
                let eye = me
                    .bounding_box(cx.host())
                    .map_or(1.5, |b| (b[1][1] - b[0][1]) * 0.85);
                special_update(id, |s| {
                    s.target_x = (mp[0] + look[0] * 1000.0).floor();
                    s.target_y = (mp[1] + eye + look[1] * 1000.0).floor();
                    s.target_z = (mp[2] + look[2] * 1000.0).floor();
                });
            }
            // :388-399: within 3 blocks the golem forces the target to ride
            // it. The SDK exposes no riding write (entity_start_riding is not
            // in the Host surface), so the grab is a recorded exception.
        }
        if cool > special_get(id).time_grab + 50 {
            special_update(id, |s| {
                s.has_dest = false;
                s.dest_cool = 0;
            });
        }
    }

    /// The shared pulling special (EntityLeer.java:447-493,
    /// EntitySpeBear.java:447-495).
    fn pull_skill(&mut self, cx: &mut GoalContext<'_>, spec: PullSpec) {
        let me = cx.mob().entity();
        let id = me.id();
        let finish = |status: Option<u8>| {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
            });
            if let Some(status) = status {
                set_parasite_status(id, status);
            }
        };
        if spec.ground_abort
            && (!me.on_ground(cx.host()).unwrap_or(false)
                || (spec.can_pull_gate && !pull_state_can_pull(id)))
        {
            finish(Some(0));
            return;
        }
        if pull_state_target(id) != 0 {
            finish(None);
            return;
        }
        set_parasite_status(id, 11);
        cx.stop_navigation();
        // EntityRanracAdapted.java:479-483: at border 2 the attack sound
        // plays and the border advances early.
        if !spec.border_sound.is_empty() && special_get(id).border == 2 {
            let pitch = cx.random().next_float() * 0.4 + 1.0;
            push_sound_signal_at(id, spec.border_sound, 4.0, pitch);
            special_update(id, |s| s.border += 1);
            return;
        }
        let timer = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if timer % 20 != 0 {
            return;
        }
        let border = special_update(id, |s| {
            s.border += 1;
            s.border
        });
        let Some(t) = cx.attack_target() else {
            finish(Some(0));
            return;
        };
        let Some(tp) = t.entity().position(cx.host()) else {
            finish(Some(0));
            return;
        };
        let los = cx
            .host()
            .living(t.entity())
            .and_then(|l| l.has_line_of_sight(cx.host(), me))
            .unwrap_or(false);
        if !los {
            finish(Some(0));
            return;
        }
        if spec.look {
            cx.look_at(tp);
        }
        push_pullball_signal(
            id,
            t.entity().id(),
            spec.nausea_amp,
            spec.nausea_duration,
            spec.factor,
        );
        if spec.extra_shots > 0 {
            if let Some(level) = me.level(cx.host()) {
                let bx = tp[0].floor() as i32 - 2;
                let by = tp[1].floor() as i32 - 2;
                let bz = tp[2].floor() as i32 - 2;
                let nearby = level
                    .entities_in(
                        cx.host(),
                        [bx as f64 - 18.0, by as f64 - 8.0, bz as f64 - 18.0],
                        [bx as f64 + 19.0, by as f64 + 9.0, bz as f64 + 19.0],
                    )
                    .unwrap_or_default();
                let mut count = spec.extra_shots;
                for mob in nearby {
                    if count < 0 {
                        break;
                    }
                    if mob.id() == id
                        || cx.host().living(mob).is_none()
                        || kind_str(cx.host(), mob).starts_with("srp_core:")
                    {
                        continue;
                    }
                    push_pullball_signal(
                        id,
                        mob.id(),
                        spec.nausea_amp,
                        spec.nausea_duration,
                        spec.factor,
                    );
                    count -= 1;
                }
            }
        }
        if border > spec.max_border {
            finish(Some(0));
        }
    }

    /// EntityPCosmical.cosmicOrb (EntityPCosmical.java:511-550): status 19,
    /// stops, and every other 20-tick border places an OrbScary at the target;
    /// border > 10 ends it. Orb version cooldowns and clone state are not
    /// ported, and a missing/dead target is covered by the skill's own reset.
    fn cosmic_orb(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        let finish = |s: &mut SpecialState| {
            s.skill_enraged = true;
            s.border = 0;
            s.limit = 0;
        };
        let Some(t) = cx.attack_target() else {
            special_update(id, finish);
            set_parasite_status(id, 0);
            return;
        };
        set_parasite_status(id, 19);
        cx.stop_navigation();
        // field_70173_aa % 20 (entity age) is approximated with the skill timer.
        let phase = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if phase % 20 != 0 {
            return;
        }
        let border = special_update(id, |s| {
            s.border += 1;
            s.border
        });
        if border < 6 {
            if border % 2 == 0 {
                return;
            }
            push_orb_scary_signal(id, t.entity().id(), "target");
            push_sound_signal_at(id, "srp_core:orb.s", 1.0, 1.0);
            return;
        }
        if border > 10 {
            special_update(id, finish);
            set_parasite_status(id, 0);
        }
    }

    /// EntityPCosmical.cosmicHacking (EntityPCosmical.java:552-597) runs only
    /// in shadow mode, a command-set data flag with its shadow/target systems;
    /// the port has none of them, so the reference's own first branch (reset
    /// and finish) is the reachable behavior.
    fn cosmic_hacking(&mut self, cx: &mut GoalContext<'_>) {
        let id = cx.mob().entity().id();
        special_update(id, |s| {
            s.skill_enraged = true;
            s.border = 0;
        });
        set_parasite_status(id, 0);
    }

    /// EntityPMalleable.scaryOrb (EntityPMalleable.java:667-714): status 9,
    /// stops, and every 20 ticks spawns one OrbScary at itself; the third
    /// border ends it. orbVersionCooldown is version state the port lacks.
    fn scary_orb(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        let Some(level) = me.level(cx.host()) else {
            return;
        };
        if !generation_gene(level.dimension_id(), 9) {
            special_update(id, |s| s.skill_enraged = true);
            return;
        }
        set_parasite_status(id, 9);
        cx.stop_navigation();
        // field_70173_aa % 20 (entity age) is approximated with the skill timer.
        let phase = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if phase % 20 != 0 {
            return;
        }
        let border = special_update(id, |s| {
            s.border += 1;
            s.border
        });
        if border == 1 {
            push_orb_scary_signal(id, id, "self");
            push_sound_signal_at(id, "srp_core:orb.s", 1.0, 1.0);
        }
        if border > 3 {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.border = 0;
            });
        }
    }

    /// EntityCruxA.throwBlock (EntityCruxA.java:398-467): every 20 ticks grabs
    /// the floor block under a random +-2 offset and throws it; border > 8 or
    /// limit >= 5 ends the skill.
    fn crux_throw(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        let finish = |s: &mut SpecialState| {
            s.skill_enraged = true;
            s.border = 0;
            s.limit = 0;
        };
        let Some(t) = cx.attack_target() else {
            special_update(id, finish);
            set_parasite_status(id, 0);
            return;
        };
        let (Some(mpos), Some(tpos)) = (
            me.position(cx.host()),
            t.entity().position(cx.host()),
        ) else {
            special_update(id, finish);
            set_parasite_status(id, 0);
            return;
        };
        let dx = tpos[0] - mpos[0];
        let dy = tpos[1] - mpos[1];
        let dz = tpos[2] - mpos[2];
        let distance2 = dx * dx + dy * dy + dz * dz;
        special_update(id, |s| {
            s.target_x = tpos[0];
            s.target_z = tpos[2];
            s.mott_y = distance2;
        });
        if distance2 < 144.0 || tpos[1] < mpos[1] || tpos[1] > mpos[1] + 3.0 {
            special_update(id, finish);
            set_parasite_status(id, 0);
            return;
        }
        // field_70173_aa % 20 (entity age) is approximated with the skill timer.
        let phase = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if phase % 20 != 0 {
            return;
        }
        special_update(id, |s| s.border += 1);
        let mut new_x = cx.random().next_int_bound(2).unwrap_or(0) + 1;
        let mut new_z = cx.random().next_int_bound(2).unwrap_or(0) + 1;
        if cx.random().next_boolean() {
            new_x = -new_x;
        }
        if cx.random().next_boolean() {
            new_z = -new_z;
        }
        let Some(level) = me.level(cx.host()) else {
            return;
        };
        let start = [
            mpos[0].floor() as i32 + new_x,
            mpos[1].floor() as i32,
            mpos[2].floor() as i32 + new_z,
        ];
        let Some(mut pos) = floor_pos(cx.host(), level, start, 4) else {
            return;
        };
        pos[1] -= 1;
        let Some(state) = level.block_state(cx.host(), pos) else {
            return;
        };
        let Some(name) = cx.host().block_state_string(state) else {
            return;
        };
        let hardness = cx.host().block_state_destroy_speed(state).unwrap_or(0.0);
        let skipped = is_air_name(&name)
            || name.contains("water")
            || name.contains("lava")
            || !block_is_full_cube(cx.host(), level, pos)
            || hardness <= 0.0
            || infest_name_skipped(&name);
        if skipped {
            let limit = special_update(id, |s| {
                s.limit += 1;
                s.limit
            });
            if limit >= 5 {
                special_update(id, finish);
                set_parasite_status(id, 0);
            }
            return;
        }
        push_block_signal(GoalSignalKind::DestroyBlock, me.id(), pos, 0);
        set_parasite_status(id, 10);
        let _ = cx.move_to([tpos[0], tpos[1], tpos[2]], 0.0);
        push_thrown_block_signal(me.id(), t.entity().id(), pos, 10.0 + hardness);
        let st = special_get(id);
        if st.limit >= 5 || st.border > 8 {
            special_update(id, finish);
            set_parasite_status(id, 0);
        }
    }

    /// EntityInfDragonE.flame (EntityInfDragonE.java:542-591): status 10,
    /// walks to the stored target position and lobs a DragonE fireball every
    /// 10 ticks, at most 60. EntityHeblu.flame (:682-722) is the same code but
    /// has no EntityAISkill row with id 1, so it is reference-dead.
    fn head_flame(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        let id = me.id();
        // getFlyingState / headlHealth are body-part state the port does not
        // model; the ground flame is assumed (recorded exception).
        if special_get(id).limit == 0 {
            let Some(t) = cx.attack_target() else {
                special_update(id, |s| {
                    s.skill_enraged = true;
                    s.limit = 0;
                });
                return;
            };
            let (Some(tp), Some(tbox)) = (
                t.entity().position(cx.host()),
                t.entity().bounding_box(cx.host()),
            ) else {
                special_update(id, |s| {
                    s.skill_enraged = true;
                    s.limit = 0;
                });
                return;
            };
            special_update(id, |s| {
                s.target_x = tp[0];
                s.target_y = tp[1];
                s.target_z = tp[2];
                s.aim_min_y = tbox[0][1];
                s.aim_height = tbox[1][1] - tbox[0][1];
            });
        }
        let limit = special_update(id, |s| {
            s.limit += 1;
            s.limit
        });
        set_parasite_status(id, 10);
        let st = special_get(id);
        let _ = cx.move_to([st.target_x, st.target_y, st.target_z], 0.0);
        let timer = special_update(id, |s| {
            s.timer += 1;
            s.timer
        });
        if timer % 10 == 0 {
            if let Some(t) = cx.attack_target() {
                push_fireball_signal(id, t.entity().id(), "dragon");
            }
        }
        if limit >= 60 {
            special_update(id, |s| {
                s.skill_enraged = true;
                s.limit = 0;
            });
            set_parasite_status(id, 0);
        }
    }

    fn special_skill(&mut self, cx: &mut GoalContext<'_>) {
        match self.attack_id {
            1 => self.species_special(cx),
            2 => self.kirin_cuts(cx),
            // EntityParasiteBase.skillBreakBlocks returns at once while
            // getBlockH() == 0, so it never sets SkillBGflag either; no port
            // goal sets the break values.
            13 => {}
            14 => self.skill_leap(cx),
            21 => self.scary_orb(cx),
            32 => self.cosmic_orb(cx),
            33 => self.cosmic_hacking(cx),
            other => {
                let key = kind_str(cx.host(), cx.mob().entity());
                let log = SKILL_EXCEPTIONS.get_or_init(|| Mutex::new(HashSet::new()));
                if let Ok(mut seen) = log.lock() {
                    if seen.insert((key, other)) {
                        eprintln!("SRP SKILL UNSUPPORTED: attack {other}");
                    }
                }
            }
        }
    }
}

impl Goal for SrpSkillGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpSkill"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        let me = cx.mob().entity();
        let gene_special = me
            .level(cx.host())
            .map(|level| generation_gene(level.dimension_id(), 5))
            .unwrap_or(false);
        skill_can_use(
            parasite_status(me.id()),
            self.attacking,
            gene_special,
            self.attack_id,
            self.ignore_status,
        )
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if self.attacking >= 1 {
            self.attacking += 1;
            self.special_skill(cx);
            if self.finished {
                self.attacking = 0;
                self.attack_timer = 0;
                self.finished = false;
            }
            return;
        }
        let Some(target) = cx.attack_target() else {
            return;
        };
        let me = cx.mob().entity();
        let (Some(mpos), Some(tpos)) =
            (me.position(cx.host()), target.entity().position(cx.host()))
        else {
            return;
        };
        let dx = tpos[0] - mpos[0];
        let dy = tpos[1] - mpos[1];
        let dz = tpos[2] - mpos[2];
        let dis = dx * dx + dy * dy + dz * dz;
        let in_range = dis < self.min_sq && dis >= self.max_sq;
        let visible = !self.need_visual
            || cx
                .host()
                .living(me)
                .and_then(|living| living.has_line_of_sight(cx.host(), target.entity()))
                .unwrap_or(false);
        let rage = cx.host().effect_key("srp_core:rage").is_some_and(|key| {
            cx.host()
                .living(me)
                .is_some_and(|living| living.effect(cx.host(), key).is_some())
        });
        self.attack_timer = skill_timer_step(self.attack_timer, in_range, visible, rage);
        if self.attack_timer >= self.cooldown {
            self.attacking += 1;
        }
    }
}

/// EntityAIBlockInfest constructor stages: Venkrol SI/SII/SIII.
static SRP_BLOCK_INFEST_GOALS: &[(&str, i32)] = &[
    ("beckon_si", 1),
    ("beckon_sii", 2),
    ("beckon_siii", 3),
];

/// EntityAIBlockInfest: every 200 ticks (`ticks > 200`) it runs the beckon
/// infestation at its position with its stage.
struct SrpBlockInfestGoal {
    stage: i32,
    ticks: i32,
}

impl Goal for SrpBlockInfestGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpBlockInfest"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        true
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        self.ticks += 1;
        if self.ticks > 200 {
            self.ticks = 0;
            let me = cx.mob().entity();
            if let Some(pos) = me.position(cx.host()) {
                push_block_signal(
                    GoalSignalKind::BlockInfest,
                    me.id(),
                    [
                        pos[0].floor() as i32,
                        pos[1].floor() as i32,
                        pos[2].floor() as i32,
                    ],
                    self.stage,
                );
            }
        }
    }
}

/// EntityAINexusGrow.java:109-131,313-454: each Nexus stage counts ticks
/// toward a threshold, then upgrades into the next stage entity.
#[derive(Default)]
struct SrpNexusGrowGoal;

impl Goal for SrpNexusGrowGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpNexusGrow"
    }
    fn can_use(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        true
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let entity = cx.mob().entity();
        let entity_id = entity.id();
        // SIV-summoned Beckons are growth-disabled (ParasiteSummon.java:255-262).
        if summon_life_active(entity_id) {
            return;
        }
        let kind = kind_str(cx.host(), entity);
        let Some(stage) = nexus_stage(&kind) else {
            return;
        };
        if stage >= 4 {
            return;
        }
        let phase = phase_for_world(cx.host());
        if phase <= 0 {
            return;
        }
        let actual = {
            let mut map = nexus_grow_map().lock().unwrap_or_else(|e| e.into_inner());
            let a = map.entry(entity_id).or_insert(0);
            *a = a.saturating_add(1);
            *a
        };
        // checkPhase runs every 20 ticks and rolls the phase penalty once.
        if actual % 20 != 0 {
            return;
        }
        let penalty = nexus_grow_penalty(phase);
        let roll = stable_pct(&kind, [entity_id as u64, actual as u64, 23]) as f64;
        if roll < penalty * 100.0 {
            return;
        }
        if actual <= nexus_needed_ticks(entity_id, stage) {
            return;
        }
        if stage >= 3 {
            // EntityAINexusGrow.java:342-349: SIII->SIV is blocked while a
            // heart already covers the position.
            let dim = entity.level(cx.host()).map(|level| level.dimension_id().to_string()).unwrap_or_default();
            if let Some(pos) = entity.position(cx.host()) {
                let p = [pos[0] as i32, pos[1] as i32, pos[2] as i32];
                let covered = node_positions()
                    .lock()
                    .map(|nodes| nearest_node_index(&nodes, &dim, p, false).is_some())
                    .unwrap_or(false);
                if covered {
                    return;
                }
            }
        }
        if let Some(next) = nexus_next_id(&kind) {
            push_upgrade_signal(entity_id, next);
            if let Ok(mut map) = nexus_grow_map().lock() {
                map.remove(&entity_id);
            }
        }
    }
}

// ---- Nexus stage behaviors ------------------------------------------------
// Beckon: EntityAIVenkrolSummon.java + EntityVenkrolSIV.java
// Dispatcher: EntityPDispatcher.java + EntityAIDodAttack.java + EntityDodT.java

/// `SRPConfig` follow ranges by stage: 16/32/48/128 (SRPConfig.java:949-953,964).
fn nexus_follow(stage: u8) -> f64 {
    match stage {
        1 => 16.0,
        2 => 32.0,
        3 => 48.0,
        _ => 128.0,
    }
}

fn nexus_kind_for_stage(stage: u8) -> &'static str {
    match stage {
        1 => "srp_core:beckon_si",
        2 => "srp_core:beckon_sii",
        3 => "srp_core:beckon_siii",
        _ => "srp_core:beckon_siv",
    }
}

/// Nearest player within `max_sq` of a world position, for the per-tick Nexus
/// behaviors (the goal-target helper needs a GoalContext).
fn nearest_player_at(
    host: &mut dyn ServerHost,
    at: [f64; 3],
    max_sq: f64,
) -> Option<(u32, [f64; 3])> {
    let mut best: Option<(u32, [f64; 3], f64)> = None;
    for p in host.players().server_players() {
        let id = p.entity().id();
        let Some(pos) = host.entity(id).and_then(|e| e.position(host as &dyn Host)) else {
            continue;
        };
        let dx = pos[0] - at[0];
        let dy = pos[1] - at[1];
        let dz = pos[2] - at[2];
        let sq = dx * dx + dy * dy + dz * dz;
        if sq > max_sq {
            continue;
        }
        if best.map_or(true, |(_, _, b)| sq < b) {
            best = Some((id, pos, sq));
        }
    }
    best.map(|(id, pos, _)| (id, pos))
}

/// `SRPConfigMobs` per-stage Beckon summon config. Fields:
/// limit, cooldown ticks, total active points, CA minimum, CA extra.
/// limit/total/CA come from SRPConfigMobs.java:982-983,986-987 (SI),
/// :994-995,998-999 (SII), :1006-1007,1010-1011 (SIII), :1017-1018,1021-1022
/// (SIV); the cooldown is seconds * 20 at the AI constructor
/// (EntityVenkrol.java:45, EntityVenkrolSII.java:40, EntityVenkrolSIII.java:40,
/// EntityVenkrolSIV.java:67).
#[derive(Clone, Copy, Debug)]
struct BeckonStageConfig {
    limit: i32,
    cooldown: i64,
    total: i32,
    ca_min: i32,
    ca_extra: f64,
}

fn beckon_stage_config(stage: u8) -> BeckonStageConfig {
    match stage {
        1 => BeckonStageConfig {
            limit: 4,
            cooldown: 200,
            total: 4,
            ca_min: 4,
            ca_extra: 0.5,
        },
        2 => BeckonStageConfig {
            limit: 3,
            cooldown: 240,
            total: 9,
            ca_min: 4,
            ca_extra: 0.5,
        },
        3 => BeckonStageConfig {
            limit: 2,
            cooldown: 280,
            total: 12,
            ca_min: 4,
            ca_extra: 0.35,
        },
        _ => BeckonStageConfig {
            limit: 4,
            cooldown: 160,
            total: 12,
            ca_min: 4,
            ca_extra: 0.35,
        },
    }
}

/// The per-beckon summon AI state that EntityAIVenkrolSummon keeps in fields
/// (EntityAIVenkrolSummon.java:31-56).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct BeckonCa {
    attack_timer: i64,
    limit: i32,
    locked: bool,
    counted: bool,
    flag: bool,
    extra_m: f64,
    extra_v: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct BeckonCaAction {
    summon_main: bool,
    summon_extra: bool,
    lock_nearby: bool,
    unlock_nearby: bool,
    reset_points: bool,
}

/// One tick of the Beckon collective-attack handshake
/// (EntityAIVenkrolSummon.java:72-181): the timer, the CA flag/extra budget
/// computed every 20 ticks, the per-stage limit, and the drain-then-cooldown
/// reset that unlocks nearby same-stage beckons.
fn beckon_ca_tick(
    st: &mut BeckonCa,
    cfg: BeckonStageConfig,
    nearby: i32,
    has_target: bool,
    dt: i64,
) -> BeckonCaAction {
    let mut act = BeckonCaAction::default();
    if st.locked {
        // EntityAIVenkrolSummon.java:73-78
        st.attack_timer -= dt;
        if st.attack_timer <= -200 {
            st.locked = false;
            st.attack_timer = -cfg.cooldown;
        }
        return act;
    }
    if !has_target {
        // EntityAIVenkrolSummon.java:79-86; func_75251_c (:67-70) clears the
        // per-cycle limit when the goal stops.
        st.limit = 0;
        if st.attack_timer > 0 {
            st.attack_timer = (st.attack_timer - dt).max(0);
        }
        return act;
    }
    st.attack_timer += dt;
    if st.attack_timer <= 0 || st.attack_timer % 20 != 0 {
        return act;
    }
    if st.attack_timer == 20 {
        // EntityAIVenkrolSummon.java:96-103
        st.extra_v = nearby;
        st.extra_m = (nearby as f64 * cfg.ca_extra).floor();
        st.flag = nearby >= cfg.ca_min;
    }
    if st.limit < cfg.limit {
        // EntityAIVenkrolSummon.java:104-136
        st.limit += 1;
        act.summon_main = true;
        if st.flag {
            act.lock_nearby = true;
        }
    }
    if st.limit >= cfg.limit {
        // EntityAIVenkrolSummon.java:138-175
        if st.flag {
            if st.extra_m > 0.0 && st.attack_timer > cfg.limit as i64 * 20 {
                st.extra_m -= 1.0;
                act.summon_extra = true;
            } else if st.extra_m <= 0.0 {
                st.extra_m = 0.0;
                st.flag = false;
                st.attack_timer = -cfg.cooldown;
                st.limit = 0;
                act.unlock_nearby = true;
                act.reset_points = true;
            }
        } else {
            st.attack_timer = -cfg.cooldown;
            st.limit = 0;
            act.unlock_nearby = true;
            act.reset_points = true;
        }
    }
    act
}

/// A failed spawn must not consume a limit slot (EntityAIVenkrolSummon.java:106
/// increments only when the summon returns true).
fn beckon_ca_commit(st: &mut BeckonCa, success: bool) {
    if !success && st.limit > 0 {
        st.limit -= 1;
    }
}

/// Same-stage count within follow range + 5, including self
/// (EntityAIVenkrolSummon.countNeraby, :271-306). The reference walks the
/// chain recursively, marking each Beckon `counted`; this is a flat count with
/// line of sight against the source entity, which can differ when same-stage
/// Beckons are chained but not all visible to the source.
fn nexus_nearby_same_stage(
    host: &mut dyn ServerHost,
    self_id: u32,
    at: [f64; 3],
    stage: u8,
) -> i32 {
    let self_entity = host.entity(self_id);
    let level = match self_entity.and_then(|e| e.level(host as &dyn Host)) {
        Some(level) => Some(level),
        None => host.level("minecraft:overworld"),
    };
    let Some(level) = level else {
        return 1;
    };
    // EntityAIVenkrolSummon.countNeraby (:271-306) only has cases for stages
    // 1-3; a stage-4 Beckon counts itself alone.
    if stage >= 4 {
        return 1;
    }
    let wanted = nexus_kind_for_stage(stage);
    let radius = nexus_follow(stage) + 5.0;
    let mut count = 1;
    for other in entities_near(host, level, at, radius) {
        if other.id() == self_id {
            continue;
        }
        if kind_str(host as &dyn Host, other) != wanted {
            continue;
        }
        if host.living(other).is_none() {
            continue;
        }
        if let Some(parent) = self_entity {
            let visible = host
                .living(other)
                .and_then(|l| l.has_line_of_sight(host as &dyn Host, parent))
                .unwrap_or(false);
            if !visible {
                continue;
            }
        }
        count += 1;
    }
    count
}

static BECKON_CA: OnceLock<Mutex<HashMap<u32, BeckonCa>>> = OnceLock::new();

fn beckon_ca_map() -> &'static Mutex<HashMap<u32, BeckonCa>> {
    BECKON_CA.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Beckons summoned by a SIV live 300 ticks and cannot grow
/// (EntityPBeckon.java:21,31-36; ParasiteSummon.java:255-262).
static SUMMON_LIFE: OnceLock<Mutex<HashMap<u32, u64>>> = OnceLock::new();

fn summon_life_map() -> &'static Mutex<HashMap<u32, u64>> {
    SUMMON_LIFE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mark_summon_life(entity_id: u32, until: u64) {
    if let Ok(mut map) = summon_life_map().lock() {
        map.insert(entity_id, until);
    }
}

fn summon_life_active(entity_id: u32) -> bool {
    let now = TICK.load(Ordering::Relaxed);
    let map = summon_life_map().lock().unwrap_or_else(|e| e.into_inner());
    map.get(&entity_id).is_some_and(|until| now < *until)
}

fn summon_life_expired(entity_id: u32) -> bool {
    let now = TICK.load(Ordering::Relaxed);
    let mut map = summon_life_map().lock().unwrap_or_else(|e| e.into_inner());
    match map.get(&entity_id) {
        Some(until) if now >= *until => {
            map.remove(&entity_id);
            true
        }
        _ => false,
    }
}

fn beckon_points_reset(entity_id: u32) {
    if let Ok(mut map) = beckon_points().lock() {
        map.remove(&entity_id);
    }
}

/// Lock or unlock every nearby same-stage Beckon, recursively
/// (EntityAIVenkrolSummon.setNerabyLocked/setNearbyFree, :183-254).
fn beckon_set_nearby_locked(
    host: &mut dyn ServerHost,
    entity_id: u32,
    stage: u8,
    locked: bool,
    cooldown: i64,
) {
    // setNerabyLocked/setNearbyFree have no stage-4 case (:183-254).
    if stage >= 4 {
        return;
    }
    let mut visited = HashSet::new();
    beckon_lock_walk(host, entity_id, stage, locked, cooldown, &mut visited, 0);
}

fn beckon_lock_walk(
    host: &mut dyn ServerHost,
    entity_id: u32,
    stage: u8,
    locked: bool,
    cooldown: i64,
    visited: &mut HashSet<u32>,
    depth: u32,
) {
    if depth > 32 || !visited.insert(entity_id) {
        return;
    }
    let Some(entity) = host.entity(entity_id) else {
        return;
    };
    let Some(pos) = entity.position(host as &dyn Host) else {
        return;
    };
    let Some(level) = entity.level(host as &dyn Host) else {
        return;
    };
    let wanted = nexus_kind_for_stage(stage);
    let mut next = Vec::new();
    for other in entities_near(host, level, pos, nexus_follow(stage) + 5.0) {
        if other.id() == entity_id || kind_str(host as &dyn Host, other) != wanted {
            continue;
        }
        if host.living(other).is_none() {
            continue;
        }
        let changed = {
            let mut map = beckon_ca_map().lock().unwrap_or_else(|e| e.into_inner());
            let st = map.entry(other.id()).or_default();
            if locked {
                if st.locked {
                    false
                } else {
                    st.locked = true;
                    // EntityAIVenkrolSummon.setlocker(true): :260-265
                    st.attack_timer = -1;
                    true
                }
            } else if !st.locked {
                false
            } else {
                st.locked = false;
                // EntityAIVenkrolSummon.setCooldownZero: :256-258
                st.attack_timer = -cooldown;
                true
            }
        };
        if changed {
            next.push(other.id());
        }
    }
    for id in next {
        beckon_lock_walk(host, id, stage, locked, cooldown, visited, depth + 1);
    }
}

fn tick_beckon(host: &mut dyn ServerHost, entity_id: u32, stage: u8, at: [f64; 3]) {
    let cfg = beckon_stage_config(stage);
    let target = nearest_player_at(host, at, nexus_follow(stage) * nexus_follow(stage));
    // Count neighbours only on the tick that will hit a 20-tick decision
    // boundary (EntityAIVenkrolSummon.java:92), not every tick.
    let need_count = {
        let map = beckon_ca_map().lock().unwrap_or_else(|e| e.into_inner());
        let st = map.get(&entity_id).copied().unwrap_or_default();
        target.is_some() && !st.locked && (st.attack_timer + 1) % 20 == 0
    };
    let nearby = if need_count {
        nexus_nearby_same_stage(host, entity_id, at, stage)
    } else {
        0
    };
    let action = {
        let mut map = beckon_ca_map().lock().unwrap_or_else(|e| e.into_inner());
        let st = map.entry(entity_id).or_default();
        beckon_ca_tick(st, cfg, nearby, target.is_some(), 1)
    };
    if let Some((_, target_pos)) = target {
        let air = at[1] + 3.0 <= target_pos[1];
        let now = TICK.load(Ordering::Relaxed);
        if action.summon_main || action.summon_extra {
            let dim = entity_dim_name(host, entity_id);
            let picked = beckon_pick(stage, entity_id, now, air, 0);
            let spawned = picked.and_then(|mob| {
                let id = summon_kind(host, &dim, mob, target_pos);
                if let Some(new_id) = id {
                    // SIV-summoned Beckons live 300 ticks and cannot grow
                    // (ParasiteSummon.java:255-262; EntityPBeckon.java:21,31-36).
                    if stage == 4 && mob.rsplit(':').next().unwrap_or(mob).starts_with("beckon") {
                        mark_summon_life(new_id, now + 300);
                    }
                }
                id
            });
            let ok = spawned.is_some();
            let mut map = beckon_ca_map().lock().unwrap_or_else(|e| e.into_inner());
            if let Some(st) = map.get_mut(&entity_id) {
                beckon_ca_commit(st, ok);
            }
            drop(map);
            if ok && stage < 4 {
                // EntityAIVenkrolSummon.java:130-134: a successful spawn also
                // advances the grow clock for stages I-III.
                if let Ok(mut grow) = nexus_grow_map().lock() {
                    *grow.entry(entity_id).or_insert(0) += 1;
                }
            }
        }
    }
    if action.lock_nearby {
        beckon_set_nearby_locked(host, entity_id, stage, true, cfg.cooldown);
    }
    if action.unlock_nearby {
        beckon_set_nearby_locked(host, entity_id, stage, false, cfg.cooldown);
    }
    if action.reset_points {
        beckon_points_reset(entity_id);
    }
    if stage == 4 {
        tick_beckon_siv(host, entity_id, at);
    }
}

// ---- Beckon SIV (EntityVenkrolSIV.java:146-325) ---------------------------

/// `count`/`tCount`/`ticksss` from EntityVenkrolSIV.java:68-70,88-90,129-130.
#[derive(Clone, Copy, Debug)]
struct SivState {
    count: i64,
    t_count: i64,
    place: i64,
}

impl Default for SivState {
    fn default() -> Self {
        Self {
            count: 200,
            t_count: 300,
            place: 0,
        }
    }
}

static NEXUS_SIV: OnceLock<Mutex<HashMap<u32, SivState>>> = OnceLock::new();

fn nexus_siv_map() -> &'static Mutex<HashMap<u32, SivState>> {
    NEXUS_SIV.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `SRPConfig.thunderEnable` default true (SRPConfig.java:37,419). The port has
/// no config file, so mod lightning stays enabled.
const THUNDER_ENABLE: bool = true;
/// `SRPConfig.nexussivCapUpgrade` (SRPConfig.java:302,966).
const NEXUS_SIV_CAP_UPGRADE: usize = 30;

fn stable_permille(kind: &str, seed: [u64; 3]) -> u32 {
    let mut h: u64 = 1469598103934665603;
    for b in kind.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    for s in seed {
        h ^= s;
        h = h.wrapping_mul(1099511628211);
    }
    (h % 1000) as u32
}

fn primitive_kinds() -> Vec<&'static str> {
    let mut out = Vec::new();
    for (path, ..) in SRP_DECLARED {
        if path.starts_with("pri_") && !out.contains(path) {
            out.push(*path);
        }
    }
    out
}

fn random_primitive(seed: u64) -> Option<String> {
    let table = primitive_kinds();
    if table.is_empty() {
        return None;
    }
    Some(format!("srp_core:{}", table[(seed as usize) % table.len()]))
}

/// `EntityVenkrolSIV.thunderParasite` (:206-226) for an infected mob:
/// light the mob and replace it with a random primitive. Type 2 (primitive
/// kill-count boost, `setKillC + 1000`) has no port field to write.
fn thunder_upgrade_parasite(host: &mut dyn ServerHost, entity: mod_api::EntityRef, seed: u64) {
    let Some(pos) = entity.position(host as &dyn Host) else {
        return;
    };
    let dim = entity_dim_name(host, entity.id());
    if THUNDER_ENABLE {
        if let Some(level) = host.level(&dim) {
            let _ = level.strike_lightning(host, pos, true);
        }
    }
    if let Some(next) = random_primitive(seed) {
        if summon_srp(host, &dim, &next, pos) {
            let _ = entity.discard(host);
        }
    }
}

/// `EntityVenkrolSIV.upgradeParasites` (:176-204): reset the grow clock of
/// nearby Beckon SI-III, then upgrade up to three infected mobs (type 1) and
/// three primitives (type 2). Returns true when the three-cap ran out.
fn beckon_siv_upgrade(host: &mut dyn ServerHost, at: [f64; 3], seed: u64) -> bool {
    let Some(level) = host.level("minecraft:overworld") else {
        return false;
    };
    let entities = entities_near(host, level, at, 48.0);
    let mut infected = Vec::new();
    let mut primitives = Vec::new();
    for e in entities {
        let Some(pos) = e.position(host as &dyn Host) else {
            continue;
        };
        // AABB expand(48, 34, 48) around the 1x1x1 entity box (:179).
        if (pos[1] - at[1]).abs() > 34.0 {
            continue;
        }
        let kind = kind_str(host as &dyn Host, e);
        let key = kind.rsplit(':').next().unwrap_or(&kind);
        if matches!(key, "beckon_si" | "beckon_sii" | "beckon_siii") {
            // setActualT(0): the port's grow counter is the grow map entry (:182-184).
            if let Ok(mut map) = nexus_grow_map().lock() {
                map.remove(&e.id());
            }
        }
        if key.starts_with("sim_") {
            infected.push(e);
        } else if key.starts_with("pri_") {
            primitives.push(e);
        }
    }
    if infected.len() > NEXUS_SIV_CAP_UPGRADE {
        return true; // :185-187
    }
    let mut current = 0;
    for e in infected {
        let kind = kind_str(host as &dyn Host, e);
        if kind.rsplit(':').next() == Some("sim_dragone") {
            continue; // register 64 is skipped (:188-190)
        }
        thunder_upgrade_parasite(host, e, seed ^ e.id() as u64);
        current += 1;
        if current >= 3 {
            return true;
        }
    }
    for _e in primitives {
        // Type 2 has no port field for `setKillC(getKillC() + 1000.0)`
        // (EntityVenkrolSIV.java:219-224); the loop still consumes the budget.
        current += 1;
        if current >= 3 {
            return true;
        }
    }
    false
}

fn tick_beckon_siv(host: &mut dyn ServerHost, entity_id: u32, at: [f64; 3]) {
    let age = {
        let map = nexus_tracked().lock().unwrap_or_else(|e| e.into_inner());
        map.get(&entity_id).map(|(_, a)| *a).unwrap_or(0)
    };
    let dim = entity_dim_name(host, entity_id);
    let mut st = {
        let map = nexus_siv_map().lock().unwrap_or_else(|e| e.into_inner());
        *map.get(&entity_id).unwrap_or(&SivState::default())
    };
    // EntityVenkrolSIV.func_70636_d: count/tCount decrement every tick (:129-130).
    st.count -= 1;
    st.t_count -= 1;

    // spawnThunder (:146-174): 1.5% per tick.
    if stable_permille("venkrol_siv", [entity_id as u64, age, 11]) < 15 {
        if st.t_count > 0 {
            // :149-151
        } else if st.count < 0 && beckon_siv_upgrade(host, at, age ^ entity_id as u64) {
            st.t_count = 300;
            st.count = 300;
        } else {
            let range = 64i64;
            let rx = (stable_pct("siv_x", [entity_id as u64, age, 0]) as i64 % range) as f64;
            let rz = (stable_pct("siv_z", [entity_id as u64, age, 1]) as i64 % range) as f64;
            let sx = if stable_pct("siv_sx", [entity_id as u64, age, 2]) % 2 == 0 {
                -1.0
            } else {
                1.0
            };
            let sz = if stable_pct("siv_sz", [entity_id as u64, age, 3]) % 2 == 0 {
                -1.0
            } else {
                1.0
            };
            let p = [at[0] + sx * rx, at[1], at[2] + sz * rz];
            let block = [p[0] as i32, p[1] as i32, p[2] as i32];
            if let Some(floor) = floor_within(host, &dim, block, 5) {
                if THUNDER_ENABLE {
                    if let Some(level) = host.level(&dim) {
                        let _ = level.strike_lightning(
                            host,
                            [
                                floor[0] as f64 + 0.5,
                                floor[1] as f64,
                                floor[2] as f64 + 0.5,
                            ],
                            true,
                        );
                    }
                }
                st.t_count = 200; // :171
            }
        }
    }

    // placeBiome (:286-325): age 1200, every 20 ticks, three attempts.
    if age >= 1200 {
        st.place += 1;
        if st.place >= 20 {
            st.place = 0;
            let block = [at[0] as i32, at[1] as i32, at[2] as i32];
            let existing = match node_positions().lock() {
                Ok(nodes) => nearest_node_index(&nodes, &dim, block, true).is_some(),
                Err(e) => nearest_node_index(&e.into_inner(), &dim, block, true).is_some(),
            };
            // canBiomeStillExist(...) >= 1 (:298-301).
            if existing {
                st.place = -1000;
            } else {
                let mut placed = false;
                for attempt in 0..3u64 {
                    let rx = (stable_pct("siv_px", [entity_id as u64, age, attempt]) % 7) as f64;
                    let rz = (stable_pct("siv_pz", [entity_id as u64, age, attempt]) % 7) as f64;
                    let sx = if stable_pct("siv_psx", [entity_id as u64, age, attempt]) % 2 == 0 {
                        -1.0
                    } else {
                        1.0
                    };
                    let sz = if stable_pct("siv_psz", [entity_id as u64, age, attempt]) % 2 == 0 {
                        -1.0
                    } else {
                        1.0
                    };
                    // :307-313: randomx = rand(7) * sign -/+ mini(5).
                    let p = [at[0] + sx * (rx + 5.0), at[1], at[2] + sz * (rz + 5.0)];
                    let block = [p[0] as i32, p[1] as i32, p[2] as i32];
                    let Some(floor) = floor_within(host, &dim, block, 5) else {
                        continue;
                    };
                    let cold = host
                        .level(&dim)
                        .and_then(|level| level.biome_at(host as &dyn Host, floor))
                        .map(|b| biome_is_cold_or_dry(&b))
                        .unwrap_or(false);
                    let ty = heart_biome_type(cold);
                    if place_heart_in_world(host, &dim, floor, ty) == 1 {
                        placed = true;
                        break;
                    }
                }
                st.place = if placed { -1000 } else { -100 };
            }
        }
    }
    let mut map = nexus_siv_map().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(entity_id, st);
}

// ---- Dispatcher (EntityPDispatcher.java:50-153, EntityAIDodAttack.java) ----

/// EntityPDispatcher counters: `mobNameId`, `crude`, `inf`, `mangler`, `flesh`
/// (EntityPDispatcher.java:34-38).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DispatcherStore {
    mobs: Vec<String>,
    crude: i32,
    inf: i32,
    flesh: i32,
    mangler: i32,
}

#[derive(Default)]
struct DispatcherRuntime {
    store: DispatcherStore,
    /// EntityAIDodAttack.cooldownNak (:63,238-241,398).
    nak_cooldown: i64,
    /// EntityAIDodAttack.tickss cadence (:58,67,75-86).
    attack_wait: i64,
    /// EntityAIDodAttack.resistanceI live tentacle ids (:61,200-218).
    tentacles: Vec<u32>,
}

/// One spawned dispatcherten waiting 60 ticks before relocating its stored mob
/// (EntityDodT.java:99-134,171-183).
#[derive(Clone, Debug)]
struct DodTen {
    father: u32,
    mob: String,
    stage: u8,
    ready: u64,
}

static DISPATCHER_RT: OnceLock<Mutex<HashMap<u32, DispatcherRuntime>>> = OnceLock::new();
static DOD_TEN: OnceLock<Mutex<HashMap<u32, DodTen>>> = OnceLock::new();

fn dispatcher_rt() -> &'static Mutex<HashMap<u32, DispatcherRuntime>> {
    DISPATCHER_RT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn dod_ten_map() -> &'static Mutex<HashMap<u32, DodTen>> {
    DOD_TEN.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Per-stage total active parasites: 3/5/7/9
/// (SRPConfigMobs.java:1026,1033,1040,1047).
fn dispatcher_active_cap(stage: u8) -> usize {
    // SRPConfigMobs.java:1023-1050 (src/srp_nexus_tables.rs).
    srp_nexus_tables::DISPATCHER_ACTIVE_CAP
        .iter()
        .find(|(s, _)| *s == stage)
        .map(|(_, cap)| *cap)
        .unwrap_or(9)
}

/// `EntityPDispatcher.addPrim` (:183-233): one random enabled primitive. The
/// port declares all seven; the roll picks one.
fn dispatcher_prim(roll: u32) -> &'static str {
    const PRIMS: [&str; 7] = [
        "srp_core:pri_yelloweye",
        "srp_core:pri_summoner",
        "srp_core:pri_bolster",
        "srp_core:pri_longarms",
        "srp_core:pri_arachnida",
        "srp_core:pri_reeker",
        "srp_core:pri_manducater",
    ];
    PRIMS[(roll as usize) % PRIMS.len()]
}

fn dispatcher_remove_matching(
    store: &mut DispatcherStore,
    needle: &str,
    mut count: usize,
) -> usize {
    let want = count;
    let mut i = 0;
    while i < store.mobs.len() && count > 0 {
        let key = store.mobs[i]
            .rsplit(':')
            .next()
            .unwrap_or(&store.mobs[i])
            .to_string();
        if key.contains(needle) {
            store.mobs.remove(i);
            count -= 1;
        } else {
            i += 1;
        }
    }
    want - count
}

/// EntityPDispatcher.storeLodo/storeInf/storeCrude/storeMudo/storeMangler
/// (:50-146) keyed by the port's entity names, with the per-stage `upgrade`
/// flags from the subclass overrides: SI upgrades only Lodo
/// (EntityDod.java:90-111), SII adds Inf/Crude (EntityDodSII.java:94-115),
/// SIII/SIV upgrade all five (EntityDodSIII.java:94-115,
/// EntityDodSIV.java:211-232). Anything else falls through to `storeAll`
/// (EntityPDispatcher.java:148-153). Registry ids: Lodo 5 = buglin,
/// MovingFlesh 23 = movingflesh, Mudo 12 = rupter, Mangler 76 = mangler,
/// crude forms 39/43 = incompleteform_small/medium.
fn dispatcher_store_apply(
    store: &mut DispatcherStore,
    kind: &str,
    stage: u8,
    prim_roll: u32,
) -> bool {
    let key = kind.rsplit(':').next().unwrap_or(kind);
    let upgrade_inf = stage >= 2;
    let upgrade_crude = stage >= 2;
    let upgrade_mudo = stage >= 3;
    let upgrade_mangler = stage >= 3;
    match key {
        "buglin" => {
            // :50-56 (always upgrade=true)
            store.mobs.push("srp_core:rupter".to_string());
            true
        }
        "movingflesh" if upgrade_inf => {
            // :57-67
            store.flesh += 1;
            if store.flesh >= 2 {
                store.flesh -= 2;
                store.mobs.push(dispatcher_prim(prim_roll).to_string());
            }
            true
        }
        "incompleteform_small" | "incompleteform_medium" if upgrade_crude => {
            // :99-125
            store.crude += if key == "incompleteform_medium" { 2 } else { 1 };
            store.mobs.push(kind.to_string());
            if store.crude >= 6 {
                store.crude -= 6;
                if dispatcher_remove_matching(store, "incompleteform", 6) == 6 {
                    store.mobs.push("srp_core:heed".to_string());
                }
            }
            true
        }
        "rupter" if upgrade_mudo => {
            // :127-135 (Mudo, id 12)
            store.mobs.push("srp_core:mangler".to_string());
            true
        }
        "mangler" if upgrade_mangler => {
            // :137-146
            store.mangler += 1;
            store.mobs.push(kind.to_string());
            true
        }
        _ if key.starts_with("sim_") && upgrade_inf => {
            // :71-97 (EntityPInfected or MovingFlesh)
            store.inf += 1;
            store.mobs.push(kind.to_string());
            if store.inf >= 4 {
                store.inf -= 4;
                if dispatcher_remove_matching(store, "sim_", 4) == 4 {
                    store.mobs.push(dispatcher_prim(prim_roll).to_string());
                }
            }
            true
        }
        _ => {
            // storeAll (:148-153)
            store.mobs.push(kind.to_string());
            true
        }
    }
}

/// `EntityPDispatcher.getParasiteStored` (:235-255): removes a random stored
/// name and adjusts the counters the name implies.
fn dispatcher_take_stored(store: &mut DispatcherStore, roll: u32) -> Option<String> {
    if store.mobs.is_empty() {
        return None;
    }
    let idx = (roll as usize) % store.mobs.len();
    let name = store.mobs.remove(idx);
    let key = name.rsplit(':').next().unwrap_or(&name).to_string();
    if key.contains("sim_") {
        store.inf -= 1;
    } else if key.contains("incompleteform_small") {
        store.crude -= 1;
    } else if key.contains("incompleteform_medium") {
        store.crude -= 2;
    } else if key.contains("mangler") {
        store.mangler -= 1;
    }
    Some(name)
}

/// Kinds EntityAIDodAttack.storePara may hand to the Dispatcher (:436-442).
/// Excluded: stationary/preeminent/cosmical/body-part parasites and the
/// worker (register 36, EntityPDispatcher.java:159-161).
fn dispatcher_storable(kind: &str) -> bool {
    if !kind.starts_with("srp_core:") {
        return false;
    }
    let k = kind.rsplit(':').next().unwrap_or(kind);
    if k == "worker" {
        return false;
    }
    !(is_nexus_kind(k)
        || k == "dispatcherten"
        || k.starts_with("anc_")
        || k.starts_with("abo_")
        || k.starts_with("scent")
        || k.starts_with("remain")
        || k.starts_with("orb")
        || k.starts_with("bomb")
        || k.starts_with("wave")
        || k.starts_with("meteor")
        || k.starts_with("cloudtoxic")
        || k.starts_with("nade"))
}

/// Per-stage potion list applied to a stored mob when the dispatcherten
/// relocates it (EntityDodT.applyEffectsDod, EntityDodT.java:184-211;
/// SRPConfigMobs.java:1029,1036,1043,1050). Strings are
/// (effect, ticks, amplifier) in reference order.
fn dod_effects(stage: u8) -> &'static [(&'static str, i32, i32)] {
    const SI: &[(&str, i32, i32)] = &[
        ("minecraft:speed", 100, 0),
        ("srp_core:debar", 100, 1),
        ("srp_core:link", 200, 1),
        ("srp_core:senses", 100, 1),
    ];
    const SII: &[(&str, i32, i32)] = &[
        ("minecraft:speed", 200, 1),
        ("minecraft:regeneration", 200, 2),
        ("srp_core:debar", 200, 1),
        ("srp_core:link", 300, 1),
        ("srp_core:senses", 200, 2),
    ];
    const SIII: &[(&str, i32, i32)] = &[
        ("minecraft:speed", 300, 2),
        ("minecraft:regeneration", 300, 3),
        ("minecraft:strength", 300, 3),
        ("srp_core:debar", 300, 1),
        ("srp_core:link", 400, 2),
        ("srp_core:senses", 300, 3),
    ];
    const SIV: &[(&str, i32, i32)] = &[
        ("minecraft:speed", 400, 3),
        ("minecraft:regeneration", 400, 4),
        ("minecraft:strength", 400, 4),
        ("minecraft:absorption", 400, 4),
        ("srp_core:debar", 400, 1),
        ("srp_core:link", 500, 3),
        ("srp_core:senses", 400, 4),
    ];
    match stage {
        1 => SI,
        2 => SII,
        3 => SIII,
        _ => SIV,
    }
}

fn apply_dod_effects(host: &mut dyn ServerHost, entity: mod_api::EntityRef, stage: u8) {
    for (name, ticks, amp) in dod_effects(stage) {
        if host.effect_key(name).is_none() {
            continue; // effect not registered in this content set
        }
        apply_effect(host, entity, name, *ticks, *amp);
    }
}

fn summon_kind(host: &mut dyn ServerHost, dim: &str, kind: &str, pos: [f64; 3]) -> Option<u32> {
    if let Some(id) = host.summon(dim, kind, pos, Compound::new()) {
        return Some(id);
    }
    host.summon(dim, template_for(kind), pos, Compound::new())
}

fn dispatcher_ground_ok(host: &mut dyn ServerHost, dim: &str, at: [i32; 3]) -> bool {
    // EntityPDispatcher.storeParasite (:162-180) requires non-zero hardness in
    // the three blocks below. The mod API exposes no destroy speed, so only the
    // zero-hardness rejection (air/liquid) is reproduced.
    for dy in 1..=3 {
        let Some(name) = host
            .read_block_state(dim, [at[0], at[1] - dy, at[2]])
            .and_then(|s| host.block_state_string(s))
        else {
            return false;
        };
        if air_like(&name) {
            return false;
        }
    }
    true
}

/// EntityAIDodAttack.spawnDet (:220-418) placement: an offset in
/// [mini, max) with random signs, floor within 5, five attempts.
fn dod_spawn_position(
    host: &mut dyn ServerHost,
    dim: &str,
    target: [f64; 3],
    max: i64,
    mini: i64,
    seed: [u64; 3],
) -> Option<[f64; 3]> {
    for attempt in 0..5u64 {
        let rx = (stable_pct("dod_x", [seed[0], seed[1], seed[2] ^ attempt]) as i64 % max) + mini;
        let rz = (stable_pct("dod_z", [seed[0], seed[1] ^ attempt, seed[2]]) as i64 % max) + mini;
        let sx = if stable_pct("dod_sx", [seed[0] ^ attempt, seed[1], seed[2]]) % 2 == 0 {
            -1
        } else {
            1
        };
        let sz = if stable_pct("dod_sz", [seed[0], seed[1], seed[2] ^ attempt]) % 2 == 0 {
            -1
        } else {
            1
        };
        let p = [
            target[0] as i32 + (sx * rx) as i32,
            target[1] as i32,
            target[2] as i32 + (sz * rz) as i32,
        ];
        let Some(floor) = floor_within(host, dim, p, 5) else {
            continue;
        };
        if host
            .read_block_state(dim, [floor[0], floor[1] - 1, floor[2]])
            .and_then(|s| host.block_state_string(s))
            .map(|n| !air_like(&n))
            .unwrap_or(false)
        {
            return Some([
                floor[0] as f64 + 0.5,
                floor[1] as f64,
                floor[2] as f64 + 0.5,
            ]);
        }
    }
    None
}

fn count_nearby_kind(
    host: &mut dyn ServerHost,
    dim: &str,
    at: [f64; 3],
    key: &str,
    radius: f64,
) -> usize {
    let Some(level) = host.level(dim) else {
        return 0;
    };
    entities_near(host, level, at, radius)
        .into_iter()
        .filter(|e| kind_str(host as &dyn Host, *e).rsplit(':').next() == Some(key))
        .count()
}

fn tick_dispatcher(host: &mut dyn ServerHost, entity_id: u32, stage: u8, at: [f64; 3]) {
    let dim = entity_dim_name(host, entity_id);
    let follow = nexus_follow(stage);
    let target = nearest_player_at(host, at, follow * follow);
    let run = {
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        let rt = map.entry(entity_id).or_insert_with(|| DispatcherRuntime {
            // EntityAIDodAttack.tickss starts at 20 (:67).
            attack_wait: 20,
            ..DispatcherRuntime::default()
        });
        rt.nak_cooldown -= 1;
        rt.attack_wait -= 1;
        // EntityAIDodAttack.func_75250_a (:75-86): 80 ticks idle, 10 with a target.
        if rt.attack_wait >= 0 {
            false
        } else {
            rt.attack_wait = if target.is_some() { 10 } else { 80 };
            true
        }
    };
    if !run {
        return;
    }
    // Stage aura effects (SRPConfigMobs dispatcher tables).
    if let Some(effects) = srp_nexus_tables::dispatcher_effects(stage) {
        let Some(level) = host.level(&dim) else { return; };
        for other in entities_near(host, level, at, nexus_follow(stage)) {
            if other.id() == entity_id || !kind_str(host as &dyn Host, other).starts_with("srp_core:") {
                continue;
            }
            for eff in effects {
                apply_effect(host, other, eff.effect, eff.duration, eff.amplifier);
            }
        }
    }
    let now = TICK.load(Ordering::Relaxed);
    // Prune dead tentacle slots (EntityAIDodAttack.checkdodts, :200-218).
    {
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        let rt = map.entry(entity_id).or_default();
        rt.tentacles.retain(|t| {
            host.entity(*t)
                .map(|e| kind_str(host as &dyn Host, e) == "srp_core:dispatcherten")
                .unwrap_or(false)
        });
    }

    // storePara (:436-442) + EntityPDispatcher.storeParasite (:155-181).
    // Two reference gates have no port API: the victim's lifetime
    // `field_70173_aa > 100` and `canBeStored()`, so they are not applied.
    let mut candidates = Vec::new();
    if let Some(level) = host.level(&dim) {
        for e in entities_near(host, level, at, follow) {
            if e.id() == entity_id {
                continue;
            }
            let kind = kind_str(host as &dyn Host, e);
            if !dispatcher_storable(&kind) || host.living(e).is_none() {
                continue;
            }
            if host
                .mob(e)
                .and_then(|m| m.target(host as &dyn Host))
                .is_some()
            {
                continue;
            }
            if !e.on_ground(host as &dyn Host).unwrap_or(false) {
                continue;
            }
            let Some(pos) = e.position(host as &dyn Host) else {
                continue;
            };
            if !dispatcher_ground_ok(host, &dim, [pos[0] as i32, pos[1] as i32, pos[2] as i32]) {
                continue;
            }
            candidates.push((e.id(), kind));
        }
    }
    let mut stored_ids = Vec::new();
    {
        let cap = dispatcher_active_cap(stage);
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        let rt = map.entry(entity_id).or_default();
        for (i, (eid, kind)) in candidates.iter().enumerate() {
            if rt.store.mobs.len() >= cap {
                break;
            }
            if dispatcher_store_apply(&mut rt.store, kind, stage, now as u32 + i as u32) {
                stored_ids.push(*eid);
            }
        }
    }
    for eid in stored_ids {
        if let Some(e) = host.entity(eid) {
            let _ = e.discard(host);
        }
    }

    let Some((_, target_pos)) = target else {
        return;
    };
    // Combat branch (EntityAIDodAttack.java:96-153).
    let stored = {
        let map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        map.get(&entity_id)
            .map(|rt| rt.store.mobs.len())
            .unwrap_or(0)
    };
    let release = stored > 0 && stable_pct("dod_attack", [entity_id as u64, now, 3]) % 3 != 0;
    if release {
        let sel = (stable_pct("dod_sel", [entity_id as u64, now, 5]) as usize)
            % (stage.max(1) as usize * 2);
        // EntityAIDodAttack.java:101-106: only a selector below the stored
        // count spawns, and it spawns sel+1 tentacles.
        if sel < stored {
            for i in 0..=sel {
                summon_dod_tentacle(host, entity_id, stage, target_pos, now, i as u64);
            }
        }
    } else {
        let nak = "srp_core:seizer";
        let unvo = "srp_core:sentry";
        match stage {
            1 | 2 => {
                spawn_deterrent(host, entity_id, stage, target_pos, nak, 3, 1, now);
            }
            3 | 4 => {
                if stable_pct("dod_pick", [entity_id as u64, now, 7]) % 2 == 0 {
                    spawn_deterrent(host, entity_id, stage, target_pos, unvo, 6, 4, now);
                } else {
                    spawn_deterrent(host, entity_id, stage, target_pos, nak, 3, 1, now);
                }
            }
            _ => {}
        }
    }
}

/// `EntityDodSIV.placeColony` (EntityDodSIV.java:130-166): 1/10 per tick,
/// age 1200, 200-tick gate, at most one colony, three offsets at +-7 + 5.
static DOD_SIV_PLACE: OnceLock<Mutex<HashMap<u32, i64>>> = OnceLock::new();

fn tick_dispatcher_siv(host: &mut dyn ServerHost, entity_id: u32, at: [f64; 3], age: u64) {
    if age < 1200 {
        return;
    }
    // field_70146_Z.nextInt(10) != 0 -> return.
    if stable_pct("dod_siv_roll", [entity_id as u64, age, 10]) % 10 != 0 {
        return;
    }
    let map = DOD_SIV_PLACE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut timer = {
        let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
        let slot = guard.entry(entity_id).or_insert(0);
        *slot += 1;
        *slot
    };
    if timer < 200 {
        return;
    }
    let colony_count = match colonies().lock() {
        Ok(nodes) => nodes.len(),
        Err(e) => e.into_inner().len(),
    };
    if colony_count >= 1 {
        // :150-153 (numberofColonies >= 1 -> ticksss = -1000)
        timer = -1000;
    } else {
        let dim = entity_dim_name(host, entity_id);
        let mut placed = false;
        for attempt in 0..3u64 {
            let rx = (stable_pct("dod_cx", [entity_id as u64, age, attempt]) % 7) as f64;
            let rz = (stable_pct("dod_cz", [entity_id as u64, age, attempt]) % 7) as f64;
            let sx = if stable_pct("dod_csx", [entity_id as u64, age, attempt]) % 2 == 0 {
                -1.0
            } else {
                1.0
            };
            let sz = if stable_pct("dod_csz", [entity_id as u64, age, attempt]) % 2 == 0 {
                -1.0
            } else {
                1.0
            };
            let p = [at[0] + sx * (rx + 5.0), at[1], at[2] + sz * (rz + 5.0)];
            let block = [p[0] as i32, p[1] as i32, p[2] as i32];
            let Some(floor) = floor_within(host, &dim, block, 5) else {
                continue;
            };
            if place_colony_in_world(host, &dim, floor) == 1 {
                placed = true;
                break;
            }
        }
        timer = if placed { -1000 } else { -100 };
    }
    let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(entity_id, timer);
}

fn spawn_deterrent(
    host: &mut dyn ServerHost,
    father: u32,
    stage: u8,
    target: [f64; 3],
    kind: &str,
    max: i64,
    mini: i64,
    now: u64,
) -> bool {
    let key = kind.rsplit(':').next().unwrap_or(kind);
    let dim = entity_dim_name(host, father);
    // Global nearby caps: 7 Nak / 7 Unvo (EntityAIDodAttack.java:220-253).
    if count_nearby_kind(host, &dim, target, key, 64.0) >= 7 {
        return false;
    }
    if key == "seizer" {
        // checkNak (:444-448): no Nak in the 7 x 5 x 7 box.
        if let Some(level) = host.level(&dim) {
            for e in entities_near(host, level, target, 7.0) {
                if kind_str(host as &dyn Host, e).rsplit(':').next() != Some("seizer") {
                    continue;
                }
                if let Some(p) = e.position(host as &dyn Host) {
                    if (p[1] - target[1]).abs() <= 5.0 {
                        return false;
                    }
                }
            }
        }
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        let rt = map.entry(father).or_default();
        if rt.nak_cooldown > 0 {
            return false; // :238-241
        }
    }
    let Some(pos) = dod_spawn_position(
        host,
        &dim,
        target,
        max,
        mini,
        [father as u64, now, stage as u64],
    ) else {
        return false;
    };
    if summon_kind(host, &dim, kind, pos).is_some() {
        if key == "seizer" {
            let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
            let rt = map.entry(father).or_default();
            rt.nak_cooldown = 40; // :396-399
        }
        true
    } else {
        false
    }
}

fn summon_dod_tentacle(
    host: &mut dyn ServerHost,
    father: u32,
    stage: u8,
    target: [f64; 3],
    now: u64,
    index: u64,
) -> bool {
    // 1/2 chance per call (EntityAIDodAttack.summonTentacles, :186-198).
    if stable_pct("dodt", [father as u64, now, index]) % 2 != 0 {
        return false;
    }
    // Slot cap stage*3 (:70,192-194).
    {
        let map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        if map
            .get(&father)
            .map(|rt| rt.tentacles.len() >= stage as usize * 3)
            .unwrap_or(false)
        {
            return false;
        }
    }
    let stored = {
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        let rt = map.entry(father).or_default();
        dispatcher_take_stored(&mut rt.store, (now + index) as u32)
    };
    let Some(mob) = stored else {
        return false; // :266-269
    };
    let dim = entity_dim_name(host, father);
    let Some(pos) = dod_spawn_position(host, &dim, target, 5, 3, [father as u64, now ^ index, 9])
    else {
        // Return the mob to the father when the tentacle cannot spawn.
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        map.entry(father).or_default().store.mobs.push(mob);
        return false;
    };
    let Some(tid) = summon_kind(host, &dim, "srp_core:dispatcherten", pos) else {
        let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
        map.entry(father).or_default().store.mobs.push(mob);
        return false;
    };
    {
        let mut map = dod_ten_map().lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            tid,
            DodTen {
                father,
                mob,
                stage,
                ready: now + 61, // EntityDodT.java:99-106 (entity age > 60)
            },
        );
    }
    let mut map = dispatcher_rt().lock().unwrap_or_else(|e| e.into_inner());
    map.entry(father).or_default().tentacles.push(tid);
    true
}

/// Relocate stored mobs from ready dispatcherten tentacles
/// (EntityDodT.java:99-134): spawn the stored mob at the tentacle, apply the
/// stage potion list, and half its health + 8 fire ticks if the tentacle burns.
/// A dead tentacle returns its stored mob to the father (:149-154).
fn relocate_dod_tentacles(host: &mut dyn ServerHost) {
    let now = TICK.load(Ordering::Relaxed);
    let entries: Vec<(u32, DodTen)> = {
        let map = dod_ten_map().lock().unwrap_or_else(|e| e.into_inner());
        map.iter().map(|(k, v)| (*k, v.clone())).collect()
    };
    for (tid, ten) in entries {
        let Some(tentacle) = host.entity(tid) else {
            // Father.addParaBack(paraToRelo) (EntityDodT.java:149-154).
            if let Ok(mut map) = dispatcher_rt().lock() {
                let rt = map.entry(ten.father).or_default();
                rt.store.mobs.push(ten.mob);
                rt.tentacles.retain(|t| *t != tid);
            }
            if let Ok(mut map) = dod_ten_map().lock() {
                map.remove(&tid);
            }
            continue;
        };
        if now < ten.ready {
            continue;
        }
        let Some(pos) = tentacle.position(host as &dyn Host) else {
            continue;
        };
        let dim = entity_dim_name(host, tid);
        let Some(mob_id) = summon_kind(host, &dim, &ten.mob, pos) else {
            // EntityDodT.java:108-114 keeps paraToRelo until the spawn succeeds.
            continue;
        };
        if let Some(mob) = host.entity(mob_id) {
            apply_dod_effects(host, mob, ten.stage);
            let on_fire = tentacle.fire_ticks(host as &dyn Host).map(|t| t > 0).unwrap_or(false);
            if on_fire {
                // EntityDodT.java:117-120: half health and 8 fire ticks.
                if let Some(living) = host.living(mob) {
                    let hp = living.health(host).unwrap_or(0.0);
                    let _ = host.living_hurt(living, hp * 0.5, "minecraft:on_fire", None);
                }
                let _ = mob.set_remaining_fire_ticks(host, 8);
            }
            // EntityDodT.java:121-123 sets the father id on the relocated mob;
            // the port has no per-entity NBT field for it.
        }
        let _ = tentacle.discard(host);
        if let Ok(mut map) = dod_ten_map().lock() {
            map.remove(&tid);
        }
    }
}

fn tick_rooter(host: &mut dyn ServerHost, entity_id: u32, stage: u8, pos: [f64; 3], age: u64) {
    let (scan, effect_range, cooldown, limit, amplifier) = rooter_aura(stage);
    if age % cooldown != 0 {
        return;
    }
    let Some(level) = host.level("minecraft:overworld") else {
        return;
    };
    let mut affected = 0usize;
    for other in entities_near(host, level, pos, scan) {
        if affected >= limit {
            break;
        }
        if other.id() == entity_id || !kind_str(host as &dyn Host, other).starts_with("srp_core:") {
            continue;
        }
        if let Some(opos) = other.position(host as &dyn Host) {
            let dx = opos[0] - pos[0];
            let dy = opos[1] - pos[1];
            let dz = opos[2] - pos[2];
            if dx * dx + dy * dy + dz * dz > effect_range * effect_range {
                continue;
            }
        }
        apply_effect(host, other, "srp_core:pivot", 300, amplifier);
        apply_effect(host, other, "srp_core:parate", 300, amplifier);
        affected += 1;
    }
}

fn nexus_tracked() -> &'static Mutex<HashMap<u32, (String, u64)>> {
    NEXUS_TRACKED.get_or_init(|| Mutex::new(HashMap::new()))
}

fn is_nexus_kind_name(kind: &str) -> bool {
    let key = kind.rsplit(':').next().unwrap_or(kind);
    key.starts_with("beckon") || key.starts_with("dispatcher") || key.starts_with("rooter")
}

fn track_nexus(entity_id: u32, kind: &str) {
    if let Ok(mut map) = nexus_tracked().lock() {
        map.entry(entity_id)
            .or_insert_with(|| (kind.to_string(), 0));
    }
}

/// Rooter aura numbers: scan range / effect range / cooldown / limit / amplifier.
/// (SRPConfigMobs.java:1051-1078, EntityPRooter.java:74-91).
fn rooter_aura(stage: u8) -> (f64, f64, u64, usize, i32) {
    let cfg = srp_nexus_tables::rooter_config(stage);
    let (scan, effect_range, cooldown, limit) = cfg
        .map(|c| (c.range.max(c.effect_range), c.effect_range, c.cooldown, c.limit))
        .unwrap_or((56.0, 56.0, 6, 6));
    (scan, effect_range, cooldown * 20, limit, stage.saturating_sub(1) as i32)
}

/// Per-entity Nexus behaviors that run without new AI goals. Rooter aura is
/// landed; Beckon/Dispatcher stage effects are still open.
fn tick_nexus(host: &mut dyn ServerHost) {
    relocate_dod_tentacles(host);
    let tracked: Vec<(u32, String, u64)> = {
        let Ok(mut map) = nexus_tracked().lock() else {
            return;
        };
        // One tick per call now: the SIV lightning (0.015/tick,
        // EntityVenkrolSIV.java:147) and CA timers are tick-exact.
        for (_, age) in map.values_mut() {
            *age += 1;
        }
        map.iter()
            .map(|(id, (kind, age))| (*id, kind.clone(), *age))
            .collect()
    };
    let mut gone = Vec::new();
    for (entity_id, kind, age) in tracked {
        let Some(entity) = host.entity(entity_id) else {
            gone.push(entity_id);
            continue;
        };
        if host.living(entity).is_none() {
            gone.push(entity_id);
            continue;
        }
        if summon_life_expired(entity_id) {
            // EntityPBeckon.java:31-36: at 0 life the mob takes 5,000,000 damage.
            let _ = entity.discard(host);
            gone.push(entity_id);
            continue;
        }
        let stage = nexus_stage(&kind).unwrap_or(0);
        if stage == 0 {
            continue;
        }
        let Some(pos) = entity.position(host as &dyn Host) else {
            continue;
        };
        let key = kind.rsplit(':').next().unwrap_or(&kind);
        if key.starts_with("rooter") {
            tick_rooter(host, entity_id, stage, pos, age);
        } else if key.starts_with("beckon") {
            tick_beckon(host, entity_id, stage, pos);
        } else if key.starts_with("dispatcher") {
            tick_dispatcher(host, entity_id, stage, pos);
            if stage == 4 {
                tick_dispatcher_siv(host, entity_id, pos, age);
            }
        }
    }
    if !gone.is_empty() {
        if let Ok(mut map) = nexus_tracked().lock() {
            for id in &gone {
                map.remove(id);
            }
        }
        if let Ok(mut map) = nexus_siv_map().lock() {
            for id in &gone {
                map.remove(id);
            }
        }
        if let Ok(mut map) = beckon_ca_map().lock() {
            for id in &gone {
                map.remove(id);
            }
        }
        if let Ok(mut map) = dispatcher_rt().lock() {
            for id in &gone {
                map.remove(id);
            }
        }
    }
}

fn nexus_grow_map() -> &'static Mutex<HashMap<u32, u32>> {
    NEXUS_GROW.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Stage from the registered id; None for non-Nexus entities.
fn nexus_stage(kind: &str) -> Option<u8> {
    let key = kind.rsplit(':').next().unwrap_or(kind);
    for (suffix, stage) in [("_siii", 3), ("_siv", 4), ("_sii", 2), ("_si", 1)] {
        if key.ends_with(suffix)
            && (key.starts_with("beckon")
                || key.starts_with("dispatcher")
                || key.starts_with("rooter"))
        {
            return Some(stage);
        }
    }
    None
}

fn nexus_next_id(kind: &str) -> Option<&'static str> {
    match kind.rsplit(':').next().unwrap_or(kind) {
        "beckon_si" => Some("srp_core:beckon_sii"),
        "beckon_sii" => Some("srp_core:beckon_siii"),
        "beckon_siii" => Some("srp_core:beckon_siv"),
        "dispatcher_si" => Some("srp_core:dispatcher_sii"),
        "dispatcher_sii" => Some("srp_core:dispatcher_siii"),
        "dispatcher_siii" => Some("srp_core:dispatcher_siv"),
        "rooter_si" => Some("srp_core:rooter_sii"),
        "rooter_sii" => Some("srp_core:rooter_siii"),
        "rooter_siii" => Some("srp_core:rooter_siv"),
        _ => None,
    }
}

/// SRPConfig.java:936-941: SI 240-300, SII 300-360, SIII 600-1200 ticks.
fn nexus_needed_ticks(entity_id: u32, stage: u8) -> u32 {
    let jitter = entity_id % 61;
    match stage {
        1 => 240 + jitter,
        2 => 300 + jitter,
        3 => 600 + (entity_id % 601),
        _ => u32::MAX,
    }
}

/// SRPConfigSystems grow penalties: phase 1/2 never grow (1.0), phase 3 is
/// 0.95, phase 4+ always grows (0.0).
fn nexus_grow_penalty(phase: i32) -> f64 {
    match phase {
        1 | 2 => 1.0,
        3 => 0.95,
        4..=10 => 0.0,
        _ => 1.0,
    }
}

#[derive(Default)]
struct SrpInfectGoal {
    ticks: u32,
}
impl Goal for SrpInfectGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn name(&self) -> &'static str {
        "SrpInfect"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_player(cx, 144.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = gp("infect", 0, 20.0) as u32;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((id, _)) = nearest_player(cx, 144.0) {
            push_goal_signal(GoalSignalKind::Infect, cx.mob().entity().id(), id);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

#[derive(Default)]
struct SrpSummonGoal {
    ticks: u32,
}
impl Goal for SrpSummonGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn name(&self) -> &'static str {
        "SrpSummon"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_player(cx, 100.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = gp("summon", 3, 20.0) as u32;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((id, _)) = nearest_player(cx, 100.0) {
            push_goal_signal(GoalSignalKind::Summon, cx.mob().entity().id(), id);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

// SRPEventHandlerBus.java:1216-1232 spawns the chain for a head whose
// getCanF() is true: each body copies its predecessor's position (+0.5 y),
// gets an increasing wormpart number and a tail flag on the last one.
fn worm_on_join(
    host: &mut dyn ServerHost,
    id: u32,
    kind: &str,
    dim: &str,
    pos: [f64; 3],
) {
    if WORM_SPAWN_DEPTH.load(Ordering::Relaxed) > 0 {
        return;
    }
    let key = kind.rsplit(':').next().unwrap_or(kind);
    let Some(spec) = follow_bodies_spec(key) else {
        return;
    };
    if worm_bodies()
        .lock()
        .map(|map| map.contains_key(&id))
        .unwrap_or(false)
    {
        return;
    }
    let Some(ent) = host.entity(id) else {
        return;
    };
    // A body summoned by this function carries the marker in its summon NBT,
    // which also survives a deferred join at a transaction commit.
    if let Some(nbt) = ent.nbt(host) {
        if nbt.get(&"srp_worm_body".into()).is_some() {
            return;
        }
    }
    let Some(uuid) = ent.uuid(host) else {
        return;
    };
    let head_pos = ent.position(host as &dyn Host).unwrap_or(pos);
    let rot = ent.rotation(host as &dyn Host);
    if let Ok(mut map) = worm_bodies().lock() {
        map.insert(id, WormBodyState::head(uuid));
    }
    let len = spec.5;
    if len < 1 {
        return;
    }
    let full_kind = format!("srp_core:{key}");
    WORM_SPAWN_DEPTH.fetch_add(1, Ordering::Relaxed);
    let mut prev_uuid = uuid;
    let mut prev_id = id;
    let mut prev_pos = head_pos;
    for number in 1..=len {
        let mut nbt = Compound::new();
        nbt.insert("srp_worm_body".into(), Tag::Int(1));
        nbt.insert("wormpart".into(), Tag::Int(number as i32));
        nbt.insert(
            "wormtail".into(),
            Tag::Int(if number == len { 1 } else { 0 }),
        );
        let at = [prev_pos[0], prev_pos[1] + 0.5, prev_pos[2]];
        let Some(body_id) = host.summon(dim, &full_kind, at, nbt) else {
            break;
        };
        let Some(body) = host.entity(body_id) else {
            break;
        };
        let body_uuid = body.uuid(host).unwrap_or(0);
        let st = WormBodyState {
            uuid: body_uuid,
            following: prev_uuid,
            pred_id: prev_id,
            number: number as u8,
            tail: number == len,
            can_f: false,
            digging: false,
            bodies_t: 0,
            kills: 0,
            dig_target: [0; 3],
            speed_to: -1.0,
        };
        if let Ok(mut map) = worm_bodies().lock() {
            map.insert(body_id, st);
        }
        if let Some(rot) = rot {
            let _ = body.teleport_to(host, at, Some(rot));
        }
        prev_uuid = body_uuid;
        prev_id = body_id;
        prev_pos = at;
    }
    WORM_SPAWN_DEPTH.fetch_sub(1, Ordering::Relaxed);
    save_state();
}

/// Rebuilds saved links by UUID, resolves each follower's predecessor id for
/// its goal, tracks bodiesT (EntityWymo.java:494-510) and applies pending
/// movement-speed writes the goal cannot make through its read-only host.
fn worm_chain_tick(host: &mut dyn ServerHost, tick: u64) {
    let pending: Vec<WormBodyState> = {
        let rows = worm_pending().lock().unwrap_or_else(|e| e.into_inner());
        let copied = rows.iter().cloned().collect();
        drop(rows);
        if let Ok(mut rows) = worm_pending().lock() {
            rows.clear();
        }
        copied
    };
    for rec in pending {
        let Some(follower) = host.entity_by_uuid(mod_api::EntityUuid(rec.uuid)) else {
            continue;
        };
        let id = follower.id();
        if worm_bodies()
            .lock()
            .map(|map| map.contains_key(&id))
            .unwrap_or(false)
        {
            continue;
        }
        let mut st = rec;
        if st.following != 0 {
            let Some(pred) = host.entity_by_uuid(mod_api::EntityUuid(st.following)) else {
                let _ = follower.discard(host);
                continue;
            };
            st.pred_id = pred.id();
        }
        if let Ok(mut map) = worm_bodies().lock() {
            map.insert(id, st);
        }
    }
    let phase = (tick % 20) as u32 + 1;
    let snapshot: Vec<(u32, WormBodyState)> = {
        let Ok(map) = worm_bodies().lock() else {
            return;
        };
        map.iter()
            .map(|(id, st)| (*id, st.clone()))
            .collect::<Vec<_>>()
    };
    let mut stale = Vec::new();
    for (id, st) in snapshot {
        let Some(follower) = host.entity(id) else {
            stale.push(id);
            continue;
        };
        if st.following != 0 {
            let pred = host.entity_by_uuid(mod_api::EntityUuid(st.following));
            let pred_id = pred.map(|p| p.id()).unwrap_or(0);
            let alive = pred
                .and_then(|p| host.living(p))
                .and_then(|l| l.health(host as &dyn Host))
                .unwrap_or(0.0)
                > 0.0;
            if !alive {
                // EntityAIFollowBodies.java:72-76: a dead father kills the body.
                let hurt = host
                    .living(follower)
                    .and_then(|l| {
                        if host.living_hurt(l, 1_000_000.0, "minecraft:magic", None) {
                            Some(())
                        } else {
                            None
                        }
                    })
                    .is_some();
                let still_alive = host
                    .living(follower)
                    .and_then(|l| l.health(host as &dyn Host))
                    .unwrap_or(0.0)
                    > 0.0;
                if !hurt || still_alive {
                    let _ = follower.discard(host);
                }
                stale.push(id);
                continue;
            }
            let bodies_t = if st.digging {
                if phase == 10 {
                    st.bodies_t.saturating_add(1)
                } else {
                    st.bodies_t
                }
            } else {
                0
            };
            if let Ok(mut map) = worm_bodies().lock() {
                if let Some(cur) = map.get_mut(&id) {
                    cur.pred_id = pred_id;
                    cur.bodies_t = bodies_t;
                }
            }
        }
        if st.speed_to >= 0.0 {
            if let Some(living) = host.living(follower) {
                let _ = living.set_attribute_base(host, "minecraft:movement_speed", st.speed_to);
            }
            if let Ok(mut map) = worm_bodies().lock() {
                if let Some(cur) = map.get_mut(&id) {
                    cur.speed_to = -1.0;
                }
            }
        }
    }
    for id in stale {
        if let Ok(mut map) = worm_bodies().lock() {
            map.remove(&id);
        }
    }
}

/// EntityAIFollowBodies.java:31-184. Priority 1 on the five species that
/// declare the goal; every-tick, flags NONE (the reference goal declares no
/// mutex flags and writes velocity directly).
/// GoalContext exposes a read-only host, so motion/teleport/effect/speed writes
/// are queued for the server handler (EntityAIFollowBodies.java:108-118,
/// ParasiteEventEntity.java:1483-1518). `setWorkTask`, `setParasiteStatus` and
/// `aiWander.setExecutionValues` (EntityAIFollowBodies.java:84-86) have no mod
/// surface; the ground/hardness probe of `teleportDigging` is likewise absent.
/// `bodyPartEffect` (EntityAIFollowBodies.java:88-90) and the collision
/// push-apart of EntityWymo.java:220-226 stay engine-side. Position/rotation
/// copying is at spawn (SRPEventHandlerBus.java:1224); at close range the
/// reference only stops steering.
struct SrpFollowBodiesGoal {
    push_sq: f64,
    movement: f64,
    evolution_need: f64,
    dig_skill_cool: u32,
    body_len: usize,
    upgraded: Option<&'static str>,
    phase: u32,
    dig_cool: u32,
    dig_ticks: u32,
    check_move: u8,
    dig_skill: u32,
}
impl Goal for SrpFollowBodiesGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpFollowBodies"
    }
    fn requires_update_every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        cx.host().entity(cx.mob().entity().id()).is_some()
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        self.phase += 1;
        if self.phase > 20 {
            self.phase = 0;
        }
        self.dig_skill = self.dig_skill.saturating_add(1);
        let id = cx.mob().entity().id();
        let st = {
            let Ok(map) = worm_bodies().lock() else {
                return;
            };
            let Some(st) = map.get(&id).cloned() else {
                return;
            };
            st
        };
        let mut work = st;
        if work.following != 0 && work.pred_id != 0 {
            self.follow_head(cx, id, &mut work);
        } else {
            self.digging_teleport(cx, id, &mut work);
        }
        if let Ok(mut map) = worm_bodies().lock() {
            if let Some(cur) = map.get_mut(&id) {
                cur.digging = work.digging;
                cur.dig_target = work.dig_target;
                cur.speed_to = work.speed_to;
                cur.kills = work.kills;
            }
        }
    }
}
impl SrpFollowBodiesGoal {
    fn follow_head(&mut self, cx: &mut GoalContext<'_>, id: u32, st: &mut WormBodyState) {
        // The server link tick discards a body whose father has gone; a
        // missing live id here only means the link changed mid-tick.
        let Some(pred) = cx.host().entity(st.pred_id) else {
            return;
        };
        let Some(me) = cx.host().entity(id) else {
            return;
        };
        let (Some(h), Some(p)) = (me.position(cx.host()), pred.position(cx.host())) else {
            return;
        };
        let dx = p[0] - h[0];
        let dy = p[1] - h[1];
        let dz = p[2] - h[2];
        let d2 = dx * dx + dy * dy + dz * dz;
        let mut check = self.push_sq;
        if st.bodies_t.saturating_sub(1) as i32 >= st.number as i32 {
            check = 0.04;
        }
        if self.phase == 10 {
            let pred_state = worm_bodies().lock().ok().and_then(|map| {
                map.get(&st.pred_id).map(|s| (s.digging, s.kills))
            });
            if let Some((digging, kills)) = pred_state {
                st.digging = digging;
                // EntityAIFollowBodies.java:80-81: kill points travel up the chain.
                st.kills = st.kills.max(kills);
            }
        }
        if d2 <= check {
            return;
        }
        // EntityAIFollowBodies.java:94-104: look at the father, teleport when
        // very far, then add the 0.19 normalized motion delta.
        if d2 > 0.25 {
            cx.look_at(p);
        }
        if d2 > 81.0 {
            push_teleport_signal(
                id,
                [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32],
            );
        }
        let d = d2.sqrt();
        if d > 0.0 {
            push_velocity_vec_signal(id, [dx / d * 0.19, dy / d * 0.19, dz / d * 0.19]);
        }
    }

    fn digging_teleport(&mut self, cx: &mut GoalContext<'_>, id: u32, st: &mut WormBodyState) {
        // getEvolution() is null for the adapted species and Quac; primitives
        // evolve at their per-entity killcount (EntityWymo.java:462-465,
        // EntityZaa.java:402-404, SRPConfig.java:167).
        if st.kills as f64 > self.evolution_need {
            if let Some(to) = self.upgraded {
                push_upgrade_signal(id, to);
                return;
            }
        }
        if self.phase != 10 {
            return;
        }
        if self.dig_cool > 0 {
            self.dig_cool -= 1;
            if self.dig_cool == 3 {
                self.dig_skill = 0;
                st.speed_to = self.movement;
            }
            return;
        }
        let Some(me) = cx.host().entity(id) else {
            return;
        };
        let here = me.position(cx.host()).unwrap_or([0.0; 3]);
        let moving = me
            .velocity(cx.host())
            .map(|v| v[0].abs() > 1e-4 || v[2].abs() > 1e-4)
            .unwrap_or(false);
        if !moving {
            self.check_move = self.check_move.saturating_add(1);
            if self.check_move >= 2 && !st.digging {
                st.speed_to = self.movement;
            }
        }
        if st.digging {
            cx.stop_navigation();
            st.speed_to = 0.0;
            self.dig_ticks += 1;
            if self.dig_ticks > self.body_len as u32 + 2 {
                if st.dig_target != [0; 3] {
                    if let Some(target) = cx.attack_target() {
                        if let Some(tp) = target.entity().position(cx.host()) {
                            st.dig_target = [tp[0].floor() as i32, tp[1].floor() as i32, tp[2].floor() as i32];
                        }
                    }
                    let rx = (cx.random().next_float() * 4.0).floor() as i32 + 1;
                    let rz = (cx.random().next_float() * 4.0).floor() as i32 + 1;
                    let sx = if cx.random().next_float() < 0.5 { -rx } else { rx };
                    let sz = if cx.random().next_float() < 0.5 { -rz } else { rz };
                    push_teleport_signal(
                        id,
                        [
                            st.dig_target[0] + sx,
                            st.dig_target[1],
                            st.dig_target[2] + sz,
                        ],
                    );
                }
                if self.dig_ticks > (self.body_len * 2 + 2) as u32 {
                    self.dig_ticks = 0;
                    self.dig_cool = 5;
                    st.digging = false;
                    st.speed_to = self.movement;
                    st.dig_target = [0; 3];
                }
            }
            return;
        }
        let Some(target) = cx.attack_target() else {
            st.digging = false;
            st.dig_target = [0; 3];
            return;
        };
        if !me.on_ground(cx.host()).unwrap_or(false) {
            return;
        }
        let Some(tp) = target.entity().position(cx.host()) else {
            return;
        };
        let dx = tp[0] - here[0];
        let dz = tp[2] - here[2];
        let d2 = dx * dx + dz * dz;
        let sight = cx
            .host()
            .living(me)
            .and_then(|l| l.has_line_of_sight(cx.host(), target.entity()))
            .unwrap_or(true);
        if (d2 > 196.0 || (!sight && d2 > 49.0)) && self.dig_skill > self.dig_skill_cool {
            self.dig_skill = 0;
            st.digging = true;
            st.dig_target = [tp[0].floor() as i32, tp[1].floor() as i32, tp[2].floor() as i32];
            // ParasiteEventEntity.java:1483-1487: teleportDigging first only
            // applies mining fatigue; the next call does the teleport.
            push_self_effect_signal(id, "minecraft:mining_fatigue", 80, 4);
        }
    }
}
#[derive(Default)]
struct SrpDigGoal {
    ticks: u32,
}
impl Goal for SrpDigGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE
    }
    fn name(&self) -> &'static str {
        "SrpDig"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_player(cx, 9.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 20;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((id, _)) = nearest_player(cx, 9.0) {
            push_goal_signal(GoalSignalKind::Dig, cx.mob().entity().id(), id);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

// Selector intent now writes GoalContext::set_target for the nearest eligible
// target; the other attack intents read the same attack target through goal_target.
#[derive(Default)]
struct SrpTargetGoal {
    ticks: u32,
}
impl Goal for SrpTargetGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::LOOK
    }
    fn name(&self) -> &'static str {
        "SrpTarget"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        goal_target(cx).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 20;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((_, pos)) = goal_target(cx) {
            cx.look_at(pos);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0 && goal_target(cx).is_some()
    }
}

// Climb intent is wired explicitly (table currently has 0 entries). Uses the
// existing GoalContext climb API; no fake pathing/wall-sense beyond it.
#[derive(Default)]
struct SrpClimbGoal {
    ticks: u32,
}
impl Goal for SrpClimbGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::MOVE.union(GoalFlags::JUMP)
    }
    fn name(&self) -> &'static str {
        "SrpClimb"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        cx.is_climbing() || nearest_player(cx, 36.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 20;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        // Stock Horizon has no way to force the climbing flag; the engine
        // already climbs on a climbable block.
        if !cx.is_climbing()
            && let Some((_, pos)) = nearest_player(cx, 36.0)
        {
            cx.look_at(pos);
            let _ = cx.move_to(pos, gp("leap", 0, 1.0));
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

// Breed intent requires two distinct same-kind adults; the server-side drain
// puts both into love. No partner spawn: no reference behavior for it.
#[derive(Default)]
struct SrpBreedGoal {
    ticks: u32,
}
impl Goal for SrpBreedGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::LOOK
    }
    fn name(&self) -> &'static str {
        "SrpBreed"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        nearest_breed_partner(cx, 64.0).is_some()
    }
    fn start(&mut self, _cx: &mut GoalContext<'_>) {
        self.ticks = 20;
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        if let Some((id, pos)) = nearest_breed_partner(cx, 64.0) {
            cx.look_at(pos);
            push_goal_signal(GoalSignalKind::Breed, cx.mob().entity().id(), id);
        }
        self.ticks = self.ticks.saturating_sub(1);
    }
    fn can_continue(&mut self, _cx: &mut GoalContext<'_>) -> bool {
        self.ticks > 0
    }
}

const SRP_INTENT_WIRED: &[&str] = &[
    "Melee", "HurtBy", "Ranged", "Leap", "Flee", "Look", "Wander", "Infect", "Summon", "Dig",
    "Target", "Climb", "Breed", "NexusGrow", "FlightLimit", "Residue", "LeshCombine",
];
const SRP_INTENT_EXCEPTIONS: &[&str] = &[]; // no silent drops; all intents wired

fn srp_intent_name(intent: SrpIntent) -> &'static str {
    match intent {
        SrpIntent::Melee => "Melee",
        SrpIntent::HurtBy => "HurtBy",
        SrpIntent::Ranged => "Ranged",
        SrpIntent::Leap => "Leap",
        SrpIntent::Flee => "Flee",
        SrpIntent::Look => "Look",
        SrpIntent::Wander => "Wander",
        SrpIntent::Infect => "Infect",
        SrpIntent::Summon => "Summon",
        SrpIntent::Dig => "Dig",
        SrpIntent::Target => "Target",
        SrpIntent::Climb => "Climb",
        SrpIntent::Breed => "Breed",
        SrpIntent::NexusGrow => "NexusGrow",
        SrpIntent::FlightLimit => "FlightLimit",
        SrpIntent::Residue => "Residue",
        SrpIntent::LeshCombine => "LeshCombine",
    }
}

fn srp_intent_is_wired(intent: SrpIntent) -> bool {
    SRP_INTENT_WIRED.contains(&srp_intent_name(intent))
}

static LESH_TIMES: OnceLock<Mutex<HashMap<u32, i32>>> = OnceLock::new();

fn lesh_times_map() -> &'static Mutex<HashMap<u32, i32>> {
    LESH_TIMES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// EntityLesh's `noTimes`, 1 for a body that never combined.
fn lesh_times(entity: u32) -> i32 {
    match lesh_times_map().lock() {
        Ok(map) => map.get(&entity).copied().unwrap_or(1),
        Err(_) => 1,
    }
}


/// EntityAILeshCombine / EntityLesh.updateAITasks: two bodies pair only while
/// their combined `times` stays at four or below.
fn lesh_pair_allowed(a: i32, b: i32) -> bool {
    a + b <= 4
}

/// EntityAILeshCombine: every 20 ticks a movingflesh with no target (or a
/// dead one) targets a nearby movingflesh it may merge with. The reference
/// also writes the partner's target; every movingflesh runs this goal, so the
/// partner pairs on its own next tick.
struct SrpLeshCombineGoal;

impl Goal for SrpLeshCombineGoal {
    fn flags(&self) -> GoalFlags {
        GoalFlags::NONE
    }
    fn name(&self) -> &'static str {
        "SrpLeshCombine"
    }
    fn can_use(&mut self, cx: &mut GoalContext<'_>) -> bool {
        match cx.mob().target(cx.host()) {
            None => true,
            Some(target) => !target.alive(cx.host()).unwrap_or(false),
        }
    }
    fn tick(&mut self, cx: &mut GoalContext<'_>) {
        let me = cx.mob().entity();
        if me.tick_count(cx.host()).unwrap_or(0) % 20 != 0 {
            return;
        }
        if let Some(target) = cx.mob().target(cx.host()) {
            if kind_str(cx.host(), target.entity()) == "srp_core:movingflesh"
                && !lesh_pair_allowed(lesh_times(me.id()), lesh_times(target.entity().id()))
            {
                cx.set_target(None);
            }
            return;
        }
        let (Some(pos), Some(level)) = (me.position(cx.host()), me.level(cx.host())) else {
            return;
        };
        let range = cx
            .mob()
            .living()
            .attribute_value(cx.host(), "minecraft:generic.follow_range")
            .unwrap_or(16.0);
        let list = level
            .entities_in(
                cx.host(),
                [pos[0] - range, pos[1] - range, pos[2] - range],
                [pos[0] + range, pos[1] + range, pos[2] + range],
            )
            .unwrap_or_default();
        let me_living = cx.mob().living();
        for ent in list {
            if ent.id() == me.id() || kind_str(cx.host(), ent) != "srp_core:movingflesh" {
                continue;
            }
            if me_living.has_line_of_sight(cx.host(), ent) != Some(true)
                || hurt_attacker(ent.id()).is_some()
            {
                continue;
            }
            let Some(living) = cx.host().living(ent) else {
                continue;
            };
            if !living.alive(cx.host()).unwrap_or(false)
                || !lesh_pair_allowed(lesh_times(ent.id()), lesh_times(me.id()))
            {
                continue;
            }
            cx.set_target(Some(living));
            return;
        }
    }
}

struct SrpGeneratedGoals;
#[mod_api::horizon_part]
impl EntityPart for SrpGeneratedGoals {
    fn register_goals(&self, goals: &mut GoalRegistrar<'_>) {
        let full = goals.mob().id().to_string();
        let key = full.rsplit(':').next().unwrap_or(&full);
        if SRP_BLOCK_LIGHT_ENTITIES.contains(&key) {
            goals.add_goal(7, SrpBlockLightGoal::new());
        }
        if let Some((_, stage)) = SRP_BLOCK_INFEST_GOALS.iter().find(|(id, _)| *id == key) {
            goals.add_goal(
                3,
                SrpBlockInfestGoal {
                    stage: *stage,
                    ticks: 0,
                },
            );
        }
        if let Some((_, rows)) = srp_skill_tables::SRP_SKILLS.iter().find(|(id, _)| *id == key)
        {
            for (priority, cooldown, min, max, need_visual, attack_id, ignore_status) in *rows {
                goals.add_goal(
                    *priority,
                    SrpSkillGoal {
                        cooldown: *cooldown,
                        min_sq: (*min as f64) * (*min as f64),
                        max_sq: (*max as f64) * (*max as f64),
                        need_visual: *need_visual,
                        attack_id: *attack_id,
                        ignore_status: *ignore_status,
                        attack_timer: 0,
                        attacking: 0,
                        finished: false,
                    },
                );
            }
        }
        if key == "sim_human" {
            // EntityInfHuman.java:179: EntityAICircleGroup at priority 4.
            goals.add_goal(4, SrpCircleGroupGoal::default());
        }
        if key == "kirin" {
            // EntityKirin.java:184: EntityAIKirinBlink at priority 2.
            goals.add_goal(2, SrpKirinBlinkGoal::default());
        }
        if swell_kind(key).is_some() {
            // EntityButhol.java:129 / EntityGothol.java:107 / EntityRathol.java:107
            // add EntityAIAttackSwell(this) at priority 2; EntityInfHorse.java:110
            // adds the distance-5 constructor (no MOVE flag).
            let move_flag = key != "sim_horse";
            goals.add_goal(
                2,
                SrpAttackSwellGoal {
                    distance: if key == "sim_horse" { 5.0 } else { 9.0 },
                    move_flag,
                    target: None,
                },
            );
        }
        if let Some((push, movement, _dig_cool, evolution, skill, len, upgraded)) =
            follow_bodies_spec(key)
        {
            // EntityWymo.java:124 / EntityZaa.java:116 / EntityWymoAdapted.java:124 /
            // EntityZaaAdapted.java:116 / EntityQuac.java:152: goal priority 1.
            goals.add_goal(
                1,
                SrpFollowBodiesGoal {
                    push_sq: push * push,
                    movement,
                    evolution_need: evolution,
                    dig_skill_cool: skill,
                    body_len: len,
                    upgraded,
                    phase: 0,
                    dig_cool: 0,
                    dig_ticks: 0,
                    check_move: 0,
                    dig_skill: 0,
                },
            );
        }
        let Some((_, entries)) = SRP_GOAL_TABLE.iter().find(|(id, _)| *id == key) else {
            return;
        };
        for (intent, priority, selector) in *entries {
            match intent {
                SrpIntent::Melee => goals.add_goal(*priority, SrpMeleeGoal::default()),
                SrpIntent::HurtBy => goals.add_goal(*priority, SrpHurtByGoal::default()),
                SrpIntent::Ranged => goals.add_goal(*priority, SrpRangedGoal::default()),
                SrpIntent::Leap => goals.add_goal(*priority, SrpLeapGoal::default()),
                SrpIntent::Flee => goals.add_goal(*priority, SrpFleeGoal::default()),
                SrpIntent::Look => goals.add_goal(*priority, SrpLookGoal::default()),
                SrpIntent::Wander => goals.add_goal(*priority, SrpWanderGoal::default()),
                SrpIntent::Infect => goals.add_goal(*priority, SrpInfectGoal::default()),
                SrpIntent::NexusGrow => goals.add_goal(*priority, SrpNexusGrowGoal::default()),
                SrpIntent::LeshCombine => goals.add_goal(*priority, SrpLeshCombineGoal),
                SrpIntent::Residue => {
                    if let Some((_, range)) =
                        SRP_BLOCK_RESIDUE_RANGES.iter().find(|(id, _)| *id == key)
                    {
                        goals.add_goal(*priority, SrpBlockResidueGoal::new(*range));
                    }
                }
                SrpIntent::FlightLimit => {
                    if let Some((_, _, limit, ceiling)) = SRP_FLIGHT_LIMITS
                        .iter()
                        .find(|(id, p, ..)| *id == key && *p == *priority)
                    {
                        goals.add_goal(
                            *priority,
                            SrpFlightLimitsGoal {
                                limit: *limit,
                                ceiling: *ceiling,
                            },
                        );
                    }
                }
                SrpIntent::Summon => goals.add_goal(*priority, SrpSummonGoal::default()),
                SrpIntent::Dig => goals.add_goal(*priority, SrpDigGoal::default()),
                // Selector shim: attack_target() is read-only in Horizon; never silently drop.
                SrpIntent::Target => goals.add_goal(*priority, SrpTargetGoal::default()),
                // Wired explicitly; recovered table currently has 0 Climb/Breed entries.
                SrpIntent::Climb => goals.add_goal(*priority, SrpClimbGoal::default()),
                SrpIntent::Breed => goals.add_goal(*priority, SrpBreedGoal::default()),
            }
            let _ = selector;
        }
        if let Some((_, cooldown, _, _)) = SRP_AREA_EFFECT_GOALS.iter().find(|(id, ..)| *id == key)
        {
            goals.add_goal(
                3,
                SrpAreaEffectGoal {
                    cooldown: *cooldown,
                    timer: 0,
                },
            );
        }
        // EntityParasiteBase's constructor adds ParasiteFollow to every
        // parasite; GetFollowers is an approximation of the recovered table.
        goals.add_goal(6, SrpParasiteFollowGoal::default());
        if !matches!(
            key,
            k if k.starts_with("beckon") || k.starts_with("dispatcher") || k.starts_with("rooter")
        ) {
            goals.add_goal(6, SrpGetFollowersGoal::default());
        }
    }
}

fn srp_phase_spawn_table(phase: i32) -> &'static [(&'static str, u32, u32, u32, i32)] {
    // (id, weight, min, max, min_phase_field_unused) — reference SPAWN-SPEC per-phase lists.
    const P0: &[(&str, u32, u32, u32, i32)] = &[("srp_core:buglin", 30, 2, 6, 0)];
    const P1: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:buglin", 30, 2, 6, 0),
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:carrier_light", 1, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P2: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:buglin", 30, 2, 6, 0),
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:carrier_light", 2, 1, 1, 0),
        ("srp_core:carrier_heavy", 1, 1, 1, 0),
        ("srp_core:sim_squid", 15, 1, 2, 0),
        ("srp_core:sim_bigspider", 25, 3, 5, 0),
        ("srp_core:sim_human", 25, 3, 5, 0),
        ("srp_core:sim_cow", 25, 3, 5, 0),
        ("srp_core:sim_sheep", 25, 3, 5, 0),
        ("srp_core:sim_wolf", 25, 3, 5, 0),
        ("srp_core:sim_pig", 25, 3, 5, 0),
        ("srp_core:sim_villager", 25, 3, 5, 0),
        ("srp_core:sim_adventurer", 25, 3, 5, 0),
        ("srp_core:sim_horse", 25, 3, 5, 0),
        ("srp_core:sim_bear", 25, 3, 5, 0),
        ("srp_core:sim_enderman", 1, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P3: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:carrier_flying", 15, 1, 2, 0),
        ("srp_core:carrier_light", 5, 1, 2, 0),
        ("srp_core:carrier_heavy", 2, 1, 1, 0),
        ("srp_core:sim_squid", 15, 1, 2, 0),
        ("srp_core:sim_bigspider", 25, 3, 5, 0),
        ("srp_core:sim_human", 25, 3, 5, 0),
        ("srp_core:sim_cow", 25, 3, 5, 0),
        ("srp_core:sim_sheep", 25, 3, 5, 0),
        ("srp_core:sim_wolf", 25, 3, 5, 0),
        ("srp_core:sim_pig", 25, 3, 5, 0),
        ("srp_core:sim_villager", 25, 3, 5, 0),
        ("srp_core:sim_adventurer", 25, 3, 5, 0),
        ("srp_core:sim_horse", 25, 3, 5, 0),
        ("srp_core:sim_bear", 25, 3, 5, 0),
        ("srp_core:sim_enderman", 1, 1, 1, 0),
        ("srp_core:host", 5, 1, 2, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P4: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:carrier_flying", 15, 1, 2, 0),
        ("srp_core:carrier_light", 5, 1, 2, 0),
        ("srp_core:carrier_heavy", 2, 1, 1, 0),
        ("srp_core:sim_squid", 15, 1, 2, 0),
        ("srp_core:sim_bigspider", 25, 3, 5, 0),
        ("srp_core:sim_human", 25, 3, 5, 0),
        ("srp_core:sim_cow", 25, 3, 5, 0),
        ("srp_core:sim_sheep", 25, 3, 5, 0),
        ("srp_core:sim_wolf", 25, 3, 5, 0),
        ("srp_core:sim_pig", 25, 3, 5, 0),
        ("srp_core:sim_villager", 25, 3, 5, 0),
        ("srp_core:sim_adventurer", 25, 3, 5, 0),
        ("srp_core:sim_horse", 25, 3, 5, 0),
        ("srp_core:sim_bear", 25, 3, 5, 0),
        ("srp_core:sim_enderman", 1, 1, 1, 0),
        ("srp_core:host", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P5: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:sim_squid", 15, 1, 2, 0),
        ("srp_core:sim_bigspider", 25, 3, 5, 0),
        ("srp_core:sim_human", 25, 3, 5, 0),
        ("srp_core:sim_cow", 25, 3, 5, 0),
        ("srp_core:sim_sheep", 25, 3, 5, 0),
        ("srp_core:sim_wolf", 25, 3, 5, 0),
        ("srp_core:sim_pig", 25, 3, 5, 0),
        ("srp_core:sim_villager", 25, 3, 5, 0),
        ("srp_core:sim_adventurer", 25, 3, 5, 0),
        ("srp_core:sim_horse", 25, 3, 5, 0),
        ("srp_core:sim_bear", 25, 3, 5, 0),
        ("srp_core:sim_enderman", 1, 1, 1, 0),
        ("srp_core:host", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:crux", 5, 1, 2, 0),
        ("srp_core:dredge", 5, 1, 2, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P6: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:sim_squid", 15, 1, 2, 0),
        ("srp_core:sim_bigspider", 25, 3, 5, 0),
        ("srp_core:sim_human", 25, 3, 5, 0),
        ("srp_core:sim_cow", 25, 3, 5, 0),
        ("srp_core:sim_sheep", 25, 3, 5, 0),
        ("srp_core:sim_wolf", 25, 3, 5, 0),
        ("srp_core:sim_pig", 25, 3, 5, 0),
        ("srp_core:sim_villager", 25, 3, 5, 0),
        ("srp_core:sim_adventurer", 25, 3, 5, 0),
        ("srp_core:sim_horse", 25, 3, 5, 0),
        ("srp_core:sim_bear", 25, 3, 5, 0),
        ("srp_core:sim_enderman", 1, 1, 1, 0),
        ("srp_core:host", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:crux", 5, 1, 2, 0),
        ("srp_core:dredge", 5, 1, 2, 0),
        ("srp_core:abo_bodies", 5, 1, 2, 0),
        ("srp_core:mangler", 30, 3, 6, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P7: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:rupter", 30, 3, 6, 0),
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:sim_bigspider", 25, 3, 5, 0),
        ("srp_core:sim_human", 25, 3, 5, 0),
        ("srp_core:sim_cow", 25, 3, 5, 0),
        ("srp_core:sim_sheep", 25, 3, 5, 0),
        ("srp_core:sim_wolf", 25, 3, 5, 0),
        ("srp_core:sim_pig", 25, 3, 5, 0),
        ("srp_core:sim_villager", 25, 3, 5, 0),
        ("srp_core:sim_horse", 25, 3, 5, 0),
        ("srp_core:sim_bear", 25, 3, 5, 0),
        ("srp_core:sim_enderman", 1, 1, 1, 0),
        ("srp_core:host", 5, 1, 2, 0),
        ("srp_core:hostii", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:crux", 5, 1, 2, 0),
        ("srp_core:dredge", 5, 1, 2, 0),
        ("srp_core:airscrew", 5, 1, 2, 0),
        ("srp_core:abo_bodies", 5, 1, 2, 0),
        ("srp_core:mangler", 30, 3, 6, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P8: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:fer_human", 25, 4, 5, 0),
        ("srp_core:fer_cow", 25, 3, 6, 0),
        ("srp_core:fer_sheep", 25, 4, 5, 0),
        ("srp_core:fer_wolf", 25, 3, 6, 0),
        ("srp_core:fer_pig", 25, 3, 5, 0),
        ("srp_core:fer_villager", 25, 3, 5, 0),
        ("srp_core:fer_horse", 25, 3, 5, 0),
        ("srp_core:fer_enderman", 25, 3, 5, 0),
        ("srp_core:hostii", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:crux", 5, 1, 2, 0),
        ("srp_core:dredge", 5, 1, 2, 0),
        ("srp_core:airscrew", 5, 1, 2, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:abo_bodies", 5, 1, 2, 0),
        ("srp_core:mangler", 30, 3, 6, 0),
        ("srp_core:bomber_light", 5, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P9: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:fer_human", 25, 4, 5, 0),
        ("srp_core:fer_cow", 25, 3, 6, 0),
        ("srp_core:fer_sheep", 25, 4, 5, 0),
        ("srp_core:fer_wolf", 25, 3, 6, 0),
        ("srp_core:fer_pig", 25, 3, 5, 0),
        ("srp_core:fer_villager", 25, 3, 5, 0),
        ("srp_core:fer_horse", 25, 3, 5, 0),
        ("srp_core:fer_enderman", 25, 3, 5, 0),
        ("srp_core:sim_dragone", 1, 1, 1, 0),
        ("srp_core:hostii", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:crux", 5, 1, 2, 0),
        ("srp_core:dredge", 5, 1, 2, 0),
        ("srp_core:airscrew", 5, 1, 2, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:abo_bodies", 5, 1, 2, 0),
        ("srp_core:mangler", 30, 3, 6, 0),
        ("srp_core:bomber_light", 5, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:architect", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 5, 1, 2, 0),
        ("srp_core:wraith", 5, 1, 2, 0),
        ("srp_core:bogle", 5, 1, 2, 0),
        ("srp_core:haunter", 5, 1, 2, 0),
        ("srp_core:carrier_colony", 5, 1, 2, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    const P10: &[(&str, u32, u32, u32, i32)] = &[
        ("srp_core:lice", 20, 1, 4, 0),
        ("srp_core:fer_human", 25, 4, 5, 0),
        ("srp_core:fer_cow", 25, 3, 6, 0),
        ("srp_core:fer_sheep", 25, 4, 5, 0),
        ("srp_core:fer_wolf", 25, 3, 6, 0),
        ("srp_core:fer_pig", 25, 3, 5, 0),
        ("srp_core:fer_villager", 25, 3, 5, 0),
        ("srp_core:fer_horse", 25, 3, 5, 0),
        ("srp_core:fer_enderman", 25, 3, 5, 0),
        ("srp_core:sim_dragone", 1, 1, 1, 0),
        ("srp_core:hostii", 5, 1, 2, 0),
        ("srp_core:heed", 5, 1, 2, 0),
        ("srp_core:crux", 5, 1, 2, 0),
        ("srp_core:dredge", 5, 1, 2, 0),
        ("srp_core:airscrew", 5, 1, 2, 0),
        ("srp_core:mar_human", 1, 1, 1, 0),
        ("srp_core:mar_cow", 1, 1, 1, 0),
        ("srp_core:mar_sheep", 1, 1, 1, 0),
        ("srp_core:mar_villager", 1, 1, 1, 0),
        ("srp_core:mar_bear", 1, 1, 1, 0),
        ("srp_core:mar_enderman", 1, 1, 1, 0),
        ("srp_core:abo_bodies", 5, 1, 2, 0),
        ("srp_core:mangler", 30, 3, 6, 0),
        ("srp_core:bomber_light", 5, 1, 1, 0),
        ("srp_core:worker", 5, 1, 1, 0),
        ("srp_core:bomber_heavy", 1, 1, 1, 0),
        ("srp_core:wraith", 1, 1, 1, 0),
        ("srp_core:bogle", 1, 1, 1, 0),
        ("srp_core:haunter", 1, 1, 1, 0),
        ("srp_core:carrier_colony", 1, 1, 1, 0),
        ("srp_core:kirin", 1, 1, 1, 0),
        ("srp_core:draconite", 1, 1, 1, 0),
    ];
    match phase {
        i32::MIN..=0 => P0,
        1 => P1,
        2 => P2,
        3 => P3,
        4 => P4,
        5 => P5,
        6 => P6,
        7 => P7,
        8 => P8,
        9 => P9,
        _ => P10,
    }
}

fn srp_spawn_cap(player_count: usize) -> usize {
    20 + 5 * player_count
}

fn srp_count_near_players(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    player_ids: &[u32],
) -> Option<usize> {
    let mut seen: std::collections::HashSet<u32> = std::collections::HashSet::new();
    let mut any_ok = false;
    let mut total_seen = 0usize;
    let mut samples: Vec<String> = Vec::new();
    for &pid in player_ids {
        let Some(ent) = host.entity(pid) else {
            continue;
        };
        let Some(pos) = ent.position(host as &dyn Host) else {
            continue;
        };
        let r = 128.0;
        let list = level.entities_in(
            host as &dyn Host,
            [pos[0] - r, pos[1] - 96.0, pos[2] - r],
            [pos[0] + r, pos[1] + 96.0, pos[2] + r],
        );
        let Some(list) = list else {
            continue;
        };
        any_ok = true;
        total_seen += list.len();
        for e in list {
            let kind = kind_str(host as &dyn Host, e);
            if kind.starts_with("srp_core:") {
                seen.insert(e.id());
            }
            if samples.len() < 12 && kind != "minecraft:player" {
                samples.push(format!("#{}={}", e.id(), kind));
            }
        }
    }
    if any_ok {
        eprintln!(
            "SRP: phase_spawn pop_scan srp={} total_entities={} players={} sample=[{}]",
            seen.len(),
            total_seen,
            player_ids.len(),
            samples.join(", ")
        );
        Some(seen.len())
    } else {
        None
    }
}

fn srp_is_dark_enough(host: &dyn Host, level: mod_api::LevelRef, at: [f64; 3]) -> bool {
    // Reference: natural monster spawns require darkness (Spawning:1207).
    // Horizon mod API has no block/sky light query; documented approximation:
    // allow underground (y < 50) OR night time window. Never daylight surface.
    if at[1] < 50.0 {
        return true;
    }
    let day_time = level.day_time(host).unwrap_or(0);
    let tod = ((day_time % 24000) + 24000) % 24000;
    tod >= 13188 && tod <= 22812
}

/// `/summon` places a mob's feet at the given y. A player's `position()` is
/// their own feet, not the ground 6..45 blocks away, so spawning at that y can
/// leave a mob embedded in a hill or hanging in the air until gravity settles.
/// Snap to the first solid block below the requested y, falling back to the
/// caller's y when no block is loaded.
fn srp_ground_y(host: &mut dyn ServerHost, dim: &str, x: f64, z: f64, from_y: f64) -> f64 {
    let bx = x.floor() as i32;
    let bz = z.floor() as i32;
    let start = from_y.floor() as i32 + 1;
    for dy in 0..24 {
        let y = start - dy;
        if y < -64 {
            break;
        }
        if let Some(state) = host.read_block_state(dim, [bx, y, bz]) {
            if let Some(name) = host.block_state_string(state) {
                if name != "minecraft:air"
                    && name != "minecraft:cave_air"
                    && name != "minecraft:void_air"
                {
                    return (y + 1) as f64;
                }
            }
        }
    }
    from_y
}

fn srp_phase_spawn_tick(host: &mut dyn ServerHost, phase: i32, tick: u64) {
    if phase < 0 {
        // Phase -1 has its own spawn list (SRPSpawning.java:328-330) which the
        // port has not landed; the port table maps <= 0 to the phase-0 list.
        return;
    }
    let players = host.players().server_players();
    if players.is_empty() {
        return;
    }
    let Some(level) = host.level("minecraft:overworld") else {
        return;
    };
    let cap = srp_spawn_cap(players.len());
    let player_ids: Vec<u32> = players.iter().map(|p| p.entity().id()).collect();
    let pop = match srp_count_near_players(host, level, &player_ids) {
        Some(n) => n,
        None => {
            static LOGGED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
            LOGGED.get_or_init(|| eprintln!("SRP: phase_spawn skipped: entity count query failed (no player position/entity) tick={tick}"));
            return;
        }
    };
    if pop >= cap {
        eprintln!("SRP: phase_spawn skipped: at cap pop={pop} cap={cap} phase={phase} tick={tick}");
        return;
    }
    // One group per evaluation per player: pick one player deterministically.
    let pidx = ((tick / 200) as usize) % players.len();
    let p = players[pidx];
    let pid = p.entity().id();
    let Some(ent) = host.entity(pid) else {
        return;
    };
    let Some(pos) = ent.position(host as &dyn Host) else {
        return;
    };
    let table = srp_phase_spawn_table(phase);
    let eligible: Vec<(&str, u32, u32, u32)> = table
        .iter()
        .filter(|e| e.4 <= phase)
        .map(|e| (e.0, e.1, e.2, e.3))
        .collect();
    if eligible.is_empty() {
        return;
    }
    let total: u32 = eligible.iter().map(|e| e.1).sum();
    let mut roll =
        (tick.wrapping_mul(1103515245).wrapping_add(pid as u64) % (total.max(1) as u64)) as u32;
    let mut chosen = eligible[0];
    for e in &eligible {
        if roll < e.1 {
            chosen = *e;
            break;
        }
        roll -= e.1;
    }
    let (id, _w, minc, maxc) = chosen;
    let want = minc + ((tick / 200) as u32 % (maxc - minc + 1));
    let remaining = cap.saturating_sub(pop) as u32;
    let count = want.min(remaining);
    if count == 0 {
        return;
    }
    let dim = "minecraft:overworld";
    let mut spawned = 0u32;
    for i in 0..count {
        let angle = ((tick as f64) * 0.37) + (i as f64) * 1.3 + (pidx as f64) * 0.9;
        let dist = 24.0 + (((tick / 200 + i as u64) % 8) as f64) * 3.0; // 24..45 blocks
        let x = pos[0] + angle.cos() * dist;
        let z = pos[2] + angle.sin() * dist;
        let y = srp_ground_y(host, dim, x, z, pos[1]);
        let at = [x, y, z];
        // SRPWorldParasiteSpawner.java:346-453: with EIVs present, spawn only
        // inside an origin (or colony/heart) envelope.
        if !origin_spawn_allowed(dim, at, phase) {
            continue;
        }
        if !srp_is_dark_enough(host as &dyn Host, level, at) {
            continue;
        }
        let ok = host
            .summon(
                dim,
                &format!("srp_core:{}", id.strip_prefix("srp_core:").unwrap_or(id)),
                at,
                Compound::new(),
            )
            .is_some()
            || host.summon(dim, id, at, Compound::new()).is_some();
        if ok {
            spawned += 1;
        }
    }
    if spawned > 0 {
        eprintln!("SRP: phase_spawn phase={} id={} count={} pop_before={} cap={} near=({:.1},{:.1},{:.1}) tick={}", phase, id, spawned, pop, cap, pos[0], pos[1], pos[2], tick);
    } else {
        eprintln!("SRP: phase_spawn skipped: no dark positions phase={} id={} pop={} cap={} near=({:.1},{:.1},{:.1}) tick={}", phase, id, pop, cap, pos[0], pos[1], pos[2], tick);
    }
}
#[derive(Debug)]
struct SrpTemplatePiece {
    id: String,
    origin: [i32; 3],
    rot: u32,
    min: [i32; 3],
    max: [i32; 3],
}

impl mod_api::StructurePiece for SrpTemplatePiece {
    fn bounding_box(&self) -> mod_api::BoundingBox {
        mod_api::BoundingBox::new(self.min, self.max)
    }
    fn post_process(
        &self,
        context: &mut dyn mod_api::PieceContext,
    ) -> Result<(), mod_api::StructureError> {
        let Some(def) = find_structure(&self.id) else {
            return Err(mod_api::StructureError(format!(
                "unknown SRP structure {}",
                self.id
            )));
        };
        let rot = self.rot % 4;
        let palette = def.palettes[rot as usize];
        for &(x, y, z, state) in def.blocks {
            let rel = structure_rotation_pos(def.size, x, y, z, rot);
            let pos = [
                self.origin[0] + rel[0],
                self.origin[1] + rel[1],
                self.origin[2] + rel[2],
            ];
            let name = palette[state as usize];
            if name.is_empty() {
                continue;
            }
            let Some(key) = mod_api::__private::block_key(name) else {
                continue;
            };
            let block = context.state(key);
            context.set_block(pos, block);
        }
        Ok(())
    }
    fn add_additional_save_data(&self, tag: &mut mod_api::Compound) {
        use mod_api::Tag;
        tag.insert("id".into(), Tag::String(self.id.as_str().into()));
        tag.insert("origin".into(), Tag::IntArray(self.origin.to_vec()));
        tag.insert("rot".into(), Tag::Int(self.rot as i32));
        tag.insert("min".into(), Tag::IntArray(self.min.to_vec()));
        tag.insert("max".into(), Tag::IntArray(self.max.to_vec()));
    }
}

struct SrpTemplateStructureType {
    id: &'static str,
}

fn srp_saved_text(tag: &mod_api::Compound, key: &str) -> Result<String, mod_api::StructureError> {
    match tag.get(&key.into()) {
        Some(mod_api::Tag::String(value)) => value
            .to_string()
            .map_err(|e| mod_api::StructureError(e.to_string())),
        _ => Err(mod_api::StructureError(format!(
            "missing or invalid saved {key}"
        ))),
    }
}
fn srp_saved_pos(tag: &mod_api::Compound, key: &str) -> Result<[i32; 3], mod_api::StructureError> {
    match tag.get(&key.into()) {
        Some(mod_api::Tag::IntArray(values)) if values.len() == 3 => {
            Ok([values[0], values[1], values[2]])
        }
        _ => Err(mod_api::StructureError(format!(
            "missing or invalid saved {key}"
        ))),
    }
}

impl mod_api::StructureType for SrpTemplateStructureType {
    fn find_generation_point(
        &self,
        context: &mut dyn mod_api::GenerationContext,
    ) -> Option<mod_api::FoundStructure> {
        let def = find_structure(self.id)?;
        let chunk = context.chunk();
        // Deterministic, very sparse placement (~1 per 8192 chunks per structure type).
        let mut h = (chunk.x as i64 as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
            ^ (chunk.z as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        for b in self.id.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x1000_0000_01B3); // FNV-1a step
        }
        if h % 8192 != 0 {
            return None;
        }
        let x = chunk.x * 16 + ((h >> 16) as i32 & 15);
        let z = chunk.z * 16 + ((h >> 20) as i32 & 15);
        let y = context.base_height(x, z, mod_api::HeightmapType::WorldSurfaceWg);
        if y < context.sea_level() - 2 {
            return None;
        }
        let origin = [x - def.size[0] / 2, y, z - def.size[2] / 2];
        let rot = ((h >> 8) % 4) as u32;
        let max = [
            origin[0] + def.size[0],
            origin[1] + def.size[1],
            origin[2] + def.size[2],
        ];
        Some(mod_api::FoundStructure {
            position: origin,
            pieces: vec![std::sync::Arc::new(SrpTemplatePiece {
                id: def.id.to_string(),
                origin,
                rot,
                min: origin,
                max,
            })],
        })
    }
    fn load_piece(
        &self,
        _metadata: &dyn mod_api::BlockMetadata,
        tag: &mod_api::Compound,
    ) -> Result<std::sync::Arc<dyn mod_api::StructurePiece>, mod_api::StructureError> {
        let id = srp_saved_text(tag, "id")?;
        let origin = srp_saved_pos(tag, "origin")?;
        let rot = match tag.get(&"rot".into()) {
            Some(mod_api::Tag::Int(v)) => *v as u32,
            _ => {
                return Err(mod_api::StructureError(
                    "missing or invalid saved rot".into(),
                ))
            }
        };
        let min = srp_saved_pos(tag, "min")?;
        let max = srp_saved_pos(tag, "max")?;
        Ok(std::sync::Arc::new(SrpTemplatePiece {
            id,
            origin,
            rot,
            min,
            max,
        }))
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        eprintln!("SRP: register called");
        eprintln!(
            "SRP: intents wired={}/13 target_wired={} exceptions={} (no silent drops)",
            SRP_INTENT_WIRED.len(),
            srp_intent_is_wired(SrpIntent::Target),
            SRP_INTENT_EXCEPTIONS.len(),
        );
        let _ = SMOKE_KEY.set(r.particle_key("minecraft:smoke"));
        let _ = DUST_KEY.set(r.particle_key("minecraft:dust"));
        let _ = PORTAL_KEY.set(r.particle_key("minecraft:portal"));
        let _ = FLAME_KEY.set(r.particle_key("minecraft:flame"));
        // 1.12 "spell" particles map to 26.3's minecraft:effect. minecraft:spell is a
        // datapack registry id in this engine and aborts content loading when used here.
        let _ = SPELL_KEY.set(r.particle_key("minecraft:effect"));
        let _ = COTH_KEY.set(r.effect_key("srp_core:coth"));
        let _ = VIRAL_KEY.set(r.effect_key("srp_core:viral"));
        r.register_crafting_recipe_serializer("srp_core:recovered_recipe", RecoveredRecipe);
        // Reference armor reaches 100 and knockback resistance 2.0; vanilla bounds
        // are narrower. Widen before entity attribute rows resolve.
        let _ = r.widen_attribute_bounds("minecraft:armor", 0.0, 100.0);
        let _ = r.widen_attribute_bounds("minecraft:knockback_resistance", 0.0, 2.0);
        let _ = r.widen_attribute_bounds("minecraft:follow_range", 0.0, 128.0);
        // Engine worldgen structure registration API: register SRP structure templates as structure types.
        // Generation is phase/mod-driven (find_generation_point returns None); piece save/load is wired.
        for def in srp_structures::SRP_STRUCTURES {
            let name = def.id.rsplit(':').next().unwrap_or(def.id);
            r.register_structure_type(name, SrpTemplateStructureType { id: def.id });
        }

        // Register SRP parasite biomes as climate regions so they generate in the overworld.
        // Biome definitions are shipped as data/srp_core/worldgen/biome/<name>.json.
        for (
            name,
            weight,
            temperature,
            humidity,
            continentalness,
            erosion,
            depth,
            weirdness,
            offset,
        ) in [
            (
                "biomeparasite_harlequin",
                2u32,
                (-0.15f32, 0.15f32),
                (-0.1f32, 0.2f32),
                (0.1f32, 0.4f32),
                (-0.3f32, 0.0f32),
                (0.0f32, 0.2f32),
                (-0.2f32, 0.1f32),
                0.05f32,
            ),
            (
                "biomeparasite_shrouded",
                2u32,
                (-0.1f32, 0.2f32),
                (0.1f32, 0.4f32),
                (0.0f32, 0.3f32),
                (-0.2f32, 0.1f32),
                (0.0f32, 0.2f32),
                (0.1f32, 0.4f32),
                0.05f32,
            ),
            (
                "world_biome_01",
                1u32,
                (-0.3f32, 0.0f32),
                (-0.2f32, 0.1f32),
                (0.2f32, 0.5f32),
                (-0.5f32, -0.1f32),
                (0.0f32, 0.2f32),
                (-0.5f32, -0.2f32),
                0.06f32,
            ),
            (
                "world_biome_02",
                1u32,
                (0.0f32, 0.3f32),
                (0.2f32, 0.5f32),
                (-0.1f32, 0.2f32),
                (-0.1f32, 0.2f32),
                (0.0f32, 0.2f32),
                (0.2f32, 0.5f32),
                0.06f32,
            ),
            (
                "world_biome_03",
                1u32,
                (-0.4f32, -0.1f32),
                (0.3f32, 0.6f32),
                (0.1f32, 0.4f32),
                (-0.4f32, -0.1f32),
                (0.0f32, 0.2f32),
                (0.4f32, 0.7f32),
                0.06f32,
            ),
            (
                "world_biome_04",
                1u32,
                (0.1f32, 0.4f32),
                (-0.3f32, 0.0f32),
                (0.3f32, 0.6f32),
                (0.0f32, 0.3f32),
                (0.0f32, 0.2f32),
                (-0.7f32, -0.4f32),
                0.06f32,
            ),
        ] {
            let biome_id = format!("srp_core:{name}");
            let point = mod_api::BiomePoint {
                biome: biome_id.clone(),
                temperature,
                humidity,
                continentalness,
                erosion,
                depth,
                weirdness,
                offset,
            };
            let region =
                mod_api::BiomeRegion::new("minecraft:overworld".to_string(), weight, vec![point]);
            if let Err(err) = r.declare_biome_region(name, region) {
                eprintln!("SRP: biome region {name} declaration failed: {err:?}");
            }
        }
        for (path, template, hp, dmg, speed, width, height) in SRP_DECLARED {
            let category = srp_spawn_category(path);
            match r.declare_general_entity(
                path,
                category,
                *width,
                *height,
                GeneralSavePolicy::NoSave,
                true,
                8,
                3,
                1,
                &[],
            ) {
                Ok(_) => {
                    DECL_OK.fetch_add(1, Ordering::Relaxed);
                }
                Err(_) => {
                    DECL_ERR.fetch_add(1, Ordering::Relaxed);
                }
            }
            let (armor, knockback, follow) = srp_attributes::SRP_EXTRA_ATTRS
                .iter()
                .find(|(id, _, _, _)| *id == *path)
                .map(|(_, a, k, f)| (*a, *k, *f))
                .unwrap_or((0.0, 0.0, 32.0));
            if let Err(err) = r.declare_entity_attributes(
                path,
                template,
                vec![
                    ("minecraft:max_health".to_string(), *hp),
                    ("minecraft:attack_damage".to_string(), *dmg),
                    ("minecraft:movement_speed".to_string(), *speed),
                    ("minecraft:armor".to_string(), armor),
                    ("minecraft:knockback_resistance".to_string(), knockback),
                    ("minecraft:follow_range".to_string(), follow),
                ],
            ) {
                if let Ok(mut failed) = ATTR_FAILS.get_or_init(|| Mutex::new(HashSet::new())).lock()
                {
                    let _ = failed.insert((*path).to_string());
                }
                eprintln!("SRP: attributes refused for {path}: {err:?}");
            }
            // Spawn placement: on-ground, dark-monster rule, overworld.
            let _ = r.declare_spawn_placement(
                path,
                mod_api::SpawnPlacementRule {
                    placement: mod_api::SpawnPlacementType::OnGround,
                    heightmap: mod_api::Heightmap::MotionBlockingNoLeaves,
                    spawnable_on: None,
                    light: mod_api::SpawnLight::Dark,
                    biome_tag: Some("minecraft:is_overworld".to_string()),
                },
            );
            let full = format!("srp_core:{path}");
            r.entity_part(&full, SrpGeneratedGoals);
            if let Some(rec) = SRP_UNRECOVERED.iter().find(|r| r.id == *path) {
                eprintln!(
                    "SRP: unrecovered_goal id={} kind={:?} action=no_mob_goals note=\"{}\"",
                    rec.id, rec.kind, rec.note
                );
            }
        }

        // Natural spawns are driven by the mod tick spawner: the engine data-pack
        // biome modifier cannot resolve mod entity types before they are admitted
        // (gtd=0), so a biome modifier is intentionally not registered.
        let (mut projectile, mut needs_decomp, mut ambiguous) = (0usize, 0usize, 0usize);
        for rec in SRP_UNRECOVERED {
            match rec.kind {
                UnrecoveredKind::ProjectileNoGoals => projectile += 1,
                UnrecoveredKind::MobNeedsDecomp | UnrecoveredKind::ReferenceOnlyNeedsDecomp => {
                    needs_decomp += 1
                }
                UnrecoveredKind::AmbiguousNeedsDecision => ambiguous += 1,
            }
        }
        eprintln!(
            "SRP: unrecovered_goal_summary total={} projectile={} needs_decomp={} ambiguous={}",
            SRP_UNRECOVERED.len(),
            projectile,
            needs_decomp,
            ambiguous
        );
    }

    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        // Track Nexus on join, disk-loaded or fresh; their per-tick behaviors
        // (tick_nexus) must keep running across a reload. The entity age is not
        // exposed by the mod API, so a loaded Nexus restarts its age at 0 and
        // its SIV age gates (1200 ticks) run from the reload (exception).
        if is_nexus_kind_name(event.kind) {
            track_nexus(event.entity, event.kind);
        }
        if event.kind.starts_with("srp_core:") {
            load_adaptation(host, event.entity);
        }
        if !event.loaded_from_disk {
            worm_on_join(host, event.entity, event.kind, event.dimension, event.pos);
        }
        if !event.loaded_from_disk {
            if let Some((adv, criterion)) = advancement_for_nexus_join(event.kind) {
                for p in players_within(host, event.pos, 256.0) {
                    grant_advancement(host, p, adv, criterion);
                }
            }
        }
        if !event.loaded_from_disk && is_nexus_siv(event.kind) {
            start_nexus_bar(host, event.entity, event.kind);
        }
        // Spawn-time COTH (SRPEventHandlerBus.java:1157-1159). finalize_spawn
        // cannot add an effect to an UnspawnedMobRef, so the fresh-join point
        // is used: loaded_from_disk == false is a newly added entity, and only
        // living, non-player, non-parasite kinds take it.
        if event.loaded_from_disk
            || event.kind == "minecraft:player"
            || event.kind.starts_with("srp_core:")
        {
            return Flow::Continue;
        }
        let Some(entity) = host.entity(event.entity) else {
            return Flow::Continue;
        };
        if host.living(entity).is_none() {
            return Flow::Continue;
        }
        // SRPEventHandlerBus.java:1169-1177: COTH immunity tag on join.
        let holder = Holder::Entity(event.entity);
        if COTH_KEY_ATTACH.get(&mut *host, holder).is_err() {
            let key = if coth_immune(&event.kind) { 0 } else { 1 };
            let _ = COTH_KEY_ATTACH.set(&mut *host, holder, key);
        }
        let pos = [
            event.pos[0].floor() as i32,
            event.pos[1].floor() as i32,
            event.pos[2].floor() as i32,
        ];
        let in_range = match node_positions().lock() {
            Ok(nodes) => nearest_node_index(&nodes, event.dimension, pos, false).is_some(),
            Err(e) => nearest_node_index(&e.into_inner(), event.dimension, pos, false).is_some(),
        };
        if !in_range {
            return Flow::Continue;
        }
        // SRPConfigSystems.cothActive has no port config; COTH is
        // unconditional in the port.
        apply_effect(host, entity, "srp_core:coth", 3600, 0);
        Flow::Continue
    }

    fn finalize_spawn(&self, host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        let Some(prof) = profile_for(event.kind) else {
            return Flow::Continue;
        };
        let day = overworld_day(host);
        let phase = phase_from_day(day);
        let key = event.kind.rsplit(':').next().unwrap_or(event.kind);
        let unrecovered = match SRP_UNRECOVERED.iter().find(|r| r.id == key).map(|r| r.kind) {
            Some(UnrecoveredKind::ProjectileNoGoals) => "ProjectileNoGoals",
            Some(UnrecoveredKind::MobNeedsDecomp) => "MobNeedsDecomp",
            Some(UnrecoveredKind::ReferenceOnlyNeedsDecomp) => "ReferenceOnlyNeedsDecomp",
            Some(UnrecoveredKind::AmbiguousNeedsDecision) => "AmbiguousNeedsDecision",
            None => "none",
        };
        eprintln!(
            "SRP: spawn_class id={} key={} profile=present day={} phase={} unrecovered={}",
            event.kind, key, day, phase, unrecovered
        );
        let chance = (prof.base_chance + prof.per_phase * phase as u32).min(95);
        let roll = stable_pct(
            event.kind,
            [event.pos[0].to_bits(), event.pos[2].to_bits(), day as u64],
        );
        if roll < chance {
            apply_stand_in(event, phase, prof);
        } else if phase >= 3 {
            if attributes_ok(event.kind) {
                if let Some(attr) = id("minecraft:max_health") {
                    if let Err(err) =
                        event
                            .edits
                            .set_attribute_base(event.mob, &attr, 24.0 + phase as f64)
                    {
                        note_edit_fail(&format!("hardened hp on {}: {err:?}", event.kind));
                    }
                }
            }
            if let Err(err) = event.edits.add_tag(event.mob, "srp_hardened") {
                note_edit_fail(&format!("tag srp_hardened: {err:?}"));
            }
        }
        Flow::Continue
    }

    /// PotionCOTH.func_76394_a: records each holder's per-tick state for the
    /// COTH pass (the hook cannot spawn, convert or re-apply effects).
    fn apply_effect_tick(
        &self,
        _host: &dyn mod_api::Host,
        event: &mut mod_api::ApplyEffectTickEvent<'_>,
    ) {
        let Some(coth_key) = COTH_KEY.get().copied() else {
            return;
        };
        if event.effect != coth_key {
            return;
        }
        let Ok(mut map) = coth_watch().lock() else {
            return;
        };
        let id = event.holder.id();
        let entry = map.entry(id).or_insert_with(|| CothWatch {
            ticks: 0,
            last_seen: 0,
            health: event.health,
            max_health: event.max_health,
            is_player: event.entity.is_none(),
            dimension: event.dimension.to_string(),
        });
        entry.ticks += 1;
        entry.last_seen = TICK.load(Ordering::Relaxed);
        entry.health = event.health;
        entry.max_health = event.max_health;
        entry.is_player = event.entity.is_none();
        entry.dimension = event.dimension.to_string();
    }

    fn server_tick(&self, host: &mut dyn ServerHost, e: &mut ServerTickEvent<'_>) {
        if !matches!(e.phase, ServerTickPhase::ServerTickStart { .. }) {
            return;
        }
        load_state();
        decay_attack_cooldowns();
        let tick = TICK.fetch_add(1, Ordering::Relaxed) + 1;
        if tick % 6000 == 0 {
            save_state();
        }
        // Swell runs first so a queued death burst continues from this tick's step.
        swell_tick(host);
        drain_goal_signals(host);
        worm_chain_tick(host, tick);
        let Some(level) = host.level("minecraft:overworld") else {
            return;
        };
        let day = (level.day_time(host as &dyn Host).unwrap_or(0) / 24000).max(0);
        natural_tick(host, level, tick);
        // One "day" is SRPConfig.dayTickValue = 24000 ticks (SRPConfig.java:36);
        // the reference runs this from its daily counter (SRPEventHandlerBus.java:1482-1490).
        if tick % 24000 == 0 {
            evolution_daily_tick(host);
        }
        let phase = phase_for_world(host as &dyn Host);
        let prev = LAST_ANNOUNCED_PHASE.swap(phase, Ordering::Relaxed);
        if prev != phase {
            announce_phase(host, phase, day);
            retire_evolution_boss_bar(host);
            place_phase_nodes(host, phase);
            // Nest building at phase milestones
            if phase >= 2 {
                let c = [
                    ((phase as i32) * 37) % 120 - 60,
                    72,
                    ((phase as i32) * 53) % 120 - 60,
                ];
                build_nest(host, "minecraft:overworld", c, phase);
            }
        }

        node_tick(host, phase, tick);
        if tick % 20 == 0 {
            advance_generations(host as &dyn Host);
            update_nexus_bars(host);
        }
        if tick % 200 == 0 {
            let ids: Vec<u32> = adapt_last()
                .lock()
                .map(|m| m.keys().copied().collect())
                .unwrap_or_default();
            for id in ids {
                if host.entity(id).is_some() {
                    flush_adaptation(host, id);
                } else {
                    forget_adaptation(id);
                }
            }
        }
        // Every tick: Beckon/Dispatcher stage behaviors and SIV effects are
        // tick-exact in the reference (EntityVenkrolSIV.java:147,
        // EntityAIDodAttack.java:75-86, EntityAIVenkrolSummon.java:90-92).
        tick_nexus(host);
        tick_kirin(host);
        tick_pullballs(host);
        tick_pulls(host);
        // Auto-demo spawn removed: use /srp demo manually.
        // Phase-gated spawn tick (engine AddSpawns covers phase-0 buglin; this covers higher phases).
        if tick % 200 == 0 {
            srp_phase_spawn_tick(host, phase, tick);
        }

        // Scent decays slowly; high scent boosts reinforcement
        if tick % 1200 == 0 {
            let cur = SCENT_LEVEL.load(Ordering::Relaxed);
            if cur > 0 {
                SCENT_LEVEL.store((cur - 5).max(0), Ordering::Relaxed);
            }
        }

        // COTH pulse: nodes emit pressure, spawn parasites, infect terrain and nearby mobs
        if phase >= 2 && tick % 3600 == 1200 {
            // Retry failed summons; already-rooted nodes are skipped.
            place_phase_nodes(host, phase);
            let nodes = match node_positions().lock() {
                Ok(nodes) => nodes.clone(),
                Err(poisoned) => poisoned.into_inner().clone(),
            };
            let take = (phase as usize).min(nodes.len()).min(4);
            // One burst per live node per pulse. Neither dust nor smoke needs
            // a block state, so no state goes to the particle endpoint.
            if let Some(options) = node_particle_options() {
                for np in nodes.iter().take(take) {
                    let at = [
                        np.pos[0] as f64 + 0.5,
                        np.pos[1] as f64 + 1.0,
                        np.pos[2] as f64 + 0.5,
                    ];
                    report_bool(
                        "level.add_particle(node)",
                        level.send_particles(host, &options, None, at, [0.0, 0.06, 0.0], 0.0, 0),
                    );
                }
            }
            // No mod palette block exposes a lit property (evolution_node has
            // light: 8), so block-property escalation is deliberately skipped.
            for np in nodes.iter().take(take) {
                infect_block_near(
                    host,
                    &np.dimension,
                    [np.pos[0], np.pos[1] - 1, np.pos[2]],
                    phase,
                    tick ^ (np.pos[0] as u64),
                );
                let kind = coth_pressure_kind_for_phase(phase);
                let _ = summon_srp(
                    host,
                    &np.dimension,
                    kind,
                    [
                        np.pos[0] as f64 + 2.0,
                        np.pos[1] as f64,
                        np.pos[2] as f64 + 2.0,
                    ],
                );
                if let Some(level) = host.level(&np.dimension) {
                    let cx = np.pos[0] as f64;
                    let cy = np.pos[1] as f64;
                    let cz = np.pos[2] as f64;
                    if let Some(ents) = level.entities_in(
                        host as &dyn Host,
                        [cx - 16.0, cy - 8.0, cz - 16.0],
                        [cx + 16.0, cy + 8.0, cz + 16.0],
                    ) {
                        for e in ents.into_iter().take(24) {
                            let ks = kind_str(host as &dyn Host, e);
                            if ks.starts_with("srp_core:") {
                                continue;
                            }
                            if ks == "minecraft:player" || ks.is_empty() {
                                continue;
                            }
                        }
                    }
                }
            }
            if take > 0 {
                add_evolution_points(take as i32);
                SCENT_LEVEL.fetch_add((take as i32) * 2, Ordering::Relaxed);
                eprintln!("SRP: coth_pulse phase={phase} nodes={take} tick={tick}");
                let _ = host.messages().broadcast(Text::literal(format!(
                    "§4[SRP]§7 COTH pulse: {take} node(s), phase {phase}."
                )));
            }
        }

        tick_coth_assimilation(host, tick);

        // High-phase ambient infestation
        if phase >= 5 && tick % 4800 == 0 {
            let players = host.players().server_players();
            for p in players.iter().take(2) {
                let pid = p.entity().id();
                if let Some(ent) = host.entity(pid) {
                    if let Some(pos) = ent.position(host as &dyn Host) {
                        let _ = summon_srp(
                            host,
                            "minecraft:overworld",
                            "srp_core:gore",
                            [pos[0] + 8.0, pos[1], pos[2] - 8.0],
                        );
                        let _ = summon_srp(
                            host,
                            "minecraft:overworld",
                            "srp_core:dispatcherten",
                            [pos[0] - 8.0, pos[1], pos[2] + 8.0],
                        );
                        infect_block_near(
                            host,
                            "minecraft:overworld",
                            [pos[0] as i32, pos[1] as i32 - 1, pos[2] as i32],
                            phase,
                            tick ^ pid as u64,
                        );
                    }
                }
            }
        }

        // Periodic horde pressure
        if phase >= 4 && tick % 6000 == 0 {
            let n = (phase - 3).clamp(1, 5) as usize;
            for i in 0..n {
                let off = (i as f64) * 4.0 - 8.0;
                let kind = match phase {
                    6 | 7 => "srp_core:sim_human",
                    _ if i % 2 == 0 => "srp_core:sim_human",
                    _ => "srp_core:pri_arachnida",
                };
                let _ = summon_srp(host, "minecraft:overworld", kind, [off, 100.0, -off]);
            }
            let _ = host.messages().broadcast(Text::literal(format!(
                "§4[SRP]§7 The horde stirs... (phase {}, {} signals)",
                phase, n
            )));
        }

        // Periodic infection spread near players
        if phase >= 2 && tick % 2400 == 0 {
            let players = host.players().server_players();
            let mut spread_targets = 0i32;
            for p in players.iter().take(4) {
                let pid = p.entity().id();
                if let Some(ent) = host.entity(pid) {
                    if let Some(pos) = ent.position(host as &dyn Host) {
                        let bp = [pos[0] as i32, pos[1] as i32 - 1, pos[2] as i32];
                        infect_block_near(
                            host,
                            "minecraft:overworld",
                            bp,
                            phase,
                            tick ^ pid as u64,
                        );
                        spread_targets += 1;
                    }
                }
            }
            if spread_targets > 0 {
                eprintln!("SRP: spread_pulse phase={phase} targets={spread_targets} tick={tick}");
            }
        }

        // High-phase beckon event
        if phase >= 6 && tick % 12000 == 0 {
            let kind = match phase {
                6 => "srp_core:beckon_si",
                7 => "srp_core:beckon_sii",
                _ => "srp_core:beckon_siii",
            };
            let _ = summon_srp(host, "minecraft:overworld", kind, [0.0, 90.0, 0.0]);
            let _ = host.messages().broadcast(Text::literal(format!(
                "§4[SRP]§c A Beckon signal manifests! ({})",
                phase_name(phase)
            )));
        }
    }

    fn living_damage_pre(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut LivingDamagePreEvent<'_>,
    ) {
        let is_srp = event.kind.starts_with("srp_core:") || profile_for(event.kind).is_some();
        if event.kind.starts_with("srp_core:") && event.source.causing > 0 {
            if let Ok(mut map) = hurt_by_map().lock() {
                let _ = map.insert(event.entity as u32, event.source.causing as u32);
            }
        }
        let _phase = LAST_ANNOUNCED_PHASE.load(Ordering::Relaxed).max(0);

        // Adaptation (EntityPMalleable.java:90-645): per-entity damage-type
        // resistance, max 8 types, 10 effective points, 0.8 learn chance, one
        // attempt per 20 ticks, blocked while on fire, 10% reduction per point.
        if is_srp {
            let dtype = event.source.damage_type.to_string();
            let now = TICK.load(Ordering::Relaxed);
            let can_learn = {
                let mut last = adapt_last().lock().unwrap_or_else(|e| e.into_inner());
                let ok = last
                    .get(&(event.entity as u32))
                    .map_or(true, |t| now.saturating_sub(*t) >= 20);
                if ok {
                    last.insert(event.entity as u32, now);
                }
                ok
            };
            let on_fire = dtype.contains("fire");
            let key = format!("{}\0{}", event.entity, dtype);
            let points = if can_learn && !on_fire {
                let mut keys = adapt_keys().lock().unwrap_or_else(|e| e.into_inner());
                let set = keys.entry(event.entity as u32).or_default();
                if set.contains(&dtype) || set.len() < 8 {
                    set.insert(dtype.clone());
                    drop(keys);
                    let mut map = adapt_map().lock().unwrap_or_else(|e| e.into_inner());
                    let p = map.entry(key).or_insert(0);
                    if stable_pct(&dtype, [event.entity as u64, now, 17]) < 80 {
                        *p = (*p + 1).min(10);
                    }
                    *p
                } else {
                    adapt_map()
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(&key)
                        .copied()
                        .unwrap_or(0)
                }
            } else {
                adapt_map()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&key)
                    .copied()
                    .unwrap_or(0)
            };
            if points > 0 {
                // EntityPMalleable.java:236-239: amount -= min(points,10)*0.1*amount*cap.
                // Adapted cap is 1.0 (pure mobs 0.95, not distinguished here).
                let factor = (1.0 - points.min(10) as f32 * 0.1).max(0.0);
                let nd = event.container.new_damage();
                if nd > 0.0 {
                    event.container.set_new_damage((nd * factor).max(0.0));
                }
            }
        }
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if event.source.causing > 0 {
            worm_record_kill(event.source.causing as u32);
        }
        let swell_key = event.kind.rsplit(':').next().unwrap_or("").to_string();
        if swell_kind(&swell_key).is_some() {
            push_swell_burst_signal(event.entity as u32);
        }
        let phase = phase_for_world(host as &dyn Host);
        let dim = entity_dim_name(host, event.entity);

        // Dead entities can never be looked up again; drop per-entity runtime state.
        forget_entity_runtime_state(event.entity as u32);
        if event.kind.starts_with("srp_core:") {
            // Adaptation is discarded on death (EntityPMalleable.java:90-94).
            flush_adaptation(host, event.entity as u32);
            forget_adaptation(event.entity as u32);
        }

        // Reference advancement listeners (CommonProxy.init:229-233).
        let victim_pos = host
            .entity(event.entity)
            .and_then(|e| e.position(host as &dyn Host));
        let killer_player = if event.source.causing > 0 {
            host.players()
                .server_players()
                .into_iter()
                .find(|p| p.entity().id() == event.source.causing as u32)
        } else {
            None
        };
        if event.kind.starts_with("srp_core:") {
            if let (Some(player), Some(_)) = (killer_player, victim_pos) {
                let _pid = player.entity().id();
                let now = TICK.load(Ordering::Relaxed);
                let holder = Holder::Player(player.uuid());
                let saved = HUNT_ATTACH.get(&mut *host, holder).unwrap_or_default();
                let prior = if saved.count == 0 {
                    None
                } else {
                    Some((saved.start, saved.count))
                };
                let (_start, count) = hunt_after_kill(prior, now);
                let _ = HUNT_ATTACH.set(
                    &mut *host,
                    holder,
                    HuntData {
                        start: _start,
                        count,
                    },
                );
                if count >= 50 {
                    grant_advancement(host, player, "srp_core:hunt_season", "fifty_in_day");
                }
                if event.kind.rsplit(':').next() == Some("rupter") {
                    let holder = Holder::Player(player.uuid());
                    let kills = RUPTER_ATTACH
                        .get(&mut *host, holder)
                        .unwrap_or(0)
                        .saturating_add(1);
                    let _ = RUPTER_ATTACH.set(&mut *host, holder, kills);
                    if kills >= 1000 {
                        grant_advancement(
                            host,
                            player,
                            "srp_core:cut_roots",
                            "reached_1000_rupter_kills",
                        );
                    }
                }
            }
            // EnemyOfMyEnemyAdvancement: creeper kill, all players within 64.
            let creeper = event.source.causing > 0
                && host
                    .entity(event.source.causing as u32)
                    .map(|e| kind_str(host as &dyn Host, e) == "minecraft:creeper")
                    .unwrap_or(false);
            if creeper {
                if let Some(pos) = victim_pos {
                    for p in players_within(host, pos, 64.0) {
                        grant_advancement(
                            host,
                            p,
                            "srp_core:enemy_enemy",
                            "creeper_killed_parasite",
                        );
                    }
                }
            }
        }

        if event.kind == "minecraft:player" {
            // Reference: a dying player is only converted by COTH
            // (SRPEventHandlerBus.java:2117-2152): amp>=2 -> sim_adventurer,
            // amp==1 -> incompleteform_medium. There is no parasite burst.
            let amp = COTH_KEY.get().copied().and_then(|key| {
                let ent = host.entity(event.entity)?;
                let living = host.living(ent)?;
                living.effect(host, key).map(|e| e.amplifier)
            });
            if let Some(amp) = amp {
                if amp >= 1 {
                    if let Some(ent) = host.entity(event.entity) {
                        if let Some(pos) = ent.position(host as &dyn Host) {
                            let kind = if amp >= 2 {
                                "srp_core:sim_adventurer"
                            } else {
                                "srp_core:incompleteform_medium"
                            };
                            let _ = summon_srp(host, &dim, kind, pos);
                        }
                    }
                }
            }
            return Flow::Continue;
        }

        let is_srp = parasite_killed_player_or_mob(event.kind);
        if !is_srp {
            // EntityParasiteBase.java:998-1004: a parasite's kill awards
            // valueKill (+1), not a player's kill of a parasite.
            let killer_is_srp = event.source.causing > 0
                && host
                    .entity(event.source.causing as u32)
                    .map(|e| is_srp_kind_name(&kind_str(host as &dyn Host, e)))
                    .unwrap_or(false);
            if killer_is_srp {
                add_evolution_points_capped_in_dim(host, &dim, 1);
            }
            if phase >= 2 {
                let roll = stable_pct(
                    event.kind,
                    [event.entity as u64, TICK.load(Ordering::Relaxed), 31],
                );
                let chance = (5 + phase as u32 * 3).min(35);
                if roll < chance {
                    if let Some(ent) = host.entity(event.entity) {
                        if let Some(pos) = ent.position(host as &dyn Host) {
                            infect_block_near(
                                host,
                                &dim,
                                [pos[0] as i32, pos[1] as i32 - 1, pos[2] as i32],
                                phase,
                                event.entity as u64 ^ 99,
                            );
                        }
                    }
                }
            }
            return Flow::Continue;
        }

        // Parasite killed: attribution matters. Player/mob kills advance evolution;
        // parasite-on-parasite kills apply reference tier loss.
        let _ = KILL_POINTS.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| Some((v + 1).clamp(0, 50000)));
        let dt = event.source.damage_type;
        let attacker_is_srp = event.source.causing > 0
            && host
                .entity(event.source.causing as u32)
                .map(|e| is_srp_kind_name(&kind_str(host as &dyn Host, e)))
                .unwrap_or(false);
        // EntityParasiteBase.java:1287-1289: every parasite death loses its tier
        // value unless DEBAR is active; canChangePhase=false is applied by no_regress.
        let debar = host.effect_key("srp_core:debar").is_some_and(|key| {
            host.entity(event.entity)
                .and_then(|e| host.living(e))
                .map(|l| l.effect(host, key).is_some())
                .unwrap_or(false)
        });
        let delta = if debar {
            0
        } else {
            parasite_death_ep_delta(event.kind)
        };
        eprintln!(
            "SRP: parasite_death kind={} dt={} causing={} srp_attacker={} debar={} ep_delta={}",
            event.kind, dt, event.source.causing, attacker_is_srp, debar, delta
        );
        if delta != 0 {
            add_evolution_points_no_regress_in_dim(&dim, delta);
        }

        if phase < 2 {
            return Flow::Continue;
        }
        let roll = stable_pct(
            event.kind,
            [
                event.entity as u64,
                TICK.load(Ordering::Relaxed),
                phase as u64,
            ],
        );
        let chance = (5 + 3 * phase as u32).min(35);
        if roll >= chance {
            return Flow::Continue;
        }

        let Some(ent) = host.entity(event.entity) else {
            return Flow::Continue;
        };
        let Some(pos) = ent.position(host as &dyn Host) else {
            return Flow::Continue;
        };
        let off = ((event.entity % 5) as f64) - 2.0;
        let spawn_kind = coth_pressure_kind_for_phase(phase);
        let _ = summon_srp(host, &dim, spawn_kind, [pos[0] + off, pos[1], pos[2] - off]);
        add_evolution_points_in_dim(&dim, 3 + phase);

        // Infection spread
        infect_block_near(
            host,
            &dim,
            [pos[0] as i32, pos[1] as i32 - 1, pos[2] as i32],
            phase,
            event.entity as u64 ^ tick_seed(),
        );

        if phase >= 5 {
            let _ = host.messages().broadcast(Text::literal(format!(
                "§4[SRP]§7 A parasite signal echoes... reinforcements emerge (phase {}).",
                phase
            )));
        }
        Flow::Continue
    }

    fn loot_condition(&self, event: &mut LootConditionEvent<'_>) {
        // Exact 1.12 semantics of `random_chance_with_looting` from the jar:
        // chance + looting_multiplier * looting_level, clamped, one draw.
        if event.kind != "srp_core:random_chance_with_looting" {
            return;
        }
        if event.ctx.player.is_none() {
            return;
        }
        let chance = event.data["chance"].as_f64().unwrap_or(0.0) as f32;
        let multiplier = event.data["looting_multiplier"].as_f64().unwrap_or(0.0) as f32;
        let level = event
            .ctx
            .tool
            .as_ref()
            .and_then(|tool| {
                tool.enchantments
                    .iter()
                    .find(|(id, _)| id == "minecraft:looting")
                    .map(|(_, level)| *level)
            })
            .unwrap_or(0) as f32;
        let chance = (chance + multiplier * level).clamp(0.0, 1.0);
        // The engine provides a per-roll seed for a mod's own condition; derive
        // one uniform draw from it (LCG high bits, 0..1).
        let bits = (event.ctx.seed as u64)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let roll = ((bits >> 32) as f32) / u32::MAX as f32;
        event.holds = roll < chance;
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.extend([
            Command::new("srp status"),
            Command::new("srp phase"),
            Command::new("srp nodes"),
            Command::new("srp setphase <n:integer>"),
            Command::new("srp setkp <n:integer>"),
            Command::new("srp ep <n:integer>"),
            Command::new("srp summon <type:word>"),
            Command::new(
                "srp structure <id:word> [x:integer] [y:integer] [z:integer] [rot:integer]",
            ),
            Command::new("srp structures"),
            Command::new("srp placed"),
            Command::new("srp projectile <id:word> [x:integer] [y:integer] [z:integer]"),
            Command::new("srp demo"),
            Command::new("srp nearbysrp"),
            Command::new("srp nearbysrp <n:integer>"),
            Command::new("srp wave"),
            Command::new("srp scent"),
            Command::new("srp scent <n:integer>"),
            Command::new("srp infuse"),
            Command::new("srp infuse <smelt:word> <mat:word>"),
            Command::new("srp purge"),
            Command::new("srp help"),
        ]);
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let is_srp = event.command.literals.first().map(|s| s.as_str()) == Some("srp");
        if !is_srp {
            return Flow::Continue;
        }
        let sub = event
            .command
            .literals
            .get(1)
            .map(|s| s.as_str())
            .unwrap_or("status");
        let day = overworld_day(host as &dyn Host);
        let mut phase = phase_for_world(host as &dyn Host);
        let kp = KILL_POINTS.load(Ordering::Relaxed);
        let nodes = NODES_PLACED.load(Ordering::Relaxed);
        let gtd = mod_api::__private::general_entity_type_declarations().len();
        let ead = mod_api::__private::entity_attribute_declarations().len();
        let ep = evolution_state(EVOLUTION_DEFAULT_DIM).points;
        let msg = match sub {
            "phase" | "status" => format!(
                "§4[SRP]§r Phase §c{}§r ({}) day={} kp={} ep={} nodes={} scent={}",
                phase, phase_name(phase), day, kp, ep, nodes, SCENT_LEVEL.load(Ordering::Relaxed)
            ),
            "nodes" => format!(
                "§4[SRP]§r Nodes={} phase={} ep={} (heart nodes; natural spawns/COTH drive progression)",
                nodes, phase, ep
            ),
            "setphase" => {
                let n = event
                    .command
                    .argument("n")
                    .and_then(|v| match v {
                        CommandArgumentValue::Integer(i) => Some(*i),
                        CommandArgumentValue::Number(f) => Some(*f as i32),
                        _ => None,
                    })
                    .unwrap_or(phase);
                let n = n.clamp(-2, 10);
                evolution_set_phase(EVOLUTION_DEFAULT_DIM, n);
                phase = phase_for_world(host as &dyn Host);
                format!("§4[SRP]§r Phase set to §c{phase}§r (state machine, threshold points)")
            }
            "setkp" => {
                let n = event
                    .command
                    .argument("n")
                    .and_then(|v| match v {
                        CommandArgumentValue::Integer(i) => Some(*i),
                        CommandArgumentValue::Number(f) => Some(*f as i32),
                        _ => None,
                    })
                    .unwrap_or(kp);
                let n = n.clamp(0, 1_000_000);
                KILL_POINTS.store(n, Ordering::Relaxed);
                phase = phase_from_day(day);
                format!("§4[SRP]§r Kill points set to §c{n}§r, phase §c{phase}§r")
            }
            "ep" | "setep" => {
                let n = event
                    .command
                    .argument("n")
                    .and_then(|v| match v {
                        CommandArgumentValue::Integer(i) => Some(*i),
                        CommandArgumentValue::Number(f) => Some(*f as i32),
                        _ => None,
                    })
                    .unwrap_or(ep);
                evolution_set_points(EVOLUTION_DEFAULT_DIM, n);
                phase = phase_for_world(host as &dyn Host);
                format!("§4[SRP]§r Evolution points set to §c{n}§r, phase §c{phase}§r")
            }
            "purge" => {
                KILL_POINTS.store(0, Ordering::Relaxed);
                evolution_update(EVOLUTION_DEFAULT_DIM, |st| {
                    st.phase = 0;
                    st.points = 0;
                    st.cooldown_until = 0;
                });
                NODES_PLACED.store(0, Ordering::Relaxed);
                if let Ok(mut nodes) = node_positions().lock() {
                    nodes.clear();
                }
                phase = phase_for_world(host as &dyn Host);
                format!("§4[SRP]§r Purged SRP state (kp=0,ep=0,nodes=0). Phase §c{phase}§r. Existing entities remain.")
            }
            "summon" => {
                // <type:word> is a parsed argument, not a literal path segment.
                let requested = match event.command.argument("type") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                match resolve_summon_kind(requested) {
                    None => "§4[SRP]§r /srp summon <type>: unknown SRP type; see /srp help".into(),
                    Some(kind) => {
                        let players = host.players().server_players();
                        if let Some(p) = players.first() {
                            let pid = p.entity().id();
                            if let Some(ent) = host.entity(pid) {
                                if let Some(pos) = ent.position(host as &dyn Host) {
                                    // No vanilla stand-in: the requested SRP type must be loaded.
                                    let x = pos[0] + 2.0;
                                    let z = pos[2] + 2.0;
                                    let y = srp_ground_y(host, "minecraft:overworld", x, z, pos[1]);
                                    let ok = host.summon("minecraft:overworld", &kind, [x, y, z], Compound::new()).is_some();
                                    format!("§4[SRP]§r summon {} {}", kind, if ok {"ok"} else {"failed"})
                                } else { "§4[SRP]§r no player pos".into() }
                            } else { "§4[SRP]§r no player entity".into() }
                        } else { "§4[SRP]§r no players".into() }
                    }
                }
            }
            "structure" => {
                let requested = match event.command.argument("id") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                let Some(def) = find_structure(requested) else {
                    let _ = host.messages().broadcast(Text::literal(
                        "§4[SRP]§r /srp structure <id>: unknown id; use /srp structures",
                    ));
                    return Flow::Cancel;
                };
                let base = command_origin(host);
                let origin = [
                    command_int(event, "x").map_or(base[0].floor() as i32, |v| v),
                    command_int(event, "y").map_or(base[1].floor() as i32, |v| v),
                    command_int(event, "z").map_or(base[2].floor() as i32, |v| v),
                ];
                let rot = command_int(event, "rot").unwrap_or(0).rem_euclid(4) as u32;
                let dim = command_dimension(host);
                let (written, failed) = place_structure(host, &dim, def.id, origin, rot);
                format!(
                    "§4[SRP]§r structure {} at {:?} rot={}: {}/{} blocks written{}",
                    def.id, origin, rot, written, def.blocks.len(),
                    if failed > 0 { format!(", {failed} refused") } else { String::new() }
                )
            }
            "structures" => {
                let ids: Vec<&str> = SRP_STRUCTURES.iter().map(|d| d.id).collect();
                format!("§4[SRP]§r {} structures: {}", SRP_STRUCTURES.len(), ids.join(", "))
            }
            "placed" => {
                let state = natural_state();
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let mut lines: Vec<String> = guard.placed.iter().take(8).map(|p| format!(
                    "{}@({},{},{}) rot={} region=({},{})", p.id, p.origin[0], p.origin[1],
                    p.origin[2], p.rot, p.region[0], p.region[1]
                )).collect();
                if guard.placed.len() > 8 {
                    lines.push(format!("… {} more", guard.placed.len() - 8));
                }
                format!(
                    "§4[SRP]§r natural index seed={}: {} placed, {} regions evaluated; {}",
                    guard.seed, guard.placed.len(), guard.evaluated.len(),
                    if lines.is_empty() { "none yet".to_string() } else { lines.join(" ") }
                )
            }
            "projectile" => {
                let requested = match event.command.argument("id") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => "",
                };
                if projectile_kind(requested) == SrpProjectile::Other {
                    "§4[SRP]§r /srp projectile <id>: one of biomass|bomb|cloudtoxic|gore|meteor|orbboom|orbscary|orbvoid|remain|scent".into()
                } else {
                    let base = command_origin(host);
                    let at = [
                        command_int(event, "x").map_or(base[0], |v| v as f64),
                        command_int(event, "y").map_or(base[1], |v| v as f64),
                        command_int(event, "z").map_or(base[2], |v| v as f64),
                    ];
                    let dim = command_dimension(host);
                    match spawn_srp_projectile(host, requested, at, &dim) {
                        Some(eid) => format!("§4[SRP]§r projectile {requested} spawned as #{eid} at {at:?}"),
                        None => "§4[SRP]§r projectile spawn refused by the host".into(),
                    }
                }
            }
            "demo" => {
                let dim = command_dimension(host);
                let pos = {
                    let players = host.players().server_players();
                    players.first()
                        .and_then(|p| host.entity(p.entity().id()))
                        .and_then(|e| e.position(host as &dyn Host))
                        .unwrap_or(command_origin(host))
                };
                let mut spawned = 0u32;
                for i in 0..3u32 {
                    let angle = (i as f64) * 2.094; // ~120 degrees apart
                    let dist = 6.0 + (i as f64) * 1.5;
                    let x = pos[0] + angle.cos() * dist;
                    let z = pos[2] + angle.sin() * dist;
                    let at = [x, srp_ground_y(host, &dim, x, z, pos[1]), z];
                    let nbt = Compound::new();
                    let spawned_ent = host.summon(&dim, "srp_core:buglin", at, nbt.clone()).or_else(|| host.summon(&dim, "srp_core:buglin", at, nbt));
                    if let Some(eid) = spawned_ent {
                        spawned += 1;
                        if let Some(er) = host.entity(eid) { apply_effect(host, er, "minecraft:fire_resistance", 12000, 0); apply_effect(host, er, "minecraft:glowing", 12000, 0); }
                    }
                }
                // place a small visible marker: 3 parasite blocks at player's feet
                let base = [pos[0].floor() as i32, pos[1].floor() as i32 - 1, pos[2].floor() as i32];
                let mut placed = 0usize;
                for (dx, dz, name) in [(0,0,"srp_core:deadblood"), (1,0,"srp_core:parasitebush_bine"), (-1,0,"srp_core:goremar_small")] {
                    if set_block_safe(host, &dim, [base[0]+dx, base[1], base[2]+dz], name) { placed += 1; }
                }
                eprintln!("SRP: demo spawned={} blocks={} near=({:.1},{:.1},{:.1})", spawned, placed, pos[0], pos[1], pos[2]);
                format!("§4[SRP]§r Demo: spawned {} buglin(s) around you (SRP parasite, custom CEM model) and placed {} marker block(s). They also spawn naturally at night or underground.", spawned, placed)
            }
            "nearbysrp" => {
                let radius = event
                    .command
                    .argument("n")
                    .and_then(|v| match v {
                        CommandArgumentValue::Integer(i) => Some(*i as f64),
                        CommandArgumentValue::Number(f) => Some(*f),
                        _ => None,
                    })
                    .unwrap_or(64.0)
                    .clamp(8.0, 256.0);
                let pos = {
                    let players = host.players().server_players();
                    players.first()
                        .and_then(|p| host.entity(p.entity().id()))
                        .and_then(|e| e.position(host as &dyn Host))
                        .unwrap_or(command_origin(host))
                };
                let Some(level) = host.level("minecraft:overworld") else { return { let _ = host.messages().broadcast(Text::literal("§4[SRP]§r nearbysrp: no overworld")); Flow::Cancel }; };
                let list = level.entities_in(
                    host as &dyn Host,
                    [pos[0] - radius, pos[1] - 96.0, pos[2] - radius],
                    [pos[0] + radius, pos[1] + 96.0, pos[2] + radius],
                );
                match list {
                    None => "§4[SRP]§r nearbysrp: entities_in returned None".into(),
                    Some(list) => {
                        let mut srp = 0usize;
                        let mut lines: Vec<String> = Vec::new();
                        for e in &list {
                            let kind = kind_str(host as &dyn Host, *e);
                            let is_srp = kind.starts_with("srp_core:");
                            if is_srp { srp += 1; }
                            let ep = e.position(host as &dyn Host).unwrap_or([0.0,0.0,0.0]);
                            if is_srp || lines.len() < 12 {
                                lines.push(format!("#{} kind='{}' srp={} pos=({:.1},{:.1},{:.1})", e.id(), kind, is_srp, ep[0], ep[1], ep[2]));
                            }
                        }
                        let mut msg = format!("§4[SRP]§r nearbysrp r={} total={} srp_core={} player=({:.1},{:.1},{:.1})", radius as i32, list.len(), srp, pos[0], pos[1], pos[2]);
                        for l in lines.iter().take(20) { msg.push_str("
"); msg.push_str(l); }
                        if list.len() > lines.len() { msg.push_str(&format!("
... ({} more)", list.len() - lines.len())); }
                        eprintln!("{}", msg.replace('§', ""));
                        msg
                    }
                }
            }
            "infuse" | "infuser" => {
                let smelt = event.command.argument("smelt").and_then(|v| match v {
                    CommandArgumentValue::String(s) => Some(s.as_str()),
                    _ => None,
                });
                let mat = event.command.argument("mat").and_then(|v| match v {
                    CommandArgumentValue::String(s) => Some(s.as_str()),
                    _ => None,
                });
                match (smelt, mat) {
                    (Some(smelt), Some(mat)) => {
                        let smelt_id = if smelt.contains(':') { smelt.to_string() } else { format!("srp_core:{smelt}") };
                        let mat_id = if mat.contains(':') { mat.to_string() } else { format!("srp_core:{mat}") };
                        let smelt_slot = Some((smelt_id.clone(), 1u32));
                        let mat_slot = Some((mat_id.clone(), 1u32));
                        if let Some(recipe) = srp_infuser::find_recipe(smelt_slot.as_ref(), mat_slot.as_ref()) {
                            // Simulate a full infuse cycle using the pure state machine.
                            let mut state = srp_infuser::InfuserState::default();
                            state.slots[srp_infuser::SLOT_SMELT] = Some((smelt_id.clone(), 1));
                            state.slots[srp_infuser::SLOT_INFUSE] = Some((mat_id.clone(), 1));
                            state.slots[srp_infuser::SLOT_FUEL] = Some(("minecraft:coal".to_string(), 1));
                            let inputs = srp_infuser::TickInputs {
                                fuel_burn: &|id| if id == "minecraft:coal" { 1600 } else { 0 },
                                fuel_remainder: &|_| None,
                                smelt_output: &|_| None,
                            };
                            for _ in 0..(recipe.cook_time + 5) {
                                srp_infuser::tick(&mut state, &inputs);
                                if state.slots[srp_infuser::SLOT_INFUSED_OUT].is_some() { break; }
                            }
                            let out = state.slots[srp_infuser::SLOT_INFUSED_OUT].clone();
                            let bottle = state.slots[srp_infuser::SLOT_BOTTLE_OUT].clone();
                            format!(
                                "§4[SRP]§r Infuser recipe: {} + {} => {}{} ({} ticks)",
                                smelt_id, mat_id,
                                out.as_ref().map(|(id,n)| format!("{}x{}", n, id)).unwrap_or_else(|| "none".into()),
                                bottle.as_ref().map(|(id,n)| format!(" + {}x{}", n, id)).unwrap_or_default(),
                                recipe.cook_time
                            )
                        } else {
                            format!("§4[SRP]§r No infuser recipe for {} + {}", smelt_id, mat_id)
                        }
                    }
                    _ => {
                        let mut lines = vec!["§4[SRP]§r Infuser recipes:".to_string()];
                        for r in srp_infuser::SRP_INFUSER_RECIPES {
                            lines.push(format!(" - {} + {} => {}x{}{} ({}t)",
                                r.smelt, r.infuse, r.infused.1, r.infused.0,
                                r.bottle.map(|(id,n)| format!(" + {}x{}", n, id)).unwrap_or_default(),
                                r.cook_time));
                        }
                        lines.join("\n")
                    }
                }
            }
            "wave" => {
                let players = host.players().server_players();
                let mut spawned = 0i32;
                let table = srp_phase_spawn_table(phase);
                for p in players.iter().take(3) {
                    let pid = p.entity().id();
                    if let Some(ent) = host.entity(pid) {
                        if let Some(pos) = ent.position(host as &dyn Host) {
                            let n = (2 + phase).clamp(2, 6);
                            for i in 0..n {
                                let off = (i as f64) * 3.0 - ((n as f64) * 1.5);
                                let kind = table[(i as usize) % table.len()].0;
                                let x = pos[0] + off;
                                let z = pos[2] + 6.0 - off;
                                let at = [x, srp_ground_y(host, "minecraft:overworld", x, z, pos[1]), z];
                                if host.summon("minecraft:overworld", kind, at, Compound::new()).is_some() {
                                    spawned += 1;
                                }
                            }
                        }
                    }
                }
                SCENT_LEVEL.fetch_add(10 + spawned * 2, Ordering::Relaxed);
                format!("§4[SRP]§r Wave spawned {} parasites (phase {}, scent={}).", spawned, phase, SCENT_LEVEL.load(Ordering::Relaxed))
            }
            "scent" => {
                let n = event
                    .command
                    .argument("n")
                    .and_then(|v| match v {
                        CommandArgumentValue::Integer(i) => Some(*i),
                        CommandArgumentValue::Number(f) => Some(*f as i32),
                        _ => None,
                    });
                if let Some(v) = n {
                    let v = v.clamp(0, 10000);
                    SCENT_LEVEL.store(v, Ordering::Relaxed);
                    format!("§4[SRP]§r Scent set to §c{v}§r.")
                } else {
                    format!("§4[SRP]§r Scent={} (phase {}, ep={}).", SCENT_LEVEL.load(Ordering::Relaxed), phase, evolution_state(EVOLUTION_DEFAULT_DIM).points)
                }
            }
            "help" => "§4[SRP]§r /srp status|phase|nodes|setphase <n>|setkp <n>|ep <n>|summon <type>|structure <id> [x y z rot]|structures|projectile <id> [x y z]|nearbysrp [n]|demo|wave|scent [n]|infuse [smelt mat]|purge|help".into(),
            _ => format!(
                "§4[SRP]§r phase={}/{} ({}) day={} kp={} ep={} nodes={} scent={} gtd={} ead={} decl={}/{}",
                phase, 8, phase_name(phase), day, kp, ep, nodes, SCENT_LEVEL.load(Ordering::Relaxed), gtd, ead,
                DECL_OK.load(Ordering::Relaxed),
                DECL_OK.load(Ordering::Relaxed) + DECL_ERR.load(Ordering::Relaxed)
            ),
        };
        let _ = host.messages().broadcast(Text::literal(msg));
        Flow::Cancel
    }

    fn player_bed_enter(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PlayerBedEnterEvent<'_>,
    ) -> Flow {
        if event.cancelled {
            return Flow::Continue;
        }
        // SRPEventHandlerBus.java:2156-2209: sleeping adds the phase's sleep
        // points (x5 at phase >= 6) only while day time % 24000 < 13000.
        let Some(level) = host.level("minecraft:overworld") else {
            return Flow::Continue;
        };
        let day_time = level
            .day_time(host as &dyn Host)
            .unwrap_or(0)
            .rem_euclid(24000);
        if day_time >= 13000 {
            return Flow::Continue;
        }
        let phase = phase_for_world(host as &dyn Host);
        const SLEEP_POINTS: [i32; 11] = [3, 10, 25, 50, 100, 2500, 8500, 12500, 15000, 18000, 1];
        let base = SLEEP_POINTS[phase.clamp(0, 10) as usize];
        // Sleep bypasses the difficulty cap (isFromSleep in SRPSaveData.java:786-789).
        add_evolution_points_from_sleep(
            EVOLUTION_DEFAULT_DIM,
            if phase >= 6 { base * 5 } else { base },
        );
        Flow::Continue
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, _event: &mut PlayerLoggedInEvent<'_>) {
        load_state();
        let day = overworld_day(host as &dyn Host);
        let phase = phase_from_day(day);
        let ep = evolution_state(EVOLUTION_DEFAULT_DIM).points;
        let _ = host.messages().broadcast(Text::literal(format!(
            "§4[SRP]§r A survivor joined. Phase §c{phase}§r ({}), ep={ep}. The parasites are watching.",
            phase_name(phase)
        )));
        let _ = host.messages().broadcast(Text::literal(
            "§4[SRP]§r SRP loaded. Use §c/srp demo§r to see parasites now; they also spawn naturally at night or underground.".to_string(),
        ));
        retire_evolution_boss_bar(host);
    }

    fn register_gui_layers(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterGuiLayersEvent<'_>,
    ) {
        event.layers.push(mod_api::GuiLayer {
            id: "srp_core:hud".into(),
            placement: mod_api::GuiLayerPlacement::Above("minecraft:hotbar".into()),
        });
    }

    fn gui_layer_draw(
        &self,
        _host: &dyn mod_api::ClientHost,
        event: &mut mod_api::GuiLayerDrawEvent<'_>,
    ) {
        if event.layer != "srp_core:hud" {
            return;
        }
        // Phases -1/-2 are real states now (SRPSaveData.java:82-94); show them.
        let phase = LAST_ANNOUNCED_PHASE.load(Ordering::Relaxed);
        let ep = evolution_state(EVOLUTION_DEFAULT_DIM).points;
        let scent = SCENT_LEVEL.load(Ordering::Relaxed);
        let nodes = node_positions().lock().map(|n| n.len()).unwrap_or(0);
        let mut y = 4.0f32;
        for line in srp_hud::hud_lines(phase, ep, scent, nodes) {
            event.draw.text(&line.text, [4.0, y], line.color, true);
            y += 10.0;
        }
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        save_state();
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let s = host.block_state_string(event.state).unwrap_or_default();
        if s.starts_with(BIOME_HEART_BLOCK) {
            // BlockBiomeCore.removedByPlayer (BlockBiomeCore.java:66-73): only a
            // heart with ACTIVE > 0 removes its node. The explosion path
            // (onBlockExploded) has no port hook; the periodic node prune
            // removes a record whose heart is gone.
            if heart_active_property(&s).unwrap_or(0) > 0 {
                let removed = remove_broken_heart(&*host, event.pos);
                if removed > 0 {
                    // Trigger 17 (SRPAttributes.EVENTPARANODEC) is a whole
                    // dislodgement-code system the port does not have; its
                    // chance is 1.0 (SRPConfigSystems.java:649). The broadcast
                    // stands in for it.
                    eprintln!("SRP: heart_dislodged pos={:?}", event.pos);
                    let _ = host.messages().broadcast(Text::literal(
                        "§4[SRP]§r A node has been dislodged from the world.".to_string(),
                    ));
                }
            }
            return Flow::Continue;
        }
        let is_parasitic = s == "srp_core:infestedrubble"
            || s == "srp_core:infestedstain"
            || s == "srp_core:infestedtrunk"
            || s == "srp_core:infested_leaves"
            || s == "srp_core:parasitestain_flesh"
            || s == "srp_core:parasitestain_dirt"
            || s == "srp_core:goresim_big"
            || s == "srp_core:parasitecanister_sac"
            || s == "srp_core:node_redstone_lamp";
        if !is_parasitic {
            return Flow::Continue;
        }
        // BlockParasiteSpreading.java:123-126, BlockInfestedTrunk.java:74,
        // BlockFallingInfestedStain.java:81: breaking infested blocks loses EP.
        let loss = if s.contains("trunk") {
            3
        } else if s.contains("rubble") {
            4
        } else if s.contains("stain") {
            2
        } else {
            0
        };
        if loss > 0 {
            add_evolution_points(-loss);
        }
        let day = overworld_day(host as &dyn Host);
        let phase = phase_from_day(day);
        let roll = stable_pct(&s, [event.pos[0] as u64, event.pos[2] as u64, tick_seed()]);
        let chance = (10 + phase as u32 * 5).min(55);
        if roll < chance {
            let dim = "minecraft:overworld";
            let kind = if phase >= 6 {
                "srp_core:pri_vermin"
            } else if phase >= 3 {
                "srp_core:rupter"
            } else {
                "srp_core:worker"
            };
            let pos = [
                event.pos[0] as f64 + 0.5,
                event.pos[1] as f64 + 0.2,
                event.pos[2] as f64 + 0.5,
            ];
            let _ = summon_srp(host, dim, kind, pos);
            add_evolution_points(1);
        }
        Flow::Continue
    }
}

fn node_positions() -> &'static Mutex<Vec<HeartNode>> {
    NODE_POS.get_or_init(|| Mutex::new(Vec::new()))
}
fn push_node(node: HeartNode) {
    let Ok(mut v) = node_positions().lock() else {
        return;
    };
    if v.iter()
        .any(|n| n.dimension == node.dimension && n.pos == node.pos)
    {
        return;
    }
    if v.len() >= NODE_POS_CAP {
        v.remove(0);
    }
    v.push(node);
}

fn node_ok() -> &'static Mutex<Vec<bool>> {
    NODE_OK.get_or_init(|| Mutex::new(Vec::new()))
}

fn kind_str(host: &dyn Host, e: mod_api::EntityRef) -> String {
    e.kind(host)
        .map(|k| k.id(host).to_string())
        .unwrap_or_default()
}
fn tick_seed() -> u64 {
    TICK.load(Ordering::Relaxed)
}

// Deterministic stand-in for Math.random() in the CFR constructors: same tick
// and owner always give the same initial horizontal scatter.
fn unit_rand(tick: u64, owner: u32) -> f64 {
    let bits = tick
        .wrapping_mul(6364136223846793005)
        .wrapping_add(owner as u64 * 1442695040888963407);
    (((bits >> 11) as f64) / ((1u64 << 53) as f64)) * std::f64::consts::PI * 2.0
}

fn launch_motion(
    kind: SrpProjectile,
    tick: u64,
    owner: u32,
    from: [f64; 3],
    to: [f64; 3],
) -> ([f64; 3], [f64; 3]) {
    match kind {
        SrpProjectile::Bomb | SrpProjectile::Gore => {
            // EntityBomb.java:62-65 and EntityGore.java:55-58.
            let f = unit_rand(tick, owner);
            ([-f.sin() * 0.02, 0.2, -f.cos() * 0.02], [0.0; 3])
        }
        SrpProjectile::Nade => {
            // EntityNade.java:55-58: a stationary grenade; fuse is tick-driven.
            ([0.0; 3], [0.0; 3])
        }
        SrpProjectile::Wave | SrpProjectile::WaveShock => {
            // EntityHost.java:536-540 / EntityShyco.java:389-398: spawned at the caster.
            ([0.0; 3], [0.0; 3])
        }
        SrpProjectile::Meteor => {
            // ParasiteSummon.java:326-334 and EntityMeteor.java:71-74.
            let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1.0);
            (
                [0.0; 3],
                [d[0] / len * 0.1, d[1] / len * 0.1, d[2] / len * 0.1],
            )
        }
        _ => ([0.0; 3], [0.0; 3]),
    }
}

// EntityMeteor.java:276-283 (getDistancePack) and 167-173: falloff x450.
fn meteor_damage_factor(dist_sq: f64, max_dist: f64) -> f64 {
    if max_dist <= 0.0 {
        return 0.0;
    }
    (1.0 - dist_sq / (max_dist * max_dist)).clamp(0.0, 1.0)
}
// EntityGore.java:143-170: type 1..6 selects the gore family; 0 is sim.
fn gore_block_for_type(kind: u8) -> &'static str {
    match kind {
        2 => "srp_core:gorepri_small[variant=small]",
        3 => "srp_core:goreada_small[variant=small]",
        4 => "srp_core:gorepur_small[variant=small]",
        5 => "srp_core:gorefer_small[variant=small]",
        6 => "srp_core:goremar_small[variant=small]",
        _ => "srp_core:goresim_small[variant=small]",
    }
}
// EntityGore.java:301-325 (placeBlood): air/bush cells first, then 5 rotated neighbours.
fn gore_placement_cell(at: [i32; 3], occupied: bool, seed: u64) -> [i32; 3] {
    if !occupied {
        return at;
    }
    let dirs = [[-1, 0, 0], [0, 0, 1], [1, 0, 0], [0, 0, -1]];
    let d = dirs[(seed % 4) as usize];
    [at[0] + d[0], at[1], at[2] + d[2]]
}
// EntityNade.java:78-85,137-160,178-194: after tick 3 the burst repeats until 10.
fn nade_should_burst(age: u64, repeats: u8) -> bool {
    // EntityNade.java:208-210: bursts from tick 3 until timerDDD > startState.
    // startState is 60 by default (100 when EntityProjectileNade passes it, not
    // carried per-instance yet).
    age > 3 && age <= 60 && repeats < 60
}
// EntityParasiticScent.java:108-146: 600-tick phase I; 100 danger decrements; phase II.
fn scent_phase(current_l: u32, danger: u32, phase_i: bool) -> (bool, u32) {
    if phase_i && current_l >= 600 {
        let danger = danger.saturating_sub(1);
        (danger > 0, danger)
    } else {
        (phase_i, danger)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lesh_combine_pairs_only_below_five() {
        assert!(lesh_pair_allowed(1, 3));
        assert!(lesh_pair_allowed(4, 0));
        assert!(!lesh_pair_allowed(3, 2));
        let row = SRP_GOAL_TABLE
            .iter()
            .find(|(id, _)| *id == "movingflesh")
            .expect("movingflesh row");
        assert!(row
            .1
            .iter()
            .any(|(intent, _, _)| *intent == SrpIntent::LeshCombine));
        assert!(srp_intent_is_wired(SrpIntent::LeshCombine));
    }

    #[test]
    fn target_intent_is_wired_not_swallowed() {
        assert!(srp_intent_is_wired(SrpIntent::Target));
        assert_eq!(srp_intent_name(SrpIntent::Target), "Target");
    }

    #[test]
    fn all_declared_intents_are_wired_with_no_exceptions() {
        let all = [
            SrpIntent::Melee,
            SrpIntent::HurtBy,
            SrpIntent::Ranged,
            SrpIntent::Leap,
            SrpIntent::Flee,
            SrpIntent::Look,
            SrpIntent::Wander,
            SrpIntent::Infect,
            SrpIntent::Summon,
            SrpIntent::Dig,
            SrpIntent::Target,
            SrpIntent::Climb,
            SrpIntent::Breed,
            SrpIntent::NexusGrow,
            SrpIntent::FlightLimit,
            SrpIntent::Residue,
            SrpIntent::LeshCombine,
        ];
        // 10 previously wired + Target + Climb + Breed + NexusGrow + FlightLimit + Residue
        // + LeshCombine = 17.
        assert_eq!(all.len(), 17);
        assert_eq!(SRP_INTENT_WIRED.len(), 17);
        assert!(SRP_INTENT_EXCEPTIONS.is_empty());
        for intent in all {
            let name = srp_intent_name(intent);
            assert!(
                SRP_INTENT_WIRED.contains(&name),
                "intent {name} must be wired"
            );
            assert!(
                srp_intent_is_wired(intent),
                "intent {name} must not be swallowed"
            );
        }
    }

    #[test]
    fn coth_conversion_targets_are_declared_assimilated_forms() {
        // Exact COTHVictimParasite rows (SRPConfigSystems.java:89).
        for (mob, target) in [
            ("minecraft:pig", "srp_core:sim_pig"),
            ("minecraft:cow", "srp_core:sim_cow"),
            ("minecraft:sheep", "srp_core:sim_sheep"),
            ("minecraft:wolf", "srp_core:sim_wolf"),
            ("minecraft:villager", "srp_core:sim_villager"),
            ("minecraft:zombie_villager", "srp_core:sim_villager"),
            ("minecraft:enderman", "srp_core:sim_enderman"),
            ("minecraft:polar_bear", "srp_core:sim_bear"),
            ("minecraft:squid", "srp_core:sim_squid"),
            ("minecraft:zombie", "srp_core:sim_human"),
            ("minecraft:husk", "srp_core:sim_human"),
            ("minecraft:horse", "srp_core:sim_horse"),
            ("wyrmsofnyrus:crawler", "srp_core:sim_bigspider"),
            ("wyrmsofnyrus:prime", "srp_core:crux"),
        ] {
            assert_eq!(
                coth_conversion_target(mob),
                Some(target),
                "coth mapping for {mob}"
            );
            let short = target.strip_prefix("srp_core:").unwrap_or(target);
            assert!(
                SRP_DECLARED.iter().any(|(id, ..)| *id == short),
                "target {target} must be declared"
            );
        }
        // Not in the reference table: no invented assimilated form.
        for mob in [
            "minecraft:player",
            "minecraft:spider",
            "minecraft:mooshroom",
            "minecraft:pillager",
            "minecraft:llama",
            "minecraft:hoglin",
            "minecraft:fox",
            "srp_core:sim_human",
        ] {
            assert_eq!(coth_conversion_target(mob), None, "no row for {mob}");
        }
    }

    #[test]
    fn heart_age_tiers_and_radii_match_reference() {
        // SRPWorldData.java:878-887 and SRPConfigWorld.java:76-81.
        assert_eq!(node_age_tier(1), 1);
        assert_eq!(node_age_tier(9), 1);
        assert_eq!(node_age_tier(10), 2);
        assert_eq!(node_age_tier(39), 2);
        assert_eq!(node_age_tier(40), 3);
        assert_eq!(node_age_tier(400), 3);
        assert_eq!(
            [
                node_spread_radius(1),
                node_spread_radius(2),
                node_spread_radius(3)
            ],
            [200, 800, 4000]
        );
        assert_eq!(
            [
                node_effect_radius(1),
                node_effect_radius(2),
                node_effect_radius(3)
            ],
            [400, 1600, 8000]
        );
    }

    #[test]
    fn nearest_heart_uses_age_radius_and_same_dimension() {
        let nodes = vec![
            HeartNode::new("minecraft:overworld", [0, 64, 0], 0),
            HeartNode {
                age_days: 40,
                ..HeartNode::new("minecraft:overworld", [9000, 64, 0], 0)
            },
        ];
        // 250 from node 0: outside age-1 spread (200), inside age-1 effects (400).
        assert_eq!(
            nearest_node_index(&nodes, "minecraft:overworld", [250, 64, 0], true),
            None
        );
        assert_eq!(
            nearest_node_index(&nodes, "minecraft:overworld", [250, 64, 0], false)
                .map(|(i, tier, _)| (i, tier)),
            Some((0, 1))
        );
        // The age-3 node spreads 4000.
        assert_eq!(
            nearest_node_index(&nodes, "minecraft:overworld", [9000, 64, 0], true)
                .map(|(i, tier, _)| (i, tier)),
            Some((1, 3))
        );
        assert_eq!(
            nearest_node_index(&nodes, "minecraft:the_nether", [0, 64, 0], true),
            None
        );
    }

    #[test]
    fn heart_registration_enforces_min_distance_and_cap() {
        let mut nodes = Vec::new();
        for i in 0..NODE_MAX_COUNT {
            let pos = [i as i32 * 20_000, 64, 0];
            assert_eq!(
                register_node(&mut nodes, HeartNode::new("minecraft:overworld", pos, 0)),
                1,
                "node {i}"
            );
        }
        // Cap reached; the position is far enough.
        assert_eq!(
            register_node(
                &mut nodes,
                HeartNode::new(
                    "minecraft:overworld",
                    [NODE_MAX_COUNT as i32 * 20_000, 64, 0],
                    0
                )
            ),
            9
        );
        let mut near = vec![HeartNode::new("minecraft:overworld", [0, 64, 0], 0)];
        // Exactly minimumDistanceBetweenNodes is refused (canNodeBeMade is <=).
        assert_eq!(
            register_node(
                &mut near,
                HeartNode::new("minecraft:overworld", [10_000, 64, 0], 0)
            ),
            8
        );
        assert_eq!(
            register_node(
                &mut near,
                HeartNode::new("minecraft:overworld", [10_001, 64, 0], 0)
            ),
            1
        );
        // Another dimension has its own SRPWorldData.
        assert_eq!(
            register_node(
                &mut near,
                HeartNode::new("minecraft:the_nether", [0, 64, 0], 0)
            ),
            1
        );
        // setNode checks the distance before duplicates, so an existing node
        // answers 8 (10 is only reachable with a zero minimum distance).
        assert_eq!(
            register_node(
                &mut near,
                HeartNode::new("minecraft:overworld", [0, 64, 0], 0)
            ),
            8
        );
        assert!(remove_node_at(&mut near, "minecraft:overworld", [0, 64, 0]));
        assert!(!remove_node_at(
            &mut near,
            "minecraft:overworld",
            [0, 64, 0]
        ));
    }

    #[test]
    fn heart_pruning_drops_gone_hearts_and_keeps_unreadable() {
        let mut nodes = vec![
            HeartNode::new("minecraft:overworld", [0, 64, 0], 0),
            HeartNode::new("minecraft:overworld", [100, 64, 0], 0),
            HeartNode::new("minecraft:overworld", [200, 64, 0], 0),
        ];
        let removed = prune_nodes_by(&mut nodes, |n| match n.pos[0] {
            0 => Some(true),    // live heart with ACTIVE > 0
            100 => Some(false), // heart gone or inactive
            _ => None,          // unreadable (unloaded / other dimension)
        });
        assert_eq!(removed, 1);
        assert_eq!(
            nodes.iter().map(|n| n.pos[0]).collect::<Vec<_>>(),
            vec![0, 200]
        );
    }

    #[test]
    fn heart_records_round_trip_and_read_legacy_lines() {
        let n = HeartNode {
            dimension: "minecraft:the_nether".to_string(),
            pos: [1, -2, 3],
            age_days: 41,
            kind: 2,
            active: 3,
        };
        let line = node_state_line(&n);
        assert_eq!(line, "heart=minecraft:the_nether,1,-2,3,41,2,3\n");
        assert_eq!(parse_node_state_line(line.trim_end()), Some(n));
        let legacy = parse_node_state_line("node=10,64,-5").expect("legacy line loads");
        assert_eq!(legacy.dimension, "minecraft:overworld");
        assert_eq!(legacy.pos, [10, 64, -5]);
        assert_eq!(legacy.age_days, 1);
        assert_eq!(parse_node_state_line("heart=bad"), None);
    }

    #[test]
    fn infestation_material_mapping_matches_reference() {
        // BeckonBlockInfestation.java:315-418,591-599.
        for (src, dst) in [
            ("minecraft:grass_block", "srp_core:infestedstain"),
            ("minecraft:dirt", "srp_core:infestedstain"),
            ("minecraft:sand", "srp_core:infestedsand"),
            ("minecraft:stone", "srp_core:infestedrubble"),
            ("minecraft:cobblestone", "srp_core:infested_cobblestone"),
            ("minecraft:dirt_path", "srp_core:infestedsand"),
            ("minecraft:oak_planks", "srp_core:infested_planks"),
            ("minecraft:oak_log", "srp_core:infestedtrunk"),
            ("minecraft:glass", "srp_core:infested_glass"),
            ("minecraft:glass_pane", "srp_core:infested_glass_pane"),
            ("minecraft:furnace", "srp_core:infested_furnace"),
            ("minecraft:stone_stairs", "srp_core:infested_stone_stairs"),
            ("minecraft:oak_stairs", "srp_core:infested_planks_stairs"),
        ] {
            assert_eq!(infested_conversion(src), Some(dst), "{src}");
        }
        for src in [
            "minecraft:bedrock",
            "minecraft:chest",
            "minecraft:oak_sapling",
            "minecraft:water",
            "minecraft:air",
            "srp_core:infestedstain",
        ] {
            assert_eq!(infested_conversion(src), None, "{src}");
        }
    }

    #[test]
    fn smash_spec_matches_reference() {
        let bano = smash_spec("ada_bolster").expect("Bano smash");
        assert_eq!(bano.range, 7);
        assert_eq!(bano.sound, "srp_core:attack.bano");
        assert!(!bano.pitch_two_draws);
        assert!(!bano.final_rage);
        let esor = smash_spec("marauder").expect("Esor smash");
        assert_eq!(esor.range, 6);
        assert_eq!(esor.sound, "srp_core:esor.hurt");
        assert!(esor.pitch_two_draws);
        assert!(esor.final_rage);
        assert!(smash_spec("heed").is_none());
    }

    #[test]
    fn canra_summon_specs_match_reference() {
        let pri = canra_summon_spec("pri_summoner").expect("Canra");
        assert_eq!((pri.limit, pri.total), (2, 4));
        assert_eq!(pri.eye, 0.9);
        assert_eq!(pri.sound, "srp_core:canra.special");
        assert_eq!(pri.mobs.len(), 1);
        assert_eq!(pri.mobs[0].id, "srp_core:rupter");
        let ada = canra_summon_spec("ada_summoner").expect("CanraAdapted");
        assert_eq!((ada.limit, ada.total), (1, 6));
        assert_eq!(ada.eye, 1.8);
        assert_eq!(ada.sound, "srp_core:acanra.special");
        assert_eq!(ada.mobs.len(), 4);
        assert_eq!(ada.mobs[3].id, "srp_core:sim_wolf");
        assert_eq!(ada.mobs[3].points, 2);
    }

    #[test]
    fn charge_specs_match_reference() {
        let cow = charge_spec("sim_cow").expect("InfCow charge");
        assert_eq!((cow.windup, cow.end_tick, cow.reach), (40, 80, 1));
        assert_eq!(cow.speed, 2.0);
        assert!(cow.sound.is_empty());
        let warden = charge_spec("warden").expect("Ganro charge");
        assert_eq!((warden.windup, warden.end_tick), (20, 60));
        assert_eq!(warden.speed, 3.0);
        assert!(warden.pitch_two_draws);
        let reeker = charge_spec("ada_reeker").expect("NoglaAdapted charge");
        assert_eq!(reeker.sound, "srp_core:attack.nogla");
        assert!(!reeker.pitch_two_draws);
        let nogla = charge_spec("pri_reeker").expect("Nogla charge");
        assert_eq!(nogla.speed, 2.5);
        let golem = charge_spec("hi_golem").expect("HiGolem charge");
        assert_eq!((golem.windup, golem.end_tick, golem.end_status), (20, 60, 1));
        assert!(golem.destination);
        assert!(charge_spec("heed").is_none());
    }

    #[test]
    fn pull_specs_match_reference() {
        let leer = pull_spec("airscrew").expect("Leer pull");
        assert_eq!((leer.max_border, leer.extra_shots), (5, 2));
        assert_eq!(leer.nausea_amp, 3);
        assert_eq!(leer.factor, 2.0);
        let bear = pull_spec("mar_bear").expect("Bear pull");
        assert_eq!((bear.max_border, bear.extra_shots), (6, 0));
        assert!(bear.ground_abort);
        assert!(bear.look);
        let ada = pull_spec("ada_arachnida").expect("RanracAdapted pull");
        assert_eq!((ada.max_border, ada.nausea_amp, ada.nausea_duration), (6, 5, 100));
        assert_eq!(ada.factor, 4.0);
        assert_eq!(ada.border_sound, "srp_core:attack.ranrac");
        let pri = pull_spec("pri_arachnida").expect("Ranrac pull");
        assert_eq!((pri.max_border, pri.factor), (5, 2.0));
        assert!(pull_spec("heed").is_none());
    }

    #[test]
    fn kirin_slash_geometry_matches_reference() {
        // yaw 0 / pitch 0 points +z; yaw 90 points +x; pitch 90 points down.
        let d = kirin_slash_dir(0.0, 0.0);
        assert!(d[0].abs() < 1e-9 && (d[2] - 1.0).abs() < 1e-9);
        let d = kirin_slash_dir(90.0, 0.0);
        assert!((d[0] - 1.0).abs() < 1e-9 && d[2].abs() < 1e-9);
        let d = kirin_slash_dir(0.0, 90.0);
        assert!((d[1] + 1.0).abs() < 1e-9);
        let b = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        assert!(kirin_point_in_box([0.5, 0.5, 0.5], b));
        assert!(!kirin_point_in_box([2.0, 0.5, 0.5], b));
        assert!(kirin_segment_hits_box(
            [-1.0, 0.5, 0.5],
            [2.0, 0.5, 0.5],
            b
        ));
        assert!(!kirin_segment_hits_box(
            [-1.0, 3.0, 0.5],
            [2.0, 3.0, 0.5],
            b
        ));
    }

    #[test]
    fn unrecovered_records_are_typed_complete_and_not_in_goal_table() {
        // All 10 former projectile_no_goals records now have implemented behavior.
        // This test guards that any future unrecovered record is typed, non-duplicate,
        // has no goal-table entry, and (for projectile records) is not silently dropped.
        let mut projectile = 0usize;
        let mut needs_decomp = 0usize;
        let mut ambiguous = 0usize;
        let mut seen = std::collections::HashSet::new();
        for rec in SRP_UNRECOVERED {
            assert!(seen.insert(rec.id), "duplicate unrecovered id: {}", rec.id);
            if matches!(rec.kind, UnrecoveredKind::ProjectileNoGoals) {
                assert_ne!(
                    projectile_kind(rec.id),
                    SrpProjectile::Other,
                    "unrecovered projectile id has no implemented behavior: {}",
                    rec.id
                );
            }
            assert!(
                !SRP_GOAL_TABLE.iter().any(|(id, _)| *id == rec.id),
                "unrecovered id must not appear in SRP_GOAL_TABLE: {}",
                rec.id
            );
            match rec.kind {
                UnrecoveredKind::ProjectileNoGoals => projectile += 1,
                UnrecoveredKind::MobNeedsDecomp | UnrecoveredKind::ReferenceOnlyNeedsDecomp => {
                    needs_decomp += 1
                }
                UnrecoveredKind::AmbiguousNeedsDecision => ambiguous += 1,
            }
        }
        assert_eq!((projectile, needs_decomp, ambiguous), (0, 0, 0));
    }

    #[test]
    fn parasite_death_always_applies_tier_loss() {
        // EntityParasiteBase.java:1287-1289: any parasite death loses its tier
        // value; the killer does not turn it into a gain.
        assert_eq!(parasite_death_ep_delta("srp_core:buglin"), 0);
        assert_eq!(parasite_death_ep_delta("srp_core:pri_longarms"), -10);
        assert_eq!(parasite_death_ep_delta("srp_core:anc_dreadnaut"), -1);
        assert_eq!(parasite_death_ep_delta("srp_core:beckon_si"), -3);
        assert!(!is_srp_kind_name("minecraft:player"));
        assert!(is_srp_kind_name("srp_core:buglin"));
    }

    #[test]
    fn phase_thresholds_match_reference() {
        assert_eq!(phase_from_points(0), 0);
        assert_eq!(phase_from_points(800), 0);
        assert_eq!(phase_from_points(801), 1);
        assert_eq!(phase_from_points(1_600), 1);
        assert_eq!(phase_from_points(1_601), 2);
        assert_eq!(phase_from_points(5_001), 3);
        assert_eq!(phase_from_points(30_001), 4);
        assert_eq!(phase_from_points(200_001), 5);
        assert_eq!(phase_from_points(5_000_001), 6);
        assert_eq!(phase_from_points(25_000_001), 7);
        assert_eq!(phase_from_points(500_000_001), 8);
        assert_eq!(phase_from_points(1_000_000_001), 9);
        assert_eq!(phase_from_points(1_800_000_001), 10);
        // A death penalty cannot cross below the current phase.
        assert_eq!(phase_min_points(0), i64::MIN);
        assert_eq!(phase_min_points(1), 801);
        assert_eq!(phase_min_points(2), 1_601);
    }

    #[test]
    fn parasite_death_ep_loss_tiers() {
        // Exact valueEvDeath per reference class (src/srp_tiers.rs).
        assert_eq!(tier_loss_for_kind("srp_core:buglin"), 0);
        assert_eq!(tier_loss_for_kind("srp_core:rupter"), 0);
        assert_eq!(tier_loss_for_kind("srp_core:pri_longarms"), 10);
        assert_eq!(tier_loss_for_kind("srp_core:ada_bolster"), 200);
        assert_eq!(tier_loss_for_kind("srp_core:anc_dreadnaut"), 1);
        assert_eq!(tier_loss_for_kind("srp_core:beckon_si"), 3);
        assert_eq!(tier_loss_for_kind("srp_core:beckon_siv"), 20000);
        assert_eq!(tier_loss_for_kind("srp_core:dispatcher_siv"), 20000);
        assert_eq!(tier_loss_for_kind("srp_core:sim_human"), 1);
        assert_eq!(tier_loss_for_kind("srp_core:fer_human"), 5);
    }

    #[test]
    fn phase_spawn_table_gates_by_phase() {
        // SPAWN-SPEC section 1: phase 0 has exactly one entry; each later phase
        // has its own table, never a leak of higher-tier ids into a lower phase.
        let p0 = srp_phase_spawn_table(0);
        assert_eq!(p0.len(), 1);
        assert_eq!(p0[0].0, "srp_core:buglin");
        assert!(!p0.iter().any(|e| e.0 == "srp_core:rupter"));

        let p1 = srp_phase_spawn_table(1);
        assert!(p1.iter().any(|e| e.0 == "srp_core:rupter"));
        assert!(p1.iter().any(|e| e.0 == "srp_core:worker"));
        assert!(!p1.iter().any(|e| e.0 == "srp_core:sim_human"));

        let p2 = srp_phase_spawn_table(2);
        assert!(p2.iter().any(|e| e.0 == "srp_core:sim_human"));
        assert!(p2.iter().any(|e| e.0 == "srp_core:carrier_heavy"));

        // Every staged id must be a declared srp_core entity type, so the
        // spawner never burns ticks on an id the host will refuse.
        for phase in 0..=10 {
            for entry in srp_phase_spawn_table(phase) {
                let key = entry.0.rsplit(':').next().unwrap_or(entry.0);
                assert!(
                    SRP_DECLARED.iter().any(|(name, ..)| *name == key),
                    "phase {phase} names undeclared entity {}",
                    entry.0
                );
            }
        }
    }
    #[test]
    fn breed_pair_requires_two_distinct_adults_of_same_kind() {
        let kind = "srp_core:pri_longarms";
        assert!(valid_breed_pair(1, 2, kind, kind, Some(0), Some(0)));
        assert!(
            !valid_breed_pair(1, 1, kind, kind, Some(0), Some(0)),
            "self-love must be rejected"
        );
        assert!(
            !valid_breed_pair(1, 2, kind, kind, Some(0), Some(20)),
            "a child is not a parent"
        );
        assert!(
            !valid_breed_pair(1, 2, kind, "srp_core:host", Some(0), Some(0)),
            "kinds must match"
        );
        assert!(
            !valid_breed_pair(1, 2, kind, kind, None, Some(0)),
            "unknown age is not an adult"
        );
    }

    #[test]
    fn target_candidate_filter_matches_reference_predicate() {
        assert!(attackable_kind_flags(true, false, false, false, false));
        assert!(attackable_kind_flags(false, false, false, false, false));
        assert!(!attackable_kind_flags(false, true, false, false, false));
        assert!(!attackable_kind_flags(false, false, true, false, false));
        assert!(!attackable_kind_flags(false, false, false, true, false));
        assert!(!attackable_kind_flags(false, false, false, false, true));
    }

    #[test]
    fn projectile_fuse_and_cooldown_follow_reference_classes() {
        let bomb = projectile_tuning("srp_core:pri_vermin", "srp_core:bomb");
        assert_eq!(bomb.fuse, 80);
        assert_eq!(bomb.blast, 4.0);
        let orb = projectile_tuning("srp_core:pri_yelloweye", "srp_core:orbscary");
        assert_eq!(orb.fuse, 7);
        assert_eq!(orb.damage_scale, 5.0);
        let drake = projectile_tuning("srp_core:sim_dragonhead", "srp_core:orbscary");
        assert_eq!(drake.cooldown_ticks, 15);
        assert!(!projectile_due(99, 0, 100));
        assert!(projectile_due(100, 0, 100));
    }
}

#[test]
fn beckon_stage_mapping_covers_declared_stages() {
    // ref: beckon_si..siv are pressure stages; beckon_sv goal list is recovered
    // from EntityVenkrolSV but pressure defaults deliberately stay stage IV.
    assert_eq!(beckon_stage_for_phase(6), "srp_core:beckon_si");
    assert_eq!(beckon_stage_for_phase(7), "srp_core:beckon_sii");
    assert_eq!(beckon_stage_for_phase(8), "srp_core:beckon_siv");
    // pressure defaults must not reference undeclared/unwired stage-5
    assert_eq!(coth_pressure_kind_for_phase(8), "srp_core:beckon_siv");
    assert_eq!(node_pressure_kind_for_phase(7), "srp_core:beckon_siv");
}

#[cfg(test)]
mod recovered_content_tests {
    use super::*;

    #[test]
    fn recovered_recipe_kind_decodes_and_is_read_only() {
        let kind = RecoveredRecipe;
        let json = r#"{"type":"srp_core:recovered_recipe","facts":["CommonProxy.java:210"]}"#;
        let value = CraftingRecipeKind::decode(&kind, json).unwrap();
        assert!(value.contains("CommonProxy.java:210"));
        assert_eq!(CraftingRecipeKind::write(&kind, &value).unwrap(), value);
        let grid = CraftingGrid::new(1, 1, vec![None]).unwrap();
        assert!(!CraftingRecipeKind::matches(&kind, &value, grid.clone()));
        assert!(CraftingRecipeKind::assemble(&kind, &value, grid).is_none());
    }

    #[test]
    fn projectile_timing_covers_referenced_lifetimes() {
        assert_eq!(projectile_kind("srp_core:orbvoid"), SrpProjectile::OrbVoid);
        assert_eq!(projectile_tuning("", "bomb").fuse, 80);
        assert_eq!(projectile_tuning("", "gore").fuse, 200);
        assert_eq!(projectile_tuning("", "orbvoid").fuse, 8);
        assert_eq!(projectile_tuning("", "orbscary").fuse, 7);
        assert_eq!(projectile_tuning("", "cloudtoxic").fuse, 65);
        assert_eq!(projectile_tuning("", "scent").fuse, 600);
        assert_eq!(projectile_tuning("", "remain").fuse, 400);
        assert_eq!(projectile_tuning("", "meteor").fuse, u32::MAX);
        assert_eq!(projectile_tuning("", "biomass").fuse, u32::MAX);
        assert!(!projectile_due(79, 0, 80));
        assert!(projectile_due(80, 0, 80));
        assert!(!projectile_due(u64::MAX, 0, u32::MAX));
    }

    #[test]
    fn orb_and_scent_pulses_use_reference_values() {
        assert_eq!(ORB_PULSE_TICKS, 10);
        assert_eq!(VOID_PULL_STRENGTH, 0.2);
        assert_eq!(orb_damage_value(2.0), 10.0);
        assert_eq!(projectile_tuning("", "orbboom").fuse, 7);
        assert_eq!(projectile_tuning("", "orbscary").fuse, 7);
        assert_eq!(projectile_tuning("", "orbvoid").fuse, 8);
        assert_eq!(SCENT_LIFE_TICKS, 600);
        assert_eq!(SCENT_HOST_STAGE_TICK, 300);
        assert_eq!(SCENT_BLINDNESS_AMPLIFIER, 3);
        assert_eq!(scent_blindness_duration(320), 320);
        assert_eq!(scent_blindness_duration(600), 600);
        assert_eq!(VOID_DAMAGE_RADIUS, 25.0);
        assert_eq!(VOID_PULL_RADIUS, 40.0);
        assert_eq!(
            orb_lifecycle(SrpProjectile::OrbScary, "srp_core:buglin"),
            (40, 7, 45)
        );
        assert_eq!(
            orb_lifecycle(SrpProjectile::OrbBoom, "srp_core:buglin"),
            (40, 7, 5)
        );
        assert_eq!(
            orb_lifecycle(SrpProjectile::OrbVoid, "srp_core:buglin"),
            (40, 7, 90)
        );
        // Per-tier start/ignite from the owning EntityP* class.
        assert_eq!(
            orb_lifecycle(SrpProjectile::OrbScary, "srp_core:pri_longarms"),
            (11, 30, 45)
        );
        assert_eq!(
            orb_lifecycle(SrpProjectile::OrbScary, "srp_core:ada_longarms"),
            (16, 15, 45)
        );
        // EntityKirin.java:464: fuse 8, waitStart 80.
        assert_eq!(
            orb_lifecycle(SrpProjectile::OrbVoid, "srp_core:kirin"),
            (80, 8, 90)
        );
    }

    #[test]
    fn scent_tags_one_host_once_and_dimension_fallback_is_explicit() {
        assert!(scent_should_select_host(300, 0));
        assert!(scent_should_select_host(320, 0));
        assert!(
            !scent_should_select_host(320, 42),
            "tagged host must not be re-buffed"
        );
        assert!(!scent_should_select_host(299, 0));
        assert!(!scent_should_select_host(600, 0));
        assert_eq!(
            dimension_or_fallback(Some("minecraft:the_end".to_string()), 7),
            "minecraft:the_end"
        );
        assert_eq!(dimension_or_fallback(None, 7), "minecraft:overworld");
        assert!(report_bool("test success", true));
        assert!(!report_bool("test refusal", false));
    }

    #[test]
    fn launch_motion_matches_bomb_and_meteor_constructors() {
        let (velocity, acceleration) = launch_motion(SrpProjectile::Bomb, 1, 7, [0.0; 3], [0.0; 3]);
        assert_eq!(velocity[1], 0.2);
        assert!(velocity[0].abs() <= 0.02 && velocity[2].abs() <= 0.02);
        assert_eq!(acceleration, [0.0; 3]);
        let (velocity, acceleration) =
            launch_motion(SrpProjectile::Meteor, 1, 7, [0.0; 3], [3.0, 4.0, 0.0]);
        assert_eq!(velocity, [0.0; 3]);
        assert!((acceleration[0] - 0.06).abs() < 1e-9);
        assert!((acceleration[1] - 0.08).abs() < 1e-9);
    }

    #[test]
    fn staged_structures_have_palette_states_and_rotate_cells() {
        assert_eq!(SRP_STRUCTURES.len(), 55);
        assert_eq!(
            SRP_STRUCTURES
                .iter()
                .map(|def| def.blocks.len())
                .sum::<usize>(),
            12_030
        );
        let ball = find_structure(&format!("srp_core:{}", "ball")).expect("staged structure");
        assert_eq!(ball.size, [7, 10, 7]);
        assert_eq!(structure_rotation_pos(ball.size, 0, 0, 0, 0), [0, 0, 0]);
        assert_eq!(structure_rotation_pos(ball.size, 0, 0, 0, 1), [6, 0, 0]);
        assert_eq!(structure_rotation_pos(ball.size, 0, 0, 0, 2), [6, 0, 6]);
        assert_eq!(structure_rotation_pos(ball.size, 0, 0, 0, 3), [0, 0, 6]);
        assert!(
            SRP_STRUCTURES
                .iter()
                .any(|def| def.palettes[0] != def.palettes[1]),
            "no palette was rotated for a quarter turn"
        );
        for def in SRP_STRUCTURES {
            assert!(!def.blocks.is_empty(), "no cells in staged structure");
            for palette in def.palettes {
                assert_eq!(palette.len(), def.palettes[0].len());
                assert!(
                    palette.iter().all(|state| !state.is_empty()),
                    "unresolved palette slot"
                );
            }
        }
    }
}

#[cfg(test)]
mod natural_structure_tests {
    use super::*;

    #[test]
    fn natural_site_is_deterministic_and_stays_in_the_annulus() {
        let first = natural_candidate(7_391, [12, -9], 0).expect("site");
        assert_eq!(
            first,
            natural_candidate(7_391, [12, -9], 0).expect("same site")
        );
        assert_ne!(
            first,
            natural_candidate(7_392, [12, -9], 0).expect("other seed")
        );
        let mut ids = HashSet::new();
        let mut rotations = HashSet::new();
        for rx in -3..3 {
            for rz in -3..3 {
                let chunk = [rx * 11, rz * 7];
                for attempt in 0..NATURAL_ATTEMPTS {
                    let Some(c) = natural_candidate(7_391, chunk, attempt) else {
                        continue;
                    };
                    let dx = c.origin[0] + c.size[0] / 2 - (chunk[0] * 16 + 8);
                    let dz = c.origin[2] + c.size[2] / 2 - (chunk[1] * 16 + 8);
                    let d2 = dx * dx + dz * dz;
                    assert!(
                        d2 >= NATURAL_MIN_DISTANCE * NATURAL_MIN_DISTANCE,
                        "too close: {d2}"
                    );
                    assert!(
                        d2 <= NATURAL_MAX_DISTANCE * NATURAL_MAX_DISTANCE,
                        "too far: {d2}"
                    );
                    assert!(c.rot < 4);
                    ids.insert(c.id);
                    rotations.insert(c.rot);
                }
            }
        }
        assert!(
            ids.len() >= 2,
            "regions must not all pick the same structure"
        );
        assert_eq!(rotations.len(), 4, "all quarter turns must be reachable");
    }

    #[test]
    fn natural_index_enforces_eight_chunk_spacing_and_dedup() {
        let origin = [100, 64, 100];
        let near = PlacedStructure {
            id: "srp_core:harlequin_rock_01".into(),
            region: [0, 0],
            origin: [180, 64, 100],
            rot: 0,
        };
        let far = PlacedStructure {
            id: "srp_core:harlequin_ruin_01".into(),
            region: [1, 0],
            origin: [228, 64, 100],
            rot: 1,
        };
        assert!(
            !natural_spacing_ok(&[near.clone()], origin),
            "80 blocks is too close"
        );
        assert!(
            !natural_spacing_ok(&[near.clone(), near], origin),
            "duplicate must be refused"
        );
        assert!(
            natural_spacing_ok(&[far], origin),
            "128 blocks is the allowed spacing"
        );
    }

    #[test]
    fn natural_rotation_keeps_every_staged_cell_inside_its_footprint() {
        for def in SRP_STRUCTURES {
            for rot in 0..4 {
                let (w, d) = if rot % 2 == 1 {
                    (def.size[2], def.size[0])
                } else {
                    (def.size[0], def.size[2])
                };
                for &(x, y, z, _) in def.blocks {
                    let p = structure_rotation_pos(def.size, x, y, z, rot);
                    assert!(
                        (0..w).contains(&p[0]) && (0..d).contains(&p[2]),
                        "{} rot={rot} cell={p:?} footprint={w}x{d}",
                        def.id
                    );
                    assert!(
                        (0..def.size[1]).contains(&p[1]),
                        "{} y outside height",
                        def.id
                    );
                }
            }
        }
    }

    #[test]
    fn natural_cell_filter_knows_air_and_liquid() {
        assert!(natural_air_like("minecraft:air"));
        assert!(natural_air_like("minecraft:cave_air"));
        assert!(!natural_air_like("minecraft:stone"));
        assert!(natural_liquid("minecraft:water[level=1]"));
        assert!(natural_liquid("minecraft:lava[level=0]"));
        assert!(!natural_liquid("minecraft:grass_block[snowy=false]"));
    }
}

#[cfg(test)]
mod orb_effect_tests {
    use super::*;

    #[test]
    fn orb_effect_arrays_are_recovered_and_well_formed() {
        // SRPConfigMobs.shycoOrbEffects, consumed by EntityPMalleable.scaryOrbEffect.
        let rows = srp_orb_effects::orb_effects_for("srp_core:pri_longarms").expect("shyco rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].effect, rows[0].duration_seconds, rows[0].amplifier),
            ("minecraft:hunger", 15, 1)
        );
        assert!(srp_orb_effects::orb_effects_for("srp_core:ada_longarms").is_some());
        assert!(srp_orb_effects::orb_effects_for("not_a_mob").is_none());
        for (entity, list) in srp_orb_effects::SRP_ORB_EFFECTS {
            assert!(!list.is_empty(), "{entity}");
            for e in *list {
                assert!(e.target <= 2, "{entity}");
                assert!(e.duration_seconds > 0, "{entity}");
                assert!(!e.effect.is_empty(), "{entity}");
            }
        }
    }
}

#[cfg(test)]
mod nexus_bar_tests {
    use super::*;

    #[test]
    fn only_stage_four_nexus_kinds_get_entity_bars() {
        for kind in [
            "srp_core:beckon_siv",
            "srp_core:dispatcher_siv",
            "srp_core:rooter_siv",
        ] {
            assert!(is_nexus_siv(kind), "{kind}");
        }
        for kind in [
            "srp_core:beckon_siii",
            "srp_core:sim_human",
            "minecraft:zombie",
        ] {
            assert!(!is_nexus_siv(kind), "{kind}");
        }
        assert!(nexus_bar_id(7).ends_with("nexus_7"));
    }
}

#[cfg(test)]
mod nexus_grow_tests {
    use super::*;

    #[test]
    fn nexus_ladder_and_grow_gates_match_reference() {
        assert_eq!(nexus_stage("srp_core:beckon_si"), Some(1));
        assert_eq!(nexus_stage("srp_core:beckon_siv"), Some(4));
        assert_eq!(nexus_stage("srp_core:dispatcher_siii"), Some(3));
        assert_eq!(nexus_stage("srp_core:rooter_sii"), Some(2));
        assert_eq!(nexus_stage("srp_core:dispatcherten"), None);
        assert_eq!(nexus_stage("srp_core:sim_human"), None);
        assert_eq!(
            nexus_next_id("srp_core:beckon_siii"),
            Some("srp_core:beckon_siv")
        );
        assert_eq!(nexus_next_id("srp_core:beckon_siv"), None);
        assert_eq!(nexus_grow_penalty(1), 1.0);
        assert_eq!(nexus_grow_penalty(3), 0.95);
        assert_eq!(nexus_grow_penalty(4), 0.0);
        assert!((240..=300).contains(&nexus_needed_ticks(5, 1)));
        assert!((600..=1200).contains(&nexus_needed_ticks(5, 3)));
    }
}

#[cfg(test)]
mod advancement_tests {
    use super::*;

    #[test]
    fn hunt_window_and_nexus_advancements_match_reference() {
        assert_eq!(hunt_after_kill(None, 100), (100, 1));
        assert_eq!(hunt_after_kill(Some((100, 1)), 200), (100, 2));
        assert_eq!(hunt_after_kill(Some((100, 49)), 24_100), (100, 50));
        // More than 24000 ticks later restarts the window.
        assert_eq!(hunt_after_kill(Some((100, 50)), 24_101), (24_101, 1));
        assert_eq!(
            advancement_for_nexus_join("srp_core:beckon_siv"),
            Some(("srp_core:monument", "detected_beckon_siv"))
        );
        assert_eq!(
            advancement_for_nexus_join("srp_core:dispatcher_siv"),
            Some(("srp_core:qliphoth_overload", "detected_dispatcher_siv"))
        );
        assert_eq!(advancement_for_nexus_join("srp_core:beckon_siii"), None);
    }
}

#[cfg(test)]
mod beckon_table_tests {
    use super::*;

    #[test]
    fn beckon_stage_one_uses_the_reference_table_and_point_budget() {
        assert_eq!(beckon_pick(1, 1, 0, false, 0), Some("srp_core:rupter"));
        assert_eq!(beckon_pick(5, 1, 0, false, 0), None); // no stage-5 table
        for _ in 0..4 {
            assert!(beckon_pick(1, 9, 0, false, 0).is_some());
        }
        assert_eq!(beckon_pick(1, 9, 0, false, 0), None); // total 4 spent
                                                          // A refill window restores the budget.
        assert!(beckon_pick(1, 9, 601, false, 0).is_some());
    }
}

#[cfg(test)]
mod coth_immunity_tests {
    use super::*;

    #[test]
    fn coth_immune_list_matches_reference() {
        for kind in [
            "minecraft:creeper",
            "minecraft:skeleton_horse",
            "minecraft:snow_golem",
            "minecraft:shulker",
            "wyrmsofnyrus:crawler",
            "srrevenants:any",
        ] {
            assert!(coth_immune(kind), "{kind}");
        }
        for kind in ["minecraft:zombie", "minecraft:pig", "srp_core:sim_human"] {
            assert!(!coth_immune(kind), "{kind}");
        }
    }
}

#[cfg(test)]
mod scent_table_tests {
    use super::*;

    #[test]
    fn scent_level_follows_danger_thresholds() {
        assert_eq!(srp_scent_tables::level_for_danger(0).level, 0);
        assert_eq!(srp_scent_tables::level_for_danger(9).level, 0);
        assert_eq!(srp_scent_tables::level_for_danger(10).level, 1);
        assert_eq!(srp_scent_tables::level_for_danger(25).level, 2);
        assert_eq!(srp_scent_tables::level_for_danger(149).level, 3);
        assert_eq!(srp_scent_tables::level_for_danger(150).level, 5);
        assert_eq!(srp_scent_tables::level_for_danger(500).level, 8);
    }
}

#[cfg(test)]
mod nexus_track_tests {
    use super::*;

    #[test]
    fn rooter_aura_matches_reference_stage_table() {
        // (scan_range, effect_range, cooldown_ticks, limit, amplifier)
        assert_eq!(rooter_aura(1), (20.0, 20.0, 240, 3, 0));
        assert_eq!(rooter_aura(2), (32.0, 30.0, 200, 4, 1));
        assert_eq!(rooter_aura(3), (48.0, 40.0, 160, 5, 2));
        assert_eq!(rooter_aura(4), (128.0, 56.0, 120, 6, 3));
        assert_eq!(rooter_aura(0), (56.0, 56.0, 120, 6, 0));
        assert!(is_nexus_kind_name("srp_core:rooter_sii"));
        assert!(is_nexus_kind_name("srp_core:beckon_siv"));
        assert!(!is_nexus_kind_name("srp_core:sim_human"));
    }
}

#[cfg(test)]
mod nexus_stage_behavior_tests {
    use super::*;

    #[test]
    fn beckon_stage_config_matches_reference_config() {
        // SRPConfigMobs.java:976-1022; cooldown seconds * 20.
        let si = beckon_stage_config(1);
        assert_eq!((si.limit, si.cooldown, si.total), (4, 200, 4));
        let sii = beckon_stage_config(2);
        assert_eq!((sii.limit, sii.cooldown, sii.total), (3, 240, 9));
        let siii = beckon_stage_config(3);
        assert_eq!((siii.limit, siii.cooldown, siii.total), (2, 280, 12));
        let siv = beckon_stage_config(4);
        assert_eq!((siv.limit, siv.cooldown, siv.total), (4, 160, 12));
        for stage in 1..=4 {
            let c = beckon_stage_config(stage);
            assert_eq!(c.ca_min, 4);
        }
        assert!((beckon_stage_config(1).ca_extra - 0.5).abs() < 1e-9);
        assert!((beckon_stage_config(3).ca_extra - 0.35).abs() < 1e-9);
    }

    #[test]
    fn beckon_ca_handshake_drains_extra_then_cools_down() {
        // EntityAIVenkrolSummon.java:96-175 with stage-1 config (limit 4,
        // CA min 4, extra 0.5): nearby 4 -> flag, extraM = 2.
        let cfg = beckon_stage_config(1);
        let mut st = BeckonCa::default();
        let mut main = 0;
        let mut extra = 0;
        let mut unlocked = false;
        for _ in 0..200 {
            let act = beckon_ca_tick(&mut st, cfg, 4, true, 1);
            if act.summon_main {
                main += 1;
            }
            if act.summon_extra {
                extra += 1;
            }
            if act.unlock_nearby {
                unlocked = true;
                break;
            }
        }
        assert_eq!(main, 4);
        assert_eq!(extra, 2);
        assert!(unlocked);
        assert_eq!(st.attack_timer, -cfg.cooldown);
        assert_eq!(st.limit, 0);
        assert!(!st.flag);
    }

    #[test]
    fn beckon_ca_without_collective_attack_unlocks_after_limit() {
        // nearby 3 < CA minimum 4 -> flag false, so the reset is immediate
        // after the fourth main summon (EntityAIVenkrolSummon.java:170-174).
        let cfg = beckon_stage_config(1);
        let mut st = BeckonCa::default();
        let mut main = 0;
        let mut extra = 0;
        let mut unlocked = false;
        for _ in 0..200 {
            let act = beckon_ca_tick(&mut st, cfg, 3, true, 1);
            if act.summon_main {
                main += 1;
            }
            if act.summon_extra {
                extra += 1;
            }
            if act.unlock_nearby {
                unlocked = true;
                break;
            }
        }
        assert_eq!(main, 4);
        assert_eq!(extra, 0);
        assert!(unlocked);
    }

    #[test]
    fn beckon_ca_lock_releases_after_200_ticks() {
        // EntityAIVenkrolSummon.java:73-78: a locked beckon drains to -200
        // then resumes at -cooldown.
        let cfg = beckon_stage_config(2);
        let mut st = BeckonCa {
            locked: true,
            attack_timer: -1,
            ..BeckonCa::default()
        };
        for _ in 0..198 {
            let act = beckon_ca_tick(&mut st, cfg, 0, true, 1);
            assert!(!act.summon_main);
        }
        assert!(st.locked);
        let _ = beckon_ca_tick(&mut st, cfg, 0, true, 1);
        assert!(!st.locked);
        assert_eq!(st.attack_timer, -cfg.cooldown);
    }

    #[test]
    fn beckon_ca_failed_spawn_returns_the_limit_slot() {
        let mut st = BeckonCa {
            limit: 2,
            ..BeckonCa::default()
        };
        beckon_ca_commit(&mut st, false);
        assert_eq!(st.limit, 1);
        beckon_ca_commit(&mut st, true);
        assert_eq!(st.limit, 1);
    }

    #[test]
    fn dispatcher_storage_conversions_match_reference() {
        // EntityPDispatcher.java:50-146 plus the subclass upgrade flags:
        // EntityDod.java:90-111 (SI), EntityDodSII.java:94-115,
        // EntityDodSIII.java:94-115.
        let mut s = DispatcherStore::default();
        assert!(dispatcher_store_apply(&mut s, "srp_core:buglin", 1, 0));
        assert_eq!(s.mobs, vec!["srp_core:rupter".to_string()]);
        // SI upgrades only Lodo: Mudo is stored as itself by storeAll.
        assert!(dispatcher_store_apply(&mut s, "srp_core:rupter", 1, 0));
        assert_eq!(s.mobs[1], "srp_core:rupter");
        // SIII upgrades Mudo -> Mangler.
        assert!(dispatcher_store_apply(&mut s, "srp_core:rupter", 3, 0));
        assert_eq!(s.mobs[2], "srp_core:mangler");
        assert!(dispatcher_store_apply(&mut s, "srp_core:mangler", 3, 0));
        assert_eq!(s.mangler, 1);
        // MovingFlesh: SI stores it as-is; SII turns two bodies into one primitive.
        let mut f = DispatcherStore::default();
        assert!(dispatcher_store_apply(&mut f, "srp_core:movingflesh", 1, 0));
        assert_eq!(f.flesh, 0);
        assert_eq!(f.mobs.len(), 1);
        let mut f2 = DispatcherStore::default();
        assert!(dispatcher_store_apply(
            &mut f2,
            "srp_core:movingflesh",
            2,
            0
        ));
        assert_eq!(f2.mobs.len(), 0);
        assert!(dispatcher_store_apply(
            &mut f2,
            "srp_core:movingflesh",
            2,
            0
        ));
        assert_eq!(f2.mobs, vec![dispatcher_prim(0).to_string()]);
        // Four assimilated mobs collapse into one primitive at SII+.
        let mut i = DispatcherStore::default();
        for _ in 0..3 {
            assert!(dispatcher_store_apply(&mut i, "srp_core:sim_human", 2, 0));
        }
        assert_eq!(i.inf, 3);
        assert_eq!(i.mobs.len(), 3);
        assert!(dispatcher_store_apply(&mut i, "srp_core:sim_human", 2, 0));
        assert_eq!(i.inf, 0);
        assert_eq!(i.mobs, vec![dispatcher_prim(0).to_string()]);
        // Six crude forms make one heed. Each small form is one crude point
        // and one stored name (EntityPDispatcher.java:99-125).
        let mut c = DispatcherStore::default();
        for _ in 0..6 {
            assert!(dispatcher_store_apply(
                &mut c,
                "srp_core:incompleteform_small",
                2,
                0
            ));
        }
        assert_eq!(c.crude, 0);
        assert_eq!(c.mobs, vec!["srp_core:heed".to_string()]);
        // A medium form stores two crude points but only one name, so three of
        // them (6 points, 3 names) cannot complete the heed conversion.
        let mut m = DispatcherStore::default();
        for _ in 0..3 {
            assert!(dispatcher_store_apply(
                &mut m,
                "srp_core:incompleteform_medium",
                2,
                0
            ));
        }
        assert_eq!(m.crude, 0);
        // The reference removes the incompleteform names it finds even when
        // fewer than six exist, and only adds heed at six.
        assert!(m.mobs.is_empty());
        // storeAll keeps every other parasite under its own name.
        assert!(dispatcher_store_apply(
            &mut c,
            "srp_core:carrier_light",
            2,
            0
        ));
        assert_eq!(c.mobs.last().unwrap(), "srp_core:carrier_light");
    }

    #[test]
    fn dispatcher_take_stored_adjusts_counters() {
        // EntityPDispatcher.java:235-255.
        let mut s = DispatcherStore {
            mobs: vec!["srp_core:sim_human".to_string()],
            inf: 1,
            ..DispatcherStore::default()
        };
        assert_eq!(
            dispatcher_take_stored(&mut s, 0),
            Some("srp_core:sim_human".to_string())
        );
        assert_eq!(s.inf, 0);
        assert!(s.mobs.is_empty());
        assert_eq!(dispatcher_take_stored(&mut s, 0), None);
    }

    #[test]
    fn dispatcher_stage_caps_and_effects_match_reference() {
        // SRPConfigMobs.java:1026,1033,1040,1047; :1029-1050.
        assert_eq!(dispatcher_active_cap(1), 3);
        assert_eq!(dispatcher_active_cap(2), 5);
        assert_eq!(dispatcher_active_cap(3), 7);
        assert_eq!(dispatcher_active_cap(4), 9);
        assert_eq!(dod_effects(1).len(), 4);
        assert_eq!(dod_effects(2).len(), 5);
        assert_eq!(dod_effects(3).len(), 6);
        assert_eq!(dod_effects(4).len(), 7);
        assert_eq!(dod_effects(1)[0], ("minecraft:speed", 100, 0));
        assert_eq!(dod_effects(4)[5], ("srp_core:link", 500, 3));
    }

    #[test]
    fn colony_grid_snap_matches_find_number_multiple_of() {
        // ParasiteEventWorld.java:215-230 with the 26-block colony grid.
        assert_eq!(find_number_multiple_of(13, 26), 26);
        assert_eq!(find_number_multiple_of(-13, 26), -26);
        assert_eq!(find_number_multiple_of(12, 26), 0);
        assert_eq!(find_number_multiple_of(38, 26), 26);
        assert_eq!(find_number_multiple_of(0, 26), 0);
    }

    #[test]
    fn heart_biome_type_and_biome_family_match_reference() {
        // EntityVenkrolSIV.java:315-319.
        assert_eq!(heart_biome_type(true), 3);
        assert_eq!(heart_biome_type(false), 1);
        assert!(biome_is_cold_or_dry("minecraft:ice_plains"));
        assert!(biome_is_cold_or_dry("minecraft:desert"));
        assert!(biome_is_cold_or_dry("minecraft:cold_taiga"));
        assert!(!biome_is_cold_or_dry("minecraft:plains"));
        assert!(!biome_is_cold_or_dry("minecraft:jungle"));
    }

    #[test]
    fn node_and_colony_unlock_gates_match_reference() {
        // ParasiteEventWorld.java:104-110,184-190 with the port defaults.
        assert!(node_creation_unlocked(NODE_PHASE_UNLOCK, 0));
        assert!(node_creation_unlocked(0, DEVE_NODES_USE));
        assert!(node_creation_unlocked(3, 0)); // venkrolNode default true
        assert!(colony_creation_unlocked(COLONY_PHASE_UNLOCK, 0));
        assert!(colony_creation_unlocked(0, DEVE_COLONIES_USE));
        assert!(colony_creation_unlocked(3, 0)); // dodColony default true
    }

    #[test]
    fn stable_permille_stays_in_range() {
        for i in 0..64u64 {
            let v = stable_permille("venkrol_siv", [i, i * 7, 11]);
            assert!(v < 1000);
        }
        assert!(primitive_kinds().iter().all(|k| k.starts_with("pri_")));
        assert!(!primitive_kinds().is_empty());
    }

    fn evo(phase: i32, points: i32) -> EvolutionState {
        EvolutionState {
            phase,
            points,
            ..EvolutionState::default()
        }
    }

    #[test]
    fn evolution_advance_is_strict_and_regression_is_inclusive() {
        // SRPSaveData.java:904,916: exactly 800 keeps phase 1; 799 demotes.
        let mut s = evo(1, 900);
        evolution_check_kills(&mut s, 800, 0);
        assert_eq!(s.phase, 1);
        let mut s = evo(1, 900);
        evolution_check_kills(&mut s, 799, 0);
        assert_eq!(s.phase, 0);
        // Strict `>` promotion: 800 does not reach phase 1 from phase 0.
        let mut s = evo(0, 0);
        evolution_check_kills(&mut s, 800, 0);
        assert_eq!(s.phase, 0);
        let mut s = evo(0, 0);
        evolution_check_kills(&mut s, 801, 0);
        assert_eq!(s.phase, 1);
        // Exactly 5000 keeps phase 2 (>=), 5001 promotes to 3 (>).
        let mut s = evo(2, 5_000);
        evolution_check_kills(&mut s, 5_000, 0);
        assert_eq!(s.phase, 2);
        let mut s = evo(2, 5_000);
        evolution_check_kills(&mut s, 5_001, 0);
        assert_eq!(s.phase, 3);
    }

    #[test]
    fn evolution_cascades_upward_and_stops_at_ten() {
        // SRPSaveData.java:1013-1015: one award can jump several phases.
        let mut s = evo(-1, -50);
        evolution_check_kills(&mut s, 5_001, 0);
        assert_eq!(s.phase, 3);
        let mut s = evo(-1, -50);
        evolution_check_kills(&mut s, 2_100_000_000, 0);
        assert_eq!(s.phase, 10);
        assert_eq!(s.points, -50); // checkKills never writes points
    }

    #[test]
    fn evolution_cooldown_blocks_until_delay_elapsed_and_choice3_bypasses() {
        // SRPSaveData.java:805-808,857-891; phase 1 delay is 4000 s.
        let mut s = evo(0, 800);
        evolution_check_kills(&mut s, 801, 100);
        assert_eq!(s.phase, 1);
        assert_eq!(s.cooldown_until, 100 + 4000 * 20);
        let mut blocked = s;
        assert!(!evolution_apply(
            &mut blocked,
            100,
            true,
            false,
            None,
            1,
            100 + 79_999
        ));
        assert_eq!(blocked, s);
        let mut allowed = s;
        assert!(evolution_apply(
            &mut allowed,
            100,
            true,
            false,
            None,
            1,
            100 + 80_000
        ));
        assert_eq!(allowed.points, 900);
        let mut bypass = s;
        assert!(evolution_apply(&mut bypass, 10, true, false, None, 3, 101));
        assert_eq!(bypass.points, 900); // choice 3 multiplies by 10
        assert_eq!(bypass.phase, 1);
    }

    #[test]
    fn evolution_point_cap_and_phase_lock() {
        // SRPConfigSystems.java:473; SRPSaveData.java:801-804,837-839.
        let mut s = evo(9, 1_700_000_000);
        assert!(evolution_apply(&mut s, i32::MAX, true, true, None, 1, 0));
        assert_eq!(s.points, 2_100_000_000);
        assert_eq!(s.phase, 10);
        let mut locked = evo(-2, -200);
        assert!(!evolution_apply(&mut locked, 500, true, true, None, 1, 0));
        assert_eq!(locked, evo(-2, -200));
        let mut no_gain = EvolutionState {
            can_gain: false,
            ..evo(-1, -300)
        };
        assert!(!evolution_apply(&mut no_gain, 50, true, true, None, 1, 0));
        let mut no_loss = EvolutionState {
            can_loss: false,
            ..evo(2, 1_000)
        };
        assert!(!evolution_apply(&mut no_loss, -50, true, true, None, 1, 0));
    }

    #[test]
    fn evolution_death_penalty_cannot_regress() {
        // EntityParasiteBase.java:1287-1289 passes canChangePhase=false;
        // SRPSaveData.java:831-833 clamps at the current phase threshold.
        let mut s = evo(2, 1_700);
        assert!(evolution_apply(
            &mut s, -1_000_000, false, false, None, 1, 0
        ));
        assert_eq!(s.points, 1_600); // needed_points(2)
        assert_eq!(s.phase, 2);
    }

    #[test]
    fn evolution_persistence_roundtrip_and_migration() {
        let st = EvolutionState {
            phase: 4,
            points: 33_333,
            cooldown_until: 12_345,
            can_gain: false,
            can_loss: true,
            eiv_health: 777,
            eiv_area: 888,
            generation: 3,
            generation_time: 99_999,
        };
        let line = evolution_state_line("minecraft:overworld", &st, 0);
        let (dim, back) = parse_evolution_state_line(line.trim_end()).unwrap();
        assert_eq!(dim, "minecraft:overworld");
        assert_eq!(back, st);
        // Old single-counter file -> overworld record.
        let m = evolution_migrate_overworld(Some(5_001), None);
        assert_eq!((m.phase, m.points), (3, 5_001));
        let m = evolution_migrate_overworld(Some(123), Some(7));
        assert_eq!((m.phase, m.points), (7, 123));
    }

    #[test]
    fn evolution_configured_starts_match_reference() {
        // SRPConfigSystems.java:152 with SRPSaveData.java:298-312.
        let o = evolution_configured_start("minecraft:overworld");
        assert_eq!((o.phase, o.points), (0, 0));
        let n = evolution_configured_start("minecraft:the_nether");
        assert_eq!((n.phase, n.points), (-1, -50));
        let e = evolution_configured_start("minecraft:the_end");
        assert_eq!((e.phase, e.points), (-1, -100));
        assert_eq!(evolution_configured_start("dim:270").points, -300);
        // Defaults: SRPConfigSystems.java:475-476.
        let d = evolution_configured_start("minecraft:custom");
        assert_eq!(
            (d.phase, d.points, d.can_gain, d.can_loss),
            (-1, -300, true, true)
        );
    }

    #[test]
    fn eiv_growth_and_caps_match_reference() {
        // SRPWorldData.java:575-591; SRPConfigWorld.java:178-181.
        let mut o = Origin {
            pos: [0, 64, 0],
            radius: 200,
            health: 350,
        };
        origin_grow(&mut o, 0);
        assert_eq!((o.radius, o.health), (470, 491)); // 200*2.35, 350+470*0.3
        let mut o = Origin {
            pos: [0, 64, 0],
            radius: 200,
            health: 350,
        };
        origin_grow(&mut o, 10);
        assert_eq!((o.radius, o.health), (600, 950)); // 200*3.0, 350+600*1.0
        let mut o = Origin {
            pos: [0, 64, 0],
            radius: 190_000,
            health: 1_999_990_000,
        };
        origin_grow(&mut o, 0);
        assert_eq!(o.radius, 200_000);
        assert_eq!(o.health, 2_000_000_000);
    }

    #[test]
    fn eiv_placement_and_envelope_rules() {
        let list = [Origin {
            pos: [0, 64, 0],
            radius: 200,
            health: 350,
        }];
        // SRPWorldData.java:471-479: 10000 is still too close (inclusive).
        assert!(!origin_can_place(&list, [10_000, 64, 0]));
        assert!(origin_can_place(&list, [10_001, 64, 0]));
        // SRPWorldData.java:556-573: inside the radius.
        assert!(origin_within(&list, [150.0, 64.0, 0.0]));
        assert!(!origin_within(&list, [201.0, 64.0, 0.0]));
        assert_eq!(origin_sum(&list), (350, 200));
        let multi = [
            Origin {
                pos: [0, 64, 0],
                radius: 200,
                health: 350,
            },
            Origin {
                pos: [20_000, 64, 0],
                radius: 100,
                health: 50,
            },
        ];
        assert_eq!(origin_sum(&multi), (400, 300));
    }

    #[test]
    fn phase_origin_and_vector_caps_match_reference() {
        // SRPWorldData.java:426-469; SRPCommandEvolution.java:409-446.
        assert_eq!(
            [
                phase_origin_cap(-1),
                phase_origin_cap(0),
                phase_origin_cap(1)
            ],
            [1, 1, 2]
        );
        assert_eq!(
            [
                phase_origin_cap(5),
                phase_origin_cap(8),
                phase_origin_cap(10)
            ],
            [4, 5, 5]
        );
        assert_eq!(phase_origin_cap(-2), 0);
        assert_eq!(
            [phase_vector_point_cap(-1), phase_vector_point_cap(0)],
            [50, 100]
        );
        assert_eq!(phase_vector_point_cap(9), 150_000_000);
        assert_eq!(phase_vector_point_cap(10), i32::MAX);
    }

    #[test]
    fn area_effect_rows_parse_like_the_reference_config() {
        assert_eq!(
            parse_area_effect("30;1;minecraft:regeneration"),
            Some((600, 1, "minecraft:regeneration"))
        );
        assert_eq!(
            parse_area_effect("60;2;srp_core:foster"),
            Some((1200, 2, "srp_core:foster"))
        );
        assert_eq!(parse_area_effect("30;1"), None);
        assert_eq!(parse_area_effect("x;1;minecraft:regeneration"), None);
    }

    #[test]
    fn area_effect_table_rows_parse() {
        for (id, cooldown, range, effects) in SRP_AREA_EFFECT_GOALS {
            assert!(*cooldown > 0 && *range > 0.0, "{id}");
            assert!(!effects.is_empty(), "{id}");
            for raw in *effects {
                assert!(parse_area_effect(raw).is_some(), "{id}: {raw}");
            }
        }
    }

    #[test]
    fn area_effect_timer_fires_at_sixty_then_once_per_cooldown() {
        let mut goal = SrpAreaEffectGoal {
            cooldown: 600,
            timer: 0,
        };
        let mut fires = Vec::new();
        for tick in 1..=1300 {
            if goal.tick_timer() {
                fires.push(tick);
            }
        }
        assert_eq!(fires, vec![60, 660, 1260]);
    }

    #[test]
    fn flight_air_walks_match_the_reference_helpers() {
        let solid = |ground: i32| move |y: i32| y > ground;
        // Ceiling walk: three air blocks below reach past limit 2.
        assert!(flight_how_much_neg(8, 1, 2, &solid(5)));
        // Ground within the limit stops it.
        assert!(!flight_how_much_neg(8, 1, 2, &solid(7)));
        // Floor walk: ground at most limit+1 blocks below.
        assert!(flight_how_much_pos(8, 1, 2, &solid(7)));
        assert!(!flight_how_much_pos(8, 1, 2, &solid(5)));
        // The world bottom is never ground.
        assert!(!flight_how_much_pos(0, 1, 2, &solid(-5)));
    }

    #[test]
    fn flight_limit_table_matches_goal_rows() {
        for (id, _, limit, _) in SRP_FLIGHT_LIMITS {
            assert!(*limit >= 0, "{id}");
        }
        // The explicit goal rows and the parameter table carry the same
        // priorities for every entity (some entities have two at one priority).
        for (id, entries) in SRP_GOAL_TABLE {
            let mut rows: Vec<i32> = entries
                .iter()
                .filter(|(intent, _, _)| *intent == SrpIntent::FlightLimit)
                .map(|(_, priority, _)| *priority)
                .collect();
            let mut table: Vec<i32> = SRP_FLIGHT_LIMITS
                .iter()
                .filter(|(k, ..)| k == id)
                .map(|(_, priority, ..)| *priority)
                .collect();
            rows.sort_unstable();
            table.sort_unstable();
            assert_eq!(rows, table, "{id}");
        }
    }

    #[test]
    fn circle_angles_match_reference() {
        // normalizeAngle wraps into [-pi, pi], both directions.
        assert_eq!(circle_normalize_angle(1.0), 1.0);
        assert!((circle_normalize_angle(4.0) - (4.0 - std::f32::consts::TAU)).abs() < 1e-6);
        assert!((circle_normalize_angle(-4.0) - (-4.0 + std::f32::consts::TAU)).abs() < 1e-6);
        // An odd multiple lands on a boundary, which the strict comparisons
        // may take one wrap further (Java does the same).
        assert!(
            (circle_normalize_angle(3.0 * std::f32::consts::PI).abs() - std::f32::consts::PI).abs()
                < 1e-5
        );
        // approachAngle clamps the shortest delta and never re-normalises.
        assert_eq!(circle_approach_angle(0.0, 90.0, 20.0), 20.0);
        assert_eq!(circle_approach_angle(0.0, -90.0, 20.0), -20.0);
        assert_eq!(circle_approach_angle(350.0, 10.0, 20.0), 370.0);
    }

    #[test]
    fn smash_border_hits_at_twenty_and_ends_after_hundred() {
        assert_eq!(smash_border_next(18), (19, false, false));
        assert_eq!(smash_border_next(19), (20, true, false));
        assert_eq!(smash_border_next(99), (100, true, false));
        assert_eq!(smash_border_next(100), (101, true, true));
    }

    #[test]
    fn leap_step_starts_launches_and_lands() {
        let tp = Some([10.0, 5.0, -3.0]);
        let mut st = LeapState::default();
        // Start and launch on the same ground tick.
        assert_eq!(leap_step(&mut st, tp, false, 0, true), (true, false));
        assert_eq!(st.attacking, 2);
        assert_eq!((st.target_x, st.target_z), (10.0, -3.0));
        // In the air: no impact.
        assert_eq!(leap_step(&mut st, tp, false, 10, false), (false, false));
        // Landing hits.
        assert_eq!(leap_step(&mut st, tp, false, 10, true), (false, true));
        // A slowed or high-status mob never starts, and no target means no leap.
        let mut st = LeapState::default();
        assert_eq!(leap_step(&mut st, tp, true, 0, true), (false, false));
        let mut st = LeapState::default();
        assert_eq!(leap_step(&mut st, tp, false, 3, true), (false, false));
        let mut st = LeapState::default();
        assert_eq!(leap_step(&mut st, None, false, 0, true), (false, false));
        assert_eq!(st.attacking, 0);
    }

    #[test]
    fn swell_step_matches_reference_fuse() {
        // Gothol/Rathol: value 2, fuse 70 -> 35 steps.
        let mut st = SwellState {
            state: 1,
            fuse: 70,
            ..Default::default()
        };
        for _ in 0..34 {
            assert!(!swell_step(&mut st, 2));
        }
        assert!(swell_step(&mut st, 2));
        assert_eq!(st.time, 70);
        // Buthol: value 1, fuse 30 -> 30 steps.
        let mut st = SwellState {
            state: 1,
            fuse: 30,
            ..Default::default()
        };
        for _ in 0..29 {
            assert!(!swell_step(&mut st, 1));
        }
        assert!(swell_step(&mut st, 1));
        // A cleared state never burns down, and the time floor is zero.
        let mut st = SwellState {
            state: -1,
            fuse: 30,
            ..Default::default()
        };
        assert!(!swell_step(&mut st, 2));
        assert_eq!(st.time, 0);
    }

    #[test]
    fn kirin_segment_hits_box_matches_slab_test() {
        let unit = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        assert!(kirin_segment_hits_box(
            [-1.0, 0.5, 0.5],
            [2.0, 0.5, 0.5],
            unit
        ));
        assert!(!kirin_segment_hits_box(
            [2.0, 0.5, 0.5],
            [3.0, 0.5, 0.5],
            unit
        ));
        // Parallel outside the box misses.
        assert!(!kirin_segment_hits_box(
            [-1.0, 2.0, 0.5],
            [2.0, 2.0, 0.5],
            unit
        ));
        // Starting inside counts as a hit.
        assert!(kirin_segment_hits_box(
            [0.5, 0.5, 0.5],
            [2.0, 0.5, 0.5],
            unit
        ));
    }

    #[test]
    fn circle_estimate_uses_group_spread() {
        // Mean distance 1.0 is under minRadius*0.6, so the fallback spread wins.
        let (cx, cz, r) = circle_estimate(&[[0.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
        assert_eq!((cx, cz), (1.0, 0.0));
        assert_eq!(r, 4.0);
        // A ring of radius 6 keeps its measured radius.
        let ring: Vec<[f64; 3]> = (0..8)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 8.0;
                [6.0 * a.cos(), 0.0, 6.0 * a.sin()]
            })
            .collect();
        let (_, _, r) = circle_estimate(&ring);
        assert!((r - 6.0).abs() < 1e-9);
    }

    #[test]
    fn generation_gene_table_follows_reference_defaults() {
        assert!(!GENERATION_GENES[0][5] && !GENERATION_GENES[0][7] && !GENERATION_GENES[0][8]);
        assert!(!GENERATION_GENES[3][7] && GENERATION_GENES[4][8]);
        assert!(GENERATION_GENES[5][5] && GENERATION_GENES[5][7] && GENERATION_GENES[5][8]);
    }

    #[test]
    fn generation_advances_strictly_and_resets_timer() {
        let mut st = EvolutionState {
            phase: 1,
            ..EvolutionState::default()
        };
        assert!(!check_generation(&mut st, 25_000));
        assert!(check_generation(&mut st, 25_001));
        assert_eq!((st.generation, st.generation_time), (1, 25_001));
        assert!(!check_generation(&mut st, 50_000));
    }

    #[test]
    fn generation_phase_penalty_is_exact() {
        // Phase 1 is accepted by generation 0 (1..10), not by generation 1 (3..10).
        assert_eq!(generation_needed_time(0, 1), 25_000);
        assert_eq!(generation_needed_time(1, 1), 67_500);
    }

    #[test]
    fn block_light_entity_list_is_unique() {
        let mut ids = SRP_BLOCK_LIGHT_ENTITIES.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SRP_BLOCK_LIGHT_ENTITIES.len());
        assert_eq!(SRP_BLOCK_LIGHT_ENTITIES.len(), 66);
    }

    #[test]
    fn block_light_material_skips_follow_the_reference_chain() {
        assert!(block_light_skipped("minecraft:air", 0, 5));
        assert!(block_light_skipped("srp_core:infestedrubble", 0, 5));
        assert!(block_light_skipped("minecraft:water", 0, 5));
        assert!(block_light_skipped("minecraft:end_gateway", 15, 5));
        assert!(block_light_skipped("minecraft:fire[age=3]", 15, 5));
        // Light sources pass; dim non-plants are skipped; plants pass.
        assert!(!block_light_skipped("minecraft:torch", 14, 5));
        assert!(block_light_skipped("minecraft:stone", 0, 5));
        assert!(!block_light_skipped("minecraft:oak_sapling", 0, 5));
    }

    #[test]
    fn block_residue_table_matches_goal_rows() {
        for (id, _) in SRP_BLOCK_RESIDUE_RANGES {
            let (_, entries) = SRP_GOAL_TABLE.iter().find(|(k, _)| k == id).expect(id);
            let rows = entries
                .iter()
                .filter(|(intent, _, _)| *intent == SrpIntent::Residue)
                .count();
            assert_eq!(rows, 1, "{id}");
        }
        for (id, entries) in SRP_GOAL_TABLE {
            let rows = entries
                .iter()
                .filter(|(intent, _, _)| *intent == SrpIntent::Residue)
                .count();
            let table = SRP_BLOCK_RESIDUE_RANGES.iter().filter(|(k, _)| k == id).count();
            assert_eq!(rows, table, "{id}");
        }
    }

    #[test]
    fn skill_can_use_matches_the_reference_conditions() {
        // Ids 13/31 are unconditional; ignore_status bypasses everything.
        assert!(skill_can_use(0, 0, false, 13, false));
        assert!(skill_can_use(0, 0, false, 31, false));
        assert!(skill_can_use(0, 0, false, 1, true));
        // Otherwise status 1..2 (or an ongoing attack) and gene 5 are required.
        assert!(!skill_can_use(0, 0, true, 1, false));
        assert!(!skill_can_use(1, 0, false, 1, false));
        assert!(skill_can_use(1, 0, true, 1, false));
        assert!(skill_can_use(0, 1, true, 1, false));
        assert!(!skill_can_use(3, 0, true, 1, false));
    }

    #[test]
    fn skill_timer_steps_only_in_range_and_visible() {
        assert_eq!(skill_timer_step(0, false, true, false), 0);
        assert_eq!(skill_timer_step(0, true, false, false), 0);
        assert_eq!(skill_timer_step(0, true, true, false), 1);
        assert_eq!(skill_timer_step(0, false, false, true), 1);
        assert_eq!(skill_timer_step(5, true, true, true), 7);
    }

    #[test]
    fn skill_table_rows_are_well_formed() {
        let total: usize = srp_skill_tables::SRP_SKILLS
            .iter()
            .map(|(_, rows)| rows.len())
            .sum();
        assert_eq!(total, 76);
        for (_, rows) in srp_skill_tables::SRP_SKILLS {
            for (priority, cooldown, min, max, _, attack_id, _) in *rows {
                assert!(*priority >= 0 && *cooldown >= 0 && *min >= 0 && *max >= 0);
                assert!(*attack_id >= 0);
            }
        }
    }
}