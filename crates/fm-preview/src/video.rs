//! Reprodutor de pré-visualização de vídeo para QuickLook (`Space`) sem bindings C/C++ linkados.
//!
//! Mantém o binário 100% Rust puro utilizando `ffmpeg`/`ffprobe` instalados no sistema sob demanda:
//! - Áudio PCM estéreo (`48 kHz f32le`) via `rodio` 0.21 (Play/Pause instantâneo e controle de mudo);
//! - Vídeo decodificado em thread dedicada (`rawvideo rgba` escalado ao viewport) sincronizado ao relógio de reprodução;
//! - Suporte a modo minimizado (pausa envio de quadros à GPU mantendo o áudio tocando sem interrupção);
//! - Fallback limpo quando `ffmpeg` não estiver instalado no sistema.

use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use rodio::{OutputStream, OutputStreamBuilder, Sink, Source};

use crate::ThumbnailRgba;

const AUDIO_SAMPLE_RATE: u32 = 48_000;
const AUDIO_CHANNELS: u16 = 2;
const VIDEO_TARGET_FPS: f32 = 24.0;
const VIDEO_MAX_SIDE: u32 = 960;

/// Erro amigável ao iniciar pré-visualização de vídeo no QuickLook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoPreviewError {
    FfmpegNotFound,
    UnsupportedSource,
    ProbeFailed(String),
    PlaybackFailed(String),
}

/// Metadados extraídos de um arquivo de vídeo.
#[derive(Debug, Clone)]
pub struct VideoProbeMeta {
    pub duration_secs: f32,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub has_audio: bool,
    pub format_label: &'static str,
}

/// Fotografia instantânea do player de vídeo para atualização da UI.
#[derive(Debug, Clone)]
pub struct VideoPlaybackSnapshot {
    pub position_secs: f32,
    pub duration_secs: f32,
    pub is_playing: bool,
    pub is_muted: bool,
    pub finished: bool,
    pub frame: Option<(u64, Arc<ThumbnailRgba>)>,
}

/// Retorna `true` se a extensão corresponde a um formato de vídeo suportado no QuickLook.
#[must_use]
pub fn is_video_extension(ext: Option<&str>) -> bool {
    let Some(ext) = ext else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "wmv" | "flv" | "ogv" | "ts"
    )
}

/// Rótulo curto de formato de vídeo para exibição na interface.
#[must_use]
pub fn video_format_label(ext: Option<&str>) -> &'static str {
    match ext
        .map(str::to_ascii_lowercase)
        .as_deref()
        .unwrap_or_default()
    {
        "mp4" | "m4v" => "MP4",
        "mkv" => "MKV",
        "webm" => "WEBM",
        "mov" => "MOV",
        "avi" => "AVI",
        "wmv" => "WMV",
        "flv" => "FLV",
        "ogv" => "OGV",
        "ts" => "MPEG-TS",
        _ => "VIDEO",
    }
}

/// Detecta binários `ffmpeg` (obrigatório) e `ffprobe` (opcional) disponíveis no sistema.
#[must_use]
pub fn detect_ffmpeg_tools() -> Option<(PathBuf, Option<PathBuf>)> {
    let ffmpeg = find_tool_in_path("ffmpeg")?;
    let ffprobe = find_tool_in_path("ffprobe");
    Some((ffmpeg, ffprobe))
}

fn find_tool_in_path(name: &str) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        for dir in ["/usr/bin", "/usr/local/bin", "/app/bin"] {
            let candidate = Path::new(dir).join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Extrai metadados básicos de vídeo via `ffprobe` (ou fallback via `ffmpeg -i`).
pub fn probe_video_meta(
    path: &Path,
    ffmpeg: &Path,
    ffprobe: Option<&Path>,
) -> Result<VideoProbeMeta, VideoPreviewError> {
    let ext = path.extension().and_then(|e| e.to_str());
    let format_label = video_format_label(ext);

    if let Some(probe_bin) = ffprobe
        && let Ok(out) = hidden_command(probe_bin)
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration:stream=codec_type,width,height,r_frame_rate",
                "-of",
                "default=noprint_wrappers=1",
            ])
            .arg(path)
            .output()
        && out.status.success()
    {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Some(meta) = parse_ffprobe_kv_output(&stdout, format_label) {
            return Ok(meta);
        }
    }

    // Fallback leve via `ffmpeg -i <arquivo>` (imprime resumo no stderr).
    let out = hidden_command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .output()
        .map_err(|e| VideoPreviewError::ProbeFailed(e.to_string()))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    parse_ffmpeg_stderr_probe(&stderr, format_label).ok_or_else(|| {
        VideoPreviewError::ProbeFailed("não foi possível ler metadados do vídeo".to_owned())
    })
}

