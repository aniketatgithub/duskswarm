//! Headless demo renderer: drives the sim with a kiting bot and writes PPM
//! frames. Convert to GIF with: python3 docs/make_gif.py
use duskswarm::{Chest, Enemy, EnemyKind, Event, Input, Sim, Upgrade, Vec2, WeaponKind};
use std::io::Write;

const W: usize = 640;
const H: usize = 360;

struct Canvas {
    px: Vec<[u8; 3]>,
}

impl Canvas {
    fn new(bg: [u8; 3]) -> Self {
        Self {
            px: vec![bg; W * H],
        }
    }
    fn circle(&mut self, cx: f32, cy: f32, r: f32, color: [u8; 3]) {
        let r2 = r * r;
        let x0 = (cx - r).max(0.0) as usize;
        let x1 = ((cx + r) as usize).min(W - 1);
        let y0 = (cy - r).max(0.0) as usize;
        let y1 = ((cy + r) as usize).min(H - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                if dx * dx + dy * dy <= r2 {
                    self.px[y * W + x] = color;
                }
            }
        }
    }
    fn rect(&mut self, cx: f32, cy: f32, half: f32, color: [u8; 3]) {
        let x0 = (cx - half).max(0.0) as usize;
        let x1 = ((cx + half) as usize).min(W - 1);
        let y0 = (cy - half).max(0.0) as usize;
        let y1 = ((cy + half) as usize).min(H - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.px[y * W + x] = color;
            }
        }
    }
    fn rect_wh(&mut self, cx: f32, cy: f32, half_w: f32, half_h: f32, color: [u8; 3]) {
        let x0 = (cx - half_w).max(0.0) as usize;
        let x1 = ((cx + half_w) as usize).min(W - 1);
        let y0 = (cy - half_h).max(0.0) as usize;
        let y1 = ((cy + half_h) as usize).min(H - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                self.px[y * W + x] = color;
            }
        }
    }
    /// Upward triangle centred at (cx, cy), half-width and half-height r.
    fn triangle(&mut self, cx: f32, cy: f32, r: f32, color: [u8; 3]) {
        let x0 = (cx - r).max(0.0) as usize;
        let x1 = ((cx + r) as usize).min(W - 1);
        let y0 = (cy - r).max(0.0) as usize;
        let y1 = ((cy + r) as usize).min(H - 1);
        for y in y0..=y1 {
            // Half-width grows linearly from the apex to the base.
            let t = (y as f32 - (cy - r)) / (2.0 * r);
            let half = r * t.clamp(0.0, 1.0);
            for x in x0..=x1 {
                if (x as f32 - cx).abs() <= half {
                    self.px[y * W + x] = color;
                }
            }
        }
    }
    fn diamond(&mut self, cx: f32, cy: f32, r: f32, color: [u8; 3]) {
        let x0 = (cx - r).max(0.0) as usize;
        let x1 = ((cx + r) as usize).min(W - 1);
        let y0 = (cy - r).max(0.0) as usize;
        let y1 = ((cy + r) as usize).min(H - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if (x as f32 - cx).abs() + (y as f32 - cy).abs() <= r {
                    self.px[y * W + x] = color;
                }
            }
        }
    }
    fn ring(&mut self, cx: f32, cy: f32, r: f32, color: [u8; 3]) {
        for i in 0..180 {
            let a = i as f32 / 180.0 * std::f32::consts::TAU;
            self.circle(cx + a.cos() * r, cy + a.sin() * r, 2.0, color);
        }
    }
    fn blend(&mut self, cx: f32, cy: f32, r: f32, color: [u8; 3], alpha: f32) {
        let r2 = r * r;
        let x0 = (cx - r).max(0.0) as usize;
        let x1 = ((cx + r) as usize).min(W - 1);
        let y0 = (cy - r).max(0.0) as usize;
        let y1 = ((cy + r) as usize).min(H - 1);
        let a = alpha.clamp(0.0, 1.0);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                if dx * dx + dy * dy <= r2 {
                    let p = &mut self.px[y * W + x];
                    p[0] = (p[0] as f32 * (1.0 - a) + color[0] as f32 * a) as u8;
                    p[1] = (p[1] as f32 * (1.0 - a) + color[1] as f32 * a) as u8;
                    p[2] = (p[2] as f32 * (1.0 - a) + color[2] as f32 * a) as u8;
                }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        let steps = ((x1 - x0).hypot(y1 - y0).ceil() as usize).max(1);
        let r = thickness * 0.5;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            self.blend(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, r, color, alpha);
        }
    }
    fn write_ppm(&self, path: &str) {
        let mut f = std::fs::File::create(path).unwrap();
        writeln!(f, "P6\n{W} {H}\n255").unwrap();
        let bytes: Vec<u8> = self.px.iter().flat_map(|p| p.iter().copied()).collect();
        f.write_all(&bytes).unwrap();
    }
}

