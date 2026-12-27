# Notes on Charge

## Using it

- **Click** the icon for the popup. **Right-click** for Start with Windows and Quit.
- The tiny ring is the lower of the two that are on. Green from 50, amber from 20, red below.
- One silent message at 15%, once for each discharge.
- Both are asked every 5 minutes and whenever the popup opens. In between it uses no processor time.
- Point at a ring for roughly how many hours of use are left (after 2 hours of use and 3 points gone), or when it was last seen.
- A sleeping mouse keeps its last level.
- The Cloud Alpha doesn't tell its level while it charges, so then there's only a bolt.

## Devices

- Logitech G Pro X Superlight and Superlight 2, through a Lightspeed receiver (046D: C539, C53A, C547, C54D) or by cable (C094, C09B). `src/mouse.rs`
- HyperX Cloud Alpha Wireless, through its dongle (03F0:098D). `src/headset.rs`

They're only asked questions; nothing in them is changed. If one isn't found, what was seen instead is written to `Documents\Charge\seen.txt`.

`cargo run --example probe` asks both once, `raw` shows the bare bytes, and `wait 10` keeps asking for ten minutes.

## Where things are

- The last levels are in `%APPDATA%\Charge\charge.json`. `CHARGE_DIR` puts that somewhere else, for testing.
- `popup/` is what Charge shares with Mixer: the icon, placing the popup, starting with Windows, movement, colours, lines and fonts.
- `Charge.exe --quit` stops the copy that's running, for putting in a new version.

## Building

`cargo test`, then `cargo build --release`. The program is `target\release\charge.exe`.

Made-up devices for pictures: `cargo build --features pretend`, then set `CHARGE_PRETEND` to two of a level such as `72`, `64+` (charging),
`filling`, `away`, `busy` or `missing`.

If the gnu toolchain finds no matching linker, LLVM-MinGW works when it's told outright:
`RUSTFLAGS="-C link-self-contained=yes -C linker=<llvm-mingw>/bin/x86_64-w64-mingw32-clang.exe -C dlltool=<llvm-mingw>/bin/x86_64-w64-mingw32-dlltool.exe"`.
Leaving out the linker builds a program that stops as soon as it starts.

`cargo run --example make_icon` draws the icon again.

## From voltage to percent

The Superlights say how full they are themselves. Some other Logitech mice only give a voltage, and `src/mouse.rs` has a table for those.
`tools/curve.py` works it out from published data on the usual kind of small battery (Ramadass et al., 2004) with
[PyBaMM](https://github.com/pybamm-team/PyBaMM). While such a mouse charges, only a bolt is shown: the charger lifts the voltage, so it would
read as fuller than it is.
