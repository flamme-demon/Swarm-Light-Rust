# Swarm Light Rust

**English** · [Français](README.fr.md)

Set up ROCCAT and Turtle Beach keyboards and mice without Swarm. A small native application for Linux and Windows, written in Rust with GPUI.

![Keyboard page: effects, gradients, brightness and speed](images/keyboard-en.png)

## Supported devices

| | Models |
| --- | --- |
| **Everything**, tested on real devices under Linux | ROCCAT Vulcan Pro (full size, `1e7d:30f7`), Turtle Beach Kone II (wired, `10f5:5008`) |
| **Lighting only**, never tested on a real device | **Keyboards:** Vulcan 100, 120, TKL, TKL Pro, II, II Mini, II Max, II TKL Pro, Pyro, Magma, Magma Mini, Horde AIMO<br>**Mice:** Burst Core, Burst Pro, Kone Pro, Kone XP, Kone AIMO, Kone Pure Ultra, Kain 100, Kain 120, Kova AIMO |
| **Recognised**, nothing to set yet | the other keyboards and mice of Swarm I and Swarm II, including all wireless models |

If you own a model that is not fully supported, "Copy its data sheet" in the application gives what is needed to add it. It holds no serial number and no keystroke. Please open an issue with it.

## What it does

![Mouse page: buttons, speed and light](images/mouse-en.png)

- **Lighting:** effects, gradients, one colour per key, speed and brightness.
- **Mouse:** five speeds from 50 to 26,000 DPI, polling rate, lift-off distance, debounce, surface calibration.
- **Keys and buttons:** shortcuts, media keys, macros, programs to open, Easy-Shift[+], game mode.
- **Five profiles:** copy, export, import, and switch automatically when a game starts.
- **Typing effects and sounds**, off until you turn them on. Nothing you type is written or sent anywhere.
- **English and French**, dark and light.

Every change is saved in the device after a backup, then read back and compared. "Undo" reverts changes one by one.

On the other models, nothing is saved: the application lends them colours, then gives the light back. If a device does not describe itself exactly as expected, nothing is sent to it.

![Another model, lighting only](images/other-en.png)

## Install

Download the latest version from the [Releases](https://github.com/flamme-demon/Swarm-Light-Rust/releases) page.

**Linux.** Unpack the archive and run `./peripheriques-linux`. You need a Wayland or X11 session and Vulkan. Linux blocks access to these devices by default: the application explains why it needs it, then the system asks for your password. You can also copy the files of the `udev` folder to `/etc/udev/rules.d/` yourself. The reason for each one is written at its top.

**Windows 10 or 11.** Unpack the archive and run `Peripheriques.exe`. Close Swarm first. The file is not signed, so Windows may show a warning.

> [!WARNING]
> The Windows version is new. Its automated tests pass, but nobody has tried it with a real device yet.

On Windows, key repeat, pointer settings and firmware updates stay with Windows and Swarm II.

## Command line

```sh
peripheriques-linux aide     # every command, in French
peripheriques-linux etat     # connected devices
```

## Build

```sh
git clone https://github.com/flamme-demon/Swarm-Light-Rust.git
cd Swarm-Light-Rust
cargo build --release --locked
```

Rust 1.100.1 is pinned in `rust-toolchain.toml`. On Linux you also need the development files of `libudev`, `fontconfig`, `freetype`, `wayland`, `xcb` and `xkbcommon`. `cargo test --locked` uses simulated devices and never touches yours.

## Firmware

The application downloads official images from Turtle Beach and only accepts those whose fingerprint it knows. None is included here. On Linux it can install one on the Kone II, but **this has never been done on a real mouse**. Swarm II remains the safe way.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you prefer. No file from the manufacturers is included.

This is an independent project, not affiliated with Turtle Beach or ROCCAT. Swarm, ROCCAT, Turtle Beach and the device names belong to their owners. Lighting of the other models relies on what the [OpenRGB](https://openrgb.org) and [Eruption](https://github.com/eruption-project/eruption) projects have documented.
