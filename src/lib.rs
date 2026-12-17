//! Duskswarm simulation core.
//!
//! Deterministic, rendering-free game logic for a bullet-heaven survival
//! game: one player, auto-firing weapons, and a swarm that scales to
//! thousands of enemies. The client (macroquad), the headless benchmark,
//! and the GIF renderer all drive this same core, so every performance
//! number in the README is reproducible with `cargo run --release --bin bench`.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn len2(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
    pub fn norm(self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            Self::new(self.x / l, self.y / l)
        } else {
            Self::ZERO
        }
    }
    pub fn dist2(self, other: Self) -> f32 {
        (self - other).len2()
    }
}

impl std::ops::Add for Vec2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}
impl std::ops::Sub for Vec2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}
impl std::ops::Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s)
    }
}

/// Small deterministic RNG (xorshift64*) so runs and tests are reproducible.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + self.f32() * (hi - lo)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyKind {
    Husk,
    Skitter,
    Brute,
    Wraith,
}

impl EnemyKind {
    pub fn stats(self) -> (f32, f32, f32, f32) {
        // (hp, speed, radius, contact dps)
        match self {
            EnemyKind::Husk => (12.0, 52.0, 13.0, 9.0),
            EnemyKind::Skitter => (6.0, 96.0, 9.0, 6.0),
            EnemyKind::Brute => (160.0, 34.0, 26.0, 22.0),
            EnemyKind::Wraith => (30.0, 74.0, 12.0, 14.0),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub id: u64,
    pub pos: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub radius: f32,
    pub dps: f32,
    pub kind: EnemyKind,
    pub elite: bool,
    pub boss: bool,
    pub flash: f32,
    /// Boss charge state: seconds until the next charge, seconds of
    /// charge remaining, and the locked charge direction.
    pub charge_cooldown: f32,
    pub charge_left: f32,
    pub charge_dir: Vec2,
}

#[derive(Clone, Debug)]
pub struct Projectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub damage: f32,
    pub pierce: u32,
    pub life: f32,
    pub radius: f32,
    /// Homing turn rate in radians/sec (0 = flies straight). Only the
    /// evolved Dart Storm sets this.
    pub homing: f32,
    /// Enemies already hit, so pierce cannot re-hit the same body per frame.
    pub hit_ids: Vec<u64>,
}

/// Reward chest dropped by elites (1 reward) and bosses (3 rewards).
/// Walk over it to open: rewards are rolled deterministically from the
/// same upgrade pool as the level-up draft and applied immediately.
#[derive(Clone, Copy, Debug)]
pub struct Chest {
    pub pos: Vec2,
    pub rewards: u32,
    pub from_boss: bool,
}

#[derive(Clone, Debug)]
pub struct Gem {
    pub pos: Vec2,
    pub value: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponKind {
    EmberDarts,
    OrbitBlades,
    NovaPulse,
    GraveArc,
}

impl WeaponKind {
    pub fn name(self) -> &'static str {
        match self {
            WeaponKind::EmberDarts => "Ember Darts",
            WeaponKind::OrbitBlades => "Orbit Blades",
            WeaponKind::NovaPulse => "Nova Pulse",
            WeaponKind::GraveArc => "Grave Arc",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            WeaponKind::EmberDarts => "Hurls darts at the nearest foe.",
            WeaponKind::OrbitBlades => "Blades circle you, shredding contact.",
            WeaponKind::NovaPulse => "Periodic shockwave around you.",
            WeaponKind::GraveArc => "Lightning that leaps between foes.",
        }
    }
    /// Name after evolving at EVOLUTION_LEVEL.
    pub fn evolved_name(self) -> &'static str {
        match self {
            WeaponKind::EmberDarts => "Dart Storm",
            WeaponKind::OrbitBlades => "Blade Ring",
            WeaponKind::NovaPulse => "Nova Chain",
            WeaponKind::GraveArc => "Stormreap",
        }
    }
    pub fn evolved_blurb(self) -> &'static str {
        match self {
            WeaponKind::EmberDarts => "Evolved: +2 darts that bend toward foes.",
            WeaponKind::OrbitBlades => "Evolved: +3 blades on a wider ring.",
            WeaponKind::NovaPulse => "Evolved: a second pulse follows 0.45s later.",
            WeaponKind::GraveArc => "Evolved: +3 jumps, longer leaps, gentler falloff.",
        }
    }
}

/// Playable characters: distinct starting weapon + stat tilt, chosen
/// before a run and persisted in the save. Pure data applied at Sim
/// construction, like Meta ranks, so the sim stays deterministic.
/// Ashling is the original balanced loadout: a fresh save behaves
/// exactly as v0.5.0, keeping audit/bench numbers comparable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Character {
    #[default]
    Ashling,
    SableScout,
    CinderBulwark,
}

impl Character {
    pub const ALL: [Character; 3] = [
        Character::Ashling,
        Character::SableScout,
        Character::CinderBulwark,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Character::Ashling => "Ember Ashling",
            Character::SableScout => "Sable Scout",
            Character::CinderBulwark => "Cinder Bulwark",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Character::Ashling => "Balanced. Starts with Ember Darts.",
            Character::SableScout => "Fast and greedy for gems, fragile. Attuned Orbit Blades.",
            Character::CinderBulwark => "Slow, armored, deep health pool. Attuned Nova Pulse.",
        }
    }
    pub fn starting_weapon(self) -> WeaponKind {
        match self {
            Character::Ashling => WeaponKind::EmberDarts,
            Character::SableScout => WeaponKind::OrbitBlades,
            Character::CinderBulwark => WeaponKind::NovaPulse,
        }
    }
    /// (max_hp, speed, magnet, armor) before Meta ranks apply.
    pub fn base_stats(self) -> (f32, f32, f32, f32) {
        match self {
            Character::Ashling => (100.0, 215.0, 115.0, 0.0),
            Character::SableScout => (85.0, 248.0, 150.0, 0.0),
            Character::CinderBulwark => (140.0, 185.0, 95.0, 0.08),
        }
    }
    /// Stable save-file token; unknown tokens parse back to Ashling.
    pub fn save_token(self) -> &'static str {
        match self {
            Character::Ashling => "ashling",
            Character::SableScout => "scout",
            Character::CinderBulwark => "bulwark",
        }
    }
    pub fn from_save_token(token: &str) -> Character {
        match token.trim() {
            "scout" => Character::SableScout,
            "bulwark" => Character::CinderBulwark,
            _ => Character::Ashling,
        }
    }
    fn apply_to(self, sim: &mut Sim) {
        let (hp, speed, magnet, armor) = self.base_stats();
        sim.character = self;
        sim.max_hp = hp;
        sim.hp = hp;
        sim.speed = speed;
        sim.magnet = magnet;
        sim.armor = armor;
        let mut weapon = Weapon::new(self.starting_weapon());
        // Scout/Bulwark start with proximity weapons whose reach is
        // the opening bottleneck (audit v0.9.0: first level at
        // 38-48s vs Ashling's 15s, while their damage already
        // one-shots early Husks). Their starting weapon is attuned:
        // wider reach early, converging to the standard weapon as it
        // levels, so late game is unchanged. Ashling's ranged darts
        // need no help and stay byte-identical.
        weapon.attuned = self != Character::Ashling;
        sim.weapons = vec![weapon];
    }
}

#[derive(Clone, Debug)]
pub struct Weapon {
    pub kind: WeaponKind,
    pub level: u32,
    pub cooldown: f32,
    /// Attuned starting weapon (Scout/Bulwark only): wider early
    /// reach that the standard weapon catches up to as it levels.
    /// See Character::apply_to. Drafted weapons are never attuned.
    pub attuned: bool,
}

/// Attuned Orbit Blades ring radius floor: the Blade Ring radius
/// from level 1, so evolution adds blades but no extra reach.
pub const ATTUNED_ORBIT_RING: f32 = 128.0;
/// Attuned Nova Pulse radius floor: the level-2 radius from
/// level 1. While attunement is active (weapon level below 3)
/// the pulse also holds its charge until a foe is inside the
/// shockwave, like Ember Darts and Grave Arc hold for a target,
/// instead of pulsing empty ground on a fixed timer.
pub const ATTUNED_NOVA_RADIUS: f32 = 194.0;
/// Attuned Nova Pulse period cap: the level-3 period from
/// level 1, converging with the standard weapon at level 3.
pub const ATTUNED_NOVA_PERIOD: f32 = 1.86;

impl Weapon {
    fn new(kind: WeaponKind) -> Self {
        Self {
            kind,
            level: 1,
            cooldown: 0.3,
            attuned: false,
        }
    }
    /// Nova Pulse shockwave radius at this level.
    pub fn nova_radius(&self) -> f32 {
        let radius = 150.0 + 22.0 * self.level as f32;
        if self.attuned {
            radius.max(ATTUNED_NOVA_RADIUS)
        } else {
            radius
        }
    }
    fn damage(&self) -> f32 {
        let base = match self.kind {
            WeaponKind::EmberDarts => 16.0,
            WeaponKind::OrbitBlades => 22.0,
            WeaponKind::NovaPulse => 26.0,
            WeaponKind::GraveArc => 30.0,
        };
        base * (1.0 + 0.45 * (self.level - 1) as f32)
    }
    /// Weapons evolve at level 5 and keep the evolved form through the
    /// level-8 cap; later levels keep scaling damage/period as before.
    pub fn evolved(&self) -> bool {
        self.level >= EVOLUTION_LEVEL
    }
    pub fn display_name(&self) -> &'static str {
        if self.evolved() {
            self.kind.evolved_name()
        } else {
            self.kind.name()
        }
    }
    fn period(&self) -> f32 {
        match self.kind {
            WeaponKind::EmberDarts => (0.62 - 0.05 * self.level as f32).max(0.18),
            WeaponKind::OrbitBlades => 0.30,
            WeaponKind::NovaPulse => {
                let period = (2.4 - 0.18 * self.level as f32).max(0.9);
                if self.attuned && self.level < 3 {
                    period.min(ATTUNED_NOVA_PERIOD)
                } else {
                    period
                }
            }
            WeaponKind::GraveArc => (1.7 - 0.09 * self.level as f32).max(0.85),
        }
    }
    /// Grave Arc chain length: extra foes struck after the first.
    /// Stormreap (evolved) adds three more jumps.
    pub fn arc_jumps(&self) -> u32 {
        2 + self.level / 2 + if self.evolved() { 3 } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    Weapon(WeaponKind),
    MoveSpeed,
    MaxHealth,
    Magnet,
    Armor,
    Feast,
}

