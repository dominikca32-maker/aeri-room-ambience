# Aeri Room Ambience

**English** · [Deutsch](README.de.md)

**Your lamps take on the colours of the cover [Aeri](https://github.com/grapedjuice/aeri) is playing.** Aeri is a YouTube Music app. This is a small Windows program beside the clock, and you choose which lamps follow.

![Drawing of a room: wall panels, a light strip and a floor lamp glide from red to turquoise as the song changes](docs/lamps.gif)

<sub>A drawing, not a photo. The colours are what the program sent to simulated lamps.</sub>

- **Works with** colour lamps in [Home Assistant](https://www.home-assistant.io), Nanoleaf panels and Magic Home LED controllers. The last two need no Home Assistant.
- **One colour or a gradient:** Nanoleaf panels each show another part of the cover, slowly turning. A Magic Home strip wanders through the cover's colours. Lamps in Home Assistant get the song's main colour.
- **Goes along with Automix:** with [Aeri Automix](https://github.com/dominikca32-maker/aeri-automix), the lamps glide to the next song's colours over the length of the mix.
- **Everything comes back:** when the music app closes, or you switch a lamp off in the menu, it gets its earlier colour, effect and brightness again, even after a crash.
- **Lamps that are off stay off.**
- **Warm instead of white:** white and grey covers become warm lamplight.
- **Brightness** in steps, in percent of what each lamp had.

![The menu beside the clock, with the lamps to choose from](docs/menu.png)

## Start

1. Download `aeri-room-ambience.exe` from [Releases](https://github.com/dominikca32-maker/aeri-room-ambience/releases) into a folder of its own. There is no installer. The exe is not signed, so Windows may warn about it the first time.
2. In Aeri, open the settings, **Connections**, and switch on **Stream Deck**. The song and cover come from there; you don't need a Stream Deck.
3. Start it and click the lamp symbol beside the clock.
4. **With Home Assistant:** choose **Connect Home Assistant** and enter its address and a long-lived access token (in Home Assistant: your name at the bottom left, **Security**).
5. Choose **Find lamps**, then tick the ones you want under **Lamps**.
6. **Nanoleaf:** the first time, hold its power button for 5 to 7 seconds until the lights flash, then click OK.

If a Nanoleaf is in Home Assistant too, it shows up twice. Tick only the direct one: that is the one that can show the gradient.

## Your data

There is no account and no server behind this. The program talks to Aeri on your PC, to your lamps and Home Assistant, and fetches the cover from the address Aeri gives. The Home Assistant token and the Nanoleaf key are encrypted for your Windows user and stored beside the exe; the token is only sent to the address you entered. With an `http://` address it crosses your home network unencrypted, as in the browser.

Before you pass the folder on, share only the exe: `lamps.txt`, the `.ini` and the `.log` contain the names of your lamps.

## Tested with

Nanoleaf Light Panels, a plain RGB Magic Home controller and Home Assistant during development. This version's direct Nanoleaf connection and the search were checked against simulated devices only. Other Nanoleaf models, RGBW controllers and addressable strips are untested. Reports are welcome.

## Switching from outside

For a Stream Deck or a shortcut: `aeri-room-ambience.exe --switch <what>`, where `<what>` is `ambience`, `gradient`, `all` (every lamp on, or off if all are), `brighter`, `dimmer`, or a lamp's name from `lamps.txt`. You can change the names there. Every call switches over. Exit code 0: sent, 1: not running, 2: unknown. The state is in `aeri-room-ambience.ini`. `--exit` ends it and gives the lamps back.

## The desktop too?

[Aeri Wallpaper](https://github.com/dominikca32-maker/aeri-wallpaper) shows the same colours as your desktop background. Both work on their own. [All of it in one download](https://github.com/dominikca32-maker/aeri-all-in-one), with a version of Aeri that mixes songs like a DJ.

## Build

With [Rust](https://rustup.rs) (MSVC): `cargo build --release`, `cargo test`. `python test/run.py <exe> <empty folder>` plays Aeri, Home Assistant, a Nanoleaf and a Magic Home controller and checks the program against them, on a hidden desktop and without touching a real lamp.

## License

GPL-3.0, see [LICENSE](LICENSE). The colours are worked out as in Aeri (GPL-3.0). This is an unofficial add-on, not made by or connected with the developers of Aeri, Home Assistant, Nanoleaf or Magic Home.
