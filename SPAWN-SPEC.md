# SRP 1.10.9 — natural spawns, evolution, nodes, meteors (implementation spec)

Corpus root: `/tmp/srp-ref/decompiled/com/dhanantry/scapeandrunparasites/`. Short names used below:
`Sys`=`util/config/SRPConfigSystems.java`, `W`=`util/config/SRPConfigWorld.java`, `Cfg`=`util/config/SRPConfig.java`,
`Spawner`=`world/SRPWorldParasiteSpawner.java`, `Spawning`=`init/SRPSpawning.java`, `Save`=`world/SRPSaveData.java`,
`PBase`=`entity/ai/misc/EntityParasiteBase.java`. All values are the 1.10.9 field defaults.

## 0. Runtime model (read this first)
- `Sys.phaseCustomSpawner=true` (Sys:472): a **separate SRP spawner runs every server tick per dimension, in addition to vanilla**. Hook: `SRPEventHandlerBus.java:1465-1468` calls Spawner with `doMobSpawning` checked; `:1404` gates it on `useEvolution && phaseCustomSpawner`.
- Phase list is selected **per dimension** from saved phase: `Spawning.getSpawns` (Spawning:274-340) → WeightedRandom (Spawner:385-387). Lists are built once at commonProxy init (Spawning:198-224, `CommonProxy.java:222`); config arrays hold the only truth.
- Cadence: one pass every server tick (no interval; throughput is limited only by caps, light, chunk and 24-block rules). One pass = 17x17 chunks around each player, outer ring excluded (Spawner:76-84); 3 attempts per chunk (Spawner:99); per attempt 1..4 individuals (`ceil(rand*4)`, Spawner:105) stepped +/-5 X/Z, 0 Y (Spawner:109); pass stops when `j2 >= ForgeEventFactory.getMaxSpawnPackSize(entity)` (Spawner:143) — with no `getMaxSpawnedInChunk` overrides in the mod that is vanilla's 4, and **the config min/max group size is parsed but never applied** (Spawning.listInit:233-243).
- Hard conditions per candidate: chunk loaded & spawnable (Spawner:81), block at random position not liquid (Spawner:97), **>24 blocks from every player** and **>=576 dist^2 from world spawn** (Spawner:112), placement type legal (Spawner:122, 285-300), Forge canEntitySpawn + `EntityLiving.canSpawnHere` (Spawner:131-133).
- Random Y = any 0..surface+1 in the chunk (Spawner:133-136); caves are valid. IN_AIR mobs are re-based to `playerY + rand(-10..10)`, clamped to `[minSpawnHeight/2, 250]` (Spawner:115-121); in origin mode 70% of air attempts are dropped first (Spawner:214-217).
- **Light (exact)**: if `phaseCreated >= 1` (or phase -1 with `phaseLightlessMinusOne`) use rule 2, else rule 1 (PBase:1402-1415). Rule 1: reject if raw skylight > rand(32), then reject if effective block light > rand(8) (rain uses light 10), then require `getBlockPathWeight >= 0` (PBase:1469-1488). Rule 2: reject if block light > rand(1000) or >7, then 1/8 chance (PBase:1490-1497). Parasite biome always uses rule 2 (PBase:1470). `phaseCreated` is current dimension phase, set on spawn (Spawning:498).
- Consequence: **phase 0 spawns only in darkness (night or caves); phase >=1 uses block-light only and can spawn in daylight at 1/8**.
- Caps (world-wide count, checked at final spawn event; Spawning:424-467): total live parasites (multi-body counted once) > `20 + players*5` → DENY; at 6x cap with `mobCleanerEnabled` mass-removes down to 3x (Spawning:434-449); gnat (`EntityAta`) >20; water mobs >3; air mobs >3; `EntityKol` (worker) >10. When the total cap is hit the spawner also latches `totalParasites=false` and waits 40 calls (7 in origin mode) before retrying (Spawner:64-70, 155-159).
- Time of day: **no time check**; only light rules above. `spawnDays=0` so no age gate (Cfg:30,412).

## 1. Per-phase natural spawn groups (default config)
Format `id(min-max,w=weight)` maps directly to `Sys.phaseSpawnEntry*= "srparasites:id;min;max;weight"`. Entity ids resolve per `init/SRPEntities.java` (e.g. buglin=EntityLodo, rupter=EntityMudo).
Every row shares: no time-of-day gate; any biome (custom spawner does not consult biome); y = 0..surface+1; >24 blocks from players; light rule 1 at phase 0 / rule 2 at phase >=1; caps and per-tick cadence from §0 (PBase:1402-1415; Spawner:112,133-136). Only the id list and phase gate change.