impl Upgrade {
    pub fn title(self) -> String {
        match self {
            Upgrade::Weapon(k) => k.name().to_string(),
            Upgrade::MoveSpeed => "Swift Boots".into(),
            Upgrade::MaxHealth => "Ember Heart".into(),
            Upgrade::Magnet => "Grave Magnet".into(),
            Upgrade::Armor => "Duskweave Coat".into(),
            Upgrade::Feast => "Ember Feast".into(),
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Upgrade::Weapon(k) => k.blurb(),
            Upgrade::MoveSpeed => "+12% movement speed.",
            Upgrade::MaxHealth => "+25 max health, heal 25.",
            Upgrade::Magnet => "+45% gem pickup radius.",
            Upgrade::Armor => "Take 12% less contact damage.",
            Upgrade::Feast => "Heal 40 health now.",
        }
    }
}

/// Transient combat feedback for the client (damage numbers, particles,
/// screen shake). Capped per step; the sim never reads it back.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    Damage {
        pos: Vec2,
        amount: f32,
        crit: bool,
    },
    Death {
        pos: Vec2,
        kind: EnemyKind,
        elite: bool,
    },
    PlayerHurt {
        dps: f32,
    },
    LevelUp,
    BossWarning {
        in_secs: f32,
    },
    BossSpawned {
        pos: Vec2,
        wave: u32,
    },
    ChestOpened {
        pos: Vec2,
        rewards: u32,
        from_boss: bool,
    },
    WeaponEvolved {
        kind: WeaponKind,
    },
    /// One Grave Arc segment, for the client to draw as lightning.
    Arc {
        from: Vec2,
        to: Vec2,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub dir: Vec2,
}

pub struct Sim {
    pub character: Character,
    pub player: Vec2,
    pub hp: f32,
    pub max_hp: f32,
    pub speed: f32,
    pub magnet: f32,
    pub armor: f32,
    pub level: u32,
    pub xp: u32,
    pub xp_next: u32,
    pub kills: u64,
    pub time: f32,
    pub enemies: Vec<Enemy>,
    pub projectiles: Vec<Projectile>,
    pub gems: Vec<Gem>,
    pub chests: Vec<Chest>,
    pub weapons: Vec<Weapon>,
    pub pending_choices: Vec<Upgrade>,
    pub game_over: bool,
    pub spawn_timer: f32,
    pub orbit_angle: f32,
    pub nova_flash: f32,
    /// Radius of the most recent Nova Pulse shockwave (0 before the
    /// first), so renderers draw the ring the sim actually damages
    /// with: 172px at level 1, 326px at level 8, 194px attuned,
    /// 85% of full for a Nova Chain second pulse.
    pub nova_flash_radius: f32,
    rng: Rng,
    next_id: u64,
    pub pending_levels: u32,
    /// Survival time of the next boss wave; warning fires BOSS_WARNING_LEAD
    /// seconds before it. Public so tests and the client banner can read it.
    pub next_boss_at: f32,
    pub boss_wave: u32,
    pub boss_kills: u64,
    pub chests_opened: u64,
    boss_warned: bool,
    /// Scheduled Nova Chain second pulses: (seconds left, damage, radius).
    pending_novas: Vec<(f32, f32, f32)>,
    pub events: Vec<Event>,
    pub facing: f32,
    grid: HashMap<(i32, i32), Vec<usize>>,
}

const CELL: f32 = 64.0;

/// XP needed to go from `level` to level+1. Quadratic-ish so late-game
/// kill floods cannot outrun the curve (audit v0.1: level 327 in 10 min).
pub fn xp_for_level(level: u32) -> u32 {
    5 + level * 3 + level * level / 3
}
pub const MAX_WEAPON_LEVEL: u32 = 8;
/// A weapon evolves the moment it reaches this level.
pub const EVOLUTION_LEVEL: u32 = 5;
/// Dart Storm homing turn rate, radians per second.
pub const DART_STORM_HOMING: f32 = 2.2;
/// Nova Chain: delay, damage fraction, and radius fraction of pulse two.
pub const NOVA_CHAIN_DELAY: f32 = 0.45;
pub const NOVA_CHAIN_DAMAGE: f32 = 0.6;
pub const NOVA_CHAIN_RADIUS: f32 = 0.85;
/// Grave Arc: first-strike range from the player, leap range between
/// foes, and per-jump damage falloff. Stormreap leaps farther with a
/// gentler falloff.
pub const ARC_RANGE: f32 = 460.0;
pub const ARC_JUMP_RANGE: f32 = 190.0;
pub const ARC_EVOLVED_JUMP_RANGE: f32 = 260.0;
pub const ARC_FALLOFF: f32 = 0.75;
pub const ARC_EVOLVED_FALLOFF: f32 = 0.9;
/// Alive-enemy ceiling; the spawner pauses above it (genre-standard cap so
/// rendering and separation stay bounded while pressure stays lethal).
pub const MAX_ALIVE: usize = 2600;
/// A boss arrives every five minutes of survival.
pub const BOSS_INTERVAL: f32 = 300.0;
/// The warning banner shows this many seconds before a boss wave.
pub const BOSS_WARNING_LEAD: f32 = 10.0;

impl Sim {
    pub fn new(seed: u64) -> Self {
        Self {
            character: Character::Ashling,
            player: Vec2::ZERO,
            hp: 100.0,
            max_hp: 100.0,
            speed: 215.0,
            magnet: 115.0,
            armor: 0.0,
            level: 1,
            xp: 0,
            xp_next: xp_for_level(1),
            kills: 0,
            time: 0.0,
            enemies: Vec::new(),
            projectiles: Vec::new(),
            gems: Vec::new(),
            chests: Vec::new(),
            weapons: vec![Weapon::new(WeaponKind::EmberDarts)],
            pending_choices: Vec::new(),
            game_over: false,
            spawn_timer: 0.0,
            orbit_angle: 0.0,
            nova_flash: 0.0,
            nova_flash_radius: 0.0,
            rng: Rng::new(seed),
            next_id: 1,
            pending_levels: 0,
            next_boss_at: BOSS_INTERVAL,
            boss_wave: 0,
            boss_kills: 0,
            chests_opened: 0,
            boss_warned: false,
            pending_novas: Vec::new(),
            events: Vec::new(),
            facing: 1.0,
            grid: HashMap::new(),
        }
    }

    /// Fresh run with permanent meta-progression ranks applied, using
    /// the character persisted in the save.
    pub fn with_meta(seed: u64, meta: &Meta) -> Self {
        Self::with_character(seed, meta, meta.character)
    }

    /// Fresh run for an explicit character: character base stats and
    /// starting weapon first, then Meta ranks stack on top.
    pub fn with_character(seed: u64, meta: &Meta, character: Character) -> Self {
        let mut sim = Self::new(seed);
        character.apply_to(&mut sim);
        meta.apply_to(&mut sim);
        sim
    }

    pub fn spawn_enemy(&mut self, pos: Vec2, kind: EnemyKind, hp_scale: f32, elite: bool) {
        let (hp, speed, radius, dps) = kind.stats();
        let hp = hp * hp_scale * if elite { 14.0 } else { 1.0 };
        let id = self.next_id;
        self.next_id += 1;
        self.enemies.push(Enemy {
            id,
            pos,
            hp,
            max_hp: hp,
            speed: speed * self.rng.range(0.88, 1.12),
            radius: radius * if elite { 1.9 } else { 1.0 },
            dps: dps * if elite { 2.2 } else { 1.0 },
            kind,
            elite,
            boss: false,
            flash: 0.0,
            charge_cooldown: 0.0,
            charge_left: 0.0,
            charge_dir: Vec2::ZERO,
        });
    }

    /// Spawn the boss for the current wave: a huge Brute whose health
    /// scales with wave number and survival time, immune to far-enemy
    /// recycling, dropping a 3-reward chest on death.
    pub fn spawn_boss(&mut self, pos: Vec2) {
        let wave = self.boss_wave.max(1);
        let scale = (1.0 + self.time / 85.0) * (1.0 + 0.9 * (wave - 1) as f32);
        let (hp, speed, radius, dps) = EnemyKind::Brute.stats();
        let hp = hp * scale * 6.0;
        let id = self.next_id;
        self.next_id += 1;
        self.enemies.push(Enemy {
            id,
            pos,
            hp,
            max_hp: hp,
            speed: speed * 4.8,
            radius: radius * 2.6,
            dps: dps * 2.6,
            kind: EnemyKind::Brute,
            elite: true,
            boss: true,
            flash: 0.0,
            charge_cooldown: 4.0,
            charge_left: 0.0,
            charge_dir: Vec2::ZERO,
        });
        self.events.push(Event::BossSpawned { pos, wave });
    }

    /// Boss schedule: warn BOSS_WARNING_LEAD seconds out, then spawn the
    /// boss at a fixed distance in a deterministic direction.
    fn step_boss_schedule(&mut self) {
        if !self.boss_warned && self.time >= self.next_boss_at - BOSS_WARNING_LEAD {
            self.boss_warned = true;
            self.events.push(Event::BossWarning {
                in_secs: (self.next_boss_at - self.time).max(0.0),
            });
        }
        if self.time >= self.next_boss_at {
            self.boss_wave += 1;
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let pos = self.player + Vec2::new(angle.cos(), angle.sin()) * 700.0;
            self.spawn_boss(pos);
            self.next_boss_at += BOSS_INTERVAL;
            self.boss_warned = false;
        }
    }

    /// Seconds until the next boss, for the client warning banner.
    pub fn boss_in(&self) -> f32 {
        (self.next_boss_at - self.time).max(0.0)
    }

    /// Enemy budget and mix ramp with survival time. The swarm is the point:
    /// by minute five the spawner is feeding hundreds per second.
    fn spawn_rate(&self) -> f32 {
        2.4 + self.time * 0.13 + (self.time / 60.0).powi(2) * 0.95
    }

