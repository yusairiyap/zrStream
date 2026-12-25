//! Opus and plain samples, behind one encoder and one decoder.

use crate::model::{Codec, Tuning};
use anyhow::{Result, bail};
use opusic_sys as sys;
use std::ptr::null;

const LOW_DELAY: i32 = 2051;
const VOICE: i32 = 2048;

pub struct Encoder {
    opus: Option<*mut sys::OpusEncoder>,
    pub codec: Codec,
    channels: usize,
    out: Vec<u8>,
    mono: Vec<f32>,
}

// SAFETY: the encoder is only touched through `&mut self`, and libopus keeps nothing per thread.
unsafe impl Send for Encoder {}

impl Encoder {
    pub fn new(t: &Tuning) -> Result<Self> {
        let channels = if t.stereo { 2 } else { 1 };
        let mut opus = None;
        if t.codec == Codec::Opus {
            let app = if t.stereo || t.kbps > 64 { LOW_DELAY } else { VOICE };
            let mut err = 0;
            // SAFETY: valid arguments, and the result is checked.
            let e = unsafe { sys::opus_encoder_create(48_000, channels as i32, app, &mut err) };
            if err != 0 || e.is_null() {
                bail!("Opus would not start ({err})");
            }
            opus = Some(e);
        }
        let mut s = Self { opus, codec: t.codec, channels, out: vec![0; 1400], mono: vec![] };
        s.set(4010, t.effort as i32); // complexity
        s.set(4006, 1); // variable bitrate
        s.set(4020, 1); // but within bounds, so no packet is much larger than the others
        s.bitrate(t.kbps);
        Ok(s)
    }

    fn set(&mut self, what: i32, v: i32) {
        if let Some(e) = self.opus {
            // SAFETY: every request used here takes one int.
            unsafe { sys::opus_encoder_ctl(e, what, v) };
        }
    }

    pub fn bitrate(&mut self, kbps: u32) {
        self.set(4002, kbps as i32 * 1000);
    }

    /// One frame of stereo samples in, one packet out.
    pub fn encode(&mut self, stereo: &[f32]) -> &[u8] {
        let samples = if self.channels == 2 {
            stereo
        } else {
            self.mono.clear();
            self.mono.extend(stereo.as_chunks::<2>().0.iter().map(|[l, r]| (l + r) * 0.5));
            &self.mono
        };
        let n = match (self.codec, self.opus) {
            (Codec::Opus, Some(e)) => {
                // SAFETY: the samples hold `len / channels` frames and `out` has the room we name.
                let n = unsafe {
                    sys::opus_encode_float(
                        e,
                        samples.as_ptr(),
                        (samples.len() / self.channels) as i32,
                        self.out.as_mut_ptr(),
                        self.out.len() as i32,
                    )
                };
                n.max(0) as usize
            }
            (Codec::Pcm24, _) => {
                for (o, s) in self.out.as_chunks_mut::<3>().0.iter_mut().zip(samples) {
                    let v = (s.clamp(-1., 1.) * 8_388_607.) as i32;
                    o.copy_from_slice(&v.to_le_bytes()[..3]);
                }
                samples.len() * 3
            }
            _ => {
                for (o, s) in self.out.as_chunks_mut::<2>().0.iter_mut().zip(samples) {
                    *o = ((s.clamp(-1., 1.) * 32_767.) as i16).to_le_bytes();
                }
                samples.len() * 2
            }
        };
        &self.out[..n]
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if let Some(e) = self.opus {
            // SAFETY: made by `opus_encoder_create`, freed once.
            unsafe { sys::opus_encoder_destroy(e) };
        }
    }
}

/// Always gives stereo. Makes no allocations after `new`, so it may run where sound is played.
pub struct Decoder {
    opus: *mut sys::OpusDecoder,
}

// SAFETY: as for `Encoder`.
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Result<Self> {
        let mut err = 0;
        // SAFETY: valid arguments, and the result is checked.
        let opus = unsafe { sys::opus_decoder_create(48_000, 2, &mut err) };
        if err != 0 || opus.is_null() {
            bail!("Opus would not start ({err})");
        }
        Ok(Self { opus })
    }

    /// Fills `out`, whose length says how many stereo samples the packet holds.
    pub fn decode(&mut self, codec: Codec, stereo: bool, data: &[u8], out: &mut [f32]) -> bool {
        let sample = |i: usize| match codec {
            Codec::Pcm16 => {
                data.get(i * 2..i * 2 + 2).map_or(0., |b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_767.)
            }
            _ => data
                .get(i * 3..i * 3 + 3)
                .map_or(0., |b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_607.),
        };
        if codec == Codec::Opus {
            return self.opus(data, out);
        }
        for (i, f) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *f = if stereo { [sample(i * 2), sample(i * 2 + 1)] } else { [sample(i); 2] };
        }
        true
    }

    /// What could have been in a packet that is not there.
    pub fn conceal(&mut self, out: &mut [f32]) -> bool {
        self.opus(&[], out)
    }

    fn opus(&mut self, data: &[u8], out: &mut [f32]) -> bool {
        let frames = (out.len() / 2) as i32;
        let p = if data.is_empty() { null() } else { data.as_ptr() };
        // SAFETY: `out` has room for `frames` stereo samples. A null packet asks for concealment.
        let n =
            unsafe { sys::opus_decode_float(self.opus, p, data.len() as i32, out.as_mut_ptr(), frames, 0) };
        if n != frames {
            out.fill(0.);
        }
        n == frames
    }

    pub fn reset(&mut self) {
        // SAFETY: OPUS_RESET_STATE takes no argument.
        unsafe { sys::opus_decoder_ctl(self.opus, 4028) };
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: made by `opus_decoder_create`, freed once.
        unsafe { sys::opus_decoder_destroy(self.opus) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PRESETS;

    #[test]
    fn every_codec_gives_the_sound_back() {
        let mut tunings: Vec<Tuning> = PRESETS.iter().map(|p| p.tuning).collect();
        tunings.push(Tuning { codec: Codec::Pcm16, ..Default::default() }.sane());
        for t in tunings {
            let (mut e, mut d) = (Encoder::new(&t).unwrap(), Decoder::new().unwrap());
            let n = t.frame as usize;
            let (mut power, mut error, mut biggest) = (0f32, 0f32, 0);
            let tone = |i: i64| (i as f32 * 440. * std::f32::consts::TAU / 48_000.).sin() * 0.5;
            // How late Opus is, found by trying.
            let mut heard = vec![];
            for f in 0..100 {
                let x: Vec<f32> = (0..n).flat_map(|i| [tone((f * n + i) as i64); 2]).collect();
                let p = e.encode(&x);
                biggest = biggest.max(p.len());
                let mut y = vec![0.; n * 2];
                assert!(d.decode(t.codec, t.stereo, p, &mut y));
                heard.extend(y.as_chunks::<2>().0.iter().map(|f| f[0]));
            }
            assert!(biggest < 1300, "{biggest} bytes do not fit a packet");
            let tail = heard.len() - 4800;
            let late = (0..700).min_by_key(|l| {
                let e: f32 = (tail..heard.len()).map(|i| (heard[i] - tone((i - l) as i64)).powi(2)).sum();
                (e * 1000.) as i64
            });
            for (i, h) in heard.iter().enumerate().skip(tail) {
                power += tone(i as i64).powi(2);
                error += (h - tone((i - late.unwrap()) as i64)).powi(2);
            }
            assert!(error / power < 0.02, "{t:?}: {}", error / power);
        }
    }
}
