#![no_std]
#![no_main]

use gcapi::{Framebuffer, FramebufferBuffer};
use heapless::{String, Vec};

const BTN_UP: u32 = 0;
const BTN_LEFT: u32 = 1;
const BTN_DOWN: u32 = 2;
const BTN_RIGHT: u32 = 3;
const BTN_RESTART: u32 = 25;

const BLOCK_SIZE: u32 = 20;
const MAX_CELLS: usize = 2048;

const POLL_MS: u64 = 10;
const POLLS_PER_STEP: u32 = 10;

const SHELL_PATH: &str = "/system/shell";

const FONT_ATLAS: &[u8] = include_bytes!("../../kernel/assets/ubuntu_sans_mono");
const CHAR_WIDTH: u32 = 9;
const CHAR_HEIGHT: u32 = 21;
const CHAR_SIZE: usize = (CHAR_WIDTH * CHAR_HEIGHT) as usize;

#[derive(Clone, Copy)]
struct Color {
    r: u8,
    g: u8,
    b: u8,
}

impl Color {
    const BLACK: Color = Color::new(0, 0, 0);
    const RED: Color = Color::new(250, 0, 0);
    const GREEN: Color = Color::new(0, 250, 0);

    const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

struct Canvas {
    fb: Framebuffer,
    buffer: FramebufferBuffer,
}

impl Canvas {
    fn base(&self) -> usize {
        match self.buffer {
            FramebufferBuffer::Top => self.fb.addr.0 as usize,
            FramebufferBuffer::Bottom => self.fb.addr.1 as usize,
        }
    }

    fn pack(&self, c: Color) -> u32 {
        let (r, g, b) = (c.r as u32, c.g as u32, c.b as u32);
        match self.fb.order {
            1 => r | (g << 8) | (b << 16),
            _ => b | (g << 8) | (r << 16),
        }
    }

    fn fill_rect(&self, x: u32, y: u32, w: u32, h: u32, c: Color) {
        let value = self.pack(c);
        let x_end = (x + w).min(self.fb.width);
        let y_end = (y + h).min(self.fb.height);
        let base = self.base();
        for py in y..y_end {
            let row = base + (py * self.fb.pitch) as usize;
            for px in x..x_end {
                let p = core::ptr::with_exposed_provenance_mut::<u32>(row + px as usize * 4);
                unsafe { p.write_volatile(value) };
            }
        }
    }

    fn clear(&self, c: Color) {
        self.fill_rect(0, 0, self.fb.width, self.fb.height, c);
    }

    fn draw_char(&self, x: u32, y: u32, ch: u8) {
        let offset = ch as usize * CHAR_SIZE;
        let Some(glyph) = FONT_ATLAS.get(offset..offset + CHAR_SIZE) else {
            return;
        };
        for (gy, row) in glyph.chunks_exact(CHAR_WIDTH as usize).enumerate() {
            for (gx, &v) in row.iter().enumerate() {
                self.fill_rect(x + gx as u32, y + gy as u32, 1, 1, Color::new(v, v, v));
            }
        }
    }

    fn draw_text(&self, mut x: u32, y: u32, text: &str) {
        for byte in text.bytes() {
            self.draw_char(x, y, byte);
            x += CHAR_WIDTH;
        }
    }

    fn draw_text_centered(&self, y: u32, text: &str) {
        let w = text.len() as u32 * CHAR_WIDTH;
        self.draw_text(self.fb.width.saturating_sub(w) / 2, y, text);
    }

