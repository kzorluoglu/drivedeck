//! Wayland protocol handlers. The interesting part is `XdgShellHandler`: it sorts new windows into the
//! shell and the apps and ignores every request of an app to move, resize or fullscreen itself.

use smithay::{
    backend::{
        allocator::dmabuf::Dmabuf,
        renderer::{utils::on_commit_buffer_handler, ImportDma},
    },
    delegate_compositor, delegate_data_device, delegate_dmabuf, delegate_output, delegate_seat, delegate_shm,
    delegate_xdg_decoration, delegate_xdg_shell,
    desktop::{find_popup_root_surface, get_popup_toplevel_coords, PopupKind, Window},
    input::{pointer::CursorImageStatus, Seat, SeatHandler, SeatState},
    reexports::{
        wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode,
        wayland_server::{
            protocol::{wl_buffer, wl_output, wl_seat, wl_surface::WlSurface},
            Client, Resource,
        },
    },
    utils::Serial,
    wayland::{
        buffer::BufferHandler,
        compositor::{get_parent, is_sync_subsurface, CompositorClientState, CompositorHandler, CompositorState},
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        output::OutputHandler,
        selection::{
            data_device::{set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler},
            SelectionHandler,
        },
        shell::xdg::{
            decoration::XdgDecorationHandler, PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler,
            XdgShellState,
        },
        shm::{ShmHandler, ShmState},
    },
};

use super::state::{Backend, ClientState, DriveDeck, Role};

impl CompositorHandler for DriveDeck {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().expect("client state").compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_for(&root) {
                window.on_commit();
            }
        }
        if let Some(window) = self.window_for(surface) {
            if let Some(toplevel) = window.toplevel() {
                if !toplevel.is_initial_configure_sent() {
                    toplevel.send_configure();
                }
            }
        }
        self.popups.commit(surface);
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface) {
            if !popup.is_initial_configure_sent() {
                let _ = popup.send_configure();
            }
        }
        self.schedule_render();
    }
}

impl BufferHandler for DriveDeck {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for DriveDeck {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl DmabufHandler for DriveDeck {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf.as_mut().expect("dmabuf global").0
    }

    fn dmabuf_imported(&mut self, _global: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let imported = match &mut self.backend {
            Backend::Winit(data) => data.backend.renderer().import_dmabuf(&dmabuf, None).is_ok(),
            Backend::Udev(data) => data.renderer.import_dmabuf(&dmabuf, None).is_ok(),
            Backend::None => false,
        };
        if imported {
            let _ = notifier.successful::<DriveDeck>();
        } else {
            notifier.failed();
        }
    }
}

impl XdgShellHandler for DriveDeck {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let role = self.role_of(surface.wl_surface());
        let window = Window::new_wayland_window(surface);
        match role {
            Role::Shell if self.shell_window.is_none() => {
                self.shell_window = Some(window);
                self.place_shell();
                self.focus_default();
            }
            Role::App(id) => {
                let Some(app) = self.apps.get_mut(&id) else { return };
                if app.window.is_some() {
                    tracing::info!(id, "app opened a second window, it stays hidden");
                    return;
                }
                app.window = Some(window);
                self.configure_app(&id);
                self.map_visible();
                self.focus_default();
                self.send_event(serde_json::json!({ "event": "mapped", "app": id }));
            }
            role => tracing::info!(?role, "window ignored"),
        }
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let same = |w: &Window| w.toplevel().map(|t| t == &surface).unwrap_or(false);
        if self.shell_window.as_ref().is_some_and(same) {
            if let Some(w) = self.shell_window.take() {
                self.space.unmap_elem(&w);
            }
        }
        for app in self.apps.values_mut() {
            if app.window.as_ref().is_some_and(same) {
                if let Some(w) = app.window.take() {
                    self.space.unmap_elem(&w);
                }
            }
        }
        self.focus_default();
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {}

    // Apps cannot change their own size, the answer is always the size the compositor chose.
    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.answer_state_request(&surface);
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.answer_state_request(&surface);
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<wl_output::WlOutput>) {
        self.answer_state_request(&surface);
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.answer_state_request(&surface);
    }
}

impl DriveDeck {
    fn answer_state_request(&mut self, surface: &ToplevelSurface) {
        match self.role_of(surface.wl_surface()) {
            Role::Shell => self.place_shell(),
            Role::App(id) => self.configure_app(&id),
            Role::Other => {
                if surface.is_initial_configure_sent() {
                    surface.send_pending_configure();
                }
            }
        }
    }

    /// Popups (menus, dropdowns) stay inside the area of their window: the app rectangle or the screen.
    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else { return };
        let Some(window) = self.window_for(&root) else { return };
        let bounds = match self.role_of(&root) {
            Role::App(id) => self.apps.get(&id).map(|a| a.rect).unwrap_or_else(|| self.screen()),
            _ => self.screen(),
        };
        let window_loc = self.space.element_location(&window).unwrap_or_default();
        let mut target = bounds;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_loc;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}

impl XdgDecorationHandler for DriveDeck {
    // "Server side" tells toolkits not to draw title bars. The compositor draws none either: the shell
    // draws the app frame around the app rectangle.
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
    }

    fn request_mode(&mut self, toplevel: ToplevelSurface, _mode: DecorationMode) {
        toplevel.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ServerSide));
        if toplevel.is_initial_configure_sent() {
            toplevel.send_pending_configure();
        }
    }

    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        self.request_mode(toplevel, DecorationMode::ServerSide);
    }
}

impl SeatHandler for DriveDeck {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<DriveDeck> {
        &mut self.seat_state
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.cursor_status = image;
        self.schedule_render();
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|s| self.display_handle.get_client(s.id()).ok());
        set_data_device_focus(&self.display_handle, seat, client);
    }
}

impl SelectionHandler for DriveDeck {
    type SelectionUserData = ();
}

impl DataDeviceHandler for DriveDeck {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for DriveDeck {}
impl ServerDndGrabHandler for DriveDeck {}
impl OutputHandler for DriveDeck {}

delegate_compositor!(DriveDeck);
delegate_shm!(DriveDeck);
delegate_dmabuf!(DriveDeck);
delegate_xdg_shell!(DriveDeck);
delegate_xdg_decoration!(DriveDeck);
delegate_seat!(DriveDeck);
delegate_data_device!(DriveDeck);
delegate_output!(DriveDeck);
