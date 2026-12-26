//! Optional fallback for formats without a native decoder (Opus, APE, WavPack, WMA…), if FFmpeg is installed.
use super::{Source, SourceInfo};
use std::{io::Read, path::{Path, PathBuf}, process::{Child, Command, Stdio}};

pub struct Ffmpeg { path: PathBuf, child: Child, info: SourceInfo, w: usize }

fn tool(name: &str) -> Command {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let found = ["/opt/homebrew/bin", "/usr/local/bin"].iter().map(|d| Path::new(d).join(&exe)).find(|p| p.exists());
    #[allow(unused_mut)]
    let mut c = Command::new(found.unwrap_or_else(|| exe.into()));
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } // no console window
    c.stdin(Stdio::null()).stderr(Stdio::null());
    c
}
fn spawn(path: &Path, at: f64, w: usize) -> Result<Child, String> {
    tool("ffmpeg").args(["-v", "quiet", "-ss", &format!("{at:.6}"), "-i"]).arg(path).args(["-map", "0:a:0", "-f", "f32le", "-ac", &w.to_string(), "-"])
        .stdout(Stdio::piped()).spawn().map_err(|_| "this format needs FFmpeg, which was not found".to_string())
}
impl Ffmpeg {
    pub fn open(path: &Path, wide: bool) -> Result<Self, String> {
        let o = tool("ffprobe").args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=codec_name,sample_rate,channels,bits_per_raw_sample:format=duration", "-of", "default=nw=1"])
            .arg(path).output().map_err(|_| "this format needs FFmpeg, which was not found".to_string())?;
        let t = String::from_utf8_lossy(&o.stdout).into_owned();
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or("");
        let rate: u32 = get("sample_rate").parse().map_err(|_| "unreadable audio".to_string())?;
        let codec = get("codec_name").to_uppercase();
        let lossless = ["APE", "WAVPACK", "TTA", "FLAC", "ALAC"].contains(&codec.as_str()) || codec.starts_with("PCM");
        let info = SourceInfo { rate, bits: if lossless { get("bits_per_raw_sample").parse().unwrap_or(16) } else { 0 }, channels: get("channels").parse().unwrap_or(2),
            frames: (get("duration").parse::<f64>().unwrap_or(0.0) * rate as f64) as u64, lossy: !lossless, float: false, dsd_rate: None, dop: false, codec };
        let w = if wide && super::known(info.channels) { info.channels as usize } else { 2 };
        Ok(Ffmpeg { path: path.into(), child: spawn(path, 0.0, w)?, info, w })
    }
}
impl Source for Ffmpeg {
    fn info(&self) -> &SourceInfo { &self.info }
    fn width(&self) -> usize { self.w }
    fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        let size = self.w * 4;
        let mut b = vec![0u8; size * 4096];
        let o = self.child.stdout.as_mut().ok_or("no pipe")?;
        let mut n = 0;
        while n < b.len() { match o.read(&mut b[n..]) { Ok(0) => break, Ok(k) => n += k, Err(e) => return Err(e.to_string()) } }
        out.extend(b[..n / size * size].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())));
        Ok(n >= size)
    }
    fn seek(&mut self, frame: u64) -> Result<(), String> {
        let _ = self.child.kill(); let _ = self.child.wait();
        self.child = spawn(&self.path, frame as f64 / self.info.rate as f64, self.w)?;
        Ok(())
    }
}
impl Drop for Ffmpeg { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