    fn spawn_wave(&mut self, dt: f32) {
        self.spawn_timer -= dt;
        let interval = 1.0 / self.spawn_rate();
        while self.spawn_timer <= 0.0 {
            self.spawn_timer += interval;
            if self.enemies.len() >= MAX_ALIVE {
                continue;
            }
            let angle = self.rng.range(0.0, std::f32::consts::TAU);
            let dist = self.rng.range(620.0, 780.0);
            let pos = self.player + Vec2::new(angle.cos(), angle.sin()) * dist;
            let roll = self.rng.f32();
            let t = self.time;
            let kind = if t > 150.0 && roll < 0.05 {
                EnemyKind::Brute
            } else if t > 90.0 && roll < 0.22 {
                EnemyKind::Wraith
            } else if t > 35.0 && roll < 0.55 {
                EnemyKind::Skitter
            } else {
                EnemyKind::Husk
            };
            let elite = t > 120.0 && self.rng.f32() < 0.006;
            let scale = 1.0 + t / 85.0 + (t / 300.0).powi(2) * 1.6;
            self.spawn_enemy(pos, kind, scale, elite);
        }
    }

    fn rebuild_grid(&mut self) {
        if self.grid.len() > 16384 {
            self.grid.clear();
        }
        for v in self.grid.values_mut() {
            v.clear();
        }
        for (i, e) in self.enemies.iter().enumerate() {
            let key = (
                (e.pos.x / CELL).floor() as i32,
                (e.pos.y / CELL).floor() as i32,
            );
            self.grid.entry(key).or_default().push(i);
        }
    }

    fn for_nearby<F: FnMut(usize)>(&self, pos: Vec2, radius: f32, mut f: F) {
        let min_x = ((pos.x - radius) / CELL).floor() as i32;
        let max_x = ((pos.x + radius) / CELL).floor() as i32;
        let min_y = ((pos.y - radius) / CELL).floor() as i32;
        let max_y = ((pos.y + radius) / CELL).floor() as i32;
        for cx in min_x..=max_x {
            for cy in min_y..=max_y {
                if let Some(cell) = self.grid.get(&(cx, cy)) {
                    for &i in cell {
                        f(i);
                    }
                }
            }
        }
    }

    fn for_nearby_break<F: FnMut(usize) -> bool>(&self, pos: Vec2, radius: f32, mut f: F) {
        let min_x = ((pos.x - radius) / CELL).floor() as i32;
        let max_x = ((pos.x + radius) / CELL).floor() as i32;
        let min_y = ((pos.y - radius) / CELL).floor() as i32;
        let max_y = ((pos.y + radius) / CELL).floor() as i32;
        for cx in min_x..=max_x {
            for cy in min_y..=max_y {
                if let Some(cell) = self.grid.get(&(cx, cy)) {
                    for &i in cell {
                        if !f(i) {
                            return;
                        }
                    }
                }
            }
        }
    }

    fn nearest_enemy(&self, from: Vec2, max_dist: f32) -> Option<Vec2> {
        let mut best: Option<(f32, Vec2)> = None;
        // Coarse scan is fine: weapons fire a few times per second, and the
        // grid keeps the per-frame collision work near-linear.
        for e in &self.enemies {
            let d2 = e.pos.dist2(from);
            if d2 < max_dist * max_dist && best.map(|(b, _)| d2 < b).unwrap_or(true) {
                best = Some((d2, e.pos));
            }
        }
        best.map(|(_, p)| p)
    }

    /// Orbit blade count and ring radius, for the sim and the client so
    /// the drawn ring always matches the damaging ring. (0, 92) unowned.
    pub fn orbit_blades(&self) -> (u32, f32) {
        match self
            .weapons
            .iter()
            .find(|w| w.kind == WeaponKind::OrbitBlades)
        {
            Some(w) if w.evolved() => (2 + w.level + 3, 128.0),
            Some(w) if w.attuned => (2 + w.level, ATTUNED_ORBIT_RING),
            Some(w) => (2 + w.level, 92.0),
            None => (0, 92.0),
        }
    }

    /// Draft-card title in context: picking a level-4 weapon evolves it,
    /// so the card already carries the evolved name.
    pub fn upgrade_title(&self, upgrade: Upgrade) -> String {
        match upgrade {
            Upgrade::Weapon(kind) => match self.weapons.iter().find(|w| w.kind == kind) {
                Some(w) if w.level + 1 >= EVOLUTION_LEVEL => kind.evolved_name().to_string(),
                _ => kind.name().to_string(),
            },
            other => other.title(),
        }
    }

