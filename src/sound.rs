//! Tap sounds: synthesised on first use, or the user's own file decoded by Windows.
//! The thread sleeps between taps and lets go of the audio device after a short silence.

use crate::config::custom_sound_path;
use std::{f32::consts::TAU, sync::mpsc::*, time::Duration};
use windows::{core::*, Win32::{Media::{Audio::*, MediaFoundation::*}, System::Com::*}};

const RATE: u32 = 44100;
const VOICES: usize = 4;
pub const CUSTOM: usize = 4;
const MAX_SECONDS: usize = 4;

#[derive(Clone)]
pub enum Cmd {
    /// Sound index, volume 0..1, energy 0..1.
    Play(usize, f32, f32),
    /// Opens the device ahead of the smack so the first tap is not late.
    Warm,
    /// The custom file changed.
    Reload,
}

pub fn start() -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::Builder::new().name("sound".into()).stack_size(256 * 1024).spawn(move || run(rx)).ok();
    tx
}

struct Voice {
    out: HWAVEOUT,
    hdr: Box<WAVEHDR>,
    data: Vec<i16>,
}

impl Voice {
    fn open() -> Option<Voice> {
        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut out = HWAVEOUT::default();
        let r = unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL) };
        (r == 0).then(|| Voice { out, hdr: Box::default(), data: vec![] })
    }

    fn stop(&mut self) {
        unsafe {
            waveOutReset(self.out);
            if !self.data.is_empty() {
                waveOutUnprepareHeader(self.out, &mut *self.hdr, std::mem::size_of::<WAVEHDR>() as u32);
            }
        }
    }

    fn play(&mut self, pcm: &[i16], gain: f32) {
        self.stop();
        self.data = pcm.iter().map(|&s| (s as f32 * gain) as i16).collect();
        *self.hdr = WAVEHDR {
            lpData: PSTR(self.data.as_mut_ptr() as *mut u8),
            dwBufferLength: self.data.len() as u32 * 2,
            ..Default::default()
        };
        let size = std::mem::size_of::<WAVEHDR>() as u32;
        unsafe {
            waveOutPrepareHeader(self.out, &mut *self.hdr, size);
            waveOutWrite(self.out, &mut *self.hdr, size);
        }
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.stop();
        unsafe { waveOutClose(self.out) };
    }
}

fn run(rx: Receiver<Cmd>) {
    let mut bank: [Option<Vec<i16>>; CUSTOM + 1] = Default::default();
    let mut voices: Vec<Voice> = vec![];
    let mut turn = 0;
    loop {
        let cmd = if voices.is_empty() {
            match rx.recv() {
                Ok(c) => c,
                Err(_) => return,
            }
        } else {
            match rx.recv_timeout(Duration::from_secs(MAX_SECONDS as u64 + 1)) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => {
                    voices.clear();
                    continue;
                }
                Err(_) => return,
            }
        };
        match cmd {
            Cmd::Reload => bank[CUSTOM] = None,
            Cmd::Warm => {
                if voices.is_empty() {
                    voices.extend(Voice::open());
                }
            }
            Cmd::Play(i, volume, energy) => {
                let i = i.min(CUSTOM);
                let pcm = bank[i].get_or_insert_with(|| load(i));
                turn = (turn + 1) % VOICES;
                if voices.len() <= turn {
                    voices.extend(Voice::open());
                }
                let n = voices.len();
                if n > 0 && !pcm.is_empty() {
                    voices[turn % n].play(pcm, volume * (0.55 + 0.45 * energy));
                }
            }
        }
    }
}

