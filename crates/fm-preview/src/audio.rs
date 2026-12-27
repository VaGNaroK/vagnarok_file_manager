//! Motor de pré-visualização de áudio 100% Rust (`rodio` + `symphonia`) para o QuickLook.
//!
//! Executa decodificação e saída de áudio em uma thread dedicada, mantendo a thread de UI livre
//! e liberando imediatamente handles de arquivo ao pausar/fechar (compatível com Windows File Locking).

use std::io::{BufReader, Cursor};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::{Decoder, OutputStreamBuilder, Sink, Source};

/// Limite seguro (64 MiB) para reprodução em RAM de áudios dentro de compactados ou cofres `.vault`.
pub const MAX_AUDIO_MEMORY_BYTES: usize = 64 * 1024 * 1024;

/// Retorna `true` para extensões de áudio suportadas pelo decodificador Rust (`symphonia`).
#[must_use]
pub fn is_audio_extension(ext: Option<&str>) -> bool {
    ext.is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "mp3" | "ogg" | "oga" | "flac" | "wav" | "m4a" | "aac"
        )
    })
}

/// Rótulo curto de formato exibido no mini player.
#[must_use]
pub fn audio_format_label(ext: Option<&str>) -> &'static str {
    match ext.map(str::to_ascii_lowercase).as_deref() {
        Some("mp3") => "MP3",
        Some("ogg" | "oga") => "OGG",
        Some("flac") => "FLAC",
        Some("wav") => "WAV",
        Some("m4a") => "M4A",
        Some("aac") => "AAC",
        _ => "AUDIO",
    }
}

/// Formata tempo em segundos no padrão `MM:SS` (ou `H:MM:SS` acima de 1 hora).
#[must_use]
pub fn format_audio_time(secs: f32) -> String {
    let total = if secs.is_finite() && secs >= 0.0 {
        secs.floor() as u64
    } else {
        0
    };
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let rem = total % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{rem:02}")
    } else {
        format!("{mins:02}:{rem:02}")
    }
}

/// Origem do áudio para o mini player do QuickLook.
#[derive(Debug, Clone)]
pub enum AudioSourceInput {
    LocalFile(PathBuf),
    MemoryBytes { bytes: Vec<u8>, ext: Option<String> },
}

/// Metadados técnicos extraídos do fluxo decodificado.
#[derive(Debug, Clone)]
pub struct AudioProbeMeta {
    pub duration: Option<Duration>,
    pub sample_rate: u32,
    pub channels: u16,
    pub format_label: &'static str,
}

/// Fotografia instantânea do estado de reprodução lida pela camada de UI.
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioPlaybackSnapshot {
    pub position: Duration,
    pub duration: Option<Duration>,
    pub is_playing: bool,
    pub finished: bool,
}

enum AudioCmd {
    TogglePlayPause,
    Seek(Duration),
    Stop,
}

/// Controlador thread-safe do player de pré-visualização de áudio.
///
/// Ao ser descartado (`Drop`), interrompe imediatamente a reprodução e libera o arquivo.
pub struct AudioPreviewPlayer {
    cmd_tx: mpsc::Sender<AudioCmd>,
    state: Arc<Mutex<AudioPlaybackSnapshot>>,
    meta: AudioProbeMeta,
}

impl std::fmt::Debug for AudioPreviewPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioPreviewPlayer")
            .field("meta", &self.meta)
            .finish()
    }
}

impl AudioPreviewPlayer {
    /// Inicia a reprodução em uma thread dedicada fora da thread de UI.
    pub async fn start(input: AudioSourceInput) -> Result<Self, String> {
        tokio::task::spawn_blocking(move || Self::start_blocking(input))
            .await
            .map_err(|err| format!("falha ao iniciar thread de áudio: {err}"))?
    }

    fn start_blocking(input: AudioSourceInput) -> Result<Self, String> {
        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCmd>();
        let (init_tx, init_rx) = mpsc::channel::<Result<AudioProbeMeta, String>>();
        let state = Arc::new(Mutex::new(AudioPlaybackSnapshot {
            position: Duration::ZERO,
            duration: None,
            is_playing: true,
            finished: false,
        }));
        let worker_state = Arc::clone(&state);

        std::thread::Builder::new()
            .name("fm-audio-preview".to_owned())
            .spawn(move || {
                run_audio_worker(input, cmd_rx, init_tx, worker_state);
            })
            .map_err(|err| format!("não foi possível criar thread de áudio: {err}"))?;

        let meta = init_rx
            .recv()
            .map_err(|_| "thread de áudio encerrada inesperadamente".to_owned())??;

        Ok(Self {
            cmd_tx,
            state,
            meta,
        })
    }

    /// Alterna entre reprodução e pausa.
    pub fn toggle_play_pause(&self) {
        let _ = self.cmd_tx.send(AudioCmd::TogglePlayPause);
    }

    /// Avança ou retrocede para `pos`.
    pub fn seek(&self, pos: Duration) {
        let _ = self.cmd_tx.send(AudioCmd::Seek(pos));
    }

    /// Encerra imediatamente a reprodução e libera os recursos.
    pub fn stop(&self) {
        let _ = self.cmd_tx.send(AudioCmd::Stop);
    }

    /// Retorna o snapshot atual de posição, duração e status sem bloquear a UI.
    #[must_use]
    pub fn snapshot(&self) -> AudioPlaybackSnapshot {
        self.state.lock().map(|g| *g).unwrap_or_default()
    }

    /// Metadados técnicos da faixa ativa.
    #[must_use]
    pub fn meta(&self) -> &AudioProbeMeta {
        &self.meta
    }
}

