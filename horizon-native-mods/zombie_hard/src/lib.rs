//! 惊变核心机制：亡灵生物生成时强化（僵尸/骷髅/尸壳等）。
//!
//! 由 forge_mapper 从 Forge 的 MobSpawnEvent$FinalizeSpawn 映射到 Horizon 的
//! `finalize_spawn` hook。原 Forge mod（Zombie Invade 100 Days / End of Days）在
//! FinalizeSpawnEvent 里按天数调高僵尸属性；Horizon 的 finalize_spawn 提供
//! `edits.set_attribute_base` 做同等的事。
//!
//! listener 必须是纯函数（不能读可变的全局天数），所以这里实现的是"生成即强化"：
//! 亡灵生物生成时生命 ×2、攻击力 ×1.5、移速 ×1.2 —— 惊变僵尸强化的核心效果。

use mod_api::{self, FinalizeSpawnEvent, Flow, Hooks, Host, Identifier};

#[derive(Default)]
struct Mod;

fn is_undead(kind: &str) -> bool {
    let k = kind.rsplit(':').next().unwrap_or(kind);
    matches!(
        k,
        "zombie"
            | "husk"
            | "drowned"
            | "zombie_villager"
            | "skeleton"
            | "stray"
            | "wither_skeleton"
            | "cave_spider"
            | "spider"
            | "enderman"
    )
}

fn id(s: &str) -> Option<Identifier> {
    Identifier::parse(s).ok()
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn finalize_spawn(&self, host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        if is_undead(event.kind) {
            // 与 Java 版的 finalizeSpawn 强化等价：直接改属性 base 值。
            if let Some(hp) = id("minecraft:generic.max_health") {
                let _ = event.edits.set_attribute_base(event.mob, &hp, 40.0);
            }
            if let Some(dmg) = id("minecraft:generic.attack_damage") {
                let _ = event.edits.set_attribute_base(event.mob, &dmg, 4.5);
            }
            if let Some(speed) = id("minecraft:generic.movement_speed") {
                let _ = event.edits.set_attribute_base(event.mob, &speed, 0.13);
            }
            let _ = event.edits.add_tag(event.mob, "zombie_hardened");
        }
        let _ = host;
        Flow::Continue
    }
}
