//! Streamed mip levels held on the card only, under handles.
//!
//! The title's mip streaming kept the address of a range of its memory in a
//! texture's memory field (+0x18) and in a job entry, read the levels' bytes
//! into that range and made its views at the address. Its functions that did
//! so are replaced whole (`apps/larp` `mips.rs`) and ask this module for a
//! handle where they asked the pager for a range: the levels' bytes pass
//! through a buffer of this module's for the time of their read, are detiled
//! into upload memory and copied into a host texture, and the title's views
//! of the texture are host views of the handle's texture.
//!
//! A mip handle is one range of the title's: a level set the title loads whole
//! into a range of its own ([`Kind::Whole`]: one handle per load), or a
//! texture's in-place memory from its first in-place residency to its
//! release ([`Kind::InPlace`]: the handle stays while the level set changes
//! under it, [`set_levels`]). A piece of a range is named by its offset from
//! the value the title's memory field held for the range; nothing is added
//! to a handle.
//!
//! Every function here may be called on any thread and takes no lock of the
//! title's; none calls into the title. The title's mip functions call them
//! on the stream tick's thread under `g_tex_mip_lock`, the view writers on
//! whatever thread makes or views a texture.
//!
//! **Handles.** Bit 62 ([`HANDLE`]), a generation of 16 bits and an index of
//! 24 bits (bits 24-39 and 0-23); the bits between are 0, as a view's
//! record carries the 40 below them where a placed view has its address
//! (`crate::descriptor` `MIP`). An index goes back to the end of a queue at
//! its handle's release and its generation moves on (never to 0), so a
//! handle used after its release names no record (counted), and generation
//! 0 names none ever: a value of another shape is recorded so.
//!
//! **Changes.** A handle's level set changes only through a change: the
//! hand-out's (the levels from `first`), or one [`set_levels`] opens. Each
//! has a host texture of its own (`crate::texevents::Hosted`, made by the
//! first that needs it) of the levels from its first on, and the new levels
//! (those the handle did not hold before it: all of a hand-out's). A read
//! of the change ([`read_into`]) gets a buffer of the read's size; when all
//! its bytes have landed, the levels of the change whose bytes lie whole in
//! it (by the class layout's offsets, slice after slice) are detiled into
//! upload memory and their uploads into the change's texture queued, on the
//! thread that landed the last bytes. A change is complete when it was
//! [`issued`] and all its buffers are detiled, and the changes of a handle
//! complete in the order they were opened (the first waits for none; a
//! later one for the one before): at completion the levels it keeps are
//! copied on the card from the texture the handle shows (the one before
//! it), its texture becomes the handle's (the registry's entry at the
//! handle, `crate::texevents::handle_shows`), and the slots showing the
//! handle are made again at the next drain, after its copies.
//!
//! A texture per change, where the console mapped pages into one range: a
//! host texture whose levels come and go in place would be a reserved
//! (tiled) one, which Direct3D 12 guarantees at this layer's floor only for
//! a single 2D texture (an array or cube with a full chain needs tier 4, a
//! volume tier 3; vkd3d-proton refuses the same). One path serves every
//! kind. The bytes are detiled on the CPU: detiling on the card would save
//! the CPU's second pass over them, not the buffer.
//!
//! **Completion.** A buffer's bytes land in pieces (a read is cut into
//! requests that finish on several workers in any order): each request
//! that names memory in a buffer says so when it ends ([`landed`], with the
//! bytes of its destination), and the buffer is complete when every byte of
//! it has landed. A byte two requests bring (requests that overlap, or one
//! said twice) counts once, and is said: the sizes said adding up to the
//! buffer's is no completion, as bytes no request has written yet would be
//! detiled. The storage queue writes a request's status entry after that
//! call, so a change is complete, and its copies queued, before the title's
//! poll can see its reads done.
//!
//! **Order.** The uploads, card copies and exchanges are one list in the
//! order they were queued (`Host::texture_send`, ahead of the submission's
//! lists): a change's uploads come before its completion, which comes after
//! the completion of the change before it, so a card copy follows its
//! source's uploads. Until the drain that sends a new texture's copies, a
//! making of a slot showing the handle finds the texture before it
//! (`crate::texevents::handle_shows`), whose copies are ahead of every list
//! sent since; a slot made again is held on its old texture until the
//! new one's copies run before every list that can read it
//! (`crate::texevents::hold`).
//!
//! **Locks.** One lock over the handles and their buffers, taken before the
//! registry's and the upload queue's, never under either. The detiling runs
//! with no lock; what it made is queued under the handles' lock, with the
//! completion that may follow.
//!
//! **Release.** The record goes, and the entry with it
//! (`crate::texevents::handle_released`): the slots showing its texture keep
//! it until their lists have finished (`crate::texevents::linger`), and the
//! texture is retired when no list, slot or queued copy holds it
//! (`crate::host::retire`). Buffers of a released handle are kept until
//! their bytes have landed, and dropped then.
//!
//! A buffer's memory is not dropped with the buffer: what holds it is the
//! buffer (until every byte has landed) and each storage request that names
//! memory in it, from the request's enqueue, where its destination is asked
//! ([`destination`], a [`Hold`]), to its end ([`landed`], or the request
//! dropped unrun). It is freed with the last of them, so a request still to
//! start or still writing never writes memory that is gone, whatever the
//! bytes said landed; and while a request holds it no other buffer is made
//! at its address, so a request's end names its own buffer.
//!
//! **Kept textures.** A mip handle's texture is named by its content
//! ([`Name`]): the hash of its mip file's path (the file record's +36), the
//! texinfo's index in that file, and the first title level it holds; what
//! names the bytes of a level set for the whole run.
//! Not the file's index or the texinfo's address (reused
//! after an unregister), not the texture's key alone (two files may hold
//! it). The name has no kind: a level's texels on the card are the same
//! whichever read brought them, whole or in place, shifted or not (the
//! host texture of a description and first level is one shape,
//! `crate::texevents::handle_shape`; the kind and `shifted` change only
//! where the read's bytes lie, which the detiling undoes). That is a
//! premise, checked by `LARP_KEPT_CHECK` ([`kept_check`]).
//!
//! The store ([`Store`], under the handles' lock) indexes every complete
//! such texture on the card by its name, with its users: the handles that
//! show it and the open changes that took it. A texture enters it when a
//! change that made it completes with every piece of its levels in it (its
//! own reads and the card copies of the levels it keeps, from a texture
//! that was whole too); one of a name whose texture a handle shows already
//! is shown, not indexed, and retired as before. A texture whose users are
//! gone is kept (the kept side): where it was retired before, at its
//! handle's release and when a completed change puts another texture in
//! its place. One the host never made is not kept; one the title's CPU
//! reads (`cpu_read`) is never named. Loaded handles have no name.
//!
//! Where a change is opened ([`hand_out`], [`set_levels`]) the store is
//! asked for the name at the change's first level. Found (shown, or kept:
//! the kept one goes back to the shown side), the change takes that
//! texture as a user: no buffer, no read, no detiling, no upload, no card
//! copy, and it is complete when it is [`issued`] (in its turn among the
//! handle's changes, as a drop in place is). The front end asks
//! ([`wants_reads`]) and makes no storage read for such a change; the
//! job's stamp, lists and the pool's count stay the title's. Not found, the
//! change is as before.
//!
//! The order that makes a found texture safe to show: a texture is in the
//! store only once the change that made it completed, and that change
//! queued every op that writes the texture (its uploads, the card copies
//! into it) before its own exchange, under the queue's lock; nothing writes
//! a texture after that. The found change's exchange is queued after them,
//! so the drain sends the texture's copies (if they are still queued: a
//! texture shown, or kept, before its first drain) ahead of the exchange
//! and of the slots it makes again; the texture's `sent` is its first
//! drain's, kept (`crate::texevents::Hosted::set_sent`), so a slot made
//! to show a texture drained long ago is not held, and one drained in the
//! same submission is held until that submission's lists are behind it, as
//! any new texture. A texture shown by two handles is two registry entries
//! of one `Hosted` (`crate::texevents::handle_shows`): the `Arc` is the
//! card resource and its drain state, shared; what is per entry (its
//! slots, their holds and lingers) is the registry's, by handle.
//!
//! **The limit.** The kept textures are a cache of the card's budget
//! (`crate::cardmem`): they may hold what the target leaves. While the
//! card's use is far under the target nothing is dropped, and the host
//! textures' heaps grow as they fill (`crate::texheap`). Near it they stop
//! growing, and the kept side is dropped least recently kept first until
//! the heaps' free space is the budget's reserve and what the use is past
//! the target less the reserve: `free >= use + reserve - target`, so that
//! what is in use and not free space fits under the target with the
//! reserve, which the next textures take. With the use past the target
//! from other pools that asks for more free space than the reserve, down
//! to nothing kept: a heap all of whose textures went is given back to the
//! system by the allocator. The measure is the heaps' free space and not
//! the system's figure alone, because a dropped texture's piece goes back
//! to its heap and the heap stays while a texture is in it: the memory in
//! use does not fall at once, and dropping while it is above a limit
//! emptied the store (in a driven run with a limit of 15 GB, 3.4 GB of kept
//! textures went in six seconds with the use unchanged, and nothing was
//! kept after). Looked
//! at once a frame, where a texture is kept or a submission is sent
//! ([`submission`]); the bytes dropped count as free until their textures
//! can have gone. Nothing a user holds is dropped. The title's pool count never holds a kept texture: the release
//! counts as before.
//!
//! **Loaded handles.** A third kind beside the two above: a loaded
//! texture's (one whose place constructor is `tex_init_loaded_q`, replaced
//! whole in the front end), from its place to its release. Its bytes come
//! with its resource's physical chunk, read into the arena before the place,
//! so the handle is handed out with them ([`hand_out_loaded`]): they are
//! detiled there, on the placing thread, by the full layout of the
//! description, its upload queued with the handle's exchange, and the handle
//! is complete at once and never changes its level set (the mip handles'
//! calls refuse it, counted). Its views are the handle's as for the other
//! kinds. Its texture rests in the shader-read and copy-source states
//! (`crate::texevents::Hosted::for_loaded`): a view and a copy out of it
//! both read it there with no move.
//!
//! The handle lives while the texture's memory field or a resource object
//! of the layer's names it: the field by the front end's word
//! ([`field_names`]: once `tex_create_d3d_resource` returned, and at the
//! replaced `tex_release`), an object from its making at the handle
//! ([`object_asked`], `crate::resource` `at_handle`: its texture is the
//! handle's, which a list moves for a use its resting state does not hold
//! and back before it closes, `HostList::own_use`) to its last Release
//! ([`object_gone`]). One that nothing names when the field is first said
//! is released there, counted.
//!
//! A CPU reader's image of a level ([`level_image`]) is made when it
//! asks, since which textures are read is known only then: from the
//! upload memory while the upload has not gone to the queue, else by a copy
//! on the card into a read-back buffer that the asking thread waits for. A
//! texture with an object is refused there (said): its state between lists
//! is the title's lists' to change.
//!
//! The arena pages that hold nothing but loaded textures' bytes are given
//! up at the end of the place ([`placed_pages`], `crate::streamed::placed`):
//! the ranges handed out on the placing thread are noted until then.
//!
//! **Premises.** What the design takes from the title and could be wrong is
//! counted and said once per kind in every build, with the counts in the
//! periodic line ([`line`]): a handle not known, or used after its release;
//! a view or object of another description than the handle's; bytes
//! landing past a buffer, at a handle, or twice in a buffer (requests that
//! overlap); a buffer never completed (a view naming levels whose
//! reads have not landed, a release with reads still to land, a read that
//! failed); a level's place in the layout disagreeing with a read's or a
//! loaded texture's bytes or size; a read with no change open; a handle of
//! one kind used as the other; an object at a loaded handle in a layout
//! that writes, or mapped; a texture view or object in a resource's chunk
//! of the streaming arena;
//! a CPU reader's texture with an object; a level not read back; pages the
//! system would not take back; of the kept textures: a mip texture with no
//! name; a name found with another description than the change's (the name
//! does not name one texture); a read made for a change answered from the
//! store; levels detiled again that differ from what filled the found
//! texture (`LARP_KEPT_CHECK`); no budget reported for the card.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use windows::Win32::Graphics::Direct3D12::*;

use crate::descriptor::View;
use crate::texevents::{Hosted, MipSubview, UploadArenaLease, Shape};

/// The bit every handle has set and no address has.
pub const HANDLE: u64 = 1 << 62;

/// Whether `value`, read where the title keeps a texture's memory, is a
/// handle (of this module's making or not: [`view`] and the others count one
/// they do not know).
pub const fn is_handle(value: u64) -> bool {
    value & HANDLE != 0
}

/// Bits of a handle's index, and of its generation above it.
const INDEX_BITS: u32 = 24;
const GENERATION_BITS: u32 = 16;
/// The bits of a handle a view's record carries (`crate::descriptor`).
pub(crate) const RECORD_BITS: u32 = INDEX_BITS + GENERATION_BITS;
const RECORD_MASK: u64 = (1 << RECORD_BITS) - 1;

fn handle_of(index: u32, generation: u16) -> u64 {
    HANDLE | u64::from(generation) << INDEX_BITS | u64::from(index)
}

/// The index and generation of `value`, if it has a handle's shape.
pub(crate) fn parts(value: u64) -> Option<(u32, u16)> {
    if !is_handle(value) || value & !(HANDLE | RECORD_MASK) != 0 {
        return None;
    }
    Some(((value & ((1 << INDEX_BITS) - 1)) as u32, (value >> INDEX_BITS) as u16))
}

/// The bits a view's record carries for `value` (a handle where a view's
/// address was): a value of another shape is recorded with generation 0,
/// which no handle has.
pub(crate) fn to_record(value: u64) -> u64 {
    match parts(value) {
        Some(_) => value & RECORD_MASK,
        None => value & ((1 << INDEX_BITS) - 1),
    }
}

/// The handle a view's record names by [`to_record`]'s bits.
pub(crate) fn from_record(bits: u64) -> u64 {
    HANDLE | bits & RECORD_MASK
}

/// What a handle stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A level set read whole into a range of its own (the title's fresh
    /// range): the levels from `first` on, laid out from offset 0.
    Whole,
    /// A texture's in-place memory: every level at its place in the full
    /// layout, per slice, of which the levels from `first` on are resident.
    InPlace,
}

/// A range the title asks for.
#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub kind: Kind,
    /// The title's texinfo (its address: a name for the diagnostics).
    pub texinfo: usize,
    /// The class's key (the class table entry's first qword).
    pub class: u64,
    /// The console description of the class's full texture, as the title's
    /// `tex_desc_to_d3d_desc_thunk(class + 8, bind 8, allow_swizzle 1)`
    /// writes it and as the title's views of the texture carry it.
    pub desc: [u32; 14],
    /// The first title level (of `desc`'s levels) the range will hold when
    /// its reads have landed.
    pub first: u32,
    /// The bytes the title asked its allocator for.
    pub size: u64,
    /// The title's CPU reads this texture's finest level
    /// ([`cpu_image`]): a plain image of level 0 is kept when it is detiled.
    pub cpu_read: bool,
    /// A whole range whose bytes are the image of the description shifted
    /// to start at `first` (width and height halved `first` times, `first`
    /// levels fewer), not a prefix of the full description's image: the
    /// title's cube view of a whole range (`desc_rewrite_texture_srv_mip_range`
    /// 0x144ECC6C6), whose faces lie one such image apart.
    pub shifted: bool,
    /// What names its content but the first level ([`Name`]); none where
    /// the front end found no file record for the texinfo.
    pub content: Option<Content>,
}

/// A mip texture's content but its first level: the hash of its mip file's
/// path (the file record's +36) and the texinfo's index in that file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Content {
    pub path: u32,
    pub index: u32,
}

/// What names a mip handle's texture: its content and the first title level
/// it holds (module comment, "Kept textures").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Name {
    path: u32,
    index: u32,
    first: u32,
}

/// With [`kept_check`]: a hash of the detiled bytes of each (level, slice)
/// piece of a texture, with the kind and `shifted` of the handle whose read
/// brought it.
type Hashes = BTreeMap<(u32, u32), (u64, Kind, bool)>;

/// The common 2D textures and small arrays fit in a single word. Large
/// arrays and unexpected indices keep the exact ordered-set behavior.
enum CompletedPieces {
    Bits(u64, u32),
    Set(BTreeSet<(u32, u32)>),
}

impl CompletedPieces {
    fn for_shape(shape: Option<&Shape>) -> Self {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        if *ENABLED.get_or_init(|| std::env::var_os("LARP_MIP_COMPLETED_BITS").is_some_and(|value| value == "1"))
            && let Some(shape) = shape
        {
            let layout = shape.layout();
            let slices = if layout.desc.dimension == larp_formats::texture::Dimension::Tex3d { 1 } else { layout.slices };
            if slices != 0 && layout.desc.mips.saturating_mul(slices) <= u64::BITS {
                return Self::Bits(0, slices);
            }
        }
        Self::Set(BTreeSet::new())
    }

    fn bit((level, slice): (u32, u32), slices: u32) -> Option<u32> {
        if slice >= slices {
            return None;
        }
        let bit = level.saturating_mul(slices).saturating_add(slice);
        (bit < u64::BITS).then_some(bit)
    }

    fn insert(&mut self, piece: (u32, u32)) {
        match self {
            Self::Bits(mask, slices) => {
                if let Some(bit) = Self::bit(piece, *slices) {
                    *mask |= 1u64 << bit;
                } else {
                    let mut recovered = BTreeSet::new();
                    while *mask != 0 {
                        let bit = mask.trailing_zeros();
                        *mask &= *mask - 1;
                        recovered.insert((bit / *slices, bit % *slices));
                    }
                    recovered.insert(piece);
                    *self = Self::Set(recovered);
                }
            }
            Self::Set(set) => { set.insert(piece); }
        }
    }

    fn contains(&self, piece: (u32, u32)) -> bool {
        match self {
            Self::Bits(mask, slices) => Self::bit(piece, *slices).is_some_and(|bit| *mask & (1u64 << bit) != 0),
            Self::Set(set) => set.contains(&piece),
        }
    }
}

/// A change of a handle's level set ([`hand_out`], [`set_levels`]).
struct Change {
    /// Its number in the handle's changes.
    id: u64,
    /// The first title level the handle holds once it is complete.
    first: u32,
    /// The title levels it brings, `[from, to)`: those the handle did not
    /// hold before it (none for a drop).
    new: (u32, u32),
    /// The texture of its levels; none where the layout library does not
    /// know the description, or the host makes no such texture.
    shape: Option<Arc<Shape>>,
    hosted: Option<Arc<Hosted>>,
    /// Its buffers not yet landed and detiled.
    open: u32,
    /// Shared detiling inputs, created when the first read is registered.
    read_plan: Option<Arc<ReadPlan>>,
    issued: bool,
    /// The new levels' pieces detiled from its buffers, (level, slice).
    done: CompletedPieces,
    /// The name of its texture, if the handle's content has one.
    name: Option<Name>,
    store_slot: Option<StoreSlot>,
    /// Its texture was found in the store ([`Store::find`]): the change is
    /// one of its users and reads nothing (but with [`kept_check`]); with
    /// the texture's hashes.
    found: bool,
    /// A more detailed view of our existing store user. It needs no read
    /// and takes no second hold in the store.
    reuse_shown: bool,
    found_hashes: Option<Arc<Hashes>>,
    /// With [`kept_check`]: the hashes of the pieces its reads brought.
    hashes: Hashes,
}

/// A handle's record.
struct Record {
    range: Range,
    /// `range.desc` as the views' descriptions are compared
    /// (`crate::resource::placed_desc_key`).
    key: [u32; 14],
    /// The texture the handle shows (the registry's entry at the handle):
    /// its first title level, shape and texture. None before the first
    /// change is complete.
    shown: Option<(u32, Arc<Shape>, Arc<Hosted>)>,
    /// The name under which the store has the texture shown, if it is the
    /// store's (the handle is one of its users); whether it holds every
    /// piece of its levels; with [`kept_check`], its pieces' hashes.
    shown_name: Option<Name>,
    shown_slot: Option<StoreSlot>,
    shown_whole: bool,
    shown_hashes: Option<Arc<Hashes>>,
    /// The first level of the last change opened.
    target: u32,
    /// The first store hit may wait for the title to create its texture
    /// and transfer storage. The hold uses shown_name/slot/hashes, but
    /// shown remains empty and nothing is published until issue.
    initial: Option<(Arc<Shape>, Arc<Hosted>)>,
    /// Changes not complete, oldest first.
    changes: VecDeque<Change>,
    next_change: u64,
    /// With `range.cpu_read`: level 0's slices detiled so far, and the
    /// image once they all are.
    cpu_slices: BTreeMap<u32, Vec<u8>>,
    cpu_image: Option<CpuImage>,
    /// A loaded handle's own ([`hand_out_loaded`]); none for a mip handle.
    /// A loaded handle's `range` is its texture as one load: the texture
    /// object for the texinfo, no class, kind [`Kind::Whole`] from level 0,
    /// its bytes' size; it has no changes, and shows its one texture from
    /// its hand-out on.
    loaded: Option<Box<Loading>>,
}

impl Record {
    fn skips_reads(&self) -> bool {
        self.initial.is_some() || self.changes.back().is_some_and(|change| !change.issued && change.found)
    }

    // An additional change before the first issue or an unexpected read
    // takes the general path. Restore the original change in order, without
    // another store lookup or a second hold on the backing texture.
    fn expand_initial(&mut self) {
        let Some((shape, hosted)) = self.initial.take() else { return };
        debug_assert!(self.changes.is_empty() && self.shown.is_none() && self.next_change == 1);
        let first = self.range.first;
        self.changes.push_back(Change {
            id: 0,
            first,
            new: (first, shape.layout().desc.mips.max(first)),
            done: CompletedPieces::for_shape(Some(&shape)),
            shape: Some(shape),
            hosted: Some(hosted),
            open: 0,
            read_plan: None,
            issued: false,
            name: self.shown_name.take(),
            store_slot: self.shown_slot.take(),
            found: true,
            reuse_shown: false,
            found_hashes: self.shown_hashes.take(),
            hashes: Hashes::new(),
        });
    }
}

