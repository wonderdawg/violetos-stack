//! Stack — Swiss Architectural Tower for VioletOS (720x1600, 60 FPS direct touch).
//! Tap on the beat to drop sliding architectural slabs, chain pixel-perfect combos, and climb the sky.

use std::time::{Duration, Instant};

use violet::{
    device::{FOCUS_LOST, LIFECYCLE, TOUCH_DOWN},
    mix, rgb, Canvas, Color, Fonts, Rect, Screen, H, W,
};

const BG_ALABASTER: Color = rgb(246, 245, 241);
const BG_DAWN: Color = rgb(244, 232, 224);
const BG_DUSK: Color = rgb(224, 230, 245);
const BG_NIGHT: Color = rgb(24, 28, 42);
const INK: Color = rgb(21, 21, 20);
const INK_LIGHT: Color = rgb(242, 244, 248);
const MUTED: Color = rgb(109, 107, 100);
const CARD_WHITE: Color = rgb(255, 255, 255);
const CARD_BORDER: Color = rgb(226, 224, 216);
const COBALT: Color = rgb(43, 80, 216);
const VERMILION: Color = rgb(217, 83, 47);
const AMBER: Color = rgb(224, 132, 24);
const EMERALD: Color = rgb(31, 132, 86);
const SLATE: Color = rgb(52, 62, 84);
const OBSIDIAN: Color = rgb(30, 32, 38);

const SLAB_H: f32 = 52.0;
const BEVEL_H: f32 = 14.0;
const INIT_W: f32 = 360.0;
const PERFECT_TOL: f32 = 11.0;
const BASE_Y: f32 = 1320.0;

#[derive(Clone, Copy)]
struct Slab {
    x: f32, // left edge
    w: f32,
    floor: usize,
    color: Color,
}

#[derive(Clone, Copy)]
struct Falling {
    x: f32,
    y: f32,
    w: f32,
    vx: f32,
    vy: f32,
    color: Color,
}

#[derive(Clone, Copy)]
struct Flash {
    x: f32,
    y: f32,
    w: f32,
    t: f32, // 0..1
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Playing,
    Over,
}

fn slab_color(floor: usize) -> Color {
    const PALETTE: [Color; 6] = [COBALT, VERMILION, AMBER, EMERALD, SLATE, OBSIDIAN];
    let seg = (floor / 5) % PALETTE.len();
    let next = (seg + 1) % PALETTE.len();
    let t = (floor % 5) as f32 / 5.0;
    mix(PALETTE[seg], PALETTE[next], t)
}

fn sky_color(height: f32) -> (Color, bool) {
    let cycle = (height / 28.0) % 4.0;
    let col = if cycle < 1.0 {
        mix(BG_ALABASTER, BG_DAWN, cycle)
    } else if cycle < 2.0 {
        mix(BG_DAWN, BG_DUSK, cycle - 1.0)
    } else if cycle < 3.0 {
        mix(BG_DUSK, BG_NIGHT, cycle - 2.0)
    } else {
        mix(BG_NIGHT, BG_ALABASTER, cycle - 3.0)
    };
    let dark = cycle > 2.35 && cycle < 3.65;
    (col, dark)
}

fn load_best() -> usize {
    std::fs::read_to_string("/data/stack")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(0)
}

fn save_best(best: usize) {
    let _ = std::fs::write("/data/stack", format!("{best}\n"));
}

struct Game {
    phase: Phase,
    slabs: Vec<Slab>,
    cur_x: f32,
    cur_w: f32,
    cur_dir: f32,
    cur_speed: f32,
    cam_y: f32, // camera lift in pixels
    target_cam_y: f32,
    streak: u32,
    best: usize,
    falling: Vec<Falling>,
    flashes: Vec<Flash>,
    combo_timer: f32,
    combo_text: String,
}

impl Game {
    fn new() -> Self {
        let mut g = Self {
            phase: Phase::Ready,
            slabs: Vec::with_capacity(128),
            cur_x: 0.0,
            cur_w: INIT_W,
            cur_dir: 1.0,
            cur_speed: 320.0,
            cam_y: 0.0,
            target_cam_y: 0.0,
            streak: 0,
            best: load_best(),
            falling: Vec::new(),
            flashes: Vec::new(),
            combo_timer: 0.0,
            combo_text: String::new(),
        };
        g.reset();
        g.phase = Phase::Ready;
        g
    }

