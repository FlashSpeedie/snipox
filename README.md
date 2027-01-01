<img src="docs/images/icon.png" width="88" alt="Snipox icon">

# Snipox

Take a screenshot, mark it up, then copy or save it.

> The idea comes from [Flameshot](https://github.com/flameshot-org/flameshot). Snipox is a small new program written in Rust. It uses no Flameshot code, and the Flameshot team has nothing to do with it.

![A picture with an arrow, a box, text and a hidden part](docs/images/main.png)

## What it does

- Snip part of the screen, one window or the whole screen
- Pen, arrow, box, text, highlighter and crop
- Hide private parts with a solid block, which cannot be undone in the saved file the way a blur sometimes can
- Undo and redo
- Copy, or save as PNG or JPEG
- Never goes online

## Install on Windows

Download `snipox-windows-x64.zip` from [Releases](https://github.com/FlashSpeedie/snipox/releases), unzip it and run `snipox.exe`. It is not code-signed, so Windows may warn you the first time. 

## Shortcuts

| Keys | Action |
|---|---|
| `Ctrl+C` | Copy the picture |
| `Ctrl+S` | Save |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |

You can also start it with a picture or an area: `snipox photo.png`, `snipox --region 0,0,800,600`, `snipox --window "Calculator"`.

## Build it yourself

You need [Rust](https://rustup.rs) and, on Windows, the Visual Studio C++ build tools.

```
git clone https://github.com/FlashSpeedie/snipox
cd snipox
cargo build --release
cargo test --workspace
```

## Measured speed

| | |
|---|---|
| Window is visible after | 0.6 seconds |
| Memory after 5 seconds | 30 MB |
| Program | 9.2 MB |
| Download | 3.9 MB |

Version 0.1.0 from the Releases page, on a 2015 laptop processor (Intel i7-6820HQ) with Windows 11. The time is the middle of 5 starts; the very first start took longer. Memory is the middle of 3.

## Honest limits

- No global hotkey: open Snipox first, then press **New snip**.
- Snips one screen at a time. Move the Snipox window to the screen you want.
- Some protected windows, such as films in streaming apps, come out black.
- Only tested on Windows 11.

## Licence

[MIT](LICENSE). The libraries it uses keep their own licences.
