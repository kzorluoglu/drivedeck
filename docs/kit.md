# DriveDeck Kit

The kit is what makes apps from different people look and behave like one system: where an app may
draw, how big it is, which colors, fonts and components it uses and what changes while the car drives.
It exists twice, for web apps (`drivedeck-kit.js` and `.css`) and for native Rust apps (the
`drivedeck-kit` crate), and both read the same file.

## kit/layout.json, the platform contract

Everything the platform decides is in [`kit/layout.json`](../kit/layout.json). Change it and the shell,
the compositor and every app follow. Apps never hard-code these values.

| Part          | What it defines                                                                    |
|---------------|------------------------------------------------------------------------------------|
| `screen`      | reference screen, 1920×720. Real screens are scaled.                               |
| `zones`       | named areas of the screen: `main` (above the dock), `dock`, `screen`               |
| `appWindow`   | margin around the app window, header height, corner radius                         |
| `sizeClasses` | the sizes an app can be shown in, see below                                         |
| `app`         | minimum app size, default size class                                               |
| `tokens`      | colors, font sizes, spacing, radii, control height                                  |
| `rules`       | minimum touch target and font size, what changes while driving                     |

In the car the file is at `/opt/drivedeck/kit/layout.json`. Web apps get it as `/drivedeck-layout.json`,
native apps as `$DRIVEDECK_LAYOUT`.

## Where apps are shown

The DriveDeck compositor owns the screen. The shell (map, dock, status) is the bottom layer, the app
on top of it, but only inside the app rectangle:

```
┌──────────────────────────────────────────────── screen ───────────────────────────────────────────────┐
│  ┌── app window (margin 14) ───────────────────────────────────────────────────────────────────────┐  │
│  │ ‹  Title                                                    header 64, drawn by the shell     ✕ │  │
│  ├─────────────────────────────────────────────────────────────────────────────────────────────────┤  │
│  │                                                                                                 │  │
│  │                          app area: the app draws here and only here                             │  │  main
│  │                                                                                                 │  │
│  └─────────────────────────────────────────────────────────────────────────────────────────────────┘  │
├───────────────────────────────────────────────────────────────────────────────────────────────────────┤
│  dock                                                                                                 │  dock
└───────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- The app cannot move, resize or fullscreen its window, the compositor answers every request with the
  size it chose. What the app draws outside its rectangle is cut off, popups stay inside it.
- The app gets no title bar. The shell draws the frame with the name and the close button, so all apps
  close the same way.
- The knob, the keyboard and taps inside the rectangle go to the app. The home key always goes back to
  the shell, no app can catch it.

### Size classes

An app lists the size classes it supports in `drivedeck.json`, the first one is used to open it:

```json
"sizeClasses": ["regular", "split"]
```

| Class     | Area                                         | Use                                  |
|-----------|----------------------------------------------|--------------------------------------|
| `regular` | over the map, above the dock, with frame     | default for most apps                |
| `split`   | right half, the map stays visible on the left | apps you use while navigating       |
| `full`    | the whole screen, no frame, no dock          | video, games; only while parked      |

An app that draws its own top bar with a close button (a browser with tabs, for example) sets
`"titleBar": false`, then the shell leaves out its header and the app gets that space too.

Design for the size you get, not for a fixed number: the area depends on the screen and on the
layout. The minimum is `app.minWidth` × `app.minHeight` (640×360).

## Driving rules

While the car drives (`rules.whileDriving`) the kit changes the app on its own:

- lists show at most `maxListItems` rows (6),
- text fields are locked (`textInput: false`),
- everything marked as parked only disappears,
- apps with `"parkedOnly": true` close and cannot be opened.

Use the kit components and you get this for free. Apps can ask themselves: `drivedeck.driving()` (web,
no permission) or `drivedeck_kit::driving()` (Rust).

Other rules from `rules`: nothing to tap smaller than `minTouchTarget` (64 px), no text smaller than
`minFontSize` (22 px). The focus has to be visible, it is how the knob shows where it is.

## Components

| Component     | Web                                            | Rust (`drivedeck_kit::ui`)                       |
|---------------|------------------------------------------------|--------------------------------------------------|
| Page          | `<dd-app title>` with `<dd-page id title>`     | `ui::page(title, back, content)`                 |
| Navigation    | `DriveDeckKit.push(id)`, `pop()`, Escape       | your state, `back: Some(Message::Back)`          |
| List          | `<dd-list title>`                              | `ui::list(Some(title), rows)`                    |
| Row           | `<dd-row title subtitle detail to>`            | `ui::ListRow::new(..).subtitle(..).on_press(..)` |
| Button        | `<button class="dd-button primary">`           | `ui::button_with(label, Variant::Primary, msg)`  |
| Switch        | `<dd-toggle title checked>`                    | `ui::toggle(title, value, Message::X)`           |
| Slider        | `<dd-slider title min max value>`              | `ui::slider(title, 0.0..=100.0, value, msg)`     |
| Tabs          | `<dd-tabs><button value>`                      | `ui::tabs(options, &selected, Message::Tab)`     |
| Empty state   | `<dd-empty title text>`                        | `ui::empty(title, text)`                         |
| Parked only   | attribute `dd-parked-only`                     | `ui::parked_only(element)`                       |

### Web app

```html
<link rel="stylesheet" href="/drivedeck-kit.css">
<script src="/drivedeck-sdk.js"></script>
<script src="/drivedeck-kit.js"></script>

