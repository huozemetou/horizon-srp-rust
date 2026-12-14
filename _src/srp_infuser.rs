//! Infuser furnace machine logic (SRP 1.10.9 `TileEntityInfuserFurnace`).
//!
//! Six slots (smelt input, fuel, smelt output, infuse input, infused output,
//! bottle output), one shared burn time, a 200-tick smelt progress and a
//! per-recipe infuse progress. `tick` is pure: the host supplies fuel burn
//! values, fuel container remainders and vanilla furnace smelting results, so
//! the rules are testable without a world.
//!
//! Reference: tileentity/TileEntityInfuserFurnace.java:68-220, recipes/
//! InfuserFurnaceRecipes.java, recipes/SRPInfuserFurnaceRecipeInit.java:25-39.

pub(crate) const SLOT_SMELT: usize = 0;
pub(crate) const SLOT_FUEL: usize = 1;
pub(crate) const SLOT_SMELT_OUT: usize = 2;
pub(crate) const SLOT_INFUSE: usize = 3;
pub(crate) const SLOT_INFUSED_OUT: usize = 4;
pub(crate) const SLOT_BOTTLE_OUT: usize = 5;
pub(crate) const SLOTS: usize = 6;
pub(crate) const SMELT_TIME: u32 = 200;
pub(crate) const MAX_STACK: u32 = 64;

pub(crate) type Slot = Option<(String, u32)>;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct InfuserState {
    pub slots: [Slot; SLOTS],
    pub burn_time: u32,
    pub current_burn: u32,
    pub cook_smelt: u32,
    pub cook_infuse: u32,
}

pub(crate) struct InfuserRecipe {
    pub smelt: &'static str,
    pub infuse: &'static str,
    pub infused: (&'static str, u32),
    pub bottle: Option<(&'static str, u32)>,
    pub cook_time: u32,
}

/// The nine registrations from SRPInfuserFurnaceRecipeInit.java:25-39.
pub(crate) static SRP_INFUSER_RECIPES: &[InfuserRecipe] = &[
    InfuserRecipe {
        smelt: "minecraft:iron_ingot",
        infuse: "srp_core:deadblood_fluid",
        infused: ("srp_core:semiorganic_ingot", 1),
        bottle: Some(("minecraft:glass_bottle", 1)),
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infestedsand",
        infuse: "srp_core:deadblood_fluid",
        infused: ("srp_core:infested_glass", 1),
        bottle: Some(("minecraft:glass_bottle", 1)),
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "srp_core:cooked_flesh",
        infused: ("srp_core:bloody_glass", 2),
        bottle: None,
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "srp_core:infested_terracotta",
        infused: ("srp_core:ashen_glass", 2),
        bottle: None,
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "srp_core:poland_skin_block",
        infused: ("srp_core:sepia_glass", 2),
        bottle: None,
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "srp_core:harleskinn_block",
        infused: ("srp_core:harlequinn_glass", 2),
        bottle: None,
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "minecraft:ice",
        infused: ("srp_core:shrouded_glass", 2),
        bottle: None,
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "srp_core:residue_block",
        infused: ("srp_core:moody_glass", 2),
        bottle: None,
        cook_time: 200,
    },
    InfuserRecipe {
        smelt: "srp_core:infested_glass",
        infuse: "srp_core:gothshroom",
        infused: ("srp_core:shade_glass", 2),
        bottle: None,
        cook_time: 200,
    },
];

/// `InfuserFurnaceRecipes.find`: first registration whose two ingredients match.
/// `Ingredient.apply` ignores stack counts (the display stacks 16/32 consume 1).
pub(crate) fn find_recipe(
    smelt: Option<&(String, u32)>,
    infuse: Option<&(String, u32)>,
) -> Option<&'static InfuserRecipe> {
    let (smelt, _) = smelt?;
    let (infuse, _) = infuse?;
    SRP_INFUSER_RECIPES
        .iter()
        .find(|r| r.smelt == smelt && r.infuse == infuse)
}

/// What the host must answer during a tick.
pub(crate) struct TickInputs<'a> {
    /// `TileEntityFurnace.getItemBurnTime`.
    pub fuel_burn: &'a dyn Fn(&str) -> u32,
    /// The fuel's container item (bucket -> empty bucket), if any.
    pub fuel_remainder: &'a dyn Fn(&str) -> Option<(String, u32)>,
    /// `FurnaceRecipes.getSmeltingResult`.
    pub smelt_output: &'a dyn Fn(&str) -> Option<(String, u32)>,
}

