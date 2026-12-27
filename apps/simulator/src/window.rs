//! Window, input and the frame loop.

use crate::{
    game::{Game, View},
    input::{Gamepad, Keyboard},
};
use omnitransit_render::{Quality, Renderer, hud::Hud};
use std::{error::Error, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};

pub async fn device(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError> {
    // Ask only for what old integrated graphics can do.
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        })
        .await
}

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    hud: Hud,
}

struct App {
    quality: Quality,
    scale: Option<f32>,
    game: Game,
    gpu: Option<Gpu>,
    keyboard: Keyboard,
    gamepad: Gamepad,
    looking: bool,
    /// Mouse position as -1..=1 across and up, while it is over the window.
    mouse: Option<[f32; 2]>,
    last_frame: Instant,
    frames: u32,
    fps: f32,
    title_time: Instant,
    error: Option<Box<dyn Error>>,
}

pub fn run(quality: Quality, scale: Option<f32>, game: Game) -> Result<(), Box<dyn Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        quality,
        scale,
        game,
        gpu: None,
        keyboard: Keyboard::default(),
        gamepad: Gamepad::new(),
        looking: false,
        mouse: None,
        last_frame: Instant::now(),
        frames: 0,
        fps: 0.0,
        title_time: Instant::now(),
        error: None,
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

impl App {
    fn start(&self, event_loop: &ActiveEventLoop) -> Result<Gpu, Box<dyn Error>> {
        let attributes = Window::default_attributes()
            .with_title("OmniTransit")
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        println!("Graphics: {}", adapter.get_info().name);
        let (device, queue) = pollster::block_on(device(&adapter))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("this graphics card cannot draw to the window")?;
        let capabilities = surface.get_capabilities(&adapter);
        // The shader writes linear colour, so the view must convert to sRGB.
        let srgb = config.format.add_srgb_suffix();
        if capabilities.formats.contains(&srgb) {
            config.format = srgb;
        } else {
            config.view_formats.push(srgb);
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let mut renderer = Renderer::new(&device, &queue, srgb, self.quality, &self.game.scene);
        renderer.set_scale(self.scale);
        let hud = Hud::new(&device, srgb);
        Ok(Gpu {
            hud,
            window,
            surface,
            device,
            queue,
            config,
            renderer,
        })
    }

    fn update(&mut self) {
        let now = Instant::now();
        // Capped so that a stall does not throw the camera far away.
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let input = self.keyboard.read().merge(self.gamepad.read());
        self.game.update(input, dt);
        self.keyboard.clear_presses();
        let mouse = self.mouse.filter(|_| !self.looking);
        self.game.point_at(mouse, self.aspect());
    }

    fn aspect(&self) -> f32 {
        self.gpu.as_ref().map_or(16.0 / 9.0, |gpu| {
            gpu.config.width as f32 / gpu.config.height.max(1) as f32
        })
    }

    fn click(&mut self) {
        if let Some(action) = self.mouse.and_then(|at| self.game.pick(at, self.aspect())) {
            self.game.operate(action);
        }
    }

    fn draw(&mut self) {
        self.update();
        let Some(gpu) = &mut self.gpu else { return };
        if gpu.window.inner_size().width == 0 || gpu.window.inner_size().height == 0 {
            return;
        }
        let frame = match gpu.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                gpu.surface.configure(&gpu.device, &gpu.config);
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(gpu.config.format.add_srgb_suffix()),
            ..Default::default()
        });
        gpu.renderer.render(
            &gpu.device,
            &gpu.queue,
            &view,
            gpu.config.width,
            gpu.config.height,
            &self.game.camera(),
            &self.game.scene,
        );
        gpu.hud.draw(
            &gpu.device,
            &gpu.queue,
            &view,
            (gpu.config.width, gpu.config.height),
            &self.game.panels(),
        );
        gpu.queue.present(frame);

        // Until there is an on-screen dashboard, the title bar is the HUD.
        gpu.window
            .set_title(&format!("{} | {:.0} fps", self.game.status(), self.fps));

        self.frames += 1;
        let elapsed = self.title_time.elapsed().as_secs_f32();
        if elapsed >= 1.0 {
            self.fps = self.frames as f32 / elapsed;
            self.frames = 0;
            self.title_time = Instant::now();
        }
    }

    fn set_looking(&mut self, looking: bool) {
        self.looking = looking;
        if let Some(gpu) = &self.gpu {
            let mode = if looking {
                CursorGrabMode::Confined
            } else {
                CursorGrabMode::None
            };
            // Not every platform supports confining; looking still works.
            let _ = gpu.window.set_cursor_grab(mode);
            gpu.window.set_cursor_visible(!looking);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }
        match self.start(event_loop) {
            Ok(gpu) => self.gpu = Some(gpu),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu
                    && size.width > 0
                    && size.height > 0
                {
                    gpu.config.width = size.width;
                    gpu.config.height = size.height;
                    gpu.surface.configure(&gpu.device, &gpu.config);
                }
            }
            WindowEvent::Focused(false) => {
                self.keyboard.release_all();
                self.set_looking(false);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if code == KeyCode::Escape {
                        event_loop.exit();
                    } else {
                        self.keyboard
                            .set(code, event.state == ElementState::Pressed, event.repeat);
                    }
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            } => self.set_looking(state == ElementState::Pressed),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.click(),
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(gpu) = &self.gpu {
                    let size = gpu.window.inner_size();
                    self.mouse = Some([
                        (position.x / f64::from(size.width.max(1)) * 2.0 - 1.0) as f32,
                        (1.0 - position.y / f64::from(size.height.max(1)) * 2.0) as f32,
                    ]);
                }
            }
            WindowEvent::CursorLeft { .. } => self.mouse = None,
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event
            && self.looking
        {
            let scale = if self.game.view == View::Free {
                0.003
            } else {
                0.004
            };
            self.game.look(x as f32 * scale, y as f32 * -scale);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}