<dd-app title="Weather">
  <dd-page id="home">
    <dd-list title="Today">
      <dd-row title="Berlin" subtitle="Sunny" detail="21°" to="berlin"></dd-row>
    </dd-list>
  </dd-page>
  <dd-page id="berlin" title="Berlin">…</dd-page>
</dd-app>
```

The knob arrives as arrow keys, the kit moves the focus through the current page; Enter presses,
Escape goes back.

### Native app (Rust)

```toml
[dependencies]
drivedeck-kit = { git = "https://github.com/kzorluoglu/drivedeck" }
```

```rust
use drivedeck_kit::{ui, iced::{Element, Task}};

fn main() -> drivedeck_kit::iced::Result {
    drivedeck_kit::run("Weather", State::default, update, view)
}

fn view(state: &State) -> Element<'_, Message> {
    ui::page("Weather", None, ui::list(Some("Today"), vec![
        ui::ListRow::new("Berlin").detail("21°").on_press(Message::Open).into(),
    ]))
}
```

The kit is built on [iced](https://iced.rs). `drivedeck_kit::sdk` talks to the car (`vehicle()`,
`location()`, `speak()`, `toast()`, `language()`, `close()`), the permissions are the same as for web
apps. On a computer without DriveDeck the SDK simulates the car, `DRIVEDECK_SIM_SPEED=80 cargo run`
drives. `examples/native-hello` is a complete app.

Native apps draw in software by default (works on every board). With the feature `gpu` they use wgpu.

## Native apps in the car

A native app is a Linux binary for the car's CPU (aarch64 on a Raspberry Pi):

```json
{
  "id": "io.github.you.weather",
  "name": "Weather",
  "version": "1.0.0",
  "type": "native",
  "exec": "weather",
  "permissions": ["location"],
  "sizeClasses": ["regular", "split"]
}
```

It runs in a bubblewrap sandbox. It sees `/usr` read-only, its own files under `/app` (read-only), a
private writable `/data` (also `$HOME`), the GPU and the network. It does not see the user's files,
other apps or the shell. It talks to the car only through its SDK socket, and only with the
permissions from its manifest.

Release one zip per platform, named `app-<os>-<arch>.zip`, with `drivedeck.json` and the binary at the
root:

```bash
cross build --release --target aarch64-unknown-linux-gnu
mkdir pkg && cp drivedeck.json icon.svg target/aarch64-unknown-linux-gnu/release/weather pkg/
cd pkg && zip -r ../app-linux-aarch64.zip . && gh release create v1.0.0 ../app-linux-aarch64.zip
```

The store installs the zip that matches the car. Without one the app is listed with "no build for this
device".

## What is not there yet

- Knob focus in native apps: iced has no keyboard focus for buttons yet, the kit will get its own focus
  ring. Web apps already work with the knob.
- Shell overlays (toasts, the on-screen keyboard) are drawn under a native app. Until the compositor
  can put shell parts on top, toasts of native apps appear only when the app is closed.
- Animations when apps open and close.