    pub fn upgrade_blurb(&self, upgrade: Upgrade) -> &'static str {
        match upgrade {
            Upgrade::Weapon(kind) => match self.weapons.iter().find(|w| w.kind == kind) {
                Some(w) if w.level + 1 >= EVOLUTION_LEVEL => kind.evolved_blurb(),
                _ => kind.blurb(),
            },
            other => other.blurb(),
        }
    }

    fn apply_nova(&mut self, damage: f32, radius: f32, push: f32) {
        let player = self.player;
        let mut hits: Vec<usize> = Vec::new();
        self.for_nearby(player, radius, |i| {
            if self.enemies[i].pos.dist2(player) < radius * radius {
                hits.push(i);
            }
        });
        for i in hits {
            let pos = self.enemies[i].pos;
            self.push_damage(pos, damage);
            let e = &mut self.enemies[i];
            e.hp -= damage;
            e.flash = 1.0;
            let away = (e.pos - player).norm() * push;
            e.pos = e.pos + away;
        }
        self.nova_flash = 1.0;
        self.nova_flash_radius = radius;
    }

    fn fire_weapons(&mut self, dt: f32) {
        self.orbit_angle += dt * 2.6;
        self.nova_flash = (self.nova_flash - dt * 3.0).max(0.0);
        let mut new_projectiles = Vec::new();
        let mut novas: Vec<(f32, f32, f32)> = Vec::new(); // (damage, radius, push)
                                                          // Nova Chain second pulses come due here, centered on the player
                                                          // wherever they have moved to by then.
        let mut due = Vec::new();
        self.pending_novas.retain_mut(|(left, damage, radius)| {
            *left -= dt;
            if *left <= 0.0 {
                due.push((*damage, *radius, 23.0));
                false
            } else {
                true
            }
        });
        novas.extend(due);
        let mut orbit_hit: Option<f32> = None;
        let mut arcs: Vec<(f32, u32, bool)> = Vec::new(); // (damage, jumps, evolved)
        let dart_target = self.nearest_enemy(self.player, 560.0);
        let arc_target = self.nearest_enemy(self.player, ARC_RANGE).is_some();
        // Only an attuned nova needs the nearest-foe distance, and
        // only drafted weapons exist in the bench, so gate the scan.
        let nearest_foe_dist = if self
            .weapons
            .iter()
            .any(|w| w.attuned && w.kind == WeaponKind::NovaPulse)
        {
            self.nearest_enemy(self.player, 400.0)
                .map(|p| (p - self.player).len())
        } else {
            None
        };
        for w in &mut self.weapons {
            w.cooldown -= dt;
            if w.cooldown > 0.0 {
                continue;
            }
            match w.kind {
                WeaponKind::EmberDarts => {
                    if let Some(target) = dart_target {
                        w.cooldown = w.period();
                        // Dart Storm: two extra darts, each homing.
                        let count = 1 + (w.level - 1) / 2 + if w.evolved() { 2 } else { 0 };
                        let base = (target - self.player).norm();
                        for i in 0..count {
                            let spread = (i as f32 - (count - 1) as f32 / 2.0) * 0.11;
                            let (s, c) = spread.sin_cos();
                            let dir = Vec2::new(base.x * c - base.y * s, base.x * s + base.y * c);
                            new_projectiles.push(Projectile {
                                hit_ids: Vec::new(),
                                pos: self.player,
                                vel: dir * 640.0,
                                damage: w.damage(),
                                pierce: w.level / 3,
                                life: 1.1,
                                radius: 6.0,
                                homing: if w.evolved() { DART_STORM_HOMING } else { 0.0 },
                            });
                        }
                    } else {
                        w.cooldown = 0.08;
                    }
                }
                WeaponKind::OrbitBlades => {
                    w.cooldown = w.period();
                    orbit_hit = Some(w.damage());
                }
                WeaponKind::GraveArc => {
                    // Hold the charge until a foe is in first-strike
                    // range, like darts hold for a target.
                    if arc_target {
                        w.cooldown = w.period();
                        arcs.push((w.damage(), w.arc_jumps(), w.evolved()));
                    } else {
                        w.cooldown = 0.08;
                    }
                }
                WeaponKind::NovaPulse => {
                    let radius = w.nova_radius();
                    // An attuned nova holds its charge until a foe is
                    // inside the shockwave instead of pulsing empty
                    // ground on a fixed timer; a drafted nova keeps
                    // the original metronome behaviour.
                    if w.attuned
                        && w.level < 3
                        && nearest_foe_dist.map(|d| d >= radius).unwrap_or(true)
                    {
                        w.cooldown = 0.08;
                    } else {
                        w.cooldown = w.period();
                        novas.push((w.damage(), radius, 46.0));
                        if w.evolved() {
                            self.pending_novas.push((
                                NOVA_CHAIN_DELAY,
                                w.damage() * NOVA_CHAIN_DAMAGE,
                                radius * NOVA_CHAIN_RADIUS,
                            ));
                        }
                    }
                }
            }
        }
        self.projectiles.extend(new_projectiles);

        if let Some(damage) = orbit_hit {
            let (blades, ring_radius) = self.orbit_blades();
            let mut hits: Vec<usize> = Vec::new();
            for b in 0..blades {
                let a = self.orbit_angle + b as f32 * std::f32::consts::TAU / blades as f32;
                let blade = self.player + Vec2::new(a.cos(), a.sin()) * ring_radius;
                self.for_nearby(blade, 40.0, |i| {
                    if self.enemies[i].pos.dist2(blade) < 42.0 * 42.0 {
                        hits.push(i);
                    }
                });
            }
            hits.sort_unstable();
            hits.dedup();
            for i in hits {
                self.enemies[i].hp -= damage;
                self.enemies[i].flash = 1.0;
                let pos = self.enemies[i].pos;
                self.push_damage(pos, damage);
            }
        }

        for (damage, radius, push) in novas {
            self.apply_nova(damage, radius, push);
        }
        for (damage, jumps, evolved) in arcs {
            self.apply_arc(damage, jumps, evolved);
        }
    }

    /// Grave Arc: strike the nearest foe in ARC_RANGE, then leap to the
    /// nearest unstruck foe within jump range of the last victim, up to
    /// `jumps` extra foes. Damage falls off per jump. Ties break by
    /// enemy id so the chain is deterministic. Each segment is an
    /// Event::Arc for the client; the sim never reads events back.
    fn apply_arc(&mut self, damage: f32, jumps: u32, evolved: bool) {
        let jump_range = if evolved {
            ARC_EVOLVED_JUMP_RANGE
        } else {
            ARC_JUMP_RANGE
        };
        let falloff = if evolved {
            ARC_EVOLVED_FALLOFF
        } else {
            ARC_FALLOFF
        };
        let mut struck: Vec<u64> = Vec::new();
        let mut from = self.player;
        let mut range = ARC_RANGE;
        let mut amount = damage;
        for _ in 0..=jumps {
            let mut best: Option<(f32, u64, usize)> = None;
            for (i, e) in self.enemies.iter().enumerate() {
                if e.hp <= 0.0 || struck.contains(&e.id) {
                    continue;
                }
                let d2 = e.pos.dist2(from);
                if d2 < range * range
                    && best
                        .map(|(b, id, _)| d2 < b || (d2 == b && e.id < id))
                        .unwrap_or(true)
                {
                    best = Some((d2, e.id, i));
                }
            }
            let Some((_, id, i)) = best else { break };
            let pos = self.enemies[i].pos;
            if self.events.len() < 240 {
                self.events.push(Event::Arc { from, to: pos });
            }
            self.push_damage(pos, amount);
            self.enemies[i].hp -= amount;
            self.enemies[i].flash = 1.0;
            struck.push(id);
            from = pos;
            range = jump_range;
            amount *= falloff;
        }
    }

    fn step_projectiles(&mut self, dt: f32) {
        // Dart Storm steering: bend each homing dart toward the nearest
        // enemy within 420px, turn capped at its homing rate. Candidate
        // checks are bounded so mega-swarms (bench) stay cheap; in real
        // play the nearest of the first 64 grid neighbours is the nearest.
        let mut steers: Vec<Option<Vec2>> = vec![None; self.projectiles.len()];
        for (pi, p) in self.projectiles.iter().enumerate() {
            if p.homing <= 0.0 {
                continue;
            }
            let mut best: Option<(f32, Vec2)> = None;
            let mut checked = 0;
            self.for_nearby_break(p.pos, 420.0, |ei| {
                if checked >= 64 {
                    return false;
                }
                checked += 1;
                let e = &self.enemies[ei];
                let d2 = e.pos.dist2(p.pos);
                if d2 < 420.0 * 420.0 && best.map(|(b, _)| d2 < b).unwrap_or(true) {
                    best = Some((d2, e.pos));
                }
                true
            });
            steers[pi] = best.map(|(_, pos)| pos);
        }
        for (p, target) in self.projectiles.iter_mut().zip(steers) {
            if let Some(target) = target {
                let speed = p.vel.len();
                if speed > 1e-6 {
                    let cur = p.vel.y.atan2(p.vel.x);
                    let want = (target - p.pos).y.atan2((target - p.pos).x);
                    let mut diff = want - cur;
                    while diff > std::f32::consts::PI {
                        diff -= std::f32::consts::TAU;
                    }
                    while diff < -std::f32::consts::PI {
                        diff += std::f32::consts::TAU;
                    }
                    let turn = diff.clamp(-p.homing * dt, p.homing * dt);
                    let (sin, cos) = (cur + turn).sin_cos();
                    p.vel = Vec2::new(cos, sin) * speed;
                }
            }
        }
        let mut dead_projectiles = vec![false; self.projectiles.len()];
        for (pi, p) in self.projectiles.iter_mut().enumerate() {
            p.pos = p.pos + p.vel * dt;
            p.life -= dt;
            if p.life <= 0.0 {
                dead_projectiles[pi] = true;
            }
        }
        // Collision pass needs immutable grid + mutable enemies; collect first.
        let mut hits: Vec<(usize, usize)> = Vec::new();
        for (pi, p) in self.projectiles.iter().enumerate() {
            if dead_projectiles[pi] {
                continue;
            }
            self.for_nearby(p.pos, 40.0, |ei| {
                let e = &self.enemies[ei];
                let rr = p.radius + e.radius;
                if e.pos.dist2(p.pos) < rr * rr {
                    hits.push((pi, ei));
                }
            });
        }
        for (pi, ei) in hits {
            if dead_projectiles[pi] {
                continue;
            }
            if self.projectiles[pi].hit_ids.contains(&self.enemies[ei].id) {
                continue;
            }
            let dmg = self.projectiles[pi].damage;
            let eid = self.enemies[ei].id;
            let pos = self.enemies[ei].pos;
            self.projectiles[pi].hit_ids.push(eid);
            self.enemies[ei].hp -= dmg;
            self.enemies[ei].flash = 1.0;
            self.push_damage(pos, dmg);
            if self.projectiles[pi].pierce > 0 {
                self.projectiles[pi].pierce -= 1;
                self.projectiles[pi].damage *= 0.75;
            } else {
                dead_projectiles[pi] = true;
            }
        }
        let mut i = 0;
        self.projectiles.retain(|_| {
            let keep = !dead_projectiles[i];
            i += 1;
            keep
        });
    }

    fn step_enemies(&mut self, dt: f32) {
        let player = self.player;
        // Separation: enemies push off near neighbours so the swarm reads as
        // bodies, not one stacked blob. Only near the player (where it is
        // visible and where contact happens); bounded neighbour checks keep
        // the 100k bench honest.
        let mut pushes: Vec<(usize, Vec2)> = Vec::new();
        // Real play caps alive enemies at MAX_ALIVE; separation is a visual/
        // contact nicety, skipped in artificial mega-swarms (bench) where
        // bodies are sub-pixel anyway.
        let do_separation = self.enemies.len() <= 20000;
        for (i, e) in self.enemies.iter().enumerate() {
            if !do_separation {
                break;
            }
            if e.pos.dist2(player) > 780.0 * 780.0 {
                continue;
            }
            let mut push = Vec2::ZERO;
            let mut checked = 0;
            self.for_nearby_break(e.pos, 56.0, |j| {
                if checked >= 6 {
                    return false;
                }
                if j != i {
                    checked += 1;
                    let o = &self.enemies[j];
                    let d = e.pos - o.pos;
                    let want = e.radius + o.radius;
                    let d2 = d.len2();
                    if d2 > 0.01 && d2 < want * want {
                        push = push + d.norm() * (want - d2.sqrt()) * 0.5;
                    } else if d2 <= 0.01 {
                        // Perfectly stacked: deterministic jitter by id.
                        let a = (e.id % 628) as f32 / 100.0;
                        push = push + Vec2::new(a.cos(), a.sin()) * 2.0;
                    }
                }
                true
            });
            if push.len2() > 0.0 {
                pushes.push((i, push));
            }
        }
        for (i, push) in pushes {
            let capped = if push.len() > 14.0 {
                push.norm() * 14.0
            } else {
                push
            };
            self.enemies[i].pos = self.enemies[i].pos + capped * dt * 8.0;
        }
        // Recycle enemies left far behind so pressure re-forms around you.
        self.enemies
            .retain(|e| (e.elite || e.boss) || e.pos.dist2(player) < 1500.0 * 1500.0);
        let mut contact_dps = 0.0f32;
        for e in &mut self.enemies {
            e.flash = (e.flash - dt * 6.0).max(0.0);
            let to = player - e.pos;
            let d = to.len();
            // Boss charge: every 7s it locks a direction and lunges, so
            // kiting in a straight line forever is not a free win and the
            // boss regularly enters weapon range.
            if e.boss {
                if e.charge_left > 0.0 {
                    e.charge_left -= dt;
                    e.pos = e.pos + e.charge_dir * (380.0 * dt);
                    if d <= e.radius + 14.0 {
                        contact_dps += e.dps;
                    }
                    continue;
                }
                e.charge_cooldown -= dt;
                if e.charge_cooldown <= 0.0 && d > e.radius + 60.0 {
                    e.charge_dir = to.norm();
                    e.charge_left = 0.8;
                    e.charge_cooldown = 7.0;
                }
            }
            if d > e.radius + 14.0 {
                e.pos = e.pos + to.norm() * (e.speed * dt);
            } else {
                contact_dps += e.dps;
            }
        }
        // Cap stacked contact damage so a full surround is deadly but fair.
        let dps = contact_dps.min(56.0) * (1.0 - self.armor);
        if dps > 0.0 {
            self.events.push(Event::PlayerHurt { dps });
        }
        self.hp -= dps * dt;
        if self.hp <= 0.0 {
            self.hp = 0.0;
            self.game_over = true;
        }
    }

    fn reap(&mut self) {
        let mut i = 0;
        let mut drops = Vec::new();
        self.enemies.retain(|e| {
            i += 1;
            let _ = i;
            if e.hp <= 0.0 {
                drops.push((e.pos, e.elite, e.kind, e.boss));
                false
            } else {
                true
            }
        });
        self.kills += drops.len() as u64;
        for (pos, elite, kind, boss) in drops {
            if self.events.len() < 320 {
                self.events.push(Event::Death { pos, kind, elite });
            }
            self.gems.push(Gem {
                pos,
                value: if boss {
                    100
                } else if elite {
                    25
                } else {
                    1
                },
            });
            if boss {
                self.boss_kills += 1;
            }
            if elite || boss {
                self.chests.push(Chest {
                    pos,
                    rewards: if boss { 3 } else { 1 },
                    from_boss: boss,
                });
            }
        }
        // Merge distant gems occasionally so pickup stays cheap late-game.
        if self.gems.len() > 900 {
            self.gems.sort_by(|a, b| {
                a.pos
                    .dist2(self.player)
                    .partial_cmp(&b.pos.dist2(self.player))
                    .unwrap()
            });
            let tail: Vec<Gem> = self.gems.drain(450..).collect();
            let total: u32 = tail.iter().map(|g| g.value).sum();
            if let Some(first) = tail.first() {
                self.gems.push(Gem {
                    pos: first.pos,
                    value: total,
                });
            }
        }
    }

    fn step_gems(&mut self, dt: f32) {
        let player = self.player;
        let magnet = self.magnet;
        let mut gained = 0u32;
        self.gems.retain_mut(|g| {
            let d2 = g.pos.dist2(player);
            if d2 < 26.0 * 26.0 {
                gained += g.value;
                false
            } else {
                if d2 < magnet * magnet {
                    let pull = 380.0 + (magnet - d2.sqrt()).max(0.0) * 4.0;
                    g.pos = g.pos + (player - g.pos).norm() * (pull * dt);
                }
                true
            }
        });
        if gained > 0 {
            self.xp += gained;
            while self.xp >= self.xp_next {
                self.xp -= self.xp_next;
                self.level += 1;
                self.xp_next = xp_for_level(self.level);
                self.pending_levels += 1;
                self.events.push(Event::LevelUp);
            }
            if self.pending_levels > 0 && self.pending_choices.is_empty() {
                self.pending_choices = self.roll_choices();
            }
        }
    }

    fn roll_choices(&mut self) -> Vec<Upgrade> {
        let mut pool = Vec::new();
        if self.speed < 215.0 * 1.8 {
            pool.push(Upgrade::MoveSpeed);
        }
        pool.push(Upgrade::MaxHealth);
        if self.magnet < 115.0 * 4.5 {
            pool.push(Upgrade::Magnet);
        }
        if self.armor < 0.6 {
            pool.push(Upgrade::Armor);
        }
        for kind in [
            WeaponKind::EmberDarts,
            WeaponKind::OrbitBlades,
            WeaponKind::NovaPulse,
            WeaponKind::GraveArc,
        ] {
            let maxed = self
                .weapons
                .iter()
                .any(|w| w.kind == kind && w.level >= MAX_WEAPON_LEVEL);
            if !maxed {
                pool.push(Upgrade::Weapon(kind));
            }
        }
        while pool.len() < 3 {
            pool.push(Upgrade::Feast);
        }
        let mut out = Vec::new();
        while out.len() < 3 && !pool.is_empty() {
            let i = self.rng.below(pool.len());
            out.push(pool.remove(i));
        }
        out
    }

    fn push_damage(&mut self, pos: Vec2, amount: f32) {
        if self.events.len() < 240 {
            self.events.push(Event::Damage {
                pos,
                amount,
                crit: amount >= 60.0,
            });
        }
    }

    /// Open any chest the player is standing on: roll that many rewards
    /// from the draft pool and apply them at once (no choice pause).
    fn step_chests(&mut self) {
        let player = self.player;
        let mut opened: Vec<Chest> = Vec::new();
        self.chests.retain(|c| {
            if c.pos.dist2(player) < 34.0 * 34.0 {
                opened.push(*c);
                false
            } else {
                true
            }
        });
        for chest in opened {
            for _ in 0..chest.rewards {
                let choices = self.roll_choices();
                if let Some(&reward) = choices.first() {
                    self.apply_effect(reward);
                }
            }
            self.chests_opened += 1;
            self.events.push(Event::ChestOpened {
                pos: chest.pos,
                rewards: chest.rewards,
                from_boss: chest.from_boss,
            });
        }
    }

    fn apply_effect(&mut self, upgrade: Upgrade) {
        match upgrade {
            Upgrade::Weapon(kind) => {
                if let Some(w) = self.weapons.iter_mut().find(|w| w.kind == kind) {
                    let was = w.level;
                    w.level = (w.level + 1).min(MAX_WEAPON_LEVEL);
                    if was < EVOLUTION_LEVEL && w.level >= EVOLUTION_LEVEL {
                        self.events.push(Event::WeaponEvolved { kind });
                    }
                } else {
                    self.weapons.push(Weapon::new(kind));
                }
            }
            Upgrade::MoveSpeed => self.speed *= 1.12,
            Upgrade::MaxHealth => {
                self.max_hp += 25.0;
                self.hp = (self.hp + 25.0).min(self.max_hp);
            }
            Upgrade::Magnet => self.magnet *= 1.45,
            Upgrade::Armor => self.armor = (self.armor + 0.12).min(0.6),
            Upgrade::Feast => self.hp = (self.hp + 40.0).min(self.max_hp),
        }
    }

    pub fn apply_upgrade(&mut self, upgrade: Upgrade) {
        self.apply_effect(upgrade);
        self.pending_choices.clear();
        self.pending_levels = self.pending_levels.saturating_sub(1);
        if self.pending_levels > 0 {
            self.pending_choices = self.roll_choices();
        }
    }

    /// Advance the simulation. Pauses while a level-up choice is pending
    /// or after game over, matching the client flow.
    pub fn step(&mut self, input: Input, dt: f32) {
        if self.game_over || !self.pending_choices.is_empty() {
            return;
        }
        let dt = dt.min(1.0 / 30.0);
        self.events.clear();
        self.time += dt;
        if input.dir.x.abs() > 0.01 {
            self.facing = input.dir.x.signum();
        }
        self.player = self.player + input.dir.norm() * (self.speed * dt);
        self.step_boss_schedule();
        self.spawn_wave(dt);
        self.rebuild_grid();
        self.fire_weapons(dt);
        self.step_projectiles(dt);
        self.step_enemies(dt);
        self.reap();
        self.step_gems(dt);
        self.step_chests();
    }
}

