//! Deterministic audiovisual checks with ffprobe and ffmpeg. No AI, no writes outside Studio OS's own
//! data folder. Everything here measures a file; nothing here watches, listens to or understands it.
//!
//! Three things are kept apart on purpose:
//!   technical inventory (this module), transcription, and semantic analysis. Only the first exists here.

use crate::exec;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const VIDEO_EXT: &[&str] = &["mov", "mp4", "m4v", "mkv", "avi", "mxf", "mts"];

pub fn ffprobe_bin() -> Option<PathBuf> {
    exec::tool_path("ffprobe")
}
pub fn ffmpeg_bin() -> Option<PathBuf> {
    exec::tool_path("ffmpeg")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub duration: f64,
    pub width: i64,
    pub height: i64,
    pub rotation: i64,
    pub fps: f64,
    pub vcodec: String,
    pub acodec: Option<String>,
    pub creation_time: Option<String>,
}

impl Probe {
    /// Display size after the rotation flag is applied.
    pub fn display(&self) -> (i64, i64) {
        if self.rotation.abs() % 180 == 90 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
    pub fn orientation(&self) -> &'static str {
        let (w, h) = self.display();
        if h > w { "vertical" } else if w > h { "horizontal" } else { "square" }
    }
    pub fn to_json(&self) -> Value {
        let (w, h) = self.display();
        json!({"duration": self.duration, "width": w, "height": h, "orientation": self.orientation(), "fps": self.fps, "vcodec": self.vcodec, "acodec": self.acodec, "creation_time": self.creation_time})
    }
}

fn frac(s: &str) -> f64 {
    match s.split_once('/') {
        Some((a, b)) => {
            let (a, b): (f64, f64) = (a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0));
            if b == 0.0 { 0.0 } else { a / b }
        }
        None => s.parse().unwrap_or(0.0),
    }
}

/// Reads ffprobe's JSON. GPS and other location tags are never copied.
pub fn parse_probe(v: &Value) -> Result<Probe, String> {
    let streams = v["streams"].as_array().ok_or("no streams")?;
    let vs = streams.iter().find(|s| s["codec_type"] == "video").ok_or("no video stream")?;
    let a = streams.iter().find(|s| s["codec_type"] == "audio");
    let mut rotation = vs["tags"]["rotate"].as_str().and_then(|r| r.parse::<i64>().ok()).unwrap_or(0);
    if let Some(sd) = vs["side_data_list"].as_array() {
        for d in sd {
            if let Some(r) = d["rotation"].as_i64().or_else(|| d["rotation"].as_f64().map(|f| f as i64)) {
                rotation = r;
            }
        }
    }
    let duration = v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).or_else(|| vs["duration"].as_str().and_then(|d| d.parse().ok())).unwrap_or(0.0);
    Ok(Probe {
        duration,
        width: vs["width"].as_i64().unwrap_or(0),
        height: vs["height"].as_i64().unwrap_or(0),
        rotation,
        fps: vs["avg_frame_rate"].as_str().map(frac).filter(|f| *f > 0.0).or_else(|| vs["r_frame_rate"].as_str().map(frac)).unwrap_or(0.0),
        vcodec: vs["codec_name"].as_str().unwrap_or("").to_string(),
        acodec: a.and_then(|a| a["codec_name"].as_str()).map(String::from),
        creation_time: v["format"]["tags"]["creation_time"].as_str().map(String::from),
    })
}

pub fn ffprobe(path: &Path) -> Result<Probe, String> {
    let bin = ffprobe_bin().ok_or("ffprobe is not installed")?;
    let p = path.to_string_lossy().to_string();
    let out = exec::run_cmd(Path::new("/"), &bin, &["-v", "error", "-print_format", "json", "-show_format", "-show_streams", &p], 40)?;
    if out.timed_out {
        return Err("ffprobe timed out".into());
    }
    if out.code != Some(0) {
        return Err(format!("ffprobe failed: {}", out.stderr.trim().chars().take(160).collect::<String>()));
    }
    let v: Value = serde_json::from_str(&out.stdout).map_err(|e| e.to_string())?;
    parse_probe(&v)
}

