<div align="center">

<img src="assets/logo.png" width="96" alt="">

# Prisme

[Français](README.md) | **English**

**All your RGB, in an app that uses almost nothing.**

Windows 10 and 11, written in Rust, free and open source. No account, no ads, no telemetry.

![The Prisme window](docs/interface-en.png)

</div>

> **Version 1.0.** The Wooting 80HE keyboard, the Gigabyte B550M AORUS ELITE motherboard and the TRYX PANORAMA screen are verified on real hardware. For everything else, the [hardware table](#hardware) says what has been tried and what has not yet.

## What it costs

The engine is the only program that stays open. The interface closes completely when you don't need it. A second small program runs only if you turn on a screen.

| Active profile | Processor | Private memory |
|---|---|---|
| Solid color | 0.000% | 2.2 MB |
| Animated rainbow, 30 frames/s | 0.03% | 2.3 MB |

Measured over 20 seconds, interface closed, on a Ryzen 7 5700X with one keyboard and one motherboard. The percentage covers the whole processor, as in Task Manager. Memory can reach about ten MB depending on the effects you use.

You don't have to take my word for it: Prisme shows its own cost live, at the bottom left.

## What it does

- **44 effects** to stack in layers, with 8 blending modes: waves, fire, aurora, galaxy, fireworks, rain, audio spectrum, screen ambience, key ripples...
- **Everything is adjustable**: 20 ready-made palettes or your own, speed, scale, angle, center, lit zones.
- **Key by key**: paint each key or LED, or give a device its own effect.
- **Reacts** to sound, screen, keys, processor, graphics card and its temperature.
- **Scripts** to create your own effects in a few lines.
- **A stage** where you place each device as on your desk: effects flow across your whole setup.
- **A profile per game or app**, turned on automatically.
- **Animated previews**: you see every effect in motion before choosing it, and Ctrl+Z undoes everything.
- **Screens**: liquid cooler with a screen, small USB screen or keyboard with a screen, with your pictures, your videos, the time and PC readings.
- **Five languages**: English, French, Spanish, German and Portuguese.
- **Sharing**: a profile can be copied and pasted as text.

![The gallery shows every effect in motion](docs/effets-en.png)

## Install

Download the installer (`Prisme-...-installateur.exe`) from [Releases](../../releases/latest), or the portable archive. No administrator rights needed. Prisme follows your Windows language; you can change it in Settings, Display.

> Windows may show "Windows protected your PC", because the files are not signed (a certificate costs money). Make sure your file comes from here, compare its hash with `SHA256SUMS.txt`, then click "More info" and "Run anyway". You can also build it yourself: `cargo build --release --bins`.

**Update**: Settings, "Check for updates". With the portable archive, quit Prisme and replace the files.

**Uninstall**: Windows Settings, Apps, Prisme. It asks whether to delete your profiles too, kept in `%APPDATA%\Prisme`.

## Hardware

| Device | How | Tested on real hardware |
|---|---|---|
| Wooting 80HE | Direct, key by key | Yes |
| YUNZII AL80, over USB | Direct. One color for the whole keyboard; key by key with the community Vial firmware | No, only with a simulated keyboard |
| Gigabyte motherboards with the ITE 5702 controller | Direct: D_LED1, D_LED2, LED_C1, LED_C2, LED_CPU | Yes, B550M AORUS ELITE |
| AORUS WATERFORCE X and X II liquid coolers, over USB | Direct. One color for all the fans; the pump screen does not change. Keep GIGABYTE Control Center open: it sends the temperature that drives the pump and fans, so Prisme never closes it when a WATERFORCE is connected | No, only with a simulated device |
| AORUS DDR4 memory | Through OpenRGB, with PawnIO and administrator rights. OpenRGB does not know the DDR5 version yet | No |
| Everything [OpenRGB](https://openrgb.org) handles: other motherboards (MSI, ASUS, ASRock...), graphics cards, memory, fans, mice, other keyboards | Through OpenRGB, which Prisme installs and runs itself | Only with OpenRGB 1.1 and its simulated devices |

### Screens

| Screen | Tested on real hardware |
|---|---|
| TRYX PANORAMA 240 | Yes: connection and display. Same protocol as [TRYX-Control](https://github.com/SOGA05/TRYX-Control), which it is based on |
| Thermalright, Lian Li and Corsair liquid coolers with a screen, Lian Li fans with a screen, Turing and compatible small USB screens | Not yet with Prisme. Drivers taken from [Cryo](https://github.com/finshgame3d-ship-it/cryo) |
| YUNZII AL80 keyboard screen, over USB: clock, picture, GIF, or readings every 5 minutes | No, only with a simulated screen |
| NZXT Kraken | Recognized, but not controlled |

Videos, and anything sent to a TRYX screen, need [ffmpeg](https://ffmpeg.org). Pictures and GIFs work without it on other screens. Close the brand's software before turning on a screen.

### OpenRGB

On the Devices page, in the "Other devices (OpenRGB)" card, click "Install OpenRGB". Prisme downloads the official 1.1 release, checks its hash, then runs it without a window and stops it when Prisme quits. If OpenRGB is already open with its server started, Prisme connects to it.

- Memory and some motherboards also need [PawnIO](https://pawnio.eu) and OpenRGB running as administrator. Prisme installs no driver: that step is yours.
- OpenRGB does not know every model.
- It uses its own resources, on top of Prisme's.

### Other RGB apps

Two apps on the same LEDs get in each other's way, and some devices may not be found. At startup, Prisme offers to close the ones it knows. It uninstalls nothing and does not change their automatic startup. This choice is in Settings.

### Something not working?

- **A device is missing**: open "Is a device missing?" at the bottom of the Devices page. Prisme explains what to do in your case.
- **A Wooting keyboard stays dark**: unplug it and plug it back in.
- **Anything else**: Settings, "Report a problem", then paste the summary into [an issue](../../issues). An "untested" device that works for you is just as interesting: that is how this table grows.

## Write an effect

The last line gives the color, computed for each LED:

    d = length(x - cx, y - cy);
    wave = 0.5 + 0.5 * sin(d * 20 - t * 4);
    hsv(d + t * 0.1, 1, wave)

`x` and `y` are the LED's position, `t` the time, `bass` the bass level, `key` the key presses. The full list is in the interface: "Script" layer, "Language help".

## Privacy and security

- Internet is used only when you ask, and only to reach GitHub: "Install OpenRGB" and "Check for updates". Checking each time the window opens is off by default. "Report a problem" prepares a text you read and copy yourself: nothing is sent. After that, Prisme talks to OpenRGB on your own PC only.
- Sound, screen and keyboard are only read if the active profile uses them.
- Typing effects use the position of keys, kept in memory for 4 seconds and never saved.
- LED drivers write nothing to your devices' permanent memory. A TRYX screen stores your media in its own memory, because that is how it works: Prisme deletes nothing there and never touches the firmware.
- No kernel driver, no administrator rights.

## Contributing

Bugs, ideas, profiles and new devices are all welcome, in English too. The guide is in French: [CONTRIBUTING.md](CONTRIBUTING.md).

## License and thanks

[GPL-3.0 or later](LICENSE). The libraries used are listed in [LICENCES-TIERCES.txt](LICENCES-TIERCES.txt).

The WATERFORCE protocol also comes from [aorus-waterforce-linux](https://github.com/aynmen/aorus-waterforce-linux) and [waterforce-openrgb](https://github.com/Rootsap/waterforce-openrgb) (MIT).

Thanks to [OpenRGB](https://openrgb.org) (GPL-2.0 or later) and the [Wooting SDK](https://github.com/WootingKb/wooting-rgb-sdk) (MPL-2.0), whose code helped understand the protocols. The screen drivers come from [Cryo](https://github.com/finshgame3d-ship-it/cryo) (GPL-3.0 or later), and the TRYX screen field numbers from [Tryx-Linux-GUI](https://github.com/DXVSI/Tryx-Linux-GUI) (MIT). The AL80 commands and LED map come from [al80-lcd](https://github.com/snackdriven/al80-lcd) (MIT), [QMK](https://github.com/qmk/qmk_firmware) and [vial-qmk](https://github.com/vial-kb/vial-qmk) (GPL-2.0 or later). The list of RGB apps to watch owes a lot to [Hypercolor](https://github.com/hyperb1iss/hypercolor) (Apache-2.0) and [Tune Center](https://github.com/Atimaniac/tune-center) (GPL-3.0). Prisme is not affiliated with them, with Gigabyte, or with the screen makers.
