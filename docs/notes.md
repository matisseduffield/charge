# Notes on Charge

How full your mice, headsets and game controllers are: a tiny ring on the Windows taskbar, and a bigger one for each when you click it. One program,
no installer, and online only to look for new versions if that's switched on. Written in Rust.

- **Click** the icon for the popup. **Right-click** for Settings, Start with Windows and Quit.
- The tiny ring is the lowest of those that are on. Green from 50, amber from 20, red below.
- With the number in it, it's drawn on whole dots to stay sharp at that size (`src/digits.rs`). If the lowest is a controller that only knows four steps, the ring stays
  empty inside, as a number would be made up.
- The icon can be switched off. Opening Charge again opens the popup then, and that has a button for the menu. Messages come as before.
- One silent message at 15%, once for each discharge.
- They're asked every 5 minutes, whenever the popup opens, and two seconds after something was plugged in or out or the PC woke up. In between it uses no
  processor time.
- Point at a ring for roughly how many hours of use are left (after 2 hours of use and 3 points gone), or when it was last seen.
- A sleeping mouse keeps its last level. A headset that's off is a ring of dots that says Off.
- With three or more, two have a large ring: the mouse in use and the headphones that Windows plays through. The rest stand on lines below, nine in all.
  One of a kind is called Mouse or Headset, several go by their names.
- A controller has a line below the two rings, or the second ring if there's no headset or no mouse. Off, the last one stays there and says Off. One on a
  cable without a battery never comes up.
- Press one for its last seven days, from midnight to midnight, today on the right. The arrow or Escape goes back. One point an hour is kept, in `charge.json`,
  and nothing older than a week.
- Without any, the popup has two empty rings and a button to look again. One that's gone says Unplugged, but only if nothing else of its kind is
  there. After two months it's forgotten.
- The Cloud Alpha doesn't tell its level while it charges, so then there's only a bolt.
- Most devices go by their battery's voltage, which the cable lifts at once: 76% becomes 91% in a second, and 87% when it's out again. So on the cable, and for
  20 minutes after, the level goes up by a point a minute at most, from the last one before it. A charge that nobody saw, such as while the PC was off, counts at once.
- The icon is put on the taskbar again 5, 15, 45 and 120 seconds after the start, and at every check, as a taskbar that starts later loses it.

## Settings

- **Devices**: which ones are shown (one always stays, and what isn't shown isn't asked), always show the time left. "Something missing? Tell us" opens
  a new issue on GitHub in the browser, with the numbers of the mice and headsets that are plugged in already filled in. Charge itself sends nothing.
- **Taskbar icon**: a ring, the same with the level written in it, both kinds as two rings, or a battery; whose level it shows; whether it's on the taskbar at all; where amber and red begin.
- **Messages**: low battery and at how much, when something is full, once more at 5%. Try it shows one.
- **General**: start with Windows, how often to check, check now, sounds (off), reset.

## Devices

[devices.md](devices.md) has them all; `cargo run --example devices > docs/devices.md` writes it from the lists in the code. Only the G Pro X Superlight
(`src/logitech.rs`) and the Cloud Alpha Wireless (`src/headset.rs`) were tried on the real thing. The rest is written from what others found
out, and tested with made-up answers.

- `src/find.rs` looks for everything that's plugged in or connected, and `src/family.rs` is what the lists have in common: for each maker's number and
  product number, which path to ask on and how. Each maker has a file.
- `src/listed.rs` keeps the list of what's plugged in from one check to the next, as looking at each device anew is most of the work. They're looked at again when Windows
  has other paths than before, when something went wrong, when someone presses Look again, and at least once an hour.
- `src/bluetooth.rs` and `src/windows.rs` look up what Windows itself was told by Bluetooth devices. `src/standard.rs` reads the battery field of the
  USB standard.
- A model is only asked if its number is on a list, and only what's written down about it. `tests/questions.txt` has the first thing that's sent to each
  family, and a test fails if anything else goes out. Those that would have to be switched over first are left out.
- `src/controller.rs` has the controllers. PlayStation and Switch ones are only listened to for a moment; by Bluetooth they leave the battery out until Steam or a game
  has switched them over, which Charge doesn't do, so until then it says On. For those that Windows takes for an Xbox controller it's what XInput says, in four steps, and
  nothing for Razer's, which always say they're nearly empty. If Bluetooth has the same one to the percent, that counts. A made-up controller, such as one of ViGEm's, is left out.
- `src/settle.rs` keeps a level from jumping on the cable. `family::hides_charging` lists those that never say whether they charge. By Bluetooth Windows doesn't say so
  either, and there a level that jumps is shown as it is, as someone may have put a fresh battery in.
- `src/week.rs` keeps the last seven days.
- `src/using.rs` finds out which are in use, and only looks if there are several of a kind. For headphones that's Windows' own output, or whatever else is
  being played on if that belongs to no headset, as with Sonar. For a mouse, Windows says which one moved while it's on its way to the icon: only which, not
  where to, and it stops listening after the first. If neither can be told it stays as it was, and a headset that's off makes room for one that's on.