    fn reset(&mut self) {
        self.slabs.clear();
        self.falling.clear();
        self.flashes.clear();
        // Foundation plinth (4 solid base slabs)
        let cx = (W as f32 - INIT_W) * 0.5;
        self.slabs.push(Slab { x: cx, w: INIT_W, floor: 0, color: OBSIDIAN });
        self.cur_w = INIT_W;
        self.cur_x = 40.0;
        self.cur_dir = 1.0;
        self.cur_speed = 320.0;
        self.cam_y = 0.0;
        self.target_cam_y = 0.0;
        self.streak = 0;
        self.combo_timer = 0.0;
        self.combo_text.clear();
        self.phase = Phase::Playing;
    }

    fn score(&self) -> usize {
        self.slabs.len().saturating_sub(1)
    }

    fn floor_screen_y(&self, floor: usize) -> f32 {
        BASE_Y - (floor as f32) * SLAB_H + self.cam_y
    }

    fn drop_slab(&mut self) {
        let top = *self.slabs.last().unwrap();
        let next_floor = self.slabs.len();
        let col = slab_color(next_floor);

        let cur_l = self.cur_x;
        let cur_r = self.cur_x + self.cur_w;
        let top_l = top.x;
        let top_r = top.x + top.w;

        let diff = (cur_l - top_l).abs();
        if diff <= PERFECT_TOL {
            // Pixel-perfect snap!
            self.streak += 1;
            let mut new_w = top.w;
            let mut new_x = top.x;
            // Reward 5+ streak by widening slightly!
            if self.streak >= 5 && new_w < INIT_W {
                let grow = 16.0f32.min(INIT_W - new_w);
                new_w += grow;
                new_x = (new_x - grow * 0.5).clamp(36.0, W as f32 - 36.0 - new_w);
            }
            self.slabs.push(Slab { x: new_x, w: new_w, floor: next_floor, color: col });
            let sy = self.floor_screen_y(next_floor);
            self.flashes.push(Flash { x: new_x, y: sy, w: new_w, t: 0.0 });
            self.combo_text = if self.streak >= 2 {
                format!("PERFECT  ×{}", self.streak)
            } else {
                "PERFECT".to_string()
            };
            self.combo_timer = 0.9;
            self.cur_w = new_w;
        } else {
            let ov_l = cur_l.max(top_l);
            let ov_r = cur_r.min(top_r);
            let ov_w = ov_r - ov_l;
            if ov_w <= 6.0 {
                // Missed completely -> tumble whole slab and end run
                let sy = self.floor_screen_y(next_floor);
                self.falling.push(Falling {
                    x: cur_l,
                    y: sy,
                    w: self.cur_w,
                    vx: if cur_l < top_l { -120.0 } else { 120.0 },
                    vy: -60.0,
                    color: col,
                });
                self.phase = Phase::Over;
                if self.score() > self.best {
                    self.best = self.score();
                    save_best(self.best);
                }
                return;
            }
            // Slice overhanging piece!
            self.streak = 0;
            let sy = self.floor_screen_y(next_floor);
            if cur_l < top_l {
                self.falling.push(Falling {
                    x: cur_l,
                    y: sy,
                    w: top_l - cur_l,
                    vx: -140.0,
                    vy: -50.0,
                    color: col,
                });
            }
            if cur_r > top_r {
                self.falling.push(Falling {
                    x: top_r,
                    y: sy,
                    w: cur_r - top_r,
                    vx: 140.0,
                    vy: -50.0,
                    color: col,
                });
            }
            self.slabs.push(Slab { x: ov_l, w: ov_w, floor: next_floor, color: col });
            self.cur_w = ov_w;
        }

        if self.score() > self.best {
            self.best = self.score();
            save_best(self.best);
        }

        // Spawn next sliding slab alternating sides, gently faster with height
        let spawn_left = next_floor % 2 == 0;
        self.cur_x = if spawn_left { 28.0 } else { W as f32 - 28.0 - self.cur_w };
        self.cur_dir = if spawn_left { 1.0 } else { -1.0 };
        self.cur_speed = (320.0 + (self.score() as f32) * 11.5).min(780.0);

        // Smooth camera lift once tower passes 6 floors
        let lift_floors = (self.slabs.len() as f32 - 7.0).max(0.0);
        self.target_cam_y = lift_floors * SLAB_H;
    }

