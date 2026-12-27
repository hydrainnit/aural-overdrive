<p align="center"><a href="https://hydrainnit.github.io/aural-overdrive/"><img src="docs/img/banner.jpg" alt="Aural Overdrive. Music, as it was made."></a></p>

<p align="center">
<b>A hi-fi music player for Windows and Mac.</b><br>
It plays your own files as they are, shows you exactly what reached your DAC,<br>
and lights the room with the artwork.
</p>

<p align="center">
<a href="https://github.com/hydrainnit/aural-overdrive/releases/latest"><b>Download</b></a> &nbsp;·&nbsp;
<a href="https://hydrainnit.github.io/aural-overdrive/"><b>Website</b></a> &nbsp;·&nbsp;
<a href="CHANGELOG.md"><b>What changed</b></a> &nbsp;·&nbsp;
<a href="https://github.com/hydrainnit/aural-overdrive/issues"><b>Report a problem</b></a>
</p>

<br>

## The room takes its colour from the record

<table>
<tr><td width="50%"><img src="docs/img/room-undertow.jpg" alt="Listen page, lit teal by its sleeve"></td><td width="50%"><img src="docs/img/room-isobar.jpg" alt="Listen page, lit blue and violet"></td></tr>
<tr><td width="50%"><img src="docs/img/room-rosewater.jpg" alt="Listen page, lit pink"></td><td width="50%"><img src="docs/img/room-frost.jpg" alt="Listen page, lit green"></td></tr>
</table>

## It tells you the truth

Every player says it sounds pure. AO works out what really happened to the samples and says so next to the play button.

| | |
| --- | --- |
| 🟢 **Bit-perfect** | AO has the device to itself, at the file's own rate, with enough bits and nothing altered. |
| 🟡 **Untouched** | AO changed nothing, but the system's mixer sits between it and your speakers. |
| 🟠 **Processed** | You asked for something: an equalizer, volume, loudness. The Sound page lists each change. |

<img src="docs/img/equalizer.jpg" alt="Parametric equalizer with a live spectrum behind the curve">

Parametric EQ with AutoEQ import, crossfeed, loudness matching, speakers in your headphones up to 7.1.4, and your own SOFA head
measurements if you have them.

## Sixteen ways to watch it

Drawn on the graphics card from the exact moment you are hearing. If your headphones run late, the picture waits for them.

<table>
<tr><td width="33%"><img src="docs/img/vis-tunnel.jpg" alt="Tunnel"></td><td width="33%"><img src="docs/img/vis-mercury.jpg" alt="Mercury"></td><td width="33%"><img src="docs/img/vis-nebula.jpg" alt="Nebula"></td></tr>
<tr><td width="33%"><img src="docs/img/vis-ridges.jpg" alt="Ridges"></td><td width="33%"><img src="docs/img/vis-halo.jpg" alt="Halo"></td><td width="33%"><img src="docs/img/vis-skyline.jpg" alt="Skyline"></td></tr>
</table>

## Words worth reading

Twelve lyric styles, each word landing as it is sung. They come from your files, from an `.lrc` beside them, or from LRCLIB if you
turn it on.

<table>
<tr><td width="50%"><img src="docs/img/lyrics-poster.jpg" alt="Lyrics as a poster"></td><td width="50%"><img src="docs/img/lyrics-orbit.jpg" alt="Lyrics circling the sleeve"></td></tr>
<tr><td width="50%"><img src="docs/img/lyrics-surge.jpg" alt="Lyrics in the Surge style"></td><td width="50%"><img src="docs/img/player.jpg" alt="The full-screen player"></td></tr>
</table>

## Your library, arranged your way

Five layouts, sixteen themes. Browse by album, artist, genre, year or folder, or as a map of who sounds like whom.

<table>
<tr><td width="50%"><img src="docs/img/library.jpg" alt="Library in the Rail layout"></td><td width="50%"><img src="docs/img/layout-studio.jpg" alt="Library in the Studio layout"></td></tr>
<tr><td width="50%"><img src="docs/img/map.jpg" alt="The library as a map"></td><td width="50%"><img src="docs/img/listening.jpg" alt="Your listening"></td></tr>
</table>

## Stay on the sofa

Scan a code in Settings, Connections and your phone becomes the remote, with your whole library in it. Nothing to install, and it
never leaves your own network.

