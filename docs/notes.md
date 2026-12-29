# Notes on Charge

How full the mouse and the headset are: a tiny ring on the Windows taskbar, and two bigger ones when you click it. One program,
no installer, and online only to look for new versions if that's switched on. Written in Rust.

- **Click** the icon for the popup. **Right-click** for Settings, Start with Windows and Quit.
- The tiny ring is the lower of the two that are on. Green from 50, amber from 20, red below.
- One silent message at 15%, once for each discharge.
- Both are asked every 5 minutes and whenever the popup opens. In between it uses no processor time.
- Point at a ring for roughly how many hours of use are left (after 2 hours of use and 3 points gone), or when it was last seen.
- A sleeping mouse keeps its last level. A headset that's off is a ring of dots that says Off.
- Without either of them, ever, the popup has an empty ring for each one it works with, and a button to look again. One that was never there says
  Not found; one that was there before says Unplugged.
- The Cloud Alpha doesn't tell its level while it charges, so then there's only a bolt.
- The icon is put on the taskbar again 5, 15, 45 and 120 seconds after the start, and at every check, as a taskbar that starts later loses it.

## Settings

- **Devices**: show the mouse or the headset (one always stays, and what isn't shown isn't asked), always show the time left.
- **Taskbar icon**: a ring, both rings, or a battery; whose level it shows; where amber and red begin.
- **Messages**: low battery and at how much, when the mouse is full, once more at 5%. Try it shows one.
- **General**: start with Windows, how often to check, check now, sounds (off), reset.

## Devices

- Logitech G Pro X Superlight, through a Lightspeed receiver (046D: C539, C53A, C547, C54D) or by cable (C094, C09B). `src/mouse.rs`
- HyperX Cloud Alpha Wireless, through its dongle (03F0:098D). `src/headset.rs`

They're only asked questions; nothing in them is changed. If one isn't found, what was seen instead is written to `Documents\Charge\seen.txt`, wherever Documents is, and only when that
has changed.

`cargo run --example probe` asks both once, `raw` shows the bare bytes, and `wait 10` keeps asking for ten minutes.

## Where things are

- The last levels are in `%APPDATA%\Charge\charge.json`, and what was chosen is in `settings.json` beside it. `CHARGE_DIR` puts that somewhere else, for testing.
  One that can't be understood stays there as `settings.bad` or `charge.bad`. One that can't be opened is never written over: it's tried again every minute.
- `src/sounds.rs` makes the three sounds. There are no sound files, and messages stay silent during a full-screen game.
- `popup/` is what Charge shares with Mixer: the icon, placing the popup, starting with Windows, movement, colours, lines and fonts.
- `Charge.exe --quit` stops the copy that's running, for putting in a new version.

## Windows' own taskbar, and others

`popup/src/taskbar.rs` finds out whose bar is in use. With Windows' own the popup stays 8 px from it, also on a small screen, from under the ^ arrow, and with a bar that hides by itself or sits on another edge. White parts of the icon turn dark on a light bar. If the icon is under the ^ arrow, one message says so, once ever (`tip-shown` beside the settings). With another bar, such as Smooth, none of that counts: the popup stands on the bar and the icon stays as it was.

`popup/src/watch.rs`: a popup that Windows never gave the focus goes when someone clicks beside it or another program comes to the front. It looks only until it has the focus or is closed.

## Building

`cargo test`, then `cargo build --release`. The program is `target\release\charge.exe`.

Pictures of every page, without a window: `CHARGE_PICTURES=<folder> cargo test pictures -- --ignored`.

Made-up devices for pictures: `cargo build --features pretend`, then set `CHARGE_PRETEND` to two of a level such as `72`, `64+` (charging),
`filling`, `away`, `busy` or `missing`.

If the gnu toolchain finds no matching linker, LLVM-MinGW works when it's told outright:
`RUSTFLAGS="-C link-self-contained=yes -C linker=<llvm-mingw>/bin/x86_64-w64-mingw32-clang.exe -C dlltool=<llvm-mingw>/bin/x86_64-w64-mingw32-dlltool.exe"`.
Leaving out the linker builds a program that stops as soon as it starts.

`cargo run --example make_icon` draws the icon again.

Font: Inter (SIL Open Font License, see `popup/FONT-LICENSE.txt`).

## From voltage to percent

The Superlights say how full they are themselves. Some other Logitech mice only give a voltage, and `src/mouse.rs` has a table for those.
`tools/curve.py` works it out from published data on the usual kind of small battery (Ramadass et al., 2004) with
[PyBaMM](https://github.com/pybamm-team/PyBaMM). While such a mouse charges, only a bolt is shown: the charger lifts the voltage, so it would
read as fuller than it is. Such a mouse never says that it's full either.

In the moving picture on the page, the app's own code drew its windows, with made-up content. The desktop, pointer and captions were drawn around them, and some waits are shorter than in real life. It isn't a recording of a screen.

## New versions

Off until someone switches on "Tell me about new versions" on the About page. While it's off nothing is ever asked. Switched on it asks
GitHub right away and then once a day, or again after an hour if it couldn't be reached, for one small text beside the newest release,
`update.txt`. GitHub sees the name Charge and an address, as with any download, and nothing else.

- `renew/` does the work and has no window code: looking, getting, checking, putting in place. `popup/src/notice.rs` is what's seen: a
  dot on the icon, a badge on the popup's corner, the page it opens, a line in the menu, and the card and switch on the About page.
  Both are the same in every app.
- Leaving the badge alone changes nothing. **Later** hides it for that version; the menu and the About page still have the update. The
  badge comes back with the next version.
- `update.txt` says the version, the size and the SHA-256 of the program, and is signed (ECDSA, P-256, by Windows' own code). The public
  half of the key is `KEYS` in `renew/src/lib.rs`. The other half is only on the PC that makes the releases, where Windows doesn't give
  it out. Another app's text, an older version, or a text or program with one bit changed is refused before anything is run. Windows'
  virus scanner sees it too.
- The new program is put beside the old one, the settings are copied to `previous`, and the two change names. If the new one doesn't say
  within a minute that it has started, the old one and its files come back. Otherwise the old one stays as `Charge (previous).exe`.

A release, on the PC with the key:

1. The tag `v0.4.0` makes GitHub test, build and put up a draft, which nobody else sees. The build's log has the SHA-256 of `Charge.exe`.
2. Download `Charge.exe` from the draft and compare: `Get-FileHash Charge.exe` has to say the same as the log.
3. Sign it with the tool there, which writes `update.txt`, and upload that to the draft.
4. Only then publish the draft as the latest release. Apps look at the latest one only, and one without `update.txt` tells nobody anything.

`cargo test -p renew --features renew/trial` runs the whole of it with programs that take each other's place. With that feature
`RENEW_FROM` and `RENEW_KEY` say whom to ask and which key counts; the real program doesn't have it.