fn can_merge(slot: &Slot, item: &str, count: u32) -> bool {
    match slot {
        None => true,
        Some((have, n)) => have == item && *n + count <= MAX_STACK,
    }
}

fn merge(slot: &mut Slot, item: &str, count: u32) {
    match slot {
        None => *slot = Some((item.to_string(), count)),
        Some((have, n)) => {
            debug_assert_eq!(have, item);
            *n += count;
        }
    }
}

fn shrink(slot: &mut Slot, count: u32) {
    if let Some((_, n)) = slot {
        *n = n.saturating_sub(count);
        if *n == 0 {
            *slot = None;
        }
    }
}

impl InfuserState {
    fn can_smelt(&self, inputs: &TickInputs<'_>) -> bool {
        let Some((item, _)) = self.slots[SLOT_SMELT].as_ref() else {
            return false;
        };
        let Some((out, count)) = (inputs.smelt_output)(item) else {
            return false;
        };
        can_merge(&self.slots[SLOT_SMELT_OUT], &out, count)
    }

    fn can_infuse(&self) -> bool {
        let Some(recipe) = find_recipe(
            self.slots[SLOT_SMELT].as_ref(),
            self.slots[SLOT_INFUSE].as_ref(),
        ) else {
            return false;
        };
        // canInfuse checks outputs only (TileEntityInfuserFurnace.java:180-195).
        if !can_merge(
            &self.slots[SLOT_INFUSED_OUT],
            recipe.infused.0,
            recipe.infused.1,
        ) {
            return false;
        }
        match recipe.bottle {
            Some((item, count)) => can_merge(&self.slots[SLOT_BOTTLE_OUT], item, count),
            None => true,
        }
    }
}

