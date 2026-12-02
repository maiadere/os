use heapless::{HistoryBuf, Vec};

use crate::driver::{
    uart0,
    videocore::framebuffer::{Color, Framebuffer},
};

use gcapi::FramebufferBuffer;

pub static mut CONSOLE: Console = Console {
    history: HistoryBuf::new(),
};

pub struct Console {
    history: HistoryBuf<u8, MAX_HISTORY>,
}

const FONT_ATLAS: &[u8] = include_bytes!("../assets/ubuntu_sans_mono");
const CHAR_WIDTH: usize = 9;
const CHAR_HEIGHT: usize = 21;
const CHAR_SIZE: usize = CHAR_WIDTH * CHAR_HEIGHT;

const MAX_LINE_CHARS: usize = 128;
const MAX_LINES: usize = 32;
const MAX_HISTORY: usize = 4096;

/// formats a message into a stack buffer of `$max` bytes and writes it to uart0 and the console
/// a message that doesn't fit in the buffer is replaced with a notice instead of vanishing silently
#[macro_export]
macro_rules! log {
    ($max:expr; $($arg:tt)*) => {{
        let console = unsafe { &mut *&raw mut crate::console::CONSOLE };
        match heapless::format!($max; $($arg)*) {
            Ok(b) => {
                crate::driver::uart0::write_str(b.as_str());
                console.write(b.as_bytes());
            }
            Err(_) => {
                const NOTICE: &str =
                    concat!("[log: message longer than ", stringify!($max), " bytes, dropped]\n");
                crate::driver::uart0::write_str(NOTICE);
                console.write(NOTICE.as_bytes());
            }
        }
    }};
}

pub fn render(fb: &Framebuffer, buffer: FramebufferBuffer) {
    let console = unsafe { &mut *&raw mut crate::console::CONSOLE };
    console.render(fb, buffer);
}

impl Console {
    pub fn new() -> Self {
        Self {
            history: HistoryBuf::new(),
        }
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if b == 0x0c {
                self.history.clear();
                continue;
            }
            self.history.write(b);
        }
    }

    pub fn render(&self, fb: &Framebuffer, buffer: FramebufferBuffer) {
        let max_line_chars: usize = fb.virt_res.0 as usize / CHAR_WIDTH;
        let max_lines: usize = fb.virt_res.1 as usize / CHAR_HEIGHT;

        let lines = self.render_lines(max_line_chars, max_lines);

        let _ = fb.fill(Color::new(0.0, 0.0, 0.0), buffer);

        for (row, line) in lines.iter().rev().enumerate() {
            for (col, &c) in line.iter().enumerate() {
                let x = CHAR_WIDTH * col;
                let y = CHAR_HEIGHT * row;
                Self::draw_char(fb, x, y, c, buffer);
            }
        }
    }

    fn draw_char(fb: &Framebuffer, x: usize, y: usize, c: u8, buffer: FramebufferBuffer) {
        let char_offset = c as usize * CHAR_SIZE;
        if char_offset > FONT_ATLAS.len() {
            return;
        }
        let char_pixels = &FONT_ATLAS[char_offset..][..CHAR_SIZE];

        for (pixel_y, row) in char_pixels.chunks_exact(CHAR_WIDTH).enumerate() {
            for (pixel_x, &pixel) in row.iter().enumerate() {
                let x = (pixel_x + x) as u32;
                let y = (pixel_y + y) as u32;
                let p = pixel as f32 / 255.0;
                let color = Color::new(p, p, p);
                let _ = fb.set_pixel(x, y, color, buffer);
            }
        }
    }

    fn render_lines(
        &self,
        max_line_chars: usize,
        max_lines: usize,
    ) -> Vec<Vec<u8, MAX_LINE_CHARS>, MAX_LINES> {
        let max_line_chars = max_line_chars.min(MAX_LINE_CHARS);
        let mut lines: Vec<Vec<u8, MAX_LINE_CHARS>, MAX_LINES> = Vec::new();
        // can't fail, the vec is still empty
        let _ = lines.push(Vec::new());

        let mut history: Vec<u8, MAX_HISTORY> = self.history.oldest_ordered().cloned().collect();

        for raw_line in history.split(|&b| b == b'\n').rev().take(max_lines) {
            for line in raw_line.chunks(max_line_chars).rev() {
                if lines.push(line.iter().copied().collect()).is_err() {
                    return lines;
                }
            }
        }

        lines
    }
}