/// A transient buffer: the destination of one read of a handle.
struct Buffer {
    handle: u64,
    /// The change it was asked for; none: its bytes are dropped (a handle
    /// not known, or with no change open).
    change: Option<u64>,
    /// Its place in the range's image (from the value of the memory field).
    offset: u64,
    /// Its bytes: the map's reference, given up when every byte has landed
    /// (module comment, "Release").
    memory: Arc<Memory>,
    /// The pieces said landed ([`landed`]): disjoint ranges from its start,
    /// start to end, those that meet or touch joined; the bytes they cover;
    /// whether a request into it failed.
    landed: BTreeMap<usize, usize>,
    covered: usize,
    failed: bool,
    purpose: Option<ReadPurpose>,
}

enum ReadPurpose {
    /// With [`kept_check`], compare a read with a change answered from the store.
    Check(Box<Check>),
    /// The buffer can use the plan only while its change still owns it.
    Detile(Weak<ReadPlan>),
}

struct ReadPlan {
    id: u64,
    shape: Arc<Shape>,
    hosted: Arc<Hosted>,
    new: (u32, u32),
    cpu: bool,
    origin: (Kind, bool),
    shifted: Option<([u32; 14], u32)>,
}

/// A transient buffer's bytes, freed with the last reference to them: the
/// map's, and one per storage request that names memory in them, from the
/// request's enqueue to its end ([`Hold`]).
struct Memory {
    at: *mut u8,
    len: usize,
    page_class: Option<usize>,
}

// SAFETY: plain heap memory, written by the storage workers through their
// requests' destinations (each request its own bytes) and read by the
// detiling once every byte has landed.
unsafe impl Send for Memory {}
unsafe impl Sync for Memory {}

impl Memory {
    /// `len` zeroed bytes.
    fn zeroed(len: usize) -> Arc<Memory> {
        static TRACE: OnceLock<bool> = OnceLock::new();
        let trace = *TRACE.get_or_init(|| std::env::var_os("LARP_MIP_READ_ARENA_TIMES").is_some_and(|v| v == "1"));
        if let Some(pool) = READ_ARENAS.get() {
            if let Some((at, page_class)) = pool.take(len) {
                if trace {
                    let capacity = READ_CLASSES.get(page_class).copied().unwrap_or_else(|| len.next_multiple_of(READ_UNIT));
                    let _zone = larp_tracy::zone!("mips: take a zeroed read slot", "bytes={len} capacity={capacity} shared={}", page_class == SHARED);
                }
                return Arc::new(Memory { at, len, page_class: Some(page_class) });
            }
        }
        if trace {
            let miss = larp_tracy::zone!("mips: allocate a zeroed read destination", "bytes={len}");
            let memory = Self::allocate(len);
            drop(miss);
            return memory;
        }
        Self::allocate(len)
    }

    fn allocate(len: usize) -> Arc<Memory> {
        let at = Box::into_raw(vec![0u8; len].into_boxed_slice()).cast::<u8>();
        Arc::new(Memory { at, len, page_class: None })
    }

    /// The bytes, to read.
    ///
    /// # Safety
    /// Every byte has landed: no request writes them but one that brings
    /// bytes already landed again (said, [`OUTSIDE`]).
    unsafe fn bytes(&self) -> &[u8] {
        // SAFETY: `zeroed`'s allocation, live while `self` is; the caller's.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        if let Some(class) = self.page_class {
            if let Some(pool) = READ_ARENAS.get() {
                pool.release(self.at, class, self.len);
            }
            return;
        }
        // SAFETY: the box `zeroed` made, freed only here.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(self.at, self.len)) });
    }
}

/// Sizes in bytes of precommitted CPU read slots. The slot header is kept
/// separately, so all destination addresses are page-aligned for storage.
const READ_CLASSES: [usize; 11] = [4096, 8192, 16384, 32768, 65536, 131072, 262144, 524288, 1048576, 2097152, 4194304];
const READ_WIDTH: [usize; READ_CLASSES.len()] = [256, 256, 256, 256, 192, 128, 96, 64, 48, 24, 8];
const SMALL_READ_CLASSES: usize = 7;

#[derive(Default)]
struct ReadSlots {
    ready: Vec<usize>,
    dirty: Vec<(usize, usize)>,
}

// The extra class has the same last-owner and clear queue as the fixed
// classes. Its ready space is split on demand, so a burst can spend the
// entire reserve on one size or mix sizes above and below 4 MiB.
const SHARED: usize = READ_CLASSES.len();
const READ_UNIT: usize = 64 * 1024;
const READ_RESERVE: usize = 128 * 1024 * 1024;

struct ReadBanks {
    classes: [ReadSlots; SHARED + 1],
    // Zeroed and coalesced [start, end) ranges of one VirtualAlloc slab.
    free: Vec<(usize, usize)>,
}

impl ReadBanks {
    fn take_shared(&mut self, len: usize) -> Option<usize> {
        if !(1..=READ_RESERVE).contains(&len) {
            return None;
        }
        let len = len.next_multiple_of(READ_UNIT);
        let i = self.free.iter().position(|&(start, end)| end - start >= len)?;
        let (start, end) = &mut self.free[i];
        let at = *start;
        *start += len;
        if *start == *end {
            self.free.remove(i);
        }
        Some(at)
    }

    fn return_shared(&mut self, at: usize, len: usize) {
        let mut end = at + len.next_multiple_of(READ_UNIT);
        let i = self.free.partition_point(|&(start, _)| start < at);
        if let Some(&(next, limit)) = self.free.get(i) && next == end {
            self.free.remove(i);
            end = limit;
        }
        if i > 0 && self.free[i - 1].1 == at {
            self.free[i - 1].1 = end;
        } else {
            self.free.insert(i, (at, end));
        }
    }
}

struct ReadArenas {
    slots: Mutex<ReadBanks>,
    wake: std::sync::Condvar,
}

static READ_ARENAS: OnceLock<ReadArenas> = OnceLock::new();

impl ReadArenas {
    fn take(&self, len: usize) -> Option<(*mut u8, usize)> {
        let first = READ_CLASSES.partition_point(|&size| size < len);
        let mut all = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        for class in first..(first + 2).min(READ_CLASSES.len()) {
            if let Some(at) = all.classes[class].ready.pop() {
                return Some((at as *mut u8, class));
            }
        }
        all.take_shared(len).map(|at| (at as *mut u8, SHARED))
    }

    fn release(&self, at: *mut u8, class: usize, len: usize) {
        let mut all = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let notify = all.classes.iter().all(|slots| slots.dirty.is_empty());
        all.classes[class].dirty.push((at as usize, len));
        drop(all);
        if notify {
            self.wake.notify_one();
        }
    }

    fn clear_slots(&self) {
        let mut batch = Vec::with_capacity(READ_WIDTH.iter().sum::<usize>() + 1);
        loop {
            {
                let mut all = self.slots.lock().unwrap_or_else(|e| e.into_inner());
                while all.classes.iter().all(|slots| slots.dirty.is_empty()) {
                    all = self.wake.wait(all).unwrap_or_else(|e| e.into_inner());
                }
                for (class, slots) in all.classes[..SHARED].iter_mut().enumerate() {
                    batch.extend(slots.dirty.drain(..).map(|(at, len)| (at, class, len)));
                }
                // Bound the extra work before the fixed classes are published.
                if let Some((at, len)) = all.classes[SHARED].dirty.pop() {
                    batch.push((at, SHARED, len));
                }
            }
            {
                let _zone = larp_tracy::zone!("mips: clear returned read slots", "slots={}", batch.len());
                for &(at, _, len) in &batch {
                    // SAFETY: a returned slot has no map entry, storage
                    // writer or detiling reader left. Bytes beyond this
                    // request were zero and were never writable by it.
                    unsafe { std::ptr::write_bytes(at as *mut u8, 0, len) };
                }
            }
            let mut all = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            for (at, class, len) in batch.drain(..) {
                if class == SHARED {
                    all.return_shared(at, len);
                } else {
                    all.classes[class].ready.push(at);
                }
            }
        }
    }
}

/// Fill a fixed pool during the existing startup hold. Exhaustion uses the
/// usual zero-initialized heap allocation on the requesting thread.
pub(crate) fn prewarm_read_arenas() {
    if READ_ARENAS.get().is_some() || !std::env::var_os("LARP_MIP_READ_ARENAS").is_none_or(|value| value == "1") {
        return;
    }
    let large = std::env::var_os("LARP_MIP_READ_LARGE_ARENAS").is_none_or(|value| value == "1");
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
    };

    let mut bytes: usize = 0;
    let mut mappings = Vec::with_capacity(SHARED + 1);
    let shared = std::env::var_os("LARP_MIP_READ_OVERFLOW").is_some_and(|v| v == "1");
    let mut free = Vec::new();
    let classes = std::array::from_fn(|class| {
        let (size, count) = if class == SHARED && shared {
            (READ_UNIT, READ_RESERVE / READ_UNIT)
        } else if class == SHARED || (!large && class >= SMALL_READ_CLASSES) {
            return ReadSlots::default();
        } else {
            (READ_CLASSES[class], READ_WIDTH[class])
        };
        // SAFETY: reserve and commit a fresh anonymous, writable slab.
        let at = unsafe { VirtualAlloc(std::ptr::null(), size * count, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        if at.is_null() {
            return ReadSlots::default();
        }
        // SAFETY: fault in and zero the whole slab before it is published.
        unsafe { std::ptr::write_bytes(at.cast::<u8>(), 0, size * count) };
        bytes += size * count;
        mappings.push(at);
        if class == SHARED {
            free.reserve_exact(count);
            free.push((at as usize, at as usize + READ_RESERVE));
            return ReadSlots { ready: Vec::new(), dirty: Vec::with_capacity(count) };
        }
        ReadSlots {
            ready: (0..count).map(|i| at as usize + i * size).collect(),
            dirty: Vec::with_capacity(count),
        }
    });
    if bytes == 0 {
        return;
    }
    let slots = ReadBanks { classes, free };
    let worker = std::thread::Builder::new().name("larp-mip-read-clear".into()).spawn(|| {
        while READ_ARENAS.get().is_none() {
            std::thread::park();
        }
        if let Some(pool) = READ_ARENAS.get() {
            pool.clear_slots();
        }
    });
    match worker {
        Ok(worker) => {
            let _ = READ_ARENAS.set(ReadArenas { slots: Mutex::new(slots), wake: std::sync::Condvar::new() });
            worker.thread().unpark();
            tracing::info!(bytes, "mips: prewarmed CPU read arenas");
        }
        Err(error) => {
            for at in mappings {
                // SAFETY: these reservation bases have not been published.
                unsafe { VirtualFree(at, 0, MEM_RELEASE) };
            }
            tracing::warn!(%error, "mips: no CPU read arena worker");
        }
    }
}

/// What a storage request whose destination lies in a transient buffer
/// holds, from its enqueue ([`destination`]) to its end ([`landed`], or the
/// request dropped unrun): the buffer's memory, and the bytes of it the
/// request writes, `[from, from + len)` from its start.
pub struct Hold {
    memory: Arc<Memory>,
    from: usize,
    len: usize,
}

/// A read made only for [`kept_check`]: the found texture and what filled
/// it, and what the read brings had the change not been found.
struct Check {
    name: Name,
    key: [u32; 14],
    kind: Kind,
    shifted: bool,
    first: u32,
    new: (u32, u32),
    shape: Arc<Shape>,
    hosted: Arc<Hosted>,
    expected: Option<Arc<Hashes>>,
}

/// An index of handles: its next handle's generation and its record.
struct Slot {
    generation: u16,
    record: Option<Record>,
}

#[derive(Default)]
struct Mips {
    slots: Vec<Slot>,
    free: VecDeque<u32>,
    /// By the address of their bytes.
    buffers: BTreeMap<usize, Buffer>,
    store: Store,
    /// Empty small buffers from fully settled handles, never live changes.
    spare_changes: ChangeBuffers,
    /// Released records waiting for the current registry transaction to unlock.
    released: Option<Record>,
}

/// Most fresh handles enqueue a single pending change. A small LIFO
/// keeps the just-freed storage hot across the drop and load passes of
/// one residency job. Outstanding changes always die with their record.
#[derive(Default)]
struct ChangeBuffers(Vec<VecDeque<Change>>);

impl ChangeBuffers {
    fn enabled() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("LARP_MIP_CHANGE_BUFFERS").is_some_and(|v| v == "1"))
    }

    fn reuse(&mut self, queue: &mut VecDeque<Change>) {
        if queue.capacity() == 0 && Self::enabled() && let Some(empty) = self.0.pop() {
            debug_assert!(empty.is_empty());
            *queue = empty;
        }
    }

    fn save(&mut self, queue: &mut VecDeque<Change>) {
        if queue.is_empty() && (1..=4).contains(&queue.capacity()) && self.0.len() < 2048 && Self::enabled() {
            self.0.push(std::mem::take(queue));
        }
    }
}

static MIPS: Mutex<Option<Mips>> = Mutex::new(None);

#[track_caller]
fn with_mips<R>(f: impl FnOnce(&mut Mips) -> R) -> R {
    static TRACE: OnceLock<bool> = OnceLock::new();
    let trace = *TRACE.get_or_init(|| std::env::var_os("LARP_MIP_LOCK_DETAIL").is_some_and(|v| v == "1"));
    if trace && larp_tracy::connected() {
        let at = std::panic::Location::caller();
        let wait = larp_tracy::zone!("mips: acquire handles lock");
        wait.text(format_args!("line={}", at.line()));
        let mut guard = MIPS.lock().unwrap_or_else(|e| e.into_inner());
        drop(wait);
        let held = larp_tracy::zone!("mips: hold handles lock");
        held.text(format_args!("line={}", at.line()));
        let mips = guard.get_or_insert_with(Mips::default);
        let result = f(mips);
        drop(held);
        unlock_mips(guard);
        return result;
    }
    let mut g = crate::lock_zoned!(MIPS, "lock wait: mips");
    let result = f(g.get_or_insert_with(Mips::default));
    unlock_mips(g);
    result
}

// Every producer of released records and retired textures tests
// release_outside_handles_lock(). Avoid building and dropping an empty
// record-sized tuple under this lock for every lookup or view.
#[inline]
fn unlock_mips(mut guard: std::sync::MutexGuard<'_, Option<Mips>>) {
    if !release_outside_handles_lock() {
        return;
    }
    let mips = guard.as_mut().unwrap();
    if mips.released.is_some() || !mips.store.retired.is_empty() || mips.store.retired_bytes != 0 {
        unlock_and_dispose(guard);
    }
}

#[inline(never)]
fn unlock_and_dispose(mut guard: std::sync::MutexGuard<'_, Option<Mips>>) {
    let released = guard.as_mut().unwrap().take_released();
    drop(guard);
    dispose_released(released);
}

impl Mips {
    fn take_released(&mut self) -> (Option<Record>, u64, Vec<Stored>) {
        (
            self.released.take(),
            std::mem::take(&mut self.store.retired_bytes),
            std::mem::take(&mut self.store.retired),
        )
    }
}

fn dispose_released((record, bytes, textures): (Option<Record>, u64, Vec<Stored>)) {
    if record.is_none() && textures.is_empty() {
        return;
    }
    let _zone = larp_tracy::zone!("mips: release records outside the handles lock",
        "record={} textures={} bytes={bytes}", record.is_some(), textures.len());
    drop(record);
    if !textures.is_empty() {
        crate::host::reap_now(bytes as usize, textures);
    }
}

fn release_outside_handles_lock() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MIP_RELEASE_OUTSIDE_LOCK").is_some_and(|value| value == "1"))
}

/// Buffers registered and not landed: with none, a request's destination
/// is title memory, with no look at the map ([`destination`]).
static BUFFERS: AtomicU64 = AtomicU64::new(0);
static READ_BUFFERS: Mutex<BTreeMap<usize, Buffer>> = Mutex::new(BTreeMap::new());

fn split_read_buffers() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MIP_SPLIT_READ_BUFFERS").is_none_or(|value| value == "1"))
}

fn prepare_detile_at_issue() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        split_read_buffers() && std::env::var_os("LARP_MIP_PLAN_AT_READ").is_some_and(|value| value == "1")
    })
}

fn remember_read(buffers: &mut BTreeMap<usize, Buffer>, buffer: Buffer) {
    buffers.insert(buffer.memory.at as usize, buffer);
    BUFFERS.fetch_add(1, Relaxed);
}

/// What a drain puts on the queue for the handles (`Host::texture_send`),
/// in the order queued.
pub(crate) enum Op {
    /// Detiled levels into a change's texture: per subresource, the
    /// footprint of its bytes in `buffer`.
    Upload {
        into: Arc<Hosted>,
        buffer: ID3D12Resource,
        copies: Vec<(u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
        lease: Option<Arc<UploadArenaLease>>,
    },
    /// Levels a change keeps, from the texture the handle showed into the
    /// change's: (source subresource, destination subresource).
    Copy { from: Arc<Hosted>, into: Arc<Hosted>, subresources: Vec<(u32, u32)> },
    /// `hosted` is the handle's texture from now on: the copies before
    /// this go ahead of the submission whose drain has it, and the slots
    /// showing the handle are made again after them.
    Shows { handle: u64, hosted: Arc<Hosted> },
}
// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Op {}

static OPS: Mutex<Vec<Op>> = Mutex::new(Vec::new());
/// Fast-path pending op count so `mips::take()` avoids locking `OPS` when empty.
static OPS_PENDING_LEN: AtomicUsize = AtomicUsize::new(0);

/// Lock-free kept-store shadow counters for `mips::submission()` (`snipe-ecl-spikes`).
static KEPT_COUNT: AtomicU64 = AtomicU64::new(0);
static KEPT_BYTES: AtomicU64 = AtomicU64::new(0);
static KEPT_LIMIT: AtomicU64 = AtomicU64::new(u64::MAX);
static LAST_TRIM_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);

fn queue(ops: impl IntoIterator<Item = Op>) {
    let mut ops = ops.into_iter().peekable();
    if ops.peek().is_none() {
        return;
    }
    let guard = OPS.lock().unwrap_or_else(|e| e.into_inner());
    append_ops(guard, ops);
}

/// Publish every append before releasing the queue lock. The registry
/// exchanges append under the same lock as their matching show operation.
fn append_ops(mut queue: std::sync::MutexGuard<'_, Vec<Op>>, ops: impl IntoIterator<Item = Op>) {
    queue.extend(ops);
    OPS_PENDING_LEN.store(queue.len(), Release);
}

/// What waits for the submission about to start, in order.
pub(crate) fn take() -> Vec<Op> {
    if crate::etw_submit_opt_enabled() && OPS_PENDING_LEN.load(Acquire) == 0 {
        return Vec::new();
    }
    let mut guard = OPS.lock().unwrap_or_else(|e| e.into_inner());
    let out = std::mem::take(&mut *guard);
    OPS_PENDING_LEN.store(0, Release);
    out
}

/// The record of `handle`, or the premise its use breaks: not of a
/// handle's shape or never handed out ([`UNKNOWN`]), released ([`STALE`]).
fn record(m: &mut Mips, handle: u64) -> Result<&mut Record, usize> {
    record_in(&mut m.slots, handle)
}

/// [`record`], in the handles' slots alone (beside the store).
fn record_in(slots: &mut [Slot], handle: u64) -> Result<&mut Record, usize> {
    let (index, generation) = parts(handle).ok_or(UNKNOWN)?;
    let slot = slots.get_mut(index as usize).ok_or(UNKNOWN)?;
    if generation == 0 {
        return Err(UNKNOWN);
    }
    if slot.generation != generation {
        return Err(STALE);
    }
    slot.record.as_mut().ok_or(STALE)
}

/// Opens a change of `r` to the levels from `first` on, bringing `new`:
/// with the store's texture of its name if it has one (no read), else a
/// texture of its own.
fn open_change(store: &mut Store, r: &mut Record, first: u32, new: (u32, u32), shape: Option<Arc<Shape>>) -> Change {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: open change"));
    let mut name = r.range.content.filter(|_| !r.range.cpu_read).map(|c| Name { path: c.path, index: c.index, first });
    let mut store_slot = None;
    let found = match (&shape, name) {
        (Some(shape), Some(target)) => store.find(target, &r.key, r.range.texinfo, &mut store_slot).or_else(|| {
            let (backing, hosted) = store.find_covering_subview(target, &r.key, shape, r.range.texinfo, &mut store_slot)?;
            name = Some(backing);
            Some((hosted, None))
        }),
        _ => None,
    };
    let mut reuse_shown = false;
    let (hosted, found, found_hashes) = match found {
        Some((hosted, hashes)) => (Some(hosted), true, hashes),
        None => {
            let subview = shape.as_deref().and_then(|shape| retained_mip_subview(r, first, shape));
            reuse_shown = subview.is_some();
            (subview.or_else(|| shape.as_deref().and_then(Hosted::for_handle)), reuse_shown, None)
        }
    };
    if shape.is_none() {
        premise(PLACE, || {
            format!(
                "the layout library knows no console layout of texinfo {:#x}'s description (class {:#x}): its levels \
                 are not uploaded",
                r.range.texinfo, r.range.class
            )
        });
    }
    let id = r.next_change;
    r.next_change += 1;
    r.target = first;
    let done = CompletedPieces::for_shape(shape.as_deref());
    Change {
        id,
        first,
        new,
        shape,
        hosted,
        open: 0,
        read_plan: None,
        issued: false,
        done,
        name,
        store_slot,
        found,
        reuse_shown,
        found_hashes,
        hashes: Hashes::new(),
    }
}

fn retained_mip_subview(r: &Record, first: u32, shape: &Shape) -> Option<Arc<Hosted>> {
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("LARP_MIP_GROW_RETAINED_SUBVIEWS").is_none_or(|value| value == "1"))
        || r.range.cpu_read || !r.shown_whole || !r.changes.is_empty() || kept_check()
    {
        return None;
    }
    let owner = r.shown_name?;
    let (previous, old_shape, old) = r.shown.as_ref()?;
    // The store indexed the complete immutable chain at owner.first. A
    // prior shrink can leave it resident with a narrower view.
    if first < owner.first || first >= *previous {
        return None;
    }
    Hosted::for_mip_subview(shape, old_shape, old)
}

/// A handle for `range`, with a host texture of its levels being filled: the
/// change is open until [`issued`]. Never 0.
pub fn hand_out(range: &Range) -> u64 {
    new_handle(range, false).0
}

/// Whole-to-whole transitions have no intervening texture creation or slot
/// transfer. On a store hit, publish the new handle and its view together.
/// The caller must still issue a normal read when the second result is false.
pub fn hand_out_whole(range: &Range) -> (u64, bool) {
    static ON: OnceLock<bool> = OnceLock::new();
    let immediate = range.kind == Kind::Whole && !range.cpu_read && !kept_check()
        && *ON.get_or_init(|| std::env::var_os("LARP_MIP_PUBLISH_WHOLE").is_none_or(|v| v == "1"));
    new_handle(range, immediate)
}