| Phase | Phase gate | List (id(min-max,w)) | Evidence |
|---|---|---|---|
| -1 | dimension phase = -1 **and** EIVArea>0, else no natural spawns | rupter(3-6,30) sim_squid(1-2,15) sim_bigspider(3-5,25) sim_human(3-5,25) sim_cow(3-5,25) sim_sheep(3-5,25) sim_wolf(3-5,25) sim_pig(3-5,25) sim_villager(3-5,25) sim_adventurer(3-5,25) sim_horse(3-5,25) sim_bear(3-5,25) sim_enderman(1-1,1) host(1-2,5) heed(1-2,5) pri_devourer(1-2,1) pri_longarms(2-3,5) pri_manducater(2-3,5) pri_reeker(2-3,5) pri_yelloweye(2-3,5) pri_summoner(2-3,5) pri_bolster(2-3,5) pri_arachnida(2-3,5) thrall(3-5,25) | Sys:159; Spawning:310-311 |
| 0 | start state, 0 EP | buglin(2-6,30) — **only entry** | Sys:169; Spawning:313-314 |
| 1 | EP > 800 | buglin(2-6,30) rupter(3-6,30) carrier_light(1-1,1) worker(1-1,5) architect(1-1,5) bomber_heavy(1-1,1) wraith(1-1,1) bogle(1-1,1) haunter(1-1,1) carrier_colony(1-1,1) kirin(1-1,1) draconite(1-1,1) | Sys:199,180 |
| 2 | EP > 1600 | buglin(2-6,30) rupter(3-6,30) carrier_light(1-1,2) carrier_heavy(1-1,1) sim_squid(1-2,15) sim_bigspider(3-5,25) sim_human(3-5,25) sim_cow(3-5,25) sim_sheep(3-5,25) sim_wolf(3-5,25) sim_pig(3-5,25) sim_villager(3-5,25) sim_adventurer(3-5,25) sim_horse(3-5,25) sim_bear(3-5,25) sim_enderman(1-1,1) worker(1-1,5) architect(1-1,5) bomber_heavy(1-1,1) wraith(1-1,1) bogle(1-1,1) haunter(1-1,1) carrier_colony(1-1,1) kirin(1-1,1) draconite(1-1,1) | Sys:229,210 |
| 3 | EP > 5000 | rupter(3-6,30) lice(1-4,20) carrier_flying(1-2,15) carrier_light(1-2,5) carrier_heavy(1-1,2) sim_squid(1-2,15) sim_bigspider(3-5,25) sim_human(3-5,25) sim_cow(3-5,25) sim_sheep(3-5,25) sim_wolf(3-5,25) sim_pig(3-5,25) sim_villager(3-5,25) sim_adventurer(3-5,25) sim_horse(3-5,25) sim_bear(3-5,25) sim_enderman(1-1,1) host(1-2,5) worker(1-1,5) architect(1-1,5) bomber_heavy(1-1,1) wraith(1-1,1) bogle(1-1,1) haunter(1-1,1) carrier_colony(1-1,1) kirin(1-1,1) draconite(1-1,1) | Sys:259,240 |
| 4 | EP > 30000 | phase-3 list + heed(1-2,5) + mar_human/mar_cow/mar_sheep/mar_villager/mar_bear/mar_enderman(1-1,1 each), order/weights exactly Sys:289 | Sys:289,270 |
| 5 | EP > 200000 | phase-4 list − carrier_flying/carrier_light/carrier_heavy + crux(1-2,5) dredge(1-2,5) | Sys:319,300 |
| 6 | EP > 5,000,000 | phase-5 list + abo_bodies(1-2,5) mangler(3-6,30) | Sys:349,330 |
| 7 | EP > 25,000,000 | phase-6 list + hostii(1-2,5) airscrew(1-2,5) | Sys:379,360 |
| 8 | EP > 500,000,000 | lice(1-4,20) fer_human(4-5,25) fer_cow(3-6,25) fer_sheep(4-5,25) fer_wolf(3-6,25) fer_pig(3-5,25) fer_villager(3-5,25) fer_horse(3-5,25) fer_enderman(3-5,25) hostii(1-2,5) heed(1-2,5) crux(1-2,5) dredge(1-2,5) airscrew(1-2,5) mar_*(1-1,1 each) abo_bodies(1-2,5) mangler(3-6,30) bomber_light(1-1,5) worker(1-1,5) architect(1-1,5) bomber_heavy(1-1,1) wraith/bogle/haunter/carrier_colony/kirin/draconite(1-1,1) | Sys:409,390 |
| 9 | EP > 1,000,000,000 | phase-8 list + sim_dragone(1-1,1); bomber_heavy/wraith/bogle/haunter/carrier_colony become 1-2,5 | Sys:439,420 |
| 10 | EP > 1,800,000,000 (max phase) | phase-9 list − architect; bomber_heavy/wraith/bogle/haunter/carrier_colony revert to 1-1,1 | Sys:469,450 |

