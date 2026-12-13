//! Native batched copies from the retail Agility SDK 1.620.

use std::{ffi::c_void, sync::OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, IUnknown, Interface};

const ASYNC_COMMANDS: D3D12_FEATURE = D3D12_FEATURE(63);
const NATIVE: u32 = 2;
const LIST12: GUID = GUID::from_u128(0x9524ea5e_c1b0_4fe5_a203_a75abc5d8e3a);
// List11 added WaitBarrier and SignalBarrier. List12 starts with CopyBufferRegions.
const COPY_BUFFER_SLOT: usize = size_of::<ID3D12GraphicsCommandList10_Vtbl>() / size_of::<usize>() + 2;

type CopyBufferRegions = unsafe extern "system" fn(
    *mut c_void,
    u32,
    *const *mut c_void,
    *const u64,
    *const *mut c_void,
    *const u64,
    *const u64,
);

pub(crate) fn buffers_enabled(device: &ID3D12Device) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_ASYNC_BUFFER_COPY").is_some_and(|v| v == "1"))
        && native_supported(device)
}

pub(crate) fn textures_enabled(device: &ID3D12Device) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_ASYNC_MIP_COPY").is_some_and(|v| v == "1"))
        && native_supported(device)
}

pub(crate) fn registry_textures_enabled(device: &ID3D12Device) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_ASYNC_REGISTRY_COPY").is_some_and(|v| v == "1"))
        && native_supported(device)
}

fn native_supported(device: &ID3D12Device) -> bool {
    static NATIVE_ENABLED: OnceLock<bool> = OnceLock::new();
    *NATIVE_ENABLED.get_or_init(|| {
        let mut implementation = 0u32;
        // SAFETY: D3D12_FEATURE_DATA_ASYNC_COMMANDS contains one 32-bit enum.
        let asked = unsafe {
            device.CheckFeatureSupport(ASYNC_COMMANDS, (&raw mut implementation).cast(), size_of::<u32>() as u32)
        };
        let enabled = asked.is_ok() && implementation == NATIVE;
        tracing::info!(enabled, implementation, "device: native D3D12 batched copy commands");
        enabled
    })
}

struct CopyList {
    list12: IUnknown,
    list7: ID3D12GraphicsCommandList7,
}

impl CopyList {
    fn new(list: &ID3D12GraphicsCommandList) -> Option<Self> {
        let list7 = list.cast().ok()?;
        let mut raw = std::ptr::null_mut();
        // SAFETY: QueryInterface gives the returned pointer its own reference.
        unsafe { list.query(&LIST12, &mut raw) }.ok().ok()?;
        if raw.is_null() {
            return None;
        }
        Some(Self {
            // SAFETY: takes ownership of the interface reference just queried.
            list12: unsafe { IUnknown::from_raw(raw) },
            list7,
        })
    }
}

pub(crate) struct BufferBatch {
    list: CopyList,
    to: Vec<*mut c_void>,
    at: Vec<u64>,
    from: Vec<*mut c_void>,
    offset: Vec<u64>,
    len: Vec<u64>,
}

impl BufferBatch {
    pub(crate) fn new(list: &ID3D12GraphicsCommandList, capacity: usize) -> Option<Self> {
        Some(Self {
            list: CopyList::new(list)?,
            to: Vec::with_capacity(capacity),
            at: Vec::with_capacity(capacity),
            from: Vec::with_capacity(capacity),
            offset: Vec::with_capacity(capacity),
            len: Vec::with_capacity(capacity),
        })
    }

    pub(crate) fn push(&mut self, to: &ID3D12Resource, at: u64, from: &ID3D12Resource, offset: u64, len: u64) {
        self.to.push(to.as_raw());
        self.at.push(at);
        self.from.push(from.as_raw());
        self.offset.push(offset);
        self.len.push(len);
    }