pub(crate) fn parse_ffprobe_kv_output(
    output: &str,
    format_label: &'static str,
) -> Option<VideoProbeMeta> {
    let mut duration_secs: f32 = 0.0;
    let mut width: u32 = 0;
    let mut height: u32 = 0;
    let mut fps: f32 = VIDEO_TARGET_FPS;
    let mut has_audio = false;
    let mut in_video_stream = false;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        match key {
            "codec_type" => {
                in_video_stream = val == "video";
                if val == "audio" {
                    has_audio = true;
                }
            }
            "width" if in_video_stream && width == 0 => {
                if let Ok(w) = val.parse::<u32>() {
                    width = w;
                }
            }
            "height" if in_video_stream && height == 0 => {
                if let Ok(h) = val.parse::<u32>() {
                    height = h;
                }
            }
            "r_frame_rate" if in_video_stream => {
                if let Some(parsed_fps) = parse_fraction_fps(val) {
                    fps = parsed_fps.clamp(5.0, 60.0);
                }
            }
            "duration" => {
                if let Ok(d) = val.parse::<f32>()
                    && d.is_finite()
                    && d > 0.0
                {
                    duration_secs = d;
                }
            }
            _ => {}
        }
    }

    if width == 0 || height == 0 {
        return None;
    }

    Some(VideoProbeMeta {
        duration_secs,
        width,
        height,
        fps,
        has_audio,
        format_label,
    })
}

fn parse_fraction_fps(raw: &str) -> Option<f32> {
    if let Some((num_s, den_s)) = raw.split_once('/') {
        let num = num_s.parse::<f32>().ok()?;
        let den = den_s.parse::<f32>().ok()?;
        if den > 0.0 && num > 0.0 {
            return Some(num / den);
        }
        return None;
    }
    raw.parse::<f32>().ok().filter(|v| *v > 0.0)
}

pub(crate) fn parse_ffmpeg_stderr_probe(
    stderr: &str,
    format_label: &'static str,
) -> Option<VideoProbeMeta> {
    let mut duration_secs: f32 = 0.0;
    let mut width: u32 = 0;
    let mut height: u32 = 0;
    let mut has_audio = false;

    for line in stderr.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Duration:")
            && let Some(time_part) = rest.split(',').next()
        {
            duration_secs = parse_hms_duration(time_part.trim()).unwrap_or(0.0);
        }
        if trimmed.contains("Audio:") {
            has_audio = true;
        }
        if trimmed.contains("Video:") && width == 0 {
            for token in trimmed.split([',', ' ']) {
                if let Some((ws, hs)) = token.split_once('x')
                    && let (Ok(w), Ok(h)) = (ws.parse::<u32>(), hs.parse::<u32>())
                    && w >= 16
                    && h >= 16
                {
                    width = w;
                    height = h;
                    break;
                }
            }
        }
    }

    if width == 0 || height == 0 {
        return None;
    }
    Some(VideoProbeMeta {
        duration_secs,
        width,
        height,
        fps: VIDEO_TARGET_FPS,
        has_audio,
        format_label,
    })
}

fn parse_hms_duration(raw: &str) -> Option<f32> {
    let mut parts = raw.split(':');
    let h = parts.next()?.parse::<f32>().ok()?;
    let m = parts.next()?.parse::<f32>().ok()?;
    let s = parts.next()?.parse::<f32>().ok()?;
    Some((h * 3600.0 + m * 60.0 + s).max(0.0))
}

/// Calcula dimensões pares de saída escaladas preservando proporção até `max_side`.
#[must_use]
pub fn compute_scaled_video_dims(src_w: u32, src_h: u32, max_side: u32) -> (u32, u32) {
    let sw = src_w.max(2);
    let sh = src_h.max(2);
    let scale = if sw.max(sh) > max_side {
        max_side as f32 / sw.max(sh) as f32
    } else {
        1.0
    };
    let w = (((sw as f32 * scale).round() as u32) & !1).max(2);
    let h = (((sh as f32 * scale).round() as u32) & !1).max(2);
    (w, h)
}