pub fn parse_blackdetect(stderr: &str) -> Vec<(f64, f64)> {
    let mut v = vec![];
    for l in stderr.lines() {
        if let (Some(a), Some(b)) = (l.split("black_start:").nth(1), l.split("black_duration:").nth(1)) {
            let start: f64 = a.split_whitespace().next().unwrap_or("0").parse().unwrap_or(0.0);
            let dur: f64 = b.split_whitespace().next().unwrap_or("0").parse().unwrap_or(0.0);
            v.push((start, dur));
        }
    }
    v
}

/// (integrated LUFS, true peak dBFS) from the ebur128 summary.
pub fn parse_ebur128(stderr: &str) -> Option<(f64, f64)> {
    let summary = stderr.split("Summary:").nth(1)?;
    let num = |label: &str| -> Option<f64> {
        let l = summary.lines().find(|l| l.trim_start().starts_with(label))?;
        l.split(label).nth(1)?.split_whitespace().next()?.parse().ok()
    };
    Some((num("I:")?, num("Peak:")?))
}

#[derive(Debug, Clone)]
pub struct Format {
    pub name: &'static str,
    pub w: i64,
    pub h: i64,
    pub fps: f64,
}

pub fn formats(names: &[String]) -> Vec<Format> {
    let all = [Format { name: "4x5", w: 1080, h: 1350, fps: 24.0 }, Format { name: "9x16", w: 1080, h: 1920, fps: 24.0 }];
    let v: Vec<Format> = all.iter().filter(|f| names.iter().any(|n| n == f.name)).cloned().collect();
    if v.is_empty() { vec![all[0].clone()] } else { v }
}

fn check(name: &str, ok: Option<bool>, level: &str, detail: String) -> Value {
    json!({"name": name, "ok": ok, "level": level, "detail": detail})
}

/// Turns measurements into the QA checks. `ok: null` means "not checked by a machine": a person must look.
pub fn qa_checks(p: &Probe, fmts: &[Format], black: &[(f64, f64)], loud: Option<(f64, f64)>, decode_errors: usize) -> Vec<Value> {
    let mut c = vec![];
    let (w, h) = p.display();
    let fit = fmts.iter().find(|f| f.w == w && f.h == h);
    c.push(check("Dimensions", Some(fit.is_some()), "fail", format!("{w}x{h}; expected {}", fmts.iter().map(|f| format!("{}x{} ({})", f.w, f.h, f.name)).collect::<Vec<_>>().join(" or "))));
    c.push(check("Video codec", Some(p.vcodec == "h264"), "fail", format!("{} (expected h264)", p.vcodec)));
    c.push(check("Audio codec", Some(p.acodec.as_deref() == Some("aac")), "fail", format!("{} (expected aac)", p.acodec.clone().unwrap_or_else(|| "no audio".into()))));
    let want = fit.map(|f| f.fps).unwrap_or(24.0);
    c.push(check("Frame rate", Some((p.fps - want).abs() < 0.05), "fail", format!("{:.2} fps (expected {:.0})", p.fps, want)));
    c.push(check("Duration", Some(p.duration > 1.0), "fail", format!("{:.1} s", p.duration)));
    c.push(check("File integrity", Some(decode_errors == 0), "fail", if decode_errors == 0 { "decoded end to end without errors".into() } else { format!("{decode_errors} decode error line(s)") }));
    let long_black: Vec<_> = black.iter().filter(|(_, d)| *d >= 0.5).collect();
    c.push(check("Black frames", Some(long_black.is_empty()), "warn", if long_black.is_empty() { "no black segment of 0.5 s or more".into() } else { format!("black at {}", long_black.iter().map(|(s, d)| format!("{s:.1}s for {d:.1}s")).collect::<Vec<_>>().join(", ")) }));
    match loud {
        Some((lufs, peak)) => {
            c.push(check("Loudness", Some((lufs + 14.0).abs() <= 1.5), "warn", format!("{lufs:.1} LUFS (target -14, tolerance 1.5)")));
            c.push(check("Audio peak", Some(peak <= -1.0), "warn", format!("{peak:.1} dBFS (limit -1.0)")));
        }
        None => {
            c.push(check("Loudness", None, "warn", "not measured (no audio or ffmpeg could not measure it)".into()));
        }
    }
    for (n, why) in [
        ("Text cut off or overlapping", "needs visual review of the frame sheet"),
        ("Legibility and safe zones", "needs visual review of the frame sheet"),
        ("Subtitle fit", "needs visual review of the frame sheet"),
        ("Audio and picture sync", "not measured: a person must play the video"),
        ("Framing quality", "needs visual review of the frame sheet"),
    ] {
        c.push(check(n, None, "info", why.into()));
    }
    c
}

