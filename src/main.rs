use duskswarm::{Character, EnemyKind, Event, Input, Meta, MetaUpgrade, Sim, Vec2};

/// Meta-progression save file, next to wherever the game is launched.
/// DUSKSWARM_SAVE overrides the path (tests, portable installs).
fn save_path() -> String {
    std::env::var("DUSKSWARM_SAVE").unwrap_or_else(|_| "duskswarm-save.txt".to_string())
}
fn load_meta() -> Meta {
    std::fs::read_to_string(save_path())
        .map(|t| Meta::from_save_string(&t))
        .unwrap_or_default()
}
fn store_meta(meta: &Meta) {
    let _ = std::fs::write(save_path(), meta.to_save_string());
}
use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "Duskswarm".to_owned(),
        window_width: 1280,
        window_height: 720,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut meta = load_meta();
    let mut sim = Sim::with_meta(20261216, &meta);
    // Pre-run character select: 1-3 or click a card to start. The
    // choice persists in the save; C on game over returns here.
    let mut selecting = true;
    let mut awarded = false;
    let mut last_earned = 0u64;
    let mut particles: Vec<(Vec2, Vec2, f32, Color)> = Vec::new();
    let mut dmg_numbers: Vec<(Vec2, f32, f32, bool)> = Vec::new();
    let mut arcs: Vec<(Vec2, Vec2, f32)> = Vec::new();
    let mut shake = 0.0f32;
    let mut hurt_flash = 0.0f32;
    let mut evolved_banner: Option<(String, f32)> = None;
    let mut paused = false;
    loop {
        let dt = get_frame_time().min(1.0 / 30.0);
        let mut dir = Vec2::ZERO;
        if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
            dir.x -= 1.0;
        }
        if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
            dir.x += 1.0;
        }
        if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
            dir.y -= 1.0;
        }
        if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
            dir.y += 1.0;
        }

        // Esc/P pauses a live run. The sim is simply not stepped while
        // paused and frame dt stays capped, so resuming never jumps.
        if !selecting
            && !sim.game_over
            && sim.pending_choices.is_empty()
            && (is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P))
        {
            paused = !paused;
        }
        let dt = if paused { 0.0 } else { dt };

        if selecting {
            let mut picked = None;
            for (i, key) in [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3]
                .iter()
                .enumerate()
            {
                if is_key_pressed(*key) {
                    picked = Some(Character::ALL[i]);
                }
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                let (mx, my) = mouse_position();
                for i in 0..Character::ALL.len() {
                    let x = screen_width() / 2.0 - 330.0 + i as f32 * 230.0;
                    let y = screen_height() / 2.0 - 90.0;
                    if mx > x && mx < x + 210.0 && my > y && my < y + 180.0 {
                        picked = Some(Character::ALL[i]);
                    }
                }
            }
            if let Some(character) = picked {
                meta.character = character;
                store_meta(&meta);
                sim = Sim::with_meta(20261216, &meta);
                awarded = false;
                paused = false;
                selecting = false;
            }
        }
        // Bank the run's embers exactly once, then the game-over screen
        // is the meta shop: keys 1-5 buy permanent ranks, R runs again.
        if sim.game_over && !awarded {
            awarded = true;
            last_earned = meta.award_run(&sim);
            store_meta(&meta);
        }
        if sim.game_over {
            for (i, key) in [
                KeyCode::Key1,
                KeyCode::Key2,
                KeyCode::Key3,
                KeyCode::Key4,
                KeyCode::Key5,
            ]
            .iter()
            .enumerate()
            {
                if is_key_pressed(*key) && meta.buy(MetaUpgrade::ALL[i]) {
                    store_meta(&meta);
                }
            }
        }
        if sim.game_over && is_key_pressed(KeyCode::R) {
            sim = Sim::with_meta(20261216 + sim.kills, &meta);
            awarded = false;
            paused = false;
        }
        if sim.game_over && is_key_pressed(KeyCode::C) {
            paused = false;
            selecting = true;
        }
        if sim.boss_in() <= duskswarm::BOSS_WARNING_LEAD {
            let pulse = ((get_time() * 5.0).sin() * 0.5 + 0.5) as f32;
            draw_text(
                format!("THE DUSK STIRS - BOSS IN {:.0}", sim.boss_in().ceil()),
                screen_width() / 2.0 - 190.0,
                84.0,
                34.0,
                Color::from_rgba(244, 63, 94, (170.0 + 85.0 * pulse) as u8),
            );
        }
        if let Some(boss) = sim.enemies.iter().find(|e| e.boss) {
            let bw = screen_width() * 0.56;
            let bx = screen_width() / 2.0 - bw / 2.0;
            draw_text(
                format!("DUSK WARDEN {}", sim.boss_wave),
                screen_width() / 2.0 - 90.0,
                screen_height() - 42.0,
                26.0,
                Color::from_rgba(253, 224, 71, 255),
            );
            draw_rectangle(
                bx,
                screen_height() - 34.0,
                bw,
                14.0,
                Color::from_rgba(60, 20, 30, 255),
            );
            draw_rectangle(
                bx,
                screen_height() - 34.0,
                bw * (boss.hp / boss.max_hp).clamp(0.0, 1.0),
                14.0,
                Color::from_rgba(244, 63, 94, 255),
            );
        }
        // Weapon list, evolved names included.
        for (i, w) in sim.weapons.iter().enumerate() {
            draw_text(
                format!("{} Lv{}", w.display_name(), w.level),
                16.0,
                82.0 + i as f32 * 22.0,
                20.0,
                if w.evolved() {
                    GOLD
                } else {
                    Color::from_rgba(203, 213, 225, 255)
                },
            );
        }
        if let Some((name, _)) = &evolved_banner {
            let text = format!("{name}!");
            draw_text(
                &text,
                screen_width() / 2.0 - text.len() as f32 * 11.0,
                110.0,
                44.0,
                GOLD,
            );
        }

        if !sim.pending_choices.is_empty() {
            for (i, key) in [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3]
                .iter()
                .enumerate()
            {
                if is_key_pressed(*key) && i < sim.pending_choices.len() {
                    let choice = sim.pending_choices[i];
                    sim.apply_upgrade(choice);
                }
            }
            if is_mouse_button_pressed(MouseButton::Left) {
                let (mx, my) = mouse_position();
                for i in 0..sim.pending_choices.len() {
                    let x = screen_width() / 2.0 - 330.0 + i as f32 * 230.0;
                    let y = screen_height() / 2.0 - 90.0;
                    if mx > x && mx < x + 210.0 && my > y && my < y + 180.0 {
                        let choice = sim.pending_choices[i];
                        sim.apply_upgrade(choice);
                        break;
                    }
                }
            }
        }

        if !selecting && !paused {
            sim.step(Input { dir }, dt);
        }
        for ev in sim.events.clone() {
            match ev {
                Event::Damage { pos, amount, crit } => {
                    if dmg_numbers.len() < 90 {
                        dmg_numbers.push((pos, amount, 0.7, crit));
                    }
                }
                Event::Death { pos, kind, elite } => {
                    let color = match kind {
                        EnemyKind::Husk => Color::from_rgba(167, 139, 250, 255),
                        EnemyKind::Skitter => Color::from_rgba(244, 114, 182, 255),
                        EnemyKind::Brute => Color::from_rgba(220, 38, 38, 255),
                        EnemyKind::Wraith => Color::from_rgba(96, 165, 250, 255),
                    };
                    let n = if elite { 26 } else { 7 };
                    for i in 0..n {
                        let a = i as f32 * 2.39996 + pos.x * 0.01;
                        let sp = 60.0 + (i % 5) as f32 * 34.0;
                        particles.push((
                            pos,
                            Vec2::new(a.cos() * sp, a.sin() * sp - 40.0),
                            0.45,
                            color,
                        ));
                    }
                }
                Event::PlayerHurt { dps } => {
                    shake = (shake + dps * dt * 0.22).min(7.0);
                    hurt_flash = 0.35;
                }
                Event::BossWarning { .. } | Event::BossSpawned { .. } => {
                    shake = (shake + 5.0).min(7.0);
                }
                Event::ChestOpened { pos, rewards, .. } => {
                    for i in 0..(18 * rewards) {
                        let a = i as f32 * 2.39996;
                        particles.push((
                            pos,
                            Vec2::new(a.cos() * 150.0, a.sin() * 150.0 - 120.0),
                            0.7,
                            GOLD,
                        ));
                    }
                }
                Event::WeaponEvolved { kind } => {
                    evolved_banner = Some((kind.evolved_name().to_string(), 2.2));
                    for i in 0..48 {
                        let a = i as f32 * 2.39996;
                        particles.push((
                            sim.player,
                            Vec2::new(a.cos() * 190.0, a.sin() * 190.0),
                            0.6,
                            GOLD,
                        ));
                    }
                }
                Event::Arc { from, to } => {
                    arcs.push((from, to, 0.18));
                }
                Event::LevelUp => {
                    for i in 0..30 {
                        let a = i as f32 * 2.39996;
                        particles.push((
                            sim.player,
                            Vec2::new(a.cos() * 130.0, a.sin() * 130.0 - 90.0),
                            0.7,
                            GOLD,
                        ));
                    }
                }
            }
        }
        if let Some((_, left)) = &mut evolved_banner {
            *left -= dt;
            if *left <= 0.0 {
                evolved_banner = None;
            }
        }
        shake = (shake - dt * 26.0).max(0.0);
        hurt_flash = (hurt_flash - dt).max(0.0);
        for p in particles.iter_mut() {
            p.0 = p.0 + p.1 * dt;
            p.1.y += 260.0 * dt;
            p.2 -= dt;
        }
        particles.retain(|p| p.2 > 0.0);
        for d in dmg_numbers.iter_mut() {
            d.0.y -= 46.0 * dt;
            d.2 -= dt;
        }
        dmg_numbers.retain(|d| d.2 > 0.0);
        for a in arcs.iter_mut() {
            a.2 -= dt;
        }
        arcs.retain(|a| a.2 > 0.0);

        // ---- render ----
        clear_background(Color::from_rgba(16, 14, 28, 255));
        let cam = sim.player
            + Vec2::new(
                (get_time() * 61.0).sin() as f32 * shake,
                (get_time() * 53.0).cos() as f32 * shake,
            );
        let to_screen = |p: Vec2| -> (f32, f32) {
            (
                p.x - cam.x + screen_width() / 2.0,
                p.y - cam.y + screen_height() / 2.0,
            )
        };
        let tile = 120.0f32;
        let gx = (cam.x / tile).floor() as i32;
        let gy = (cam.y / tile).floor() as i32;
        for i in -7..7 {
            for j in -5..5 {
                let (sx, sy) = to_screen(Vec2::new((gx + i) as f32 * tile, (gy + j) as f32 * tile));
                if (gx + i + gy + j) % 2 == 0 {
                    draw_rectangle(sx, sy, tile, tile, Color::from_rgba(19, 16, 34, 255));
                }
                // Deterministic ground speckle per tile.
                let h = ((gx + i) * 73856093) ^ ((gy + j) * 19349663);
                for k in 0..4 {
                    let ox = ((h >> (k * 5)) & 31) as f32 * 3.6;
                    let oy = ((h >> (k * 5 + 2)) & 31) as f32 * 3.6;
                    draw_circle(sx + ox, sy + oy, 2.2, Color::from_rgba(40, 34, 66, 255));
                }
            }
        }
        for g in &sim.gems {
            let (sx, sy) = to_screen(g.pos);
            if sx < -20.0 || sx > screen_width() + 20.0 || sy < -20.0 || sy > screen_height() + 20.0
            {
                continue;
            }
            let r = if g.value >= 25 {
                9.0
            } else if g.value >= 5 {
                6.5
            } else {
                4.5
            };
            let bob = (get_time() * 4.0 + g.pos.x as f64 * 0.05).sin() as f32 * 1.6;
            draw_poly(
                sx,
                sy + bob,
                4,
                r + 2.5,
                45.0,
                Color::from_rgba(13, 60, 54, 255),
            );
            draw_poly(
                sx,
                sy + bob,
                4,
                r,
                45.0,
                Color::from_rgba(94, 234, 212, 255),
            );
        }
        if sim.nova_flash > 0.0 {
            let (sx, sy) = to_screen(sim.player);
            // Ring at the radius the sim actually damaged with
            // (172-326px by level, 194 attuned, 85% for the chain
            // pulse); it fades in place instead of expanding past
            // the real reach.
            draw_circle_lines(
                sx,
                sy,
                sim.nova_flash_radius,
                3.0,
                Color::from_rgba(251, 191, 36, (200.0 * sim.nova_flash) as u8),
            );
        }
        for c in &sim.chests {
            let (sx, sy) = to_screen(c.pos);
            if sx < -40.0 || sx > screen_width() + 40.0 || sy < -40.0 || sy > screen_height() + 40.0
            {
                continue;
            }
            let bob = (get_time() * 3.0).sin() as f32 * 2.0;
            let w = if c.from_boss { 34.0 } else { 24.0 };
            draw_rectangle(
                sx - w / 2.0,
                sy - w / 2.0 + bob,
                w,
                w * 0.78,
                Color::from_rgba(120, 72, 20, 255),
            );
            draw_rectangle(
                sx - w / 2.0,
                sy - w / 2.0 + bob,
                w,
                w * 0.3,
                Color::from_rgba(180, 110, 30, 255),
            );
            draw_rectangle(sx - 3.0, sy - w / 2.0 + bob, 6.0, w * 0.78, GOLD);
            draw_circle_lines(sx, sy + bob, w * 0.85, 2.0, GOLD);
        }
        for e in &sim.enemies {
            let (sx, sy) = to_screen(e.pos);
            if sx < -40.0 || sx > screen_width() + 40.0 || sy < -40.0 || sy > screen_height() + 40.0
            {
                continue;
            }
            let color = if e.flash > 0.4 {
                WHITE
            } else {
                match e.kind {
                    EnemyKind::Husk => Color::from_rgba(167, 139, 250, 255),
                    EnemyKind::Skitter => Color::from_rgba(244, 114, 182, 255),
                    EnemyKind::Brute => Color::from_rgba(220, 38, 38, 255),
                    EnemyKind::Wraith => Color::from_rgba(96, 165, 250, 255),
                }
            };
            let dark = Color::from_rgba(10, 8, 20, 255);
            let wob = (get_time() * 6.0 + e.id as f64 * 0.7).sin() as f32;
            match e.kind {
                EnemyKind::Husk => {
                    draw_circle(sx, sy + wob * 1.5, e.radius + 2.0, dark);
                    draw_circle(sx, sy + wob * 1.5, e.radius, color);
                }
                EnemyKind::Skitter => {
                    draw_poly(sx, sy, 4, e.radius + 3.0, 45.0 + wob * 8.0, dark);
                    draw_poly(sx, sy, 4, e.radius + 1.0, 45.0 + wob * 8.0, color);
                }
                EnemyKind::Brute => {
                    draw_rectangle(
                        sx - e.radius - 2.0,
                        sy - e.radius - 2.0,
                        (e.radius + 2.0) * 2.0,
                        (e.radius + 2.0) * 2.0,
                        dark,
                    );
                    draw_rectangle(
                        sx - e.radius,
                        sy - e.radius,
                        e.radius * 2.0,
                        e.radius * 2.0,
                        color,
                    );
                    draw_poly(sx - e.radius * 0.7, sy - e.radius - 6.0, 3, 8.0, 0.0, color);
                    draw_poly(sx + e.radius * 0.7, sy - e.radius - 6.0, 3, 8.0, 0.0, color);
                }
                EnemyKind::Wraith => {
                    draw_poly(sx, sy + wob * 2.5, 3, e.radius + 4.0, 90.0, dark);
                    draw_poly(sx, sy + wob * 2.5, 3, e.radius + 2.0, 90.0, color);
                }
            }
            if e.flash <= 0.4 {
                let look = (sim.player - e.pos).norm();
                draw_circle(sx + look.x * 4.0 - 4.0, sy + look.y * 3.0 - 2.0, 2.4, WHITE);
                draw_circle(sx + look.x * 4.0 + 4.0, sy + look.y * 3.0 - 2.0, 2.4, WHITE);
                draw_circle(sx + look.x * 5.0 - 4.0, sy + look.y * 3.0 - 2.0, 1.2, dark);
                draw_circle(sx + look.x * 5.0 + 4.0, sy + look.y * 3.0 - 2.0, 1.2, dark);
            }
            if e.elite || e.kind == EnemyKind::Brute {
                let w = e.radius * 2.0;
                draw_rectangle(sx - e.radius, sy - e.radius - 12.0, w, 4.0, dark);
                draw_rectangle(
                    sx - e.radius,
                    sy - e.radius - 12.0,
                    w * (e.hp / e.max_hp).clamp(0.0, 1.0),
                    4.0,
                    Color::from_rgba(244, 63, 94, 255),
                );
            }
            if e.elite {
                draw_circle_lines(sx, sy, e.radius + 6.0, 2.0, GOLD);
            }
            if e.boss {
                draw_circle_lines(
                    sx,
                    sy,
                    e.radius + 13.0,
                    3.0,
                    Color::from_rgba(244, 63, 94, 255),
                );
            }
        }
        for p in &sim.projectiles {
            let (sx, sy) = to_screen(p.pos);
            draw_circle(sx, sy, 8.0, Color::from_rgba(251, 146, 60, 90));
            draw_circle(sx, sy, 4.5, Color::from_rgba(253, 224, 71, 255));
            draw_circle(sx, sy, 2.0, WHITE);
        }
        // Grave Arc lightning: jagged segments fading over 0.18s. The
        // midpoint offsets are a hash of the endpoints, so a segment
        // does not jitter between frames while it fades.
        for (from, to, life) in &arcs {
            let alpha = (life / 0.18 * 255.0).clamp(0.0, 255.0) as u8;
            let mut prev = to_screen(*from);
            for seg in 1..=4 {
                let t = seg as f32 / 4.0;
                let mut p = *from + (*to - *from) * t;
                if seg < 4 {
                    let h = ((from.x * 12.9898 + to.y * 78.233 + seg as f32 * 37.719).sin()
                        * 43758.547)
                        .fract();
                    let perp = Vec2::new(-(to.y - from.y), to.x - from.x).norm();
                    p = p + perp * (h - 0.5) * 34.0;
                }
                let cur = to_screen(p);
                draw_line(
                    prev.0,
                    prev.1,
                    cur.0,
                    cur.1,
                    3.0,
                    Color::from_rgba(165, 243, 252, alpha),
                );
                draw_line(
                    prev.0,
                    prev.1,
                    cur.0,
                    cur.1,
                    1.2,
                    Color::from_rgba(255, 255, 255, alpha),
                );
                prev = cur;
            }
        }
        // Orbit blades (count/radius from the sim, so Blade Ring draws wide)
        let (blades, ring_radius) = sim.orbit_blades();
        if blades > 0 {
            for b in 0..blades {
                let a = sim.orbit_angle + b as f32 * std::f32::consts::TAU / blades as f32;
                let pos = sim.player + Vec2::new(a.cos(), a.sin()) * ring_radius;
                let (sx, sy) = to_screen(pos);
                draw_circle(sx, sy, 10.0, Color::from_rgba(226, 232, 240, 255));
            }
        }
        let (sx, sy) = to_screen(sim.player);
        draw_ellipse(
            sx,
            sy + 17.0,
            15.0,
            5.0,
            0.0,
            Color::from_rgba(0, 0, 0, 110),
        );
        let bob = if dir.len() > 0.01 {
            (get_time() * 11.0).sin() as f32 * 2.0
        } else {
            0.0
        };
        // Cloak
        draw_poly(
            sx,
            sy + 4.0 + bob,
            3,
            21.0,
            90.0,
            Color::from_rgba(154, 52, 18, 255),
        );
        draw_poly(
            sx,
            sy + 4.0 + bob,
            3,
            18.0,
            90.0,
            Color::from_rgba(234, 88, 12, 255),
        );
        // Hood + face
        draw_circle(sx, sy - 9.0 + bob, 11.0, Color::from_rgba(194, 65, 12, 255));
        draw_circle(
            sx + sim.facing * 2.0,
            sy - 8.0 + bob,
            7.5,
            Color::from_rgba(255, 237, 213, 255),
        );
        draw_circle(
            sx + sim.facing * 5.0 - 3.0,
            sy - 9.0 + bob,
            1.6,
            Color::from_rgba(20, 12, 8, 255),
        );
        draw_circle(
            sx + sim.facing * 5.0 + 3.0,
            sy - 9.0 + bob,
            1.6,
            Color::from_rgba(20, 12, 8, 255),
        );
        // Ember core
        draw_circle(sx, sy + 6.0 + bob, 4.0, Color::from_rgba(253, 224, 71, 255));
        // Particles + damage numbers above world
        for (pos, _, life, color) in &particles {
            let (px, py) = to_screen(*pos);
            let mut c = *color;
            c.a = (life / 0.45).clamp(0.0, 1.0);
            draw_circle(px, py, 3.2, c);
        }
        for (pos, amount, life, crit) in &dmg_numbers {
            let (px, py) = to_screen(*pos);
            let size = if *crit { 26.0 } else { 19.0 };
            let col = if *crit { GOLD } else { WHITE };
            let mut c = col;
            c.a = (life / 0.7).clamp(0.0, 1.0);
            draw_text(format!("{amount:.0}"), px - 8.0, py - 16.0, size, c);
        }
        if hurt_flash > 0.0 {
            draw_rectangle_lines(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                26.0,
                Color::from_rgba(220, 38, 38, (hurt_flash * 160.0) as u8),
            );
        }

        // ---- HUD ----
        let mins = (sim.time / 60.0) as u32;
        let secs = (sim.time % 60.0) as u32;
        draw_text(
            format!("{mins:02}:{secs:02}"),
            screen_width() / 2.0 - 34.0,
            36.0,
            36.0,
            WHITE,
        );
        draw_text(
            format!(
                "Lv {}   Kills {}   Swarm {}",
                sim.level,
                sim.kills,
                sim.enemies.len()
            ),
            16.0,
            30.0,
            24.0,
            Color::from_rgba(203, 213, 225, 255),
        );
        draw_text(
            format!("Embers {}", meta.embers),
            16.0,
            170.0,
            20.0,
            Color::from_rgba(251, 191, 36, 255),
        );
        // XP bar
        draw_rectangle(
            0.0,
            0.0,
            screen_width(),
            8.0,
            Color::from_rgba(30, 27, 50, 255),
        );
        draw_rectangle(
            0.0,
            0.0,
            screen_width() * sim.xp as f32 / sim.xp_next.max(1) as f32,
            8.0,
            Color::from_rgba(94, 234, 212, 255),
        );
        draw_text(
            "Esc/P pause",
            screen_width() - 130.0,
            30.0,
            20.0,
            Color::from_rgba(148, 163, 184, 255),
        );
        // HP bar
        draw_rectangle(16.0, 44.0, 220.0, 14.0, Color::from_rgba(60, 20, 30, 255));
        draw_rectangle(
            16.0,
            44.0,
            220.0 * (sim.hp / sim.max_hp).clamp(0.0, 1.0),
            14.0,
            Color::from_rgba(244, 63, 94, 255),
        );

        if !sim.pending_choices.is_empty() {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::from_rgba(8, 6, 18, 190),
            );
            draw_text(
                "The dusk offers power",
                screen_width() / 2.0 - 150.0,
                screen_height() / 2.0 - 130.0,
                36.0,
                WHITE,
            );
            for (i, choice) in sim.pending_choices.iter().enumerate() {
                let x = screen_width() / 2.0 - 330.0 + i as f32 * 230.0;
                let y = screen_height() / 2.0 - 90.0;
                draw_rectangle(x, y, 210.0, 180.0, Color::from_rgba(38, 32, 66, 255));
                draw_rectangle_lines(
                    x,
                    y,
                    210.0,
                    180.0,
                    2.0,
                    Color::from_rgba(167, 139, 250, 255),
                );
                draw_text(format!("[{}]", i + 1), x + 14.0, y + 34.0, 24.0, GOLD);
                draw_text(sim.upgrade_title(*choice), x + 14.0, y + 74.0, 26.0, WHITE);
                // crude wrap
                let mut line = String::new();
                let mut ly = y + 108.0;
                for word in sim.upgrade_blurb(*choice).split_whitespace() {
                    if line.len() + word.len() > 22 {
                        draw_text(
                            &line,
                            x + 14.0,
                            ly,
                            20.0,
                            Color::from_rgba(203, 213, 225, 255),
                        );
                        ly += 24.0;
                        line.clear();
                    }
                    line.push_str(word);
                    line.push(' ');
                }
                draw_text(
                    &line,
                    x + 14.0,
                    ly,
                    20.0,
                    Color::from_rgba(203, 213, 225, 255),
                );
            }
        }

        if sim.game_over {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::from_rgba(8, 6, 18, 200),
            );
            draw_text(
                "THE SWARM TAKES YOU",
                screen_width() / 2.0 - 210.0,
                screen_height() / 2.0 - 118.0,
                52.0,
                Color::from_rgba(244, 63, 94, 255),
            );
            draw_text(
                format!(
                    "Survived {mins:02}:{secs:02}   Level {}   Kills {}",
                    sim.level, sim.kills
                ),
                screen_width() / 2.0 - 190.0,
                screen_height() / 2.0 - 66.0,
                28.0,
                WHITE,
            );
            draw_text(
                format!(
                    "Boss kills {}   Chests opened {}",
                    sim.boss_kills, sim.chests_opened
                ),
                screen_width() / 2.0 - 190.0,
                screen_height() / 2.0 - 34.0,
                24.0,
                Color::from_rgba(203, 213, 225, 255),
            );
            let loadout: Vec<String> = sim
                .weapons
                .iter()
                .map(|w| format!("{} Lv{}", w.display_name(), w.level))
                .collect();
            draw_text(
                if loadout.is_empty() {
                    "Weapons: none".to_string()
                } else {
                    format!("Weapons: {}", loadout.join("  -  "))
                },
                screen_width() / 2.0 - 290.0,
                screen_height() / 2.0 - 4.0,
                22.0,
                GOLD,
            );
            draw_text(
                format!(
                    "+{last_earned} embers banked   Balance {}   Runs {}",
                    meta.embers, meta.runs
                ),
                screen_width() / 2.0 - 210.0,
                screen_height() / 2.0 + 28.0,
                24.0,
                Color::from_rgba(251, 191, 36, 255),
            );
            for (i, upgrade) in MetaUpgrade::ALL.iter().enumerate() {
                let y = screen_height() / 2.0 + 68.0 + i as f32 * 30.0;
                let rank = meta.rank(*upgrade);
                let pips: String = (0..duskswarm::META_MAX_RANK)
                    .map(|r| if r < rank { '#' } else { '-' })
                    .collect();
                let price = match meta.cost(*upgrade) {
                    Some(c) => format!("{c} embers"),
                    None => "MAX".to_string(),
                };
                let affordable = meta.can_buy(*upgrade);
                draw_text(
                    format!(
                        "[{}] {} [{}] {} - {}",
                        i + 1,
                        upgrade.name(),
                        pips,
                        price,
                        upgrade.blurb()
                    ),
                    screen_width() / 2.0 - 330.0,
                    y,
                    22.0,
                    if affordable {
                        WHITE
                    } else {
                        Color::from_rgba(120, 128, 150, 255)
                    },
                );
            }
            draw_text(
                "Press 1-5 to buy ranks, R to run again, C to change character",
                screen_width() / 2.0 - 250.0,
                screen_height() / 2.0 + 68.0 + 5.0 * 30.0 + 12.0,
                24.0,
                Color::from_rgba(203, 213, 225, 255),
            );
        }

        if paused && !selecting && !sim.game_over {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::from_rgba(8, 6, 18, 190),
            );
            draw_text(
                "PAUSED",
                screen_width() / 2.0 - 92.0,
                screen_height() / 2.0 - 70.0,
                56.0,
                WHITE,
            );
            draw_text(
                format!(
                    "Survived {mins:02}:{secs:02}   Level {}   Kills {}   Boss kills {}",
                    sim.level, sim.kills, sim.boss_kills
                ),
                screen_width() / 2.0 - 250.0,
                screen_height() / 2.0 - 24.0,
                26.0,
                Color::from_rgba(203, 213, 225, 255),
            );
            for (i, w) in sim.weapons.iter().enumerate() {
                draw_text(
                    format!("{} Lv{}", w.display_name(), w.level),
                    screen_width() / 2.0 - 110.0,
                    screen_height() / 2.0 + 14.0 + i as f32 * 28.0,
                    24.0,
                    if w.evolved() {
                        GOLD
                    } else {
                        Color::from_rgba(203, 213, 225, 255)
                    },
                );
            }
            draw_text(
                "Esc or P to resume - WASD/arrows move - 1/2/3 pick on level-up",
                screen_width() / 2.0 - 300.0,
                screen_height() / 2.0 + 150.0,
                24.0,
                Color::from_rgba(148, 163, 184, 255),
            );
        }

        if selecting {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::from_rgba(8, 6, 18, 215),
            );
            draw_text(
                "CHOOSE YOUR EMBER",
                screen_width() / 2.0 - 170.0,
                screen_height() / 2.0 - 130.0,
                40.0,
                WHITE,
            );
            for (i, character) in Character::ALL.iter().enumerate() {
                let x = screen_width() / 2.0 - 330.0 + i as f32 * 230.0;
                let y = screen_height() / 2.0 - 90.0;
                let selected = *character == meta.character;
                draw_rectangle(x, y, 210.0, 180.0, Color::from_rgba(38, 32, 66, 255));
                draw_rectangle_lines(
                    x,
                    y,
                    210.0,
                    180.0,
                    if selected { 4.0 } else { 2.0 },
                    if selected {
                        GOLD
                    } else {
                        Color::from_rgba(167, 139, 250, 255)
                    },
                );
                draw_text(format!("[{}]", i + 1), x + 14.0, y + 34.0, 24.0, GOLD);
                draw_text(character.name(), x + 14.0, y + 68.0, 24.0, WHITE);
                draw_text(
                    character.starting_weapon().name(),
                    x + 14.0,
                    y + 96.0,
                    20.0,
                    Color::from_rgba(94, 234, 212, 255),
                );
                let (hp, speed, magnet, armor) = character.base_stats();
                draw_text(
                    format!("HP {hp:.0}  Speed {speed:.0}"),
                    x + 14.0,
                    y + 122.0,
                    18.0,
                    Color::from_rgba(203, 213, 225, 255),
                );
                draw_text(
                    format!("Magnet {magnet:.0}  Armor {:.0}%", armor * 100.0),
                    x + 14.0,
                    y + 144.0,
                    18.0,
                    Color::from_rgba(203, 213, 225, 255),
                );
            }
            draw_text(
                "Press 1-3 or click a card to start the run",
                screen_width() / 2.0 - 220.0,
                screen_height() / 2.0 + 130.0,
                24.0,
                Color::from_rgba(203, 213, 225, 255),
            );
        }

        next_frame().await;
    }
}
