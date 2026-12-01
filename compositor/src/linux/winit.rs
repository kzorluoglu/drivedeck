//! Nested backend: the compositor runs as a window inside another Wayland or X11 session. Only for
//! development on a Linux desktop.

use smithay::{
    backend::{
        renderer::{damage::OutputDamageTracker, gles::GlesRenderer, ImportDma},
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::calloop::EventLoop,
    utils::{Rectangle, Transform},
    wayland::dmabuf::DmabufState,
};

use super::render;
use super::state::{Backend, DriveDeck};

pub struct WinitData {
    pub backend: WinitGraphicsBackend<GlesRenderer>,
    damage_tracker: OutputDamageTracker,
}

pub fn init(event_loop: &mut EventLoop<'static, DriveDeck>, state: &mut DriveDeck) -> Result<(), Box<dyn std::error::Error>> {
    let (mut backend, winit) = winit::init::<GlesRenderer>()?;
    let mode = Mode { size: backend.window_size(), refresh: 60_000 };
    let output = Output::new(
        "winit".into(),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "DriveDeck".into(), model: "Nested".into() },
    );
    let _global = output.create_global::<DriveDeck>(&state.display_handle);
    output.change_current_state(Some(mode), Some(Transform::Flipped180), None, Some((0, 0).into()));
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));

    let formats = backend.renderer().dmabuf_formats();
    let mut dmabuf_state = DmabufState::new();
    let global = dmabuf_state.create_global::<DriveDeck>(&state.display_handle, formats);
    state.dmabuf = Some((dmabuf_state, global));

    let damage_tracker = OutputDamageTracker::from_output(&output);
    state.output = Some(output.clone());
    state.backend = Backend::Winit(WinitData { backend, damage_tracker });

    event_loop.handle().insert_source(winit, move |event, _, state| match event {
        WinitEvent::Resized { size, .. } => {
            output.change_current_state(Some(Mode { size, refresh: 60_000 }), None, None, None);
            state.place_shell();
        }
        WinitEvent::Input(event) => state.process_input_event(event),
        WinitEvent::Redraw => redraw(state),
        WinitEvent::CloseRequested => state.loop_signal.stop(),
        _ => {}
    })?;
    Ok(())
}

fn redraw(state: &mut DriveDeck) {
    let Backend::Winit(mut data) = std::mem::replace(&mut state.backend, Backend::None) else { return };
    let size = data.backend.window_size();
    let rendered = match data.backend.bind() {
        Ok((renderer, mut framebuffer)) => {
            let elements = render::elements(state, renderer);
            if let Err(e) = data.damage_tracker.render_output(renderer, &mut framebuffer, 0, &elements, render::CLEAR_COLOR) {
                tracing::warn!("render failed: {e:?}");
            }
            true
        }
        Err(e) => {
            tracing::warn!("bind failed: {e}");
            false
        }
    };
    if rendered {
        let _ = data.backend.submit(Some(&[Rectangle::from_size(size)]));
    }
    state.backend = Backend::Winit(data);
    render::frame_done(state);
}
