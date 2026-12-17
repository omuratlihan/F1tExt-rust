//! Inert offline workload. Only --window-test can construct this fixture.
use crate::Update;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use winit::{
    dpi::PhysicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::Window,
};

#[derive(Default)]
pub struct Fixture {
    pub zero: bool,
    pub scale: Option<f64>,
    measured: Option<Instant>,
    counts: Counts,
    resized: Option<Instant>,
    checked: bool,
    modal: bool,
}

#[derive(Default)]
struct Counts {
    wakes: u64,
    waits: u64,
    expired: u64,
    redraws: u64,
    presents: u64,
    workers: u64,
}

// The stop channel disconnects before joining, including when the loop fails.
pub struct Worker(Option<mpsc::Sender<()>>, Option<thread::JoinHandle<()>>);

impl Worker {
    pub fn start(proxy: EventLoopProxy<Update>) -> Self {
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let mut number = 0u64;
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(100))
            {
                number += 1;
                if proxy
                    .send_event(Update::LocalNotice(format!("Offline update {number}")))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self(Some(tx), Some(handle))
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.0.take();
        if let Some(worker) = self.1.take() {
            let _ = worker.join();
        }
    }
}

impl Fixture {
    pub fn event(
        &mut self,
        event: &Event<Update>,
        window: &Window,
        draft: &mut Option<Instant>,
    ) -> bool {
        match event {
            Event::NewEvents(_) => self.counts.wakes += 1,
            Event::UserEvent(Update::LocalNotice(_)) => self.counts.workers += 1,
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::RedrawRequested => self.counts.redraws += 1,
                WindowEvent::Resized(size) => {
                    self.resized = Some(Instant::now());
                    println!(
                        "resize {size:?} inner={:?} minimized={:?} visible={:?} dpi_scale={}",
                        window.inner_size(),
                        window.is_minimized(),
                        window.is_visible(),
                        window.scale_factor()
                    );
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    let Key::Named(key) = event.logical_key else {
                        return false;
                    };
                    if !event.state.is_pressed() || event.repeat {
                        return matches!(
                            key,
                            NamedKey::F1
                                | NamedKey::F2
                                | NamedKey::F3
                                | NamedKey::F4
                                | NamedKey::F5
                                | NamedKey::F6
                                | NamedKey::F8
                                | NamedKey::F9
                        );
                    }
                    match key {
                        NamedKey::F1 => self.scale = Some(1.0),
                        NamedKey::F2 => self.scale = Some(1.25),
                        NamedKey::F3 => self.scale = Some(1.5),
                        NamedKey::F4 => self.scale = Some(2.0),
                        NamedKey::F5 => {
                            self.zero = !self.zero;
                            println!("simulated_zero={}", self.zero);
                        }
                        NamedKey::F6 => {
                            *draft = Some(Instant::now() + Duration::from_secs(2));
                            println!("simulated_draft_seconds=2");
                        }
                        NamedKey::F8 => {
                            self.counts = Counts::default();
                            self.measured = Some(Instant::now());
                            println!("sampling");
                            return true;
                        }
                        NamedKey::F9 => {
                            if let Some(start) = self.measured.take() {
                                let c = &self.counts;
                                println!(
                                    "sample seconds={:.6} wakes={} waits={} expired={} redraws={} presents={} workers={}",
                                    start.elapsed().as_secs_f64(),
                                    c.wakes,
                                    c.waits,
                                    c.expired,
                                    c.redraws,
                                    c.presents,
                                    c.workers
                                );
                            }
                            return true;
                        }
                        _ => return false,
                    }
                    if let Some(scale) = self.scale {
                        let _ = window.request_inner_size(PhysicalSize::new(
                            (765.0 * scale).round() as u32,
                            (560.0 * scale).round() as u32,
                        ));
                    }
                    window.request_redraw();
                    return true;
                }
                _ => {}
            },
            _ => {}
        }
        false
    }

    pub fn waiting(&mut self, flow: ControlFlow) {
        self.counts.waits += 1;
        if matches!(flow, ControlFlow::WaitUntil(due) if due <= Instant::now()) {
            self.counts.expired += 1;
        }
    }

    pub fn presented(&mut self, io: &imgui::Io) {
        self.counts.presents += 1;
        if let Some(start) = self.resized.take() {
            println!(
                "present after_resize_ms={:.3} logical={:?} framebuffer={:?} workers={}",
                start.elapsed().as_secs_f64() * 1000.,
                io.display_size,
                io.display_framebuffer_scale,
                self.counts.workers
            );
        }
    }

    pub fn draw(&mut self, ui: &imgui::Ui, status: &str) {
        let mut open = false;
        ui.window("Offline window test")
            .position([0., 0.], imgui::Condition::Always)
            .size(ui.io().display_size, imgui::Condition::Always)
            .movable(false)
            .resizable(false)
            .collapsible(false)
            .build(|| {
                ui.set_cursor_pos([30., 50.]);
                ui.text("Window rendering and input");
                ui.set_cursor_pos([30., 85.]);
                ui.text(status);
                ui.set_cursor_pos([590., 400.]);
                if ui.checkbox("Test selection", &mut self.checked) {
                    println!("checked={} pointer={:?}", self.checked, ui.io().mouse_pos);
                }
                ui.set_cursor_pos([590., 450.]);
                open = ui.button_with_size("Test dialog", [130., 32.]);
            });
        self.modal |= open;
        if self.modal
            && let Some(action) = crate::ui::save_failure(ui, "Offline dialog test", open)
        {
            self.modal = false;
            println!(
                "modal_cancel={}",
                matches!(action, crate::CloseAction::Cancel)
            );
        }
    }
}