    fn step(&mut self, dt: f32) {
        // Spring camera
        self.cam_y += (self.target_cam_y - self.cam_y) * (dt * 7.5).min(1.0);

        if self.combo_timer > 0.0 {
            self.combo_timer = (self.combo_timer - dt).max(0.0);
        }

        // Update flashes
        self.flashes.retain_mut(|fl| {
            fl.t += dt * 2.4;
            fl.t < 1.0
        });

        // Update falling sliced chunks
        self.falling.retain_mut(|f| {
            f.vy += 1500.0 * dt;
            f.x += f.vx * dt;
            f.y += f.vy * dt;
            f.y < H as f32 + 120.0
        });

        if self.phase == Phase::Playing {
            self.cur_x += self.cur_dir * self.cur_speed * dt;
            let min_x = 24.0;
            let max_x = W as f32 - 24.0 - self.cur_w;
            if self.cur_x <= min_x {
                self.cur_x = min_x;
                self.cur_dir = 1.0;
            } else if self.cur_x >= max_x {
                self.cur_x = max_x;
                self.cur_dir = -1.0;
            }
        }
    }

    fn draw_slab(&self, c: &mut Canvas, x: f32, y: f32, w: f32, color: Color) {
        let ix = x as i32;
        let iy = y as i32;
        let iw = w as i32;
        if iy > (H as i32) + 40 || iy + (SLAB_H as i32) < -40 || iw <= 0 {
            return;
        }
        // Soft drop shadow beneath slab
        c.round_rect_alpha(Rect::new(ix + 3, iy + 6, ix + iw + 3, iy + SLAB_H as i32 + 4), 6.0, INK, 0.12);
        // Front face
        let body = Rect::new(ix, iy, ix + iw, iy + SLAB_H as i32);
        c.round_rect(body, 6.0, color);
        // Crisp lit architectural top bevel
        let top_face = Rect::new(ix, iy, ix + iw, iy + BEVEL_H as i32);
        c.round_rect(top_face, 5.0, mix(color, CARD_WHITE, 0.24));
        // Subtle dark base lip
        let bot_lip = Rect::new(ix + 1, iy + SLAB_H as i32 - 5, ix + iw - 1, iy + SLAB_H as i32);
        c.fill(bot_lip, mix(color, INK, 0.22));
    }

