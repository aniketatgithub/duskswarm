# Duskswarm notes

Repo: https://github.com/aniketatgithub/duskswarm (v0.12.0, Dec 17 2026)
Local: ~/workspace/games/duskswarm. Rust toolchain: ~/workspace/.cargo-dusk/bin/cargo
(RUSTUP_HOME=~/workspace/.rustup-dusk CARGO_HOME=~/workspace/.cargo-dusk, CARGO_BUILD_JOBS=2)

State: v0.4.0 weapon evolutions shipped (Dart Storm +2 homing darts
2.2rad/s, Blade Ring +3 blades r128, Nova Chain 2nd pulse 0.45s/60%/85%).
Audit before->after seed7 HP148/225->9/125 kills7942->7604, seed42
HP32/125->62/125 kills6965->6005, boss killed both both times. 21 tests.
Prior: v0.3.0 boss waves + chests shipped. Boss every 300s (10s warning
banner, charge lunge every 7s, HP bar), elite chest 1 reward, boss chest
3 rewards. Audit bot kills the wave-1 boss on seeds 7/42/99/1 and opens
chests; ends 10min at HP 32-148. 17 tests. Deterministic sim core (src/lib.rs, zero deps), macroquad
client, bench + gif headless bins. 7 sim tests, clippy clean, CI on push.
Perf (2-CPU VM, release, single thread): 100k enemies 3.97ms/step,
50k 1.94ms, 10k 0.38ms. GIF: docs/demo.gif (150 frames, bot-driven).

Next queue (loop):
3. Meta-progression: ember currency, permanent upgrades, save file.
4. Characters with distinct starting weapons/stats.
5. WASM build (macroquad supports it) + itch.io page.
6. Data-driven weapons/enemies (TOML) as modding wedge.
7. Audio: procedural hits/pickups via macroquad audio.
8. Starter issues for contributors; awesome-rust/gamedev listings.
9. X dev GIF cadence: 100k-enemy bench clip is the launch hook.

