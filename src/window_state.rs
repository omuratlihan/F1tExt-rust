//! Render eligibility and pacing are independent of client and save timers.
use imgui_winit_support::{HiDpiMode, WinitPlatform};
use std::{
    num::NonZeroU32,
    time::{Duration, Instant},
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::ControlFlow,
    window::Window,
};

pub fn drawable(
    size: PhysicalSize<u32>,
    minimized: Option<bool>,
    visible: Option<bool>,
) -> Option<(NonZeroU32, NonZeroU32)> {
    if minimized == Some(true) || visible == Some(false) {
        return None;
    }
    Some((NonZeroU32::new(size.width)?, NonZeroU32::new(size.height)?))
}

pub fn render_deadline(
    last: Instant,
    continuous: bool,
    caret: bool,
    draft: Option<Instant>,
) -> Option<Instant> {
    if continuous {
        return Some(last + Duration::from_micros(16_667));
    }
    let tick = last + Duration::from_millis(125);
    // Draw the final zero once, even if the model retains the expired timer.
    match draft {
        Some(end) if end > last => Some(tick.min(end)),
        _ if caret => Some(tick),
        _ => None,
    }
}

pub fn schedule(
    now: Instant,
    render: Option<Instant>,
    can_draw: impl FnOnce() -> bool,
    background: [Option<Instant>; 4],
) -> (bool, ControlFlow) {
    // A due redraw posts a window event. Waiting on its old deadline as
    // well would make the Windows message pump return immediately.
    let render = render.filter(|_| can_draw());
    let redraw = render.is_some_and(|due| due <= now);
    let next = background
        .into_iter()
        .flatten()
        .chain(render.filter(|_| !redraw))
        .min();
    (
        redraw,
        next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
    )
}

pub fn logical_size(size: PhysicalSize<u32>, scale: f64) -> [f32; 2] {
    size.to_logical::<f32>(scale).into()
}

pub fn saved_size(size: PhysicalSize<u32>, scale: f64) -> [u32; 2] {
    size.to_logical::<u32>(scale).into()
}

fn logical_pointer(position: PhysicalPosition<f64>, scale: f64) -> [f32; 2] {
    position.to_logical::<f32>(scale).into()
}

fn effective_scale(value: f64, previous: f64) -> f64 {
    if value > 0. && (value as f32).is_normal() {
        value
    } else {
        previous
    }
}

pub fn attach(
    platform: &mut WinitPlatform,
    io: &mut imgui::Io,
    window: &Window,
    scale: f64,
    cursor: Option<PhysicalPosition<f64>>,
) {
    let scale = effective_scale(scale, platform.hidpi_factor());
    // Reattach on each DPI change. Locked makes the backend use exactly this
    // factor for CursorMoved without also rescaling the old logical position.
    platform.attach_window(io, window, HiDpiMode::Locked(scale));
    io.display_size = logical_size(window.inner_size(), scale);
    if let Some(position) = cursor {
        // Windows may suppress a duplicate mouse move at the same pixel.
        io.add_mouse_pos_event(logical_pointer(position, scale));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::LogicalSize;

    #[test]
    fn expired_frames_wait_for_paint_and_plain_idle_needs_no_surface_query() {
        let last = Instant::now();
        let next = last + Duration::from_micros(16_667);
        let frame = render_deadline(last, true, false, None);
        assert_eq!(frame, Some(next));
        assert_eq!(
            schedule(last, frame, || true, [None; 4]),
            (false, ControlFlow::WaitUntil(next))
        );
        for now in [next, next + Duration::from_secs(30)] {
            assert_eq!(
                schedule(now, frame, || true, [None; 4]),
                (true, ControlFlow::Wait)
            );
        }
        let idle = render_deadline(last, false, false, None);
        assert_eq!(
            schedule(next, idle, || panic!("idle"), [None; 4]),
            (false, ControlFlow::Wait)
        );
    }

    #[test]
    fn invalid_surfaces_drop_frame_deadlines_but_keep_the_earliest_background_work() {
        let last = Instant::now();
        let now = last + Duration::from_secs(1);
        let next = now + Duration::from_millis(250);
        let later = now + Duration::from_millis(500);
        for (w, h, minimized, visible) in [
            (0, 560, false, true),
            (765, 0, false, true),
            (0, 0, true, true),
            (765, 560, true, true),
            (765, 560, false, false),
        ] {
            let available =
                || drawable(PhysicalSize::new(w, h), Some(minimized), Some(visible)).is_some();
            for frame in [
                render_deadline(last, true, false, None),
                render_deadline(last, false, true, None),
                Some(later),
            ] {
                assert_eq!(
                    schedule(now, frame, available, [None; 4]),
                    (false, ControlFlow::Wait)
                );
                for i in 0..4 {
                    let mut timers = [Some(later); 4];
                    timers[i] = Some(next);
                    assert_eq!(
                        schedule(now, frame, available, timers),
                        (false, ControlFlow::WaitUntil(next))
                    );
                }
            }
        }
        let restored = drawable(PhysicalSize::new(982, 653), Some(false), Some(true));
        let (w, h) = restored.unwrap();
        assert_eq!((w.get(), h.get()), (982, 653));
        assert_eq!(
            schedule(
                now,
                Some(last),
                || restored.is_some(),
                [None, Some(next), None, None]
            ),
            (true, ControlFlow::WaitUntil(next))
        );
    }

    #[test]
    fn draft_expiry_draws_zero_once_without_stopping_caret_or_continuous_frames() {
        let last = Instant::now();
        let end = last + Duration::from_millis(170);
        let tick = Duration::from_millis(125);
        let timer = |t| render_deadline(t, false, false, Some(end));
        assert_eq!(timer(last), Some(last + tick));
        assert_eq!(timer(last + tick), Some(end));
        assert_eq!(timer(end), None);
        assert_eq!(timer(end + tick), None);
        assert_eq!(
            render_deadline(end, false, true, Some(end)),
            Some(end + tick)
        );
        assert_eq!(
            render_deadline(end, true, false, Some(end)),
            Some(end + Duration::from_micros(16_667))
        );
    }

    #[test]
    fn repeated_scales_round_trip_saved_geometry_and_reproject_the_physical_pointer() {
        let mut saved = [785, 522];
        let pixel = PhysicalPosition::new(600., 450.);
        for scale in [1., 1.25, 1.5, 2., 1.25, 1.] {
            let physical = LogicalSize::<u32>::from(saved).to_physical::<u32>(scale);
            saved = saved_size(physical, scale);
            assert_eq!(saved, [785, 522]);
            let logical = logical_size(physical, scale);
            assert_eq!(
                LogicalSize::<f32>::from(logical).to_physical::<u32>(scale),
                physical
            );
            let pos = logical_pointer(pixel, scale);
            assert_eq!(pos, [600. / scale as f32, 450. / scale as f32]);
        }
        for invalid in [
            0.,
            -1.,
            f64::NAN,
            f64::INFINITY,
            f64::MAX,
            f64::MIN_POSITIVE,
        ] {
            assert_eq!(effective_scale(invalid, 1.25), 1.25);
        }
    }
}
