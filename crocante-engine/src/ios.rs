use std::{
    ffi::{CStr, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use winit::{
    application::ApplicationHandler,
    event::{Touch, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::ios::{ValidOrientations, WindowAttributesExtIOS},
    window::{Window, WindowId},
};

use crate::{
    game::{Game, Progress, STONE, WOOD, WORKBENCH},
    hud::{HudFrame, JOYSTICK_RADIUS, action_hit},
    renderer::{Renderer, Scene},
};

const FRAME_INTERVAL: Duration = Duration::from_nanos(16_666_667);
const REDRAW_ATTEMPTS: u8 = 12;
const CONTROLS_TOP: f32 = 0.27;
const JOYSTICK_DEAD_ZONE: f32 = 0.015;
const LOOK_SENSITIVITY: f32 = 2.6;

struct Joystick {
    id: u64,
    base: [f32; 2],
    thumb: [f32; 2],
    movement: [f32; 2],
}

impl Joystick {
    fn new(id: u64, position: [f32; 2]) -> Self {
        Self {
            id,
            base: position,
            thumb: position,
            movement: [0.0; 2],
        }
    }

    fn update(&mut self, position: [f32; 2], aspect: f32) {
        // Use screen height for both axes so the joystick is circular in pixels.
        let dx = (position[0] - self.base[0]) * aspect;
        let dy = position[1] - self.base[1];
        let distance = dx.hypot(dy);
        let clamp = JOYSTICK_RADIUS / distance.max(JOYSTICK_RADIUS);
        self.thumb = [
            self.base[0] + dx * clamp / aspect,
            self.base[1] + dy * clamp,
        ];
        if distance < JOYSTICK_DEAD_ZONE {
            self.movement = [0.0; 2];
        } else {
            let divisor = distance.max(JOYSTICK_RADIUS);
            self.movement = [dx / divisor, -dy / divisor];
        }
    }
}

struct LookTouch {
    id: u64,
    last: [f32; 2],
}

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    game: Game,
    save_path: Option<PathBuf>,
    save_failed: bool,
    joystick: Option<Joystick>,
    look: Option<LookTouch>,
    last_frame: Option<Instant>,
    next_frame: Option<Instant>,
    redraw_attempts: u8,
    active: bool,
    occluded: bool,
}

impl App {
    fn new(save_path: Option<PathBuf>) -> Self {
        let progress = save_path.as_deref().map(Progress::load).transpose();
        let progress = match progress {
            Ok(progress) => progress.unwrap_or_default(),
            Err(error) => {
                eprintln!("Could not load Rosenblatt progress: {error}");
                Progress::default()
            }
        };
        Self {
            window: None,
            renderer: None,
            game: Game::new(progress),
            save_path,
            save_failed: false,
            joystick: None,
            look: None,
            last_frame: None,
            next_frame: None,
            redraw_attempts: 0,
            active: false,
            occluded: false,
        }
    }

    fn clear_touches(&mut self) {
        self.joystick = None;
        self.look = None;
        self.last_frame = None;
        self.next_frame = None;
        self.redraw_attempts = 0;
    }

    fn redraw(&mut self) {
        self.redraw_attempts = REDRAW_ATTEMPTS;
        self.request_redraw();
    }

    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn handle_touch(&mut self, touch: Touch) {
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let position = [
            (touch.location.x / f64::from(size.width)) as f32,
            (touch.location.y / f64::from(size.height)) as f32,
        ];
        let aspect = size.width as f32 / size.height as f32;
        match touch.phase {
            TouchPhase::Started => {
                if action_hit(position) && self.game.interact() {
                    self.save_progress();
                } else if position[1] >= CONTROLS_TOP {
                    if position[0] < 0.5 && self.joystick.is_none() {
                        self.joystick = Some(Joystick::new(touch.id, position));
                    } else if position[0] >= 0.5 && self.look.is_none() {
                        self.look = Some(LookTouch {
                            id: touch.id,
                            last: position,
                        });
                    }
                }
            }
            TouchPhase::Moved => {
                if let Some(joystick) = &mut self.joystick
                    && joystick.id == touch.id
                {
                    joystick.update(position, aspect);
                }
                if let Some(look) = &mut self.look
                    && look.id == touch.id
                {
                    let dx = (position[0] - look.last[0]) * aspect;
                    let dy = look.last[1] - position[1];
                    look.last = position;
                    self.game.look(dx * LOOK_SENSITIVITY, dy * LOOK_SENSITIVITY);
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self
                    .joystick
                    .as_ref()
                    .is_some_and(|joystick| joystick.id == touch.id)
                {
                    self.joystick = None;
                }
                if self.look.as_ref().is_some_and(|look| look.id == touch.id) {
                    self.look = None;
                }
            }
        }
        self.redraw();
    }

    fn save_progress(&mut self) {
        let Some(path) = &self.save_path else {
            self.save_failed = true;
            return;
        };
        self.save_failed = match self.game.progress.save(path) {
            Ok(()) => false,
            Err(error) => {
                eprintln!("Could not save Rosenblatt progress: {error}");
                true
            }
        };
    }

    fn draw(&mut self) {
        let (Some(renderer), true) = (&mut self.renderer, self.active && !self.occluded) else {
            return;
        };
        let now = Instant::now();
        let elapsed = self.last_frame.replace(now).map_or(0.0, |previous| {
            now.duration_since(previous).as_secs_f32().min(0.05)
        });
        if let Some(joystick) = &self.joystick {
            self.game.walk(joystick.movement, elapsed);
        }

        let progress = self.game.progress;
        let scene = Scene {
            eye: self.game.eye,
            yaw: self.game.yaw,
            pitch: self.game.pitch,
            stone: (!progress.gathered_stone).then_some(STONE),
            stick: (!progress.gathered_wood).then_some(WOOD),
            workbench: WORKBENCH,
            assembled: progress.assembled_axe,
        };
        let hud = HudFrame {
            goal: if self.save_failed {
                "PROGRESS NOT SAVED"
            } else {
                progress.goal()
            },
            inventory: progress.inventory(),
            action: self.game.nearby_action().map(|action| action.label()),
            joystick: self
                .joystick
                .as_ref()
                .map(|joystick| (joystick.base, joystick.thumb)),
        };
        match renderer.render(&scene, &hud) {
            Ok(true) => self.redraw_attempts = 0,
            Ok(false) => {}
            Err(error) => {
                self.redraw_attempts = 0;
                eprintln!("Could not render Rosenblatt: {error}");
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.active = true;
        if self.window.is_none() {
            let attributes = Window::default_attributes()
                .with_title("Rosenblatt")
                .with_valid_orientations(ValidOrientations::Landscape)
                .with_prefers_status_bar_hidden(true);
            let window = match event_loop.create_window(attributes) {
                Ok(window) => Arc::new(window),
                Err(error) => {
                    eprintln!("Could not create the Rosenblatt window: {error}");
                    return;
                }
            };
            match Renderer::new(window.clone()) {
                Ok(renderer) => self.renderer = Some(renderer),
                Err(error) => eprintln!("Could not initialize the Rosenblatt renderer: {error}"),
            }
            self.window = Some(window);
        }
        self.redraw();
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.active = false;
        self.clear_touches();
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(size) => {
                self.clear_touches();
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(size);
                }
                self.redraw();
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                self.clear_touches();
                if !occluded {
                    self.redraw();
                }
            }
            WindowEvent::Focused(false) => self.clear_touches(),
            WindowEvent::Touch(touch) if self.active && !self.occluded => self.handle_touch(touch),
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let moving = self
            .joystick
            .as_ref()
            .is_some_and(|joystick| joystick.movement != [0.0; 2]);
        let needs_frame = self.redraw_attempts > 0;
        if self.active && !self.occluded && (moving || needs_frame) && self.renderer.is_some() {
            let now = Instant::now();
            let deadline = self.next_frame.get_or_insert(now);
            let request_redraw = now >= *deadline;
            if request_redraw {
                *deadline = now + FRAME_INTERVAL;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(*deadline));
            if request_redraw {
                if needs_frame {
                    // UIKit may run a redraw before the Metal layer has its first drawable.
                    self.redraw_attempts -= 1;
                    self.draw();
                } else {
                    self.request_redraw();
                }
            }
        } else {
            self.next_frame = None;
            self.last_frame = None;
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

/// Starts the native iOS app from its Xcode executable on the main thread.
///
/// # Safety
/// `save_directory` must be null or a valid, NUL-terminated directory path until copied.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rosenblatt_main(save_directory: *const c_char) -> ! {
    let save_path = if save_directory.is_null() {
        None
    } else {
        let directory = unsafe { CStr::from_ptr(save_directory) };
        Some(PathBuf::from(OsStr::from_bytes(directory.to_bytes())).join("Crocante/progress.bin"))
    };
    let mut app = App::new(save_path);
    match EventLoop::new().and_then(|event_loop| event_loop.run_app(&mut app)) {
        Ok(()) => eprintln!("The Rosenblatt event loop returned unexpectedly"),
        Err(error) => eprintln!("Could not start the Rosenblatt event loop: {error}"),
    }
    std::process::abort();
}
