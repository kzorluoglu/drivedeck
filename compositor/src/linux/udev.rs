//! The real backend for the car: one GPU, one screen, DRM/KMS for output, libinput for touch, knob
//! and keyboard, libseat for access to the devices without root.

use smithay::{
    backend::{
        allocator::{
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Fourcc,
        },
        drm::{
            compositor::FrameFlags,
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
            DrmDevice, DrmDeviceFd, DrmEvent,
        },
        egl::{EGLContext, EGLDevice, EGLDisplay},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{gles::GlesRenderer, ImportDma},
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{all_gpus, primary_gpu},
    },
    output::{Mode as WlMode, Output, PhysicalProperties, Subpixel},
    reexports::{
        calloop::EventLoop,
        drm::control::{connector, Device as _, ModeTypeFlags},
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::DeviceFd,
    wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState},
};

use super::render;
use super::state::{Backend, DriveDeck};

type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;

pub struct UdevData {
    pub session: LibSeatSession,
    pub renderer: GlesRenderer,
    manager: DrmOutputManager<Allocator, Exporter, (), DrmDeviceFd>,
    output: DrmOutput<Allocator, Exporter, (), DrmDeviceFd>,
    active: bool,
    render_scheduled: bool,
    frame_pending: bool,
    redraw_after_vblank: bool,
}

pub fn init(event_loop: &mut EventLoop<'static, DriveDeck>, state: &mut DriveDeck) -> Result<(), Box<dyn std::error::Error>> {
    let handle = event_loop.handle();
    let (session, notifier) = LibSeatSession::new()?;
    let seat_name = session.seat();

    let path = match primary_gpu(&seat_name)? {
        Some(path) => path,
        None => all_gpus(&seat_name)?.into_iter().next().ok_or("no GPU found")?,
    };
    tracing::info!(?path, "using GPU");
    let fd = session.clone().open(&path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK)?;
    let fd = DrmDeviceFd::new(DeviceFd::from(fd));
    let (drm, drm_notifier) = DrmDevice::new(fd.clone(), true)?;
    let gbm = GbmDevice::new(fd)?;

    let egl = unsafe { EGLDisplay::new(gbm.clone())? };
    let render_node = EGLDevice::device_for_display(&egl)
        .ok()
        .and_then(|device| device.try_get_render_node().ok().flatten());
    let context = EGLContext::new(&egl)?;
    let render_formats = context.dmabuf_render_formats().clone();
    let mut renderer = unsafe { GlesRenderer::new(context)? };

    let allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let exporter = GbmFramebufferExporter::new(gbm.clone(), render_node);
    let mut manager = DrmOutputManager::new(
        drm,
        allocator,
        exporter,
        Some(gbm),
        [Fourcc::Argb8888, Fourcc::Xrgb8888, Fourcc::Abgr8888, Fourcc::Xbgr8888],
        render_formats,
    );

    // The first connected screen and a CRTC that can drive it.
    let (connector, crtc) = {
        let device = manager.device();
        let resources = device.resource_handles()?;
        resources
            .connectors()
            .iter()
            .filter_map(|c| device.get_connector(*c, true).ok())
            .filter(|info| info.state() == connector::State::Connected)
            .find_map(|info| {
                let crtc = info
                    .encoders()
                    .iter()
                    .filter_map(|e| device.get_encoder(*e).ok())
                    .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
                    .next()?;
                Some((info, crtc))
            })
            .ok_or("no connected screen")?
    };
    let mode = connector
        .modes()
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| connector.modes().first())
        .copied()
        .ok_or("screen has no modes")?;
    let wl_mode = WlMode::from(mode);
    tracing::info!(size = ?wl_mode.size, "screen");

    let (width, height) = connector.size().unwrap_or((0, 0));
    let output = Output::new(
        format!("{}-{}", connector.interface().as_str(), connector.interface_id()),
        PhysicalProperties {
            size: (width as i32, height as i32).into(),
            subpixel: Subpixel::Unknown,
            make: "DriveDeck".into(),
            model: "Screen".into(),
        },
    );
    let _global = output.create_global::<DriveDeck>(&state.display_handle);
    output.change_current_state(Some(wl_mode), None, None, Some((0, 0).into()));
    output.set_preferred(wl_mode);
    state.space.map_output(&output, (0, 0));

    let drm_output = manager
        .initialize_output::<_, render::OutputElement<GlesRenderer>>(
            crtc,
            mode,
            &[connector.handle()],
            &output,
            None,
            &mut renderer,
            &DrmOutputRenderElements::default(),
        )
        .map_err(|e| format!("cannot set up the screen: {e:?}"))?;

    let mut dmabuf_state = DmabufState::new();
    let formats = renderer.dmabuf_formats();
    let global = match render_node.and_then(|node| DmabufFeedbackBuilder::new(node.dev_id(), formats.clone()).build().ok()) {
        Some(feedback) => dmabuf_state.create_global_with_default_feedback::<DriveDeck>(&state.display_handle, &feedback),
        None => dmabuf_state.create_global::<DriveDeck>(&state.display_handle, formats),
    };
    state.dmabuf = Some((dmabuf_state, global));

    handle.insert_source(drm_notifier, |event, _, state| match event {
        DrmEvent::VBlank(_) => on_vblank(state),
        DrmEvent::Error(e) => tracing::warn!("drm: {e}"),
    })?;

    let mut libinput = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput.udev_assign_seat(&seat_name).map_err(|_| "libinput cannot use the seat")?;
    handle.insert_source(LibinputInputBackend::new(libinput.clone()), |event, _, state| {
        state.process_input_event(event)
    })?;

    handle.insert_source(notifier, move |event, _, state| match event {
        SessionEvent::PauseSession => {
            libinput.suspend();
            if let Backend::Udev(data) = &mut state.backend {
                data.manager.pause();
                data.active = false;
            }
        }
        SessionEvent::ActivateSession => {
            if libinput.resume().is_err() {
                tracing::warn!("libinput did not resume");
            }
            if let Backend::Udev(data) = &mut state.backend {
                if let Err(e) = data.manager.activate(false) {
                    tracing::warn!("drm did not resume: {e:?}");
                }
                data.active = true;
                data.frame_pending = false;
            }
            schedule_render(state);
        }
    })?;

    state.output = Some(output);
    state.backend = Backend::Udev(UdevData {
        session,
        renderer,
        manager,
        output: drm_output,
        active: true,
        render_scheduled: false,
        frame_pending: false,
        redraw_after_vblank: false,
    });
    schedule_render(state);
    Ok(())
}

