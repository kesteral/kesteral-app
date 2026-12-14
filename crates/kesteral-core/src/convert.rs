//! Convert to MP3: reads the sound from a video or audio file and encodes it
//! as MP3. Handles MP4, MOV, M4A, MKV/WebM, OGG, FLAC, WAV and MP3 sources
//! with AAC, ALAC, MP3, FLAC, Vorbis or PCM sound.

use std::fs::File;
use std::path::Path;

use mp3lame_encoder::{max_required_buffer_size, Bitrate, Builder, Encoder, FlushNoGap, InterleavedPcm, MonoPcm, Quality};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as Decode;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::{Error, Result};

const NO_SOUND: &str = "This file has no sound that can be converted.";
const UNSUPPORTED: &str = "This file's sound is in a format that can't be converted.";

fn invalid(msg: &str) -> Error {
    Error::Invalid(msg.into())
}

/// MP3 bytes made from the sound in the file at `path`. `ext` (like "mov")
/// helps pick the right reader.
pub fn to_mp3(path: &Path, ext: Option<&str>) -> Result<Vec<u8>> {
    let source = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = ext {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| invalid(UNSUPPORTED))?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .ok_or_else(|| invalid(NO_SOUND))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| invalid(UNSUPPORTED))?;

    let mut encoder: Option<(Encoder, usize)> = None;
    let mut out = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            // The normal way a file ends.
            Err(Decode::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) if encoder.is_some() => break,
            Err(_) => return Err(invalid(UNSUPPORTED)),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A damaged packet: skip it, like a player would.
            Err(Decode::DecodeError(_)) => continue,
            Err(_) => return Err(invalid(UNSUPPORTED)),
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count();
        if channels == 0 || decoded.frames() == 0 {
            continue;
        }
        let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        samples.copy_interleaved_ref(decoded);
        let pcm = samples.samples();

        if encoder.is_none() {
            encoder = Some((new_encoder(spec.rate, channels.min(2))?, channels));
        }
        let Some((enc, source_channels)) = encoder.as_mut() else { continue };
        if channels != *source_channels {
            continue;
        }
        let frames = pcm.len() / channels;
        out.reserve(max_required_buffer_size(frames));
        let written = match channels {
            1 => enc.encode_to_vec(MonoPcm(pcm), &mut out),
            2 => enc.encode_to_vec(InterleavedPcm(pcm), &mut out),
            // Surround sound: keep the front left and right.
            n => {
                let stereo: Vec<f32> = pcm.chunks_exact(n).flat_map(|f| [f[0], f[1]]).collect();
                enc.encode_to_vec(InterleavedPcm(stereo.as_slice()), &mut out)
            }
        };
        written.map_err(|e| Error::Invalid(format!("Couldn't make the MP3: {e:?}")))?;
    }

    let (mut enc, _) = encoder.ok_or_else(|| invalid(NO_SOUND))?;
    out.reserve(7200);
    enc.flush_to_vec::<FlushNoGap>(&mut out)
        .map_err(|e| Error::Invalid(format!("Couldn't make the MP3: {e:?}")))?;
    Ok(out)
}

fn new_encoder(rate: u32, channels: usize) -> Result<Encoder> {
    let fail = |e: mp3lame_encoder::BuildError| Error::Invalid(format!("Couldn't make the MP3: {e:?}"));
    let mut b = Builder::new().ok_or_else(|| invalid("Couldn't start the MP3 encoder."))?;
    b.set_num_channels(channels as u8).map_err(fail)?;
    b.set_sample_rate(rate).map_err(fail)?;
    b.set_brate(if channels == 1 { Bitrate::Kbps96 } else { Bitrate::Kbps128 }).map_err(fail)?;
    b.set_quality(Quality::Good).map_err(fail)?;
    b.build().map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::sniff_mime;

    /// A 16-bit PCM WAV with a quiet tone.
    fn wav(rate: u32, channels: u16, seconds: f32) -> Vec<u8> {
        let frames = (rate as f32 * seconds) as u32;
        let data_len = frames * u32::from(channels) * 2;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
        w.extend_from_slice(&(channels * 2).to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..frames {
            let s = ((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 8000.0) as i16;
            for _ in 0..channels {
                w.extend_from_slice(&s.to_le_bytes());
            }
        }
        w
    }

    /// Decodes MP3 bytes back and returns (seconds, channels).
    fn mp3_length(bytes: Vec<u8>) -> (f64, usize) {
        let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("mp3");
        let probed = symphonia::default::get_probe()
            .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
            .unwrap();
        let mut format = probed.format;
        let params = format.default_track().unwrap().codec_params.clone();
        let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).unwrap();
        let (mut frames, mut channels, mut rate) = (0usize, 0usize, 1u32);
        while let Ok(p) = format.next_packet() {
            if let Ok(d) = decoder.decode(&p) {
                frames += d.frames();
                channels = d.spec().channels.count();
                rate = d.spec().rate;
            }
        }
        (frames as f64 / f64::from(rate), channels)
    }

    #[test]
    fn makes_a_playable_mp3_of_the_same_length() {
        let tmp = tempfile::tempdir().unwrap();
        for (rate, ch) in [(44_100, 2u16), (48_000, 1)] {
            let path = tmp.path().join(format!("tone-{rate}.wav"));
            std::fs::write(&path, wav(rate, ch, 2.0)).unwrap();
            let mp3 = to_mp3(&path, Some("wav")).unwrap();
            assert_eq!(sniff_mime(&mp3[..mp3.len().min(512)]), "audio/mpeg");
            let (secs, channels) = mp3_length(mp3);
            assert!((secs - 2.0).abs() < 0.2, "{secs} seconds");
            assert_eq!(channels, usize::from(ch));
        }
    }

    #[test]
    fn files_without_sound_say_so() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notes.txt");
        std::fs::write(&path, "just text, no sound here at all").unwrap();
        assert!(matches!(to_mp3(&path, Some("txt")), Err(Error::Invalid(_))));
    }
}