## v0.5.0 meta-progression (2026-12-16 evening)
Ember currency: payout kills/25 + level*2 + boss*50 + minutes*10,
greed-scaled. Five tracks x5 ranks (vitality/swiftness/magnetism/
warding/greed), costs 40/110/240/430/680, max-all 7,500 embers.
Meta in sim core (pure, save string DUSKMETA1 tolerant parse), client
owns duskswarm-save.txt (DUSKSWARM_SAVE override), game-over shop
keys 1-5. Fresh save = no modifiers; audit seed7 identical to v0.4
(L22, 7604 kills, HP 9/125, payout 498 embers). 25 tests, CI green,
release v0.5.0. New issue #6 characters. Open: #1 audio, #3 TOML,
#4 pause, #5 fourth weapon, #6 characters.
Next queue: characters (#6) or WASM/itch; fourth weapon (#5).

## v0.6.0 characters (2026-12-16 night, closes #6)
Ashling (default, unchanged audit seed7 L22/7604/HP9/125), Sable Scout
85HP/248spd/150magnet Orbit, Cinder Bulwark 140HP/185spd/95magnet/8%
armor Nova. Character data in core, pre-run select (1-3/click), C on
game over reselects, persisted character= in save, meta stacks.
27 tests, clippy/fmt clean. Open: #1 audio, #3 TOML, #4 pause,
#5 fourth weapon. Next queue: fourth weapon (#5) or pause (#4)/WASM.

## v0.7.0 Grave Arc (2026-12-17, closes #5)
Fourth weapon: chain lightning, nearest within 460, leaps 190px,
2+level/2 jumps, dmg 30, falloff 0.75/jump, charge held out of
range. Evolves Stormreap: +3 jumps, 260px leaps, 0.9 falloff.
Event::Arc segments drawn as jagged fading lines in client.
Audit before->after: seed7 L22/7604/HP9 alive -> L25/6545 died 583s;
seed42 L24/6005/HP62 -> L26/6730/HP29; boss killed both both.
Draft dilution makes bot more fragile; dmg38 trial was worse on
seed7 (died 427s), kept 30. 29 tests. Open: #1 audio, #3 TOML,
#4 pause, #7 audit --character. Next: pause (#4) or WASM/itch.

## v0.8.0 pause + run summary (2026-12-17, closes #4)
Esc/P client-only pause: sim not stepped, dt zeroed for particles/
numbers/arcs/banner, overlay with time/level/kills/boss kills/loadout
+ controls hint, no resume time jump (dt cap unchanged). Ignored on
select/draft/game-over, reset on new run. Game-over summary adds boss
kills, chests opened, final weapons. Core untouched, 29 tests.
Open: #1 audio, #3 TOML, #7 audit --character, #8 arc in GIF.
Next: WASM/itch or audio (#1).

## v0.9.0 per-character audit (2026-12-17, closes #7)
audit --character ashling|scout|bulwark (strict parse, exit 2 on
typos, fresh meta). Default Ashling identical to v0.7 numbers.
Scout seed7 died 400s L23/2785, seed42 survived HP6/135 L29/5881;
Bulwark seed7 died 505s L21/6380, seed42 HP16/165 L25/7281.
Finding: Scout/Bulwark first level 38-48s vs Ashling 15s (starting
weapon early clear); not tuned yet, may be bot artifact. 32 tests.
Open: #1 audio, #3 TOML, #8 arc in GIF. Next: WASM/itch or audio.

## v0.10.0 attuned starting weapons (2026-12-17, closes #9)
Diagnosis: Orbit/Nova damage already one-shots early Husks; reach
was the opening bottleneck (darts kill at 560px + hold fire, blades
hit ~134px from a fleeing bot, nova pulsed empty ground every
2.22s). Fix: Scout Orbit ring 128 from L1 (evolution adds blades
only); Bulwark Nova radius 194 + period 1.86 + hold-charge until
foe in range, all converging at weapon L3. Drafted weapons and
Ashling untouched (audit identical). First level: Scout 48.1->30.1
/ 44.5->21.2, Bulwark 38.5->24.2 / 48.3->35.7; neither worse on
seeds 7/42 full runs; seed 99 full runs regress on draft luck
(QA.md). Rejected variants recorded in QA.md. 34 tests.
Open: #1 audio, #3 TOML, #8 arc in GIF. Next: WASM/itch or audio.

## v0.11.0 truthful weapon rendering (2026-12-17, closes #10 #8)
Both contributor PRs by JayDev-27: #11 nova_flash_radius()
(private field, set in apply_nova; ring drawn from it in client
+ GIF, tests pin 194/172/326/85% chain), #12 Grave Arc jagged
fading segments in GIF renderer + demo loadout equips it.
LESSON: check open PRs/claims before shipping queue items; a
duplicate maintainer commit (3914813) was reverted (f7431f9)
so contributor PRs landed instead. demo.gif regenerated from
merged code, arc in 66/150 frames. 34 tests. Open: #1 audio,
#3 TOML. Next: WASM/itch or audio (#1), check PRs first.

## v0.12.0 chests + boss in demo GIF (2026-12-17, closes #13)
gif.rs only, sim core untouched. draw_chest mirrors client (brown
[120,72,20], lid [180,110,30], gold strap/ring, bob; 34 boss vs
24 elite world px x0.62), drawn after swarm so not buried.
draw_enemy extracted; boss pass on top, culling margin 30->70.
Boss cues ported from client: rose [244,63,94] double ring outside
gold elite ring, bottom HP bar 56% width, brute horns (boss
r*0.30, dark-backed), scaled eyes/pupils/angled brows. Scene seeds
wave-1 boss at (330,-150) + elite chest (95,-160) + boss chest
(-130,-110) ahead of bot path; neither opened, boss alive at end.
Pixel check on PPM frames: chest body+lid colours in 80/150
frames (0-79), rose in 150/150; visually verified frames 10/40.
34 tests. Open: #1 audio, #3 TOML. Next: WASM/itch or audio (#1),
check PRs first.