Modifiers, all default-on: (*) `Sys.deveMobChance=0.5`: before the phase list, if `deveLevel>0` there is a 50% substitution with LEVEL1..4 lists (UD1 empty → falls through) and, once chosen, it replaces the phase list entirely (Spawning:280-298; Sys:570,584-600). (*) Dislodgment codes: `vaal[5]>0` disables natural spawns, `vaal[14]>0` adds to the phase (Spawning:302-308). (*) Dimension phase < -1 → no list at all (Spawning:275-277). (*) The list is not the only natural source: COTH attacks convert vanilla mobs via `COTHVictimParasite` into `sim_*`/`crux` with `world.spawnEntity` (no CheckSpawn event, so no phase/cap check); buglins apply COTH on hit (PotionCOTH:86-129; Sys:84; EntityLodo:126).

## 2. Biome / dimension spawn-list mutation
| Item | Exact behavior | Evidence |
|---|---|---|
| Vanilla biomes, evolutionary mode | **not modified**. Lists are global per dimension; no biome lookup in list selection | Spawner:372-388; Spawning:274 |
| Vanilla biomes, non-evolution or `phaseCustomSpawner=false` | every registered biome gets the full mob set at config spawn rates, group min/max from config, type 0=MONSTER except `venkrol` added as type 1=CREATURE | Spawning:128-176, 365-375 |
| Parasite biome `biomeShrouded` | static add of `W.biomeOneSpawnEntry` (22 entries, all MONSTER: 9x ada_* 1-1 w10; overseer 2-4 w5; vigilante 1-3 w5; warden 1-1 w5; marauder 2-3 w5; bomber_light 2-5 w5; monarch 2-5 w5; grunt 1-1 w20; bomber_heavy 1-1 w5; wraith 2-2 w5; bogle 1-1 w5; haunter 1-1 w5; carrier_colony 1-1 w5; worker 1-1 w10) | Spawning:352-359; W:93; Spawning:365-375 |
| Parasite biome `biomeHarlequin` | same static list from `W.biomeThreeSpawnEntry`, identical defaults | Spawning:352-360; W:117 |
| Biome `Boils` | list exists in config (W:105) but `initBiome` never applies it | Spawning:352-357 |
| Dimension blacklist | applied **only when `!useEvolution`** (Spawning:467-487); with evolution every dimension uses its own phase | Spawning:467-487 |
| Non-parasite mobs | denied naturally from phase 10 (`evolutionNoParasiteSpawnDenied=10`) and inside any colony | Spawning:519-523; Sys:136 |
| Colony intrusion | all parasites denied inside colony unless colony-typed; `EntityKol` is the only `onlySpawnInside()==true` mob (Elvia/Pheon/Lencia return false) | Spawning:509,586-603; EntityKol:150-152 |
| Origin (EIV) confinement | when `originActivated` (default true) spawns must satisfy `isPosWithinOrigin`; while no origin exists **and** `getTriggerMet()==false` (default: meteorActive false) the whole world is allowed; once an origin exists, eligible chunks are cut to origin/colony radius | Spawner:378-423, 316-368 |