    /// The caller owns the list for recording, keeps the buffers alive and
    /// guarantees independent writes from upload buffers into disjoint card
    /// ranges. Barriers preserve copy ordering outside this batch, including
    /// legacy copy commands in adjacent runs.
    pub(crate) unsafe fn record(&self) {
        self.order_copies();
        let list = self.list.list12.as_raw();
        // SAFETY: QueryInterface established the List12 vtable. All five
        // arrays have one entry for each region and outlive the call.
        unsafe {
            let copy = *(*list.cast::<*const CopyBufferRegions>()).add(COPY_BUFFER_SLOT);
            copy(
                list, self.len.len() as u32, self.to.as_ptr(), self.at.as_ptr(),
                self.from.as_ptr(), self.offset.as_ptr(), self.len.as_ptr(),
            );
        }
        self.order_copies();
    }

    fn order_copies(&self) {
        let barrier = D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: D3D12_BARRIER_SYNC_COPY,
            AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
            AccessAfter: D3D12_BARRIER_ACCESS_COPY_DEST | D3D12_BARRIER_ACCESS_COPY_SOURCE,
        };
        let group = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_GLOBAL,
            NumBarriers: 1,
            Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &barrier },
        };
        // SAFETY: this batch still has exclusive recording access to its list.
        unsafe { self.list.list7.Barrier(&[group]) };
    }
}

type CopyTextureRegions = unsafe extern "system" fn(*mut c_void, u32, *const TextureCopy);

#[repr(C)]
#[derive(Clone, Copy)]
struct TextureToTexture {
    to: *mut c_void,
    destination: u32,
    from: *mut c_void,
    source: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BufferToTexture {
    buffer: *mut c_void,
    texture: *mut c_void,
    subresource: u32,
    footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
}

#[repr(C)]
union TextureCopyDetails {
    card: TextureToTexture,
    upload: BufferToTexture,
}

/// Agility's D3D12_TEXTURE_COPY_DESC, with whole-subresource copies only.
#[repr(C)]
struct TextureCopy {
    kind: u32,
    count: u32,
    regions: *const c_void,
    details: TextureCopyDetails,
}

const _: () = {
    assert!(size_of::<TextureCopy>() == 72);
    assert!(std::mem::offset_of!(TextureCopy, details) == 16);
    assert!(std::mem::offset_of!(BufferToTexture, footprint) == 24);
};

pub(crate) struct TextureBatch {
    list: CopyList,
    copies: Vec<TextureCopy>,
    destinations: crate::host::FastSet<(usize, u32)>,
    ends: Vec<usize>,
    to_common: Vec<D3D12_RESOURCE_BARRIER>,
    before: Vec<D3D12_TEXTURE_BARRIER>,
    after: Vec<D3D12_TEXTURE_BARRIER>,
    registered: crate::host::FastMap<usize, D3D12_RESOURCE_STATES>,
    registry: bool,
}

impl TextureBatch {
    pub(crate) fn new(list: &ID3D12GraphicsCommandList, regions: usize) -> Option<Self> {
        Some(Self {
            list: CopyList::new(list)?,
            copies: Vec::with_capacity(regions),
            destinations: Default::default(),
            ends: Vec::new(),
            to_common: Vec::new(),
            before: Vec::new(),
            after: Vec::new(),
            registered: Default::default(),
            registry: false,
        })
    }

    pub(crate) fn registry(list: &ID3D12GraphicsCommandList, regions: usize, textures: usize) -> Option<Self> {
        let mut batch = Self::new(list, regions)?;
        batch.to_common.reserve(textures);
        batch.before.reserve(textures);
        batch.after.reserve(textures);
        batch.registered.reserve(textures);
        batch.registry = true;
        Some(batch)
    }

