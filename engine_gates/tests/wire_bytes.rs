//! **Every message the game sends is the bytes it was.**
//!
//! The plan keeps the protocol out of the engine's hands (section 2j): the
//! engine frames and reads, the game owns `ClientMessage` and
//! `ServerMessage`, and both enums go through the move "unchanged byte for
//! byte". That promise is easy to break without a compiler noticing --
//! bincode writes a variant as its index and a struct as its fields in
//! declaration order, so a variant moved up a line, two fields swapped in a
//! type that moved crates, or a `u16` widened to a `u32` on the way through
//! a re-export all build, all round-trip in every existing test (both ends
//! are the same binary), and all stop a 1.5.2 client from talking to the
//! server it was talking to yesterday.
//!
//! So one message of every variant each way is encoded with the real
//! framing (`net::frame_message`: the length prefix and the bincode body)
//! and held to the hex in `wire_bytes.txt`, a line a variant, in tag order.
//!
//! **The samples are not written by hand, and that is the point of the
//! design.** About a hundred and seventy variants, several of them carrying
//! chunks, inventories and nested enums, would be a thousand lines of
//! literals that go stale the first time a field is added -- and a sample
//! with its fields left at `Default` pins nothing about their order, since
//! every zero looks alike. Instead each sample is *deserialised out of
//! nothing* by `Fill` below, a serde `Deserializer` that answers every
//! request for a number with the next number of a counter, every string
//! with `s<n>`, every option with `Some`, every list and map with one entry
//! and every enum inside a message with its first variant. Because each
//! field gets a different value, swapping two fields of one type changes
//! the bytes; because the counter runs in declaration order, so does
//! inserting one. The rejected alternatives:
//!
//! - hand-built samples (above: a thousand lines, and blind to order);
//! - `serde-reflection`, which pins the *shape* of the types but not the
//!   bytes, and is a dependency this repository does not otherwise need;
//! - pinning only `PROTOCOL_VERSION`, which is exactly the number a move
//!   that broke the wire by accident would leave alone.
//!
//! **When the protocol is meant to change** -- a variant added at the end,
//! a field with its version bump and its paragraph -- the fixture is
//! written again on purpose:
//!
//! ```text
//! WIRE_BYTES_BLESS=1 cargo test -p engine_gates --test wire_bytes
//! ```
//!
//! and the diff of `wire_bytes.txt` is the review: it should touch the
//! variants the change meant to touch and no others. During the engine's
//! move it should never be blessed at all.

use primitive_shared::net::frame_message;
use primitive_shared::protocol::{ClientMessage, ServerMessage, PROTOCOL_VERSION};
use serde::de::{self, DeserializeSeed, IntoDeserializer, Visitor};
use serde::Deserialize;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

type Error = de::value::Error;

/// How deep `Some` and one-entry lists go before they become `None` and
/// empty. A message is a few levels deep; a type that holds itself through
/// an `Option` or a `Vec` would otherwise be filled for ever.
const DEPTH: usize = 8;

struct Counter {
    next: u64,
    /// The variant asked of the top-level enum -- the message itself.
    variant: Option<u32>,
    /// The message's variant names, as serde gives them, in tag order.
    names: &'static [&'static str],
}

impl Counter {
    fn take(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
}

/// A `Deserializer` that makes a value of any bincode-shaped type out of a
/// counter. See the module comment for why.
struct Fill<'a> {
    counter: &'a mut Counter,
    depth: usize,
}

impl<'a> Fill<'a> {
    fn deeper(&mut self) -> Fill<'_> {
        Fill { counter: self.counter, depth: self.depth + 1 }
    }

    fn entries(&self) -> usize {
        usize::from(self.depth < DEPTH)
    }
}