- `src/keep.rs` makes sure that a mouse on its cable and the same mouse behind its receiver are one, and remembers each by name.
- A few headsets lose their connection when they're asked often. Those are asked every five minutes at most.

They're only asked questions; nothing in them is changed. If nothing's found or one won't answer, what was seen instead is written to
`Documents\Charge\seen.txt`, wherever Documents is, and only when that has changed.

Whose work it's built on: [HeadsetControl](https://github.com/Sapd/HeadsetControl), [Solaar](https://github.com/pwr-Solaar/Solaar),
[openrazer](https://github.com/openrazer/openrazer), [rivalcfg](https://github.com/flozz/rivalcfg), [ckb-next](https://github.com/ckb-next/ckb-next),
[g-helper](https://github.com/seerge/g-helper), [BatteryHub](https://github.com/krisgfx9/Wireless-Device-Battery-Monitor), OpenMouse,
Linux's drivers for PlayStation and Switch controllers,
[mow](https://github.com/korkje/mow), and santeri3700's notes on the Pulsefire Dart. They found out how these devices answer. No code of theirs is in Charge; the list of
Razer's mice is from [razer-battery-report](https://github.com/xzeldon/razer-battery-report) (MIT).

`cargo run --example probe` asks everything once, `raw` shows the bare bytes of those two, and `wait 10` keeps asking for ten minutes.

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

Made-up devices for pictures: `cargo build --features pretend`. It calls itself ChargePretend, so it runs beside the real one with files of its own
(`CHARGEPRETEND_DIR` puts them somewhere else), and `--quit` only ends itself. Set `CHARGE_PRETEND` to two of a level such as `72`, `64+` (charging),
`filling`, `away`, `busy` or `missing`, or to any number of `mouse/MX_Master_3S/72`, `headset/Arctis_7/38+` and `controller/DualSense/65`. A controller can also be `on`, `empty`, `low`, `medium` or `full`. A star at the end, as in `headset/Arctis_7/38*`, is for the one
that Windows plays through.

If the gnu toolchain finds no matching linker, LLVM-MinGW works when it's told outright:
`RUSTFLAGS="-C link-self-contained=yes -C linker=<llvm-mingw>/bin/x86_64-w64-mingw32-clang.exe -C dlltool=<llvm-mingw>/bin/x86_64-w64-mingw32-dlltool.exe"`.
Leaving out the linker builds a program that stops as soon as it starts.

`cargo run --example make_icon` draws the icon again.

Font: Inter (SIL Open Font License, see `popup/FONT-LICENSE.txt`).

## From voltage to percent

The Superlights say how full they are themselves. Some other Logitech mice only give a voltage, and `src/logitech.rs` has a table for those.
`tools/curve.py` works it out from published data on the usual kind of small battery (Ramadass et al., 2004) with
[PyBaMM](https://github.com/pybamm-team/PyBaMM). While such a mouse charges, only a bolt is shown: the charger lifts the voltage, so it would
read as fuller than it is. Such a mouse never says that it's full either.

In the moving picture on the page, the app's own code drew its windows, with made-up content. The desktop, pointer and captions were drawn around them, and some waits are shorter than in real life. It isn't a recording of a screen.

## What's new

`CHANGELOG.md` has every version, newest first. It's written once and used three times: About shows the line below the newest heading,
GitHub's release has the whole entry, and `update.txt` gets its short lines from it.

- The heading is `## 0.0.0 · 1 January 2027`, and the line below it says the main thing in at most 60 characters, without markdown.
- Then what someone notices, a line each, about five at most. New things first.
- Small faults aren't listed one by one: "Bug fixes and improvements" covers them. One gets its own line only if people ran into it, or have to do something.

## New versions

A card above the popup asks once how someone wants them: automatically, only to be told, or not at all. Until there's an answer, and after a
no, GitHub is never asked for anything. The About page has a switch for each, and resetting the settings brings the card back. Someone who
answered in Kit isn't asked again here, and a copy from the Microsoft Store has neither card nor switches. With either switch on it asks
GitHub right away and then once a day, or again after an hour if it couldn't be reached, for one small text beside the newest release,
`update.txt`. GitHub sees the name Charge and an address, as with any download, and nothing else.

- `renew/` does the work and has no window code: looking, getting, checking, putting in place. `popup/src/notice.rs` is what's seen: a
  dot on the icon, a badge on the popup's corner, the page it opens, a line in the menu, and the card and switch on the About page.
  Both are the same in every app.
- With "Update automatically" on, a new version is got and put in place by itself, but only while nothing of it can be seen, and not over a
  game or a film. Without internet it tries again later without a word. A version that didn't start isn't tried a second time by itself.
  Kit leaves an app that's running and does this alone, so the two never do it at once.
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

## The links in About

Below the version are the app's page on taskbar.cc, its source code and an address to write to (`popup/src/links.rs`, the same file in every app).
The app itself doesn't go online for them: a press hands the address to the browser, or to whatever someone writes mail with. As not every
PC has that, the button then shows the address for a few seconds.

The row below them says what the newest version brought: the first line of `CHANGELOG.md`, which is built into the program. A press
opens the whole list on GitHub. A test holds that the list starts with the version in `Cargo.toml`. While a new version waits, its card
has that place.
