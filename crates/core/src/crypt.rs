//! Nobody listens in, and nobody pretends to be another device.
//!
//! Every device has a key pair for life. Two of them shake hands with Noise (XX, X25519 and
//! ChaCha20-Poly1305), which also proves who they are. The first time, a six-digit code on both
//! screens shows that nobody sits in between.

use crate::wire::{read_frame, write_frame};
use anyhow::{Context, Result, bail};
use snow::{Builder, StatelessTransportState};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
/// Different versions of this do not talk to each other.
const PROLOGUE: &[u8] = b"zrstream 1";
/// Room for the proof that a message is whole.
pub const TAG: usize = 16;
/// Control messages count from here, so they never share a number with sound.
const CONTROL: u64 = 1 << 62;

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.is_ascii() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Random bytes, good enough for keys.
pub fn random<const N: usize>() -> [u8; N] {
    use snow::resolvers::{CryptoResolver, DefaultResolver};
    let mut b = [0; N];
    let mut rng = DefaultResolver.resolve_rng().expect("the system has random numbers");
    rng.try_fill_bytes(&mut b).expect("the system has random numbers");
    b
}

fn hash(parts: &[&[u8]]) -> [u8; 32] {
    use snow::params::HashChoice;
    use snow::resolvers::{CryptoResolver, DefaultResolver};
    let mut h = DefaultResolver.resolve_hash(&HashChoice::Blake2s).expect("built in");
    for p in parts {
        h.input(&(p.len() as u32).to_le_bytes());
        h.input(p);
    }
    let mut out = [0; 32];
    h.result(&mut out);
    out
}

/// A key pair: private, public.
pub fn new_key() -> ([u8; 32], [u8; 32]) {
    let k =
        Builder::new(PATTERN.parse().expect("a known pattern")).generate_keypair().expect("random numbers");
    (k.private.try_into().expect("32 bytes"), k.public.try_into().expect("32 bytes"))
}

/// The short name of a device, made from its public key so it cannot be borrowed.
pub fn id_of(public: &[u8]) -> String {
    hex(&hash(&[b"id", public])[..8])
}

/// An open line. Both directions have their own key and count their own messages.
pub struct Line {
    noise: StatelessTransportState,
    media: AtomicU64,
    control: AtomicU64,
    heard: AtomicU64,
    pub peer_key: Vec<u8>,
    /// Shown on both screens the first time.
    pub code: String,
}

impl Line {
    /// Shake hands. `first` is the one who called.
    pub fn open(io: &mut (impl Read + Write), private: &[u8], first: bool) -> Result<Self> {
        let b = Builder::new(PATTERN.parse()?).local_private_key(private)?.prologue(PROLOGUE)?;
        let mut hs = if first { b.build_initiator()? } else { b.build_responder()? };
        let mut buf = [0u8; 1024];
        let mut mine = first;
        while !hs.is_handshake_finished() {
            if mine {
                let n = hs.write_message(&[], &mut buf)?;
                write_frame(io, &buf[..n])?;
            } else {
                let m = read_frame(io, 1024)?;
                hs.read_message(&m, &mut buf).context("That is no zrStream, or another version of it")?;
            }
            mine = !mine;
        }
        let bound = hs.get_handshake_hash().to_vec();
        let peer_key = hs.get_remote_static().context("no key")?.to_vec();
        let mut line = Line {
            noise: hs.into_stateless_transport_mode()?,
            media: AtomicU64::new(0),
            control: AtomicU64::new(0),
            heard: AtomicU64::new(0),
            peer_key,
            code: String::new(),
        };
        // The code must not be steerable. So the caller commits to a number before seeing the
        // other's, and someone in between gets one guess in a million, not a million guesses.
        let own: [u8; 16] = random();
        let (a, b);
        if first {
            line.say(io, &hash(&[&own]))?;
            b = line.hear(io)?;
            line.say(io, &own)?;
            a = own.to_vec();
        } else {
            let promise = line.hear(io)?;
            line.say(io, &own)?;
            a = line.hear(io)?;
            if hash(&[&a])[..] != promise[..] {
                bail!("The other side did not keep to its number");
            }
            b = own.to_vec();
        }
        let h = hash(&[b"code", &bound, &a, &b]);
        let n = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) % 1_000_000;
        line.code = format!("{:03} {:03}", n / 1000, n % 1000);
        Ok(line)
    }

    /// Send a control message. One at a time: they are counted in the order they are written.
    pub fn say(&self, io: &mut impl Write, plain: &[u8]) -> Result<()> {
        let n = CONTROL + self.control.fetch_add(1, Relaxed);
        let mut out = vec![0; plain.len() + TAG];
        self.noise.write_message(n, plain, &mut out)?;
        write_frame(io, &out)?;
        Ok(())
    }

    pub fn hear(&self, io: &mut impl Read) -> Result<Vec<u8>> {
        let m = read_frame(io, 65_535)?;
        self.open_control(&m)
    }

    pub fn open_control(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        let n = CONTROL + self.heard.fetch_add(1, Relaxed);
        let mut out = vec![0; sealed.len()];
        let len = self.noise.read_message(n, sealed, &mut out)?;
        out.truncate(len);
        Ok(out)
    }

    /// Seal sound into `out`, and say under which number.
    pub fn seal(&self, plain: &[u8], out: &mut [u8]) -> Result<(u64, usize)> {
        let n = self.media.fetch_add(1, Relaxed);
        Ok((n, self.noise.write_message(n, plain, out)?))
    }

    pub fn unseal(&self, n: u64, sealed: &[u8], out: &mut [u8]) -> Option<usize> {
        if n >= CONTROL {
            return None;
        }
        self.noise.read_message(n, sealed, out).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn two_shake_hands_and_see_the_same_code() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let ((sa, pa), (sb, pb)) = (new_key(), new_key());
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let line = Line::open(&mut s, &sb, false).unwrap();
            assert_eq!(line.hear(&mut s).unwrap(), b"hello");
            line
        });
        let mut s = TcpStream::connect(at).unwrap();
        let a = Line::open(&mut s, &sa, true).unwrap();
        a.say(&mut s, b"hello").unwrap();
        let b = t.join().unwrap();
        assert_eq!(a.code, b.code);
        assert_eq!(a.code.len(), 7);
        assert_eq!((&a.peer_key[..], &b.peer_key[..]), (&pb[..], &pa[..]));
        let (mut sealed, mut plain) = ([0; 64], [0; 64]);
        let (n, len) = a.seal(b"sound", &mut sealed).unwrap();
        assert_eq!(b.unseal(n, &sealed[..len], &mut plain), Some(5));
        assert_eq!(b.unseal(n + 1, &sealed[..len], &mut plain), None);
        sealed[0] ^= 1;
        assert_eq!(b.unseal(n, &sealed[..len], &mut plain), None);
    }
}
