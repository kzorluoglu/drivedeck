//! The real backend for the car: one GPU, one screen, DRM/KMS for output, libinput for touch, knob
//! and keyboard, libseat for access to the devices without root.
//!
//! Two ways to draw: OpenGL ES into GBM buffers on a real GPU, pixman into dumb buffers without one
//! (VM, boards without driver). Pixman copies only what changed and reads client buffers in place,
//! OpenGL on llvmpipe would push every frame through a whole software GPU.

use smithay::{
    backend::{
        allocator::{
            dmabuf::Dmabuf,
            dumb::{DumbAllocator, DumbBuffer},
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
            Allocator, Fourcc, Modifier,
        },
        drm::{
            compositor::FrameFlags,
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
            DrmDevice, DrmDeviceFd, DrmEvent,
        },
        egl::{EGLContext, EGLDevice, EGLDisplay},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{gles::GlesRenderer, pixman::PixmanRenderer, ImportDma},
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

type GbmAlloc = GbmAllocator<DrmDeviceFd>;
type GbmExport = GbmFramebufferExporter<DrmDeviceFd>;

/// `DumbAllocator` with `Clone`, which `DrmOutput` needs. Dumb buffers are always linear, what pixman wants.
#[derive(Clone, Debug)]
pub struct Dumb(DrmDeviceFd);

impl Allocator for Dumb {
    type Buffer = DumbBuffer;
    type Error = std::io::Error;

    fn create_buffer(&mut self, width: u32, height: u32, fourcc: Fourcc, modifiers: &[Modifier]) -> Result<DumbBuffer, Self::Error> {
        DumbAllocator::new(self.0.clone()).create_buffer(width, height, fourcc, modifiers)
    }
}

pub enum Gpu {
    Gles {
        renderer: GlesRenderer,
        manager: DrmOutputManager<GbmAlloc, GbmExport, (), DrmDeviceFd>,
        output: DrmOutput<GbmAlloc, GbmExport, (), DrmDeviceFd>,
    },
    Pixman {
        renderer: PixmanRenderer,
        manager: DrmOutputManager<Dumb, DrmDeviceFd, (), DrmDeviceFd>,
        output: DrmOutput<Dumb, DrmDeviceFd, (), DrmDeviceFd>,
    },
}

/// Runs the same code for both GPU paths (the types differ, the calls are the same).
macro_rules! with_gpu {
    ($gpu:expr, |$renderer:ident, $manager:ident, $output:ident| $body:expr) => {
        match $gpu {
            Gpu::Gles { renderer: $renderer, manager: $manager, output: $output } => $body,
            Gpu::Pixman { renderer: $renderer, manager: $manager, output: $output } => $body,
        }
    };
}

impl Gpu {
    pub fn import_dmabuf(&mut self, dmabuf: &Dmabuf) -> bool {
        with_gpu!(self, |renderer, _manager, _output| renderer.import_dmabuf(dmabuf, None).is_ok())
    }
}

pub struct UdevData {
    pub session: LibSeatSession,
    pub gpu: Gpu,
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

    // The first connected screen and a CRTC that can drive it.
    let (connector, crtc) = {
        let resources = drm.resource_handles()?;
        resources
            .connectors()
            .iter()
            .filter_map(|c| drm.get_connector(*c, true).ok())
            .filter(|info| info.state() == connector::State::Connected)
            .find_map(|info| {
                let crtc = info
                    .encoders()
                    .iter()
                    .filter_map(|e| drm.get_encoder(*e).ok())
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

    let gbm = GbmDevice::new(fd.clone())?;
    let egl = unsafe { EGLDisplay::new(gbm.clone())? };
    let egl_device = EGLDevice::device_for_display(&egl).ok();
    let software = egl_device.as_ref().map(|d| d.is_software()).unwrap_or(true);
    let render_node = egl_device.and_then(|device| device.try_get_render_node().ok().flatten());
    // DRIVEDECK_RENDERER=gles or =pixman overrides the choice
    let use_pixman = match std::env::var("DRIVEDECK_RENDERER").as_deref() {
        Ok("pixman") => true,
        Ok("gles") => false,
        _ => software,
    };
    tracing::info!(renderer = if use_pixman { "pixman" } else { "gles" }, software, "renderer");
    let color_formats = [Fourcc::Xrgb8888, Fourcc::Argb8888, Fourcc::Xbgr8888, Fourcc::Abgr8888];

    let gpu = if use_pixman {
        drop(egl);
        let mut renderer = PixmanRenderer::new()?;
        let formats = renderer.dmabuf_formats();
        let mut manager = DrmOutputManager::new(drm, Dumb(fd.clone()), fd.clone(), None::<GbmDevice<DrmDeviceFd>>, color_formats, formats);
        let output = manager
            .initialize_output::<_, render::OutputElement<PixmanRenderer>>(crtc, mode, &[connector.handle()], &output, None, &mut renderer, &DrmOutputRenderElements::default())
            .map_err(|e| format!("cannot set up the screen: {e:?}"))?;
        Gpu::Pixman { renderer, manager, output }
    } else {
        let context = EGLContext::new(&egl)?;
        let formats = context.dmabuf_render_formats().clone();
        let mut renderer = unsafe { GlesRenderer::new(context)? };
        let allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
        let exporter = GbmFramebufferExporter::new(gbm.clone(), render_node);
        let mut manager = DrmOutputManager::new(drm, allocator, exporter, Some(gbm), color_formats, formats);
        let output = manager
            .initialize_output::<_, render::OutputElement<GlesRenderer>>(crtc, mode, &[connector.handle()], &output, None, &mut renderer, &DrmOutputRenderElements::default())
            .map_err(|e| format!("cannot set up the screen: {e:?}"))?;
        Gpu::Gles { renderer, manager, output }
    };

    let mut dmabuf_state = DmabufState::new();
    let formats = match &gpu {
        Gpu::Gles { renderer, .. } => renderer.dmabuf_formats(),
        Gpu::Pixman { renderer, .. } => renderer.dmabuf_formats(),
    };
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
                with_gpu!(&mut data.gpu, |_renderer, manager, _output| manager.pause());
                data.active = false;
            }
        }
        SessionEvent::ActivateSession => {
            if libinput.resume().is_err() {
                tracing::warn!("libinput did not resume");
            }
            if let Backend::Udev(data) = &mut state.backend {
                let resumed = with_gpu!(&mut data.gpu, |_renderer, manager, _output| manager.activate(false).map_err(|e| format!("{e:?}")));
                if let Err(e) = resumed {
                    tracing::warn!("drm did not resume: {e}");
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
        gpu,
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
        let submitted = with_gpu!(&mut data.gpu, |_renderer, _manager, output| output.frame_submitted().map(|_| ()).map_err(|e| format!("{e:?}")));
        if let Err(e) = submitted {
            tracing::warn!("frame: {e}");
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
        data.frame_pending = with_gpu!(&mut data.gpu, |renderer, _manager, output| {
            let elements = render::elements(state, renderer);
            match output.render_frame(renderer, &elements, render::CLEAR_COLOR, FrameFlags::DEFAULT) {
                Ok(result) if !result.is_empty => match output.queue_frame(()) {
                    Ok(()) => true,
                    Err(e) => {
                        tracing::warn!("queue frame: {e:?}");
                        false
                    }
                },
                Ok(_) => false,
                Err(e) => {
                    tracing::warn!("render: {e:?}");
                    false
                }
            }
        });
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