pub fn schedule_render(state: &mut DriveDeck) {
    let Backend::Udev(data) = &mut state.backend else { return };
    if data.frame_pending {
        data.redraw_after_vblank = true;
        return;
    }
    if data.render_scheduled || !data.active {
        return;
    }
    data.render_scheduled = true;
    state.loop_handle.insert_idle(render);
}

fn on_vblank(state: &mut DriveDeck) {
    let again = {
        let Backend::Udev(data) = &mut state.backend else { return };
        if let Err(e) = data.output.frame_submitted() {
            tracing::warn!("frame: {e:?}");
        }
        data.frame_pending = false;
        std::mem::take(&mut data.redraw_after_vblank)
    };
    render::frame_done(state);
    if again {
        schedule_render(state);
    }
}

fn render(state: &mut DriveDeck) {
    let Backend::Udev(mut data) = std::mem::replace(&mut state.backend, Backend::None) else { return };
    data.render_scheduled = false;
    if data.active {
        let elements = render::elements(state, &mut data.renderer);
        match data.output.render_frame(&mut data.renderer, &elements, render::CLEAR_COLOR, FrameFlags::DEFAULT) {
            Ok(result) if !result.is_empty => match data.output.queue_frame(()) {
                Ok(()) => data.frame_pending = true,
                Err(e) => tracing::warn!("queue frame: {e:?}"),
            },
            Ok(_) => {}
            Err(e) => tracing::warn!("render: {e:?}"),
        }
    }
    let pending = data.frame_pending;
    state.backend = Backend::Udev(data);
    if !pending {
        // Nothing new on screen. The clients still get their frame callback, but only after one
        // refresh, otherwise a client that commits on every callback spins with the compositor.
        let refresh = state.output.as_ref().and_then(|o| o.current_mode()).map(|m| m.refresh).unwrap_or(60_000);
        let interval = std::time::Duration::from_micros(1_000_000_000 / refresh.max(1) as u64);
        let _ = state.loop_handle.insert_source(
            smithay::reexports::calloop::timer::Timer::from_duration(interval),
            |_, _, state| {
                render::frame_done(state);
                smithay::reexports::calloop::timer::TimeoutAction::Drop
            },
        );
    }
}

pub fn change_vt(state: &mut DriveDeck, vt: i32) {
    if let Backend::Udev(data) = &mut state.backend {
        if let Err(e) = data.session.change_vt(vt) {
            tracing::warn!("cannot switch to vt {vt}: {e}");
        }
    }
}