impl<'de> de::Deserializer<'de> for Fill<'_> {
    type Error = Error;

    // bincode cannot read a self-describing value either, so no type that
    // travels on this wire can ask for one.
    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(de::Error::custom("deserialize_any: not a type bincode could carry"))
    }
    fn deserialize_bool<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_bool(self.counter.take() % 2 == 1)
    }
    fn deserialize_i8<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_i8((self.counter.take() % 100) as i8 - 50)
    }
    fn deserialize_i16<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_i16((self.counter.take() as i16).wrapping_mul(-3))
    }
    fn deserialize_i32<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_i32((self.counter.take() as i32).wrapping_mul(-5))
    }
    fn deserialize_i64<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_i64((self.counter.take() as i64).wrapping_mul(-7))
    }
    fn deserialize_i128<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_i128((self.counter.take() as i128).wrapping_mul(-9))
    }
    fn deserialize_u8<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_u8((self.counter.take() % 200) as u8)
    }
    fn deserialize_u16<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_u16((self.counter.take() as u16).wrapping_mul(3))
    }
    // Small on purpose, however long the message: a chunk's run lengths
    // are `u32`s, and a chunk refuses runs that add up to more cells than
    // it holds.
    fn deserialize_u32<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_u32((self.counter.take() % 1000) as u32 * 5)
    }
    fn deserialize_u64<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_u64(self.counter.take().wrapping_mul(7))
    }
    fn deserialize_u128<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_u128(self.counter.take() as u128 * 9)
    }
    // Exact in binary, so the bytes are the same on every machine.
    fn deserialize_f32<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_f32(self.counter.take() as f32 * 0.25)
    }
    fn deserialize_f64<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_f64(self.counter.take() as f64 * 0.125)
    }
    fn deserialize_char<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_char(char::from(b'a' + (self.counter.take() % 26) as u8))
    }
    fn deserialize_str<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_string(format!("s{}", self.counter.take()))
    }
    fn deserialize_string<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_string(format!("s{}", self.counter.take()))
    }
    fn deserialize_bytes<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_byte_buf(vec![self.counter.take() as u8])
    }
    fn deserialize_byte_buf<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_byte_buf(vec![self.counter.take() as u8])
    }
    fn deserialize_option<V: Visitor<'de>>(mut self, v: V) -> Result<V::Value, Error> {
        if self.depth < DEPTH {
            v.visit_some(self.deeper())
        } else {
            v.visit_none()
        }
    }
    fn deserialize_unit<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_unit()
    }
    fn deserialize_unit_struct<V: Visitor<'de>>(self, _: &'static str, v: V) -> Result<V::Value, Error> {
        v.visit_unit()
    }
    fn deserialize_newtype_struct<V: Visitor<'de>>(mut self, _: &'static str, v: V) -> Result<V::Value, Error> {
        v.visit_newtype_struct(self.deeper())
    }
    fn deserialize_seq<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        let left = self.entries();
        v.visit_seq(Items { counter: self.counter, depth: self.depth + 1, left })
    }
    fn deserialize_tuple<V: Visitor<'de>>(self, len: usize, v: V) -> Result<V::Value, Error> {
        v.visit_seq(Items { counter: self.counter, depth: self.depth + 1, left: len })
    }
    fn deserialize_tuple_struct<V: Visitor<'de>>(self, _: &'static str, len: usize, v: V) -> Result<V::Value, Error> {
        v.visit_seq(Items { counter: self.counter, depth: self.depth + 1, left: len })
    }
    // One entry, never more: a map of two would come out of a `HashMap` in
    // whatever order the hasher liked that run.
    fn deserialize_map<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        let left = self.entries();
        v.visit_map(Items { counter: self.counter, depth: self.depth + 1, left })
    }
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        v: V,
    ) -> Result<V::Value, Error> {
        v.visit_seq(Items { counter: self.counter, depth: self.depth + 1, left: fields.len() })
    }
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        variants: &'static [&'static str],
        v: V,
    ) -> Result<V::Value, Error> {
        // The first enum asked for is the message; every one inside it is
        // its first variant, so that a variant added at the end of some
        // inner enum -- which moves no existing bytes -- moves none here.
        let index = match self.counter.variant.take() {
            Some(index) => {
                self.counter.names = variants;
                index
            }
            None => 0,
        };
        v.visit_enum(Variant { counter: self.counter, depth: self.depth + 1, index })
    }
    fn deserialize_identifier<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(de::Error::custom("an identifier outside an enum"))
    }
    fn deserialize_ignored_any<V: Visitor<'de>>(self, v: V) -> Result<V::Value, Error> {
        v.visit_unit()
    }
    fn is_human_readable(&self) -> bool {
        false
    }
}

/// The elements of a list, a tuple or a struct, and the entries of a map.
struct Items<'a> {
    counter: &'a mut Counter,
    depth: usize,
    left: usize,
}

impl<'de> de::SeqAccess<'de> for Items<'_> {
    type Error = Error;
    fn next_element_seed<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<Option<T::Value>, Error> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        seed.deserialize(Fill { counter: self.counter, depth: self.depth }).map(Some)
    }
    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

impl<'de> de::MapAccess<'de> for Items<'_> {
    type Error = Error;
    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Error> {
        if self.left == 0 {
            return Ok(None);
        }
        self.left -= 1;
        seed.deserialize(Fill { counter: self.counter, depth: self.depth }).map(Some)
    }
    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        seed.deserialize(Fill { counter: self.counter, depth: self.depth })
    }
    fn size_hint(&self) -> Option<usize> {
        Some(self.left)
    }
}

struct Variant<'a> {
    counter: &'a mut Counter,
    depth: usize,
    index: u32,
}

impl<'de, 'a> de::EnumAccess<'de> for Variant<'a> {
    type Error = Error;
    type Variant = Variant<'a>;
    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Self::Variant), Error> {
        let tag: de::value::U32Deserializer<Error> = self.index.into_deserializer();
        Ok((seed.deserialize(tag)?, self))
    }
}

