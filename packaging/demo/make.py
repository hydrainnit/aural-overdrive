#!/usr/bin/env python3
"""Makes the invented library used for the screenshots: python3 packaging/demo/make.py <folder>
Bands, titles, sleeves, words and sound are all made here, so the pictures can be published. Needs FFmpeg and Google Chrome."""
import concurrent.futures as cf, pathlib, random, subprocess, sys, tempfile
here = pathlib.Path(__file__).resolve().parent; out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
ALBUMS = [("Violet Static", "Nocturne Array", 2024, "Electronic", ["Afterimage", "Neon Tides", "Glass Elevator", "Low Light"], "flac24"),
 ("Tin Harbour", "Slow Machines", 2019, "Rock", ["Rust Belt Sunday", "Paper Lanterns", "Keel"], "flac16"), ("Low Orbit Choir", "Tidewater", 2022, "Ambient", ["Drift", "Undertow", "Moonpool"], "flac24"),
 ("Solar Allotment", "Greenhouse", 2021, "Funk", ["Tomato Vines", "Late Watering", "Compost Heart"], "flac16"), ("Glass Tuesday", "Glass Tuesday", 2023, "Electronic", ["Parallel Lines", "Blueprint", "Offset"], "alac"),
 ("Kestrel & Fog", "Field Notes, Vol. 2", 2018, "Folk", ["Hedgerow", "First Frost", "The Long Field"], "flac24"), ("Ostrich Radio", "Shapes", 2020, "Pop", ["Half Circle", "Right Angle", "Pink Square"], "aac"),
 ("Night Ferry", "Eclipse Sessions", 2025, "Jazz", ["Totality", "Corona", "Second Contact"], "flac24"), ("Marrow Lane", "Marrow Lane", 2017, "Pop", ["Rosewater", "Stairwell", "Kinder Weather"], "flac16"),
 ("Copper Weather", "Pressure Map", 2024, "Electronic", ["Isobar", "Front", "Clear by Evening"], "flac24"), ("The Quiet Engines", "Idle", 2025, "Electronic", ["Warm Start", "Neutral", "Cooling Down"], "flac16"),
 ("Paper Meridian", "Still Lifes", 2016, "Classical", ["Pears on Linen", "Blue Jug", "Window, October"], "flac24")]
WORDS = ["Turn the city down to one last light", "Hold the hum of it against the night", "Every window is a waveform now", "Rising where the quiet lets it out", "I can see the afterimage glow", "Everything you were, in stereo",
 "Let the echo find the other wall", "Let it come back softer than the call", "I can see the afterimage glow", "Everything we were, in stereo"]
work = pathlib.Path(tempfile.mkdtemp())
def run(*a): subprocess.run([str(x) for x in a], check=True, capture_output=True)
def cover(i):
    p = work / f"{i}.png"
    run(CHROME, "--headless=new", f"--user-data-dir={work / f'p{i}'}", "--no-first-run", "--hide-scrollbars", "--allow-file-access-from-files", "--window-size=1000,1000", "--virtual-time-budget=2500", f"--screenshot={p}", f"file://{here}/covers.html#{i}")
    run("ffmpeg", "-y", "-v", "error", "-i", p, "-q:v", 2, work / f"{i}.jpg")
def song(j):
    i, n = j; band, album, year, genre, titles, kind = ALBUMS[i]; rnd = random.Random(i * 10 + n)
    root, bpm, secs = 41.2 * 2 ** (rnd.randrange(12) / 12), rnd.randrange(84, 128), rnd.randrange(150, 290); b = 60 / bpm
    chord = lambda t0, ratios: "+".join(f"0.06*sin(2*PI*{root*4*r:.2f}*t+{q}*sin(2*PI*{0.13+q*0.05:.2f}*t))*(0.6+0.4*sin(2*PI*{0.07*(q+1):.2f}*t))" for q, r in enumerate(ratios))
    pad = chord(0, [1, 1.189, 1.498, 2, 2.997])
    beat = f"0.55*sin(2*PI*(48+90*exp(-28*mod(t,{b:.4f})))*mod(t,{b:.4f}))*exp(-7*mod(t,{b:.4f}))*(0.35+0.65*gt(mod(t,{b*64:.3f}),{b*8:.3f}))"
    bass = f"0.2*sin(2*PI*{root:.2f}*t*(1+0.5*gt(mod(t,{b*8:.3f}),{b*4:.3f})))*(0.4+0.6*mod(t*2/{b:.4f},1))"
    hat = f"0.1*(random(0)-0.5)*exp(-60*mod(t+{b/2:.4f},{b:.4f}))"
    lead = f"0.07*sin(2*PI*{root*8:.2f}*t*pow(2,floor(mod(t/{b:.4f}*2,8))*3/12))*exp(-5*mod(t,{b/2:.4f}))"
    rate = {"flac24": 96000, "flac16": 44100, "alac": 48000, "aac": 44100}[kind]
    d = out / band.replace("/", " ") / album; d.mkdir(parents=True, exist_ok=True); f = d / f"{n + 1:02} {titles[n]}.{'flac' if kind.startswith('flac') else 'm4a'}"
    codec = {"flac24": ["-c:a", "flac", "-sample_fmt", "s32", "-bits_per_raw_sample", "24"], "flac16": ["-c:a", "flac", "-sample_fmt", "s16"], "alac": ["-c:a", "alac"], "aac": ["-c:a", "aac", "-b:a", "256k"]}[kind]
    run("ffmpeg", "-y", "-v", "error", "-f", "lavfi", "-i", f"aevalsrc='{pad}+{beat}+{bass}+{hat}+{lead}|{pad}+{beat}+{bass}-{hat}+{lead}':s={rate}:d={secs}", "-i", work / f"{i}.jpg", "-map", "0:a", "-map", "1:v", "-c:v", "copy", "-disposition:v", "attached_pic",
        "-af", "stereotools=slev=1.3,alimiter=limit=0.9", *codec, "-metadata", f"title={titles[n]}", "-metadata", f"artist={band}", "-metadata", f"album={album}", "-metadata", f"date={year}", "-metadata", f"genre={genre}", "-metadata", f"track={n + 1}/{len(titles)}", f)
    if (i, n) == (0, 0):
        t, lines = 40.0, []
        for w in WORDS:
            at, s = t, ""
            for x in w.split(): s += f"<{int(at // 60):02}:{at % 60:05.2f}> {x} "; at += 0.22 + 0.055 * len(x)
            lines.append(f"[{int(t // 60):02}:{t % 60:05.2f}] {s.strip()}"); t = at + 0.9
        f.with_suffix(".lrc").write_text("\n".join(lines) + "\n")
with cf.ThreadPoolExecutor(4) as ex: list(ex.map(cover, range(len(ALBUMS)))); list(ex.map(song, [(i, n) for i, a in enumerate(ALBUMS) for n in range(len(a[4]))]))
for i in range(len(ALBUMS)): (out / f"cover-{i}.jpg").write_bytes((work / f"{i}.jpg").read_bytes())
print(sum(1 for _ in out.rglob("*.[fm][l4]a*")), "songs in", out)