/// One server tick of the machine, in the reference order.
pub(crate) fn tick(state: &mut InfuserState, inputs: &TickInputs<'_>) {
    if state.burn_time > 0 {
        state.burn_time -= 1;
    }
    let can_smelt = state.can_smelt(inputs);
    let can_infuse = state.can_infuse();
    if state.burn_time == 0 && (can_smelt || can_infuse) {
        if let Some((fuel, _)) = state.slots[SLOT_FUEL].clone() {
            let burn = (inputs.fuel_burn)(&fuel);
            if burn > 0 {
                state.burn_time = burn;
                state.current_burn = burn;
                let remainder = (inputs.fuel_remainder)(&fuel);
                shrink(&mut state.slots[SLOT_FUEL], 1);
                if let Some((item, count)) = remainder {
                    if state.slots[SLOT_FUEL].is_none() {
                        state.slots[SLOT_FUEL] = Some((item, count));
                    }
                }
            }
        }
    }
    if state.burn_time > 0 {
        // The recipe is fixed before smelting can consume the smelt input, so
        // infusion still completes and shrinks an already-empty slot 0 in the
        // same tick (TileEntityInfuserFurnace.java:130-178).
        let recipe = find_recipe(
            state.slots[SLOT_SMELT].as_ref(),
            state.slots[SLOT_INFUSE].as_ref(),
        );
        if can_smelt {
            state.cook_smelt += 1;
            if state.cook_smelt >= SMELT_TIME {
                state.cook_smelt = 0;
                if let Some((item, _)) = state.slots[SLOT_SMELT].clone() {
                    if let Some((out, count)) = (inputs.smelt_output)(&item) {
                        merge(&mut state.slots[SLOT_SMELT_OUT], &out, count);
                        shrink(&mut state.slots[SLOT_SMELT], 1);
                    }
                }
            }
        } else {
            state.cook_smelt = 0;
        }
        if let (true, Some(recipe)) = (can_infuse, recipe) {
            state.cook_infuse += 1;
            if state.cook_infuse >= recipe.cook_time {
                state.cook_infuse = 0;
                merge(
                    &mut state.slots[SLOT_INFUSED_OUT],
                    recipe.infused.0,
                    recipe.infused.1,
                );
                if let Some((item, count)) = recipe.bottle {
                    merge(&mut state.slots[SLOT_BOTTLE_OUT], item, count);
                }
                shrink(&mut state.slots[SLOT_SMELT], 1);
                shrink(&mut state.slots[SLOT_INFUSE], 1);
            }
        } else {
            state.cook_infuse = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(item: &str, count: u32) -> Slot {
        Some((item.to_string(), count))
    }

    fn inputs<'a>(
        burn: &'a dyn Fn(&str) -> u32,
        rem: &'a dyn Fn(&str) -> Option<(String, u32)>,
        smelt: &'a dyn Fn(&str) -> Option<(String, u32)>,
    ) -> TickInputs<'a> {
        TickInputs {
            fuel_burn: burn,
            fuel_remainder: rem,
            smelt_output: smelt,
        }
    }

    #[test]
    fn recipe_table_matches_reference_registrations() {
        assert_eq!(SRP_INFUSER_RECIPES.len(), 9);
        let r = find_recipe(
            Some(&("srp_core:infested_glass".to_string(), 32)),
            Some(&("srp_core:cooked_flesh".to_string(), 16)),
        )
        .expect("glass swap");
        assert_eq!(r.infused, ("srp_core:bloody_glass", 2));
        assert_eq!(r.bottle, None);
        assert_eq!(r.cook_time, 200);
        assert!(find_recipe(None, None).is_none());
    }

    #[test]
    fn one_fuel_burn_drives_both_processes_and_consumes_one() {
        let burn = |_: &str| 200u32;
        let rem = |_: &str| None;
        let smelt = |_: &str| Some(("minecraft:diamond".to_string(), 1u32));
        let i = inputs(&burn, &rem, &smelt);
        let mut s = InfuserState::default();
        s.slots[SLOT_SMELT] = stack("srp_core:infested_glass", 32);
        s.slots[SLOT_INFUSE] = stack("srp_core:cooked_flesh", 16);
        s.slots[SLOT_FUEL] = stack("minecraft:coal", 3);
        for _ in 0..200 {
            tick(&mut s, &i);
        }
        // Both processes shrink slot 0 in the same tick (reference quirk).
        assert_eq!(s.slots[SLOT_SMELT], stack("srp_core:infested_glass", 30));
        assert_eq!(s.slots[SLOT_INFUSE], stack("srp_core:cooked_flesh", 15));
        assert_eq!(s.slots[SLOT_INFUSED_OUT], stack("srp_core:bloody_glass", 2));
        assert_eq!(s.slots[SLOT_FUEL], stack("minecraft:coal", 2));
    }

    #[test]
    fn full_output_blocks_progress() {
        let burn = |_: &str| 200u32;
        let rem = |_: &str| None;
        let smelt = |_: &str| Some(("minecraft:diamond".to_string(), 1u32));
        let i = inputs(&burn, &rem, &smelt);
        let mut s = InfuserState::default();
        s.slots[SLOT_SMELT] = stack("srp_core:infested_glass", 2);
        s.slots[SLOT_INFUSE] = stack("srp_core:cooked_flesh", 2);
        s.slots[SLOT_FUEL] = stack("minecraft:coal", 3);
        s.slots[SLOT_INFUSED_OUT] = stack("srp_core:bloody_glass", 63);
        for _ in 0..50 {
            tick(&mut s, &i);
        }
        assert_eq!(s.cook_infuse, 0);
    }

    #[test]
    fn fuel_container_goes_back_to_the_fuel_slot() {
        let burn = |_: &str| 100u32;
        let rem = |_: &str| Some(("minecraft:bucket".to_string(), 1u32));
        let smelt = |_: &str| Some(("minecraft:diamond".to_string(), 1u32));
        let i = inputs(&burn, &rem, &smelt);
        let mut s = InfuserState::default();
        s.slots[SLOT_SMELT] = stack("srp_core:infested_glass", 1);
        s.slots[SLOT_INFUSE] = stack("srp_core:cooked_flesh", 1);
        s.slots[SLOT_FUEL] = stack("minecraft:lava_bucket", 1);
        tick(&mut s, &i);
        assert_eq!(s.slots[SLOT_FUEL], stack("minecraft:bucket", 1));
        assert_eq!(s.burn_time, 100);
    }
}