    fn present(&mut self) {
        let _ = gcapi::show_buffer(self.buffer);
        self.buffer.swap();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

impl Dir {
    fn opposite(self) -> Dir {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }
}

type Cell = (i16, i16);

struct SnakeGame {
    cols: i16,
    rows: i16,
    body: Vec<Cell, MAX_CELLS>,
    dir: Dir,
    prev_dir: Dir,
    food: Cell,
    score: u32,
    over: bool,
    rng: u64,
}

impl SnakeGame {
    fn new(cols: i16, rows: i16, seed: u64) -> Self {
        let mut game = Self {
            cols,
            rows,
            body: Vec::new(),
            dir: Dir::Right,
            prev_dir: Dir::Right,
            food: (0, 0),
            score: 0,
            over: false,
            rng: seed | 1,
        };
        let (x, y) = (cols / 4, rows / 3);
        for i in 0..3 {
            let _ = game.body.push((x + 2 - i, y));
        }
        game.place_food();
        game
    }

    fn input(&mut self, d: Dir) {
        if d != self.prev_dir.opposite() {
            self.dir = d;
        }
    }

    fn next_random(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn place_food(&mut self) {
        let cells = self.cols as u64 * self.rows as u64;
        if self.body.len() as u64 >= cells {
            self.over = true;
            return;
        }
        loop {
            let i = self.next_random() % cells;
            let cell = ((i % self.cols as u64) as i16, (i / self.cols as u64) as i16);
            if !self.body.contains(&cell) {
                self.food = cell;
                return;
            }
        }
    }

    fn update(&mut self) {
        if self.over {
            return;
        }

        let mut head = self.body[0];
        match self.dir {
            Dir::Up => head.1 -= 1,
            Dir::Down => head.1 += 1,
            Dir::Left => head.0 -= 1,
            Dir::Right => head.0 += 1,
        }
        self.prev_dir = self.dir;

        let growing = head == self.food;
        let body = if growing {
            &self.body[..]
        } else {
            &self.body[..self.body.len() - 1]
        };
        if head.0 < 0
            || head.0 >= self.cols
            || head.1 < 0
            || head.1 >= self.rows
            || body.contains(&head)
        {
            self.over = true;
            return;
        }

        if growing {
            if self.body.push(head).is_err() {
                self.over = true;
                return;
            }
            self.score += 10;
        }

        self.body.rotate_right(1);
        self.body[0] = head;

        if growing {
            self.place_food();
        }
    }

    fn draw(&self, canvas: &Canvas) {
        canvas.clear(Color::BLACK);

        if !self.over {
            draw_block(canvas, self.food, Color::RED);
            for &p in &self.body {
                draw_block(canvas, p, Color::GREEN);
            }
        }

        let mut score: String<32> = String::new();
        let _ = core::fmt::write(&mut score, format_args!("SCORE: {}", self.score));
        canvas.draw_text_centered(0, &score);

        if self.over {
            let mid = canvas.fb.height / 2;
            canvas.draw_text_centered(mid - 2 * CHAR_HEIGHT, "GAME OVER");
            canvas.draw_text_centered(mid, "RESTART BUTTON - PLAY AGAIN");
            canvas.draw_text_centered(mid + CHAR_HEIGHT, "RIGHT - BACK TO SHELL");
        }
    }
}

fn draw_block(canvas: &Canvas, p: Cell, c: Color) {
    canvas.fill_rect(
        p.0 as u32 * BLOCK_SIZE,
        p.1 as u32 * BLOCK_SIZE,
        BLOCK_SIZE,
        BLOCK_SIZE,
        c,
    );
}

fn delay_ms(ms: u64) {
    let timeout = gcapi::get_time() + ms * 1000;
    while gcapi::get_time() < timeout {}
}

fn held(buttons: u64, pin: u32) -> bool {
    buttons & (1u64 << pin) != 0
}

fn load_shell() {
    gcapi::print("snake: returning to the shell\n");
    if gcapi::load_program_from_path(SHELL_PATH).is_err() {
        gcapi::print("snake: could not load the shell\n");
    }
}

#[unsafe(no_mangle)]
fn main() {
    let Some(fb) = gcapi::get_framebuffer() else {
        gcapi::print("snake: no framebuffer\n");
        return;
    };
    if fb.depth != 32 {
        gcapi::print("snake: only 32 bit colour is supported\n");
        return;
    }

    let mut cols = (fb.width / BLOCK_SIZE) as i16;
    let mut rows = (fb.height / BLOCK_SIZE) as i16;
    while cols as usize * rows as usize > MAX_CELLS {
        if cols > rows { cols -= 1 } else { rows -= 1 }
    }

    let mut canvas = Canvas {
        fb,
        buffer: FramebufferBuffer::Bottom,
    };
    let mut game = SnakeGame::new(cols, rows, gcapi::get_time());

    let mut previous_button = gcapi::read_buttons();
    let mut tick = 0u32;

    loop {
        if tick % POLLS_PER_STEP == 0 {
            game.update();
            game.draw(&canvas);
            canvas.present();
        }
        tick = tick.wrapping_add(1);
        delay_ms(POLL_MS);

        let buttons = gcapi::read_buttons();
        let pressed = buttons & !previous_button;
        previous_button = buttons;

        if game.over {
            if held(pressed, BTN_RESTART) {
                game = SnakeGame::new(cols, rows, gcapi::get_time());
                tick = 0;
            } else if held(pressed, BTN_RIGHT) {
                load_shell();
            }
            continue;
        }

        if held(buttons, BTN_UP) {
            game.input(Dir::Up);
        }
        if held(buttons, BTN_LEFT) {
            game.input(Dir::Left);
        }
        if held(buttons, BTN_DOWN) {
            game.input(Dir::Down);
        }
        if held(buttons, BTN_RIGHT) {
            game.input(Dir::Right);
        }
    }
}

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    gcapi::print("snake panicked\n");
    gcapi::exit()
}
