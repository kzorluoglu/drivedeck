# DriveDeck

**An open infotainment system for cars, in the style of a Tesla, on Linux.** It boots straight into its
own Wayland compositor, shows the map, a see-through 3D car and the apps, and lets anyone publish apps
from GitHub. Runs on a Raspberry Pi behind the car screen, or in a VM on a Mac.

![Test drive with navigation](docs/media/drive.gif)

## Screens

| | |
|---|---|
| ![Home](docs/media/home.jpg) **Home:** map, the car as an x-ray hologram (no real model, drawn in code), climate and apps in the bar | ![Doors](docs/media/doors.jpg) **The car:** tap it to open the doors, drag to turn it, lights, indicators, brake lights and wipers work |
| ![Controls](docs/media/controls.jpg) **Controls** like in a Tesla: menu left, page right, the car stays in view | ![Colour](docs/media/controls-vehicle.jpg) **Car:** colour of the hologram |
| ![Display](docs/media/controls-display.jpg) **Display:** language, 3D quality, mouse | ![Phone setup](docs/media/controls-phone.jpg) **Set up with the phone:** scan the QR code, enter keys, logins and places on the phone, nothing is typed in the car |
| ![Apps](docs/media/apps.jpg) **Apps:** hold an app and drag it into the bar | ![App Store](docs/media/store.jpg) **App Store:** apps from GitHub, with stars and reviews |
| ![Native app](docs/media/native-app.jpg) **Native Rust app** in the app area, placed by the compositor, with the DriveDeck Kit | ![Chromium](docs/media/browser.jpg) **Chromium** as the browser, private by policy, controlled by the assistant |

## What is in it