enum VideoCommand {
    TogglePlayPause,
    ToggleMute,
    Seek(f32),
    Stop,
}

struct VideoClock {
    base_secs: f32,
    resumed_at: Option<Instant>,
    is_playing: bool,
    is_muted: bool,
    finished: bool,
}

impl VideoClock {
    fn position(&self, duration_secs: f32) -> f32 {
        let elapsed = self
            .resumed_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        let raw = self.base_secs + elapsed;
        if duration_secs > 0.0 {
            raw.clamp(0.0, duration_secs)
        } else {
            raw.max(0.0)
        }
    }

    fn pause(&mut self, duration_secs: f32) {
        if self.is_playing {
            self.base_secs = self.position(duration_secs);
            self.resumed_at = None;
            self.is_playing = false;
        }
    }

    fn play(&mut self) {
        if !self.is_playing {
            self.resumed_at = Some(Instant::now());
            self.is_playing = true;
            self.finished = false;
        }
    }

    fn seek(&mut self, target: f32, duration_secs: f32) {
        self.base_secs = if duration_secs > 0.0 {
            target.clamp(0.0, duration_secs)
        } else {
            target.max(0.0)
        };
        self.resumed_at = if self.is_playing {
            Some(Instant::now())
        } else {
            None
        };
        self.finished = false;
    }
}

/// Fonte streaming PCM (`48 kHz`, estéreo `f32`) alimentada pelo pipe de áudio do `ffmpeg`.
struct PipeAudioSource {
    rx: mpsc::Receiver<Vec<f32>>,
    buf: VecDeque<f32>,
    stop: Arc<AtomicBool>,
}

impl Iterator for PipeAudioSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(s) = self.buf.pop_front() {
            return Some(s);
        }
        while !self.stop.load(Ordering::Relaxed) {
            match self.rx.recv_timeout(Duration::from_millis(50)) {
                Ok(chunk) if !chunk.is_empty() => {
                    self.buf.extend(chunk);
                    return self.buf.pop_front();
                }
                Ok(_) => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => return Some(0.0),
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
        None
    }
}

impl Source for PipeAudioSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        AUDIO_CHANNELS
    }

    fn sample_rate(&self) -> u32 {
        AUDIO_SAMPLE_RATE
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

type SharedVideoFrame = Arc<Mutex<Option<(u64, Arc<ThumbnailRgba>)>>>;

/// Controlador thread-safe do player de vídeo em segundo plano para o QuickLook.
pub struct VideoPreviewPlayer {
    cmd_tx: mpsc::Sender<VideoCommand>,
    meta: VideoProbeMeta,
    clock: Arc<Mutex<VideoClock>>,
    latest_frame: SharedVideoFrame,
    frames_paused: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

impl std::fmt::Debug for VideoPreviewPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoPreviewPlayer")
            .field("meta", &self.meta)
            .finish()
    }
}

impl VideoPreviewPlayer {
    /// Inicia a reprodução de vídeo em thread dedicada (auto-play imediato).
    pub async fn start(path: PathBuf) -> Result<Self, VideoPreviewError> {
        tokio::task::spawn_blocking(move || Self::start_sync(path))
            .await
            .map_err(|e| VideoPreviewError::PlaybackFailed(e.to_string()))?
    }

