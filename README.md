<div align="center">

<img src="assets/banner.png" alt="TykTyk: a hand on a stick that taps along with every click" width="100%">

<br><br>

[![Latest release](https://img.shields.io/github/v/release/TomiRoba/tyktyk?color=E8305B&label=release)](https://github.com/TomiRoba/tyktyk/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/TomiRoba/tyktyk/ci.yml?branch=main&label=CI)](https://github.com/TomiRoba/tyktyk/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-1E1738)](LICENSE)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-3B82F6)

### [Download for Windows](https://github.com/TomiRoba/tyktyk/releases/latest/download/TykTyk-Setup.exe)

[Changelog](CHANGELOG.md) · [Русский](README.ru.md)

</div>

![Demo: the hand taps faster and faster, then circles a bar on a chart](assets/demo.gif)

TykTyk swaps your mouse pointer for a hand on a long stick. It leans into every move and pokes whatever you click. Handy for demos, lessons and calls where people keep losing your cursor.

## Features

- **It taps with you.** Click faster and the swings get bigger, the comic bursts louder. Your clicks still work as usual.
- **Draw on the screen.** Hold the right button, press the left one, and sketch over anything.
- **Presentation mode.** Clicks only tap and never reach your apps, so a stray click can't skip a slide.
- **Your style.** Five pointers, any colour, five sizes, and a mood slider from gentle to unhinged.
- **Sounds.** Knock, pop, or an audio file of your own.
- **Stays out of the way.** Fades out when the mouse rests (after six seconds, or as long as you choose), lives in the tray, follows you across monitors, updates itself.

![Five pointers: hand, rocket, middle finger, arrow, star](assets/pointers.png)

## Controls

| Action | How |
| --- | --- |
| Show or hide the hand | `Ctrl` `Alt` `P`, or click the tray icon |
| Start drawing | With the hand on: hold the right button, press the left |
| Line thickness | Mouse wheel while drawing |
| Draw / finish | Left button / right button or `Esc` |
| Presentation mode | `Ctrl` `Alt` `T` |
| Menu and settings | Right-click the tray icon |

Both shortcuts can be changed in Settings.

## Install

<img src="assets/setup-en.png" alt="Installer with a folder picker and four options" width="520">

Run `TykTyk-Setup.exe`, pick a folder, done. No administrator rights needed. To remove it, use Windows Settings → Apps.

> [!NOTE]
> The exe has no paid code-signing certificate, so SmartScreen may warn you the first time: **More info → Run anyway**. Each release lists its SHA-256 in `latest.txt`.

## Light on your PC

One file under 1 MB, no browser engine inside. Frames are drawn only while the hand moves.

| State | CPU, one core | Memory |
| --- | --- | --- |
| Hand off, sitting in the tray | 0% | 3–5 MB |
| Hand on, mouse still | 0% | about 7 MB |
| Mouse moving | about 17% | about 7 MB |

<sub>Measured on one Windows 11 machine at 1920×1080 with version 0.1.0.</sub>

## Settings

<img src="assets/settings-en.png" alt="Settings window" width="720">

The interface is in English or Russian, following your Windows language.

## Good to know

- On Zoom, Meet or OBS, share your **entire screen**. Sharing a single window leaves the hand out.
- Over the Start menu the hand still taps, but without the bursts. Over apps running as administrator you get the normal cursor back: Windows does not let other programs draw there.

## Build from source

```
git clone https://github.com/TomiRoba/tyktyk
cd tyktyk
cargo build --release
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the code map and the release steps.

## Credits

Inspired by the idea behind [Pokey](https://pokeyapp.com/) for macOS. TykTyk is an independent project and is not affiliated with it. All code, drawings and sounds here are its own.

Released under the [MIT license](LICENSE).
