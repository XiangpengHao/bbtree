//! bbtree: the blessed B-tree.
//!
//! # User code must not panic
//!
//! The code a map runs for its user must not panic: the keys' `Ord` and
//! [`InlineKey`], the keys' and values' `Clone` and `Drop`, and the closures
//! a map's methods take, such as `retain`'s and [`BBTreeMap::update`]'s. A
//! panic there is a logic error, like a key whose order changes while it is
//! in the map. The map stays memory-safe, dropping it included, but what it
//! holds afterwards is unspecified: it may lose or leak entries, give wrong
//! answers, panic again, or abort the process. An [`Allocator`] must not
//! unwind at all: its safety contract says so.

#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]
#![deny(clippy::undocumented_unsafe_blocks)]
// Verus attaches loop invariants to while expressions.
#![cfg_attr(verus_only, feature(proc_macro_hygiene))]

#[cfg(all(verus_only, not(feature = "verus")))]
compile_error!("Pass `--features verus` to `cargo verus` to verify bbtree.");

// Silence nightly Cargo's `unused_dependencies` when `--all-features` /
// `--features verus` is built outside `cargo verus`.
#[cfg(all(feature = "verus", not(verus_only)))]
use vstd as _;

extern crate alloc;

#[cfg(any(test, feature = "std"))]
extern crate std;

mod allocator;
#[cfg(feature = "file")]
pub mod file;
mod inline_key;
mod leaf_annex;
mod map;
mod node_config;
mod proof;
#[cfg(feature = "serde")]
mod serde;
mod strategy;
mod tree;
pub mod unsync;

pub use allocator::{AllocError, Allocator, Global};
pub use inline_key::{InlineKey, InlineWidth, InlineWord};
pub use leaf_annex::LeafAnnex;
pub use map::BBTreeMap;
pub use node_config::NodeConfig;
pub use strategy::{
    Auto, Configured, InlineKeyStrategy, WithInlineKey, WithLeafAnnex, WithoutInlineKey,
};
pub use tree::node::annexed_leaf::AnnexedLeaf;

/// Read-only views of a map's nodes, as the map stores them, from
/// [`unsync::BBTreeMap::inspect`]: for the visualizer (`vis/`), behind the
/// `inspect` feature, which promises no stability.
#[cfg(feature = "inspect")]
pub mod inspect {
    pub use crate::tree::inspect::{
        BatchPoll, BatchTrace, LaneFetch, NodeId, NodeView, PageMap, SlotArray, SlotContents,
        TraceOutcome, TraceStep, TreeView,
    };
}

/// [`BBTreeMap`], an ordered map that threads share, and the types that go
/// with it.
pub mod bbtree_map {
    pub use crate::allocator::InsertError;
    pub use crate::map::{BBTreeMap, IntoIter, IterMut, RangeCloned};
}