fn new_handle(range: &Range, immediate: bool) -> (u64, bool) {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: new handle"));
    add(if range.kind == Kind::Whole { HANDED_WHOLE } else { HANDED_IN_PLACE }, 1);
    let key = crate::resource::placed_desc_key(&range.desc);
    if range.content.is_none() && !range.cpu_read {
        let texinfo = range.texinfo;
        premise(KEPT_UNNAMED, || format!("texinfo {texinfo:#x} handed out with no name: its textures are not kept"));
    }
    let mut record = Record {
        range: *range,
        key,
        shown: None,
        shown_name: None,
        shown_slot: None,
        shown_whole: false,
        shown_hashes: None,
        target: range.first,
        initial: None,
        changes: VecDeque::new(),
        next_change: 0,
        cpu_slices: BTreeMap::new(),
        cpu_image: None,
        loaded: None,
    };
    // A shape at any first level holds the full console layout.
    let shape = crate::texevents::handle_shape(&key, range.first);
    let mips = shape.as_ref().map_or(0, |s| s.layout().desc.mips);
    let (handle, ready) = with_mips(|m| {
        let first = range.first;
        let change = open_change(&mut m.store, &mut record, first, (first, mips.max(first)), shape);
        static INLINE: OnceLock<bool> = OnceLock::new();
        let deferred = !immediate && change.found && !kept_check()
            && *INLINE.get_or_init(|| std::env::var_os("LARP_MIP_INLINE_INITIAL").is_some_and(|v| v == "1"));
        if !change.found || (!immediate && !deferred) {
            m.spare_changes.reuse(&mut record.changes);
            record.changes.push_back(change);
            return (insert(m, record), None);
        }
        // The first change has no previous shown texture to release and no
        // reads in flight. Move its store hold to shown before insert, so an
        // exhausted handle pool also releases the hold via let_go.
        let shape = change.shape.expect("store hit requires the target shape");
        let hosted = change.hosted.expect("store hit requires a backing texture");
        record.shown_name = change.name;
        record.shown_slot = change.store_slot;
        record.shown_hashes = change.found_hashes;
        if deferred {
            record.initial = Some((shape, hosted));
            return (insert(m, record), None);
        }
        record.shown = Some((first, shape.clone(), hosted.clone()));
        record.shown_whole = true;
        let handle = insert(m, record);
        if handle == HANDLE {
            return (handle, None);
        }
        let _zone = larp_tracy::zone!("mips: publish resident whole range");
        publish_ops(handle, key, first, shape, hosted.clone(), Vec::new());
        (handle, Some(hosted))
    });
    if let Some(hosted) = ready {
        if mips_send_opt_enabled() && hosted.made().is_none() {
            let _ = hosted.texture(crate::texevents::Maker::Thread);
        }
        (handle, true)
    } else {
        (handle, false)
    }
}

/// Lock-free loaded-handle tag table (`LARP_MIPS_SEND_OPT=1`): stores the full
/// `handle` (index + generation) when `slots[index]` holds a live loaded handle,
/// or `0` otherwise. Eliminates `MIPS` mutex contention in `is_loaded()`.
const LOADED_TAGS_CAP: usize = 65_536;
static LOADED_TAGS: [AtomicU64; LOADED_TAGS_CAP] = [const { AtomicU64::new(0) }; LOADED_TAGS_CAP];

#[inline]
const fn mips_send_opt_enabled() -> bool {
    true
}

fn skip_nonloaded_sent() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MIP_SENT_LOADED_ONLY").is_some_and(|v| v == "1"))
}

/// In-range tags are published before the handle's first Shows is queued,
/// and cleared when the record is freed. IDs outside the tagged range use
/// the existing locked validation.
fn may_mark_loaded_sent(handle: u64) -> bool {
    parts(handle).is_some_and(|(index, generation)| {
        generation != 0 && LOADED_TAGS.get(index as usize).is_none_or(|tag| tag.load(Acquire) == handle)
    })
}

/// `record` under a handle of its own: [`HANDLE`] (no record's) when every
/// index is in use.
fn insert(m: &mut Mips, record: Record) -> u64 {
    let index = match m.free.pop_front() {
        Some(i) => i,
        None if m.slots.len() < 1 << INDEX_BITS => {
            m.slots.push(Slot { generation: 1, record: None });
            m.slots.len() as u32 - 1
        }
        None => {
            premise(UNKNOWN, || "every handle index is in use: a handle of no record is handed out".into());
            let_go(&mut m.store, &record);
            if release_outside_handles_lock() {
                m.released = Some(record);
            }
            return HANDLE;
        }
    };
    let is_loaded_rec = record.loaded.is_some();
    let slot = &mut m.slots[index as usize];
    let handle = handle_of(index, slot.generation);
    if skip_reads_tags_enabled() {
        publish_skip_reads(handle, &record);
    }
    if pending_read_tags_enabled() {
        publish_pending_reads(handle, &record);
    }
    if view_state_enabled() {
        if first_view_enabled() && !is_loaded_rec && (index as usize) < LOADED_TAGS_CAP {
            remember_view_key(index, handle, record.key);
        }
        publish_view_state(handle, &record);
    }
    slot.record = Some(record);
    if (index as usize) < LOADED_TAGS_CAP {
        LOADED_TAGS[index as usize].store(if is_loaded_rec { handle } else { 0 }, Release);
    }
    handle
}

/// The record of a mip handle, or the premise its use breaks ([`record`]'s,
/// or [`OTHER_KIND`] for a loaded handle).
fn mip_record(m: &mut Mips, handle: u64) -> Result<&mut Record, usize> {
    record(m, handle).and_then(|r| if r.loaded.is_some() { Err(OTHER_KIND) } else { Ok(r) })
}

/// Invalidate the full handle while excluding completion and publication.
/// The caller returns its index only after removing the registry entry.
fn invalidate_record(m: &mut Mips, handle: u64) -> Option<u32> {
    let (index, _) = parts(handle)?;
    let slot = m.slots.get_mut(index as usize)?;
    if (index as usize) < LOADED_TAGS_CAP {
        LOADED_TAGS[index as usize].store(0, Release);
        if skip_reads_tags_enabled() {
            SKIP_READS[index as usize].store(0, Release);
        }
        if pending_read_tags_enabled() {
            READ_STATUS[index as usize].store(0, Release);
        }
        if view_state_enabled() {
            VIEW_STATE[index as usize].store(0, Release);
        }
    }
    if let Some(r) = slot.record.as_mut() {
        m.spare_changes.save(&mut r.changes);
    }
    if slot.generation == u16::MAX && first_view_enabled() {
        // Invalidate other recorders' cached keys before a handle can repeat.
        VIEW_EPOCH.fetch_add(1, Release);
    }
    slot.generation = slot.generation.wrapping_add(1).max(1);
    Some(index)
}

fn detach_record(m: &mut Mips, handle: u64) -> Option<(u32, Option<Record>)> {
    let index = invalidate_record(m, handle)?;
    Some((index, m.slots[index as usize].record.take()))
}

fn free(m: &mut Mips, handle: u64) {
    let Some((index, record)) = detach_record(m, handle) else { return };
    if release_outside_handles_lock() {
        m.released = record;
    } else {
        drop(record);
    }
    release_registry_entry(handle);
    m.free.push_back(index);
}

fn release_registry_entry(handle: u64) {
    let _zone = larp_tracy::zone!("mips: invalidate registry entry and descriptors");
    crate::texevents::handle_released(handle);
}

/// The in-place handle's level set becomes the levels from `first` on
/// (fewer than it holds: a growth, whose new levels' reads follow; more: a
/// drop, with no read). The change is open until [`issued`]; the handle
/// shows its levels as before until the change is complete. A change may be
/// opened while an earlier one of the handle still waits for its reads: they
/// complete in the order they were opened.
pub fn set_levels(handle: u64, first: u32) {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: set levels"));
    static AHEAD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let ahead = *AHEAD.get_or_init(|| std::env::var_os("LARP_MIP_SHRINK_AHEAD").is_some_and(|v| v == "1"));
    let texture = with_mips(|m| {
        if let Err(kind) = mip_record(m, handle).map(|_| ()) {
            premise(kind, || format!("set_levels({handle:#x}, {first})"));
            return None;
        }
        let r = record_in(&mut m.slots, handle).ok()?;
        r.expand_initial();
        let before = r.target;
        add(if first < before { GROWN } else { SHRUNK }, 1);
        let shape = crate::texevents::handle_shape(&r.key, first);
        let change = open_change(&mut m.store, r, first, (first, before.max(first)), shape);
        m.spare_changes.reuse(&mut r.changes);
        r.changes.push_back(change);
        if view_state_enabled() {
            publish_view_state(handle, r);
        }
        if skip_reads_tags_enabled() {
            publish_skip_reads(handle, r);
        }
        if ahead && first >= before {
            // Read-free changes never visit read_into, where the normal
            // maker request comes from. Keep the same destination and ops.
            return r.changes.back().filter(|change| !change.found)?.hosted.clone();
        }
        None
    });
    if let Some(texture) = texture {
        crate::texevents::make_ahead(&texture);
    }
}

/// Whether the front end makes the storage reads of the handle's open
/// change: not for one whose texture was found in the store (but with
/// [`kept_check`], which reads it to compare). A handle not known reads, as
/// before ([`read_into`] counts it).
pub fn wants_reads(handle: u64) -> bool {
    if let Some(skip) = skip_reads_tag(handle) {
        return !skip;
    }
    with_mips(|m| match mip_record(m, handle) {
        Ok(r) => kept_check() || !r.skips_reads(),
        Err(_) => true,
    })
}

/// Only a live, unissued change answered by the kept texture store can
/// skip its reads. Publish the full handle, including its generation.
static SKIP_READS: [AtomicU64; LOADED_TAGS_CAP] =
    [const { AtomicU64::new(0) }; LOADED_TAGS_CAP];

fn skip_reads_tags_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MIP_SKIP_READS_TAGS").is_some_and(|value| value == "1"))
}

fn skip_reads_tag(handle: u64) -> Option<bool> {
    if !skip_reads_tags_enabled() {
        return None;
    }
    let (index, generation) = parts(handle)?;
    (generation != 0).then_some(())?;
    Some(SKIP_READS.get(index as usize)?.load(Acquire) == handle)
}

fn publish_skip_reads(handle: u64, record: &Record) {
    let Some((index, _)) = parts(handle) else { return };
    if let Some(tag) = SKIP_READS.get(index as usize) {
        let skip = record.loaded.is_none()
            && !kept_check()
            && record.skips_reads();
        tag.store(if skip { handle } else { 0 }, Release);
    }
}

// The title polls this during residency processing, often with no open
// reads. Each mutation is published under the same lock as its record.
const READS_PENDING: u64 = 1 << 63;
static READ_STATUS: [AtomicU64; LOADED_TAGS_CAP] =
    [const { AtomicU64::new(0) }; LOADED_TAGS_CAP];

fn pending_read_tags_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MIP_PENDING_READ_TAGS").is_some_and(|value| value == "1"))
}

fn publish_pending_reads(handle: u64, record: &Record) {
    if let Some((index, _)) = parts(handle)
        && let Some(tag) = READ_STATUS.get(index as usize)
    {
        let value = if record.loaded.is_some() {
            0
        } else if record.changes.iter().any(|change| change.open > 0) {
            handle | READS_PENDING
        } else {
            handle
        };
        tag.store(value, Release);
    }
}

/// The front end made no read of `len` bytes for a change answered from
/// the store (counted).
pub fn not_read(len: u64) {
    add(READS_SAVED, 1);
    add(READ_BYTES_SAVED, len);
}

/// The destination of one read of the handle's open change: real memory of
/// `len` bytes, for the bytes the title's memory held from `offset` (from
/// the value of the memory field) on. The title's read is issued with this
/// address; the bytes that land in it are this module's. Never null: for a
/// handle not known, or with no open change, the bytes are dropped when they
/// have landed (counted, said once).
pub fn read_into(handle: u64, offset: u64, len: u64) -> *mut u8 {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: read into"));
    if len == 0 {
        return std::ptr::NonNull::<u8>::dangling().as_ptr();
    }
    add(READS, 1);
    add(READ_BYTES, len);
    // Made (zeroed) before the lock: no other thread waits on the zeroing.
    let memory = Memory::zeroed(len as usize);
    let at = memory.at;
    let split = split_read_buffers();
    // The change's texture, made by a maker thread while the read is on its
    // way (`crate::texevents::make_ahead`).
    let mut ahead = None;
    let independent = with_mips(|m| {
        let mut purpose = None;
        let change = match mip_record(m, handle) {
            Err(kind) => {
                premise(kind, || format!("read_into({handle:#x}, {offset:#x}, {len:#x})"));
                None
            }
            Ok(r) => {
                if offset.saturating_add(len) > r.range.size {
                    let size = r.range.size;
                    premise(PLACE, || {
                        format!("a read {offset:#x}+{len:#x} of handle {handle:#x} runs past its range of {size:#x} bytes")
                    });
                }
                let (key, kind, shifted, cpu) = (r.key, r.range.kind, r.range.shifted, r.range.cpu_read);
                r.expand_initial();
                match r.changes.back_mut().filter(|c| !c.issued) {
                    // A change answered from the store: read only for the
                    // check, which the change does not wait for.
                    Some(c) if c.found => {
                        if let (true, Some(name), Some(shape), Some(hosted)) =
                            (kept_check(), c.name, c.shape.clone(), c.hosted.clone())
                        {
                            purpose = Some(ReadPurpose::Check(Box::new(Check {
                                name,
                                key,
                                kind,
                                shifted,
                                first: c.first,
                                new: c.new,
                                shape,
                                hosted,
                                expected: c.found_hashes.clone(),
                            })));
                        } else {
                            premise(KEPT_READ, || {
                                format!("read_into({handle:#x}, {offset:#x}, {len:#x}) of a change answered from the store")
                            });
                        }
                        None
                    }
                    Some(c) => {
                        let first_read = c.open == 0;
                        c.open += 1;
                        ahead = c.hosted.clone().filter(|h| h.made().is_none());
                        let id = c.id;
                        if prepare_detile_at_issue()
                            && let (Some(shape), Some(hosted)) = (&c.shape, &c.hosted)
                        {
                            let plan = c.read_plan.get_or_insert_with(|| Arc::new(ReadPlan {
                                id,
                                shape: shape.clone(),
                                hosted: hosted.clone(),
                                new: c.new,
                                cpu,
                                origin: (kind, shifted),
                                shifted: (shifted && c.first > 0).then_some((key, c.first)),
                            }));
                            purpose = Some(ReadPurpose::Detile(Arc::downgrade(plan)));
                        }
                        if first_read && pending_read_tags_enabled() {
                            publish_pending_reads(handle, r);
                        }
                        Some(id)
                    }
                    None => {
                        premise(NO_CHANGE, || format!("read_into({handle:#x}, {offset:#x}, {len:#x}) with no change open"));
                        None
                    }
                }
            }
        };
        let buffer = Buffer { handle, change, offset, memory, landed: BTreeMap::new(), covered: 0, failed: false, purpose };
        if split {
            return Some(buffer);
        }
        remember_read(&mut m.buffers, buffer);
        None
    });
    if let Some(buffer) = independent {
        let mut buffers = crate::lock_zoned!(READ_BUFFERS, "lock wait: mip read buffers");
        remember_read(&mut buffers, buffer);
    }
    if let Some(hosted) = ahead {
        crate::texevents::make_ahead(&hosted);
    }
    at
}

/// Every read of the handle's open change has been asked for
/// ([`read_into`]): the change is complete when they have all landed, at
/// once if there is none.
pub fn issued(handle: u64) {
    issue(handle, false);
}

/// Issue a read-free change while proving that it is still the open change.
/// Returns false without changing the record when storage must be requested.
pub fn issue_kept(handle: u64) -> bool {
    if kept_check() || skip_reads_tag(handle) == Some(false) {
        return false;
    }
    issue(handle, true)
}

fn issue(handle: u64, kept_only: bool) -> bool {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: issue"));
    let shown = with_mips(|m| {
        if let Err(kind) = mip_record(m, handle).map(|_| ()) {
            if !kept_only {
                premise(kind, || format!("issued({handle:#x})"));
            }
            return None;
        }
        let Ok(r) = record_in(&mut m.slots, handle) else { return None };
        if let Some((shape, hosted)) = r.initial.take() {
            let first = r.range.first;
            debug_assert!(r.changes.is_empty() && r.shown.is_none() && r.shown_name.is_some());
            publish_ops(handle, r.key, first, shape.clone(), hosted.clone(), Vec::new());
            r.shown = Some((first, shape, hosted.clone()));
            r.shown_whole = true;
            // VIEW_STATE is unchanged: no older shown view and no
            // pending change can trigger early swap-in before or after.
            if skip_reads_tags_enabled() {
                publish_skip_reads(handle, r);
            }
            return Some(Some(hosted));
        }
        if kept_only && !r.changes.back().is_some_and(|c| !c.issued && c.found && c.open == 0) {
            return None;
        }
        match r.changes.iter_mut().rev().find(|c| !c.issued) {
            Some(c) => c.issued = true,
            _ => {
                if !kept_only {
                    premise(NO_CHANGE, || format!("issued({handle:#x}) with no change open"));
                }
                return None;
            }
        }
        advance(&mut m.store, handle, r);
        if skip_reads_tags_enabled() {
            publish_skip_reads(handle, r);
        }
        Some(r.shown.as_ref().map(|(_, _, h)| h.clone()))
    });
    let Some(shown) = shown else { return false };
    if mips_send_opt_enabled()
        && let Some(hosted) = shown
        && hosted.made().is_none()
    {
        let _ = hosted.texture(crate::texevents::Maker::Thread);
    }
    true
}

/// Whether a read into the handle is still to land (the title's question
/// before it releases or drops: `tex_mip_release_ready_q`,
/// `tex_mip_drop_ready_q` are true when this is false).
pub fn reads_pending(handle: u64) -> bool {
    if pending_read_tags_enabled() && let Some((index, generation)) = parts(handle)
        && generation != 0 && let Some(tag) = READ_STATUS.get(index as usize)
    {
        let tag = tag.load(Acquire);
        if tag & !READS_PENDING == handle {
            return tag & READS_PENDING != 0;
        }
    }
    with_mips(|m| match mip_record(m, handle) {
        Ok(r) => r.changes.iter().any(|c| c.open > 0),
        Err(kind) => {
            premise(kind, || format!("reads_pending({handle:#x})"));
            false
        }
    })
}

/// The handle is the title's no longer. Its texture is freed when no
/// submission in flight can read it and no slot shows it.
pub fn release(handle: u64) {
    release_record(handle);
}

/// Release a title mip handle and return the exact size used to create it.
/// The caller can keep smaller whole ranges accounted without its own map.
pub fn release_size(handle: u64) -> Option<u32> {
    release_record(handle).and_then(|size| u32::try_from(size).ok())
}

fn release_record(handle: u64) -> Option<u64> {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: release record"));
    static OUTSIDE_LOCK: OnceLock<bool> = OnceLock::new();
    let outside_lock = *OUTSIDE_LOCK.get_or_init(|| {
        std::env::var_os("LARP_MIP_RELEASE_REGISTRY_OUTSIDE_LOCK").is_some_and(|value| value == "1")
    });
    // A Record includes the full range, name, residency and pending
    // changes. Keep it in the slot until drop when both the owner and
    // registry are released under the same lock. Never let a stale or
    // loaded handle retire the current occupant.
    static IN_PLACE: OnceLock<bool> = OnceLock::new();
    if !outside_lock && !release_outside_handles_lock()
        && *IN_PLACE.get_or_init(|| std::env::var_os("LARP_MIP_RETIRE_IN_PLACE").is_some_and(|v| v == "1"))
    {
        return with_mips(|m| {
            let size = release_usage(m, handle)?;
            let index = invalidate_record(m, handle)?;
            m.slots[index as usize].record = None;
            release_registry_entry(handle);
            m.free.push_back(index);
            Some(size)
        });
    }
    release_movable(handle, outside_lock)
}

fn release_usage(m: &mut Mips, handle: u64) -> Option<u64> {
    let r = match record_in(&mut m.slots, handle).and_then(|r| {
        if r.loaded.is_some() { Err(OTHER_KIND) } else { Ok(r) }
    }) {
        Ok(r) => r,
        Err(kind) => {
            premise(kind, || format!("release({handle:#x})"));
            return None;
        }
    };
    if r.changes.iter().any(|c| c.open > 0) {
        premise(UNLANDED, || format!("handle {handle:#x} released with reads still to land (dropped as they land)"));
    }
    add(RELEASED, 1);
    let_go(&mut m.store, r);
    Some(r.range.size)
}

#[inline(never)]
fn release_movable(handle: u64, outside_lock: bool) -> Option<u64> {
    let (size, detached) = with_mips(|m| {
        let size = release_usage(m, handle)?;
        let detached = if outside_lock {
            detach_record(m, handle)
        } else {
            free(m, handle);
            None
        };
        Some((size, detached))
    })?;
    if let Some((index, record)) = detached {
        // Storage completions now see a dead handle. Keep the record alive
        // through descriptor invalidation, and return the slot only when
        // nothing in the texture registry can still refer to this handle.
        release_registry_entry(handle);
        with_mips(|m| m.free.push_back(index));
        drop(record);
    }
    Some(size)
}

/// The store's textures `r` uses (its found changes', the one it shows) are
/// let go: those no other user holds are kept ([`Store::release`]).
fn let_go(store: &mut Store, r: &Record) {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: let go"));
    for c in r.changes.iter().filter(|c| c.found && !c.reuse_shown) {
        if let (Some(name), Some(hosted)) = (c.name, &c.hosted) {
            store.release(name, hosted, c.store_slot);
        }
    }
    if let (Some(name), Some((_, hosted))) = (r.shown_name, &r.initial) {
        store.release(name, hosted, r.shown_slot);
    } else if let (Some(name), Some((_, _, hosted))) = (r.shown_name, &r.shown) {
        store.release(name, hosted, r.shown_slot);
    }
}

