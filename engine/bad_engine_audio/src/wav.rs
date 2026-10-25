//! WAV in and out, through `hound`.
//!
//! **In** is a replacement: a file somebody dropped in a folder on purpose,
//! which is why every format `hound` can open is accepted. **Out** is for
//! listening -- a game's export of what it plays, a measurement written
//! where a person can hear it -- and is always 16-bit, which is what an
//! audio editor expects and exactly what a [`Clip`] holds, so what comes
//! out of [`write_mono`] is the played sound byte for byte.
//!
//! One place for the format, so a game that writes three kinds of file
//! does not carry three copies of a `WavSpec` that have to agree.

use std::path::Path;

use crate::clip::Clip;

/// Reads one `.wav` and converts it to what the mixer plays: mono,
/// 16-bit, at the device's rate.
///
/// Every format `hound` can open is accepted, because the whole point of
/// the folder is that somebody drops a file in it, and "unsupported bit
/// depth" is a worse answer than a conversion. Stereo is summed rather
/// than taking the left channel -- a file whose two channels are
/// opposite phases would otherwise cancel to nothing, and someone would
/// spend an evening on it.
pub fn read(path: &Path, device_rate: u32) -> Result<Clip, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;

    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?,
        hound::SampleFormat::Int => {
            // The full-scale value for this depth, so 8-, 16-, 24- and
            // 32-bit files all arrive at the same loudness.
            let scale = 1.0 / (1i64 << (spec.bits_per_sample.max(2) - 1)) as f32;
            reader
                .samples::<i32>()
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|s| s as f32 * scale)
                .collect()
        }
    };

    let mono: Vec<i16> = raw
        .chunks(channels)
        .map(|frame| {
            let sum: f32 = frame.iter().sum();
            ((sum / channels as f32).clamp(-1.0, 1.0) * i16::MAX as f32) as i16
        })
        .collect();

    let clip = Clip { samples: mono, sample_rate: spec.sample_rate.max(1) };
    Ok(clip.ready_for(device_rate))
}

/// Writes a clip's samples as mono 16-bit at `rate`: the samples as they
/// are, so the file is the clip.
///
/// The rate is the caller's rather than the clip's own because a bank
/// exports at the rate it was made for, and that is the number a file
/// written from it has always carried.
pub fn write_mono(path: &Path, rate: u32, samples: &[i16]) -> std::io::Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let fault = |e: hound::Error| std::io::Error::other(format!("{}: {e}", path.display()));
    let mut writer = hound::WavWriter::create(path, spec).map_err(fault)?;
    for sample in samples {
        writer.write_sample(*sample).map_err(fault)?;
    }
    writer.finalize().map_err(fault)
}

/// Writes interleaved stereo `f32` as 16-bit at `rate`, each sample
/// clamped to full scale first -- a measurement that is louder than the
/// game plays is written as loud as a file can be, not wrapped round.
pub fn write_stereo(path: &Path, rate: u32, interleaved: &[f32]) -> std::io::Result<()> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let fault = |e: hound::Error| std::io::Error::other(format!("{}: {e}", path.display()));
    let mut writer = hound::WavWriter::create(path, spec).map_err(fault)?;
    for sample in interleaved {
        writer
            .write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
            .map_err(fault)?;
    }
    writer.finalize().map_err(fault)
}
