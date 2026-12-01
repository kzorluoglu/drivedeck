# DriveDeck

A Tesla-style car infotainment system on Linux. A small Rust host shows a web UI full screen and gives it
access to the system (volume, speech, later CAN, GPS and apps). The UI is plain HTML/JS, with three.js for
the 3D car and Leaflet for the map.

Earlier versions were an Android launcher for the Carlinkit CPC200 T-Box. That code is kept in git:
branch `main` (WebView app, v3.1) and tag `android-final` (Kotlin/Compose rewrite).

## Layout

| Path       | What it is                                                                    |
|------------|-------------------------------------------------------------------------------|
| `host/`    | Rust host: window (tao), web view (wry), `drivedeck://` protocol, system bridge |
| `ui/`      | The interface: home screen, map, navigation, assistant, built-in apps         |
| `os/pi/`   | Raspberry Pi setup: boots straight into DriveDeck in the cage kiosk compositor  |
| `os/vm/`   | Debian VM in QEMU to try the Pi setup on a Mac                                 |
| `registry/`| Builds the app catalog from GitHub repos with the topic `drivedeck-app`         |
| `examples/`| Example apps                                                                  |
| `docs/`    | `apps.md`: how to write and publish an app                                    |

## Run on a desktop

```bash
cargo run
```

Opens a 1920×720 window (the size of the 12.3 inch Mercedes screen). On Linux you need the WebKitGTK
development packages (`libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev` on Debian/Ubuntu).

Environment variables:

- `DRIVEDECK_UI`: UI directory, default `ui` next to the binary or in the repo
- `DRIVEDECK_DATA`: installed apps and caches, default `~/.local/share/drivedeck`
- `DRIVEDECK_CATALOG`: app catalog URL (https:// or file://), default the one on GitHub Pages
- `DRIVEDECK_FULLSCREEN=1`: borderless full screen
- `DRIVEDECK_INIT_JS`: script that runs before the page, e.g. `localStorage.setItem('introSeen','1')`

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

## Bridge

The UI talks to the host through `window.TBox` (`host/src/bridge.js`). Implemented so far: `appVersion`,
`getVolume`, `getMaxVolume`, `setVolume` (PipeWire on Linux), `speak` and `setSpeechLanguage` (espeak-ng).
Features whose bridge calls are missing (browser, OBD, pairing, updates) hide themselves.

## Apps

Anyone can write an app: a web app in a public GitHub repo with a `drivedeck.json`, the topic
`drivedeck-app` and an `app.zip` release. A GitHub Action (`.github/workflows/registry.yml`) collects them
every hour into `index.json` on GitHub Pages, with stars and checksums. The App Store in the car installs
from there, shows reviews (issues titled `[review]`) and QR codes to star or review from the phone. Apps run
in their own origin and only get the car data their manifest asks for. Details: [docs/apps.md](docs/apps.md).

## Roadmap

1. Port the rest of the bridge: GPS (gpsd), assistant (speech input, LLM), updates
2. More app APIs (media, navigation), signed releases
3. Car input: read the controller knob from CAN (socketcan) and map it to focus navigation
4. Own image with Buildroot, read-only root file system, fast boot
5. Own Wayland compositor (Smithay) for the Tesla layout with apps side by side

## License

MIT. The 3D car models are by Kenney (CC0), see `ui/models/LICENSE-kenney.txt`.