/// The title's view write for a texture whose memory field is a handle: the
/// arguments of the console's device method 0x230 as the title's view writer
/// built them (`resource` the texture's description, `desc` the view's, with
/// the handle where the address was: words 10 and 11), and the slot. The
/// slot is made at the next submission after the texture's copies; a handle
/// with no texture yet, or not known, gets a null slot.
///
/// # Safety
/// `resource` and `desc` are readable for the call; `slot` is a descriptor
/// slot the title owns, or 0.
pub unsafe extern "system" fn view(resource: *const [u32; 14], desc: *const [u32; 16], slot: u64) {
    if resource.is_null() || desc.is_null() {
        premise(UNKNOWN, || "a view of a handle with no description".into());
        return;
    }
    // SAFETY: the caller's descriptions.
    let (resource, desc) = unsafe { (resource.read_unaligned(), desc.read_unaligned()) };
    view_of(&resource, &desc, slot, false);
}

/// [`view`], also for device method 0x230 called with a handle
/// (`via_device`: a view writer the front end does not replace; counted).
pub(crate) fn view_of(resource: &[u32; 14], desc: &[u32; 16], slot: u64, via_device: bool) {
    let _mip_time = larp_tracy::mip_timing().then(|| larp_tracy::zone!("phase 64: view of"));
    let _zone = larp_tracy::zone_fine!("mips: a view of a handle");
    let handle = u64::from(desc[10]) | u64::from(desc[11]) << 32;
    add(if via_device { VIEWS_DEVICE } else { VIEWS }, 1);
    let first = crate::resource::first_mip(desc);
    if !view_state_enabled() || !view_matches_snapshot(handle, resource, first) {
        check_view(handle, resource, slot, first);
    }
    if slot != 0 {
        crate::descriptor::write_mip_view(slot, View::Placed(false, *resource, *desc));
    }
}

// Store the minimum level for which a new view cannot warn about an early
// swap-in. The handle and level are published together, while a tiny
// recorder-local cache retains the exact descriptor key checked under lock.
const VIEW_FIRST_SHIFT: u32 = RECORD_BITS;
const VIEW_FIRST_MASK: u64 = 15;
static VIEW_STATE: [AtomicU64; LOADED_TAGS_CAP] = [const { AtomicU64::new(0) }; LOADED_TAGS_CAP];
const VIEW_KEYS: usize = 256;
thread_local! {
    static VIEW_KEYS_LOCAL: std::cell::RefCell<[(u64, [u32; 14]); VIEW_KEYS]> =
        const { std::cell::RefCell::new([(0, [0; 14]); VIEW_KEYS]) };
}

// The title thread normally creates and writes the first view of a
// handle. Seed its exact-key cache during insert, under the same lock as
// VIEW_STATE publication. Another recorder still takes the checked path.
static VIEW_EPOCH: AtomicU64 = AtomicU64::new(1);
thread_local! {
    static KEY_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn first_view_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_MIP_FIRST_VIEW").is_some_and(|v| v == "1"))
}

fn remember_view_key(index: u32, handle: u64, key: [u32; 14]) {
    VIEW_KEYS_LOCAL.with_borrow_mut(|keys| {
        if first_view_enabled() {
            let epoch = VIEW_EPOCH.load(Acquire);
            if KEY_EPOCH.replace(epoch) != epoch {
                keys.fill((0, [0; 14]));
            }
        }
        keys[index as usize & (VIEW_KEYS - 1)] = (handle, key);
    });
}

fn view_state_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| first_view_enabled() || std::env::var_os("LARP_MIP_VIEW_STATE").is_some_and(|value| value == "1"))
}

fn publish_view_state(handle: u64, r: &Record) {
    let Some((index, _)) = parts(handle) else { return };
    let Some(snapshot) = VIEW_STATE.get(index as usize) else { return };
    let safe_first = r.shown.as_ref().map_or(0, |(shown, ..)| {
        let pending_first = r.changes.iter().map(|change| change.first).min().unwrap_or(u32::MAX);
        if pending_first < *shown { *shown } else { 0 }
    });
    let value = if safe_first <= 15 {
        handle | (u64::from(safe_first) << VIEW_FIRST_SHIFT)
    } else {
        0
    };
    snapshot.store(value, Release);
}

fn view_matches_snapshot(handle: u64, resource: &[u32; 14], first: u32) -> bool {
    let Some((index, _)) = parts(handle) else { return false };
    let Some(snapshot) = VIEW_STATE.get(index as usize) else { return false };
    let snapshot = snapshot.load(Acquire);
    let safe_first = (snapshot >> VIEW_FIRST_SHIFT) & VIEW_FIRST_MASK;
    if snapshot & (HANDLE | RECORD_MASK) != handle || u64::from(first) < safe_first {
        return false;
    }
    if first_view_enabled() && KEY_EPOCH.get() != VIEW_EPOCH.load(Acquire) {
        return false;
    }
    let key = crate::resource::placed_desc_key(resource);
    VIEW_KEYS_LOCAL.with_borrow(|keys| keys[index as usize & (VIEW_KEYS - 1)] == (handle, key))
}

fn check_view(handle: u64, resource: &[u32; 14], slot: u64, first: u32) {
    with_mips(|m| match record(m, handle) {
        Err(kind) => premise(kind, || format!("a view of {handle:#x} at slot {slot:#x}")),
        Ok(r) => {
            if crate::resource::placed_desc_key(resource) != r.key {
                let (texinfo, class) = (r.range.texinfo, r.range.class);
                premise(OTHER_DESC, || {
                    format!(
                        "a view of handle {handle:#x} (texinfo {texinfo:#x}, class {class:#x}) with description \
                         {resource:x?}, not the handle's {:x?}",
                        r.key
                    )
                });
            } else if view_state_enabled() && let Some((index, _)) = parts(handle) {
                remember_view_key(index, handle, r.key);
            }
            // Levels below those shown that a change still on its way
            // brings: the title swapped them in before their reads landed.
            if let Some((shown, ..)) = r.shown
                && first < shown
                && r.changes.iter().any(|c| c.first <= first)
            {
                premise(UNLANDED, || {
                    format!("a view of handle {handle:#x} from level {first}, whose reads have not all landed (shown from {shown})")
                });
            }
        }
    });
}


/// Where a storage request's destination `[at, at + len)` lies.
pub enum Destination {
    /// In title memory (none of this module's).
    Title,
    /// Inside a transient buffer ([`read_into`]): written there, in the
    /// memory the hold keeps until the request has ended ([`landed`]).
    Buffer(Hold),
    /// At a handle, or partly inside a buffer: no memory to write (counted,
    /// said once).
    Refused,
}

/// Where the storage queue writes a request's bytes, asked when the request
/// is enqueued and kept with it to its end (`larp_hle` dstorage
/// `enqueue_request`, `into_destination`, [`landed`]): from then on the
/// request names the memory, so a buffer's memory is held from then on.
pub fn destination(at: usize, len: usize) -> Destination {
    if is_handle(at as u64) {
        premise(OUTSIDE, || format!("a read names {at:#x}+{len:#x}: a handle, as its destination"));
        return Destination::Refused;
    }
    if BUFFERS.load(Relaxed) == 0 {
        return Destination::Title;
    }
    let end = at.saturating_add(len);
    let find = |buffers: &BTreeMap<usize, Buffer>| {
        let before = buffers.range(..=at).next_back().filter(|&(&a, b)| a + b.memory.len > at);
        let after = buffers.range(at..end).next().filter(|&(&a, _)| a > at);
        match (before, after) {
            (Some((&a, b)), None) if end <= a + b.memory.len => {
                Some(Destination::Buffer(Hold { memory: b.memory.clone(), from: at - a, len }))
            }
            (None, None) => Some(Destination::Title),
            _ => None,
        }
    };
    let found = if split_read_buffers() {
        let buffers = crate::lock_zoned!(READ_BUFFERS, "lock wait: mip read buffers");
        find(&buffers)
    } else {
        with_mips(|m| find(&m.buffers))
    };
    found.unwrap_or_else(|| {
        premise(OUTSIDE, || format!("a read into {at:#x}+{len:#x} runs past a mip handle's buffer"));
        Destination::Refused
    })
}

/// Adds `[from, to)` to `landed` (a buffer's pieces landed: disjoint ranges,
/// start to end), joined with those it meets or touches: the bytes it adds
/// to those covered, and whether it meets bytes already landed.
fn cover(landed: &mut BTreeMap<usize, usize>, from: usize, to: usize) -> (usize, bool) {
    let joined: Vec<(usize, usize)> =
        landed.range(..=to).rev().take_while(|&(_, &end)| end >= from).map(|(&s, &e)| (s, e)).collect();
    let (mut start, mut end, mut before, mut twice) = (from, to, 0, false);
    for (s, e) in joined {
        landed.remove(&s);
        twice |= s < to && e > from;
        before += e - s;
        start = start.min(s);
        end = end.max(e);
    }
    landed.insert(start, end);
    (end - start - before, twice)
}

/// A storage request into `into` ended, `ok` or failed (`larp_hle`
/// dstorage, on the worker, before the status entry after it is written).
/// If that lies in a transient buffer, the bytes it names are landed; the
/// buffer whose every byte has then landed is detiled here and its uploads
/// queued, and the changes this completes are completed here. The request's
/// hold on the buffer's memory goes at the end.
pub fn landed(into: Destination, ok: bool) {
    let Destination::Buffer(hold) = into else { return };
    if hold.len == 0 {
        return;
    }
    // The buffer, once all its bytes have landed, with what its change
    // needs for the detiling (or, a read for the check, the found texture).
    enum Work {
        Change { id: u64, shape: Arc<Shape>, hosted: Arc<Hosted>, new: (u32, u32), cpu: bool, image: Image, origin: (Kind, bool) },
        Check(Box<Check>, Image),
    }
    // Capture the inputs under the handles' lock. Build the console layout
    // after releasing it so other requests can land while that work runs.
    static LAYOUT_OUTSIDE_LOCK: OnceLock<bool> = OnceLock::new();
    let layout_outside_lock = *LAYOUT_OUTSIDE_LOCK.get_or_init(|| {
        let on = std::env::var_os("LARP_MIP_LANDED_LAYOUT_OUTSIDE_LOCK").is_some_and(|v| v == "1");
        tracing::info!(on, "mips: build completed-read layout outside the handles lock");
        on
    });
    enum LayoutInput {
        Ready(Option<larp_formats::texture::Layout>),
        Deferred([u32; 14]),
    }
    type Image = Option<(LayoutInput, u32)>;
    let image_for = |key: &[u32; 14], first| {
        let layout = if layout_outside_lock {
            LayoutInput::Deferred(*key)
        } else {
            LayoutInput::Ready(shifted_layout(key, first))
        };
        (layout, first)
    };
    let account = |buffers: &mut BTreeMap<usize, Buffer>| {
        // The hold keeps the memory, so no other buffer starts at its
        // address: the entry there, if any, is the hold's buffer. None: every
        // byte of it had landed before, all this request's among them.
        let start = hold.memory.at as usize;
        let (from, len) = (hold.from, hold.len);
        let Some(b) = buffers.get_mut(&start) else {
            premise(OUTSIDE, || {
                format!("a request of {len:#x} bytes at {from:#x} of a buffer at {start:#x} landed after all its bytes had")
            });
            return None;
        };
        let size = b.memory.len;
        if from + len > size {
            // (Not by `destination`, which refuses it: its bytes are not
            // counted.)
            let handle = b.handle;
            premise(OUTSIDE, || {
                format!("a request of {len:#x} bytes at {from:#x} of handle {handle:#x}'s buffer of {size:#x} runs past it")
            });
            return None;
        }
        let (added, twice) = {
            let _zone = larp_tracy::zone!("mips: merge completed read range");
            if split_read_buffers() && b.covered == 0 && len == size {
                (size, false)
            } else {
                cover(&mut b.landed, from, from + len)
            }
        };
        b.covered += added;
        b.failed |= !ok;
        if twice {
            let handle = b.handle;
            premise(OUTSIDE, || {
                format!(
                    "a request of {len:#x} bytes at {from:#x} of handle {handle:#x}'s buffer of {size:#x} brings bytes \
                     that had landed (requests that overlap): counted once"
                )
            });
        }
        if b.covered < size {
            return None;
        }
        let b = buffers.remove(&start)?;
        BUFFERS.fetch_sub(1, Relaxed);
        Some(b)
    };
    let complete_read = |m: &mut Mips, mut b: Buffer| {
        let handle = b.handle;
        if b.failed {
            premise(UNLANDED, || format!("a read into handle {handle:#x}'s buffer failed: its levels are not uploaded"));
        }
        // A read for the check alone: compared whether the handle lives or
        // not, with no change to wait for it.
        if let Some(ReadPurpose::Check(check)) = b.purpose.take() {
            if b.failed {
                return None;
            }
            let image = (check.shifted && check.first > 0).then(|| image_for(&check.key, check.first));
            return Some((b, Work::Check(check, image)));
        }
        let Ok(r) = record_in(&mut m.slots, handle) else { return None };
        let id = b.change?;
        let cpu = r.range.cpu_read;
        let origin = (r.range.kind, r.range.shifted);
        let c = r.changes.iter_mut().find(|c| c.id == id)?;
        if let (Some(shape), Some(hosted), false) = (c.shape.clone(), c.hosted.clone(), b.failed) {
            let image = (r.range.shifted && c.first > 0).then(|| image_for(&r.key, c.first));
            return Some((b, Work::Change { id, shape, hosted, new: c.new, cpu, image, origin }));
        }
        // (Nothing to detile: the change goes on without it.)
        c.open -= 1;
        if pending_read_tags_enabled() && c.open == 0 {
            publish_pending_reads(handle, r);
        }
        advance(&mut m.store, handle, r);
        None
    };
    let complete = if split_read_buffers() {
        let b = {
            let mut buffers = crate::lock_zoned!(READ_BUFFERS, "lock wait: mip read buffers");
            account(&mut buffers)
        };
        // Keep the buffer alive without holding its map during texture work.
        // The change's open count pins it until detiling is done.
        b.and_then(|b| {
            if !b.failed && let Some(ReadPurpose::Detile(plan)) = &b.purpose {
                // An open buffer keeps the change pending. A released
                // change can expire without retaining an allocation for I/O.
                let plan = plan.upgrade()?;
                let image = plan.shifted.map(|(key, first)| (LayoutInput::Deferred(key), first));
                let work = Work::Change {
                    id: plan.id, shape: plan.shape.clone(), hosted: plan.hosted.clone(), new: plan.new,
                    cpu: plan.cpu, image, origin: plan.origin,
                };
                return Some((b, work));
            }
            with_mips(|m| complete_read(m, b))
        })
    } else {
        with_mips(|m| account(&mut m.buffers).and_then(|b| complete_read(m, b)))
    };
    let Some((mut b, work)) = complete else { return };
    let handle = b.handle;
    let shifted_image = |image: Image| {
        let (layout, first) = image?;
        let layout = match layout {
            LayoutInput::Ready(layout) => layout,
            LayoutInput::Deferred(key) => shifted_layout(&key, first),
        };
        if layout.is_none() {
            premise(PLACE, || {
                format!(
                    "the layout library knows no console layout of handle {handle:#x}'s description shifted to level \
                     {first}: its read is detiled by the full one"
                )
            });
        }
        layout.map(|layout| (layout, first))
    };
    // SAFETY: every byte of it has landed.
    let bytes = unsafe { b.memory.bytes() };
    let (id, d, shape, new, origin) = match work {
        Work::Check(check, image) => {
            let image = shifted_image(image);
            let d = detile(&check.shape, &check.hosted, check.new, b.offset, bytes, false, image.as_ref(), DETILED_BYTES, true, false);
            // (Its upload is not queued: the found texture stays as it is.)
            compare(&check, handle, &d.hashes);
            return;
        }
        Work::Change { id, shape, hosted, new, cpu, image, origin } => {
            let image = shifted_image(image);
            let d = detile(&shape, &hosted, new, b.offset, bytes, cpu, image.as_ref(), DETILED_BYTES, kept_check(), true);
            (id, d, shape, new, origin)
        }
    };
    if d.misplaced {
        let (offset, size) = (b.offset, b.memory.len);
        premise(PLACE, || {
            format!(
                "a read {offset:#x}+{size:#x} of handle {handle:#x} does not hold whole the levels {}..{} it brings where \
                 the layout puts them (size {:#x}, slice size {:#x}, {} slices, {:?}, thick {}, {} samples): what it \
                 does not hold whole is not uploaded",
                new.0,
                new.1,
                shape.layout().size,
                shape.layout().slice_size,
                shape.layout().slices,
                shape.layout().desc.dimension,
                shape.layout().thick,
                shape.layout().desc.samples,
            )
        });
    }
    // The buffer goes here, its bytes in upload memory: the map's reference
    // to its memory with it, which the memory outlives while a request still
    // holds it.
    let planned = match b.purpose.take() {
        Some(ReadPurpose::Detile(plan)) => Some(plan),
        _ => None,
    };
    drop(b);
    with_mips(|m| {
        let Ok(r) = record_in(&mut m.slots, handle) else { return };
        let Some(c) = r.changes.iter_mut().find(|c| c.id == id) else { return };
        if let Some(plan) = planned
            && !c.read_plan.as_ref().is_some_and(|live| std::ptr::eq(plan.as_ptr(), Arc::as_ptr(live)))
        {
            return;
        }
        // Queued under the handles' lock, before a completion it allows.
        if let Some(upload) = d.upload {
            queue([upload]);
        }
        for (slice, image) in d.cpu {
            r.cpu_slices.insert(slice, image);
        }
        for piece in d.done {
            c.done.insert(piece);
        }
        c.hashes.extend(d.hashes.into_iter().map(|(piece, hash)| (piece, (hash, origin.0, origin.1))));
        c.open -= 1;
        let last_read = c.open == 0;
        if r.range.cpu_read && r.cpu_image.is_none() {
            r.cpu_image = cpu_image_of(r, &shape);
        }
        if pending_read_tags_enabled() && last_read {
            publish_pending_reads(handle, r);
        }
        advance(&mut m.store, handle, r);
    });
}

/// `D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT`.
const PLACEMENT: u64 = 512;

/// What a buffer's detiling made.
struct Detiled {
    upload: Option<Op>,
    /// The upload memory's mapping, from the start of its buffer (the
    /// footprints' offsets are from there): null with no upload.
    base: *const u8,
    /// The pieces detiled, (level, slice).
    done: Vec<(u32, u32)>,
    /// A level the change brings lies partly in the buffer, or none whole.
    misplaced: bool,
    /// Level 0's slices as plain images, for [`cpu_image`].
    cpu: Vec<(u32, Vec<u8>)>,
    /// Asked for ([`kept_check`]): a hash of each piece detiled, (level,
    /// slice).
    hashes: Vec<((u32, u32), u64)>,
}

/// A hash of a piece detiled into upload memory at `data` (its footprint's
/// offset from there): the bytes of its rows, not the rows' padding.
///
/// # Safety
/// `data` holds the footprint.
unsafe fn piece_hash(data: *const u8, f: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT, rows: u32, row_bytes: u64) -> u64 {
    let mut h = blake3::Hasher::new();
    let (rows, pitch) = (rows as usize, f.Footprint.RowPitch as usize);
    for row in 0..f.Footprint.Depth as usize * rows {
        // SAFETY: the caller's.
        h.update(unsafe { std::slice::from_raw_parts(data.add(f.Offset as usize + row * pitch), row_bytes as usize) });
    }
    let bytes = h.finalize();
    u64::from_le_bytes(bytes.as_bytes()[..8].try_into().expect("eight bytes"))
}

/// The console layout of the description `key` shifted to start at level
/// `first`, as the title shifts it (`desc_rewrite_texture_srv_mip_range`
/// 0x144ECC6C6: the width and the height shifted right by `first`, `first`
/// levels fewer).
fn shifted_layout(key: &[u32; 14], first: u32) -> Option<larp_formats::texture::Layout> {
    let _zone = larp_tracy::zone!("mips: resolve shifted texture layout");
    let mut k = *key;
    let width = ((u64::from(k[5]) << 32) | u64::from(k[4])) >> (first & 0x3F);
    k[4] = width as u32;
    k[5] = (width >> 32) as u32;
    k[6] >>= first & 0x1F;
    let levels = ((k[7] >> 16) as u16).wrapping_sub(first as u16);
    k[7] = (k[7] & 0xFFFF) | (u32::from(levels) << 16);
    crate::resource::placed_layout(&k)
}

/// Where the layout puts level `level` of slice `slice` in the range's
/// image: `[start, end)`.
fn place(layout: &larp_formats::texture::Layout, level: u32, slice: u32) -> (u64, u64) {
    let m = &layout.mips[level as usize];
    let start = u64::from(slice) * layout.slice_size + m.offset;
    (start, start + layout.thin_mip_extent(m))
}

/// The subresource of `hosted` (of `shape`) that holds title level `level`
/// of slice `slice`, if it holds it.
fn subresource(shape: &Shape, hosted: &Hosted, level: u32, slice: u32) -> Option<u32> {
    let (base, held) = shape.levels();
    if level < held.max(base) {
        return None;
    }
    let native_level = level - base + hosted.view_mip_bias();
    let d = hosted.desc();
    let mips = u32::from(d.MipLevels).max(1);
    let slices = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D { 1 } else { u32::from(d.DepthOrArraySize).max(1) };
    (native_level < mips && slice < slices).then_some(slice * mips + native_level)
}

/// Host footprint at offset zero, with its rows, unpadded row size, and size.
type CopyFootprint = (D3D12_PLACED_SUBRESOURCE_FOOTPRINT, u32, u64, u64);

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct FootprintKey {
    dimensions: (i32, u64, u32, u16, u16),
    format: i32,
    samples: (u32, u32),
    layout: i32,
    flags: i32,
    alignment: u64,
    subresource: u32,
}

/// Detiling and kept-level copies revisit the same descriptions. Keep
/// driver-returned layouts per thread, including every description field in
/// the key. Cache only valid results and bound each thread's retained memory.
fn footprint(d: &D3D12_RESOURCE_DESC, sub: u32) -> Option<CopyFootprint> {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("LARP_MIP_FOOTPRINT_CACHE").is_some_and(|v| v == "1")) {
        return query_footprint(d, sub);
    }
    thread_local! {
        static CACHE: std::cell::RefCell<crate::host::FastMap<FootprintKey, CopyFootprint>> =
            std::cell::RefCell::default();
    }
    let key = FootprintKey {
        dimensions: (d.Dimension.0, d.Width, d.Height, d.DepthOrArraySize, d.MipLevels),
        format: d.Format.0,
        samples: (d.SampleDesc.Count, d.SampleDesc.Quality),
        layout: d.Layout.0,
        flags: d.Flags.0,
        alignment: d.Alignment,
        subresource: sub,
    };
    if let Some(cached) = CACHE.with_borrow(|cache| cache.get(&key).copied()) {
        return Some(cached);
    }
    let result = query_footprint(d, sub)?;
    CACHE.with_borrow_mut(|cache| {
        if cache.len() >= 512 {
            cache.clear();
        }
        cache.insert(key, result);
    });
    Some(result)
}