    fn start_sync(path: PathBuf) -> Result<Self, VideoPreviewError> {
        let Some((ffmpeg, ffprobe)) = detect_ffmpeg_tools() else {
            return Err(VideoPreviewError::FfmpegNotFound);
        };
        let meta = probe_video_meta(&path, &ffmpeg, ffprobe.as_deref())?;

        let (cmd_tx, cmd_rx) = mpsc::channel::<VideoCommand>();
        let clock = Arc::new(Mutex::new(VideoClock {
            base_secs: 0.0,
            resumed_at: Some(Instant::now()),
            is_playing: true,
            is_muted: false,
            finished: false,
        }));
        let latest_frame: SharedVideoFrame = Arc::new(Mutex::new(None));
        let frames_paused = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));

        let clock_w = Arc::clone(&clock);
        let frame_w = Arc::clone(&latest_frame);
        let paused_w = Arc::clone(&frames_paused);
        let stopped_w = Arc::clone(&stopped);
        let meta_w = meta.clone();

        std::thread::Builder::new()
            .name("fm-video-preview".to_owned())
            .spawn(move || {
                video_controller_loop(
                    path, ffmpeg, meta_w, cmd_rx, clock_w, frame_w, paused_w, stopped_w,
                );
            })
            .map_err(|e| VideoPreviewError::PlaybackFailed(e.to_string()))?;

        Ok(Self {
            cmd_tx,
            meta,
            clock,
            latest_frame,
            frames_paused,
            stopped,
        })
    }

    #[must_use]
    pub fn meta(&self) -> &VideoProbeMeta {
        &self.meta
    }

    pub fn toggle_play_pause(&self) {
        let _ = self.cmd_tx.send(VideoCommand::TogglePlayPause);
    }

    pub fn toggle_mute(&self) {
        let _ = self.cmd_tx.send(VideoCommand::ToggleMute);
    }

    pub fn seek(&self, target_secs: f32) {
        let _ = self.cmd_tx.send(VideoCommand::Seek(target_secs));
    }

    /// Pausa envio de quadros à GPU quando minimizado, mantendo o áudio ativo.
    pub fn set_minimized(&self, minimized: bool) {
        self.frames_paused.store(minimized, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            let _ = self.cmd_tx.send(VideoCommand::Stop);
        }
    }

    /// Snapshot atual para renderização da UI (posição, flags e frame mais recente).
    #[must_use]
    pub fn snapshot(&self, last_frame_seq: u64) -> VideoPlaybackSnapshot {
        let (position_secs, is_playing, is_muted, finished) = self
            .clock
            .lock()
            .map(|c| {
                (
                    c.position(self.meta.duration_secs),
                    c.is_playing,
                    c.is_muted,
                    c.finished,
                )
            })
            .unwrap_or((0.0, false, false, false));

        let frame = self
            .latest_frame
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|(seq, _)| *seq != last_frame_seq);

        VideoPlaybackSnapshot {
            position_secs,
            duration_secs: self.meta.duration_secs,
            is_playing,
            is_muted,
            finished,
            frame,
        }
    }
}

impl Drop for VideoPreviewPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

struct ActiveStreamHandles {
    generation_stop: Arc<AtomicBool>,
    video_child: Option<Child>,
    audio_child: Option<Child>,
}

