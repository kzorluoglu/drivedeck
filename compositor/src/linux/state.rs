use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::Arc;
use std::time::Instant;

use smithay::{
    backend::renderer::element::memory::MemoryRenderBuffer,
    desktop::{PopupManager, Space, Window, WindowSurfaceType},
    input::{keyboard::XkbConfig, pointer::CursorImageStatus, Seat, SeatState},
    output::Output,
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, LoopHandle, LoopSignal, Mode, PostAction},
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle, Resource,
        },
    },
    utils::{Logical, Point, Rectangle, Size, SERIAL_COUNTER},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        dmabuf::{DmabufGlobal, DmabufState},
        output::OutputManagerState,
        selection::data_device::DataDeviceState,
        shell::xdg::{decoration::XdgDecorationState, XdgShellState},
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

use super::control::Channel;

/// Who a Wayland client is. Apps get their own socket from the compositor, so their role is known from
/// the start. The shell is recognised by its process id, everything else is `Other` and never shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    Shell,
    App(String),
    Other,
}

pub struct ClientState {
    pub compositor_state: CompositorClientState,
    pub role: Role,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}

pub struct AppWindow {
    pub pid: Option<u32>,
    pub window: Option<Window>,
    /// Where the shell wants the app, already clamped to the screen.
    pub rect: Rectangle<i32, Logical>,
}

pub enum Backend {
    None,
    Winit(super::winit::WinitData),
    Udev(super::udev::UdevData),
}

pub struct DriveDeck {
    pub start_time: Instant,
    pub display_handle: DisplayHandle,
    pub loop_handle: LoopHandle<'static, DriveDeck>,
    pub loop_signal: LoopSignal,
    pub socket_name: OsString,

    pub space: Space<Window>,
    pub popups: PopupManager,
    pub output: Option<Output>,
    pub backend: Backend,

    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub _xdg_decoration_state: XdgDecorationState,
    pub shm_state: ShmState,
    pub dmabuf: Option<(DmabufState, DmabufGlobal)>,
    pub _output_manager_state: OutputManagerState,
    pub seat_state: SeatState<DriveDeck>,
    pub data_device_state: DataDeviceState,
    pub seat: Seat<DriveDeck>,
    pub pointer_location: Point<f64, Logical>,
    pub cursor_status: CursorImageStatus,
    /// False after touch input, true again when a mouse moves.
    pub cursor_visible: bool,
    pub cursor_arrow: MemoryRenderBuffer,
    /// When clients last got their frame callback, see `render::frame_done`.
    pub last_frame_done: Option<Instant>,
    pub frame_done_pending: bool,

    pub shell_pid: Option<u32>,
    pub shell_window: Option<Window>,
    pub control: Option<Channel>,
    pub apps: HashMap<String, AppWindow>,
    /// The app that is on screen, at most one.
    pub visible: Option<String>,
}

impl DriveDeck {
    pub fn new(event_loop: &mut EventLoop<'static, DriveDeck>, display: Display<DriveDeck>) -> Self {
        let dh = display.handle();
        let compositor_state = CompositorState::new::<Self>(&dh);
        let xdg_shell_state = XdgShellState::new::<Self>(&dh);
        let xdg_decoration_state = XdgDecorationState::new::<Self>(&dh);
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "seat0");
        seat.add_keyboard(XkbConfig::default(), 400, 30).expect("keyboard");
        seat.add_pointer();