fn query_footprint(d: &D3D12_RESOURCE_DESC, sub: u32) -> Option<CopyFootprint> {
    let _zone = larp_tracy::zone_fine!("mips: query D3D12 copy footprint");
    let host = crate::host::host()?;
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let (mut rows, mut row_bytes, mut bytes) = (0u32, 0u64, 0u64);
    // SAFETY: outputs for one subresource.
    unsafe {
        host.device.GetCopyableFootprints(
            d,
            sub,
            1,
            0,
            Some(&mut footprint),
            Some(&mut rows),
            Some(&mut row_bytes),
            Some(&mut bytes),
        );
    }
    (bytes != u64::MAX && bytes > 0).then_some((footprint, rows, row_bytes, bytes))
}

/// `layout` with the levels `pieces` names of slice `slice` placed where they
/// lie in a buffer that holds the range's image from `offset`, `len` bytes:
/// one slice of the buffer's size, those levels at their offsets in it (the
/// others at 0, never detiled from it). Its detiling of a level reads the
/// level's bytes where the full layout's would read them in the image.
fn relocated(
    layout: &larp_formats::texture::Layout,
    slice: u32,
    offset: u64,
    len: u64,
    pieces: &[(u32, u32)],
    shift: u32,
) -> larp_formats::texture::Layout {
    let mut r = layout.clone();
    r.slices = 1;
    r.slice_size = len;
    r.size = len;
    for (level, m) in r.mips.iter_mut().enumerate() {
        m.offset = if pieces.contains(&(level as u32 + shift, slice)) { place(layout, level as u32, slice).0 - offset } else { 0 };
    }
    r
}

/// Detiles the levels of `new` whose bytes lie whole in a buffer holding the
/// range's image from `offset` (`bytes`) into upload memory, as uploads into
/// `hosted`, of `shape`. A buffer that holds the whole image is detiled by
/// the layout as it is, whatever its kind (a volume's one level set, read
/// whole). A buffer that holds a part of it is cut by the levels' places,
/// for which the layout's slices must be the title's: one after the other,
/// every level of a slice in it (not 3D, thick or several samples).
///
/// `image`: the layout the range's bytes are in and the title level its
/// level 0 is, where that is not the texture's own ([`Range::shifted`]).
/// The bytes detiled are counted in `count`. With `hashes`, each piece
/// detiled is hashed ([`Detiled::hashes`]).
#[allow(clippy::too_many_arguments)]
fn detile(
    shape: &Shape,
    hosted: &Arc<Hosted>,
    new: (u32, u32),
    offset: u64,
    bytes: &[u8],
    cpu: bool,
    image: Option<&(larp_formats::texture::Layout, u32)>,
    count: usize,
    hashes: bool,
    streamed: bool,
) -> Detiled {
    let _zone = larp_tracy::zone!("mips: detile a read");
    let mut d = Detiled {
        upload: None,
        base: std::ptr::null(),
        done: Vec::new(),
        misplaced: false,
        cpu: Vec::new(),
        hashes: Vec::new(),
    };
    let (layout, shift) = match image {
        Some((layout, shift)) => (layout, *shift),
        None => (shape.layout(), 0),
    };
    let three_d = layout.desc.dimension == larp_formats::texture::Dimension::Tex3d;
    let len = bytes.len() as u64;
    let end = offset + len;
    let whole = offset == 0 && len >= layout.size;
    if !whole && (layout.thick || three_d || layout.desc.samples != 1) {
        d.misplaced = true;
        return d;
    }
    let slices = if three_d { 1 } else { layout.slices };
    static DETILE_MIP_WINDOWS: OnceLock<bool> = OnceLock::new();
    let windowed = !whole && *DETILE_MIP_WINDOWS.get_or_init(|| {
        std::env::var_os("LARP_DETILE_MIP_WINDOWS").is_some_and(|value| value == "1")
    });
    let source = |mip, slice| {
        let (from, to) = place(layout, mip, slice);
        // Only pieces wholly inside the read are passed to detiling.
        &bytes[(from - offset) as usize..(to - offset) as usize]
    };
    let mut pieces = Vec::new();
    for level in new.0.max(shift)..new.1.min(layout.desc.mips + shift) {
        for slice in 0..slices {
            if whole {
                pieces.push((level, slice));
                continue;
            }
            let (a, b) = place(layout, level - shift, slice);
            if a >= offset && b <= end {
                pieces.push((level, slice));
            } else if a < end && b > offset {
                d.misplaced = true;
            }
        }
    }
    if pieces.is_empty() {
        d.misplaced = true;
        return d;
    }
    // Each piece's footprint in the upload memory, from its start.
    let footprints = larp_tracy::zone!("mips: plan detile footprints");
    let mut parts = Vec::with_capacity(pieces.len());
    let mut total = 0u64;
    for &(level, slice) in &pieces {
        let Some(sub) = subresource(shape, hosted, level, slice) else {
            d.misplaced = true;
            continue;
        };
        let Some((mut f, rows, row_bytes, n)) = footprint(hosted.desc(), sub) else {
            d.misplaced = true;
            continue;
        };
        total = total.next_multiple_of(PLACEMENT);
        f.Offset = total;
        total += n;
        parts.push((level, slice, sub, f, rows, row_bytes));
    }
    drop(footprints);
    if parts.is_empty() {
        return d;
    }
    #[cfg(target_arch = "x86_64")]
    let gpu_upload = if streamed && !cpu && !hashes {
        crate::texevents::mip_gpu_upload_memory(total)
    } else {
        None
    };
    #[cfg(not(target_arch = "x86_64"))]
    let gpu_upload = { let _ = streamed; None };
    let gpu_staged = gpu_upload.is_some();
    let (upload, lease) = match gpu_upload.or_else(|| crate::texevents::mip_system_upload_memory(total)) {
        Some((piece, lease)) => (piece, Some(lease)),
        None => {
            let _zone = larp_tracy::zone!("mips: acquire detile upload memory", "bytes={total}");
            let Some(piece) = crate::texevents::upload_memory(total) else {
                add(NO_UPLOAD, 1);
                return d;
            };
            (piece, None)
        }
    };
    let (buffer, at, data) = upload;
    let gpu_detile = if gpu_staged {
        larp_tracy::zone!("mips: detile into GPU upload", "bytes={total}")
    } else {
        larp_tracy::Zone::off()
    };
    let mut copies = Vec::with_capacity(parts.len());
    // Offsets are already assigned in level order. Group the work by
    // slice for detiling, keeping the original level order within each.
    if slices > 1 {
        parts.sort_unstable_by_key(|p| (p.1, p.0));
    }
    for these in parts.chunk_by(|left, right| left.1 == right.1) {
        let slice = these[0].1;
        // (The title's slice in the layout as it is; the one slice of a
        // relocated one.)
        // Whole reads already use the full layout. Borrow it instead of
        // cloning its mip metadata once per array/cube slice.
        let relocated_layout;
        let (r, in_layout) = if whole || windowed {
            (layout, slice)
        } else {
            relocated_layout = relocated(layout, slice, offset, len, &pieces, shift);
            (&relocated_layout, 0)
        };
        let detile_parts = these.iter().map(|&(mip, _, _, footprint, rows, _)| crate::texture::Part {
            mip: mip - shift,
            slice: in_layout,
            footprint,
            rows,
        });
        let ok = if windowed {
            crate::texture::detile_thin_mips_into(r, data, detile_parts, |p| source(p.mip, p.slice))
        } else {
            crate::texture::detile_into(r, bytes, data, detile_parts)
        };
        if !ok {
            add(NOT_DETILED, 1);
            continue;
        }
        for &(level, slice, sub, f, rows, row_bytes) in these {
            d.done.push((level, slice));
            if hashes {
                // SAFETY: the upload memory holds the footprint, written by
                // the detiling just now.
                d.hashes.push(((level, slice), unsafe { piece_hash(data, &f, rows, row_bytes) }));
            }
            add(count, u64::from(f.Footprint.RowPitch) * u64::from(rows) * u64::from(f.Footprint.Depth));
            let mut f = f;
            f.Offset += at;
            copies.push((sub, f));
        }
        // The title's CPU reads level 0: a plain image of it, tight rows.
        if cpu && these.iter().any(|p| p.0 == 0) {
            let m = &layout.mips[0];
            let row_bytes = m.width as usize * layout.desc.element_bytes as usize;
            let mut image = vec![0u8; row_bytes * m.height as usize];
            let slice_bytes = image.len();
            let result = if windowed {
                r.detile_thin_mip(source(0, slice), 0, &mut image, row_bytes, slice_bytes)
            } else {
                r.detile(bytes, 0, in_layout, &mut image, row_bytes, slice_bytes)
            };
            if result.is_ok() {
                d.cpu.push((slice, image));
            }
        }
    }
    #[cfg(target_arch = "x86_64")]
    if gpu_staged {
        // SAFETY: make this worker's write-combined stores visible before publishing the upload.
        unsafe { std::arch::x86_64::_mm_sfence() };
    }
    drop(gpu_detile);
    if !copies.is_empty() {
        if mips_send_opt_enabled() {
            // Pre-create the host D3D12 texture on this streaming worker thread
            // (outside `MIPS` mutex) so `Host::mips_send()` does not stall the
            // submit thread on `CreatePlacedResource` + `GetResourceAllocationInfo`.
            let _zone = larp_tracy::zone!("mips: prepare host texture after detile");
            let _ = hosted.texture(crate::texevents::Maker::Thread);
        }
        d.upload = Some(Op::Upload { into: hosted.clone(), buffer, copies, lease });
        d.base = data.wrapping_sub(at as usize).cast_const();
    }
    d
}

/// The plain image of level 0 of `r` (of `shape`'s layout), once each of its
/// slices was detiled.
fn cpu_image_of(r: &mut Record, shape: &Shape) -> Option<CpuImage> {
    let layout = shape.layout();
    if (r.cpu_slices.len() as u32) < layout.slices {
        return None;
    }
    let m = layout.mips.first()?;
    let slices = std::mem::take(&mut r.cpu_slices);
    let bytes: Vec<u8> = slices.into_values().flatten().collect();
    Some(CpuImage {
        bytes: bytes.into(),
        width: layout.desc.width,
        height: layout.desc.height,
        depth: layout.slices,
        row_bytes: m.width * layout.desc.element_bytes,
        rows: m.height,
        _loaded_level_budget: None,
    })
}

/// Completes `r`'s changes that are complete, oldest first: each only once
/// the one before it is.
fn advance(store: &mut Store, handle: u64, r: &mut Record) {
    if !r.changes.front().is_some_and(|c| c.issued && c.open == 0) {
        return;
    }
    while r.changes.front().is_some_and(|c| c.issued && c.open == 0) {
        let Some(c) = r.changes.pop_front() else { break };
        complete(store, handle, r, c);
    }
    if view_state_enabled() {
        publish_view_state(handle, r);
    }
}

/// The change `c` of `handle` is complete: the levels it keeps are copied on
/// the card from the texture the handle shows into its own, which the
/// handle shows from now on, and the drain makes the slots showing the
/// handle again after those copies. Its texture enters the store if it
/// holds every piece of its levels; the texture shown before is let go
/// ([`Store::release`]). A change found in the store shows its texture with
/// no copy (module comment, "Kept textures": the order).
fn complete(store: &mut Store, handle: u64, r: &mut Record, c: Change) {
    let (Some(shape), Some(hosted)) = (c.shape, c.hosted) else { return };
    if c.reuse_shown {
        let _zone = larp_tracy::zone!("mips: grow into a retained mip chain", "first={}", c.first);
        publish_ops(handle, r.key, c.first, shape.clone(), hosted.clone(), Vec::new());
        r.shown = Some((c.first, shape, hosted));
        return;
    }
    if c.found {
        let Some(name) = c.name else { return };
        // The texture it shows already: the change's hold is let go.
        if r.shown.as_ref().is_some_and(|(_, _, h)| Arc::ptr_eq(h, &hosted)) {
            store.release(name, &hosted, c.store_slot);
            return;
        }
        publish_ops(handle, r.key, c.first, shape.clone(), hosted.clone(), Vec::new());
        if let (Some(old_name), Some((_, _, old))) = (r.shown_name, &r.shown) {
            store.release(old_name, old, r.shown_slot);
        }
        r.shown = Some((c.first, shape, hosted));
        (r.shown_name, r.shown_whole, r.shown_hashes) = (Some(name), true, c.found_hashes);
        r.shown_slot = c.store_slot;
        return;
    }
    let layout = shape.layout();
    let slices = if layout.desc.dimension == larp_formats::texture::Dimension::Tex3d { 1 } else { layout.slices };
    let missing = (c.new.0..c.new.1.min(layout.desc.mips))
        .flat_map(|level| (0..slices).map(move |slice| (level, slice)))
        .filter(|&p| !c.done.contains(p))
        .count();
    if missing > 0 {
        premise(PLACE, || {
            format!(
                "handle {handle:#x}: {missing} of the (level, slice) pieces of levels {}..{} it brings were in no read \
                 whole: not uploaded",
                c.new.0, c.new.1
            )
        });
    }
    // The levels it holds already, with nothing brought: no change.
    if c.new.0 == c.new.1 && r.shown.as_ref().is_some_and(|(first, ..)| *first == c.first) {
        return;
    }
    // Whether it will hold every piece of its levels, and their hashes.
    let mut whole = missing == 0;
    let mut hashes = c.hashes;
    let mut ops = Vec::new();
    let kept: Vec<u32> = (c.first..layout.desc.mips).filter(|l| !(c.new.0..c.new.1).contains(l)).collect();
    static REUSE_SHRINK: OnceLock<bool> = OnceLock::new();
    let reuse = *REUSE_SHRINK.get_or_init(|| std::env::var_os("LARP_MIP_REUSE_SHRINK").is_none_or(|value| value == "1"));
    let alias = if reuse && !r.range.cpu_read && !kept_check()
        && c.new.0 == c.new.1 && !kept.is_empty() && r.shown_whole
        && let Some((first, old_shape, old)) = &r.shown
        && *first < c.first
    {
        crate::texevents::Hosted::for_mip_subview(&shape, old_shape, old)
    } else {
        None
    };
    if let Some(alias) = alias {
        let _zone = larp_tracy::zone!("mips: reuse a shrink allocation", "subresources={}", kept.len() * slices as usize);
        // Carry the original store user as long as this handle keeps the
        // allocation. Its new view must not index the same bytes twice.
        publish_ops(handle, r.key, c.first, shape.clone(), alias.clone(), ops);
        r.shown = Some((c.first, shape, alias));
        return;
    } else if !kept.is_empty() {
        match &r.shown {
            Some((_, old_shape, old)) => {
                let _zone = larp_tracy::zone!("mips: plan kept-level copies");
                whole &= r.shown_whole;
                let mut subresources = Vec::new();
                let mut lacking = 0;
                #[cfg(feature = "diagnostics")]
                let mut bytes = 0;
                for &level in &kept {
                    for slice in 0..slices {
                        match (subresource(old_shape, old, level, slice), subresource(&shape, &hosted, level, slice)) {
                            (Some(from), Some(to)) => {
                                subresources.push((from, to));
                                // Only the diagnostics counter needs the
                                // footprint size. The copy uses indices.
                                #[cfg(feature = "diagnostics")]
                                {
                                    bytes += footprint(hosted.desc(), to).map_or(0, |f| f.3);
                                }
                                if let Some(&h) = r.shown_hashes.as_ref().and_then(|h| h.get(&(level, slice))) {
                                    hashes.insert((level, slice), h);
                                }
                            }
                            _ => lacking += 1,
                        }
                    }
                }
                if lacking > 0 {
                    whole = false;
                    premise(PLACE, || format!("handle {handle:#x}: {lacking} pieces of the levels it keeps are not in its texture"));
                }
                add(CARD_COPIES, subresources.len() as u64);
                #[cfg(feature = "diagnostics")]
                add(CARD_BYTES, bytes);
                if !subresources.is_empty() {
                    ops.push(Op::Copy { from: old.clone(), into: hosted.clone(), subresources });
                }
            }
            None => {
                whole = false;
                premise(PLACE, || {
                    format!("handle {handle:#x} keeps levels {kept:?} it never held (its first change brought none): not uploaded")
                });
            }
        }
    }
    publish_ops(handle, r.key, c.first, shape.clone(), hosted.clone(), ops);
    let hashes = kept_check().then(|| Arc::new(hashes));
    let mut store_slot = None;
    let indexed = match c.name {
        Some(name) if whole => store.enter(name, r.key, &hosted, hashes.clone(), &mut store_slot).then_some(name),
        _ => None,
    };
    if let (Some(old_name), Some((_, _, old))) = (r.shown_name, &r.shown) {
        store.release(old_name, old, r.shown_slot);
    }
    r.shown = Some((c.first, shape, hosted));
    (r.shown_name, r.shown_whole, r.shown_hashes) = (indexed, whole, hashes);
    r.shown_slot = store_slot;
}

/// `hosted` (of `shape`, from title level `first`) is `handle`'s texture
/// from now on, after `ops`: the registry's entry and the ops under the
/// queue's lock, so a drain takes both or neither (its making of the
/// handle's slots finds the new entry). A texture no drain has sent waits
/// behind the handle's entry until the drain that takes these ops has
/// sent them (`crate::texevents::handle_shows`, `handle_sent`): that drain
/// finds it waiting, as the registry has it before the ops are queued.
fn publish_ops(handle: u64, key: [u32; 14], first: u32, shape: Arc<Shape>, hosted: Arc<Hosted>, ops: Vec<Op>) {
    let show = Op::Shows { handle, hosted: hosted.clone() };
    add(EXCHANGED, 1);
    let queued = OPS.lock().unwrap_or_else(|e| e.into_inner());
    crate::texevents::handle_shows(handle, key, first, shape, hosted);
    // Store hits have no upload/copy ops. Append directly without allocating
    // a temporary one-element Vec for every resident view.
    append_ops(queued, ops.into_iter().chain([show]));
}

/// A plain image of a texture's level ([`cpu_image`]: level 0;
/// [`level_image`]: the level asked for): tight rows (of blocks for a
/// block-compressed format), slices in order.
#[derive(Clone, Debug)]
pub struct CpuImage {
    pub bytes: std::sync::Arc<[u8]>,
    /// The level's width and height in texels, and its depth (a volume's)
    /// or slices.
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    /// The bytes of one row (of blocks) in `bytes`, and the rows of a slice.
    pub row_bytes: u32,
    pub rows: u32,
    _loaded_level_budget: Option<Arc<LoadedCpuLevelBudget>>,
}

/// The handle's CPU-read flag and exact level-zero image, if ready.
pub fn cpu_image_status(handle: u64) -> (bool, Option<CpuImage>) {
    with_mips(|m| match mip_record(m, handle) {
        Ok(r) => (r.range.cpu_read, r.cpu_image.clone()),
        Err(kind) => {
            premise(kind, || format!("cpu_image({handle:#x})"));
            (false, None)
        }
    })
}

/// The plain level-zero image kept for a handle handed out with [`Range::cpu_read`].
pub fn cpu_image(handle: u64) -> Option<CpuImage> {
    cpu_image_status(handle).1
}

// ---------------------------------------------------------------------------
// Kept textures (module comment).

/// Frames after a drop when its bytes are taken to be free space of the
/// heaps by the allocator's own count: the slots that showed the texture keep it for up to
/// `crate::texevents`' two frames of linger, and its memory goes when the
/// submissions running at the drop have finished (`crate::host::retire`).
const GOING_FRAMES: u64 = 3;

/// A texture of the store.
struct Stored {
    hosted: Arc<Hosted>,
    /// The description it is of: a name found with another is not taken.
    key: [u32; 14],
    /// The handles that show it and the open changes that took it; none:
    /// kept, at `since` in [`Store::kept`], of `bytes`.
    users: u32,
    since: u64,
    kept_link: Option<usize>,
    bytes: u64,
    /// With [`kept_check`]: its pieces' hashes.
    hashes: Option<Arc<Hashes>>,
}

/// A reusable intrusive order node for one kept texture. The index is
/// stored beside its texture, so making it live again takes no tree walk.
struct KeptLink {
    name: Name,
    previous: Option<usize>,
    next: Option<usize>,
}

#[derive(Default)]
struct KeptOrder {
    nodes: Vec<Option<KeptLink>>,
    free: Vec<usize>,
    oldest: Option<usize>,
    newest: Option<usize>,
}

impl KeptOrder {
    fn push(&mut self, name: Name) -> usize {
        let at = self.free.pop().unwrap_or_else(|| {
            self.nodes.push(None);
            self.nodes.len() - 1
        });
        let previous = self.newest.replace(at);
        self.nodes[at] = Some(KeptLink { name, previous, next: None });
        if let Some(previous) = previous {
            self.nodes[previous].as_mut().expect("kept order tail").next = Some(at);
        } else {
            self.oldest = Some(at);
        }
        at
    }

    fn remove(&mut self, at: usize) -> Name {
        let KeptLink { name, previous, next } = self.nodes[at].take().expect("linked kept texture");
        if let Some(previous) = previous {
            self.nodes[previous].as_mut().expect("kept predecessor").next = next;
        } else {
            self.oldest = next;
        }
        if let Some(next) = next {
            self.nodes[next].as_mut().expect("kept successor").previous = previous;
        } else {
            self.newest = previous;
        }
        self.free.push(at);
        name
    }

    fn pop(&mut self) -> Option<Name> {
        self.oldest.map(|at| self.remove(at))
    }
}

fn kept_order_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("LARP_MIP_KEPT_ORDER").is_some_and(|value| value == "1"))
}

/// Holds taken through the compact index carry the stable slot back to
/// release. The full name and the allocation owner are still checked.
/// Recycled slots are usable only after the old user count reached zero.
type StoreSlot = std::num::NonZeroU32;

enum StoredTextures {
    Plain(HashMap<Name, Stored>),
    Indexed {
        names: crate::host::FastMap<Name, StoreSlot>,
        entries: Vec<Option<(Name, Stored)>>,
        free: Vec<StoreSlot>,
    },
}

impl Default for StoredTextures {
    fn default() -> Self {
        if std::env::var_os("LARP_MIP_STORE_SLOTS").is_some_and(|v| v == "1") {
            Self::Indexed { names: Default::default(), entries: Vec::new(), free: Vec::new() }
        } else {
            Self::Plain(HashMap::new())
        }
    }
}