impl ActiveStreamHandles {
    fn terminate(mut self) {
        self.generation_stop.store(true, Ordering::SeqCst);
        if let Some(mut child) = self.video_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(mut child) = self.audio_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn video_controller_loop(
    path: PathBuf,
    ffmpeg: PathBuf,
    meta: VideoProbeMeta,
    cmd_rx: mpsc::Receiver<VideoCommand>,
    clock: Arc<Mutex<VideoClock>>,
    latest_frame: SharedVideoFrame,
    frames_paused: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
) {
    let audio_stream: Option<OutputStream> = OutputStreamBuilder::open_default_stream().ok();
    let mut audio_sink: Option<Sink> = audio_stream.as_ref().map(|s| Sink::connect_new(s.mixer()));
    let frame_seq = Arc::new(AtomicU64::new(1));

    let mut active = spawn_av_streams(
        &path,
        &ffmpeg,
        &meta,
        0.0,
        audio_stream.as_ref(),
        &mut audio_sink,
        &clock,
        &latest_frame,
        &frame_seq,
        &frames_paused,
    );

    while !stopped.load(Ordering::Relaxed) {
        match cmd_rx.recv_timeout(Duration::from_millis(60)) {
            Ok(VideoCommand::TogglePlayPause) => {
                if let Ok(mut c) = clock.lock() {
                    if c.is_playing {
                        c.pause(meta.duration_secs);
                        if let Some(sink) = &audio_sink {
                            sink.pause();
                        }
                    } else {
                        c.play();
                        if let Some(sink) = &audio_sink {
                            sink.play();
                        }
                    }
                }
            }
            Ok(VideoCommand::ToggleMute) => {
                if let Ok(mut c) = clock.lock() {
                    c.is_muted = !c.is_muted;
                    if let Some(sink) = &audio_sink {
                        sink.set_volume(if c.is_muted { 0.0 } else { 1.0 });
                    }
                }
            }
            Ok(VideoCommand::Seek(target_secs)) => {
                active.terminate();
                let target = if meta.duration_secs > 0.0 {
                    target_secs.clamp(0.0, (meta.duration_secs - 0.1).max(0.0))
                } else {
                    target_secs.max(0.0)
                };
                if let Ok(mut c) = clock.lock() {
                    c.seek(target, meta.duration_secs);
                }
                active = spawn_av_streams(
                    &path,
                    &ffmpeg,
                    &meta,
                    target,
                    audio_stream.as_ref(),
                    &mut audio_sink,
                    &clock,
                    &latest_frame,
                    &frame_seq,
                    &frames_paused,
                );
            }
            Ok(VideoCommand::Stop) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    active.terminate();
    if let Some(sink) = audio_sink {
        sink.stop();
    }
    drop(audio_stream);
}

#[allow(clippy::too_many_arguments)]
fn spawn_av_streams(
    path: &Path,
    ffmpeg: &Path,
    meta: &VideoProbeMeta,
    start_secs: f32,
    audio_stream: Option<&OutputStream>,
    audio_sink: &mut Option<Sink>,
    clock: &Arc<Mutex<VideoClock>>,
    latest_frame: &SharedVideoFrame,
    frame_seq: &Arc<AtomicU64>,
    frames_paused: &Arc<AtomicBool>,
) -> ActiveStreamHandles {
    let gen_stop = Arc::new(AtomicBool::new(false));
    let (out_w, out_h) = compute_scaled_video_dims(meta.width, meta.height, VIDEO_MAX_SIDE);
    let target_fps = meta.fps.clamp(12.0, VIDEO_TARGET_FPS);
    let start_arg = format!("{start_secs:.3}");

    // 1. Subprocesso de frames RGBA escalados
    let vf_arg = format!("scale={out_w}:{out_h},fps={target_fps:.3}");
    let mut video_child = hidden_command(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            &start_arg,
            "-i",
        ])
        .arg(path)
        .args([
            "-an", "-sn", "-dn", "-vf", &vf_arg, "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok();

    if let Some(child) = &mut video_child
        && let Some(mut stdout) = child.stdout.take()
    {
        let gen_stop_v = Arc::clone(&gen_stop);
        let clock_v = Arc::clone(clock);
        let frame_v = Arc::clone(latest_frame);
        let seq_v = Arc::clone(frame_seq);
        let paused_v = Arc::clone(frames_paused);
        let dur_v = meta.duration_secs;
        let frame_bytes = (out_w as usize) * (out_h as usize) * 4;

        let _ = std::thread::Builder::new()
            .name("fm-video-frames".to_owned())
            .spawn(move || {
                let mut frame_idx: u64 = 0;
                let mut buf = vec![0u8; frame_bytes];
                while !gen_stop_v.load(Ordering::Relaxed) {
                    if read_exact_or_eof(&mut stdout, &mut buf).is_err() {
                        break;
                    }
                    let frame_pts = start_secs + (frame_idx as f32 / target_fps);
                    frame_idx += 1;

                    // Aguarda relógio de reprodução alcançar o timestamp deste quadro.
                    loop {
                        if gen_stop_v.load(Ordering::Relaxed) {
                            return;
                        }
                        let (playing, pos) = clock_v
                            .lock()
                            .map(|c| (c.is_playing, c.position(dur_v)))
                            .unwrap_or((false, 0.0));
                        if !playing {
                            std::thread::sleep(Duration::from_millis(25));
                            continue;
                        }
                        let ahead = frame_pts - pos;
                        if ahead <= 0.008 {
                            break;
                        }
                        let sleep_ms = ((ahead * 1000.0).min(40.0)) as u64;
                        std::thread::sleep(Duration::from_millis(sleep_ms.max(4)));
                    }

                    if !paused_v.load(Ordering::Relaxed) {
                        let rgba = Arc::new(ThumbnailRgba {
                            width: out_w,
                            height: out_h,
                            pixels: buf.clone(),
                        });
                        let seq = seq_v.fetch_add(1, Ordering::Relaxed);
                        if let Ok(mut g) = frame_v.lock() {
                            *g = Some((seq, rgba));
                        }
                    }
                }

                if !gen_stop_v.load(Ordering::Relaxed)
                    && let Ok(mut c) = clock_v.lock()
                {
                    c.pause(dur_v);
                    c.finished = true;
                }
            });
    }

    // 2. Subprocesso de áudio PCM f32le estéreo sincronizado via rodio::Sink
    if let Some(old_sink) = audio_sink.take() {
        old_sink.stop();
    }
    let mut audio_child = None;
    if meta.has_audio
        && let Some(stream) = audio_stream
    {
        let sink = Sink::connect_new(stream.mixer());
        let (is_playing, is_muted) = clock
            .lock()
            .map(|c| (c.is_playing, c.is_muted))
            .unwrap_or((true, false));
        sink.set_volume(if is_muted { 0.0 } else { 1.0 });
        if !is_playing {
            sink.pause();
        }

        let mut child_opt = hidden_command(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                &start_arg,
                "-i",
            ])
            .arg(path)
            .args([
                "-vn", "-sn", "-dn", "-ac", "2", "-ar", "48000", "-f", "f32le", "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok();

        if let Some(child) = &mut child_opt
            && let Some(mut stdout) = child.stdout.take()
        {
            let (pcm_tx, pcm_rx) = mpsc::sync_channel::<Vec<f32>>(16);
            let gen_stop_a = Arc::clone(&gen_stop);
            let _ = std::thread::Builder::new()
                .name("fm-video-audio".to_owned())
                .spawn(move || {
                    let mut raw = vec![0u8; 4096 * 4];
                    while !gen_stop_a.load(Ordering::Relaxed) {
                        match stdout.read(&mut raw) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                let valid = n - (n % 4);
                                if valid == 0 {
                                    continue;
                                }
                                let mut samples = Vec::with_capacity(valid / 4);
                                for chunk in raw[..valid].as_chunks::<4>().0 {
                                    samples.push(f32::from_le_bytes(*chunk));
                                }
                                if pcm_tx.send(samples).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });

            let src = PipeAudioSource {
                rx: pcm_rx,
                buf: VecDeque::new(),
                stop: Arc::clone(&gen_stop),
            };
            sink.append(src);
        }

        *audio_sink = Some(sink);
        audio_child = child_opt;
    }

    ActiveStreamHandles {
        generation_stop: gen_stop,
        video_child,
        audio_child,
    }
}

fn read_exact_or_eof(reader: &mut impl Read, mut buf: &mut [u8]) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = reader.read(buf)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "eof",
            ));
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_video_extensions_and_labels() {
        assert!(is_video_extension(Some("mp4")));
        assert!(is_video_extension(Some("MKV")));
        assert!(is_video_extension(Some("webm")));
        assert!(is_video_extension(Some("mov")));
        assert!(is_video_extension(Some("avi")));
        assert!(!is_video_extension(Some("mp3")));
        assert!(!is_video_extension(Some("png")));
        assert!(!is_video_extension(None));
        assert_eq!(video_format_label(Some("mkv")), "MKV");
        assert_eq!(video_format_label(Some("mp4")), "MP4");
    }

    #[test]
    fn parses_ffprobe_kv_and_scales_even_dimensions() {
        let sample = "\
codec_type=video
width=1920
height=1080
r_frame_rate=30000/1001
codec_type=audio
duration=125.50
";
        let meta = parse_ffprobe_kv_output(sample, "MP4").expect("parsed probe");
        assert_eq!(meta.width, 1920);
        assert_eq!(meta.height, 1080);
        assert!(meta.has_audio);
        assert!((meta.duration_secs - 125.5).abs() < 0.01);
        assert!((meta.fps - 29.97).abs() < 0.1);

        let (sw, sh) = compute_scaled_video_dims(1920, 1080, 960);
        assert_eq!((sw, sh), (960, 540));
        assert_eq!(sw % 2, 0);
        assert_eq!(sh % 2, 0);
    }

    #[test]
    fn parses_ffmpeg_stderr_fallback() {
        let stderr = "\
  Duration: 00:02:15.40, start: 0.000000, bitrate: 1500 kb/s
  Stream #0:0: Video: h264, yuv420p, 1280x720, 24 fps
  Stream #0:1: Audio: aac, 48000 Hz, stereo
";
        let meta = parse_ffmpeg_stderr_probe(stderr, "MP4").expect("stderr probe");
        assert_eq!((meta.width, meta.height), (1280, 720));
        assert!(meta.has_audio);
        assert!((meta.duration_secs - 135.4).abs() < 0.1);
    }
}
