// The microphone, as 16 kHz mono sound in small blocks.

use std::sync::mpsc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};

pub const RATE: u32 = 16_000;

/// A block of sound, and how loud it is from 0 to 1.
pub type Heard = Box<dyn FnMut(Vec<i16>, f32) + Send>;

/// Listening ends when this is dropped.
pub struct Mic { _stop: mpsc::Sender<()> }

const MISSING: &str = "No microphone found.";
const TAKEN: &str = "The microphone is in use by something else.";
const BLOCKED: &str = if cfg!(target_os = "macos") {
    "Microphone access is blocked. Allow it in System Settings, Privacy & Security, Microphone."
} else {
    "Microphone access is blocked. Allow it for Kontinue in your computer's privacy settings."
};

/// Opens it, asking you for it the first time. Waits until it listens.
pub fn open(heard: Heard) -> Result<Mic, String> {
    if !permission::ask() { return Err(BLOCKED.into()) }
    let (stop, stopped) = mpsc::channel::<()>();
    let (started, opened) = mpsc::channel();
    // The stream stays on the thread that made it.
    std::thread::Builder::new().name("microphone".into()).spawn(move || match stream(heard) {
        Ok(_stream) => {
            let _ = started.send(Ok(()));
            let _ = stopped.recv();
        }
        Err(error) => drop(started.send(Err(error))),
    }).map_err(|error| error.to_string())?;
    opened.recv().map_err(|_| TAKEN.to_string())??;
    Ok(Mic { _stop: stop })
}

fn stream(heard: Heard) -> Result<cpal::Stream, String> {
    let device = cpal::default_host().default_input_device().ok_or(MISSING)?;
    let config = device.default_input_config().map_err(|_| MISSING)?;
    let (format, config) = (config.sample_format(), config.config());
    let stream = match format {
        cpal::SampleFormat::F32 => listen::<f32>(&device, config, heard),
        cpal::SampleFormat::I16 => listen::<i16>(&device, config, heard),
        cpal::SampleFormat::U16 => listen::<u16>(&device, config, heard),
        cpal::SampleFormat::I32 => listen::<i32>(&device, config, heard),
        cpal::SampleFormat::U8 => listen::<u8>(&device, config, heard),
        other => { tracing::warn!(?other, "a microphone format we can't read"); return Err(TAKEN.into()) }
    }?;
    stream.play().map_err(|_| TAKEN)?;
    Ok(stream)
}

fn listen<T: SizedSample + Send + 'static>(device: &cpal::Device, config: cpal::StreamConfig, mut heard: Heard) -> Result<cpal::Stream, String> where f32: FromSample<T> {
    let channels = usize::from(config.channels).max(1);
    let rate = config.sample_rate;
    let mut lower = Lower::new(rate, RATE);
    // About ten blocks a second, however small the pieces come.
    let block = rate as usize / 10;
    let mut waiting: Vec<f32> = Vec::with_capacity(block * 2);
    let take = move |data: &[T], _: &cpal::InputCallbackInfo| {
        waiting.extend(data.chunks_exact(channels).map(|frame| frame.iter().map(|one| f32::from_sample(*one)).sum::<f32>() / channels as f32));
        if waiting.len() < block { return }
        let sound = std::mem::take(&mut waiting);
        let loud = (sound.iter().map(|one| one * one).sum::<f32>() / sound.len() as f32).sqrt();
        // Speech sits around 0.02 to 0.2; spread that over the meter.
        heard(lower.next(&sound).into_iter().map(pcm).collect(), (loud * 6.0).min(1.0));
    };
    device.build_input_stream(config, take, |error| tracing::warn!(%error, "the microphone stopped"), None).map_err(|error| {
        tracing::warn!(%error, "no microphone");
        TAKEN.to_string()
    })
}

fn pcm(sample: f32) -> i16 {
    let sample = sample.clamp(-1.0, 1.0);
    (sample * if sample < 0.0 { 32768.0 } else { 32767.0 }) as i16
}

/// Lowers the rate of sound that arrives in blocks. Blocks rarely divide
/// evenly, so what is left over goes in front of the next one.
struct Lower { ratio: f64, left: Vec<f32>, phase: f64 }

impl Lower {
    fn new(from: u32, to: u32) -> Self { Self { ratio: f64::from(from) / f64::from(to), left: Vec::new(), phase: 0.0 } }

    fn next(&mut self, block: &[f32]) -> Vec<f32> {
        if self.ratio == 1.0 { return block.to_vec() }
        let mut input = std::mem::take(&mut self.left);
        input.extend_from_slice(block);
        let count = ((input.len() as f64 - self.phase) / self.ratio).floor().max(0.0) as usize;
        let place = |n: usize| (self.phase + n as f64 * self.ratio).floor() as usize;
        let out = (0..count).map(|n| {
            // Average the samples that fall into this one.
            let start = place(n).min(input.len() - 1);
            let end = place(n + 1).clamp(start + 1, input.len());
            input[start..end].iter().sum::<f32>() / (end - start) as f32
        }).collect();
        let used = self.phase + count as f64 * self.ratio;
        self.left = input.split_off((used.floor() as usize).min(input.len()));
        self.phase = used.fract();
        out
    }
}

/// The recording as a file, for transcribing it in one go.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend_from_slice(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(RATE.to_le_bytes());
    out.extend((RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|one| one.to_le_bytes()));
    out
}

/// macOS asks you once for the app; a blocked microphone gives silence, so it
/// has to be asked first. Elsewhere opening it fails when it is blocked.
#[cfg(target_os = "macos")]
mod permission {
    use block2::RcBlock;
    use objc2::runtime::{AnyClass, Bool};
    use objc2::msg_send;
    use objc2_foundation::NSString;

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}

    pub fn ask() -> bool {
        let Some(device) = AnyClass::get(c"AVCaptureDevice") else { return true };
        // AVMediaTypeAudio
        let sound = NSString::from_str("soun");
        // SAFETY: a class method of AVFoundation that takes a string and gives an NSInteger.
        let status: isize = unsafe { msg_send![device, authorizationStatusForMediaType: &*sound] };
        match status {
            3 => return true,
            0 => {}
            _ => return false,
        }
        let (tell, answer) = std::sync::mpsc::channel();
        let block = RcBlock::new(move |granted: Bool| { let _ = tell.send(granted.as_bool()); });
        // SAFETY: the block takes one BOOL, and AVFoundation keeps its own copy of it.
        let () = unsafe { msg_send![device, requestAccessForMediaType: &*sound, completionHandler: &*block] };
        answer.recv().unwrap_or(false)
    }
}

#[cfg(not(target_os = "macos"))]
mod permission { pub fn ask() -> bool { true } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lower_rate_keeps_the_length_and_the_level() {
        for from in [48_000, 44_100, 16_000] {
            let mut lower = Lower::new(from, RATE);
            let sound = vec![0.5f32; from as usize];
            let out: Vec<f32> = sound.chunks(4096).flat_map(|block| lower.next(block)).collect();
            assert!(out.len().abs_diff(RATE as usize) <= 1, "{from}: {}", out.len());
            assert!(out.iter().all(|one| (one - 0.5).abs() < 1e-6));
        }
        assert_eq!([pcm(1.5), pcm(-1.0), pcm(0.0)], [32767, -32768, 0]);
    }

    #[test]
    fn a_recording_is_a_wav_file() {
        let file = wav(&[1, -1]);
        assert_eq!((file.len(), &file[..4], &file[8..16], &file[44..]), (48, &b"RIFF"[..], &b"WAVEfmt "[..], &[1, 0, 255, 255][..]));
    }
}
