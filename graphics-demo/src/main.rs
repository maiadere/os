#![no_std]
#![no_main]

use talc::{source::Claim, *};

const HEAP_SIZE: usize = 0x200000;

#[global_allocator]
static TALC: TalcLock<spinning_top::RawSpinlock, Claim> = TalcLock::new(unsafe {
    static mut INITIAL_HEAP: [u8; min_first_heap_size::<DefaultBinning>() + HEAP_SIZE] =
        [0; min_first_heap_size::<DefaultBinning>() + HEAP_SIZE];

    Claim::array(&raw mut INITIAL_HEAP)
});

use gcapi::{Framebuffer, FramebufferBuffer};

use euc::{
    DepthStrategy, Pipeline, Target,
    buffer::Buffer2d,
    rasterizer::{self, BackfaceCullingDisabled, Triangles},
};

use vek::*;

struct Cube<'a> {
    mvp: Mat4<f32>,
    positions: &'a [Vec4<f32>],
}

impl<'a> Pipeline for Cube<'a> {
    type Vertex = (usize, Rgba<f32>);
    type VsOut = Rgba<f32>;
    type Pixel = u32;

    #[inline(always)]
    fn vert(&self, (index, color): &Self::Vertex) -> ([f32; 4], Self::VsOut) {
        ((self.mvp * self.positions[*index]).into_array(), *color)
    }

    #[inline(always)]
    fn frag(&self, color: &Self::VsOut) -> Self::Pixel {
        u32::from_le_bytes(color.map(|e| (e * 255.0) as u8).into_array())
    }
}

const RENDER_WIDTH: usize = 512;
const RENDER_HEIGHT: usize = 300;

const BTN_UP: u32 = 0;
const BTN_LEFT: u32 = 1;
const BTN_DOWN: u32 = 2;
const BTN_RIGHT: u32 = 3;
const BTN_EXIT: u32 = 25;

const ROTATION_SPEED: f32 = 1.0;

struct App {
    fb: Framebuffer,
    back: FramebufferBuffer,
    color: Buffer2d<u32>,
    depth: Buffer2d<f32>,
    angle: Vec3<f32>,
}

impl App {
    fn new() -> Self {
        let fb = gcapi::get_framebuffer().expect("framebuffer");
        assert_eq!(fb.depth, 32, "unsupported color depth");
        gcapi::print(heapless::format!(1000; "{:?}\n", fb).unwrap().as_str());

        Self {
            fb,
            back: FramebufferBuffer::Top,
            color: Buffer2d::new([RENDER_WIDTH, RENDER_HEIGHT], 0),
            depth: Buffer2d::new([RENDER_WIDTH, RENDER_HEIGHT], 1.0),
            angle: Vec3::new(0.5, 0.5, 0.0),
        }
    }

    fn update(&mut self, dt: f32) {
        let buttons = gcapi::read_buttons();

        if buttons & (1u64 << BTN_UP) != 0 {
            self.angle.x += ROTATION_SPEED * dt;
        }
        if buttons & (1u64 << BTN_DOWN) != 0 {
            self.angle.x -= ROTATION_SPEED * dt;
        }
        if buttons & (1u64 << BTN_LEFT) != 0 {
            self.angle.y += ROTATION_SPEED * dt;
        }
        if buttons & (1u64 << BTN_RIGHT) != 0 {
            self.angle.y -= ROTATION_SPEED * dt;
        }
        if buttons & (1u64 << BTN_EXIT) != 0 {
            gcapi::exit();
        }
    }