        let socket = ListeningSocketSource::new_auto().expect("wayland socket");
        let socket_name = socket.socket_name().to_os_string();
        let handle = event_loop.handle();
        handle
            .insert_source(socket, |stream, _, state| {
                // The shell connects here, recognised by its pid. Apps never see this socket.
                let pid = rustix::net::sockopt::socket_peercred(&stream).ok().map(|c| c.pid.as_raw_nonzero().get() as u32);
                let role = if pid.is_some() && pid == state.shell_pid { Role::Shell } else { Role::Other };
                tracing::info!(?pid, ?role, "client connected");
                if let Err(e) = state
                    .display_handle
                    .insert_client(stream, Arc::new(ClientState { compositor_state: Default::default(), role }))
                {
                    tracing::warn!("cannot add client: {e}");
                }
            })
            .expect("socket source");
        handle
            .insert_source(Generic::new(display, Interest::READ, Mode::Level), |_, display, state| {
                // Safety: the display is not dropped while the source exists
                unsafe {
                    display.get_mut().dispatch_clients(state).expect("dispatch clients");
                }
                Ok(PostAction::Continue)
            })
            .expect("display source");

        Self {
            start_time: Instant::now(),
            display_handle: dh,
            loop_handle: handle,
            loop_signal: event_loop.get_signal(),
            socket_name,
            space: Space::default(),
            popups: PopupManager::default(),
            output: None,
            backend: Backend::None,
            compositor_state,
            xdg_shell_state,
            _xdg_decoration_state: xdg_decoration_state,
            shm_state,
            dmabuf: None,
            _output_manager_state: output_manager_state,
            seat_state,
            data_device_state,
            seat,
            pointer_location: (0.0, 0.0).into(),
            cursor_status: CursorImageStatus::default_named(),
            cursor_visible: false,
            cursor_arrow: super::cursor::arrow(),
            last_frame_done: None,
            frame_done_pending: false,
            shell_pid: None,
            shell_window: None,
            control: None,
            apps: HashMap::new(),
            visible: None,
        }
    }

    pub fn screen(&self) -> Rectangle<i32, Logical> {
        self.output
            .as_ref()
            .and_then(|o| self.space.output_geometry(o))
            .unwrap_or_else(|| Rectangle::from_size((1920, 720).into()))
    }

    pub fn role_of(&self, surface: &WlSurface) -> Role {
        surface
            .client()
            .and_then(|c| c.get_data::<ClientState>().map(|d| d.role.clone()))
            .unwrap_or(Role::Other)
    }

    /// Every window the compositor knows, mapped or not.
    pub fn windows(&self) -> impl Iterator<Item = &Window> {
        self.shell_window.iter().chain(self.apps.values().filter_map(|a| a.window.as_ref()))
    }

    pub fn window_for(&self, surface: &WlSurface) -> Option<Window> {
        self.windows().find(|w| w.toplevel().map(|t| t.wl_surface() == surface).unwrap_or(false)).cloned()
    }

    pub fn visible_app(&self) -> Option<(&String, &AppWindow)> {
        self.visible.as_ref().and_then(|id| self.apps.get_key_value(id))
    }

    /// Puts the shell full screen and tells it the size.
    pub fn place_shell(&mut self) {
        let screen = self.screen();
        if let Some(window) = self.shell_window.clone() {
            if let Some(toplevel) = window.toplevel() {
                toplevel.with_pending_state(|s| {
                    s.size = Some(screen.size);
                    s.states.set(xdg_toplevel::State::Fullscreen);
                    s.states.set(xdg_toplevel::State::Activated);
                });
                if toplevel.is_initial_configure_sent() {
                    toplevel.send_pending_configure();
                }
            }
            self.space.map_element(window, screen.loc, false);
            // the shell stays at the bottom, apps are raised above it
            if let Some((_, app)) = self.visible_app() {
                if let Some(w) = app.window.clone() {
                    self.space.raise_element(&w, false);
                }
            }
        }
    }

    /// Clamps a rectangle from the shell to the screen and the minimum app size.
    pub fn clamp_rect(&self, rect: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        let screen = self.screen();
        let w = rect.size.w.clamp(160, screen.size.w);
        let h = rect.size.h.clamp(120, screen.size.h);
        let x = rect.loc.x.clamp(screen.loc.x, screen.loc.x + screen.size.w - w);
        let y = rect.loc.y.clamp(screen.loc.y, screen.loc.y + screen.size.h - h);
        Rectangle::new((x, y).into(), (w, h).into())
    }

    pub fn configure_app(&self, id: &str) {
        let Some(app) = self.apps.get(id) else { return };
        let Some(toplevel) = app.window.as_ref().and_then(|w| w.toplevel()) else { return };
        let active = self.visible.as_deref() == Some(id);
        toplevel.with_pending_state(|s| {
            s.size = Some(app.rect.size);
            // Apps cannot minimise, maximise, go fullscreen or open a window menu. Toolkits that read
            // this (Chromium, GTK 4) leave those buttons out, so only their close button remains.
            s.capabilities.replace([]);
            // Tiled on all sides: no shadows, no rounded corners, no resize handles in client decorations.
            s.states.set(xdg_toplevel::State::TiledLeft);
            s.states.set(xdg_toplevel::State::TiledRight);
            s.states.set(xdg_toplevel::State::TiledTop);
            s.states.set(xdg_toplevel::State::TiledBottom);
            if active {
                s.states.set(xdg_toplevel::State::Activated);
            } else {
                s.states.unset(xdg_toplevel::State::Activated);
            }
        });
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    /// Shows one app in `rect` and hides all others.
    pub fn show_app(&mut self, id: &str, rect: Rectangle<i32, Logical>) {
        let rect = self.clamp_rect(rect);
        let Some(app) = self.apps.get_mut(id) else {
            tracing::warn!(id, "show for an app that is not running");
            return;
        };
        app.rect = rect;
        let previous = self.visible.replace(id.to_string());
        if let Some(prev) = previous.filter(|p| p != id) {
            self.unmap_app(&prev);
            self.configure_app(&prev);
        }
        self.configure_app(id);
        self.map_visible();
        self.focus_default();
        self.schedule_render();
    }

    pub fn hide_apps(&mut self) {
        if let Some(prev) = self.visible.take() {
            self.unmap_app(&prev);
            self.configure_app(&prev);
        }
        self.focus_default();
        self.schedule_render();
    }

    fn unmap_app(&mut self, id: &str) {
        if let Some(w) = self.apps.get(id).and_then(|a| a.window.clone()) {
            self.space.unmap_elem(&w);
        }
    }

    /// Maps the visible app once it has a window.
    pub fn map_visible(&mut self) {
        let Some((_, app)) = self.visible_app() else { return };
        if let Some(window) = app.window.clone() {
            let loc = app.rect.loc;
            self.space.map_element(window, loc, true);
        }
    }

    /// Keyboard (and knob) input goes to the visible app, otherwise to the shell.
    pub fn focus_default(&mut self) {
        let target = self
            .visible_app()
            .and_then(|(_, a)| a.window.clone())
            .or_else(|| self.shell_window.clone())
            .and_then(|w| w.toplevel().map(|t| t.wl_surface().clone()));
        let keyboard = self.seat.get_keyboard().expect("keyboard");
        keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
    }

    /// The surface under a point. The visible app only gets input inside its rectangle.
    pub fn surface_under(&self, pos: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let mut candidates = Vec::new();
        if let Some((_, app)) = self.visible_app() {
            if app.rect.to_f64().contains(pos) {
                candidates.extend(app.window.clone());
            }
        }
        candidates.extend(self.shell_window.clone());
        candidates.into_iter().find_map(|window| {
            let loc = self.space.element_location(&window)? - window.geometry().loc;
            window
                .surface_under(pos - loc.to_f64(), WindowSurfaceType::ALL)
                .map(|(s, p)| (s, (p + loc).to_f64()))
        })
    }

    pub fn screen_size(&self) -> Size<i32, Logical> {
        self.screen().size
    }

    pub fn schedule_render(&mut self) {
        match &mut self.backend {
            Backend::Winit(data) => data.backend.window().request_redraw(),
            Backend::Udev(_) => super::udev::schedule_render(self),
            Backend::None => {}
        }
    }
}
