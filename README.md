# Aural Overdrive

A music player for people who care what happens to the samples. Rust, GPU-drawn, Windows and macOS.

## Build

Windows, with [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
```

The player is `target\release\aural-overdrive.exe`, one file with nothing to install.

Mac:

```
packaging/mac.sh
```

This makes `dist/Aural Overdrive.app`, signed for the Mac that built it.

`.github/workflows/build.yml` builds and tests both on GitHub.

## Your own music server

Connect Navidrome, any Subsonic server or Jellyfin in Settings, Connections. Tracks stream as the original files, and
Download keeps a copy here that plays with no connection. The server decides which accounts may download. Files arrive
under a temporary name and take their real one only when complete.

## Feel the beat (Mac)

Settings, Reactivity taps a Force Touch trackpad in time with the bass, mids, treble or everything. Beats are found in
audio that has not been heard yet, so taps land with the sound. Apple offers no public way to choose a tap's strength, so
this uses the system's private trackpad library. The Windows build contains none of it.

## How it is put together

| Crate | Job |
| --- | --- |
| `ao-dsp` | Resampler, parametric EQ, crossfeed, dither, DSD, loudness and spectrum. No I/O. |
| `ao-engine` | Decoding, gapless timeline, realtime rendering, WASAPI and CoreAudio output. |
| `ao-library` | Scanning, tags, artwork, lyrics, playlists, track analysis. |
| `ao-app` | The interface: renderer, UI toolkit, views. |

Everything hangs off one lock-free ring of samples. A decoder thread fills it, the audio callback
drains it, and the visualizers look at the exact frame being heard. The audio callback never
allocates, locks or waits.

With no EQ, crossfeed, volume or loudness change, samples skip the processing path entirely. The
signal path on the Sound page is worked out from what the engine is really doing:

- **Bit-perfect:** exclusive output, at the file's own rate and enough bits, with nothing altered.
- **Untouched:** AO changed nothing, but the system mixer sits in between.
- **Processed:** something changed the samples. The page lists each change.

## Formats

FLAC, ALAC, WAV, AIFF, MP3, AAC, Ogg Vorbis and DSD (`.dsf`). If FFmpeg is installed, AO uses it for formats it can't decode itself.
Lyrics come from tags or an `.lrc` file beside the track, including word-by-word timing. Looking them
up on LRCLIB is off until you turn it on.

## Checks

```
cargo test --workspace
cargo run --release -p ao-app -- --shots out
cargo run -p ao-engine --example device -- exclusive file.flac
```

The second saves a picture of every screen, with no window or sound. The third plays a file at volume 0
on the real output and reports what the device did.

Settings and caches live in the system's application data folder. Set `AO_HOME` to use another.