    fn draw(&self, c: &mut Canvas, f: &Fonts) {
        let (sky, dark) = sky_color(self.score() as f32);
        c.fill(c.bounds(), sky);

        let fg = if dark { INK_LIGHT } else { INK };
        let sub = if dark { rgb(156, 164, 188) } else { MUTED };

        // Subtle architectural elevation grid lines every 5 floors
        let grid_col = if dark { rgb(40, 46, 68) } else { rgb(232, 230, 222) };
        let first_mark = ((self.cam_y / SLAB_H) as usize / 5) * 5;
        for m in (first_mark..first_mark + 35).step_by(5) {
            if m == 0 {
                continue;
            }
            let y = self.floor_screen_y(m) as i32;
            if y > 150 && y < H as i32 - 60 {
                c.fill(Rect::new(28, y, W as i32 - 28, y + 1), grid_col);
                let lbl = format!("{m:02}F");
                f.bold(15.0).draw(c, &lbl, 32, y - 6, sub);
            }
        }

        // Foundation pedestal beneath floor 0
        let base_y = self.floor_screen_y(0) as i32 + SLAB_H as i32;
        if base_y < H as i32 {
            let bx = ((W as f32 - INIT_W) * 0.5) as i32;
            c.fill(Rect::new(bx, base_y, bx + INIT_W as i32, H as i32), rgb(44, 46, 54));
        }

        // Stacked tower slabs
        for s in &self.slabs {
            let sy = self.floor_screen_y(s.floor);
            self.draw_slab(c, s.x, sy, s.w, s.color);
        }

        // Active sliding slab
        if self.phase == Phase::Playing {
            let next_floor = self.slabs.len();
            let sy = self.floor_screen_y(next_floor);
            self.draw_slab(c, self.cur_x, sy, self.cur_w, slab_color(next_floor));
        }

        // Falling sliced chunks
        for fl in &self.falling {
            self.draw_slab(c, fl.x, fl.y, fl.w, fl.color);
        }

        // Perfect-drop expanding rings
        for fl in &self.flashes {
            let pad = (fl.t * 36.0) as i32;
            let r = Rect::new(fl.x as i32 - pad, fl.y as i32 - pad / 2, (fl.x + fl.w) as i32 + pad, (fl.y + SLAB_H) as i32 + pad / 2);
            let alpha = (1.0 - fl.t) * 0.65;
            c.round_rect_alpha(r, 10.0, CARD_WHITE, alpha);
        }

        // Top HUD bar (below y = 72 system band)
        let home_r = Rect::new(24, 86, 152, 134);
        let pbg = if dark { rgb(36, 42, 62) } else { CARD_WHITE };
        let pbd = if dark { rgb(62, 72, 102) } else { CARD_BORDER };
        c.round_rect(home_r, 24.0, pbd);
        c.round_rect(home_r.inset(1), 23.0, pbg);
        f.bold(21.0).centered(c, "‹ Home", home_r.x0, home_r.x1, home_r.y0 + 31, fg);

        let best_s = format!("BEST {}", self.best);
        let br = Rect::new(548, 86, 696, 134);
        c.round_rect(br, 24.0, pbd);
        c.round_rect(br.inset(1), 23.0, pbg);
        f.bold(19.0).centered(c, &best_s, br.x0, br.x1, br.y0 + 31, sub);

        // Giant Swiss editorial score counter
        let sc = format!("{}", self.score());
        f.bold(108.0).centered(c, &sc, 40, W as i32 - 40, 272, fg);

        // Combo banner
        if self.combo_timer > 0.0 {
            f.bold(24.0).centered(c, &self.combo_text, 40, W as i32 - 40, 316, COBALT);
        }

        // Ready / Game Over overlay card
        if self.phase == Phase::Ready {
            let card = Rect::new(108, 610, W as i32 - 108, 860);
            c.round_rect(card, 32.0, CARD_BORDER);
            c.round_rect(card.inset(1), 31.0, CARD_WHITE);
            f.bold(44.0).centered(c, "STACK", card.x0, card.x1, card.y0 + 96, INK);
            f.regular(22.0).centered(c, "Tap on the beat to build your tower", card.x0, card.x1, card.y0 + 144, MUTED);
            let btn = Rect::new(card.x0 + 60, card.y1 - 92, card.x1 - 60, card.y1 - 28);
            c.round_rect(btn, 22.0, COBALT);
            f.bold(23.0).centered(c, "TAP TO START", btn.x0, btn.x1, btn.y0 + 40, CARD_WHITE);
        } else if self.phase == Phase::Over {
            let card = Rect::new(108, 600, W as i32 - 108, 890);
            c.round_rect(card, 32.0, CARD_BORDER);
            c.round_rect(card.inset(1), 31.0, CARD_WHITE);
            f.bold(38.0).centered(c, "TOWER COMPLETE", card.x0, card.x1, card.y0 + 84, INK);
            let summary = format!("{} Floors  ·  Best {}", self.score(), self.best);
            f.regular(24.0).centered(c, &summary, card.x0, card.x1, card.y0 + 140, MUTED);
            let btn = Rect::new(card.x0 + 60, card.y1 - 96, card.x1 - 60, card.y1 - 30);
            c.round_rect(btn, 22.0, COBALT);
            f.bold(23.0).centered(c, "PLAY AGAIN", btn.x0, btn.x1, btn.y0 + 41, CARD_WHITE);
        }
    }
}

fn main() {
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Fonts::load();
    let mut c = screen.canvas();
    let mut game = Game::new();
    let mut focused = true;
    let mut last = Instant::now();

    game.draw(&mut c, &fonts);
    screen.show_all(&c);

    loop {
        while let Ok(e) = events.try_recv() {
            if e.focus_gained() {
                focused = true;
                last = Instant::now();
            } else if e.kind == LIFECYCLE && e.value == FOCUS_LOST {
                focused = false;
            } else if e.kind == TOUCH_DOWN {
                if Rect::new(16, 76, 160, 144).contains(e.x, e.y) {
                    violet::home();
                    continue;
                }
                match game.phase {
                    Phase::Ready | Phase::Over => game.reset(),
                    Phase::Playing => game.drop_slab(),
                }
            }
        }

        if !focused {
            std::thread::sleep(Duration::from_millis(60));
            last = Instant::now();
            continue;
        }

        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32().clamp(0.001, 0.033);
        last = now;

        game.step(dt);
        game.draw(&mut c, &fonts);
        screen.show_all(&c);

        std::thread::sleep(Duration::from_millis(12));
    }
}