fn load(i: usize) -> Vec<i16> {
    if i < CUSTOM {
        return synth(i);
    }
    // Our own cache file: raw 16-bit mono samples behind a 44-byte WAV header.
    match std::fs::read(custom_sound_path()) {
        Ok(d) if d.len() > 44 => d[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect(),
        _ => synth(0),
    }
}

/// 0 knock, 1 slap, 2 pop, 3 squeak.
fn synth(kind: usize) -> Vec<i16> {
    let len = [0.13, 0.15, 0.11, 0.17][kind];
    let (mut seed, mut low, mut phase, mut peak) = (0x1234_5678u32, 0.0f32, 0.0f32, 0.0f32);
    let wave: Vec<f32> = (0..(len * RATE as f32) as usize)
        .map(|n| {
            let t = n as f32 / RATE as f32;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed >> 8) as f32 / 8388608.0 - 1.0;
            let tail = ((len - t) / 0.01).min(1.0);
            let s = match kind {
                0 => {
                    let body = (TAU * 205.0 * t).sin() * (-38.0 * t).exp();
                    let wood = (TAU * 530.0 * t).sin() * (-75.0 * t).exp();
                    body + 0.55 * wood + 0.5 * noise * (-600.0 * t).exp()
                }
                1 => {
                    low += 0.42 * (noise - low);
                    (noise - 0.55 * low) * ((-62.0 * t).exp() + 0.5 * (-900.0 * (t - 0.011).abs()).exp())
                        + 0.5 * (TAU * 160.0 * t).sin() * (-45.0 * t).exp()
                }
                2 => {
                    phase += TAU * (330.0 + 900.0 * (t / len).powf(0.6)) / RATE as f32;
                    phase.sin() * (-32.0 * t).exp() * (t / 0.002).min(1.0)
                }
                _ => {
                    phase += TAU * (900.0 + 850.0 * (t / len * 3.14).sin() + 40.0 * (TAU * 38.0 * t).sin()) / RATE as f32;
                    (phase.sin() + 0.35 * (2.0 * phase).sin()) * (t / 0.008).min(1.0) * (-9.0 * t).exp()
                }
            } * tail;
            peak = peak.max(s.abs());
            s
        })
        .collect();
    wave.iter().map(|s| (s / peak * 30000.0) as i16).collect()
}

/// Decodes any file Windows can play (wav, mp3, m4a, flac…) into the custom sound cache.
pub fn import(file: &str) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let r = decode(file);
        let _ = MFShutdown();
        let pcm = r?;
        if pcm.is_empty() {
            return Err(Error::from_hresult(MF_E_INVALIDMEDIATYPE));
        }
        let mut wav = Vec::with_capacity(44 + pcm.len());
        let n = pcm.len() as u32;
        wav.extend(b"RIFF");
        wav.extend((36 + n).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(n.to_le_bytes());
        wav.extend(pcm);
        let io = |_| Error::from_win32();
        std::fs::create_dir_all(crate::config::dir()).map_err(io)?;
        std::fs::write(custom_sound_path(), wav).map_err(io)
    }
}

unsafe fn decode(file: &str) -> Result<Vec<u8>> {
    let first = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    let reader = MFCreateSourceReaderFromURL(&HSTRING::from(file), None)?;
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
    reader.SetCurrentMediaType(first, None, &t)?;
    let limit = RATE as usize * 2 * MAX_SECONDS;
    let mut pcm = vec![];
    while pcm.len() < limit {
        let (mut flags, mut sample) = (0u32, None);
        reader.ReadSample(first, 0, None, Some(&mut flags), None, Some(&mut sample))?;
        if let Some(s) = sample {
            let buf: IMFMediaBuffer = s.ConvertToContiguousBuffer()?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            buf.Lock(&mut p, None, Some(&mut n))?;
            pcm.extend_from_slice(std::slice::from_raw_parts(p, n as usize));
            buf.Unlock()?;
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
    }
    pcm.truncate(limit);
    Ok(pcm)
}

#[cfg(test)]
mod tests {
    #[test]
    fn built_in_sounds_are_loud_and_end_quietly() {
        for k in 0..super::CUSTOM {
            let s = super::synth(k);
            assert!(s.iter().any(|v| v.abs() > 25000));
            assert!(s.last().unwrap().abs() < 300);
        }
    }
}
