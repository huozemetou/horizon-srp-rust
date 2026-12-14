# SRP AI goal taxonomy

Source: 143 entities, 125 recovered goal lists, 734 goal references, 44 distinct Java goal classes.

| intent | classes | refs | Horizon |
|---|---:|---:|---|
| melee | 9 | 173 | supported (slice 1) |
| leap | 4 | 55 | partial |
| ranged | 5 | 31 | partial (slice 1) |
| dig | 0 | 0 | unsupported |
| climb | 0 | 0 | unsupported |
| breed | 0 | 0 | unsupported |
| wander | 8 | 136 | partial |
| look | 1 | 66 | supported |
| hurt-by | 1 | 119 | supported (slice 1) |
| target | 3 | 89 | partial |
| summon | 2 | 3 | unsupported |
| infect | 6 | 24 | unsupported |
| flee | 5 | 38 | partial |

## Class → intent
| Java class | intent | refs |
|---|---|---:|
| EntityAIEvade | flee | 11 |
| EntityAIAvoidEntityStatus | flee | 10 |
| EntityAIAvoidOrAttack | flee | 10 |
| EntityAIEvadeDash | flee | 5 |
| EntityAIAvoidEntity | flee | 2 |
| EntityAIHurtByTarget | hurt-by | 119 |
| EntityAINexusGrow | infect | 9 |
| EntityAIBlockResidue | infect | 7 |
| EntityAIBlockInfest | infect | 3 |
| EntityAIGiveEffectsArea | infect | 3 |
| EntityAILeshCombine | infect | 1 |
| EntityAIMudoInfest | infect | 1 |
| EntityAIWaterLeapAtTargetStatus | leap | 31 |
| EntityAILeapAtTarget | leap | 14 |
| AIChargeAttack | leap | 9 |
| EntityAIKirinBlink | leap | 1 |
| EntityAILookIdle | look | 66 |
| EntityAIAttackMeleeStatus | melee | 62 |
| EntityAISkill | melee | 40 |
| EntityAIFlightAttack | melee | 19 |
| EntityAIAttackMeleeStatusAOE | melee | 17 |
| EntityAIAttackMeleeRangeSwitch | melee | 15 |
| EntityAIAttackMelee | melee | 7 |
| EntityAIAttackMeleeNotGround | melee | 5 |
| EntityAIAttackSwell | melee | 4 |
| EntityAIDodAttack | melee | 4 |
| EntityAIAttackRangedStatus | ranged | 12 |
| EntityAIAttackProjectile | ranged | 11 |
| AIBomb | ranged | 4 |
| AIFireballAttack | ranged | 3 |
| EntityAIDiveBomb | ranged | 1 |
| EntityAIAncientSummon | summon | 2 |
| EntityAIAirVomitSummon | summon | 1 |
| EntityAIGetFollowers | target | 41 |
| EntityAINearestAttackableTargetStatus | target | 37 |
| EntityAINearestAttackableTarget | target | 11 |
| EntityAISwimmingDiving | wander | 55 |
| EntityAISwimming | wander | 30 |
| AIMoveRandom | wander | 22 |
| EntityAIFlightLimits | wander | 21 |
| EntityAIFollowBodies | wander | 5 |
| EntityAICircleGroup | wander | 1 |
| EntityAIOpenDoor | wander | 1 |
| EntityAIParasiteFollow | wander | 1 |

## Unsupported intents
- dig: no path-digging/block-break goal API in GoalContext.
- climb: no climbable-block movement goal API.
- breed: no breeding goal/state in GoalContext.
- summon/infect: no summon or block-write from GoalContext; only ServerHost signal-queue paths.