impl StoredTextures {
    fn get(&self, name: &Name) -> Option<&Stored> {
        match self {
            Self::Plain(map) => map.get(name),
            Self::Indexed { names, entries, .. } => {
                let slot = names.get(name)?;
                Some(&entries[slot.get() as usize - 1].as_ref()?.1)
            }
        }
    }

    fn get_mut(&mut self, name: &Name, hint: &mut Option<StoreSlot>) -> Option<&mut Stored> {
        match self {
            Self::Plain(map) => map.get_mut(name),
            Self::Indexed { names, entries, .. } => {
                let slot = hint.or_else(|| names.get(name).copied())?;
                let (stored_name, stored) = entries.get_mut(slot.get() as usize - 1)?.as_mut()?;
                if stored_name != name {
                    return None;
                }
                *hint = Some(slot);
                Some(stored)
            }
        }
    }

    fn insert(&mut self, name: Name, stored: Stored) -> Option<StoreSlot> {
        match self {
            Self::Plain(map) => {
                map.insert(name, stored);
                None
            }
            Self::Indexed { names, entries, free } => {
                let slot = *names.entry(name).or_insert_with(|| {
                    free.pop().unwrap_or_else(|| {
                        entries.push(None);
                        // At most one slot per distinct texture held in the store.
                        StoreSlot::new(u32::try_from(entries.len()).expect("mip texture slot count")).unwrap()
                    })
                });
                entries[slot.get() as usize - 1] = Some((name, stored));
                Some(slot)
            }
        }
    }

    fn remove(&mut self, name: &Name) -> Option<Stored> {
        match self {
            Self::Plain(map) => map.remove(name),
            Self::Indexed { names, entries, free } => {
                let slot = names.remove(name)?;
                free.push(slot);
                entries[slot.get() as usize - 1].take().map(|(_, s)| s)
            }
        }
    }

    #[cfg(feature = "diagnostics")]
    fn len(&self) -> usize {
        match self {
            Self::Plain(map) => map.len(),
            Self::Indexed { names, .. } => names.len(),
        }
    }
}

/// Every complete mip texture on the card by its name (module comment,
/// "Kept textures"). Under the handles' lock.
#[derive(Default)]
struct Store {
    by_name: StoredTextures,
    /// Bounded proofs for views of complete backing allocations.
    covering_views: Vec<Option<CoveringView>>,
    /// The kept side, least recently kept first: by when, the name.
    kept: BTreeMap<u64, Name>,
    kept_order: KeptOrder,
    tick: u64,
    kept_bytes: u64,
    /// Bytes dropped that the system may count still: submissions started
    /// and the frame at the drop, the bytes.
    going: VecDeque<(u64, u64, u64)>,
    /// The frame of the last look at the card's memory ([`Store::trim`]).
    looked: Option<u64>,
    /// The kept-side ceiling at that look (zero without a budget).
    limit: u64,
    retired_bytes: u64,
    retired: Vec<Stored>,
}

struct CoveringView {
    backing: Name,
    target: u32,
    owner: Weak<Hosted>,
    plan: MipSubview,
}

impl Store {
    fn kept_count(&self) -> usize {
        self.kept.len() + self.kept_order.nodes.len() - self.kept_order.free.len()
    }

    /// The texture of `name` for a change of a handle of description `key`
    /// (texinfo `texinfo`, for the premise), now one of its users, with its
    /// hashes; none: not on the card (counted).
    fn find(&mut self, name: Name, key: &[u32; 14], texinfo: usize, slot: &mut Option<StoreSlot>) -> Option<(Arc<Hosted>, Option<Arc<Hashes>>)> {
        let Some(s) = self.by_name.get_mut(&name, slot) else {
            add(NOT_FOUND, 1);
            return None;
        };
        if s.key != *key {
            let other = s.key;
            premise(KEPT_OTHER_DESC, || {
                format!("{name:?} (texinfo {texinfo:#x}) asked for with description {key:x?}; the store's is of {other:x?}")
            });
            add(NOT_FOUND, 1);
            return None;
        }
        if s.hosted.unmade() {
            add(NOT_FOUND, 1);
            return None;
        }
        if s.users == 0 {
            if let Some(link) = s.kept_link.take() {
                self.kept_order.remove(link);
            } else {
                self.kept.remove(&s.since);
            }
            self.kept_bytes = self.kept_bytes.saturating_sub(s.bytes);
            KEPT_BYTES.store(self.kept_bytes, Release);
            add(FROM_KEPT, 1);
        } else {
            add(FROM_SHOWN, 1);
        }
        s.users += 1;
        let was_kept = s.users == 1;
        let result = (s.hosted.clone(), s.hashes.clone());
        if was_kept {
            KEPT_COUNT.store(self.kept_count() as u64, Release);
        }
        Some(result)
    }

    /// Use a settled complete chain for the same asset and description.
    /// Account for the backing allocation under its existing name.
    fn find_covering_subview(
        &mut self, target: Name, key: &[u32; 14], shape: &Shape, texinfo: usize, owner_slot: &mut Option<StoreSlot>,
    ) -> Option<(Name, Arc<Hosted>)> {
        static ON: OnceLock<bool> = OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("LARP_MIP_SHARE_COVERING_CHAINS").is_none_or(|value| value == "1"))
            || kept_check() || target.first >= shape.layout().desc.mips
        {
            return None;
        }
        static REUSE_VIEW: OnceLock<bool> = OnceLock::new();
        let reuse_view = *REUSE_VIEW.get_or_init(|| {
            std::env::var_os("LARP_MIP_CACHE_COVERING_PROOF").is_none_or(|value| value == "1")
        });
        const VIEW_SLOTS: usize = 4096;
        if reuse_view && self.covering_views.is_empty() {
            self.covering_views.resize_with(VIEW_SLOTS, || None);
        }
        let views = &mut self.covering_views;
        let finished = crate::host::finished();
        let (backing, hosted) = (0..target.first).rev().find_map(|first| {
            let backing = Name { first, ..target };
            let entry = self.by_name.get(&backing).filter(|entry| entry.key == *key)?;
            if !entry.hosted.can_republish(finished) {
                return None;
            }
            let hash = u64::from(backing.path) << 32 | u64::from(backing.index);
            let hash = hash.wrapping_add(u64::from(first) << 16).wrapping_add(u64::from(target.first))
                .wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let slot = views.get_mut((hash >> (64 - VIEW_SLOTS.ilog2())) as usize);
            let plan = if let Some(Some(saved)) = slot.as_deref()
                && saved.backing == backing && saved.target == target.first
                && saved.owner.as_ptr() == Arc::as_ptr(&entry.hosted)
            {
                let _zone = larp_tracy::zone!("mips: reuse covering view proof");
                saved.plan
            } else {
                let backing_shape = crate::texevents::handle_shape(key, first)?;
                let plan = Hosted::plan_mip_subview(shape, &backing_shape, &entry.hosted)?;
                if let Some(slot) = slot {
                    *slot = Some(CoveringView {
                        backing,
                        target: target.first,
                        owner: Arc::downgrade(&entry.hosted),
                        plan,
                    });
                }
                plan
            };
            Some((backing, Hosted::from_mip_subview(shape, &entry.hosted, plan)))
        })?;
        let _zone = larp_tracy::zone!("mips: share a covering mip chain", "backing={} target={}", backing.first, target.first);
        *owner_slot = None;
        self.find(backing, key, texinfo, owner_slot)?;
        Some((backing, hosted))
    }

    /// `hosted`, a complete texture of `name` that a handle shows from now
    /// on, made by a change that was not found: the store's, with that
    /// handle its user, unless a texture of the name has users already (it
    /// was read again while another was on its way: shown, not indexed). A
    /// kept one of the name is dropped for it.
    fn enter(&mut self, name: Name, key: [u32; 14], hosted: &Arc<Hosted>, hashes: Option<Arc<Hashes>>, slot: &mut Option<StoreSlot>) -> bool {
        if let Some(s) = self.by_name.get(&name) {
            if s.users > 0 {
                add(NOT_INDEXED, 1);
                return false;
            }
            if let Some(link) = s.kept_link {
                self.kept_order.remove(link);
            } else {
                self.kept.remove(&s.since);
            }
            self.kept_bytes = self.kept_bytes.saturating_sub(s.bytes);
            KEPT_COUNT.store(self.kept_count() as u64, Release);
            KEPT_BYTES.store(self.kept_bytes, Release);
            add(SUPERSEDED, 1);
        }
        *slot = self.by_name.insert(name, Stored { hosted: hosted.clone(), key, users: 1, since: 0, kept_link: None, bytes: 0, hashes });
        true
    }

    /// One user of `name`'s texture `hosted` lets it go (a handle released,
    /// another texture shown in its place, a found change discarded). With
    /// none left it is kept, if the host made it; else it leaves the store.
    fn release(&mut self, name: Name, hosted: &Arc<Hosted>, mut slot: Option<StoreSlot>) {
        let Some(s) = self.by_name.get_mut(&name, &mut slot).filter(|s| {
            std::ptr::eq(s.hosted.as_ref(), hosted.mip_allocation_owner())
        }) else { return };
        s.users = s.users.saturating_sub(1);
        if s.users > 0 {
            return;
        }
        let Some(bytes) = s.hosted.bytes() else {
            self.by_name.remove(&name);
            return;
        };
        if kept_order_enabled() {
            s.kept_link = Some(self.kept_order.push(name));
        } else {
            self.tick += 1;
            s.since = self.tick;
            self.kept.insert(self.tick, name);
        }
        s.bytes = bytes;
        self.kept_bytes += bytes;
        KEPT_COUNT.store(self.kept_count() as u64, Release);
        KEPT_BYTES.store(self.kept_bytes, Release);
        add(KEPT_ENTERED, 1);
        let (reap_bytes, reap_items) = self.trim();
        if !reap_items.is_empty() {
            if release_outside_handles_lock() {
                self.retired_bytes = self.retired_bytes.saturating_add(reap_bytes);
                self.retired.extend(reap_items);
            } else {
                crate::host::reap_now(reap_bytes as usize, reap_items);
            }
        }
    }

    /// Drops kept textures, least recently kept first, until the host
    /// textures' heaps have the free space the card's budget asks for
    /// (module comment, "The limit"; the bytes dropped whose textures may
    /// not have gone yet count as free). With no budget reported, nothing
    /// is kept. The card is queried once a frame. The ceiling is enforced
    /// at every keep because a frame can release tens of textures.
    fn trim(&mut self) -> (u64, Vec<Stored>) {
        let mut dropped_bytes = 0u64;
        let mut dropped = Vec::new();
        if self.kept_count() == 0 {
            return (dropped_bytes, dropped);
        }
        let offload = mips_trim_reaper_opt_enabled();
        let frame = crate::frame::current();
        if self.looked == Some(frame) {
            self.trim_to_limit(frame, offload, &mut dropped_bytes, &mut dropped);
            return (dropped_bytes, dropped);
        }
        self.looked = Some(frame);
        let finished = crate::host::finished();
        self.going.retain(|&(started, at, _)| finished < started || frame < at + GOING_FRAMES);
        let Some(f) = crate::cardmem::figures() else {
            premise(KEPT_NO_BUDGET, || "the system reports no budget for the card's memory: nothing is kept".into());
            self.limit = 0;
            KEPT_LIMIT.store(0, Release);
            LAST_TRIM_FRAME.store(frame, Release);
            self.trim_to_limit(frame, offload, &mut dropped_bytes, &mut dropped);
            return (dropped_bytes, dropped);
        };
        self.limit = kept_limit(f.target(), kept_cap());
        KEPT_LIMIT.store(self.limit, Release);
        LAST_TRIM_FRAME.store(frame, Release);
        self.trim_to_limit(frame, offload, &mut dropped_bytes, &mut dropped);
        let going: u64 = self.going.iter().map(|g| g.2).sum();
        let asked = f.used.saturating_add(f.reserve()).saturating_sub(f.target());
        if asked == 0 {
            return (dropped_bytes, dropped);
        }
        let Some([heaps, taken]) = crate::texheap::bytes() else {
            return (dropped_bytes, dropped);
        };
        let mut free = heaps.saturating_sub(taken) + going;
        while free < asked {
            let Some(bytes) = self.drop_oldest(frame, offload, &mut dropped_bytes, &mut dropped) else { break };
            free += bytes;
        }
        (dropped_bytes, dropped)
    }

    fn trim_to_limit(&mut self, frame: u64, offload: bool, dropped_bytes: &mut u64, dropped: &mut Vec<Stored>) {
        while self.limit == 0 || self.kept_bytes > self.limit {
            if self.drop_oldest(frame, offload, dropped_bytes, dropped).is_none() {
                break;
            }
        }
    }

    /// The least recently kept texture leaves the store (counted): its
    /// bytes, none with nothing kept.
    fn drop_oldest(&mut self, frame: u64, offload: bool, dropped_bytes: &mut u64, dropped: &mut Vec<Stored>) -> Option<u64> {
        let name = if kept_order_enabled() {
            self.kept_order.pop()?
        } else {
            self.kept.pop_first()?.1
        };
        let s = self.by_name.remove(&name)?;
        let bytes = s.bytes;
        self.kept_bytes = self.kept_bytes.saturating_sub(bytes);
        KEPT_COUNT.store(self.kept_count() as u64, Release);
        KEPT_BYTES.store(self.kept_bytes, Release);
        self.going.push_back((crate::host::started(), frame, bytes));
        add(DROPPED, 1);
        add(DROPPED_BYTES, bytes);
        crate::cardmem::add(crate::cardmem::KEPT_DROPPED, 1);
        crate::cardmem::add(crate::cardmem::KEPT_DROPPED_BYTES, bytes);
        if offload {
            *dropped_bytes = dropped_bytes.saturating_add(bytes);
            dropped.push(s);
        }
        Some(bytes)
    }
}

/// An explicit launch limit takes precedence over the target-based ceiling.
fn kept_limit(target: u64, cap: Option<u64>) -> u64 {
    cap.unwrap_or_else(|| (target / 24).clamp(128 << 20, 512 << 20))
}

/// `LARP_KEPT_MIPS_MB=<n>`: an optional override of [`kept_limit`], in MiB.
fn kept_cap() -> Option<u64> {
    static CAP: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *CAP.get_or_init(|| {
        let cap = parse_kept_cap(std::env::var("LARP_KEPT_MIPS_MB").ok().as_deref());
        if let Some(bytes) = cap {
            tracing::info!(mb = bytes >> 20, "kept mip levels: no more than this kept (LARP_KEPT_MIPS_MB)");
        }
        cap
    })
}

fn parse_kept_cap(value: Option<&str>) -> Option<u64> {
    let mb: u64 = value?.trim().parse().ok()?;
    Some(mb.min(1 << 20) << 20)
}

#[cfg(test)]
mod kept_cap_tests {
    use super::{kept_limit, parse_kept_cap};

    #[test]
    fn the_mip_ceiling_scales_with_the_target_and_honours_explicit_limits() {
        assert_eq!(kept_limit(0, None), 128 << 20);
        assert_eq!(kept_limit(7680 << 20, None), 320 << 20);
        assert_eq!(kept_limit(u64::MAX, None), 512 << 20);
        assert_eq!(kept_limit(7680 << 20, Some(0)), 0);
        assert_eq!(kept_limit(7680 << 20, Some(1024 << 20)), 1024 << 20);
    }

    #[test]
    fn the_cap_is_megabytes_and_unset_or_unreadable_is_no_cap() {
        assert_eq!(parse_kept_cap(None), None);
        assert_eq!(parse_kept_cap(Some("")), None);
        assert_eq!(parse_kept_cap(Some("lots")), None);
        assert_eq!(parse_kept_cap(Some("-1")), None);
        assert_eq!(parse_kept_cap(Some(" 512 ")), Some(512 << 20));
        assert_eq!(parse_kept_cap(Some("0")), Some(0));
        // Never overflows.
        assert_eq!(parse_kept_cap(Some("18446744073709551615")), Some(1 << 40));
    }
}
/// The bytes of the kept textures (`crate::hostmem`'s line), under the
/// handles' lock.
pub(crate) fn kept_bytes() -> u64 {
    with_mips(|m| m.store.kept_bytes)
}

/// offload `Store::trim()` evicted `ID3D12Resource` / `Hosted` drops
/// to `larp-reaper` outside the `MIPS` mutex instead of dropping synchronously
/// on `Host::submit` (`LARP_MIPS_TRIM_REAPER_OPT`, default ON / `=0` opt-out).
#[inline(always)]
pub(crate) const fn mips_trim_reaper_opt_enabled() -> bool {
    true
}

/// The store's look at the card's memory once a submission
/// (`Host::mips_send`).
pub(crate) fn submission() {
    if crate::etw_submit_opt_enabled() {
        if KEPT_COUNT.load(Acquire) == 0 {
            return;
        }
        let frame = crate::frame::current();
        if LAST_TRIM_FRAME.load(Acquire) == frame {
            let limit = KEPT_LIMIT.load(Acquire);
            if limit > 0 && KEPT_BYTES.load(Acquire) <= limit {
                return;
            }
        }
    }
    let (reap_bytes, reap_items) = with_mips(|m| m.store.trim());
    if !reap_items.is_empty() {
        crate::host::reap_now(reap_bytes as usize, reap_items);
    }
}

/// Diagnostics builds with `LARP_KEPT_CHECK=1` (read once): a change
/// answered from the store is still read and detiled as before, and the
/// hash of each piece it detiles is compared with the hash of what filled
/// the found texture there ([`Stored::hashes`], made at its fill and
/// carried through the card copies of the levels a change keeps). The
/// found texture is the one shown all the same.
fn kept_check() -> bool {
    #[cfg(feature = "diagnostics")]
    {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("LARP_KEPT_CHECK").is_some_and(|v| v == "1"))
    }
    #[cfg(not(feature = "diagnostics"))]
    false
}

/// How many differences [`compare`] says, each with its piece.
const DIFFERENCES_SAID: u64 = 8;
static DIFFERENCES: AtomicU64 = AtomicU64::new(0);

/// The pieces a read for the check detiled (`hashes`) against what filled
/// the found texture: counted compared and different, the first few said.
fn compare(check: &Check, handle: u64, hashes: &[((u32, u32), u64)]) {
    for &((level, slice), hash) in hashes {
        let Some(&(expected, kind, shifted)) = check.expected.as_ref().and_then(|e| e.get(&(level, slice))) else {
            add(CHECK_UNCOMPARED, 1);
            continue;
        };
        add(CHECK_COMPARED, 1);
        if expected == hash {
            continue;
        }
        add(CHECK_DIFFERENT, 1);
        let what = || {
            format!(
                "{:?}: level {level} slice {slice} read by handle {handle:#x} ({:?}, shifted {}) differs from what filled \
                 the found texture there (read by a handle {kind:?}, shifted {shifted})",
                check.name, check.kind, check.shifted
            )
        };
        if DIFFERENCES.fetch_add(1, Relaxed) < DIFFERENCES_SAID {
            tracing::debug!("kept mip textures: the check: {}", what());
        }
        premise(KEPT_DIFFERENT, what);
    }
}

// ---------------------------------------------------------------------------
// Loaded handles.

/// A loaded texture at its place (`tex_init_loaded_q`, replaced whole in
/// the front end): what [`hand_out_loaded`] takes.
#[derive(Clone, Copy, Debug)]
pub struct Loaded {
    /// The title's texture object (its address: a name for the
    /// diagnostics).
    pub texture: usize,
    /// The console description as it stands when the title creates the
    /// texture's resource (the level count cut to what its bytes hold).
    pub desc: [u32; 14],
    /// The texture's bytes in title memory, whole there (a resource's
    /// chunks are read before its place), and their size.
    pub memory: usize,
    pub size: u64,
    /// Maximum prefix the title's CPU row reader can address for this width.
    pub row_prefix_len: usize,
}

/// A loaded handle's own part of its record.
struct Loading {
    /// The texture's memory field names the handle ([`field_names`]), and
    /// whether the front end has said so once (before that the handle lives
    /// whatever names it: the title is creating its resource).
    field: bool,
    told: bool,
    /// The layer's resource objects at the handle that live
    /// (`crate::resource` `at_handle`).
    objects: u32,
    /// Original bytes, including tile padding that no GPU readback can supply.
    /// Discarded when a resource object can start changing the texture.
    row_prefix: Option<Arc<[u8]>>,
    /// The immutable placement of a small, fully uploaded texture.
    /// Dropped before a resource object can modify it.
    cpu_source: Option<Arc<LoadedCpuSource>>,
    /// Exact level-zero texels from the upload for small CPU reads.
    cpu_level_zero: Option<CpuImage>,
    /// Its upload while the drain has not sent it ([`sent`]): where
    /// [`level_image`] reads its levels; and whether the drain has sent its
    /// upload and exchange (its texture is in its resting state from then).
    unsent: Option<Unsent>,
    sent: bool,
}

/// Charge the bytes for as long as a handle or active CPU reader pins them.
struct LoadedCpuSource {
    bytes: Arc<[u8]>,
}

const LOADED_CPU_SOURCE_MAX: usize = 256 << 10;
const LOADED_CPU_POOL_MAX: usize = 32 << 20;
const LOADED_CPU_READBACK_MAX: usize = 8 << 20;
const LOADED_CPU_READBACK_POOL_MAX: usize = 64 << 20;
static LOADED_CPU_BYTES: AtomicUsize = AtomicUsize::new(0);
static LOADED_CPU_LEVEL_BYTES: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug)]
struct LoadedCpuLevelBudget(usize);

impl Drop for LoadedCpuLevelBudget {
    fn drop(&mut self) {
        LOADED_CPU_LEVEL_BYTES.fetch_sub(self.0, Relaxed);
    }
}