## 3. Evolution points (EP), thresholds, start state
- Fresh world start (Save:264-283 with Sys:147-148): overworld (dim 0) = **phase 0, EP 0**. Nether (dim -1) = phase -1, EP -50. End (dim 1) = phase -1, EP -100. Dim 270 = phase -1, EP -300. Any other dimension = `defaultEvoPhase=-1`, `defaultEvoPoints=-300` (Sys:470-471).
- Thresholds are **strict greater-than**; phase N+1 entered when EP > next value (Save.checkKills:869-990; Sys:180,210,240,270,300,330,360,390,420,450): 800 / 1,600 / 5,000 / 30,000 / 200,000 / 5,000,000 / 25,000,000 / 500,000,000 / 1,000,000,000 / 1,800,000,000. Max phase 10; EP clamped to `phaseTenTotalPoints=2,100,000,000` (Save:813; Sys:468).
- Demotion: at phase p>=1, if EP < threshold(p) the phase drops to p-1 (Save:885-988, "Phase decreased"). EP floor is 0 for phase >=0 (Save:810-812).
- Gain events (all pass through Save.setTotalKills:733):
  * parasite kills a living mob: `+valueKill=1`; with Pivot potion `+1 * pivotPointMultiplier(2) * (amp+1)` (PBase:919-936; Sys:107,139).
  * mob with COTH reaches amp+2: +6 (PotionCOTH:102; Sys:140).
  * parasite block conversion: +6 per block/cyst (BlockParasiteSpreading:147,169; TileEntityCanister:126-133); beckon conversion adds pivot multiplier (BeckonBlockInfestation:129-131).
  * merge system: +9 (EntityLesh:344-378; Sys:142); adapted despawn: +100 (EntityPAdapted:100-126; Sys:143).
  * sleep skip: on wake with `worldTime % 24000 < 13000`, `+sleepPenalty(phase) * (phase>=6 ? 5 : 1)` = 3,10,25,50,100,2500,8500,12500,15000,18000,1 by phase 0..10 (SRPEventHandlerBus:2058-2069; Sys:164-463).
  * EIV maintenance (the "passive" gain, needs an origin): daily per dimension, first `health += size*(0.3 + phaseHealth)` and `size += size*(1.35 + phaseSize)` (both use the old size, Save:621-622), then `EP += min(floor(newHealth * 0.15), vectorPointCap[phase])` (0.01 per health while phase -1); caps 100,200,600,3500,25000,500000,3000000,50000000,100000000,150000000 by phase (Save:608-636; W:175-179; Sys:162-441).
- Loss events: parasite death removes its tier penalty (PBase:1209-1221; Cfg defaults: infected 1, assimara/feral/hijacked 5, primitive 10, adapted 200, pure/preeminent/derived/ancient/nexus/turret 0) (Cfg:100-309). Mining infested stain -2, trunk -3, rubble -4 (Sys:144-146). Evolution lure blocks subtract their configured values (BlockEvolutionLure:89-125).
- Scaling/blockers: positive gains are multiplied by save `choice` (default 1; 0.5x/3x/10x for codes 0/2/3) and, except sleep/EIV, clamped to `difficulty.getId()/2 * evolutionPointCap(10)` → 0 on Peaceful/Easy, 10 on Normal/Hard (Save:742-764; Sys:118). After any phase change, further gains are blocked for `phaseDelayTicks` seconds: 4000,4800,4700,4500,4200,3800,3700,3700,3800,6000 for phases 1..10 (`getCooldown` Save:692-715; `getDelay` Save:833-867; Sys:197-466; choice code 3 bypasses cooldown). `evolutionNoPlayerMultipler` default false.

## 4. Nodes (Biome Heart) and Beckons/colonies
- **Node = a world block structure, not an entity**: `WorldGenParasiteNodeCore` places `SRPBlocks.BiomeHeart` (BlockBiomeCore ACTIVE=stage) over dense parasite rubble/stain, then calls `BlockParasiteSpreading.SpreadBiome` (WorldGenParasiteNodeCore:270-286; ParasiteEventWorld:97-103). Registered in `SRPWorldData` nodeX/Y/Z/A/T, where A = **days since creation, starting at 1** (SRPWorldData:743-764, 1174-1193).
- Creation trigger: only `EntityVenkrolSIV` ("beckon_siv") calls `placeHeartInWorld`, or the `/srpnode` command (EntityVenkrolSIV:266-305; SRPCommandNode:110). It tries every 20 ticks after its first 1200 ticks alive, 3 random attempts 5..11 blocks away, and skips the attempt if a node biome already reaches it. Gate: phase >= `evolutionNodeUnlock=11` **or** `deveLevel >= deveNodesUse=4` (ParasiteEventWorld:86-94; Sys:115,577). Since 11 is unreachable (max phase 10), **stock default creates no nodes unless the in-game development level reaches 4**.
- Limits: max 20 nodes per dimension, min 10000 blocks apart, only dims in `blackListedDimensionsNodes={0,1,-1}` (a whitelist in code), >=1 block from world spawn (SRPWorldData:747-777; ParasiteEventWorld:79-83,116; W:53-56).
- Stages by age: 1..9 days = stage 1, 10..39 = stage 2, >=40 = stage 3 (SRPWorldData:866-875; W:80-82). Biome spread radius 200/800/4000; effect radius 400/1600/8000; crop stunting 0.3/0.6/1.0 (W:71-79; SRPWorldData:877-920).
- What a node **spawns**: nothing directly. It converts/spreads parasite biome and applies potion effects to parasites (list `"totalNodeLevel;effect;amp"`, defaults speed 2 at 3 points, fire_resistance 1 at 4, invisibility 1 at 7; SRPEventHandlerBus.applyNode:1105,1244; W:61-76). Natural mobs still come from the phase list; the biome only forces light rule 2 (PBase:1470).
- Beckons (separate, not nodes): `beckon_si..siv` are stationary summoners. While a target is visible they summon 1 mob/second up to `venkrollimit` (4/3/... per cycle), then wait `venkrolCooldown` seconds (10/12/14/8 for SI..SIV), with ranges 8/16/32 and total-active caps 4/9/... (EntityAIVenkrolSummon:85-130; Mobs:974-1000). Stage IV also builds the Node.
- Colonies: `dispatcher_siv` builds a colony (26-block aligned core) only with phase>=11 or deve>=4; totalColonyPoints gates the `preeValues` per-parasite spawn permission (ParasiteEventWorld:150-190; Spawning:586-616).

