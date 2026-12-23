<div align="center">

# Nazarick Cursor

**Animated Ainz Ooal Gown cursors for Windows and the web, with spell effects written in Rust.**

[![Release](https://img.shields.io/github/v/release/Kushisusumita/nazarick-cursor?color=c81e1e)](https://github.com/Kushisusumita/nazarick-cursor/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/Kushisusumita/nazarick-cursor/build.yml)](https://github.com/Kushisusumita/nazarick-cursor/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-e8a33d)](LICENSE)

<img src="docs/preview.webp" alt="Ainz casting a super-tier spell next to all 17 animated cursors" width="880">

</div>

## Install

### Windows

Run in PowerShell, no admin rights needed:

```powershell
irm https://raw.githubusercontent.com/Kushisusumita/nazarick-cursor/main/install.ps1 | iex
```

Or download the [latest release](https://github.com/Kushisusumita/nazarick-cursor/releases/latest), extract it and run `Install.cmd`. The program is not code-signed, so SmartScreen may ask for confirmation.

To remove it, open **Settings → Apps → Overlord - Ainz Regalia**. Your previous cursors come back.

### Browser extension

Browsers draw the zoom-in and zoom-out cursors themselves, so a Windows scheme cannot change them. The extension does.

1. Download and extract [`nazarick-cursor-extension.zip`](https://github.com/Kushisusumita/nazarick-cursor/releases/latest/download/nazarick-cursor-extension.zip).
2. **Chrome, Edge, Brave, Opera:** open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and pick the folder.
3. **Firefox 140 or later:** open `about:debugging#/runtime/this-firefox`, click **Load Temporary Add-on** and pick `manifest.json`. It stays until Firefox restarts, because the extension is not signed yet.

### Website

Add [`nazarick.js`](https://github.com/Kushisusumita/nazarick-cursor/releases/latest/download/nazarick.js) to your site:

```html
<script src="nazarick.js"></script>
<script>Nazarick.mount({ size: 48 })</script>
```

See the [options and cursor names](web/README.md).

## Spells

| Action | Effect |
| --- | --- |
| Move | Gold and crimson trail |
| Click | Rune seal |
| Double-click | Two counter-rotating seals with a flash |
| Hold for 1–2 s and release | Ainz casts super-tier magic |
| Drag | Twin ruby ribbons |
| Right-click, middle-click, scroll | Collapse, pulse, chevrons |

## Features

- 17 cursors, 48 frames each, drawn for 32, 48, 64 and 96 px
- Ruby tray icon: pause, switch effects, change cursor size
- No hooks, no network access, nothing recorded
- Zoom cursors for Chromium browsers and Firefox
- Web version in a single file with no dependencies

## Build

```powershell
cd windows/effects
cargo build --release
```

Place `NazarickFX.exe` next to `assets/*.png` and the `cursors` folder, then run `NazarickFX.exe install`.

## License

Code and original files: [MIT](LICENSE). Unofficial fan project, not affiliated with the creators of *Overlord*. The characters belong to their respective owners.
