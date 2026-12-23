# Lucarne

A small native macOS app, written in Rust, that shows a preview of each window when
you point at an app in the Dock. Click a preview to go straight to that window.

![Three window previews above the Dock](docs/lucarne.png)

**[lucarne.toevenstay.com](https://lucarne.toevenstay.com/en/)** · [Français](README.fr.md)

## Install

macOS 14.4 or later, Apple Silicon:

```sh
curl -fsSL https://lucarne.toevenstay.com/install.sh | sh
```

Or download [Lucarne.dmg](https://github.com/ToEvenStay/lucarne/releases/latest/download/Lucarne.dmg)
and drag Lucarne to Applications. The app is not signed with a paid Apple developer
account, so macOS blocks the first launch of a copy downloaded in a browser: allow
it in System Settings, Privacy & Security, "Open Anyway".

On first launch, Lucarne asks for two permissions:

- **Accessibility**, to see which Dock icon you point at and to bring up, minimize or
  close the window you pick.
- **Screen Recording**, to draw the previews. Without it, you get the app icon and the
  window titles.

After an update, macOS may ask for both again: without a paid certificate, it treats
each version as a new app. If a permission is on but has no effect, remove Lucarne
from the list with the − button, then allow it again.

## What it does

- **Preview**: point at a Dock icon to see the app's windows, including minimized ones,
  full-screen ones and those on other desktops.
- **Switch**: click a preview. Lucarne changes desktop or restores the window if needed.
- **Tidy up**: close or minimize a window from its preview. A middle click closes it.
- **Control the music**: previous, pause and next for Spotify and Music, right in the
  preview. macOS asks for your permission the first time you click the controls.
- **Settings**, in the menu bar icon: preview size, previews for apps with a single
  window (off by default), open at login.

Clicking a Dock icon still does what it always did.

No account, no analytics, no network access. Previews stay in memory and are never saved.

## Limits

- macOS has no public way to capture a minimized window or to switch to a window on
  another desktop. Lucarne uses private system functions for this, so it cannot be on
  the App Store, and a macOS update may break some of it.
- A window on another desktop that Lucarne has never seen up close can be opened, but
  not closed or minimized, from its preview.
- Background tabs do not get their own preview.

## Build

    cargo test
    ./paquet/creer-app.sh            # dist/Lucarne.dmg
    ./paquet/creer-app.sh --local    # dist/Lucarne.app, signed with your own certificate

You need [Rust](https://rustup.rs) and the Xcode command line tools. With `--local`,
macOS keeps the permissions from one build to the next. Code comments are in French.

`Lucarne.app/Contents/MacOS/lucarne --list` prints the windows Lucarne sees, which
helps when one is missing.

| File | Role |
| --- | --- |
| `src/app.rs` | When to open, refresh and close the panel; the menu |
| `src/dock.rs` | Which Dock icon is pointed at |
| `src/windows.rs` | Lists, captures, focuses and closes windows |
| `src/sky.rs` | Private functions, looked up at run time |
| `src/ax.rs` | Safe wrapper around the accessibility API |
| `src/layout.rs` | Arranges the previews, with its tests |
| `src/board.rs`, `src/panel.rs` | Draw the previews and the floating panel |
| `src/media.rs` | Current track and controls for Spotify and Music |
| `src/permissions.rs` | The two permissions and their window |
| `site/` | The website, a static Cloudflare Worker |

## License

[MIT](LICENSE)