impl CpuImage {
    fn capture_loaded_level_zero(shape: &Shape, hosted: &Hosted, upload: &Unsent) -> Option<Self> {
        const MAX_LEVEL: usize = 24 << 10;
        const MAX_TOTAL: usize = 8 << 20;
        let layout = shape.layout();
        let mip = layout.mips.first()?;
        let slices = if layout.desc.dimension == larp_formats::texture::Dimension::Tex3d { 1 } else { layout.slices };
        let estimate = mip.width as u64 * u64::from(layout.desc.element_bytes);
        let estimate = estimate.checked_mul(u64::from(mip.height))?
            .checked_mul(u64::from(mip.depth))?.checked_mul(u64::from(slices))?;
        if estimate == 0 || estimate > MAX_LEVEL as u64 {
            return None;
        }
        let mut level = plan(shape, hosted, 0)?;
        if mip.width.checked_mul(layout.desc.element_bytes)? != level.row_bytes || mip.height != level.rows {
            return None;
        }
        for (sub, footprint) in &mut level.parts {
            let from_upload = upload.copies.iter().find(|(uploaded, _)| uploaded == sub)?.1;
            if from_upload.Footprint.Depth != mip.depth || footprint.Footprint.Depth != mip.depth {
                return None;
            }
            *footprint = from_upload;
        }
        let bytes = (level.row_bytes as usize).checked_mul(level.rows as usize)?.checked_mul(level.depth as usize)?;
        if bytes == 0 || bytes > MAX_LEVEL || bytes as u64 != estimate {
            return None;
        }
        LOADED_CPU_LEVEL_BYTES.fetch_update(Relaxed, Relaxed, |used| {
            used.checked_add(bytes).filter(|&next| next <= MAX_TOTAL)
        }).ok()?;
        // SAFETY: these are the exact level-zero footprints just filled in the pinned upload.
        let tight = unsafe { tight(upload.base, &level.parts, level.rows, level.row_bytes) };
        debug_assert_eq!(tight.len(), bytes);
        let mut image = level.image(tight);
        image._loaded_level_budget = Some(Arc::new(LoadedCpuLevelBudget(bytes)));
        Some(image)
    }
}

impl Drop for LoadedCpuSource {
    fn drop(&mut self) {
        LOADED_CPU_BYTES.fetch_sub(self.bytes.len(), Relaxed);
    }
}

impl LoadedCpuSource {
    fn capture(bytes: &[u8], prefix: Option<&Arc<[u8]>>, expanded: bool) -> Option<Arc<Self>> {
        let (max, total) = if expanded {
            (LOADED_CPU_READBACK_MAX, LOADED_CPU_READBACK_POOL_MAX)
        } else {
            (LOADED_CPU_SOURCE_MAX, LOADED_CPU_POOL_MAX)
        };
        if bytes.is_empty() || bytes.len() > max {
            return None;
        }
        LOADED_CPU_BYTES.fetch_update(Relaxed, Relaxed, |used| {
            used.checked_add(bytes.len()).filter(|&next| next <= total)
        }).ok()?;
        let _zone = larp_tracy::zone!("mips: retain immutable CPU source", "bytes={} expanded={expanded}", bytes.len());
        let bytes = prefix.filter(|p| p.len() == bytes.len()).cloned().unwrap_or_else(|| Arc::from(bytes));
        Some(Arc::new(Self { bytes }))
    }

    fn image(&self, layout: &larp_formats::texture::Layout, level: u32, plan: &Plan) -> Option<CpuImage> {
        let mip = layout.mips.get(level as usize)?;
        let row = (plan.row_bytes as usize).checked_mul(plan.rows as usize)?;
        if layout.desc.samples != 1 || mip.width.checked_mul(layout.desc.element_bytes)? != plan.row_bytes
            || mip.height != plan.rows || mip.depth.checked_mul(plan.parts.len() as u32)? != plan.depth
            || plan.parts.iter().any(|(_, f)| f.Footprint.Depth != mip.depth)
        {
            return None;
        }
        let subresource_bytes = row.checked_mul(mip.depth as usize)?;
        if subresource_bytes == 0 {
            return None;
        }
        let mut bytes = vec![0; subresource_bytes.checked_mul(plan.parts.len())?];
        let _zone = larp_tracy::zone!("mips: read immutable CPU level", "level={level} bytes={}", bytes.len());
        for (slice, dest) in bytes.chunks_exact_mut(subresource_bytes).enumerate() {
            layout.detile(&self.bytes, level, slice as u32, dest, plan.row_bytes as usize, row).ok()?;
        }
        Some(plan.image(bytes))
    }
}

