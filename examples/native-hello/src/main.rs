//! Native DriveDeck app with the Kit: speed from the car, a list, a switch, a slider and the SDK.
//!
//! On a desktop: `DRIVEDECK_SIM_SPEED=80 cargo run -p native-hello` (simulated car, driving rules on).

use std::time::Duration;

use drivedeck_kit::iced::{time, widget::column, Element, Task};
use drivedeck_kit::{sdk, ui};

#[derive(Default)]
struct Hello {
    tab: Tab,
    speed: f64,
    alerts: bool,
    volume: f32,
    last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Overview,
    Settings,
}

#[derive(Debug, Clone)]
enum Message {
    Tab(Tab),
    Poll,
    Vehicle(Result<sdk::Vehicle, sdk::Error>),
    Speak,
    Toast,
    Alerts(bool),
    Volume(f32),
    Close,
}

fn main() -> drivedeck_kit::iced::Result {
    drivedeck_kit::run_with(
        "Native Hello",
        || Hello { volume: 40.0, ..Default::default() },
        update,
        view,
        |_| time::every(Duration::from_millis(500)).map(|_| Message::Poll),
    )
}

fn update(state: &mut Hello, message: Message) -> Task<Message> {
    match message {
        Message::Tab(tab) => state.tab = tab,
        Message::Poll => return Task::perform(async { sdk::vehicle() }, Message::Vehicle),
        Message::Vehicle(Ok(vehicle)) => {
            state.speed = vehicle.speed;
            state.last_error = None;
        }
        Message::Vehicle(Err(e)) => state.last_error = Some(e.0),
        Message::Speak => {
            let _ = sdk::speak("Hallo aus einer nativen App");
        }
        Message::Toast => {
            let _ = sdk::toast(&format!("Native Hello, {} km/h", state.speed.round()));
        }
        Message::Alerts(on) => state.alerts = on,
        Message::Volume(v) => state.volume = v,
        Message::Close => sdk::close(),
    }
    Task::none()
}

fn view(state: &Hello) -> Element<'_, Message> {
    let tabs = ui::tabs(
        vec![("Übersicht".to_string(), Tab::Overview), ("Einstellungen".to_string(), Tab::Settings)],
        &state.tab,
        Message::Tab,
    );
    let content: Element<'_, Message> = match state.tab {
        Tab::Overview => column![
            ui::list(
                Some("Fahrzeug"),
                vec![
                    ui::ListRow::new("Geschwindigkeit").detail(format!("{} km/h", state.speed.round())).into(),
                    ui::ListRow::new("Status")
                        .subtitle(if drivedeck_kit::driving() { "Fahrt, Regeln aktiv" } else { "Steht" })
                        .into(),
                    ui::ListRow::new("SDK")
                        .detail(state.last_error.clone().unwrap_or_else(|| {
                            if sdk::in_car() { "verbunden" } else { "Simulator" }.into()
                        }))
                        .into(),
                ],
            ),
            drivedeck_kit::iced::widget::row![
                ui::button_with("Vorlesen", ui::Variant::Primary, Some(Message::Speak)),
                ui::button_with("Toast", ui::Variant::Secondary, Some(Message::Toast)),
                ui::button_with("Schließen", ui::Variant::Danger, Some(Message::Close)),
            ]
            .spacing(20),
            ui::parked_only(ui::empty("Nur im Stand", "Dieser Bereich verschwindet während der Fahrt.")),
        ]
        .spacing(20)
        .into(),
        Tab::Settings => column![
            ui::toggle("Warnungen", state.alerts, Message::Alerts),
            ui::slider("Lautstärke", 0.0..=100.0, state.volume, Message::Volume),
        ]
        .spacing(12)
        .into(),
    };
    ui::page("Native Hello", None, column![tabs, content].spacing(24))
}

