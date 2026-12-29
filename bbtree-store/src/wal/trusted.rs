//! What the WAL's proofs trust (`design/bbtree-store/01-wal.md`,
//! "Verification"): CRC32C, as a function of its bytes, and little-endian
//! words, as vstd describes them.
use std::vec::Vec;

#[cfg(verus_only)]
use vstd::bytes::{
    spec_u32_from_le_bytes, spec_u32_to_le_bytes, spec_u64_from_le_bytes, spec_u64_to_le_bytes,
};
#[cfg(verus_only)]
use vstd::prelude::*;

/// CRC32C. The proofs know nothing of its value but that it is a function
/// of its bytes.
#[cfg_attr(verus_only, verus_verify)]
pub(super) struct Crc32c;

#[cfg_attr(verus_only, verus_verify)]
impl Crc32c {
    #[cfg(verus_only)]
    verus_impl! {
        pub(super) uninterp spec fn spec_of(bytes: Seq<u8>) -> u32;
    }

    #[cfg_attr(verus_only, verifier::external_body)]
    #[cfg_attr(verus_only, verus_spec(crc =>
        ensures
            crc == Self::spec_of(bytes@),
    ))]
    pub(super) fn of(bytes: &[u8]) -> u32 {
        crc32c::crc32c(bytes)
    }
}

/// Little-endian words read from and written into byte buffers.
#[cfg_attr(verus_only, verus_verify)]
pub(super) struct LittleEndian;

#[cfg_attr(verus_only, verus_verify)]
impl LittleEndian {
    #[cfg_attr(verus_only, verifier::external_body)]
    #[cfg_attr(verus_only, verus_spec(word =>
        requires
            bytes@.len() == 4,
        ensures
            word == spec_u32_from_le_bytes(bytes@),
    ))]
    pub(super) fn read_u32(bytes: &[u8]) -> u32 {
        u32::from_le_bytes(bytes.try_into().unwrap())
    }

    #[cfg_attr(verus_only, verifier::external_body)]
    #[cfg_attr(verus_only, verus_spec(word =>
        requires
            bytes@.len() == 8,
        ensures
            word == spec_u64_from_le_bytes(bytes@),
    ))]
    pub(super) fn read_u64(bytes: &[u8]) -> u64 {
        u64::from_le_bytes(bytes.try_into().unwrap())
    }

    #[cfg_attr(verus_only, verifier::external_body)]
    #[cfg_attr(verus_only, verus_spec(
        ensures
            final(out)@ == old(out)@ + spec_u32_to_le_bytes(word),
    ))]
    pub(super) fn push_u32(out: &mut Vec<u8>, word: u32) {
        out.extend_from_slice(&word.to_le_bytes());
    }

    #[cfg_attr(verus_only, verifier::external_body)]
    #[cfg_attr(verus_only, verus_spec(
        ensures
            final(out)@ == old(out)@ + spec_u64_to_le_bytes(word),
    ))]
    pub(super) fn push_u64(out: &mut Vec<u8>, word: u64) {
        out.extend_from_slice(&word.to_le_bytes());
    }

    /// Writes `word` over the four bytes at `at`.
    #[cfg_attr(verus_only, verifier::external_body)]
    #[cfg_attr(verus_only, verus_spec(
        requires
            at + 4 <= old(out)@.len(),
        ensures
            final(out)@ == old(out)@.subrange(0, at as int) + spec_u32_to_le_bytes(word) + old(
                out,
            )@.subrange(at + 4, old(out)@.len() as int),
    ))]
    pub(super) fn write_u32(out: &mut [u8], at: usize, word: u32) {
        out[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
}
