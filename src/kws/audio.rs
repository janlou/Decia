//! Microphone capture (cpal). The audio callback only down-mixes, resamples to 16 kHz and hands
//! 40 ms blocks to the worker thread through a channel; the worker sleeps in `recv()` in between.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

use super::resample::Resampler;

const BLOCK: usize = 640; // 40 ms @ 16 kHz

pub fn list_devices() {
    let host = cpal::default_host();
    let def = host.default_input_device().and_then(|d| d.name().ok()).unwrap_or_default();
    match host.input_devices() {
        Ok(devs) => {
            for d in devs {
                let n = d.name().unwrap_or_else(|_| "?".into());
                println!("{}{}", n, if n == def { "   (default)" } else { "" });
            }
        }
        Err(e) => eprintln!("cannot list devices: {e}"),
    }
}

pub fn start(device_name: Option<&str>) -> Result<(Stream, Receiver<Vec<f32>>, String, std::sync::Arc<std::sync::atomic::AtomicBool>), String> {
    let host = cpal::default_host();
    let dev = match device_name {
        Some(n) => host
            .input_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().map(|x| x.contains(n)).unwrap_or(false))
            .ok_or_else(|| format!("input device '{n}' not found (use --list-devices)"))?,
        None => host.default_input_device().ok_or("no default input device (microphone) found")?,
    };
    let name = dev.name().unwrap_or_default();
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let (tx, rx) = sync_channel::<Vec<f32>>(256);
    let dead = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

    let try_open = |rate: u32, ch: usize, fmt: SampleFormat, scfg: &cpal::StreamConfig| -> Result<Stream, String> {
        if ch == 0 || rate == 0 {
            return Err("invalid audio stream parameters (0 channels or 0 Hz)".to_string());
        }
        let s = match fmt {
            SampleFormat::F32 => build::<f32>(&dev, scfg, ch, rate, tx.clone(), dead.clone()),
            SampleFormat::I16 => build::<i16>(&dev, scfg, ch, rate, tx.clone(), dead.clone()),
            SampleFormat::U16 => build::<u16>(&dev, scfg, ch, rate, tx.clone(), dead.clone()),
            SampleFormat::I32 => build::<i32>(&dev, scfg, ch, rate, tx.clone(), dead.clone()),
            other => return Err(format!("unsupported sample format {other:?}")),
        }?;
        s.play().map_err(|e| e.to_string())?;
        Ok(s)
    };

    let def_rate = cfg.sample_rate().0;
    let def_ch = cfg.channels() as usize;
    let def_fmt = cfg.sample_format();
    let def_scfg: cpal::StreamConfig = cfg.into();

    match try_open(def_rate, def_ch, def_fmt, &def_scfg) {
        Ok(stream) => {
            return Ok((stream, rx, format!("{name} ({def_rate} Hz, {def_ch} ch, {def_fmt:?})"), dead));
        }
        Err(first_err) => {
            // When multiple apps share or renegotiate the mic, the default format can briefly fail.
            // Fall back to other supported shared-mode input configs before giving up.
            if let Ok(ranges) = dev.supported_input_configs() {
                const PREF_RATES: [u32; 6] = [16_000, 48_000, 44_100, 32_000, 24_000, 8_000];
                for range in ranges {
                    let fmt = range.sample_format();
                    if !matches!(fmt, SampleFormat::F32 | SampleFormat::I16 | SampleFormat::U16 | SampleFormat::I32) {
                        continue;
                    }
                    let ch = range.channels() as usize;
                    if ch == 0 {
                        continue;
                    }
                    let min_r = range.min_sample_rate().0;
                    let max_r = range.max_sample_rate().0;
                    let chosen_rate = PREF_RATES
                        .iter()
                        .copied()
                        .find(|&r| r >= min_r && r <= max_r)
                        .unwrap_or(max_r);
                    let scfg: cpal::StreamConfig = range.with_sample_rate(cpal::SampleRate(chosen_rate)).into();
                    if chosen_rate == def_rate && ch == def_ch && fmt == def_fmt {
                        continue;
                    }
                    if let Ok(stream) = try_open(chosen_rate, ch, fmt, &scfg) {
                        return Ok((stream, rx, format!("{name} ({chosen_rate} Hz, {ch} ch, {fmt:?})"), dead));
                    }
                }
            }
            Err(first_err)
        }
    }
}

fn build<T>(
    dev: &cpal::Device,
    cfg: &cpal::StreamConfig,
    ch: usize,
    rate: u32,
    tx: SyncSender<Vec<f32>>,
    dead: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut rs = Resampler::new(rate);
    let mut mono: Vec<f32> = Vec::with_capacity(4096);
    let mut pending: Vec<f32> = Vec::with_capacity(BLOCK * 4);
    dev.build_input_stream(
        cfg,
        move |data: &[T], _| {
            mono.clear();
            for fr in data.chunks_exact(ch) {
                let mut s = 0.0f32;
                for &v in fr {
                    s += f32::from_sample(v);
                }
                mono.push(s / ch as f32);
            }
            rs.process(&mono, &mut pending);
            // Split aggregated OS callbacks (common when multiple apps share the mic) into exact 40 ms blocks.
            while pending.len() >= BLOCK {
                let chunk: Vec<f32> = pending.drain(..BLOCK).collect();
                let _ = tx.try_send(chunk);
            }
        },
        move |e| {
            eprintln!("audio stream error: {e}");
            dead.store(true, std::sync::atomic::Ordering::Relaxed);
        },
        None,
    )
    .map_err(|e| e.to_string())
}