/// Runs every machine check on one export and writes a frame sheet into `out_dir`.
pub fn qa_export(path: &Path, fmts: &[Format], out_dir: &Path, tag: &str) -> Result<Value, String> {
    let ffm = ffmpeg_bin().ok_or("ffmpeg is not installed")?;
    let probe = ffprobe(path)?;
    let p = path.to_string_lossy().to_string();
    let run = |args: &[&str]| exec::run_cmd(Path::new("/"), &ffm, args, 300);
    let black = run(&["-nostats", "-i", &p, "-vf", "blackdetect=d=0.5:pix_th=0.10", "-an", "-f", "null", "-"]).map(|o| parse_blackdetect(&o.stderr)).unwrap_or_default();
    let loud = if probe.acodec.is_some() { run(&["-nostats", "-i", &p, "-af", "ebur128=peak=true", "-vn", "-f", "null", "-"]).ok().and_then(|o| parse_ebur128(&o.stderr)) } else { None };
    let dec = run(&["-v", "error", "-i", &p, "-f", "null", "-"]).map(|o| o.stderr.lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(1);
    let _ = std::fs::create_dir_all(out_dir);
    let sheet = out_dir.join(format!("{tag}_frames.jpg"));
    let fps = format!("fps={:.5}", 6.0 / probe.duration.max(1.0));
    let vf = format!("{fps},scale=360:-2,tile=3x2");
    let made = run(&["-y", "-v", "error", "-i", &p, "-vf", &vf, "-frames:v", "1", &sheet.to_string_lossy()]).map(|o| o.code == Some(0)).unwrap_or(false) && sheet.is_file();
    let checks = qa_checks(&probe, fmts, &black, loud, dec);
    let failed = checks.iter().filter(|c| c["ok"] == false && c["level"] == "fail").count();
    let warned = checks.iter().filter(|c| c["ok"] == false && c["level"] == "warn").count();
    Ok(json!({"probe": probe.to_json(), "checks": checks, "failed": failed, "warnings": warned, "frame_sheet": if made { Some(sheet.to_string_lossy().to_string()) } else { None },
              "machine_verdict": if failed == 0 { "machine checks passed; visual review still required" } else { "machine checks failed" }}))
}

// ---------------------------------------------------------------------------------------
// Technical inventory (incremental)
// ---------------------------------------------------------------------------------------

pub fn walk_public(dir: &Path, out: &mut Vec<PathBuf>, cap: usize) {
    walk(dir, out, cap)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, cap: usize) {
    if out.len() >= cap {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let p = e.path();
        if ft.is_dir() {
            walk(&p, out, cap);
        } else if ft.is_file() && p.extension().and_then(|x| x.to_str()).map(|x| VIDEO_EXT.contains(&x.to_lowercase().as_str())).unwrap_or(false) {
            out.push(p);
            if out.len() >= cap {
                return;
            }
        }
    }
}

fn head_hash(path: &Path) -> Option<String> {
    let out = exec::run_cmd(Path::new("/"), Path::new("/bin/sh"), &["-c", "head -c 1048576 \"$1\" | /usr/bin/shasum -a 256", "_", &path.to_string_lossy()], 60).ok()?;
    out.stdout.split_whitespace().next().map(String::from)
}

fn thumb(ffm: &Path, path: &Path, dur: f64, dest: &Path) -> bool {
    if dest.is_file() {
        return true;
    }
    let _ = std::fs::create_dir_all(dest.parent().unwrap());
    let t = format!("{:.2}", (dur * 0.1).max(0.0));
    exec::run_cmd(Path::new("/"), ffm, &["-y", "-v", "error", "-ss", &t, "-i", &path.to_string_lossy(), "-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "5", &dest.to_string_lossy()], 60).map(|o| o.code == Some(0)).unwrap_or(false) && dest.is_file()
}

pub struct InvOptions<'a> {
    pub root: &'a Path,
    pub cache: &'a Path,
    pub thumbs: &'a Path,
    pub thumb_limit: usize,
    pub max_files: usize,
    pub stop: &'a dyn Fn() -> bool,
}

/// Probes new or changed videos only. The root is never written to.
pub fn inventory(o: &InvOptions) -> Result<Value, String> {
    if !o.root.is_dir() {
        return Err(format!("media folder not found: {} (is the volume mounted?)", o.root.display()));
    }
    let ffm = ffmpeg_bin();
    ffprobe_bin().ok_or("ffprobe is not installed")?;
    let mut files = vec![];
    walk(o.root, &mut files, o.max_files);
    let mut cache: Value = std::fs::read_to_string(o.cache).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({"version": 1, "files": {}}));
    let mut new_cache = serde_json::Map::new();
    let (mut probed, mut reused, mut thumbs_made, mut errors) = (0usize, 0usize, 0usize, vec![]);
    let mut interrupted = false;
    for (i, f) in files.iter().enumerate() {
        if i % 10 == 0 && (o.stop)() {
            interrupted = true;
            break;
        }
        let rel = f.strip_prefix(o.root).unwrap_or(f).to_string_lossy().to_string();
        let Ok(md) = std::fs::metadata(f) else { continue };
        let size = md.len();
        let mtime = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let prev = cache["files"].get(&rel).cloned();
        let mut entry = match prev {
            Some(p) if p["size"] == json!(size) && p["mtime"] == json!(mtime) && p["probe"].is_object() => {
                reused += 1;
                p
            }
            _ => match ffprobe(f) {
                Ok(pr) => {
                    probed += 1;
                    json!({"size": size, "mtime": mtime, "probe": pr.to_json()})
                }
                Err(e) => {
                    errors.push(json!({"path": rel, "error": e}));
                    json!({"size": size, "mtime": mtime, "error": e})
                }
            },
        };
        if entry["probe"].is_object() && entry["thumb"].is_null() && thumbs_made < o.thumb_limit {
            if let Some(ffm) = &ffm {
                let dest = o.thumbs.join(format!("{}.jpg", crate::memory::slug(&format!("{rel}-{size}"))));
                if thumb(ffm, f, entry["probe"]["duration"].as_f64().unwrap_or(0.0), &dest) {
                    entry["thumb"] = json!(dest.to_string_lossy());
                    thumbs_made += 1;
                }
            }
        }
        new_cache.insert(rel, entry);
    }
    if interrupted {
        // keep what the previous run knew about files this run did not reach
        if let Some(old) = cache["files"].as_object() {
            for (k, v) in old {
                if !new_cache.contains_key(k) && o.root.join(k).is_file() {
                    new_cache.insert(k.clone(), v.clone());
                }
            }
        }
    }
    // Probable duplicates: same size and duration, then the same first megabyte.
    let mut groups: BTreeMap<(u64, i64), Vec<String>> = BTreeMap::new();
    for (k, v) in &new_cache {
        if let (Some(s), Some(d)) = (v["size"].as_u64(), v["probe"]["duration"].as_f64()) {
            groups.entry((s, (d * 100.0) as i64)).or_default().push(k.clone());
        }
    }
    let mut dups: Vec<Value> = vec![];
    for (_, names) in groups.iter().filter(|(_, n)| n.len() > 1) {
        let mut by_hash: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in names {
            let cached = new_cache[n]["head_hash"].as_str().map(String::from);
            let h = cached.or_else(|| head_hash(&o.root.join(n)));
            if let Some(h) = h {
                if let Some(e) = new_cache.get_mut(n) {
                    e["head_hash"] = json!(h);
                }
                by_hash.entry(h).or_default().push(n.clone());
            }
        }
        for (_, g) in by_hash.into_iter().filter(|(_, g)| g.len() > 1) {
            dups.push(json!(g));
        }
    }
    let cache_out = json!({"version": 1, "files": Value::Object(new_cache.clone())});
    if let Some(parent) = o.cache.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(o.cache, cache_out.to_string()).map_err(|e| e.to_string())?;

    let ok: Vec<(&String, &Value)> = new_cache.iter().filter(|(_, v)| v["probe"].is_object()).collect();
    let mut by_folder: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let mut by_format: BTreeMap<String, usize> = BTreeMap::new();
    let mut no_audio = 0;
    for (k, v) in &ok {
        let folder = k.rsplit_once('/').map(|x| x.0).unwrap_or(".").to_string();
        let e = by_folder.entry(folder).or_default();
        e.0 += 1;
        e.1 += v["probe"]["duration"].as_f64().unwrap_or(0.0);
        *by_format.entry(format!("{}x{} {} {:.0} fps {}", v["probe"]["width"], v["probe"]["height"], v["probe"]["orientation"].as_str().unwrap_or(""), v["probe"]["fps"].as_f64().unwrap_or(0.0), v["probe"]["vcodec"].as_str().unwrap_or(""))).or_default() += 1;
        if v["probe"]["acodec"].is_null() {
            no_audio += 1;
        }
    }
    let total_dur: f64 = ok.iter().map(|(_, v)| v["probe"]["duration"].as_f64().unwrap_or(0.0)).sum();
    let thumbs_total = new_cache.values().filter(|v| v["thumb"].is_string()).count();
    Ok(json!({
        "files_found": files.len(), "probed_now": probed, "reused_from_cache": reused, "unreadable": errors.len(), "errors": errors,
        "total_seconds": total_dur, "with_no_audio": no_audio, "interrupted": interrupted,
        "by_folder": by_folder.iter().map(|(k, v)| json!({"folder": k, "clips": v.0, "seconds": v.1})).collect::<Vec<_>>(),
        "by_format": by_format.iter().map(|(k, v)| json!({"format": k, "clips": v})).collect::<Vec<_>>(),
        "probable_duplicates": dups,
        "thumbnails": thumbs_total, "thumbnails_made_now": thumbs_made,
        "cache": o.cache.to_string_lossy(),
        "clips": ok.iter().map(|(k, v)| json!({"path": k, "duration": v["probe"]["duration"], "w": v["probe"]["width"], "h": v["probe"]["height"], "orientation": v["probe"]["orientation"], "creation_time": v["probe"]["creation_time"], "thumb": v["thumb"]})).collect::<Vec<_>>(),
        "not_done": ["transcription", "semantic analysis (people, products, moments)", "contact sheets", "repeated-fragment detection"],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_video(dir: &Path, name: &str, secs: u32, tone: bool) -> PathBuf {
        let p = dir.join(name);
        let ffm = ffmpeg_bin().expect("ffmpeg");
        let mut args: Vec<String> = vec!["-y".into(), "-v".into(), "error".into(), "-f".into(), "lavfi".into(), "-i".into(), format!("testsrc=size=1080x1350:rate=24:duration={secs}")];
        if tone {
            args.extend(["-f".into(), "lavfi".into(), "-i".into(), format!("sine=frequency=440:duration={secs}")]);
        }
        args.extend(["-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into()]);
        if tone {
            args.extend(["-c:a".into(), "aac".into()]);
        }
        args.push(p.to_string_lossy().to_string());
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let o = exec::run_cmd(Path::new("/"), &ffm, &refs, 120).unwrap();
        assert_eq!(o.code, Some(0), "{}", o.stderr);
        p
    }

    #[test]
    fn a_missing_media_folder_is_a_clear_error_and_a_corrupt_file_is_reported_not_fatal() {
        let stop = || false;
        let o = InvOptions { root: Path::new("/nonexistent/volume"), cache: Path::new("/tmp/x.json"), thumbs: Path::new("/tmp/t"), thumb_limit: 1, max_files: 1, stop: &stop };
        assert!(inventory(&o).unwrap_err().contains("is the volume mounted"));
        if ffprobe_bin().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("sos_bad_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("m")).unwrap();
        std::fs::write(dir.join("m/broken.mp4"), b"not really a video").unwrap();
        let (cache, thumbs, root) = (dir.join("c.json"), dir.join("t"), dir.join("m"));
        let r = inventory(&InvOptions { root: &root, cache: &cache, thumbs: &thumbs, thumb_limit: 1, max_files: 10, stop: &stop }).unwrap();
        assert_eq!(r["unreadable"], 1);
    }

    #[test]
    fn probe_json_is_parsed_with_rotation_and_without_location_tags() {
        let v = json!({"streams": [{"codec_type": "video", "codec_name": "hevc", "width": 2160, "height": 3840, "avg_frame_rate": "30000/1001", "side_data_list": [{"rotation": -90}]}, {"codec_type": "audio", "codec_name": "aac"}],
                       "format": {"duration": "12.5", "tags": {"creation_time": "2026-10-22T18:50:00Z", "location": "+37.1-005.9/"}}});
        let p = parse_probe(&v).unwrap();
        assert_eq!(p.display(), (3840, 2160));
        assert_eq!(p.orientation(), "horizontal");
        assert!((p.fps - 29.97).abs() < 0.01);
        assert!(!p.to_json().to_string().contains("37.1"), "GPS must not be copied");
    }

    #[test]
    fn ffmpeg_output_is_parsed() {
        assert_eq!(parse_blackdetect("[blackdetect @ 0x1] black_start:3.5 black_end:5 black_duration:1.5\nother"), vec![(3.5, 1.5)]);
        let s = "...\n[Parsed_ebur128_0 @ 0x1] Summary:\n\n  Integrated loudness:\n    I:         -14.2 LUFS\n    Threshold: -24.3 LUFS\n\n  True peak:\n    Peak:       -1.5 dBFS\n";
        assert_eq!(parse_ebur128(s), Some((-14.2, -1.5)));
    }

    #[test]
    fn qa_separates_machine_checks_from_things_a_person_must_see() {
        let p = Probe { duration: 25.0, width: 1080, height: 1350, rotation: 0, fps: 24.0, vcodec: "h264".into(), acodec: Some("aac".into()), creation_time: None };
        let c = qa_checks(&p, &formats(&["4x5".into()]), &[], Some((-14.1, -2.0)), 0);
        assert!(c.iter().filter(|x| x["level"] == "fail").all(|x| x["ok"] == true));
        assert!(c.iter().any(|x| x["name"] == "Text cut off or overlapping" && x["ok"].is_null()), "visual items stay unchecked");
        let bad = qa_checks(&Probe { width: 1080, height: 1080, ..p.clone() }, &formats(&["4x5".into()]), &[(2.0, 1.0)], Some((-20.0, 0.5)), 2);
        let failed: Vec<_> = bad.iter().filter(|x| x["ok"] == false).map(|x| x["name"].as_str().unwrap().to_string()).collect();
        for n in ["Dimensions", "File integrity", "Black frames", "Loudness", "Audio peak"] {
            assert!(failed.contains(&n.to_string()), "{n} should fail: {failed:?}");
        }
    }

    #[test]
    fn real_files_inventory_is_incremental_and_never_writes_to_the_media_folder() {
        if ffmpeg_bin().is_none() || ffprobe_bin().is_none() {
            eprintln!("ffmpeg not installed: skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("sos_vt_{}_{}", std::process::id(), uuid::Uuid::new_v4()));
        let media = dir.join("media/sub");
        std::fs::create_dir_all(&media).unwrap();
        let a = make_video(&media, "a.mp4", 3, true);
        make_video(&media, "b.mp4", 2, false);
        std::fs::copy(&a, media.join("a_copy.mp4")).unwrap();
        std::fs::write(media.join("notes.txt"), "not a video").unwrap();
        let before = std::fs::read_dir(&media).unwrap().count();
        let root = dir.join("media");
        let (cache, thumbs) = (dir.join("data/inv.json"), dir.join("data/thumbs"));
        let stop = || false;
        let o = InvOptions { root: &root, cache: &cache, thumbs: &thumbs, thumb_limit: 10, max_files: 100, stop: &stop };
        let r1 = inventory(&o).unwrap();
        assert_eq!(r1["files_found"], 3);
        assert_eq!(r1["probed_now"], 3);
        assert_eq!(r1["with_no_audio"], 1);
        assert_eq!(r1["thumbnails"], 3);
        assert_eq!(r1["probable_duplicates"].as_array().unwrap().len(), 1, "a.mp4 and its copy");
        let r2 = inventory(&o).unwrap();
        assert_eq!(r2["probed_now"], 0, "nothing is analysed twice");
        assert_eq!(r2["reused_from_cache"], 3);
        std::fs::write(media.join("c.mp4"), std::fs::read(&a).unwrap()).unwrap();
        let r3 = inventory(&o).unwrap();
        assert_eq!(r3["probed_now"], 1, "only the new file is probed");
        assert_eq!(std::fs::read_dir(&media).unwrap().count(), before + 1, "the media folder only has the files that were put there");
        assert!(r3["not_done"].as_array().unwrap().iter().any(|x| x == "transcription"), "the report says what was not done");
    }

    /// Manual: VIDEO_REAL_ROOT=/path cargo test real_library -- --ignored --nocapture. Read-only on the folder.
    #[test]
    #[ignore]
    fn real_library_timing() {
        let Ok(root) = std::env::var("VIDEO_REAL_ROOT") else { return };
        let dir = std::env::temp_dir().join(format!("sos_real_{}", uuid::Uuid::new_v4()));
        let stop = || false;
        let (cache, thumbs, root) = (dir.join("c.json"), dir.join("t"), PathBuf::from(root));
        let o = InvOptions { root: &root, cache: &cache, thumbs: &thumbs, thumb_limit: 80, max_files: 5000, stop: &stop };
        let t = std::time::Instant::now();
        let r = inventory(&o).unwrap();
        eprintln!("first run {:?}: found {} probed {} unreadable {} thumbs {} dups {}", t.elapsed(), r["files_found"], r["probed_now"], r["unreadable"], r["thumbnails"], r["probable_duplicates"].as_array().unwrap().len());
        let t = std::time::Instant::now();
        let r2 = inventory(&o).unwrap();
        eprintln!("second run {:?}: probed {} reused {}", t.elapsed(), r2["probed_now"], r2["reused_from_cache"]);
    }

    #[test]
    fn real_export_qa_measures_and_flags_a_wrong_format() {
        if ffmpeg_bin().is_none() || ffprobe_bin().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("sos_qa_{}_{}", std::process::id(), uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let v = make_video(&dir, "e.mp4", 4, true);
        let r = qa_export(&v, &formats(&["4x5".into()]), &dir.join("qa"), "e").unwrap();
        let by = |n: &str| r["checks"].as_array().unwrap().iter().find(|c| c["name"] == n).cloned().unwrap();
        assert_eq!(by("Dimensions")["ok"], true);
        assert_eq!(by("File integrity")["ok"], true);
        assert_eq!(by("Video codec")["ok"], true);
        assert!(r["frame_sheet"].is_string() && Path::new(r["frame_sheet"].as_str().unwrap()).is_file());
        assert!(by("Loudness")["detail"].as_str().unwrap().contains("LUFS"), "loudness was really measured");
        let r2 = qa_export(&v, &formats(&["9x16".into()]), &dir.join("qa2"), "e").unwrap();
        assert!(r2["failed"].as_i64().unwrap() >= 1, "4:5 file must fail a 9:16 expectation");
    }
}