    pub(crate) fn register(
        &mut self,
        texture: &ID3D12Resource,
        before: D3D12_RESOURCE_STATES,
        destination: bool,
    ) -> bool {
        let (role, access, layout) = if destination {
            (D3D12_RESOURCE_STATE_COPY_DEST, D3D12_BARRIER_ACCESS_COPY_DEST, D3D12_BARRIER_LAYOUT_COPY_DEST)
        } else {
            (D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_BARRIER_ACCESS_COPY_SOURCE, D3D12_BARRIER_LAYOUT_COPY_SOURCE)
        };
        let key = texture.as_raw() as usize;
        match self.registered.entry(key) {
            std::collections::hash_map::Entry::Occupied(entry) => return *entry.get() == role,
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(role);
            }
        }
        if before != D3D12_RESOURCE_STATE_COMMON {
            self.to_common.push(crate::host::transition(texture, before, D3D12_RESOURCE_STATE_COMMON));
        }
        let all = D3D12_BARRIER_SUBRESOURCE_RANGE {
            IndexOrFirstMipLevel: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
            ..Default::default()
        };
        let common = D3D12_BARRIER_LAYOUT_COMMON;
        self.before.push(D3D12_TEXTURE_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_ALL,
            SyncAfter: D3D12_BARRIER_SYNC_COPY,
            AccessBefore: D3D12_BARRIER_ACCESS_COMMON,
            AccessAfter: access,
            LayoutBefore: common,
            LayoutAfter: layout,
            // SAFETY: a borrowed reference, never released by the barrier.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Subresources: all,
            Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
        });
        self.after.push(D3D12_TEXTURE_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: D3D12_BARRIER_SYNC_ALL,
            AccessBefore: access,
            AccessAfter: D3D12_BARRIER_ACCESS_COMMON,
            LayoutBefore: layout,
            LayoutAfter: common,
            // SAFETY: the calling command list retains the texture.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Subresources: all,
            Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
        });
        true
    }

    fn write(&mut self, to: &ID3D12Resource, subresource: u32) {
        let key = (to.as_raw() as usize, subresource);
        if !self.destinations.insert(key) {
            self.ends.push(self.copies.len());
            self.destinations.clear();
            self.destinations.insert(key);
        }
    }

    pub(crate) fn upload(&mut self, to: &ID3D12Resource, buffer: &ID3D12Resource,
                         subresource: u32, footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT) {
        self.write(to, subresource);
        self.copies.push(TextureCopy {
            kind: 1, count: 0, regions: std::ptr::null(),
            details: TextureCopyDetails {
                upload: BufferToTexture { buffer: buffer.as_raw(), texture: to.as_raw(), subresource, footprint },
            },
        });
    }

    pub(crate) fn copy(&mut self, to: &ID3D12Resource, from: &ID3D12Resource, destination: u32, source: u32) {
        self.write(to, destination);
        self.copies.push(TextureCopy {
            kind: 0, count: 0, regions: std::ptr::null(),
            details: TextureCopyDetails {
                card: TextureToTexture { to: to.as_raw(), destination, from: from.as_raw(), source },
            },
        });
    }

    /// Copy using explicit layouts and return the resources to COMMON.
    /// Resources stay live, and a texture cannot both read and write in
    /// this batch. Repeated subresource writes are separated by a barrier.
    pub(crate) unsafe fn record(mut self, base: &ID3D12GraphicsCommandList) {
        let zone = if self.registry {
            larp_tracy::zone!("texture_send: native registry texture regions")
        } else {
            larp_tracy::zone!("mips: native texture regions")
        };
        zone.text(format_args!(
            "regions={} segments={} textures={}",
            self.copies.len(), self.ends.len() + 1, self.registered.len(),
        ));
        let list = self.list.list12.as_raw();
        let between = D3D12_GLOBAL_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: D3D12_BARRIER_SYNC_COPY,
            AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
            AccessAfter: D3D12_BARRIER_ACCESS_COPY_DEST,
        };
        let split = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_GLOBAL,
            NumBarriers: 1,
            Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &between },
        };
        let textures = |entries: &[D3D12_TEXTURE_BARRIER]| D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_TEXTURE,
            NumBarriers: entries.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: entries.as_ptr() },
        };
        self.ends.push(self.copies.len());
        // SAFETY: one recorder owns both interfaces to base. The descriptors
        // and transitions borrow live resources kept by the submission.
        unsafe {
            if !self.to_common.is_empty() {
                base.ResourceBarrier(&self.to_common);
            }
            self.list.list7.Barrier(&[textures(&self.before)]);
            let copy = *(*list.cast::<*const CopyTextureRegions>()).add(COPY_BUFFER_SLOT + 1);
            let mut start = 0;
            for end in self.ends.iter().copied() {
                if start != 0 {
                    self.list.list7.Barrier(&[split]);
                }
                let slice = &self.copies[start..end];
                if !slice.is_empty() {
                    copy(list, slice.len() as u32, slice.as_ptr());
                }
                start = end;
            }
            self.list.list7.Barrier(&[textures(&self.after)]);
        }
        drop(zone);
    }
}