impl<'de> de::VariantAccess<'de> for Variant<'_> {
    type Error = Error;
    fn unit_variant(self) -> Result<(), Error> {
        Ok(())
    }
    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(Fill { counter: self.counter, depth: self.depth })
    }
    fn tuple_variant<V: Visitor<'de>>(self, len: usize, v: V) -> Result<V::Value, Error> {
        v.visit_seq(Items { counter: self.counter, depth: self.depth, left: len })
    }
    fn struct_variant<V: Visitor<'de>>(self, fields: &'static [&'static str], v: V) -> Result<V::Value, Error> {
        v.visit_seq(Items { counter: self.counter, depth: self.depth, left: fields.len() })
    }
}

/// One message of variant `index`, and the enum's variant names.
fn sample<M: for<'de> Deserialize<'de>>(index: u32) -> Result<(M, &'static [&'static str]), Error> {
    let mut counter = Counter { next: 0, variant: Some(index), names: &[] };
    let message = M::deserialize(Fill { counter: &mut counter, depth: 0 })?;
    Ok((message, counter.names))
}

/// `side index name hex`, one line a variant, every variant of `M`.
fn lines<M: for<'de> Deserialize<'de> + serde::Serialize>(side: &str, out: &mut Vec<String>) {
    let (_, names) = sample::<M>(0).unwrap_or_else(|e| panic!("{side} 0: {e}"));
    assert!(!names.is_empty(), "{side}: serde named no variants");
    for (index, name) in names.iter().enumerate() {
        let (message, _) = sample::<M>(index as u32).unwrap_or_else(|e| panic!("{side} {name}: {e}"));
        let frame = frame_message(&message).unwrap_or_else(|e| panic!("{side} {name}: {e}"));
        let mut hex = String::with_capacity(frame.len() * 2);
        for byte in frame {
            let _ = write!(hex, "{byte:02x}");
        }
        out.push(format!("{side} {index} {name} {hex}"));
    }
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("wire_bytes.txt")
}

const HEADER: &str = "\
# One message of every ClientMessage and ServerMessage variant, framed by
# primitive_shared::net::frame_message, in tag order. Checked by
# engine_gates/tests/wire_bytes.rs, which says how the samples are made and
# when this file may be written again (WIRE_BYTES_BLESS=1). A line here
# changing is a client and a server that no longer understand each other.
";

#[test]
fn every_message_is_the_bytes_it_was_pinned_at() {
    let mut now = vec![format!("protocol {PROTOCOL_VERSION}")];
    lines::<ClientMessage>("client", &mut now);
    lines::<ServerMessage>("server", &mut now);

    if std::env::var("WIRE_BYTES_BLESS").as_deref() == Ok("1") {
        let mut text = HEADER.to_string();
        for line in &now {
            text.push_str(line);
            text.push('\n');
        }
        std::fs::write(fixture(), text).expect("write wire_bytes.txt");
        println!("wrote {} lines to {}", now.len(), fixture().display());
        return;
    }

    let text = std::fs::read_to_string(fixture()).expect("engine_gates/wire_bytes.txt");
    let pinned: Vec<&str> = text.lines().filter(|line| !line.starts_with('#') && !line.is_empty()).collect();
    let label = |line: &str| line.rsplit_once(' ').map_or(line, |(head, _)| head).to_string();
    let mut faults = Vec::new();
    for line in &now {
        if !pinned.contains(&line.as_str()) {
            let was = pinned.iter().find(|p| label(p) == label(line));
            faults.push(match was {
                Some(_) => format!("changed: {}", label(line)),
                None => format!("new or moved: {}", label(line)),
            });
        }
    }
    for line in &pinned {
        if !now.iter().any(|n| n == line) && !now.iter().any(|n| label(n) == label(line)) {
            faults.push(format!("gone or moved: {}", label(line)));
        }
    }
    assert!(
        faults.is_empty(),
        "{} message encoding(s) differ from engine_gates/wire_bytes.txt:\n{}\n\
         If the protocol was meant to change, bump PROTOCOL_VERSION and write the \
         fixture again with WIRE_BYTES_BLESS=1; during the engine's move it never is.",
        faults.len(),
        faults.join("\n")
    );
}

/// The fill is held to its two promises, without which the fixture would
/// pin less than it looks like it does: the same message twice is the same
/// bytes (or the fixture would flicker), and two variants are different
/// bytes (or a swapped tag would go unseen).
#[test]
fn a_filled_message_is_the_same_every_time_and_unlike_its_neighbours() {
    let mut first = Vec::new();
    let mut second = Vec::new();
    lines::<ServerMessage>("server", &mut first);
    lines::<ServerMessage>("server", &mut second);
    assert_eq!(first, second, "the same sample framed two different ways");
    let bodies: std::collections::HashSet<&str> = first.iter().map(|l| l.rsplit_once(' ').map_or("", |(_, hex)| hex)).collect();
    assert_eq!(bodies.len(), first.len(), "two variants framed to the same bytes");
}
