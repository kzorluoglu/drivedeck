//! Components of the DriveDeck Kit, the native twin of `drivedeck-kit.js`. Sizes, colors and the
//! driving rules come from `kit/layout.json`.
//!
//! ```ignore
//! ui::page("Weather", None, ui::list(Some("Today"), vec![
//!     ui::ListRow::new("Berlin").subtitle("Sunny").detail("21°").on_press(Message::Open).into(),
//! ]))
//! ```

use std::ops::RangeInclusive;

use iced::widget::{button, column, container, row, scrollable, slider as iced_slider, text, toggler, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::layout::{color, layout, Tokens};

fn tokens() -> &'static Tokens {
    &layout().tokens
}

fn rgb(pick: impl Fn(&crate::layout::Colors) -> &String) -> Color {
    color(pick(&tokens().color))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Primary,
    Secondary,
    Danger,
}

/// One screen of an app: header with back button and title, scrollable content below.
pub fn page<'a, M: Clone + 'a>(title: impl Into<String>, back: Option<M>, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let t = tokens();
    let mut header = row![].spacing(t.space.m).align_y(Alignment::Center);
    if let Some(message) = back {
        header = header.push(
            button(text("‹").size(t.font.title))
                .on_press(message)
                .width(layout().rules.min_touch_target)
                .height(layout().rules.min_touch_target)
                .style(surface_button(rgb(|c| &c.surface), t.radius.m)),
        );
    }
    header = header.push(text(title.into()).size(t.font.title));
    let header = container(header)
        .height(t.control_height + t.space.s)
        .padding([0.0, t.space.l])
        .align_y(Alignment::Center);
    let body = scrollable(container(content).padding([0.0, t.space.l]).width(Length::Fill)).height(Length::Fill);
    container(column![header, body])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(rgb(|c| &c.background))),
            text_color: Some(rgb(|c| &c.text)),
            ..Default::default()
        })
        .into()
}

/// Grouped rows. While driving only the first rows of the rules stay (`whileDriving.maxListItems`).
pub fn list<'a, M: 'a>(title: Option<&str>, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    let t = tokens();
    let limit = if crate::driving() { layout().rules.while_driving.max_list_items } else { usize::MAX };
    let mut items = column![].spacing(2);
    for row in rows.into_iter().take(limit) {
        items = items.push(row);
    }
    let mut out = column![].spacing(t.space.s);
    if let Some(title) = title {
        out = out.push(
            container(text(title.to_uppercase()).size(t.font.caption).color(rgb(|c| &c.text_muted))).padding([0.0, t.space.m]),
        );
    }
    out.push(container(items).style(|_| container::Style {
        border: Border::default().rounded(tokens().radius.m),
        ..Default::default()
    }))
    .padding(iced::Padding { bottom: t.space.l, ..iced::Padding::ZERO })
    .into()
}

/// A row in a [`list`]: title, optional subtitle and detail, pressable when it has a message.
pub struct ListRow<M> {
    title: String,
    subtitle: Option<String>,
    detail: Option<String>,
    on_press: Option<M>,
}

impl<M> ListRow<M> {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), subtitle: None, detail: None, on_press: None }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
}

impl<'a, M: Clone + 'a> From<ListRow<M>> for Element<'a, M> {
    fn from(r: ListRow<M>) -> Self {
        let t = tokens();
        let mut label = column![text(r.title).size(t.font.body)];
        if let Some(subtitle) = &r.subtitle {
            label = label.push(text(subtitle.clone()).size(t.font.caption).color(rgb(|c| &c.text_muted)));
        }
        let mut line = row![label, Space::new().width(Length::Fill)].spacing(t.space.m).align_y(Alignment::Center);
        if let Some(detail) = r.detail {
            line = line.push(text(detail).color(rgb(|c| &c.text_muted)));
        }
        if r.on_press.is_some() {
            line = line.push(text("›").size(t.font.title).color(rgb(|c| &c.text_muted)));
        }
        let height = t.control_height + if r.subtitle.is_some() { t.font.caption } else { 0.0 };
        match r.on_press {
            Some(message) => button(line)
                .on_press(message)
                .width(Length::Fill)
                .height(height)
                .padding([t.space.s, t.space.m])
                .style(surface_button(rgb(|c| &c.surface), 0.0))
                .into(),
            // Rows that only show something are no buttons, a disabled button would look grey.
            None => container(line)
                .width(Length::Fill)
                .height(height)
                .padding([t.space.s, t.space.m])
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(Background::Color(rgb(|c| &c.surface))),
                    ..Default::default()
                })
                .into(),
        }
    }
}