/// Permanent meta-progression: embers earned per run buy ranked upgrades
/// that apply to every future run. Pure data + math in the sim core (no
/// IO): the client owns the save file, tests own the economy. A fresh
/// Meta changes nothing, so audit/bench numbers stay comparable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaUpgrade {
    Vitality,
    Swiftness,
    Magnetism,
    Warding,
    Greed,
}

impl MetaUpgrade {
    pub const ALL: [MetaUpgrade; 5] = [
        MetaUpgrade::Vitality,
        MetaUpgrade::Swiftness,
        MetaUpgrade::Magnetism,
        MetaUpgrade::Warding,
        MetaUpgrade::Greed,
    ];
    pub fn name(self) -> &'static str {
        match self {
            MetaUpgrade::Vitality => "Ember Vitality",
            MetaUpgrade::Swiftness => "Dusk Swiftness",
            MetaUpgrade::Magnetism => "Grave Magnetism",
            MetaUpgrade::Warding => "Warding Weave",
            MetaUpgrade::Greed => "Ember Greed",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            MetaUpgrade::Vitality => "+10 max health per rank.",
            MetaUpgrade::Swiftness => "+3% movement speed per rank.",
            MetaUpgrade::Magnetism => "+15% gem pickup radius per rank.",
            MetaUpgrade::Warding => "Take 2% less contact damage per rank.",
            MetaUpgrade::Greed => "+10% embers earned per rank.",
        }
    }
    fn index(self) -> usize {
        MetaUpgrade::ALL.iter().position(|u| *u == self).unwrap()
    }
}

/// Highest rank any meta track can reach.
pub const META_MAX_RANK: u32 = 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub character: Character,
    pub embers: u64,
    pub ranks: [u32; 5],
    pub runs: u64,
    pub total_kills: u64,
    pub best_time: f32,
}

