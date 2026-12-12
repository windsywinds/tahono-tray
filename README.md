
<div align="center">

[![Releases][releases-shield]][releases-url] [![Issues][issues-shield]][issues-url]

[![Contributors][contributors-shield]][contributors-url] [![Forks][forks-shield]][forks-url] [![Stargazers][stars-shield]][stars-url]

</div>

<div align="center">

# Tahono Tray

</div>

Tahono Tray is a Windows desktop app for quickly switching between audio output devices, built using Tauri 2 with Tailwind CSS. Useful for users who often switch between multiple audio devices such as headphones or speakers.

![Tahono Tray Screen Shot][preview-screenshot]



## Features

- Click on the icon in the tray to cycle between all selected devices
- Create keyboard shortcuts to either cycle between, or switch to all selected devices


## Development

### Requirements

- Windows 10 or later
- Rust stable with the MSVC toolchain
- Microsoft C++ Build Tools and WebView2 Runtime
- Tauri CLI and Trunk
- The `wasm32-unknown-unknown` Rust target

See the [Tauri Windows prerequisites](https://tauri.app/start/prerequisites/) for platform setup. Install the Rust target and project tools if they are not already installed:

```powershell
rustup target add wasm32-unknown-unknown
cargo install tauri-cli --version "2.11.2" --locked
cargo install trunk --version "0.21.14" --locked
```

### Run locally

From the repository root, start the desktop app in development mode:

```powershell
cargo tauri dev
```

Tauri starts the Trunk development server and launches the app. Since the window is hidden on startup, open the system-tray menu and choose **Show**.

To build only the frontend into `dist/`, run:

```powershell
trunk build
```

If you change Tailwind styles in `src/input.css`, install the npm dependencies and regenerate the checked-in CSS before building:


### Run tests

Run all workspace tests before submitting changes:

```powershell
cargo test --workspace --all-targets
```


```powershell
npm install
npm exec tailwindcss -- -i src/input.css -o src/output.css
```

### Create a release build

Build the Windows app and installer bundles from the repository root:

```powershell
cargo tauri build
```

The executable is written to `target/release/tahono_tray.exe`. Installer bundles are written under `target/release/bundle/`.

Local and non-release builds report version `0.0.0`.



<!-- MARKDOWN LINKS & IMAGES -->
<!-- https://www.markdownguide.org/basic-syntax/#reference-style-links -->
[preview-screenshot]: https://windsywinds.github.io/thumbnails/tahonotraythumb.png
[contributors-shield]: https://img.shields.io/github/contributors/windsywinds/tahono-tray
[contributors-url]: https://github.com/windsywinds/tahono-tray/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/windsywinds/tahono-tray
[forks-url]: https://github.com/windsywinds/tahono-tray/network/members
[stars-shield]: https://img.shields.io/github/stars/windsywinds/tahono-tray
[stars-url]: https://github.com/windsywinds/tahono-tray/stargazers
[issues-shield]: https://img.shields.io/github/issues/windsywinds/tahono-tray
[issues-url]: https://github.com/windsywinds/tahono-tray/issues
[releases-shield]: https://img.shields.io/github/v/release/windsywinds/tahono-tray
[releases-url]: https://github.com/windsywinds/tahono-tray/releases
[license-shield]: https://img.shields.io/github/license/windsywinds/tahono-tray
[license-url]: https://github.com/windsywinds/tahono-tray/blob/master/LICENSE.txt