<p align="center">
<img src="docs/img/phone-playing.jpg" width="30%" alt="Phone remote, playing"> &nbsp;
<img src="docs/img/phone-library.jpg" width="30%" alt="Phone remote, library"> &nbsp;
<img src="docs/img/phone-album.jpg" width="30%" alt="Phone remote, album">
</p>

## And the rest of it

- **Your own server.** Navidrome, Subsonic and Jellyfin, as original files, with downloads for when you are offline.
- **Gapless, always.** FLAC, ALAC, WAV, AIFF, MP3, AAC, Ogg Vorbis and DSD (`.dsf`). FFmpeg helps with the rest if you have it.
- **A small player** that floats over your work, or lives in the notch on Macs that have one.
- **Feel the beat.** On a Mac with a Force Touch trackpad, the bass taps your fingertips in time.
- **Missing sleeves, found.** Turn it on and AO finds the artwork your files lack and saves it in them, once it has checked that
  the sound is identical.
- **On Discord, if you like.** Friends see the song, the cover and whether it is bit-perfect. One switch in Settings, Connections.
- **Yours alone.** Your listening history stays on your computer. Last.fm and ListenBrainz only if you connect them.

## Get it

| | |
| --- | --- |
| **Mac** | `mac-universal.dmg`, for Apple silicon and Intel, macOS 11 or later |
| **Windows** | `setup.exe`, for Windows 10 and 11, no administrator needed |
| **Windows, portable** | `portable.zip`. Unzip and run. Settings stay in its own folder |

All three are on the [releases page](https://github.com/hydrainnit/aural-overdrive/releases/latest), and AO keeps itself up to date
from there, checking every download before using it.

> [!NOTE]
> AO is not signed with paid certificates, so your computer will ask about it the first time.
> **Mac:** open it once, then choose Open Anyway in System Settings, Privacy & Security.
> **Windows:** choose More info, then Run anyway.

<br>

<details>
<summary><b>Build it yourself</b></summary>

<br>

With [Rust](https://rustup.rs), and on Windows the Visual Studio C++ build tools:

```
cargo build --release
```

That gives one file, `target/release/aural-overdrive`, with nothing to install. To make the packages:

| | |
| --- | --- |
| `packaging/mac.sh` | `dist/Aural Overdrive.app` for this Mac. `AO_UNIVERSAL=1` for both kinds |
| `packaging/dmg.sh` | The disk image and the zip the updater uses |
| `packaging/windows.ps1` | The installer and the portable zip, with Inno Setup 6 |

`.github/workflows/build.yml` tests and packages both on GitHub. Pushing a tag such as `v1.0.0` publishes a release.

```
cargo test --workspace
cargo run --release -p ao-app -- --shots out
cargo run -p ao-engine --example device -- exclusive file.flac
```

The second saves a picture of every screen, with no window or sound. The third plays a file at volume 0 on the real output and
reports what the device did. Settings and caches live in the system's application data folder; set `AO_HOME` to use another.

</details>

<details>
<summary><b>How it is put together</b></summary>

<br>

| Crate | Job |
| --- | --- |
| `ao-dsp` | Resampler, parametric EQ, crossfeed, dither, DSD, loudness and spectrum. No I/O |
| `ao-engine` | Decoding, gapless timeline, realtime rendering, WASAPI and CoreAudio output |
| `ao-library` | Scanning, tags, artwork, lyrics, playlists, track analysis |
| `ao-net` | Music servers, downloads, the phone remote, scrobbling and updates |
| `ao-app` | The interface: renderer, UI toolkit, views |

Everything hangs off one lock-free ring of samples. A decoder thread fills it, the audio callback drains it, and the visualizers
look at the exact frame being heard. The audio callback never allocates, locks or waits. With nothing switched on, samples skip the
processing path entirely.

Haptics finds beats in audio that has not been heard yet, so taps land with the sound. Apple offers no public way to choose a tap's
strength, so this uses the system's private trackpad library. The Windows build contains none of it.

</details>

## Made by Hydra

[github.com/hydrainnit](https://github.com/hydrainnit). Free software under the [GPL 3.0](LICENSE). The components AO is built with are
listed, with links, in Settings, About, and in [assets/Licences.html](assets/Licences.html).

<sub>The bands, songs and sleeves in these pictures are invented.</sub>