- **Own compositor** (Rust, [Smithay](https://github.com/Smithay/smithay)): the shell fills the screen,
  apps get the area the layout gives them and nothing else. OpenGL on a GPU, pixman without one.
- **Web apps and native Rust apps**, published from any GitHub repo. Native apps run in a bubblewrap
  sandbox, both only get the car data their manifest asks for.
- **DriveDeck Kit**: `kit/layout.json` defines zones, sizes, colours and the driving rules, the web
  components and the Rust crate follow it. See [docs/kit.md](docs/kit.md).
- **Voice assistant** through [OpenRouter](https://openrouter.ai): speech recognition, a language model
  with tools (navigation, apps, the browser) and a natural voice, all with one key.
- **Navigation** with OpenStreetMap, turn by turn, lane hints, and a **test drive** that drives the route
  by itself on a desk.
- **Setup from the phone** by QR code: AI key, voice, browser start page and bookmarks, logins, home and
  work.

## Layout

| Path       | What it is                                                                    |
|------------|-------------------------------------------------------------------------------|
| `compositor/` | Wayland compositor (Smithay): shell full screen, native apps in the app area |
| `host/`    | Rust host: window (tao), web view (wry), `drivedeck://` protocol, system bridge, app runtime |
| `ui/`      | The interface: home screen, map, navigation, assistant, built-in apps         |
| `kit/`     | DriveDeck Kit: `layout.json` (zones, size classes, tokens, rules), web components, Rust crate |
| `os/pi/`   | Raspberry Pi setup: boots straight into DriveDeck on tty1                    |
| `os/vm/`   | Debian VM in QEMU to try the Pi setup on a Mac                                 |
| `registry/`| Builds the app catalog from GitHub repos with the topic `drivedeck-app`         |
| `examples/`| Example apps                                                                  |
| `docs/`    | `apps.md`: write and publish an app, `kit.md`: layout, components, rules     |

## Run on a desktop

```bash
cargo run
```

Opens a 1920×720 window (the size of the 12.3 inch Mercedes screen). On Linux you need the WebKitGTK
development packages (`libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev` on Debian/Ubuntu).

Without the compositor native apps open as their own window. On a Linux desktop the compositor also runs
nested in a window: `cargo run -p drivedeck-compositor -- target/debug/drivedeck`.

Environment variables:

- `DRIVEDECK_UI`: UI directory, default `ui` next to the binary or in the repo
- `DRIVEDECK_DATA`: installed apps and caches, default `~/.local/share/drivedeck`
- `DRIVEDECK_CATALOG`: app catalog URL (https:// or file://), default the one on GitHub Pages
- `DRIVEDECK_FULLSCREEN=1`: borderless full screen
- `DRIVEDECK_INIT_JS`: script that runs before the page, e.g. `localStorage.setItem('introSeen','1')`
- `DRIVEDECK_KIT`: kit directory with `layout.json`, default `kit` next to the binary or in the repo

UI errors are printed to the terminal of the host.

## Install on a Raspberry Pi

Raspberry Pi OS Lite (64 bit), then:

```bash
git clone https://github.com/kzorluoglu/drivedeck.git && cd drivedeck
sudo os/pi/install.sh
sudo reboot
```

## Try the Linux system in a VM (Mac)

Debian 13 in QEMU stands in for the Pi and runs the same `os/pi/install.sh`. Needs `brew install qemu`.

```bash
os/vm/run.sh create   # once: downloads Debian (about 400 MB) to ~/.cache/drivedeck-vm
os/vm/run.sh start    # opens the VM window
os/vm/run.sh deploy   # copies the repo in and installs DriveDeck
os/vm/run.sh ssh sudo reboot
```

After the reboot the VM window shows DriveDeck straight away, without a desktop. After code changes run
`deploy` again, then `os/vm/run.sh ssh sudo systemctl restart drivedeck`.

## Try it

- **Test drive:** Controls, Controls page, "Test drive", then search a destination at the top of the map
  and start the navigation. The car drives the route, slows down for turns and stops at the destination.
- **Phone setup:** Controls, Connections, "Set up with your phone". Phone and car (or the Mac) must be in
  the same network. In the VM the QR code points to the Mac (`DRIVEDECK_SETUP_HOST`, port 8640 is
  forwarded).
- **Assistant:** needs the OpenRouter key from the phone setup. Tap the orb in the bar and speak, for
  example "open the browser and look up the weather in Berlin" or "navigate home". Defaults: Claude Haiku
  5.5 for the assistant, Whisper Large v3 Turbo for speech, Gemini 3.8 Flash TTS for the voice, all can
  be changed on the phone page.

## Bridge

The UI talks to the host through `window.TBox` and `window.DriveDeck` (`host/src/bridge.js`): volume
(PipeWire), speech (OpenRouter with a cache, espeak-ng as fallback), the assistant (`host/src/assistant.rs`:
OpenRouter chat and transcription, the microphone), the browser (`host/src/cdp.rs`: DevTools over a pipe,
no port that apps could reach), apps and the phone setup (`host/src/setup.rs`).

## Apps

Anyone can write an app: a web app or a native Rust app in a public GitHub repo with a `drivedeck.json`,
the topic `drivedeck-app` and a release (`app.zip`, or `app-linux-aarch64.zip` for native apps). A GitHub Action (`.github/workflows/registry.yml`) collects them
every hour into `index.json` on GitHub Pages, with stars and checksums. The App Store in the car installs
from there, shows reviews (issues titled `[review]`) and QR codes to star or review from the phone. Apps run
in their own origin, native apps in a bubblewrap sandbox, both only get the car data their manifest asks
for. The compositor places every app in the area the layout gives it, apps cannot draw anywhere else.
Details: [docs/apps.md](docs/apps.md) and [docs/kit.md](docs/kit.md).

## Roadmap

1. GPS (gpsd), updates over the air
2. More app APIs (media, navigation), signed releases
3. Car input: read the controller knob from CAN (socketcan) and map it to focus navigation
4. Own image with Buildroot, read-only root file system, fast boot
5. Compositor: shell overlays above apps, app transitions, two apps side by side

## License

MIT. The car on the screen is drawn in code (`ui/holocar.js`), no model file.