/// A pill button.
pub fn button_with<'a, M: Clone + 'a>(label: impl Into<String>, variant: Variant, on_press: Option<M>) -> Element<'a, M> {
    let t = tokens();
    let background = match variant {
        Variant::Primary => rgb(|c| &c.accent),
        Variant::Secondary => rgb(|c| &c.surface_raised),
        Variant::Danger => rgb(|c| &c.danger),
    };
    button(container(text(label.into())).center_y(Length::Fill))
        .on_press_maybe(on_press)
        .height(t.control_height)
        .padding([0.0, t.space.l])
        .style(surface_button(background, t.radius.pill))
        .into()
}

/// Row with a switch.
pub fn toggle<'a, M: 'a>(title: impl Into<String>, value: bool, on_toggle: impl Fn(bool) -> M + 'a) -> Element<'a, M> {
    let t = tokens();
    let line = row![text(title.into()), Space::new().width(Length::Fill), toggler(value).on_toggle(on_toggle).size(t.font.title + 10.0)]
        .align_y(Alignment::Center);
    field(line)
}

/// Row with a slider.
pub fn slider<'a, M: Clone + 'a>(
    title: impl Into<String>,
    range: RangeInclusive<f32>,
    value: f32,
    on_change: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    let t = tokens();
    let line = row![text(title.into()).width(Length::FillPortion(1)), iced_slider(range, value, on_change).width(Length::FillPortion(2))]
        .spacing(t.space.l)
        .align_y(Alignment::Center);
    field(line)
}

/// Segmented control: one option is selected.
pub fn tabs<'a, V, M>(options: Vec<(String, V)>, selected: &V, on_select: impl Fn(V) -> M) -> Element<'a, M>
where
    V: Clone + PartialEq,
    M: Clone + 'a,
{
    let t = tokens();
    let mut bar = row![].spacing(4);
    for (label, value) in options {
        let active = &value == selected;
        let background = if active { rgb(|c| &c.surface_raised) } else { Color::TRANSPARENT };
        let label = text(label).color(if active { rgb(|c| &c.text) } else { rgb(|c| &c.text_muted) });
        bar = bar.push(
            button(container(label).center_y(Length::Fill))
                .on_press(on_select(value))
                .height(t.control_height - 8.0)
                .padding([0.0, t.space.l])
                .style(surface_button(background, t.radius.pill)),
        );
    }
    container(bar)
        .padding(4)
        .style(|_| container::Style {
            background: Some(Background::Color(rgb(|c| &c.surface))),
            border: Border::default().rounded(tokens().radius.pill),
            ..Default::default()
        })
        .into()
}

/// Placeholder when there is nothing to show.
pub fn empty<'a, M: 'a>(title: impl Into<String>, message: impl Into<String>) -> Element<'a, M> {
    let t = tokens();
    container(
        column![text(title.into()).size(t.font.title), text(message.into()).color(rgb(|c| &c.text_muted))]
            .spacing(t.space.s)
            .align_x(Alignment::Center),
    )
    .center(Length::Fill)
    .into()
}

/// Hidden while the car drives (games, video, long texts).
pub fn parked_only<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    if crate::driving() {
        Space::new().into()
    } else {
        content.into()
    }
}

fn field<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let t = tokens();
    container(content)
        .height(t.control_height)
        .padding([t.space.s, t.space.m])
        .center_y(t.control_height)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(rgb(|c| &c.surface))),
            border: Border::default().rounded(tokens().radius.m),
            ..Default::default()
        })
        .into()
}

fn surface_button(background: Color, radius: f32) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let base = match status {
            button::Status::Pressed => rgb(|c| &c.surface_raised),
            _ => background,
        };
        button::Style {
            background: Some(Background::Color(base)),
            text_color: if status == button::Status::Disabled {
                Color { a: 0.4, ..rgb(|c| &c.text) }
            } else {
                rgb(|c| &c.text)
            },
            border: Border::default().rounded(radius),
            ..Default::default()
        }
    }
}
