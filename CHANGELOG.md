# Changelog

## 0.12.0 - 2026-12-17
- Chests and the boss in the demo GIF (closes #13): the headless
  GIF renderer now draws `sim.chests` as the client does (brown
  box, lighter lid, gold strap and ring, gentle bob; boss chests
  34px vs elite 24px) and ports the client's boss cues: rose ring
  outside the gold elite ring, bottom health bar at 56% of screen
  width, brute horns (much bigger on the boss), and a scaled face
  with angled brows instead of two pinprick eyes. The boss is
  drawn on top of the swarm and culling widened so its ~84px body
  does not pop at the screen edge. The demo scene seeds a wave-1
  boss and one chest of each size on camera (the schedule's first
  boss arrives at 300s, after the 5-second clip ends); chests are
  drawn after the swarm so the gold box is not buried at demo
  scale. Regenerated demo.gif: chest colours in 80 of 150 frames,
  boss rose in all 150. Sim core unchanged. 34 tests.

## 0.11.0 - 2026-12-17
- Truthful weapon rendering, both halves contributed by
  JayDev-27. Nova Pulse flash ring matches the damaging radius
  (closes #10, PR #11): the ring was hardcoded at 170px while
  the shockwave damages at 172px (level 1) to 326px (level 8),
  194px for Bulwark's attuned start and 85% of full for the
  Nova Chain second pulse. The sim now tracks the most recent
  pulse radius (`Sim::nova_flash_radius()`, set in `apply_nova`
  so chain pulses overwrite it) and the client and GIF renderer
  draw the ring from it. Tests pin 0 before the first pulse,
  194 attuned, 172 level 1, 326 level 8 and the 85% chain pulse.
- Grave Arc in the demo GIF (closes #8, PR #12): the headless
  GIF renderer drains `Event::Arc` segments and draws jagged
  fading lightning with the same endpoint-hash midpoint offsets
  as the client; the demo loadout equips Grave Arc so the
  README demo shows all four weapons. Regenerated demo.gif:
  arc chains visible in 66 of 150 frames.
- Sim behaviour unchanged. 34 tests.

## 0.10.0 - 2026-12-17
- Scout/Bulwark opening fix (closes #9): attuned starting weapons.
  Diagnosis from the v0.9.0 audit: Orbit Blades and Nova Pulse
  already one-shot early Husks, so damage was not the bottleneck;
  reach was. Darts kill at 560px and hold fire for a target, while
  blades only hit near a fleeing player and the nova pulsed empty
  ground on a fixed timer. Scout's Orbit Blades now start on the
  128px Blade Ring radius (evolution still adds +3 blades, no
  extra reach). Bulwark's Nova Pulse starts at the level-2 radius
  (194px) with the level-3 period (1.86s) and holds its charge
  until a foe is inside the shockwave; radius, period and hold
  converge to the standard weapon at level 3. Drafted weapons and
  Ashling are untouched, so late game is unchanged.
- Audit bot, 10 minutes, before -> after (QA.md): first level
  Scout 48.1s -> 30.1s (seed 7) and 44.5s -> 21.2s (seed 42),
  Bulwark 38.5s -> 24.2s and 48.3s -> 35.7s; Ashling identical
  (15.3s/15.8s, same end state). Neither Scout nor Bulwark is
  worse on seeds 7/42 by survival, level or kills (Bulwark now
  survives seed 7; Scout seed 42 ends HP 101 vs 6). Seed 99 full
  runs regress despite faster openings (draft/chest luck
  reshuffled by earlier drafts); recorded in QA.md, not tuned
  against.
- 34 tests (2 new: attuned reach/convergence and drafted weapons
  unattuned, attuned nova hold-charge vs drafted metronome).

## 0.9.0 - 2026-12-17
- Per-character balance audit (closes #7): `audit --character
  ashling|scout|bulwark` (also `--character=<name>`, any position;
  positional minutes/seed unchanged). Unknown characters and flags
  exit 2 instead of silently auditing Ashling. Runs use a fresh meta
  (no ranks) so characters compare on base stats, and the header
  prints the character. Default Ashling output is unchanged from
  v0.7.0/v0.8.0 (seed 7 died 583s at level 25, 6,545 kills; seed 42
  level 26, 6,730 kills, HP 29/100).
- First Scout/Bulwark measurements (bot, 10 min, QA.md): Scout died
  400s on seed 7 (level 23, 2,785 kills) and survived seed 42 at
  HP 6/135 (level 29, 5,881 kills); Bulwark died 505s on seed 7
  (level 21, 6,380 kills) and survived seed 42 at HP 16/165
  (level 25, 7,281 kills). Both reach level 2 far later than
  Ashling (38-48s vs 15s): their starting weapons clear the opening
  trickle slowly for this bot. Recorded as a finding, not yet tuned.
- 32 tests (3 new audit argument-parsing tests; 29 sim tests
  unchanged).

## 0.8.0 - 2026-12-17
- Pause menu and run summary (closes #4): Esc or P during a live run
  freezes the sim (client state only, deterministic core untouched)
  and shows a PAUSED overlay with survival time, level, kills, boss
  kills, current weapons with levels (evolved names in gold) and a
  controls hint. Frame dt stays capped and the sim is not stepped
  while paused, so resuming never jumps time; particles, damage
  numbers, arcs and banners freeze too. Pause is ignored on the
  character-select, level-up draft and game-over screens, and resets
  on a new run.
- Game-over screen now shows the full run summary: time survived,
  level, kills, boss kills, chests opened, and final weapons with
  levels, above the ember shop.
- Sim tests unchanged at 29 (no core changes).

## 0.7.0 - 2026-12-17
- Fourth weapon (closes #5): Grave Arc, chain lightning in the sim
  core. Strikes the nearest foe within 460px, then leaps to the
  nearest unstruck foe within 190px, 2 + level/2 jumps, damage 30
  scaling with level and falling to 75% per jump. The charge is held
  while no foe is in range. At level 5 it evolves into Stormreap:
  +3 jumps, 260px leaps, 90% falloff. Joins the level-up draft and
  chest reward pool; each segment is an Event::Arc the client draws
  as fading jagged lightning. Ties break by enemy id, so chains are
  deterministic.
- Audit bot, 10 minutes, before -> after: seed 7 level 22 -> 25,
  kills 7604 -> 6545, survived at HP 9/125 -> died at 583s; seed 42
  level 24 -> 26, kills 6005 -> 6730, end HP 62/125 -> 29/100, boss
  killed both seeds both times. Honest read: a fourth weapon dilutes
  the draft (levels split four ways, fewer survival picks), so the
  bot is more fragile even as seed 42 kills more. A damage buff to 38
  was tried and made seed 7 die earlier (427s) while seed 42 got
  easier, which is draft/chest luck dominating; 30 stays.
- 29 sim tests (2 new: chain order/falloff/no-restrike/held charge,
  Stormreap jump count, leap range and falloff).

## 0.6.0 - 2026-12-16
- Characters (closes #6): three selectable loadouts defined as data in
  the sim core - Ember Ashling (100 HP, balanced, Ember Darts), Sable
  Scout (85 HP, +15% speed, wide magnet, Orbit Blades), Cinder Bulwark
  (140 HP, slower, 8% armor, Nova Pulse). Pre-run select screen (keys
  1-3 or click), C on game over returns to it, choice persists in the
  save (`character=` line; old saves and junk tokens default to
  Ashling). Meta ranks stack on character base stats.
- Default Ashling loadout is byte-identical to the v0.5.0 start, so
  audit numbers are unchanged (seed 7: level 22, 7,604 kills, HP 9/125).
- 27 sim tests (2 new: distinct loadouts + unchanged default, meta
  stacking + save persistence/junk tolerance).

## 0.5.0 - 2026-12-16
- Meta-progression between runs, in the deterministic sim core: every
  run banks embers (kills/25 + level x2 + boss kills x50 + survival
  minutes x10, scaled by Ember Greed) that buy permanent ranks in
  five tracks (Ember Vitality +10 HP, Dusk Swiftness +3% speed, Grave
  Magnetism +15% pickup radius, Warding Weave -2% contact damage,
  Ember Greed +10% embers), five ranks each at 40/110/240/430/680
  embers. Maxing all five tracks costs 7,500 embers, roughly fifteen
  strong 10-minute runs; a first strong run (~500 embers) buys the
  opening ranks.
- Game-over screen is the shop (keys 1-5 buy, R runs again), HUD shows
  the ember balance, progress persists in a versioned plain-text save
  (`duskswarm-save.txt`, `DUSKSWARM_SAVE` overrides) with a tolerant
  parser: junk lines and out-of-range ranks are ignored/clamped.
- A fresh save applies no modifiers, so audit-bot and bench numbers
  are unchanged from v0.4.0.
- 25 sim tests (4 new: cost curve and buy rules, payout/award math,
  ranks applied to a fresh sim, save round-trip and junk tolerance).

## 0.4.0 - 2026-12-16
- Weapon evolutions at level 5, in the deterministic sim core:
  Ember Darts -> Dart Storm (+2 projectiles, homing at 2.2 rad/s toward
  the nearest foe within 420px), Orbit Blades -> Blade Ring (+3 blades,
  ring radius 92 -> 128), Nova Pulse -> Nova Chain (second pulse 0.45s
  later at 60% damage and 85% radius, centered where you stand then).
  Evolved form is kept through the level-8 cap.
- Draft cards promise the evolution at level 4, the HUD lists weapons
  with evolved names, and evolving fires a banner plus a particle burst.
- Audit bot, 10 minutes, before -> after: seed 7 level 28 -> 22, kills
  7942 -> 7604, end HP 148/225 -> 9/125, boss killed both; seed 42
  level 23 -> 24, kills 6965 -> 6005, end HP 32/125 -> 62/125, boss
  killed both. Kill totals are bounded by the 2600 alive-enemy spawn
  cap and chest luck swings the draft, so the honest read is: the bot
  is still pressured to near-death on seed 7 and the boss still dies;
  evolutions are a power jump, not a free win.
- 21 sim tests (4 new: evolution threshold/names/event, dart storm
  count + homing bend, blade ring count/radius/reach, nova chain
  delayed pulse).

## 0.3.0 - 2026-12-16
- Boss wave every 5 minutes: 10-second warning banner, Dusk Warden boss
  with health bar, locked-line charge lunge every 7 seconds, health
  scaling per wave.
- Reward chests: elites drop a 1-reward chest, bosses drop a 3-reward
  chest; rewards roll deterministically from the level-up pool.
- Audit bot flees bosses/elites, seeks chests, and reports boss kills
  and chests opened. Boss tuned by measurement: slow bosses were kited
  forever and never died; the shipped boss is fast and charges, and the
  bot kills it on all four audited seeds.
- 17 sim tests (boss schedule, chest rewards, boss recycling, charge).

## 0.2.0 - 2026-12-16
- Balance and visual audit: quadratic XP, weapon cap, separation
  steering, pierce hit-once, queued level-up choices, damage numbers,
  particles, screen shake. See QA.md.

## 0.1.0 - 2026-12-16
- First release: deterministic sim core, macroquad client, headless
  bench and GIF renderer, 3 weapons, 4 enemy kinds plus elites.
