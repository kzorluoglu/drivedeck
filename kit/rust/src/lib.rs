//! DriveDeck Kit for native apps.
//!
//! ```ignore
//! use drivedeck_kit::{ui, iced::{Element, Task}};
//!
//! fn main() -> drivedeck_kit::iced::Result {
//!     drivedeck_kit::run("Hello", || 0, update, view)
//! }
//! ```
//!
//! [`run`] opens the app the way DriveDeck wants it: no title bar, the colors and font sizes of the
//! car, the size of the app area. In the car the compositor decides the size and position anyway, on
//! a desktop the window gets the size of the app area so the app can be tried there. The components
//! in [`ui`] follow the tokens and the driving rules of `kit/layout.json`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;
use std::time::Duration;

pub use iced;
use iced::{window, Element, Pixels, Settings, Size, Subscription, Task, Theme};

pub mod layout;
pub mod sdk;
pub mod ui;

static DRIVING: AtomicBool = AtomicBool::new(false);

/// True while the car drives. Updated once a second, components use it for the driving rules.
pub fn driving() -> bool {
    DRIVING.load(Ordering::Relaxed)
}

fn watch_driving() {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| loop {
            DRIVING.store(sdk::driving(), Ordering::Relaxed);
            std::thread::sleep(Duration::from_secs(1));
        });
    });
}

/// The iced theme made from the tokens of the car.
pub fn theme() -> Theme {
    let c = &layout::layout().tokens.color;
    Theme::custom(
        "DriveDeck",
        iced::theme::Palette {
            background: layout::color(&c.background),
            text: layout::color(&c.text),
            primary: layout::color(&c.accent),
            success: layout::color(&c.success),
            warning: layout::color(&c.accent),
            danger: layout::color(&c.danger),
        },
    )
}

#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum KitMessage<M> {
    App(M),
    /// Once a second, so the view follows the driving state.
    Tick,
}

#[doc(hidden)]
pub struct Shell<S> {
    app: S,
}

// A named function, so the closure gets the lifetime bound iced needs (for any 'a).
fn wrap_view<S, M: 'static>(
    view: impl for<'a> Fn(&'a S) -> Element<'a, M>,
) -> impl for<'a> Fn(&'a Shell<S>) -> Element<'a, KitMessage<M>> {
    move |shell| view(&shell.app).map(KitMessage::App)
}

/// Runs a DriveDeck app. `boot` creates the state, `update` handles messages, `view` draws it, like
/// `iced::application`.
pub fn run<S, M>(
    title: &'static str,
    boot: impl Fn() -> S + 'static,
    update: impl Fn(&mut S, M) -> Task<M> + 'static,
    view: impl for<'a> Fn(&'a S) -> Element<'a, M> + 'static,
) -> iced::Result
where
    S: 'static,
    M: Clone + Send + std::fmt::Debug + 'static,
{
    run_with(title, boot, update, view, |_| Subscription::none())
}

/// Like [`run`], with a subscription (timers, streams) of the app.
pub fn run_with<S, M>(
    title: &'static str,
    boot: impl Fn() -> S + 'static,
    update: impl Fn(&mut S, M) -> Task<M> + 'static,
    view: impl for<'a> Fn(&'a S) -> Element<'a, M> + 'static,
    subscription: impl Fn(&S) -> Subscription<M> + 'static,
) -> iced::Result
where
    S: 'static,
    M: Clone + Send + std::fmt::Debug + 'static,
{
    watch_driving();
    let layout = layout::layout();
    let in_car = sdk::in_car();
    let size_class = std::env::var("DRIVEDECK_SIZE_CLASS").unwrap_or_else(|_| "regular".into());
    let size = layout.app_size(&size_class);

    iced::application(
        move || Shell { app: boot() },
        move |shell: &mut Shell<S>, message: KitMessage<M>| match message {
            KitMessage::App(message) => update(&mut shell.app, message).map(KitMessage::App),
            KitMessage::Tick => Task::none(),
        },
        wrap_view(view),
    )
    .title(title)
    .theme(theme())
    .subscription(move |shell: &Shell<S>| {
        Subscription::batch([
            iced::time::every(Duration::from_secs(1)).map(|_| KitMessage::Tick),
            subscription(&shell.app).map(KitMessage::App),
        ])
    })
    .window(window::Settings {
        size: Size::new(size.width, size.height),
        // In the car the shell draws the frame. On a desktop the window keeps its title bar to move it.
        decorations: !in_car,
        resizable: !in_car,
        ..Default::default()
    })
    .settings(Settings { default_text_size: Pixels(layout.tokens.font.body), ..Default::default() })
    .run()
}