/// A loaded handle's upload memory, kept until its upload is on the queue.
struct Unsent {
    /// Keeps the memory mapped.
    _buffer: ID3D12Resource,
    /// The mapping's start: the footprints' offsets are from there.
    base: *const u8,
    copies: Vec<(u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
    _lease: Option<Arc<UploadArenaLease>>,
}
// SAFETY: the mapping of a live upload buffer the card only reads; it is
// read under the handles' lock.
unsafe impl Send for Unsent {}

thread_local! {
    /// The loaded textures handed out on this thread since its last place
    /// ended ([`placed_pages`]): handle, memory, bytes.
    static NOTES: std::cell::RefCell<Vec<(u64, usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A handle for loaded texture `l`, its texture complete at once: the bytes
/// at `l.memory` are detiled here, on the calling thread, into upload
/// memory by the full layout of `l.desc` (the levels and places the texture
/// events take for the description, `crate::texevents::handle_shape`), and
/// their upload is queued for the next submission's drain; the handle shows
/// that texture from now on, and its level set never changes. The texture
/// rests in the shader-read and copy-source states
/// (`crate::texevents::Hosted::for_loaded`). Its range is noted for this
/// thread's place ([`placed_pages`]). Never 0.
pub fn hand_out_loaded(l: &Loaded) -> u64 {
    let _zone = larp_tracy::zone!("mips: a loaded texture handed out");
    add(LOADED_HANDED, 1);
    let key = crate::resource::placed_desc_key(&l.desc);
    let shape = crate::texevents::handle_shape(&key, 0);
    let hosted = shape.as_deref().and_then(Hosted::for_loaded);
    let texture = l.texture;
    let bytes: &[u8] = if l.memory == 0 || l.size == 0 {
        &[]
    } else {
        // SAFETY: the title's storage read filled this range before placement.
        unsafe { std::slice::from_raw_parts(l.memory as *const u8, l.size as usize) }
    };
    let prefix_len = l.row_prefix_len.min(bytes.len());
    let row_prefix = (prefix_len != 0).then(|| Arc::from(&bytes[..prefix_len]));
    let range = Range {
        kind: Kind::Whole,
        texinfo: l.texture,
        class: 0,
        desc: l.desc,
        first: 0,
        size: l.size,
        cpu_read: false,
        shifted: false,
        content: None,
    };
    let mut record = Record {
        range,
        key,
        shown: None,
        shown_name: None,
        shown_slot: None,
        shown_whole: false,
        shown_hashes: None,
        target: 0,
        initial: None,
        changes: VecDeque::new(),
        next_change: 0,
        cpu_slices: BTreeMap::new(),
        cpu_image: None,
        loaded: Some(Box::new(Loading {
            field: false, told: false, objects: 0, row_prefix, cpu_source: None, cpu_level_zero: None,
            unsent: None, sent: false,
        })),
    };
    let mut ops = Vec::new();
    match (&shape, &hosted) {
        (Some(shape), Some(hosted)) if !bytes.is_empty() => {
            // Made on a maker thread while this one detiles.
            crate::texevents::make_ahead(hosted);
            let mips = shape.layout().desc.mips;
            let d = detile(shape, hosted, (0, mips), 0, bytes, false, None, LOADED_BYTES, false, false);
            let layout = shape.layout();
            let slices = if layout.desc.dimension == larp_formats::texture::Dimension::Tex3d { 1 } else { layout.slices };
            let missing = (mips * slices) as usize - d.done.len().min((mips * slices) as usize);
            if d.misplaced || missing > 0 {
                premise(PLACE, || {
                    format!(
                        "loaded texture {texture:#x}: {missing} of its (level, slice) pieces are not in its {:#x} bytes \
                         where the layout puts them (size {:#x}): not uploaded",
                        l.size, layout.size
                    )
                });
            }
            if let Some(Op::Upload { buffer, copies, lease, .. }) = &d.upload
                && let Some(loading) = record.loaded.as_mut()
            {
                let upload = Unsent {
                    _buffer: buffer.clone(), base: d.base, copies: copies.clone(), _lease: lease.clone(),
                };
                static KEEP_LEVEL_ZERO: OnceLock<bool> = OnceLock::new();
                let keep_level_zero = *KEEP_LEVEL_ZERO.get_or_init(|| {
                    std::env::var_os("LARP_MIP_CPU_LEVEL_ZERO").is_none_or(|value| value == "1")
                });
                if keep_level_zero {
                    loading.cpu_level_zero = CpuImage::capture_loaded_level_zero(shape, hosted, &upload);
                }
                static KEEP_CPU_LEVELS: OnceLock<bool> = OnceLock::new();
                let keep = *KEEP_CPU_LEVELS.get_or_init(|| {
                    std::env::var_os("LARP_MIP_CPU_LEVELS").is_some_and(|v| v == "1")
                });
                if keep && !d.misplaced && missing == 0 && bytes.len() as u64 >= layout.size {
                    static EXPANDED: OnceLock<bool> = OnceLock::new();
                    let expanded = *EXPANDED.get_or_init(|| {
                        std::env::var_os("LARP_MIP_CPU_SOURCE_EXPANDED").is_some_and(|value| value == "1")
                    });
                    loading.cpu_source = LoadedCpuSource::capture(bytes, loading.row_prefix.as_ref(), expanded);
                }
                loading.unsent = Some(upload);
            }
            ops.extend(d.upload);
            ops.push(Op::Shows { handle: 0, hosted: hosted.clone() });
            record.shown = Some((0, shape.clone(), hosted.clone()));
        }
        _ => premise(PLACE, || {
            format!(
                "the layout library knows no console layout of loaded texture {texture:#x}'s description, or it has \
                 no bytes: it is not uploaded"
            )
        }),
    }
    let handle = with_mips(|m| {
        let handle = insert(m, record);
        if handle == HANDLE {
            return handle;
        }
        // The entry and the ops under the queue's lock, as at a change's
        // completion: a drain takes both or neither.
        if let (Some(shape), Some(hosted)) = (&shape, &hosted)
            && let Some(Op::Shows { handle: h, .. }) = ops.last_mut()
        {
            *h = handle;
            let queued = OPS.lock().unwrap_or_else(|e| e.into_inner());
            crate::texevents::handle_shows(handle, key, 0, shape.clone(), hosted.clone());
            append_ops(queued, ops);
        }
        handle
    });
    if handle != HANDLE {
        NOTES.with(|n| n.borrow_mut().push((handle, l.memory, l.size as usize)));
    }
    handle
}

/// Whether `handle` is a loaded handle that lives.
pub fn is_loaded(handle: u64) -> bool {
    if !is_handle(handle) {
        return false;
    }
    if mips_send_opt_enabled() {
        let Some((index, generation)) = parts(handle) else {
            return false;
        };
        if generation == 0 {
            return false;
        }
        if (index as usize) < LOADED_TAGS_CAP {
            return LOADED_TAGS[index as usize].load(Acquire) == handle;
        }
    }
    with_mips(|m| record(m, handle).is_ok_and(|r| r.loaded.is_some()))
}

/// Whether the texture's memory field names loaded handle `handle`: true
/// when `tex_create_d3d_resource` has returned and kept it there, false
/// when it has not (it kept 0, or took a committed way) and from the
/// replaced `tex_release`. The handle is released when neither the field
/// nor an object of the layer's names it any more; one that nothing names
/// when the front end first says is counted. Idempotent; a handle of the
/// other kind, or one not known, is left alone.
pub fn field_names(handle: u64, names: bool) {
    with_mips(|m| {
        let Ok(r) = record(m, handle) else { return };
        let Some(l) = r.loaded.as_mut() else { return };
        let first = !l.told;
        l.told = true;
        l.field = names;
        if l.field || l.objects > 0 {
            return;
        }
        if first {
            add(UNNAMED, 1);
        }
        add(LOADED_RELEASED, 1);
        free(m, handle);
    });
}

/// The answer to an object asked for at a handle (`crate::resource`
/// `create_at_address`, device method 0x428).
pub(crate) enum AtHandle {
    /// A mip handle, or one not known: success with no object, as before.
    Mip,
    /// A loaded handle: an object whose texture is this one, in this
    /// resting state (a host resource state).
    Loaded(ID3D12Resource, u32),
    /// Refused (said).
    Refused,
}

/// An object of description `words` in initial layout `layout` (the title's
/// barrier layout) asked for at `handle`. At a loaded handle the object
/// names the handle from here until [`object_gone`] (also when its texture
/// cannot be made: then it is gone here).
pub(crate) fn object_asked(handle: u64, words: &[u32; 14], layout: u32) -> AtHandle {
    let hosted = with_mips(|m| {
        let r = match record(m, handle) {
            Ok(r) => r,
            Err(kind) => {
                add(OBJECTS_ASKED, 1);
                premise(kind, || format!("a resource object asked for at {handle:#x}"));
                return Err(AtHandle::Mip);
            }
        };
        if r.loaded.is_none() {
            add(OBJECTS_ASKED, 1);
            return Err(AtHandle::Mip);
        }
        let texinfo = r.range.texinfo;
        // The description's layout word (11) names how the memory at the
        // address is tiled. The title leaves it 0 where the place named
        // one, in the place's own tracked path (`tex_create_d3d_resource`,
        // its description made with no swizzle allowed, 0x14193E066) and in
        // the promotion of a placed texture
        // (`tex_ensure_d3d_resource_at_address` 0x1456F7FC0): the object is
        // of the same texels, which the handle's texture holds detiled, so
        // a 0 there is the handle's own.
        let mut asked = crate::resource::placed_desc_key(words);
        if asked[11] == 0 {
            asked[11] = r.key[11];
        }
        if asked != r.key {
            premise(OTHER_DESC, || {
                format!(
                    "a resource object asked for at loaded handle {handle:#x} (texture {texinfo:#x}) with description \
                     {words:x?}, not the handle's {:x?}: refused",
                    r.key
                )
            });
            return Err(AtHandle::Refused);
        }
        // The layouts that write: render target, unordered access, depth
        // write, copy and resolve destination, and the queue-specific
        // unordered access and copy destination ones.
        const WRITES: [u32; 9] = [2, 3, 4, 8, 10, 20, 23, 26, 29];
        if WRITES.contains(&layout) {
            premise(LAYOUT, || {
                format!(
                    "a resource object asked for at loaded handle {handle:#x} (texture {texinfo:#x}) in layout {layout}, \
                     which writes"
                )
            });
        }
        let Some((_, _, hosted)) = r.shown.clone() else {
            premise(PLACE, || format!("a resource object asked for at loaded handle {handle:#x}, which has no texture: refused"));
            return Err(AtHandle::Refused);
        };
        if let Some(l) = r.loaded.as_mut() {
            l.objects += 1;
        }
        Ok(hosted)
    });
    let hosted = match hosted {
        Ok(hosted) => hosted,
        Err(answer) => return answer,
    };
    // Made outside the handles' lock (the object names the handle already,
    // so it lives meanwhile).
    match hosted.texture(crate::texevents::Maker::Slot) {
        Some(texture) => {
            // The reference acquired above pins the record. Invalidate before
            // publishing the object, even if it starts in a read-only layout.
            let snapshots = with_mips(|m| {
                let loading = record(m, handle).ok()?.loaded.as_mut()?;
                Some((loading.row_prefix.take(), loading.cpu_source.take(), loading.cpu_level_zero.take()))
            });
            drop(snapshots);
            add(OBJECTS_MADE, 1);
            AtHandle::Loaded(texture.clone(), hosted.rest().0 as u32)
        }
        None => {
            premise(PLACE, || format!("a resource object asked for at loaded handle {handle:#x}, whose texture the host did not make: refused"));
            object_gone(handle);
            AtHandle::Refused
        }
    }
}

/// The layer's object at loaded handle `handle` is gone (the title's last
/// Release landed, or the object was refused): it names the handle no
/// more.
pub(crate) fn object_gone(handle: u64) {
    with_mips(|m| {
        let Ok(r) = record(m, handle) else { return };
        let Some(l) = r.loaded.as_mut() else { return };
        l.objects = l.objects.saturating_sub(1);
        if !l.told || l.field || l.objects > 0 {
            return;
        }
        add(LOADED_RELEASED, 1);
        free(m, handle);
    });
}

/// The title mapped the layer's object at loaded handle `handle`: it is
/// given the handle, which faults where it is used as an address.
pub(crate) fn object_mapped(handle: u64) {
    premise(MAPPED, || format!("the resource object at loaded handle {handle:#x} was mapped: given the handle"));
}

/// A texture view (`view`) or object of the title's, of description `desc`,
/// at `address` in the streaming arena. A resource's texture there is a
/// loaded texture, at its handle; the title's kind-3 external allocations
/// are in the arena too and hold textures of their own at their address
/// (the video planes, the composed sets, the render targets made in them),
/// which no place
/// covers. So the premise is broken by a texture in a resource's physical
/// chunk: one already placed (a streamed final range,
/// `crate::streamed::placed`), or one this thread's place is making, which
/// is known only at its end ([`placed_arena_textures`]): the texture is
/// noted for this thread until then.
pub(crate) fn arena_texture(address: u64, view: bool, desc: &[u32; 14]) {
    if crate::finals::in_class(crate::finals::Class::Streamed, address as usize) {
        in_chunk(address, view, desc);
        return;
    }
    ARENA_NOTES.with(|n| {
        let mut n = n.borrow_mut();
        if n.len() == ARENA_NOTED {
            n.pop_front();
        }
        n.push_back((address, view, *desc));
    });
}

/// At the end of a place on this thread (`crate::streamed::placed`, with
/// the place's physical chunks): the arena textures noted on this thread
/// since its last place that lie in one of them break the premise; the
/// notes go, whatever they were.
pub(crate) fn placed_arena_textures(chunks: &[(usize, usize)]) {
    let notes = ARENA_NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
    for (address, view, desc) in notes {
        let at = address as usize;
        if chunks.iter().any(|&(c, n)| at >= c && at - c < n) {
            in_chunk(address, view, &desc);
        }
    }
}

/// A texture of the title's in a resource's chunk ([`arena_texture`]).
/// Beside the premise's count, each kind and description is said the first
/// time it is seen, so a run names what the title makes there (the first
/// [`ARENA_SAID`] of them).
fn in_chunk(address: u64, view: bool, desc: &[u32; 14]) {
    let kind = if view { "view" } else { "object" };
    premise(ARENA, || format!("a texture {kind} at {address:#x}, in a resource's chunk, of description {desc:x?}"));
    let mut seen = ARENA_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < ARENA_SAID && seen.insert((view, *desc)) {
        tracing::debug!(
            "mip handles: a texture {kind} in a resource's chunk of a description not seen there before \
             (number {} of at most {ARENA_SAID} said): at {address:#x}, description {desc:x?}",
            seen.len()
        );
    }
}

/// How many distinct textures in a resource's chunk [`in_chunk`] says.
const ARENA_SAID: usize = 64;
static ARENA_SEEN: Mutex<BTreeSet<(bool, [u32; 14])>> = Mutex::new(BTreeSet::new());

/// The arena textures a thread notes at most until its next place ends:
/// the oldest go first (a thread that never places, a view writer, holds
/// no more).
const ARENA_NOTED: usize = 256;

thread_local! {
    /// The arena textures not in a placed chunk made on this thread since
    /// its last place ended ([`arena_texture`]): address, view, description.
    static ARENA_NOTES: std::cell::RefCell<VecDeque<(u64, bool, [u32; 14])>> =
        const { std::cell::RefCell::new(VecDeque::new()) };
}

/// The drain sent the uploads queued ahead of `handle`'s exchange
/// (`Host::mips_send`, after its list is on the graphics queue): a loaded
/// handle's levels are read on the card from here on ([`level_image`]),
/// and its upload memory goes.
pub(crate) fn sent(handle: u64) {
    if skip_nonloaded_sent() {
        if may_mark_loaded_sent(handle) {
            let released = with_mips(|m| mark_loaded_sent(m, handle));
            drop(released);
        }
        return;
    }
    with_mips(|m| {
        drop(mark_loaded_sent(m, handle));
    });
}

/// Batched version of [`sent`] for `Host::mips_send`: marks all shown handles
/// sent under a single `MIPS` mutex acquisition.
pub(crate) fn sent_many(handles: impl Iterator<Item = u64>) {
    if skip_nonloaded_sent() {
        let mut loaded = handles.filter(|&handle| may_mark_loaded_sent(handle)).peekable();
        if loaded.peek().is_none() {
            return;
        }
        let released: Vec<_> = with_mips(|m| loaded.filter_map(|h| mark_loaded_sent(m, h)).collect());
        // The drain holds its upload buffers until the GPU finishes, and
        // any other CPU reader must acquire the same handles mutex.
        drop(released);
        return;
    }
    with_mips(|m| {
        for handle in handles {
            drop(mark_loaded_sent(m, handle));
        }
    });
}

fn mark_loaded_sent(m: &mut Mips, handle: u64) -> Option<Unsent> {
    let loading = record(m, handle).ok()?.loaded.as_mut()?;
    loading.sent = true;
    loading.unsent.take()
}

/// A reader's plain image of title level `level` of loaded handle
/// `handle`'s texture: tight rows (of blocks), slices in order. Read
/// from its pending upload or retained immutable placement. Otherwise
/// copy from the card to a read-back buffer and wait for its fence
/// (`Host::read_now`). A texture with no object stays in its resting state.
/// None, with the premise said: not a live loaded handle, a texture with a
/// resource object (its state is the title's lists'), a level not held.
pub fn level_image(handle: u64, level: u32) -> Option<CpuImage> {
    let _zone = larp_tracy::zone!("mips: a loaded level's image");
    enum Got {
        Image(CpuImage),
        Card(Arc<Hosted>, Plan, Option<(Arc<Shape>, Arc<LoadedCpuSource>)>),
    }
    let got = with_mips(|m| {
        let r = match record(m, handle) {
            Ok(r) => r,
            Err(kind) => {
                premise(kind, || format!("level_image({handle:#x}, {level})"));
                return None;
            }
        };
        let texinfo = r.range.texinfo;
        let Some(l) = r.loaded.as_ref() else {
            premise(OTHER_KIND, || format!("level_image({handle:#x}, {level}) of a mip handle"));
            return None;
        };
        if l.objects > 0 {
            premise(READ_OBJECT, || {
                format!("level {level} of loaded texture {texinfo:#x} (handle {handle:#x}) asked for: it has a resource object")
            });
            return None;
        }
        let Some((_, shape, hosted)) = r.shown.clone() else {
            premise(NOT_READ, || format!("level {level} of loaded handle {handle:#x} asked for: it has no texture"));
            return None;
        };
        if level == 0 && let Some(cpu) = &l.cpu_level_zero
            && (l.unsent.is_some() || l.sent && hosted.made().is_some())
        {
            _zone.text(format_args!("retained level-zero upload bytes={}", cpu.bytes.len()));
            return Some(Got::Image(cpu.clone()));
        }
        let Some(plan) = plan(&shape, &hosted, level) else {
            premise(NOT_READ, || format!("level {level} of loaded handle {handle:#x} asked for: it does not hold it"));
            return None;
        };
        match &l.unsent {
            Some(u) => {
                // Each piece where the detiling put it.
                let mut at = Vec::with_capacity(plan.parts.len());
                for &(sub, _) in &plan.parts {
                    let Some(&(_, f)) = u.copies.iter().find(|c| c.0 == sub) else {
                        premise(NOT_READ, || {
                            format!("level {level} of loaded handle {handle:#x} asked for: subresource {sub} was not detiled")
                        });
                        return None;
                    };
                    at.push((sub, f));
                }
                // SAFETY: the upload memory's mapping holds each footprint
                // (the buffer is kept under the lock held here).
                let bytes = unsafe { tight(u.base, &at, plan.rows, plan.row_bytes) };
                add(IMAGES_UPLOAD, 1);
                Some(Got::Image(plan.image(bytes)))
            }
            None if l.sent => {
                let source = l.cpu_source.as_ref().map(|source| (shape, source.clone()));
                Some(Got::Card(hosted, plan, source))
            }
            None => {
                premise(NOT_READ, || format!("level {level} of loaded handle {handle:#x} asked for: it had no upload memory"));
                None
            }
        }
    })?;
    let (hosted, plan, source) = match got {
        Got::Image(image) => return Some(image),
        Got::Card(hosted, plan, source) => (hosted, plan, source),
    };
    if let Some((shape, source)) = source
        && hosted.made().is_some()
        && let Some(image) = source.image(shape.layout(), level, &plan)
    {
        return Some(image);
    }
    _zone.text(format_args!("card readback level={level} bytes={}", plan.total));
    let began = std::time::Instant::now();
    let read = crate::host::host()
        .zip(hosted.made())
        .and_then(|(host, texture)| host.read_now(texture, &plan.parts, plan.total));
    add(WAIT_US, began.elapsed().as_micros() as u64);
    let Some(bytes) = read else {
        premise(NOT_READ, || format!("level {level} of loaded handle {handle:#x} could not be read back from the card"));
        return None;
    };
    add(IMAGES_CARD, 1);
    // SAFETY: the read-back buffer's bytes hold each footprint.
    let bytes = unsafe { tight(bytes.as_ptr(), &plan.parts, plan.rows, plan.row_bytes) };
    Some(plan.image(bytes))
}

/// Share the original row prefix if it covers the request (or the entire
/// placement, for a short texture). A resource object permanently invalidates
/// this snapshot even after its last Release. Readers keep their own reference.
pub fn placed_row_prefix(handle: u64, len: usize) -> Option<Arc<[u8]>> {
    with_mips(|m| {
        let r = record(m, handle).ok()?;
        let bytes = r.loaded.as_ref()?.row_prefix.as_ref()?;
        (bytes.len() >= len.min(r.range.size as usize)).then(|| bytes.clone())
    })
}

/// The first `len` bytes of loaded handle `handle`'s memory as the title
/// placed them (fewer where the texture is smaller), for title code that
/// reads a texture's memory itself, with no layout object (`apps/larp`
/// `mips.rs` `rows_from_memory`): the plain images ([`level_image`]) of the
/// levels that begin there, each put back by the layout the bytes came in
/// (`larp_formats::texture::Layout::tile`). What the layout leaves
/// between levels is zero. None, with the premise said: not a live loaded
/// handle, a level's image not to be had, a layout with no address for an
/// element.
pub fn memory_start(handle: u64, len: usize) -> Option<Vec<u8>> {
    let _zone = larp_tracy::zone!("mips: a loaded texture's memory rebuilt");
    let layout = with_mips(|m| match record(m, handle) {
        Ok(r) if r.loaded.is_some() => r.shown.as_ref().map(|(_, shape, _)| shape.layout().clone()),
        _ => None,
    });
    let Some(layout) = layout else {
        premise(NOT_READ, || format!("the memory of loaded handle {handle:#x} asked for: it has no texture"));
        return None;
    };
    let len = len.min(layout.size as usize);
    let three_d = layout.desc.dimension == larp_formats::texture::Dimension::Tex3d;
    let slices = if three_d { 1 } else { layout.slices };
    let mut tiled = vec![0u8; layout.size as usize];
    for level in 0..layout.desc.mips.min(layout.mips.len() as u32) {
        let mut image = None;
        for slice in 0..slices {
            if place(&layout, level, slice).0 >= len as u64 {
                continue;
            }
            if image.is_none() {
                image = Some(level_image(handle, level)?);
            }
            let i = image.as_ref()?;
            let slice_bytes = i.row_bytes as usize * i.rows as usize;
            let rows = if three_d { i.bytes.get(..) } else { i.bytes.get(slice as usize * slice_bytes..) };
            let put = rows.map(|rows| layout.tile(&mut tiled, level, slice, rows, i.row_bytes as usize, slice_bytes));
            if !matches!(put, Some(Ok(()))) {
                premise(NOT_READ, || {
                    format!("the memory of loaded handle {handle:#x} asked for: level {level} of slice {slice} is not put back by its layout ({put:?})")
                });
                return None;
            }
        }
    }
    tiled.truncate(len);
    Some(tiled)
}

/// A level's subresources, one per slice, and their footprints packed in a
/// read-back buffer of `total` bytes; the rows of each depth slice of a
/// subresource and the bytes of a row with no padding; the level's size.
struct Plan {
    parts: Vec<(u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
    total: u64,
    rows: u32,
    row_bytes: u32,
    width: u32,
    height: u32,
    depth: u32,
}

impl Plan {
    fn image(&self, bytes: Vec<u8>) -> CpuImage {
        CpuImage {
            bytes: bytes.into(),
            width: self.width,
            height: self.height,
            depth: self.depth,
            row_bytes: self.row_bytes,
            rows: self.rows,
            _loaded_level_budget: None,
        }
    }
}

/// The [`Plan`] of title level `level` of `hosted` (of `shape`).
fn plan(shape: &Shape, hosted: &Hosted, level: u32) -> Option<Plan> {
    let host = crate::host::host()?;
    let d = hosted.desc();
    let three_d = d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D;
    let slices = if three_d { 1 } else { u32::from(d.DepthOrArraySize).max(1) };
    let (base, _) = shape.levels();
    let mut parts = Vec::with_capacity(slices as usize);
    let (mut total, mut rows, mut row_bytes) = (0u64, 0u32, 0u64);
    for slice in 0..slices {
        let sub = subresource(shape, hosted, level, slice)?;
        let mut f = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut bytes = 0u64;
        total = total.next_multiple_of(PLACEMENT);
        // SAFETY: outputs for one subresource.
        unsafe {
            host.device.GetCopyableFootprints(d, sub, 1, total, Some(&mut f), Some(&mut rows), Some(&mut row_bytes), Some(&mut bytes));
        }
        if bytes == u64::MAX || bytes == 0 {
            return None;
        }
        total += bytes;
        parts.push((sub, f));
    }
    let host_level = level.checked_sub(base)?;
    let depth = if three_d { (u32::from(d.DepthOrArraySize) >> host_level).max(1) } else { slices };
    Some(Plan {
        parts,
        total,
        rows,
        row_bytes: u32::try_from(row_bytes).ok()?,
        width: u32::try_from((d.Width >> host_level).max(1)).ok()?,
        height: (d.Height >> host_level).max(1),
        depth,
    })
}

/// The pieces `parts` (footprints from `base`) as one plain image: per
/// piece, per depth slice, `rows` rows of `row_bytes`.
///
/// # Safety
/// `base` holds every footprint.
unsafe fn tight(base: *const u8, parts: &[(u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)], rows: u32, row_bytes: u32) -> Vec<u8> {
    let (rows, row_bytes) = (rows as usize, row_bytes as usize);
    let mut out = Vec::with_capacity(parts.iter().map(|(_, f)| f.Footprint.Depth as usize * rows * row_bytes).sum());
    for (_, f) in parts {
        let pitch = f.Footprint.RowPitch as usize;
        for row in 0..f.Footprint.Depth as usize * rows {
            // SAFETY: the caller's.
            let from = unsafe { std::slice::from_raw_parts(base.add(f.Offset as usize + row * pitch), row_bytes) };
            out.extend_from_slice(from);
        }
    }
    out
}

/// At the end of a place on this thread (`crate::streamed::placed`, with
/// the place's chunks, title addresses and bytes): the 4 KiB pages of the
/// streaming arena that lie wholly inside the ranges of the loaded
/// textures handed out on this thread since its last place, ranges that
/// touch taken as one, sorted and apart. A range is taken only while its
/// handle lives and when it lies inside one of the chunks and the arena;
/// the thread's notes go here whatever they were.
pub(crate) fn placed_pages(chunks: &[(usize, usize)]) -> Vec<(usize, usize)> {
    const SMALL: usize = 4096;
    let notes = NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()));
    if notes.is_empty() {
        return Vec::new();
    }
    let live: Vec<bool> = with_mips(|m| notes.iter().map(|&(h, ..)| record(m, h).is_ok_and(|r| r.loaded.is_some())).collect());
    let mut ranges = Vec::with_capacity(notes.len());
    for (&(_, at, len), live) in notes.iter().zip(live) {
        if !crate::pager::in_arena(at, len.max(1)) {
            add(OUTSIDE_ARENA, 1);
            add(OUTSIDE_BYTES, len as u64);
            continue;
        }
        if !live || !chunks.iter().any(|&(c, n)| at >= c && at + len <= c + n) {
            add(NOTES_UNUSED, 1);
            continue;
        }
        ranges.push((at, at + len));
    }
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let noted: usize = merged.iter().map(|&(a, b)| b - a).sum();
    let pages: Vec<(usize, usize)> = merged
        .into_iter()
        .filter_map(|(a, b)| {
            let (a, b) = (a.next_multiple_of(SMALL), b / SMALL * SMALL);
            (a < b).then_some((a, b))
        })
        .collect();
    let given: usize = pages.iter().map(|&(a, b)| b - a).sum();
    add(SHARED_BYTES, (noted - given) as u64);
    pages
}

/// Bytes of loaded textures' pages given up since the start ([`given_up`]),
/// in every build.
static GIVEN_UP: AtomicU64 = AtomicU64::new(0);

/// The pages [`placed_pages`] gave were given up to the system: `discarded`
/// bytes by `DiscardVirtualMemory`, `reset` by `MEM_RESET`, `refused` by
/// neither (said once).
pub(crate) fn given_up(discarded: u64, reset: u64, refused: u64) {
    GIVEN_UP.fetch_add(discarded + reset, Relaxed);
    add(DISCARDED_BYTES, discarded);
    add(RESET_BYTES, reset);
    if refused > 0 {
        premise(NOT_GIVEN, || format!("{refused:#x} bytes of loaded textures' pages the system would not take back"));
    }
}

/// [`GIVEN_UP`].
pub(crate) fn given_up_bytes() -> u64 {
    GIVEN_UP.load(Relaxed)
}

/// The premises ([`premise`]): a handle not known (not of a handle's
/// shape, or never handed out); used after its release; a view or object
/// of another description than the handle's; bytes landing past a
/// buffer, at a handle, or twice in a buffer (requests that overlap); a
/// buffer never completed; a level's place in the layout disagreeing with a read
/// or a loaded texture's bytes; a read or issue with no change open; a
/// handle of one kind used as the other; an object at a loaded handle in a
/// layout that writes; a loaded handle's object mapped; a texture view or
/// object in the streaming arena; a CPU reader's texture with an object; a
/// level not read back; pages the system would not take back; of the kept
/// textures (module comment): a mip texture with no name; a name found
/// with another description; a read of a change answered from the store; a
/// piece detiled again that differs from what filled the found texture; no
/// budget reported for the card.
const UNKNOWN: usize = 0;
const STALE: usize = 1;
const OTHER_DESC: usize = 2;
const OUTSIDE: usize = 3;
const UNLANDED: usize = 4;
const PLACE: usize = 5;
const NO_CHANGE: usize = 6;
const OTHER_KIND: usize = 7;
const LAYOUT: usize = 8;
const MAPPED: usize = 9;
const ARENA: usize = 10;
const READ_OBJECT: usize = 11;
const NOT_READ: usize = 12;
const NOT_GIVEN: usize = 13;
const KEPT_UNNAMED: usize = 14;
const KEPT_OTHER_DESC: usize = 15;
const KEPT_READ: usize = 16;
const KEPT_DIFFERENT: usize = 17;
const KEPT_NO_BUDGET: usize = 18;
const PREMISES: usize = 19;
const PREMISE_NAMES: [&str; PREMISES] = [
    "a handle not known",
    "a handle used after its release",
    "a view or an object of another description than the handle's",
    "bytes landing past a transient buffer, at a handle, or twice in a buffer",
    "a buffer never completed (a view of levels whose reads have not landed, a release with reads to land, a failed read)",
    "a level's place in the layout disagreeing with a read's or a loaded texture's bytes or size",
    "a read or an issue with no change open",
    "a handle of one kind used as the other (a mip handle's call with a loaded handle, or the reverse)",
    "a resource object at a loaded handle asked for in a layout that writes",
    "a loaded handle's resource object mapped",
    "a texture view or object in a resource's chunk of the streaming arena (must be none: loaded textures are at their handles)",
    "a CPU reader's loaded texture with a resource object (its state is the title's lists')",
    "a loaded texture's level not read back",
    "loaded textures' pages the system would not take back",
    "a mip texture with no name (no file record for its texinfo, or the texinfo before its file's table): never kept",
    "a name found in the store with another description than the change's (the name does not name one texture)",
    "a read made for a change answered from the store",
    "a piece of a found texture detiled again differs from what filled it (LARP_KEPT_CHECK; expected 0)",
    "no budget reported for the card's memory (nothing is kept)",
];
/// Since the start, in every build.
static WRONG: [AtomicU64; PREMISES] = [const { AtomicU64::new(0) }; PREMISES];

/// A premise of the design found wrong: counted, said once per kind (with
/// `what`), in every build.
fn premise(kind: usize, what: impl FnOnce() -> String) {
    if WRONG[kind].fetch_add(1, Relaxed) == 0 {
        tracing::warn!(
            "mip handles: a premise is wrong: {}: {} (said once; counted in the line \"mip handles: premises\")",
            PREMISE_NAMES[kind],
            what()
        );
    }
}

// Per-frame counts (diagnostics builds).
const HANDED_WHOLE: usize = 0;
const HANDED_IN_PLACE: usize = 1;
const GROWN: usize = 2;
const SHRUNK: usize = 3;
const RELEASED: usize = 4;
const READS: usize = 5;
const READ_BYTES: usize = 6;
const DETILED_BYTES: usize = 7;
const CARD_COPIES: usize = 8;
#[cfg(feature = "diagnostics")]
const CARD_BYTES: usize = 9;
const VIEWS: usize = 10;
const VIEWS_DEVICE: usize = 11;
const EXCHANGED: usize = 12;
const SLOTS_REMADE: usize = 13;
const OBJECTS_ASKED: usize = 14;
const NO_UPLOAD: usize = 15;
const NOT_DETILED: usize = 16;
const LOADED_HANDED: usize = 17;
const LOADED_RELEASED: usize = 18;
const LOADED_BYTES: usize = 19;
const UNNAMED: usize = 20;
const OBJECTS_MADE: usize = 21;
const IMAGES_UPLOAD: usize = 22;
const IMAGES_CARD: usize = 23;
const WAIT_US: usize = 24;
const DISCARDED_BYTES: usize = 25;
const RESET_BYTES: usize = 26;
const SHARED_BYTES: usize = 27;
const OUTSIDE_ARENA: usize = 28;
const OUTSIDE_BYTES: usize = 29;
const NOTES_UNUSED: usize = 30;
const FROM_SHOWN: usize = 31;
const FROM_KEPT: usize = 32;
const NOT_FOUND: usize = 33;
const READS_SAVED: usize = 34;
const READ_BYTES_SAVED: usize = 35;
const KEPT_ENTERED: usize = 36;
const DROPPED: usize = 37;
const DROPPED_BYTES: usize = 38;
const SUPERSEDED: usize = 39;
const NOT_INDEXED: usize = 40;
const CHECK_COMPARED: usize = 41;
const CHECK_DIFFERENT: usize = 42;
const CHECK_UNCOMPARED: usize = 43;
const COUNTS: usize = 44;

static FRAME: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

#[inline]
fn add(i: usize, n: u64) {
    #[cfg(feature = "diagnostics")]
    FRAME[i].fetch_add(n, Relaxed);
    #[cfg(not(feature = "diagnostics"))]
    let _ = (i, n, &FRAME);
}

/// The drain made `n` slots showing a handle again (`Host::texture_send`).
pub(crate) fn remade(n: u64) {
    add(SLOTS_REMADE, n);
}

/// The periodic line, beside the allocator's (`crate::host`): in a
/// diagnostics build the handles' counts per frame; in every build the
/// premises found wrong since the start, when one of the counts moved since
/// the line last said them.
pub(crate) fn line(frames: f64) {
    #[cfg(feature = "diagnostics")]
    {
        let c: [f64; COUNTS] = std::array::from_fn(|i| FRAME[i].swap(0, Relaxed) as f64 / frames);
        let mb = |i: usize| c[i] / 1e6;
        if c.iter().any(|&n| n > 0.0) {
            let live = with_mips(|m| m.slots.iter().filter(|s| s.record.is_some()).count());
            let buffers = BUFFERS.load(Relaxed);
            tracing::debug!(
                "mip handles per frame: handed out {:.2} whole, {:.2} in place; level sets grown {:.2}, shrunk {:.2}; \
                 released {:.2}; reads into transient buffers {:.2}, {:.2} MB; detiled {:.2} MB (reads with no upload \
                 memory {:.2}, slices not detiled {:.2}); card copies {:.1} subresources, {:.2} MB; views of handles \
                 {:.1}, through device 0x230 {:.2}; textures exchanged {:.2}, slots made again {:.1}; resource \
                 objects asked for at a handle {:.2}; now {live} handles, {buffers} buffers waiting for bytes",
                c[HANDED_WHOLE],
                c[HANDED_IN_PLACE],
                c[GROWN],
                c[SHRUNK],
                c[RELEASED],
                c[READS],
                mb(READ_BYTES),
                mb(DETILED_BYTES),
                c[NO_UPLOAD],
                c[NOT_DETILED],
                c[CARD_COPIES],
                mb(CARD_BYTES),
                c[VIEWS],
                c[VIEWS_DEVICE],
                c[EXCHANGED],
                c[SLOTS_REMADE],
                c[OBJECTS_ASKED],
            );
            let images = c[IMAGES_CARD].max(f64::MIN_POSITIVE);
            tracing::debug!(
                "loaded handles per frame: handed out {:.2}, released {:.2} ({:.2} named by nothing when made); detiled at the place {:.2} MB; resource objects made at a handle {:.2}; level images from upload memory {:.2}, read back from the card {:.2} (waited {:.3} ms each); pages given up {:.3} MB (discarded {:.3}, reset {:.3}); texture bytes on shared pages {:.3} MB; textures outside the arena {:.2} ({:.3} MB); noted textures not taken (released, or outside the place's chunks) {:.2}",
                c[LOADED_HANDED],
                c[LOADED_RELEASED],
                c[UNNAMED],
                mb(LOADED_BYTES),
                c[OBJECTS_MADE],
                c[IMAGES_UPLOAD],
                c[IMAGES_CARD],
                c[WAIT_US] / 1e3 / images,
                mb(DISCARDED_BYTES) + mb(RESET_BYTES),
                mb(DISCARDED_BYTES),
                mb(RESET_BYTES),
                mb(SHARED_BYTES),
                c[OUTSIDE_ARENA],
                mb(OUTSIDE_BYTES),
                c[NOTES_UNUSED],
            );
        }
        let (kept, kept_bytes, stored) = with_mips(|m| (m.store.kept_count(), m.store.kept_bytes, m.store.by_name.len()));
        let found = [FROM_SHOWN, FROM_KEPT, NOT_FOUND, KEPT_ENTERED, DROPPED, CHECK_COMPARED, CHECK_UNCOMPARED];
        if kept > 0 || found.iter().any(|&i| c[i] > 0.0) {
            let card = crate::cardmem::figures().map_or("not reported".to_owned(), |f| {
                let heaps = crate::texheap::bytes().map_or(String::new(), |[heaps, taken]| {
                    format!(
                        "; the host textures' heaps: {} MB, {} MB of them free ({} MB asked free by the budget now)",
                        heaps >> 20,
                        heaps.saturating_sub(taken) >> 20,
                        (f.used + f.reserve()).saturating_sub(f.target()) >> 20
                    )
                });
                format!(
                    "{} MB in use against a target of {} MB (a budget of {} MB, the reserve {} MB){heaps}",
                    f.used >> 20,
                    f.target() >> 20,
                    f.budget >> 20,
                    f.reserve() >> 20
                )
            });
            tracing::debug!(
                "kept mip textures per frame: changes answered from a shown texture {:.2}, from a kept one {:.2}, not \
                 found {:.2}; reads not made {:.2}, {:.2} MB; textures kept {:.2}, dropped for the limit {:.2} ({:.2} \
                 MB), kept ones replaced by a new texture of their name {:.2}, new textures of a name shown elsewhere \
                 (not indexed) {:.2}; the check: pieces compared {:.1}, different {:.2} (expected 0), with nothing to \
                 compare {:.1}; now {kept} kept textures, {:.1} MB, {} shown; the card: {card}",
                c[FROM_SHOWN],
                c[FROM_KEPT],
                c[NOT_FOUND],
                c[READS_SAVED],
                mb(READ_BYTES_SAVED),
                c[KEPT_ENTERED],
                c[DROPPED],
                mb(DROPPED_BYTES),
                c[SUPERSEDED],
                c[NOT_INDEXED],
                c[CHECK_COMPARED],
                c[CHECK_DIFFERENT],
                c[CHECK_UNCOMPARED],
                kept_bytes as f64 / 1e6,
                stored - kept,
            );
        }
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = frames;
    // Said when a count moved since the line last said them: the counts
    // only rise, so their sum tells.
    static SAID: AtomicU64 = AtomicU64::new(0);
    let wrong: [u64; PREMISES] = std::array::from_fn(|i| WRONG[i].load(Relaxed));
    let sum: u64 = wrong.iter().sum();
    if sum != SAID.swap(sum, Relaxed) {
        let all: Vec<String> =
            wrong.iter().zip(PREMISE_NAMES).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{name} {n}")).collect();
        tracing::warn!("mip handles: premises found wrong since the start (each said once): {}", all.join("; "));
    }
}
