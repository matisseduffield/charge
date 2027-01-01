<p align="center"><img src="docs/banner.webp" alt="Charge: mouse and headset battery on your taskbar"></p>

<p align="center"><a href="https://github.com/matisseduffield/charge/releases/latest/download/Charge.exe"><img src="docs/download.webp" width="260" alt="Download for Windows"></a><br>
<sub>One small program. No installer, no account. Online only to look for new versions, if you say yes to that.</sub></p>

- **At a glance.** The ring on the taskbar shows whichever is lowest: green, amber under 50%, red under 20%.
- **Click it** for all of them: mice, headsets and game controllers. Point at one for roughly how many hours are left.
- **Press one** to see how its battery went over the week.
- **One quiet message** when something drops to 15%.
- **Yours to change:** a ring, the number in it, two rings, a battery or no icon at all, when the colours turn, and when it tells you.
- **Light.** 6 MB of RAM at rest and one file of 7 MB, written in Rust. Logitech G HUB and HyperX NGENUITY together take 118 MB, and 1.2 GB on the disk. [How it was measured](https://github.com/matisseduffield/kit/blob/main/docs/notes.md#how-light-they-are)

## Works with

| | |
|---|---|
| Tried | Logitech G Pro X Superlight, HyperX Cloud Alpha Wireless |
| Should work | Most wireless mice and headsets from Logitech, Razer, SteelSeries, Corsair, HyperX and ASUS, and many smaller makers |
| Should work too | Wireless controllers: Xbox, PlayStation, Switch and others that Windows takes for an Xbox one |
| Any maker | Mice, headphones and controllers by Bluetooth, if Windows shows their battery |

[Every model by name](docs/devices.md). Apart from the first two, nobody has tried them with Charge yet. Have one? [Say how it goes](https://github.com/matisseduffield/charge/issues/new).

<p align="center"><img src="docs/moving.webp" width="100%" align="top" alt="Charge moving: both batteries, and the icon you pick"><img src="docs/week.webp" width="100%" align="top" alt="Its week: Press one to see how it went"><img src="docs/several.webp" width="100%" align="top" alt="More than two? The ones in use stay large. Up to nine fit"><img src="docs/icon.webp" width="100%" align="top" alt="Your icon: A ring, the number, two rings, a battery or none at all"><img src="docs/message.webp" width="100%" align="top" alt="One quiet message: When something runs low, and not before"></p>

Windows may warn the first time, because the program isn't signed: choose **More info**, then **Run anyway**.

## What's new

[Every version, newest first](CHANGELOG.md).

## Build it yourself

With Rust 1.95 or newer: `cargo build --release`. More in the [notes](docs/notes.md).

## Licence

[MIT](LICENSE). Other people's code is listed in [THIRD-PARTY.txt](THIRD-PARTY.txt).

<br>

<p align="center"><sub><a href="https://taskbar.cc">More small apps for the taskbar</a></sub><br>
<a href="https://github.com/matisseduffield/kit"><img src="https://raw.githubusercontent.com/matisseduffield/kit/main/assets/icon.png" width="48" title="Kit" alt="Kit: gets, updates and backs up all of them"></a>
<a href="https://github.com/matisseduffield/stash"><img src="https://raw.githubusercontent.com/matisseduffield/stash/main/assets/icon.png" width="48" title="Stash" alt="Stash: passwords and codes"></a>
<a href="https://github.com/matisseduffield/mixer"><img src="https://raw.githubusercontent.com/matisseduffield/mixer/main/assets/icon.png" width="48" title="Mixer" alt="Mixer: volume for each app"></a>
<a href="https://github.com/matisseduffield/swap"><img src="https://raw.githubusercontent.com/matisseduffield/swap/main/assets/icon.png" width="48" title="Swap" alt="Swap: Steam accounts"></a>
<a href="https://github.com/matisseduffield/clips"><img src="https://raw.githubusercontent.com/matisseduffield/clips/main/assets/icon.png" width="48" title="Clips" alt="Clips: clipboard history"></a>
<a href="https://github.com/matisseduffield/scenes"><img src="https://raw.githubusercontent.com/matisseduffield/scenes/main/assets/icon.png" width="48" title="Scenes" alt="Scenes: sound, screens and apps"></a>
<a href="https://github.com/matisseduffield/tidy"><img src="https://raw.githubusercontent.com/matisseduffield/tidy/main/assets/icon.png" width="48" title="Tidy" alt="Tidy: drives and startup"></a>
<a href="https://github.com/matisseduffield/snap"><img src="https://raw.githubusercontent.com/matisseduffield/snap/main/assets/icon.png" width="48" title="Snap" alt="Snap: screenshots"></a></p>