## 5. Meteors
- Disabled by default: `W.meteorActive=false` (W:22). Enabling it is required for any meteor and is also what sets `SRPWorldData.getTriggerMet()` at world creation (SRPWorldData:74-76).
- Cadence when enabled: every world tick counter; every `meteorTick=3600` ticks (3 min) roll `meteorChance=0.5`, requiring world time >= `spawnDays(0)`, `getTriggerMet()`, and dimension phase >= 0 (SRPEventHandlerBus:1409-1426; W:16-21).
- If `meteorVectorless=true` (default), a meteor only fires when the dimension has **no EIV origins** (SRPEventHandlerBus:1418-1421).
- Spawn: pick a player; spawn a root `EntityMeteor` 80..119 blocks horizontally at build height, aimed at the player; fragments spawn during flight (ParasiteSummon:280-330; EntityMeteor:92-118).
- Impact (root): damages living entities up to `meteorDamage=110` blocks with 450x falloff, applies COTH 1200t within 800, spawns explosion orb radius 40, generates `WorldGenParasiteMeteorCrash(stage 5)` (crater/tunnel/ejecta/fires) and creates an EIV origin (health 350, radius 200) when `originActivated` (EntityMeteor:159-195; WorldGenParasiteMeteorCrash:27-140). Fragment impacts use stage 1 (radius 8, no origin).

## 6. Phase 0 acceptance timeline for a brand-new survival world (default config)
| When | Expected observable |
|---|---|
| t=0..1200 (minute 1, day) | zero natural parasites on the surface; buglins only possible in dark caves (light rule 1) (Sys:169; PBase:1402,1469) |
| t=1200..12000 (minute 10, day) | still no surface spawns; total count far below cap 20+5/player (Spawning:431) |
| Night 1, t~13000..23000 | buglin packs (2-6, weight 30) spawn >24 blocks from player, surface and caves; no other id in the list; cap 20+5/player. Buglin hits apply COTH, so nearby animals/zombies turn into `sim_*` (list bypass, no cap) and each COTH amp-up grants +6 EP; a buglin killing a mob grants +1 (Sys:169; Spawner:112,143; PBase:919-936; PotionCOTH:96-129) |
| t=24000 (day 2 boundary) | EP still far below 800 (only COTH/kill trickle); phase still 0; daily `addUpdateNumber(1)` runs and one `createRandomOrigin` attempt at 1/3 chance places an EIV 1000..10000 blocks from a random player (SRPEventHandlerBus:1379-1390,1432-1438; EIVUtil:16-47) |
| after first origin exists | natural spawns outside origin radius 200 and colonies stop (chunk filter); inside the EIV the same phase-0 buglin list applies; origin health 350/radius 200 grows daily and yields <=100 EP/day at phase 0 (Spawner:316-368,393-423; Save:608-636; W:171-179) |
| until EP>800 | no rupter and no sim_* **from the phase list**; only buglins spawn naturally (sims still arrive via COTH). Sleeping through a night grants +3 EP (phase 0) (Sys:164,180; SRPEventHandlerBus:2068) |

## Runtime note (2026-12-06)
Tick spawner (srp_phase_spawn_tick, every 200 ticks) bounded: cap 20+5*players (srp_core entities counted via level.entities_in 128-block AABB near players), dark-only (y<50 or night 13188..22812; no light API), one group/eval/player, 24-45 blocks, group size from phase table. Daylight surface: skipped (evidence tick 200-1000). Night: buglin groups spawned (tick 400/600/800/1000/1200). Known gap: pop_before observed 0 in run -> cap enforcement not yet proven effective.