const GOLD: [u8; 3] = [255, 215, 0];
const ROSE: [u8; 3] = [244, 63, 94];

/// Reward chest, mirroring the client: brown box, lighter lid, gold
/// strap and gold ring, bobbing gently. Boss chests are bigger.
fn draw_chest(canvas: &mut Canvas, chest: &Chest, sx: f32, sy: f32, bob: f32) {
    // Client widths are 34 (boss) / 24 (elite) world px; the GIF
    // camera scales world to screen by 0.62.
    let w = if chest.from_boss { 34.0 } else { 24.0 } * 0.62;
    let top = sy - w / 2.0 + bob;
    let body_h = w * 0.78;
    canvas.ring(sx, sy + bob, w * 0.85, GOLD);
    canvas.rect_wh(
        sx,
        top + body_h / 2.0,
        w / 2.0 + 1.5,
        body_h / 2.0 + 1.5,
        [10, 8, 20],
    );
    canvas.rect_wh(sx, top + body_h / 2.0, w / 2.0, body_h / 2.0, [120, 72, 20]);
    canvas.rect_wh(sx, top + w * 0.15, w / 2.0, w * 0.15, [180, 110, 30]);
    canvas.rect_wh(sx, top + body_h / 2.0, 1.9, body_h / 2.0, GOLD);
}

