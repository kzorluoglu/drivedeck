//! What ends up on screen: the visible app, cropped to its rectangle, on top of the shell.

use std::sync::Mutex;
use std::time::Duration;

use smithay::{
    backend::renderer::{
        element::{
            memory::MemoryRenderBufferRenderElement,
            surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement},
            utils::CropRenderElement,
            AsRenderElements, Kind,
        },
        ImportAll, ImportMem, Renderer,
    },
    desktop::utils::send_frames_surface_tree,
    input::pointer::{CursorImageAttributes, CursorImageStatus},
    reexports::wayland_server::Resource,
    utils::Scale,
    wayland::compositor::with_states,
};

use super::state::DriveDeck;

pub const CLEAR_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

smithay::backend::renderer::element::render_elements! {
    pub OutputElement<R> where R: ImportAll + ImportMem;
    Surface=WaylandSurfaceRenderElement<R>,
    Cropped=CropRenderElement<WaylandSurfaceRenderElement<R>>,
    Memory=MemoryRenderBufferRenderElement<R>,
}

/// Render elements front to back.
pub fn elements<R>(state: &DriveDeck, renderer: &mut R) -> Vec<OutputElement<R>>
where
    R: Renderer + ImportAll + ImportMem,
    R::TextureId: Send + Clone + 'static,
{
    let scale = Scale::from(1.0);
    let mut out = Vec::new();

    // The pointer is on top of everything.
    if state.cursor_visible {
        let pos = state.pointer_location;
        match &state.cursor_status {
            CursorImageStatus::Hidden => {}
            CursorImageStatus::Surface(surface) if surface.is_alive() => {
                let hotspot = with_states(surface, |s| {
                    s.data_map
                        .get::<Mutex<CursorImageAttributes>>()
                        .map(|a| a.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                let at = (pos - hotspot.to_f64()).to_physical(1.0).to_i32_round();
                out.extend(
                    render_elements_from_surface_tree(renderer, surface, at, scale, 1.0, Kind::Cursor)
                        .into_iter()
                        .map(OutputElement::Surface),
                );
            }
            _ => {
                if let Ok(arrow) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    pos.to_physical(1.0),
                    &state.cursor_arrow,
                    None,
                    None,
                    None,
                    Kind::Cursor,
                ) {
                    out.push(OutputElement::Memory(arrow));
                }
            }
        }
    }

    if let Some((_, app)) = state.visible_app() {
        if let Some(window) = &app.window {
            if let Some(loc) = state.space.element_location(window) {
                let at = (loc - window.geometry().loc).to_physical(1);
                // Whatever the app draws outside its rectangle is cut off, buffers that are too big too.
                let crop = app.rect.to_physical(1);
                for element in window.render_elements::<WaylandSurfaceRenderElement<R>>(renderer, at, scale, 1.0) {
                    if let Some(cropped) = CropRenderElement::from_element(element, scale, crop) {
                        out.push(OutputElement::Cropped(cropped));
                    }
                }
            }
        }
    }

    if let Some(window) = &state.shell_window {
        if let Some(loc) = state.space.element_location(window) {
            let at = (loc - window.geometry().loc).to_physical(1);
            out.extend(
                window
                    .render_elements::<WaylandSurfaceRenderElement<R>>(renderer, at, scale, 1.0)
                    .into_iter()
                    .map(OutputElement::Surface),
            );
        }
    }
    out
}

/// Clients draw at most this often, whatever the screen says (QEMU reports 100 Hz). Every frame a
/// client draws for nothing costs CPU, in the car the screen runs at 60 Hz anyway.
const MIN_FRAME_INTERVAL: Duration = Duration::from_micros(16_400);

/// Frame callbacks for everything on screen, hidden apps get none and pause.
pub fn frame_done(state: &mut DriveDeck) {
    if state.frame_done_pending {
        return;
    }
    if let Some(last) = state.last_frame_done {
        let elapsed = last.elapsed();
        if elapsed < MIN_FRAME_INTERVAL {
            state.frame_done_pending = true;
            let _ = state.loop_handle.insert_source(
                smithay::reexports::calloop::timer::Timer::from_duration(MIN_FRAME_INTERVAL - elapsed),
                |_, _, state| {
                    state.frame_done_pending = false;
                    frame_done(state);
                    smithay::reexports::calloop::timer::TimeoutAction::Drop
                },
            );
            return;
        }
    }
    state.last_frame_done = Some(std::time::Instant::now());
    let Some(output) = state.output.clone() else { return };
    let time = state.start_time.elapsed();
    for window in state.space.elements() {
        window.send_frame(&output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
    }
    if let CursorImageStatus::Surface(surface) = &state.cursor_status {
        send_frames_surface_tree(surface, &output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
    }
}