impl Drop for AudioPreviewPlayer {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AudioCmd::Stop);
    }
}

fn run_audio_worker(
    input: AudioSourceInput,
    cmd_rx: mpsc::Receiver<AudioCmd>,
    init_tx: mpsc::Sender<Result<AudioProbeMeta, String>>,
    state: Arc<Mutex<AudioPlaybackSnapshot>>,
) {
    let stream = match OutputStreamBuilder::open_default_stream() {
        Ok(s) => s,
        Err(err) => {
            let _ = init_tx.send(Err(format!("dispositivo de áudio indisponível: {err}")));
            return;
        }
    };

    let sink = Sink::connect_new(stream.mixer());

    let (meta, duration_opt) = match input {
        AudioSourceInput::LocalFile(path) => {
            let ext_owned = path.extension().and_then(|e| e.to_str()).map(str::to_owned);
            let Some(file) = crate::open_shared_read(&path) else {
                let _ = init_tx.send(Err("não foi possível abrir o arquivo de áudio".to_owned()));
                return;
            };
            let decoder = match Decoder::new(BufReader::new(file)) {
                Ok(d) => d,
                Err(err) => {
                    let _ = init_tx.send(Err(format!("formato de áudio não suportado: {err}")));
                    return;
                }
            };
            let duration = decoder.total_duration();
            let meta = AudioProbeMeta {
                duration,
                sample_rate: decoder.sample_rate(),
                channels: decoder.channels(),
                format_label: audio_format_label(ext_owned.as_deref()),
            };
            sink.append(decoder);
            (meta, duration)
        }
        AudioSourceInput::MemoryBytes { bytes, ext } => {
            let decoder = match Decoder::new(Cursor::new(bytes)) {
                Ok(d) => d,
                Err(err) => {
                    let _ = init_tx.send(Err(format!("formato de áudio não suportado: {err}")));
                    return;
                }
            };
            let duration = decoder.total_duration();
            let meta = AudioProbeMeta {
                duration,
                sample_rate: decoder.sample_rate(),
                channels: decoder.channels(),
                format_label: audio_format_label(ext.as_deref()),
            };
            sink.append(decoder);
            (meta, duration)
        }
    };

    if let Ok(mut guard) = state.lock() {
        guard.duration = duration_opt;
        guard.is_playing = true;
        guard.finished = false;
        guard.position = Duration::ZERO;
    }

    if init_tx.send(Ok(meta)).is_err() {
        sink.stop();
        return;
    }

    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(80)) {
            Ok(AudioCmd::TogglePlayPause) => {
                if sink.is_paused() {
                    sink.play();
                } else {
                    sink.pause();
                }
            }
            Ok(AudioCmd::Seek(target)) => {
                let clamped = match duration_opt {
                    Some(max_d) if target > max_d => max_d,
                    _ => target,
                };
                let _ = sink.try_seek(clamped);
            }
            Ok(AudioCmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                sink.stop();
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        let finished = sink.empty();
        let pos = if finished {
            duration_opt.unwrap_or_else(|| sink.get_pos())
        } else {
            sink.get_pos()
        };
        let is_playing = !finished && !sink.is_paused();

        if let Ok(mut guard) = state.lock() {
            guard.position = pos;
            guard.is_playing = is_playing;
            guard.finished = finished;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_synthetic_wav(sample_rate: u32, channels: u16, duration_secs: u32) -> Vec<u8> {
        let bits_per_sample: u16 = 16;
        let num_samples = sample_rate * duration_secs * u32::from(channels);
        let data_size = num_samples * u32::from(bits_per_sample / 8);
        let byte_rate = sample_rate * u32::from(channels) * u32::from(bits_per_sample / 8);
        let block_align = channels * (bits_per_sample / 8);
        let mut buf = Vec::with_capacity(44 + data_size as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_size).to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
        buf.extend_from_slice(&channels.to_le_bytes());
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        buf.extend_from_slice(&byte_rate.to_le_bytes());
        buf.extend_from_slice(&block_align.to_le_bytes());
        buf.extend_from_slice(&bits_per_sample.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_size.to_le_bytes());
        buf.resize(44 + data_size as usize, 0);
        buf
    }

    #[test]
    fn recognizes_supported_audio_extensions_and_formats_time() {
        for ext in ["mp3", "MP3", "ogg", "oga", "flac", "wav", "m4a", "aac"] {
            assert!(is_audio_extension(Some(ext)), "should support {ext}");
        }
        for ext in ["txt", "pdf", "png", "mp4", "zip"] {
            assert!(!is_audio_extension(Some(ext)), "should ignore {ext}");
        }
        assert!(!is_audio_extension(None));

        assert_eq!(format_audio_time(0.0), "00:00");
        assert_eq!(format_audio_time(33.7), "00:33");
        assert_eq!(format_audio_time(135.2), "02:15");
        assert_eq!(format_audio_time(3665.0), "1:01:05");
        assert_eq!(format_audio_time(f32::NAN), "00:00");
    }

    #[test]
    fn decodes_synthetic_wav_metadata_without_audio_device() {
        let wav = build_synthetic_wav(44_100, 2, 2);
        let decoder = Decoder::new(Cursor::new(wav)).expect("symphonia decodes synthetic WAV");
        assert_eq!(decoder.sample_rate(), 44_100);
        assert_eq!(decoder.channels(), 2);
        let dur = decoder
            .total_duration()
            .expect("WAV reports total duration");
        assert_eq!(dur.as_secs(), 2);
    }
}