fn draw_enemy(canvas: &mut Canvas, e: &Enemy, sx: f32, sy: f32) {
    let color = if e.flash > 0.4 {
        [255, 214, 214]
    } else {
        match e.kind {
            EnemyKind::Husk => [167, 139, 250],
            EnemyKind::Skitter => [244, 114, 182],
            EnemyKind::Brute => [220, 38, 38],
            EnemyKind::Wraith => [96, 165, 250],
        }
    };
    let r = (e.radius * 0.62).max(3.0);
    let dark = [10, 8, 20];
    match e.kind {
        EnemyKind::Husk => {
            canvas.circle(sx, sy, r + 1.5, dark);
            canvas.circle(sx, sy, r, color);
        }
        EnemyKind::Skitter => {
            canvas.diamond(sx, sy, r + 2.5, dark);
            canvas.diamond(sx, sy, r + 1.0, color);
        }
        EnemyKind::Brute => {
            canvas.rect(sx, sy, r + 1.5, dark);
            canvas.rect(sx, sy, r, color);
            // Horns, as in the client; the boss wears much bigger ones.
            let horn = if e.boss { (r * 0.30).max(9.0) } else { 5.0 };
            canvas.triangle(sx - r * 0.72, sy - r - horn * 0.4, horn + 2.0, dark);
            canvas.triangle(sx + r * 0.72, sy - r - horn * 0.4, horn + 2.0, dark);
            canvas.triangle(sx - r * 0.72, sy - r - horn * 0.4, horn, color);
            canvas.triangle(sx + r * 0.72, sy - r - horn * 0.4, horn, color);
        }
        EnemyKind::Wraith => {
            canvas.diamond(sx, sy, r + 3.0, dark);
            canvas.diamond(sx, sy, r + 1.5, color);
        }
    }
    if e.flash <= 0.4 && r > 5.0 {
        // Eyes scale with the body so the boss has a face, not two
        // pinpricks lost on a huge red square.
        let eye_dx = if e.boss { r * 0.30 } else { 3.0 };
        let eye_r = if e.boss { r * 0.10 } else { 1.6 };
        canvas.circle(sx - eye_dx, sy - r * 0.12, eye_r, [255, 214, 214]);
        canvas.circle(sx + eye_dx, sy - r * 0.12, eye_r, [255, 214, 214]);
        if e.boss {
            canvas.circle(sx - eye_dx, sy - r * 0.12, eye_r * 0.45, dark);
            canvas.circle(sx + eye_dx, sy - r * 0.12, eye_r * 0.45, dark);
            // Angled brows slanting down toward the middle.
            canvas.line(
                sx - eye_dx - eye_r * 1.6,
                sy - r * 0.12 - eye_r * 2.2,
                sx - eye_dx + eye_r * 1.2,
                sy - r * 0.12 - eye_r * 1.2,
                3.0,
                dark,
                1.0,
            );
            canvas.line(
                sx + eye_dx + eye_r * 1.6,
                sy - r * 0.12 - eye_r * 2.2,
                sx + eye_dx - eye_r * 1.2,
                sy - r * 0.12 - eye_r * 1.2,
                3.0,
                dark,
                1.0,
            );
        }
    }
    if e.elite {
        canvas.ring(sx, sy, r + 5.0, GOLD);
    }
    if e.boss {
        // The client's boss cue: a rose ring outside the elite ring.
        canvas.ring(sx, sy, r + 9.0, ROSE);
        canvas.ring(sx, sy, r + 11.5, ROSE);
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "frames".into());
    std::fs::create_dir_all(&out).unwrap();
    let mut sim = Sim::new(99);
    sim.apply_upgrade(Upgrade::Weapon(WeaponKind::OrbitBlades));
    sim.apply_upgrade(Upgrade::Weapon(WeaponKind::NovaPulse));
    sim.apply_upgrade(Upgrade::Weapon(WeaponKind::GraveArc));
    for _ in 0..4 {
        sim.apply_upgrade(Upgrade::Weapon(WeaponKind::EmberDarts));
    }
    // Pre-seed a dense swarm so frame one already looks like minute four.
    for i in 0..2600 {
        let a = i as f32 * 2.39996;
        let r = 160.0 + (i % 700) as f32 * 0.85;
        let kind = match i % 10 {
            0 => EnemyKind::Brute,
            1..=4 => EnemyKind::Skitter,
            5 => EnemyKind::Wraith,
            _ => EnemyKind::Husk,
        };
        sim.spawn_enemy(Vec2::new(a.cos() * r, a.sin() * r), kind, 3.0, i % 400 == 0);
    }
    sim.time = 240.0;
    // Seed a boss and two chests on camera so the demo shows them;
    // left to the schedule the first boss arrives at 300s, long
    // after this 5-second clip ends. The boss chases the bot, so it
    // stays in frame; the chests sit near the start so early frames
    // contain both sizes before the bot kites away.
    sim.boss_wave = 1;
    sim.spawn_boss(Vec2::new(330.0, -150.0));
    sim.chests.push(Chest {
        pos: Vec2::new(95.0, -160.0),
        rewards: 1,
        from_boss: false,
    });
    sim.chests.push(Chest {
        pos: Vec2::new(-130.0, -110.0),
        rewards: 3,
        from_boss: true,
    });

    let mut arcs: Vec<(Vec2, Vec2, f32)> = Vec::new();
    let frames = 150;
    for frame in 0..frames {
        // Kiting bot: run away from the local enemy centroid, with a swirl.
        let mut centroid = Vec2::ZERO;
        let mut n = 0f32;
        for e in &sim.enemies {
            if e.pos.dist2(sim.player) < 320.0 * 320.0 {
                centroid = centroid + e.pos;
                n += 1.0;
            }
        }
        let away = if n > 0.0 {
            (sim.player - centroid * (1.0 / n)).norm()
        } else {
            Vec2::new(1.0, 0.0)
        };
        let swirl = Vec2::new(-away.y, away.x) * 0.65;
        let input = Input { dir: away + swirl };
        for _ in 0..2 {
            let dt = 1.0 / 60.0;
            sim.step(input, dt);
            for ev in sim.events.drain(..) {
                if let Event::Arc { from, to } = ev {
                    arcs.push((from, to, 0.18));
                }
            }
            for a in arcs.iter_mut() {
                a.2 -= dt;
            }
            arcs.retain(|a| a.2 > 0.0);
            if !sim.pending_choices.is_empty() {
                let c = sim.pending_choices[0];
                sim.apply_upgrade(c);
            }
            if sim.game_over {
                sim.hp = sim.max_hp;
                sim.game_over = false;
            }
        }

        let mut canvas = Canvas::new([16, 14, 28]);
        // Ground speckle grid, world-anchored.
        let cam = sim.player;
        let to_screen = |p: Vec2| -> (f32, f32) {
            (
                (p.x - cam.x) * 0.62 + W as f32 / 2.0,
                (p.y - cam.y) * 0.62 + H as f32 / 2.0,
            )
        };
        let tile = 120.0f32;
        let gx = (cam.x / tile).floor() as i32;
        let gy = (cam.y / tile).floor() as i32;
        for i in -7..7 {
            for j in -5..5 {
                if (gx + i + gy + j) % 2 == 0 {
                    let p = Vec2::new((gx + i) as f32 * tile, (gy + j) as f32 * tile);
                    let (sx, sy) = to_screen(p);
                    canvas.rect(
                        sx + tile * 0.31,
                        sy + tile * 0.31,
                        tile * 0.31,
                        [19, 16, 34],
                    );
                }
                let h = ((gx + i) * 73856093) ^ ((gy + j) * 19349663);
                for k in 0..4 {
                    let p = Vec2::new(
                        (gx + i) as f32 * tile + ((h >> (k * 5)) & 31) as f32 * 3.6,
                        (gy + j) as f32 * tile + ((h >> (k * 5 + 2)) & 31) as f32 * 3.6,
                    );
                    let (sx, sy) = to_screen(p);
                    canvas.circle(sx, sy, 1.6, [40, 34, 66]);
                }
            }
        }
        for g in &sim.gems {
            let (sx, sy) = to_screen(g.pos);
            canvas.diamond(sx, sy, 4.5, [13, 60, 54]);
            canvas.diamond(sx, sy, 3.2, [94, 234, 212]);
        }
        if sim.nova_flash > 0.0 {
            let (sx, sy) = to_screen(sim.player);
            canvas.ring(
                sx,
                sy,
                sim.nova_flash_radius() * 0.62 * (1.15 - sim.nova_flash * 0.4),
                [251, 191, 36],
            );
        }
        // Two passes so the boss is drawn on top of the swarm
        // instead of being buried under later-spawned enemies.
        // Culling margin is wider than before: the boss is ~84px
        // across on screen and would pop out at the old 30px edge.
        for pass in 0..2 {
            for e in &sim.enemies {
                if e.boss != (pass == 1) {
                    continue;
                }
                let (sx, sy) = to_screen(e.pos);
                if sx < -70.0 || sx > W as f32 + 70.0 || sy < -70.0 || sy > H as f32 + 70.0 {
                    continue;
                }
                draw_enemy(&mut canvas, e, sx, sy);
            }
        }
        // Chests after the swarm so the gold box is not buried
        // under converging enemies at demo scale.
        let bob = (frame as f32 / 30.0 * 3.0).sin() * 1.2;
        for c in &sim.chests {
            let (sx, sy) = to_screen(c.pos);
            if sx < -40.0 || sx > W as f32 + 40.0 || sy < -40.0 || sy > H as f32 + 40.0 {
                continue;
            }
            draw_chest(&mut canvas, c, sx, sy, bob);
        }
        for p in &sim.projectiles {
            let (sx, sy) = to_screen(p.pos);
            canvas.circle(sx, sy, 3.5, [253, 224, 71]);
        }
        // Grave Arc lightning: jagged segments fading over 0.18s with deterministic
        // endpoint-hash offsets so bolts do not jitter between frames.
        for (from, to, life) in &arcs {
            let alpha = (*life / 0.18).clamp(0.0, 1.0);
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
                canvas.line(prev.0, prev.1, cur.0, cur.1, 2.2, [165, 243, 252], alpha);
                canvas.line(prev.0, prev.1, cur.0, cur.1, 1.0, [255, 255, 255], alpha);
                prev = cur;
            }
        }
        // Orbit blades
        let (blades, ring_radius) = sim.orbit_blades();
        for b in 0..blades {
            let a = sim.orbit_angle + b as f32 * std::f32::consts::TAU / blades as f32;
            let pos = sim.player + Vec2::new(a.cos(), a.sin()) * ring_radius;
            let (sx, sy) = to_screen(pos);
            canvas.circle(sx, sy, 7.0, [226, 232, 240]);
        }
        let (sx, sy) = to_screen(sim.player);
        canvas.diamond(sx, sy + 5.0, 13.0, [154, 52, 18]);
        canvas.diamond(sx, sy + 5.0, 11.0, [234, 88, 12]);
        canvas.circle(sx, sy - 6.0, 7.5, [194, 65, 12]);
        canvas.circle(sx + sim.facing * 1.5, sy - 5.0, 5.0, [255, 237, 213]);
        canvas.circle(sx, sy + 4.0, 2.8, [253, 224, 71]);

        // Boss health bar along the bottom, as in the client
        // (56% of screen width, rose fill on dark maroon).
        if let Some(boss) = sim.enemies.iter().find(|e| e.boss) {
            let bw = W as f32 * 0.56;
            let bx = W as f32 / 2.0;
            let by = H as f32 - 16.0;
            canvas.rect_wh(bx, by, bw / 2.0 + 2.0, 5.5, [10, 8, 20]);
            canvas.rect_wh(bx, by, bw / 2.0, 3.5, [60, 20, 30]);
            let frac = (boss.hp / boss.max_hp).clamp(0.0, 1.0);
            if frac > 0.0 {
                canvas.rect_wh(
                    bx - bw / 2.0 + bw * frac / 2.0,
                    by,
                    bw * frac / 2.0,
                    3.5,
                    ROSE,
                );
            }
        }

        canvas.write_ppm(&format!("{out}/frame_{frame:03}.ppm"));
    }
    println!(
        "wrote {frames} frames to {out}; final enemies={} kills={} level={} chests_left={} chests_opened={} boss_alive={}",
        sim.enemies.len(),
        sim.kills,
        sim.level,
        sim.chests.len(),
        sim.chests_opened,
        sim.enemies.iter().any(|e| e.boss)
    );
}
