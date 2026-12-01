# Writing a DriveDeck app

A DriveDeck app is a small web app (HTML, CSS, JavaScript) or a native Rust app in a public GitHub
repository. This page covers web apps and publishing, [kit.md](kit.md) the layout, the components and
native apps. The store in the car
lists every repository with the topic `drivedeck-app`, shows its stars and reviews and installs its latest
release. There is no sign-up and no review queue.

## 1. Files

```
my-app/
  drivedeck.json   manifest, required
  index.html       entry page
  icon.svg         icon, square, optional
```

`drivedeck.json`:

```json
{
  "id": "io.github.yourname.weather",
  "name": "Weather",
  "version": "1.0.0",
  "description": "Forecast for the next hours along the route.",
  "entry": "index.html",
  "icon": "icon.svg",
  "color": "#2f6fed",
  "permissions": ["location"],
  "parkedOnly": false,
  "sizeClasses": ["regular", "split"]
}
```

- `id`: lowercase letters, digits, dots and dashes, 3 to 64 characters. Use your GitHub name in it, the
  first repository that registers an id keeps it.
- `version`: shown in the store, an installed app gets "Update" when the catalog has another version.
- `permissions`: what the app may ask the car for, see below. The store shows them before installing.
- `parkedOnly`: true for games and video, the app then only opens while the car stands still.
- `sizeClasses`: where the app may be shown (`regular`, `split`, `full`), see [kit.md](kit.md).
- `type`: `web` (default) or `native`, native apps also need `exec`, see [kit.md](kit.md).

The app is shown in the app area of its size class, controlled by touch or by the rotary knob (focus
moves between buttons and links, so use real `<button>` elements). Include the kit to get the car's look
and the driving rules for free:

```html
<link rel="stylesheet" href="/drivedeck-kit.css">
<script src="/drivedeck-kit.js"></script>
```

## 2. Talking to the car

Include the SDK, the car serves it to every app:

```html
<script src="/drivedeck-sdk.js"></script>
<script>
  const car = await drivedeck.vehicle();   // { speed: 48, moving: true }
</script>
```

| Call                         | Permission | Returns                                   |
|------------------------------|------------|-------------------------------------------|
| `drivedeck.toast(text)`      |            | shows a short message                     |
| `drivedeck.language()`       |            | `"de"`, `"tr"` or `"en"`                  |
| `drivedeck.driving()`        |            | `{ moving }`, true while the car drives   |
| `drivedeck.close()`          |            | closes the app window                     |
| `drivedeck.vehicle()`        | `vehicle`  | `{ speed, moving }`, speed in km/h        |
| `drivedeck.location()`       | `location` | `{ lat, lng }` or `null`                  |
| `drivedeck.speak(text)`      | `speech`   | reads the text aloud                      |

Every call returns a promise. A call without the permission fails with an error.

Each app runs in its own origin (`ddapp://<id>/`): `localStorage` and IndexedDB belong to the app alone,
and it cannot reach the DriveDeck interface or other apps. `fetch` to the internet works as in a browser,
so the server has to allow CORS.

## 3. Try it without publishing

```bash
node registry/build.mjs --local path/to/folder-with-apps /tmp/catalog/index.json
DRIVEDECK_CATALOG=file:///tmp/catalog/index.json cargo run
```

Every subfolder with a `drivedeck.json` becomes an app in the store. `examples/hello` is a complete example.

## 4. Publish

1. Push the app to a public GitHub repository, `drivedeck.json` at the root.
2. Add the topic `drivedeck-app` to the repository (About → Topics).
3. Zip the app files (manifest at the root of the zip, not in a subfolder) and attach the zip as
   `app.zip` to a GitHub release: `cd my-app && zip -r ../app.zip . && gh release create v1.0.0 ../app.zip`
4. The catalog is rebuilt every hour. After that the app is in the store of every car.

For an update, raise `version`, make a new release with a new `app.zip`.

## Reviews and stars

Stars are the stars of the repository. Reviews are issues in the repository whose title starts with
`[review]`. In the car the store shows both and has QR codes, so people can give a star or write a review
on their phone.
