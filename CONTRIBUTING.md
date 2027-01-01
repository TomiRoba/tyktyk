# Contributing

Bug reports, ideas and pull requests are welcome.

## Code map

| File | What it does |
| --- | --- |
| `src/app.rs` | Tray, hotkeys, single instance, update schedule |
| `src/overlay.rs` | The pointer window; its thread exists only while the hand is on |
| `src/motion.rs` | Animation maths, no Windows code |
| `src/art.rs` | Every drawing, as vectors |
| `src/canvas.rs` | Drawing on the screen |
| `src/presentation.rs` | The mouse hook for presentation mode |
| `src/settings.rs`, `src/setup.rs` | Settings window; installer and uninstaller |
| `src/sound.rs`, `src/update.rs` | Sounds; self-update |

## Before a pull request

```
cargo test
cargo build --release
```

Idle must stay free: with the mouse still, the app should use no CPU.

Changed a drawing? `cargo run --example artsheet -- sheet.png` renders them all. `cargo run --release --example media -- out` redraws the README pictures. `TYKTYK_LANG=en` or `ru` forces the interface language.

With the GNU toolchain, keep the build folder on a path with Latin letters only; its linker fails on others.

## Releasing

1. Raise `version` in `Cargo.toml` and describe the changes in `CHANGELOG.md`.
2. Push a tag with the same number, such as `v0.3.0`.

GitHub Actions builds and publishes it, and installed copies update themselves.
