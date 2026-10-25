//! Ogg Vorbis in, a clip out: the decoding half of a game's table of
//! recordings.
//!
//! **Which file plays for which sound is the game's**, and so is the level
//! each is played at; what is here is only how a file becomes what the
//! mixer plays, and the one fixed filter a recording can be taken through
//! on the way. Both were the bottom of the game's `recorded` table, and
//! moved without a change to a sample: the bank, the bench and the
//! measurements all decode through these two, so none of them hears a
//! sound the game does not play.
//!
//! ## Why Vorbis, and why `lewton`
//!
//! Three ways to carry four hundred short clips (about six minutes of
//! audio) were weighed:
//!
//! * **16-bit WAV**, which `hound` already reads: about 9 MB, embedded in
//!   an eight-megabyte executable and packed again into every APK. Rejected
//!   on size alone.
//! * **`symphonia`**: decodes everything, and is a dozen crates to link
//!   for one format.
//! * **Ogg Vorbis through `lewton`** -- chosen. Pure Rust (nothing for the
//!   NDK to compile), one small crate plus `ogg`, and quality 0.3 mono
//!   (0.1 to 0.2 at 24 kHz for beds, winds and animals) is, on foley, rain
//!   and cries, not something anybody can hear.

use crate::clip::Clip;

/// Decodes one Ogg Vorbis file into what the mixer plays: mono, 16-bit,
/// at the device's rate, scaled by `gain`.
///
/// Channels are summed rather than the left one taken, for the reason
/// [`crate::wav::read`] gives: two channels in opposite phase would cancel
/// to nothing, and the files are mono anyway -- this is for the player's
/// replacement that is not.
pub fn decode(bytes: &[u8], gain: f32, device_rate: u32) -> Result<Clip, String> {
    let mut reader = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(bytes))
        .map_err(|e| e.to_string())?;
    let channels = reader.ident_hdr.audio_channels.max(1) as usize;
    let rate = reader.ident_hdr.audio_sample_rate.max(1);
    let mut samples: Vec<i16> = Vec::new();
    while let Some(packet) = reader.read_dec_packet_itl().map_err(|e| e.to_string())? {
        for frame in packet.chunks(channels) {
            let sum: i32 = frame.iter().map(|s| *s as i32).sum();
            let mixed = (sum / channels as i32) as f32 * gain;
            samples.push(mixed.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
        }
    }
    if samples.is_empty() {
        return Err("no audio in the stream".to_string());
    }
    Ok(Clip { samples, sample_rate: rate }.ready_for(device_rate))
}

/// A gentle low-pass laid over a decoded clip -- two one-pole stages,
/// twelve dB an octave -- with its corner at `corner` Hz.
///
/// **For a broadband bed that is a hiss**: an open-sky shower at the level
/// it plays at is mostly its top octave, and turning it down alone leaves
/// a quieter hiss. Taking the top off at decode leaves the body of it and
/// lets whatever is laid on top be heard. At decode rather than in the
/// mixer, because it is one fixed decision about one sound, and a filter
/// per voice would be a cost on every frame for a number that never
/// changes.
pub fn soften(clip: &mut Clip, corner: f32) {
    let a = (-std::f32::consts::TAU * corner / clip.sample_rate.max(1) as f32).exp();
    let (mut one, mut two) = (0.0f32, 0.0f32);
    for sample in &mut clip.samples {
        one += (1.0 - a) * (f32::from(*sample) - one);
        two += (1.0 - a) * (one - two);
        *sample = two.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
    }
}