    fn render(&mut self) {
        let (w, h) = (RENDER_WIDTH as f32, RENDER_HEIGHT as f32);

        let mvp = Mat4::perspective_fov_rh_no(1.0, w, h, 0.01, 100.0)
            * Mat4::translation_3d(Vec3::new(0.0, 0.0, -2.0))
            * Mat4::<f32>::scaling_3d(0.5)
            * Mat4::rotation_x(self.angle.x)
            * Mat4::rotation_y(self.angle.y)
            * Mat4::rotation_z(self.angle.z);

        self.color.clear(0);
        self.depth.clear(1.0);

        // based on spinning_cube example
        Cube {
            mvp,
            positions: &[
                Vec4::new(-1.0, -1.0, -1.0, 1.0),
                Vec4::new(-1.0, -1.0, 1.0, 1.0),
                Vec4::new(-1.0, 1.0, -1.0, 1.0),
                Vec4::new(-1.0, 1.0, 1.0, 1.0),
                Vec4::new(1.0, -1.0, -1.0, 1.0),
                Vec4::new(1.0, -1.0, 1.0, 1.0),
                Vec4::new(1.0, 1.0, -1.0, 1.0),
                Vec4::new(1.0, 1.0, 1.0, 1.0),
            ],
        }
        .draw::<rasterizer::Triangles<_, rasterizer::BackfaceCullingEnabled>, _>(
            &[
                // -x
                (0, Rgba::red()),
                (3, Rgba::red()),
                (2, Rgba::red()),
                (0, Rgba::red()),
                (1, Rgba::red()),
                (3, Rgba::red()),
                // +x
                (7, Rgba::red()),
                (4, Rgba::red()),
                (6, Rgba::red()),
                (5, Rgba::red()),
                (4, Rgba::red()),
                (7, Rgba::red()),
                // -y
                (5, Rgba::green()),
                (0, Rgba::green()),
                (4, Rgba::green()),
                (1, Rgba::green()),
                (0, Rgba::green()),
                (5, Rgba::green()),
                // +y
                (2, Rgba::green()),
                (7, Rgba::green()),
                (6, Rgba::green()),
                (2, Rgba::green()),
                (3, Rgba::green()),
                (7, Rgba::green()),
                // -z
                (0, Rgba::blue()),
                (6, Rgba::blue()),
                (4, Rgba::blue()),
                (0, Rgba::blue()),
                (2, Rgba::blue()),
                (6, Rgba::blue()),
                // +z
                (7, Rgba::blue()),
                (1, Rgba::blue()),
                (5, Rgba::blue()),
                (3, Rgba::blue()),
                (1, Rgba::blue()),
                (7, Rgba::blue()),
            ],
            &mut self.color,
            Some(&mut self.depth),
        );

        self.present();
    }

    fn present(&mut self) {
        let fb_addr = match self.back {
            FramebufferBuffer::Top => self.fb.buf0,
            FramebufferBuffer::Bottom => self.fb.buf1,
        };

        for y in 0..self.fb.height {
            for x in 0..self.fb.width {
                let offset = y * self.fb.pitch + x * (self.fb.depth / 8);
                let p = core::ptr::with_exposed_provenance_mut((fb_addr + offset) as usize);
                let buf_x = x as usize * RENDER_WIDTH / self.fb.width as usize;
                let buf_y = y as usize * RENDER_HEIGHT / self.fb.height as usize;
                unsafe {
                    *p = match (self.fb.order, self.color.get([buf_x, buf_y])) {
                        (0, color) => color.swap_bytes().rotate_right(8),
                        (1, color) => color,
                        _ => panic!("unsupported pixel order"),
                    };
                }
            }
        }

        gcapi::show_buffer(self.back);
        self.back.swap();
    }
}

#[unsafe(no_mangle)]
fn main() {
    let mut app = App::new();
    let mut last = gcapi::get_time() as f32 / 1_000_000.0;
    let mut frames = 0usize;
    let mut fps_timer = last;

    loop {
        let mut now = gcapi::get_time() as f32 / 1_000_000.0;
        let dt = now - last;
        last = now;
        frames += 1;

        if now - fps_timer >= 1.0 {
            if let Ok(s) = heapless::format!(64; "fps: {}\n", frames) {
                gcapi::print(s.as_str());
            }
            frames = 0;
            fps_timer = now;
        }

        app.update(dt);
        app.render();
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    if let Ok(s) = heapless::format!(1024; "panic: {}\n", info) {
        gcapi::print(s.as_str());
    } else {
        gcapi::print("app panicked\n");
    }
    gcapi::exit()
}