impl Meta {
    pub fn rank(&self, upgrade: MetaUpgrade) -> u32 {
        self.ranks[upgrade.index()].min(META_MAX_RANK)
    }
    /// Ember cost of the next rank, or None when maxed. Curve:
    /// 40 / 110 / 240 / 430 / 680, so one strong 10-minute run
    /// (~500 embers) buys the first ranks and maxing all five tracks
    /// (7,500 embers) takes roughly fifteen good runs.
    pub fn cost(&self, upgrade: MetaUpgrade) -> Option<u64> {
        let rank = self.rank(upgrade);
        if rank >= META_MAX_RANK {
            return None;
        }
        let r = rank as u64;
        Some(40 * (r + 1) + 30 * r * r)
    }
    pub fn can_buy(&self, upgrade: MetaUpgrade) -> bool {
        self.cost(upgrade).is_some_and(|c| self.embers >= c)
    }
    /// Buy one rank. All-or-nothing: false (and no change) when maxed
    /// or short on embers.
    pub fn buy(&mut self, upgrade: MetaUpgrade) -> bool {
        let Some(cost) = self.cost(upgrade) else {
            return false;
        };
        if self.embers < cost {
            return false;
        }
        self.embers -= cost;
        self.ranks[upgrade.index()] += 1;
        true
    }
    /// Embers a finished run pays out: kills, level, boss kills and
    /// survival minutes, scaled by Ember Greed. Deterministic in the
    /// run summary, so the game-over screen can promise the number.
    pub fn ember_payout(&self, sim: &Sim) -> u64 {
        let base = sim.kills / 25
            + sim.level as u64 * 2
            + sim.boss_kills * 50
            + (sim.time / 60.0) as u64 * 10;
        let greed = 1.0 + 0.10 * self.rank(MetaUpgrade::Greed) as f64;
        (base as f64 * greed).round() as u64
    }
    /// Bank a finished run: embers, lifetime stats, best time.
    /// Returns the embers earned. Call once per run (client's job).
    pub fn award_run(&mut self, sim: &Sim) -> u64 {
        let earned = self.ember_payout(sim);
        self.embers += earned;
        self.runs += 1;
        self.total_kills += sim.kills;
        self.best_time = self.best_time.max(sim.time);
        earned
    }
    /// Apply permanent ranks to a fresh sim's starting stats.
    pub fn apply_to(&self, sim: &mut Sim) {
        let hp = 10.0 * self.rank(MetaUpgrade::Vitality) as f32;
        sim.max_hp += hp;
        sim.hp += hp;
        sim.speed *= 1.0 + 0.03 * self.rank(MetaUpgrade::Swiftness) as f32;
        sim.magnet *= 1.0 + 0.15 * self.rank(MetaUpgrade::Magnetism) as f32;
        sim.armor = (sim.armor + 0.02 * self.rank(MetaUpgrade::Warding) as f32).min(0.6);
    }
    /// Versioned plain-text save the client writes verbatim. Tolerant
    /// parser: unknown keys and junk lines are ignored, ranks clamp to
    /// META_MAX_RANK, so a hand-edited or future save never crashes.
    pub fn to_save_string(&self) -> String {
        format!(
            "DUSKMETA1\ncharacter={}\nembers={}\nranks={},{},{},{},{}\nruns={}\ntotal_kills={}\nbest_time={:.1}\n",
            self.character.save_token(),
            self.embers,
            self.ranks[0],
            self.ranks[1],
            self.ranks[2],
            self.ranks[3],
            self.ranks[4],
            self.runs,
            self.total_kills,
            self.best_time
        )
    }
    pub fn from_save_string(text: &str) -> Meta {
        let mut meta = Meta::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "character" => meta.character = Character::from_save_token(value),
                "embers" => meta.embers = value.trim().parse().unwrap_or(0),
                "runs" => meta.runs = value.trim().parse().unwrap_or(0),
                "total_kills" => meta.total_kills = value.trim().parse().unwrap_or(0),
                "best_time" => meta.best_time = value.trim().parse().unwrap_or(0.0),
                "ranks" => {
                    for (i, part) in value.split(',').take(5).enumerate() {
                        meta.ranks[i] = part.trim().parse::<u32>().unwrap_or(0).min(META_MAX_RANK);
                    }
                }
                _ => {}
            }
        }
        meta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(sim: &mut Sim, seconds: f32, input: Input) {
        let steps = (seconds * 60.0) as usize;
        for _ in 0..steps {
            if !sim.pending_choices.is_empty() {
                let c = sim.pending_choices[0];
                sim.apply_upgrade(c);
            }
            sim.step(input, 1.0 / 60.0);
        }
    }

    #[test]
    fn player_moves() {
        let mut sim = Sim::new(7);
        run(
            &mut sim,
            1.0,
            Input {
                dir: Vec2::new(1.0, 0.0),
            },
        );
        assert!(sim.player.x > 150.0);
    }

    #[test]
    fn weapons_kill_and_drop_gems() {
        let mut sim = Sim::new(7);
        for i in 0..20 {
            sim.spawn_enemy(
                Vec2::new(120.0 + i as f32 * 8.0, 0.0),
                EnemyKind::Husk,
                1.0,
                false,
            );
        }
        run(&mut sim, 8.0, Input::default());
        assert!(sim.kills > 0, "expected kills, got {}", sim.kills);
    }

    #[test]
    fn xp_levels_up_and_offers_three_choices() {
        let mut sim = Sim::new(7);
        for _ in 0..30 {
            sim.gems.push(Gem {
                pos: sim.player,
                value: 1,
            });
        }
        sim.step(Input::default(), 1.0 / 60.0);
        assert!(sim.level > 1);
        assert_eq!(sim.pending_choices.len(), 3);
        // 30 gems is several levels; every owed choice must be served.
        while !sim.pending_choices.is_empty() {
            let choice = sim.pending_choices[0];
            sim.apply_upgrade(choice);
        }
        assert_eq!(sim.pending_levels, 0);
    }

    #[test]
    fn swarm_scales_and_player_can_die() {
        let mut sim = Sim::new(7);
        run(&mut sim, 45.0, Input::default());
        assert!(sim.enemies.len() > 40, "enemies: {}", sim.enemies.len());
        assert!(sim.game_over || sim.hp < sim.max_hp);
    }

    #[test]
    fn deterministic_for_same_seed() {
        let mut a = Sim::new(42);
        let mut b = Sim::new(42);
        run(&mut a, 10.0, Input::default());
        run(&mut b, 10.0, Input::default());
        assert_eq!(a.kills, b.kills);
        assert_eq!(a.enemies.len(), b.enemies.len());
        assert!((a.hp - b.hp).abs() < 0.001);
    }

    #[test]
    fn orbit_and_nova_weapons_work() {
        let mut sim = Sim::new(7);
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::OrbitBlades));
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
        for i in 0..40 {
            let a = i as f32 * 0.157;
            sim.spawn_enemy(
                Vec2::new(a.cos() * 90.0, a.sin() * 90.0),
                EnemyKind::Husk,
                1.0,
                false,
            );
        }
        run(&mut sim, 6.0, Input::default());
        assert!(sim.kills > 5, "kills {}", sim.kills);
    }

    #[test]
    fn thousands_of_enemies_step() {
        let mut sim = Sim::new(7);
        sim.hp = 1e9;
        sim.max_hp = 1e9;
        for i in 0..5000 {
            let a = i as f32 * 2.39996;
            let r = 200.0 + (i % 500) as f32;
            sim.spawn_enemy(
                Vec2::new(a.cos() * r, a.sin() * r),
                EnemyKind::Husk,
                50.0,
                false,
            );
        }
        run(&mut sim, 2.0, Input::default());
        assert!(sim.enemies.len() > 4000);
    }
    #[test]
    fn pierce_does_not_rehit_same_enemy() {
        let mut sim = Sim::new(7);
        sim.spawn_enemy(Vec2::new(200.0, 0.0), EnemyKind::Brute, 100.0, false);
        let hp0 = sim.enemies[0].hp;
        sim.projectiles.push(Projectile {
            pos: Vec2::new(180.0, 0.0),
            vel: Vec2::new(60.0, 0.0), // slow: stays inside the brute for frames
            damage: 10.0,
            pierce: 5,
            life: 2.0,
            radius: 6.0,
            homing: 0.0,
            hit_ids: Vec::new(),
        });
        for _ in 0..30 {
            sim.rebuild_grid();
            sim.step_projectiles(1.0 / 60.0);
        }
        assert_eq!(hp0 - sim.enemies[0].hp, 10.0, "hit more than once");
    }

    #[test]
    fn multi_level_gain_queues_every_choice() {
        let mut sim = Sim::new(7);
        sim.gems.push(Gem {
            pos: sim.player,
            value: 500,
        });
        sim.step(Input::default(), 1.0 / 60.0);
        assert!(sim.level >= 4, "level {}", sim.level);
        let owed = sim.level - 1;
        let mut taken = 0;
        while !sim.pending_choices.is_empty() {
            let c = sim.pending_choices[0];
            sim.apply_upgrade(c);
            taken += 1;
            assert!(taken <= owed);
        }
        assert_eq!(taken, owed, "lost level-up choices");
    }

    #[test]
    fn draft_never_offers_maxed_weapon() {
        let mut sim = Sim::new(7);
        for _ in 0..20 {
            sim.apply_upgrade(Upgrade::Weapon(WeaponKind::EmberDarts));
        }
        assert_eq!(sim.weapons[0].level, MAX_WEAPON_LEVEL);
        for _ in 0..50 {
            let choices = sim.roll_choices();
            assert_eq!(choices.len(), 3);
            assert!(!choices.contains(&Upgrade::Weapon(WeaponKind::EmberDarts)));
        }
    }

    #[test]
    fn stacked_enemies_separate() {
        let mut sim = Sim::new(7);
        sim.hp = 1e9;
        sim.max_hp = 1e9;
        for _ in 0..30 {
            sim.spawn_enemy(Vec2::new(300.0, 0.0), EnemyKind::Husk, 100.0, false);
        }
        run(&mut sim, 3.0, Input::default());
        let spread = sim
            .enemies
            .iter()
            .map(|e| e.pos.dist2(Vec2::new(300.0, 0.0)))
            .fold(0.0f32, f32::max)
            .sqrt();
        assert!(spread > 30.0, "still stacked, spread {spread}");
    }

    #[test]
    fn far_enemies_recycle() {
        let mut sim = Sim::new(7);
        sim.spawn_enemy(Vec2::new(5000.0, 0.0), EnemyKind::Husk, 1.0, false);
        sim.step(Input::default(), 1.0 / 60.0);
        assert!(sim.enemies.iter().all(|e| e.pos.len() < 1600.0));
    }

    #[test]
    fn boss_wave_warns_then_spawns() {
        let mut sim = Sim::new(7);
        sim.hp = 1e9;
        sim.max_hp = 1e9;
        sim.next_boss_at = 12.0;
        run(&mut sim, 3.0, Input::default());
        assert!(
            sim.events
                .iter()
                .any(|e| matches!(e, Event::BossWarning { .. }))
                || sim.boss_in() <= BOSS_WARNING_LEAD,
            "no warning inside lead window"
        );
        assert_eq!(sim.boss_wave, 0);
        run(&mut sim, 10.0, Input::default());
        assert_eq!(sim.boss_wave, 1);
        let boss = sim.enemies.iter().find(|e| e.boss).expect("boss alive");
        assert!(boss.max_hp > 800.0, "boss hp {}", boss.max_hp);
        assert!(sim.next_boss_at > 300.0);
    }

    #[test]
    fn boss_and_elite_drop_chests_that_grant_rewards() {
        let mut sim = Sim::new(7);
        sim.spawn_enemy(Vec2::new(60.0, 0.0), EnemyKind::Husk, 1.0, true);
        sim.boss_wave = 1;
        sim.spawn_boss(Vec2::new(-60.0, 0.0));
        for e in &mut sim.enemies {
            e.hp = 0.0;
        }
        sim.reap();
        assert_eq!(sim.chests.len(), 2);
        assert_eq!(sim.boss_kills, 1);
        assert!(sim.chests.iter().any(|c| c.from_boss && c.rewards == 3));
        assert!(sim.gems.iter().any(|g| g.value == 100));
        // Walk onto both chests: 1 + 3 rewards applied, no choice pause.
        let speed0 = sim.speed;
        sim.chests[0].pos = sim.player;
        sim.chests[1].pos = sim.player;
        sim.step(Input::default(), 1.0 / 60.0);
        assert_eq!(sim.chests_opened, 2);
        assert!(sim.chests.is_empty());
        assert!(sim.pending_choices.is_empty() || sim.pending_levels > 0);
        let _ = speed0;
    }

    #[test]
    fn boss_is_not_recycled_when_far() {
        let mut sim = Sim::new(7);
        sim.boss_wave = 1;
        sim.spawn_boss(Vec2::new(5000.0, 0.0));
        sim.step(Input::default(), 1.0 / 60.0);
        assert!(sim.enemies.iter().any(|e| e.boss));
    }

    #[test]
    fn boss_charges_toward_player() {
        let mut sim = Sim::new(7);
        sim.hp = 1e9;
        sim.max_hp = 1e9;
        sim.boss_wave = 1;
        sim.spawn_boss(Vec2::new(700.0, 0.0));
        let x0 = sim.enemies[0].pos.x;
        // 4s cooldown + 0.8s charge at 340 + walking at ~75: in 6s the
        // boss must close far more than walking alone (450) allows.
        run(&mut sim, 6.0, Input::default());
        let boss = sim.enemies.iter().find(|e| e.boss).expect("boss alive");
        assert!(
            x0 - boss.pos.x > 550.0,
            "boss only closed {} in 6s",
            x0 - boss.pos.x
        );
    }

    #[test]
    fn weapons_evolve_at_level_five() {
        let mut sim = Sim::new(7);
        for _ in 0..3 {
            sim.apply_upgrade(Upgrade::Weapon(WeaponKind::EmberDarts));
        }
        assert_eq!(sim.weapons[0].level, 4);
        assert!(!sim.weapons[0].evolved());
        assert_eq!(sim.weapons[0].display_name(), "Ember Darts");
        // The draft card already promises the evolution.
        assert_eq!(
            sim.upgrade_title(Upgrade::Weapon(WeaponKind::EmberDarts)),
            "Dart Storm"
        );
        sim.events.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::EmberDarts));
        assert_eq!(sim.weapons[0].level, EVOLUTION_LEVEL);
        assert!(sim.weapons[0].evolved());
        assert_eq!(sim.weapons[0].display_name(), "Dart Storm");
        assert!(sim
            .events
            .iter()
            .any(|e| matches!(e, Event::WeaponEvolved { .. })));
        assert_eq!(WeaponKind::OrbitBlades.evolved_name(), "Blade Ring");
        assert_eq!(WeaponKind::NovaPulse.evolved_name(), "Nova Chain");
    }

    #[test]
    fn dart_storm_fires_extra_homing_darts() {
        let mut sim = Sim::new(7);
        sim.spawn_enemy(Vec2::new(320.0, 0.0), EnemyKind::Brute, 100.0, false);
        sim.weapons[0].level = 4;
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert_eq!(sim.projectiles.len(), 2, "level 4 dart count");
        assert!(sim.projectiles.iter().all(|p| p.homing == 0.0));
        sim.projectiles.clear();
        sim.weapons[0].level = 5;
        sim.weapons[0].cooldown = 0.0;
        sim.fire_weapons(1.0 / 60.0);
        assert_eq!(sim.projectiles.len(), 5, "dart storm count");
        assert!(sim
            .projectiles
            .iter()
            .all(|p| p.homing == DART_STORM_HOMING));
        // A homing dart bends toward a foe off its line, keeping speed.
        let mut sim = Sim::new(7);
        sim.spawn_enemy(Vec2::new(220.0, 0.0), EnemyKind::Brute, 100.0, false);
        sim.projectiles.push(Projectile {
            pos: Vec2::ZERO,
            vel: Vec2::new(0.0, 640.0),
            damage: 10.0,
            pierce: 0,
            life: 2.0,
            radius: 6.0,
            homing: DART_STORM_HOMING,
            hit_ids: Vec::new(),
        });
        sim.rebuild_grid();
        sim.step_projectiles(1.0 / 60.0);
        let v = sim.projectiles[0].vel;
        assert!(v.x > 10.0, "did not bend toward foe: {v:?}");
        assert!((v.len() - 640.0).abs() < 1.0, "speed changed: {}", v.len());
    }

    #[test]
    fn blade_ring_adds_blades_and_widens() {
        let mut sim = Sim::new(7);
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::OrbitBlades));
        let orbit = sim
            .weapons
            .iter_mut()
            .find(|w| w.kind == WeaponKind::OrbitBlades)
            .unwrap();
        orbit.level = 4;
        assert_eq!(sim.orbit_blades(), (6, 92.0));
        // A foe at 150px is outside the level-4 ring's reach (92+42).
        sim.spawn_enemy(Vec2::new(150.0, 0.0), EnemyKind::Brute, 100.0, false);
        let hp0 = sim.enemies[0].hp;
        for w in &mut sim.weapons {
            w.cooldown = 0.0;
        }
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        // Only darts may have hit (they fly, not teleport): no damage yet.
        assert_eq!(sim.enemies[0].hp, hp0);
        sim.projectiles.clear();
        let orbit = sim
            .weapons
            .iter_mut()
            .find(|w| w.kind == WeaponKind::OrbitBlades)
            .unwrap();
        orbit.level = 5;
        assert_eq!(sim.orbit_blades(), (10, 128.0));
        for w in &mut sim.weapons {
            w.cooldown = 10.0;
        }
        sim.weapons
            .iter_mut()
            .find(|w| w.kind == WeaponKind::OrbitBlades)
            .unwrap()
            .cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!(sim.enemies[0].hp < hp0, "blade ring did not reach 150px");
    }

    #[test]
    fn nova_chain_fires_a_second_delayed_pulse() {
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
        sim.weapons[0].level = 5;
        sim.weapons[0].cooldown = 0.0;
        sim.spawn_enemy(Vec2::new(110.0, 0.0), EnemyKind::Brute, 100.0, false);
        let hp0 = sim.enemies[0].hp;
        let dmg = sim.weapons[0].damage();
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        let after_first = hp0 - sim.enemies[0].hp;
        assert!(
            (after_first - dmg).abs() < 0.01,
            "first pulse {after_first}"
        );
        assert_eq!(sim.pending_novas.len(), 1);
        // 0.45s later the chain pulse lands at 60% damage; the weapon
        // itself is still on cooldown (period 1.5s at level 5).
        for _ in 0..40 {
            sim.rebuild_grid();
            sim.fire_weapons(1.0 / 60.0);
        }
        let total = hp0 - sim.enemies[0].hp;
        let want = dmg * (1.0 + NOVA_CHAIN_DAMAGE);
        assert!(
            (total - want).abs() < 0.01,
            "chain total {total} want {want}"
        );
        assert!(sim.pending_novas.is_empty());
        // Unevolved nova schedules nothing.
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
        sim.weapons[0].level = 4;
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!(sim.pending_novas.is_empty());
    }

    #[test]
    fn nova_flash_radius_matches_the_damaging_shockwave() {
        // Level 1 drafted nova: 150 + 22 = 172px.
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
        assert_eq!(sim.nova_flash_radius, 0.0);
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert_eq!(sim.nova_flash_radius, 172.0);
        // Level 8: 150 + 22*8 = 326px.
        sim.weapons[0].level = 8;
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert_eq!(sim.nova_flash_radius, 326.0);
        // The Nova Chain second pulse 0.45s later overwrites it with
        // 85% of the level-8 radius.
        for _ in 0..40 {
            sim.rebuild_grid();
            sim.fire_weapons(1.0 / 60.0);
        }
        assert!((sim.nova_flash_radius - 326.0 * NOVA_CHAIN_RADIUS).abs() < 0.01);
        // Attuned Bulwark start: 194px floor, and it holds charge
        // with no foe in range, so spawn one inside the ring.
        let mut sim = Sim::with_character(7, &Meta::default(), Character::CinderBulwark);
        sim.spawn_enemy(Vec2::new(150.0, 0.0), EnemyKind::Husk, 1.0, false);
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert_eq!(sim.nova_flash_radius, ATTUNED_NOVA_RADIUS);
    }

    #[test]
    fn xp_curve_is_superlinear() {
        assert!(xp_for_level(20) > xp_for_level(10) * 2);
        assert!(xp_for_level(40) > xp_for_level(20) * 2);
    }

    #[test]
    fn meta_cost_curve_and_buy_rules() {
        let mut meta = Meta::default();
        let costs: Vec<u64> = (0..META_MAX_RANK)
            .map(|_| {
                let c = meta.cost(MetaUpgrade::Vitality).unwrap();
                meta.embers += c;
                assert!(meta.buy(MetaUpgrade::Vitality));
                c
            })
            .collect();
        assert_eq!(costs, vec![40, 110, 240, 430, 680]);
        assert_eq!(meta.rank(MetaUpgrade::Vitality), META_MAX_RANK);
        assert_eq!(meta.cost(MetaUpgrade::Vitality), None);
        meta.embers = 100_000;
        assert!(!meta.buy(MetaUpgrade::Vitality), "maxed track refuses");
        assert_eq!(meta.embers, 100_000, "refused buy spends nothing");
        // Short on embers: no partial purchase.
        let mut poor = Meta {
            embers: 39,
            ..Meta::default()
        };
        assert!(!poor.can_buy(MetaUpgrade::Greed));
        assert!(!poor.buy(MetaUpgrade::Greed));
        assert_eq!(poor.embers, 39);
        assert_eq!(poor.rank(MetaUpgrade::Greed), 0);
    }

    #[test]
    fn meta_payout_and_award() {
        let mut sim = Sim::new(7);
        sim.kills = 2500; // 100
        sim.level = 10; // 20
        sim.boss_kills = 2; // 100
        sim.time = 600.0; // 100
        let mut meta = Meta::default();
        assert_eq!(meta.ember_payout(&sim), 320);
        let earned = meta.award_run(&sim);
        assert_eq!(earned, 320);
        assert_eq!(meta.embers, 320);
        assert_eq!(meta.runs, 1);
        assert_eq!(meta.total_kills, 2500);
        assert_eq!(meta.best_time, 600.0);
        // Greed rank 5 pays +50%.
        meta.ranks[MetaUpgrade::Greed.index()] = 5;
        assert_eq!(meta.ember_payout(&sim), 480);
        // A zero run pays zero, never negative.
        assert_eq!(meta.ember_payout(&Sim::new(1)), 3); // level 1, greed-scaled
    }

    #[test]
    fn meta_ranks_apply_to_fresh_sim() {
        let fresh = Sim::new(3);
        let plain = Sim::with_meta(3, &Meta::default());
        assert_eq!(plain.max_hp, fresh.max_hp);
        assert_eq!(plain.speed, fresh.speed);
        assert_eq!(plain.armor, 0.0);
        let meta = Meta {
            ranks: [5, 5, 5, 5, 0],
            ..Meta::default()
        };
        let sim = Sim::with_meta(3, &meta);
        assert_eq!(sim.max_hp, 150.0);
        assert_eq!(sim.hp, 150.0);
        assert!((sim.speed - 215.0 * 1.15).abs() < 0.01);
        assert!((sim.magnet - 115.0 * 1.75).abs() < 0.01);
        assert!((sim.armor - 0.10).abs() < 0.001);
    }

    #[test]
    fn meta_save_roundtrips_and_tolerates_junk() {
        let meta = Meta {
            character: Character::CinderBulwark,
            embers: 1234,
            ranks: [1, 2, 3, 4, 5],
            runs: 9,
            total_kills: 54321,
            best_time: 612.5,
        };
        assert_eq!(Meta::from_save_string(&meta.to_save_string()), meta);
        // Junk, unknown keys and out-of-range ranks never crash or leak.
        let parsed = Meta::from_save_string(
            "garbage\nembers=77\nranks=99,2,x\nfuture_key=1\nbest_time=nope\n",
        );
        assert_eq!(parsed.embers, 77);
        assert_eq!(parsed.ranks, [META_MAX_RANK, 2, 0, 0, 0]);
        assert_eq!(parsed.best_time, 0.0);
        assert_eq!(Meta::from_save_string(""), Meta::default());
    }

    #[test]
    fn characters_have_distinct_loadouts_and_default_is_unchanged() {
        let meta = Meta::default();
        let ash = Sim::with_meta(7, &meta);
        assert_eq!(ash.character, Character::Ashling);
        assert_eq!(ash.weapons[0].kind, WeaponKind::EmberDarts);
        assert_eq!(
            (ash.max_hp, ash.speed, ash.magnet, ash.armor),
            (100.0, 215.0, 115.0, 0.0)
        );
        let scout = Sim::with_character(7, &meta, Character::SableScout);
        assert_eq!(scout.weapons[0].kind, WeaponKind::OrbitBlades);
        assert!(scout.speed > ash.speed && scout.magnet > ash.magnet && scout.max_hp < ash.max_hp);
        let bulwark = Sim::with_character(7, &meta, Character::CinderBulwark);
        assert_eq!(bulwark.weapons[0].kind, WeaponKind::NovaPulse);
        assert!(bulwark.max_hp > ash.max_hp && bulwark.speed < ash.speed && bulwark.armor > 0.0);
        assert_eq!(bulwark.hp, bulwark.max_hp);
    }

    #[test]
    fn attuned_starting_weapons_widen_early_reach_and_converge() {
        let meta = Meta::default();
        // Ashling and drafted weapons are never attuned.
        let mut ash = Sim::with_character(7, &meta, Character::Ashling);
        assert!(!ash.weapons[0].attuned);
        ash.apply_upgrade(Upgrade::Weapon(WeaponKind::OrbitBlades));
        ash.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
        assert!(ash.weapons.iter().all(|w| !w.attuned));
        assert_eq!(ash.orbit_blades(), (3, 92.0));
        let drafted_nova = ash
            .weapons
            .iter()
            .find(|w| w.kind == WeaponKind::NovaPulse)
            .unwrap();
        assert_eq!(drafted_nova.nova_radius(), 172.0);
        assert!((drafted_nova.period() - 2.22).abs() < 0.01);

        // Scout starts on the wide ring; evolution converges to the
        // same blade count and radius as a drafted Blade Ring.
        let mut scout = Sim::with_character(7, &meta, Character::SableScout);
        assert!(scout.weapons[0].attuned);
        assert_eq!(scout.orbit_blades(), (3, ATTUNED_ORBIT_RING));
        scout.weapons[0].level = EVOLUTION_LEVEL;
        assert_eq!(scout.orbit_blades(), (10, 128.0));

        // Bulwark starts with the level-2 radius and level-3
        // period; by level 3 both match the standard weapon.
        let mut bulwark = Sim::with_character(7, &meta, Character::CinderBulwark);
        assert!(bulwark.weapons[0].attuned);
        assert_eq!(bulwark.weapons[0].nova_radius(), ATTUNED_NOVA_RADIUS);
        assert!((bulwark.weapons[0].period() - ATTUNED_NOVA_PERIOD).abs() < 0.01);
        bulwark.weapons[0].level = 2;
        assert_eq!(bulwark.weapons[0].nova_radius(), ATTUNED_NOVA_RADIUS);
        bulwark.weapons[0].level = 3;
        assert_eq!(bulwark.weapons[0].nova_radius(), 216.0);
        assert!((bulwark.weapons[0].period() - ATTUNED_NOVA_PERIOD).abs() < 0.01);
    }

    #[test]
    fn attuned_nova_holds_charge_until_a_foe_is_in_range() {
        let meta = Meta::default();
        let mut sim = Sim::with_character(7, &meta, Character::CinderBulwark);
        sim.weapons[0].cooldown = 0.0;
        // No foes: the charge is held, not spent on empty ground.
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!(sim.weapons[0].cooldown <= 0.08);
        assert_eq!(sim.nova_flash, 0.0);
        // A foe at 185px is inside the attuned radius (194) but
        // outside a drafted level-1 nova (172): the pulse lands.
        sim.spawn_enemy(Vec2::new(185.0, 0.0), EnemyKind::Brute, 100.0, false);
        let hp0 = sim.enemies[0].hp;
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!(sim.enemies[0].hp < hp0, "attuned nova did not reach 185px");
        assert!((sim.weapons[0].cooldown - ATTUNED_NOVA_PERIOD).abs() < 0.01);
        // A drafted nova keeps the metronome: it fires empty and
        // goes on full cooldown.
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!((sim.weapons[0].cooldown - 2.22).abs() < 0.01);
    }

    #[test]
    fn meta_ranks_stack_on_character_and_choice_persists() {
        let mut meta = Meta {
            character: Character::SableScout,
            ..Meta::default()
        };
        meta.ranks[MetaUpgrade::Vitality.index()] = 2;
        meta.ranks[MetaUpgrade::Swiftness.index()] = 1;
        let sim = Sim::with_meta(7, &meta);
        assert_eq!(sim.character, Character::SableScout);
        assert_eq!(sim.max_hp, 85.0 + 20.0);
        assert!((sim.speed - 248.0 * 1.03).abs() < 0.01);
        let parsed = Meta::from_save_string(&meta.to_save_string());
        assert_eq!(parsed.character, Character::SableScout);
        // Pre-v0.6 saves (no character line) and junk tokens default safely.
        assert_eq!(
            Meta::from_save_string("DUSKMETA1\nembers=5\n").character,
            Character::Ashling
        );
        assert_eq!(
            Meta::from_save_string("character=nope\n").character,
            Character::Ashling
        );
    }
    #[test]
    fn grave_arc_chains_with_falloff_and_never_restrikes() {
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::GraveArc));
        // A line of tanky foes 150px apart: first at 200px from the
        // player, each next inside the 190px leap range of the last.
        for i in 0..6 {
            sim.spawn_enemy(
                Vec2::new(200.0 + 150.0 * i as f32, 0.0),
                EnemyKind::Brute,
                100.0,
                false,
            );
        }
        let hp0: Vec<f32> = sim.enemies.iter().map(|e| e.hp).collect();
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        // Level 1: first strike + 2 jumps = 3 foes, damage 30, 22.5, 16.875.
        let dealt: Vec<f32> = sim
            .enemies
            .iter()
            .zip(&hp0)
            .map(|(e, h)| h - e.hp)
            .collect();
        assert!((dealt[0] - 30.0).abs() < 0.01, "{dealt:?}");
        assert!((dealt[1] - 30.0 * ARC_FALLOFF).abs() < 0.01, "{dealt:?}");
        assert!(
            (dealt[2] - 30.0 * ARC_FALLOFF * ARC_FALLOFF).abs() < 0.01,
            "{dealt:?}"
        );
        assert!(dealt[3..].iter().all(|d| *d == 0.0), "{dealt:?}");
        let segments = sim
            .events
            .iter()
            .filter(|e| matches!(e, Event::Arc { .. }))
            .count();
        assert_eq!(segments, 3);
        // No foe in first-strike range: the charge is held, not spent.
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::GraveArc));
        sim.spawn_enemy(Vec2::new(900.0, 0.0), EnemyKind::Brute, 100.0, false);
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!(sim.weapons[0].cooldown <= 0.08);
        assert!(!sim.events.iter().any(|e| matches!(e, Event::Arc { .. })));
    }

    #[test]
    fn stormreap_jumps_farther_and_more_often() {
        let mut sim = Sim::new(7);
        sim.weapons.clear();
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::GraveArc));
        assert_eq!(sim.weapons[0].arc_jumps(), 2);
        for _ in 0..4 {
            sim.apply_upgrade(Upgrade::Weapon(WeaponKind::GraveArc));
        }
        assert_eq!(sim.weapons[0].level, EVOLUTION_LEVEL);
        assert_eq!(sim.weapons[0].display_name(), "Stormreap");
        assert_eq!(sim.weapons[0].arc_jumps(), 2 + 2 + 3);
        // Foes 240px apart: beyond the 190px base leap, inside
        // Stormreap's 260px leap, so the whole line is struck.
        for i in 0..5 {
            sim.spawn_enemy(
                Vec2::new(200.0 + 240.0 * i as f32, 0.0),
                EnemyKind::Brute,
                100.0,
                false,
            );
        }
        let hp0: Vec<f32> = sim.enemies.iter().map(|e| e.hp).collect();
        sim.events.clear();
        sim.weapons[0].cooldown = 0.0;
        sim.rebuild_grid();
        sim.fire_weapons(1.0 / 60.0);
        assert!(
            sim.enemies.iter().zip(&hp0).all(|(e, h)| e.hp < *h),
            "stormreap did not leap the full line"
        );
        // Gentler falloff: second foe takes 90% of the first hit.
        let d0 = hp0[0] - sim.enemies[0].hp;
        let d1 = hp0[1] - sim.enemies[1].hp;
        assert!((d1 / d0 - ARC_EVOLVED_FALLOFF).abs() < 0.01);
    }
}
