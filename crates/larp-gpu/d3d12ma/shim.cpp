// The layer's use of D3D12 Memory Allocator (D3D12MemAlloc.h, D3D12MemAlloc.cpp: AMD's, v3.3.0, as
// released; LICENSE.txt, NOTICES.txt), as C functions for `larp_gpu::texheap`.
//
// A texture is placed in a piece of a heap of one of three pools of the allocator's: by what the heap
// may hold (textures that are targets, and those that are not: as the lowest heap tier wants them),
// and the textures placed on 4 KiB apart from the others (below).
// The pools have a fixed heap size. That is what keeps the allocator's own budget rule out: in its
// default pools, and in a pool that sizes its heaps itself, an allocation made while the process is
// over the system's budget gets a heap of its own before the heaps there are looked at
// (`CalcAllocationParams`, `AllocateMemory`), so their free space is never taken again and every
// texture is a heap. A pool with a fixed heap size has no such path. Whether a pool may make a heap
// is the caller's word (`grow`).
//
// A small texture is placed on 4 KiB where the host allows it (`on_4k`): at the default alignment
// every texture takes a multiple of 64 KiB, and most streamed textures are smaller than that. The
// allocator asks for it only on its own `CreateResource` path, which would own the texture; here
// the caller's `AllocateMemory` is given the sizes the device answers. These textures have heaps of
// their own: tens of thousands of pieces of a few KiB, taken and given back among pieces of
// megabytes, leave free space in which no large texture fits, and a heap is then made for one with
// hundreds of megabytes free (a drive as a Series S: 12 heaps made so with 600 to 870 MB free).
//
// The piece is the texture's private data, so it goes back to the allocator when the host destroys
// the texture, whoever held it last.
#include "D3D12MemAlloc.h"
#include <array>
#include <atomic>
#include <map>
#include <tuple>
#include <utility>

// {5C2E8E1B-93F4-4B0C-A6D1-3E7F0B2A9C44}
static const GUID PIECE = { 0x5c2e8e1b, 0x93f4, 0x4b0c, { 0xa6, 0xd1, 0x3e, 0x7f, 0x0b, 0x2a, 0x9c, 0x44 } };

namespace D3D12MA {
extern std::atomic<bool> g_LarpTlsfNarrowSearch;
}

using TextureSizeKey = std::tuple<UINT, UINT64, UINT64, UINT, UINT16, UINT16, UINT, UINT, UINT, UINT, UINT>;

struct CachedTextureSize {
    const void* owner = nullptr;
    TextureSizeKey key;
    D3D12_RESOURCE_ALLOCATION_INFO info = {};
};

static size_t texture_size_bucket(const TextureSizeKey& key) {
    UINT64 hash = 14695981039346656037ull;
    std::apply([&](auto... word) { ((hash = (hash ^ word) * 1099511628211ull), ...); }, key);
    return static_cast<size_t>(hash ^ (hash >> 32)) & 63;
}

struct Heaps {
    D3D12MA::Allocator* allocator;
    // [0] textures that are no targets, [1] targets, [2] textures placed on 4 KiB (no targets).
    D3D12MA::Pool* pools[3];
    UINT64 block;
    SRWLOCK texture_sizes_lock = SRWLOCK_INIT;
    std::map<TextureSizeKey, D3D12_RESOURCE_ALLOCATION_INFO> texture_sizes;
};

static D3D12_HEAP_FLAGS holds(int target) {
    return target ? D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES : D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES;
}

// Whether `LARP_ALLOC_STALL_V2_OPT` is enabled (default ON; set `0`/`false`/`off`/`no` to disable).
static bool alloc_stall_v2_opt_enabled() {
    char env[16] = {};
    const DWORD env_len = GetEnvironmentVariableA("LARP_ALLOC_STALL_V2_OPT", env, static_cast<DWORD>(sizeof(env)));
    if (env_len == 0 || env_len >= sizeof(env)) {
        return true;
    }
    const char* s = env;
    while (*s == ' ' || *s == '\t') ++s;
    size_t n = 0;
    while (s[n] != '\0' && s[n] != ' ' && s[n] != '\t' && s[n] != '\r' && s[n] != '\n') ++n;
    auto eq_ci = [&](const char* lit, size_t lit_len) -> bool {
        if (n != lit_len) return false;
        for (size_t i = 0; i < n; ++i) {
            char c = s[i];
            if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
            if (c != lit[i]) return false;
        }
        return true;
    };
    if (eq_ci("0", 1) || eq_ci("false", 5) || eq_ci("off", 3) || eq_ci("no", 2)) {
        return false;
    }
    return true;
}

// Pre-warm fixed-size pool blocks based on dedicated VRAM so rapid streaming bursts do not stall
// on cold 64 MiB CreateHeap calls. Setting LARP_D3D12MA_MIN_BLOCKS=0 disables pre-warming, and
// CreatePool falls back to lower MinBlockCount (and ultimately 0) if pre-allocation fails on
// low-memory systems.
static void min_blocks_for_adapter(IDXGIAdapter* adapter, UINT out[3]) {
    out[0] = 0;
    out[1] = 0;
    out[2] = 0;
    char env[16] = {};
    const DWORD env_len = GetEnvironmentVariableA("LARP_D3D12MA_MIN_BLOCKS", env, static_cast<DWORD>(sizeof(env)));
    if (env_len > 0 && env_len < sizeof(env) && env[0] == '0' && env[1] == '\0') {
        return;
    }
    if (!adapter) return;
    DXGI_ADAPTER_DESC desc = {};
    if (FAILED(adapter->GetDesc(&desc))) return;
    static constexpr UINT64 GIB = 1024ULL * 1024ULL * 1024ULL;
    const UINT64 vram = static_cast<UINT64>(desc.DedicatedVideoMemory);
    if (vram >= 24ULL * GIB) {
        if (alloc_stall_v2_opt_enabled()) {
            // >= 24 GiB (e.g. RTX 5090 32 GB): 3.5 GiB (56 x 64 MiB) pre-warmed at init
            // so 250 m/s whole-map slew does not stall every 64 MiB past 1 GiB.
            out[0] = 48;
            out[1] = 4;
            out[2] = 4;
        } else {
            // Legacy v1: 1.25 GiB pre-warmed across 64 MiB pools.
            out[0] = 16;
            out[1] = 2;
            out[2] = 2;
        }
    } else if (vram >= 14ULL * GIB) {
        // >= 14 GiB: 768 MiB pre-warmed.
        out[0] = 8;
        out[1] = 2;
        out[2] = 2;
    } else if (vram >= 10ULL * GIB) {
        // >= 10 GiB: 384 MiB pre-warmed.
        out[0] = 4;
        out[1] = 1;
        out[2] = 1;
    }
}

// The allocator and its pools of heaps of `block` bytes.
extern "C" HRESULT larp_d3d12ma_create(ID3D12Device* device, IDXGIAdapter* adapter, UINT64 block,
                                       BOOL defer_budget, BOOL unlocked_growth, Heaps** heaps) {
    *heaps = nullptr;
    D3D12MA::ALLOCATOR_DESC desc = {};
    desc.pDevice = device;
    desc.pAdapter = adapter;
    // A heap is not zeroed at its making: a piece holds what the texture before it held anyway.
    desc.Flags = D3D12MA::ALLOCATOR_FLAG_DEFAULT_POOLS_NOT_ZEROED;
    Heaps made = {};
    made.block = block;
    HRESULT hr = D3D12MA::CreateAllocator(&desc, &made.allocator);
    UINT min_blocks[3] = { 0, 0, 0 };
    if (SUCCEEDED(hr)) {
        min_blocks_for_adapter(adapter, min_blocks);
    }
    char fast_search[2] = {};
    D3D12MA::g_LarpTlsfNarrowSearch.store(
        GetEnvironmentVariableA("LARP_TEXHEAP_FAST_SEARCH", fast_search, 2) != 1 || fast_search[0] != '0',
        std::memory_order_relaxed);
    char cache_miss[2] = {};
    const bool cache_block_miss =
        GetEnvironmentVariableA("LARP_TEX_CACHE_BLOCK_MISS", cache_miss, 2) == 1 && cache_miss[0] == '1';
    for (int i = 0; SUCCEEDED(hr) && i < 3; ++i) {
        D3D12MA::POOL_DESC pool = {};
        pool.HeapProperties.Type = D3D12_HEAP_TYPE_DEFAULT;
        pool.HeapFlags = holds(i == 1) | D3D12MA_RECOMMENDED_HEAP_FLAGS;
        pool.BlockSize = block;
        pool.MinBlockCount = min_blocks[i];
        if (defer_budget) pool.Flags = D3D12MA::POOL_FLAG_DEFER_BUDGET_QUERY;
        if (unlocked_growth) pool.Flags |= D3D12MA::POOL_FLAG_UNLOCKED_GROWTH;
        if (cache_block_miss && i != 1) pool.Flags |= D3D12MA::POOL_FLAG_CACHE_BLOCK_MISS;
        hr = made.allocator->CreatePool(&pool, &made.pools[i]);
        if (FAILED(hr) && pool.MinBlockCount > 16) {
            pool.MinBlockCount = 16;
            hr = made.allocator->CreatePool(&pool, &made.pools[i]);
        }
        if (FAILED(hr) && pool.MinBlockCount > 0) {
            pool.MinBlockCount = 0;
            hr = made.allocator->CreatePool(&pool, &made.pools[i]);
        }
    }
    if (FAILED(hr)) {
        for (D3D12MA::Pool* pool : made.pools)
            if (pool) pool->Release();
        if (made.allocator) made.allocator->Release();
        return hr;
    }
    *heaps = new Heaps(std::move(made));
    return S_OK;
}

// The most a texture takes at the default alignment for the small alignment to be asked for it.
// The host allows 4 KiB for a texture whose most detailed level is 64 KiB at most, and such a
// texture with all its levels takes under 128 KiB; the device says whether one asked is allowed.
static const UINT64 SMALL_MOST = 128 << 10;

// The size is stable on the allocator's device for the exact description and node mask.
static D3D12_RESOURCE_ALLOCATION_INFO texture_size(Heaps* heaps, ID3D12Device* device,
                                                   const D3D12_RESOURCE_DESC& desc, BOOL cache_sizes) {
    if (!cache_sizes) return device->GetResourceAllocationInfo(0, 1, &desc);
    const TextureSizeKey key(desc.Dimension, desc.Alignment, desc.Width, desc.Height, desc.DepthOrArraySize,
                             desc.MipLevels, desc.Format, desc.SampleDesc.Count, desc.SampleDesc.Quality,
                             desc.Layout, desc.Flags);
    static const bool local_cache = [] {
        char value[2] = {};
        return GetEnvironmentVariableA("LARP_TEX_SIZE_THREAD_CACHE", value, 2) == 1 && value[0] == '1';
    }();
    CachedTextureSize* local = nullptr;
    if (local_cache) {
        // The allocator and its device are retained for the lifetime of the process.
        static thread_local std::array<CachedTextureSize, 64> recent;
        local = &recent[texture_size_bucket(key)];
        if (local->owner == heaps && local->key == key) return local->info;
    }
    AcquireSRWLockShared(&heaps->texture_sizes_lock);
    const auto found = heaps->texture_sizes.find(key);
    if (found != heaps->texture_sizes.end()) {
        const auto size = found->second;
        ReleaseSRWLockShared(&heaps->texture_sizes_lock);
        if (local) *local = {heaps, key, size};
        return size;
    }
    ReleaseSRWLockShared(&heaps->texture_sizes_lock);

    const auto size = device->GetResourceAllocationInfo(0, 1, &desc);
    if (size.SizeInBytes != UINT64_MAX) {
        if (local) *local = {heaps, key, size};
        AcquireSRWLockExclusive(&heaps->texture_sizes_lock);
        if (heaps->texture_sizes.size() < 8192) heaps->texture_sizes.emplace(key, size);
        ReleaseSRWLockExclusive(&heaps->texture_sizes_lock);
    }
    return size;
}

// What `desc` takes placed on 4 KiB, where that is allowed and is less than `whole` (what it takes
// at the default alignment): `desc` then names that alignment, as the placed texture's description
// must. Not for a target (the host allows those only the default) nor a texture of several samples.
// A host that cannot place on 4 KiB answers with the default alignment, with a size made larger so
// that it can align the texture itself (vkd3d-proton, where the driver wants more), or with no
// size: each leaves `desc` as it was.
static bool on_4k(Heaps* heaps, ID3D12Device* device, D3D12_RESOURCE_DESC* desc,
                  D3D12_RESOURCE_ALLOCATION_INFO* whole, BOOL cache_sizes) {
    if (whole->SizeInBytes > SMALL_MOST || desc->Alignment != 0 || desc->SampleDesc.Count != 1 ||
        desc->Layout != D3D12_TEXTURE_LAYOUT_UNKNOWN || desc->Dimension == D3D12_RESOURCE_DIMENSION_BUFFER ||
        (desc->Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)))
        return false;
    desc->Alignment = D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT;
    const D3D12_RESOURCE_ALLOCATION_INFO on = texture_size(heaps, device, *desc, cache_sizes);
    if (on.SizeInBytes != UINT64_MAX && on.Alignment == D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT &&
        on.SizeInBytes < whole->SizeInBytes) {
        *whole = on;
        return true;
    }
    desc->Alignment = 0;
    return false;
}

// use D3D12MA::ALLOCATION_FLAG_STRATEGY_MIN_TIME on custom pool
// allocations so TLSF checks the first free block + null block in O(1) instead
// of scanning free lists in BlockMetadata_TLSF::CheckBlock (`LARP_D3D12MA_MIN_TIME_OPT`,
// default ON / `=0` opt-out).
static D3D12MA::ALLOCATION_FLAGS d3d12ma_strategy_flag() {
    static const D3D12MA::ALLOCATION_FLAGS FLAG = []() {
        char env[16] = {};
        const DWORD env_len = GetEnvironmentVariableA("LARP_D3D12MA_MIN_TIME_OPT", env, static_cast<DWORD>(sizeof(env)));
        if (env_len == 0 || env_len >= sizeof(env)) {
            return D3D12MA::ALLOCATION_FLAG_STRATEGY_MIN_TIME;
        }
        const char* s = env;
        while (*s == ' ' || *s == '\t') ++s;
        size_t n = 0;
        while (s[n] != '\0' && s[n] != ' ' && s[n] != '\t' && s[n] != '\r' && s[n] != '\n') ++n;
        auto eq_ci = [&](const char* lit, size_t lit_len) -> bool {
            if (n != lit_len) return false;
            for (size_t i = 0; i < n; ++i) {
                char c = s[i];
                if (c >= 'A' && c <= 'Z') c = static_cast<char>(c - 'A' + 'a');
                if (c != lit[i]) return false;
            }
            return true;
        };
        if (eq_ci("0", 1) || eq_ci("false", 5) || eq_ci("off", 3) || eq_ci("no", 2)) {
            return D3D12MA::ALLOCATION_FLAG_NONE;
        }
        return D3D12MA::ALLOCATION_FLAG_STRATEGY_MIN_TIME;
    }();
    return FLAG;
}

// The caller supplies a synchronous Tracy callback only while a capture is connected.
enum class TexturePhase : UINT32 { End, Size, Allocate, Create, Attach };
using TextureTrace = void (*)(void*, UINT32);

// A texture of `desc` in `state`, placed in a piece of `info`'s size and alignment (what the device
// answered for `desc`) of a heap, of the pool of the textures on 4 KiB with `on_small`; `how` as
// `larp_d3d12ma_texture`'s, without the 4.
static HRESULT place(Heaps* heaps, ID3D12Device* device, const D3D12_RESOURCE_DESC* desc,
                     const D3D12_RESOURCE_ALLOCATION_INFO* info, bool on_small, D3D12_RESOURCE_STATES state, BOOL grow,
                     ID3D12Resource** texture, UINT32* how, TextureTrace trace, void* trace_data) {
    *texture = nullptr;
    *how = 0;
    const int target = (desc->Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)) != 0;
    D3D12MA::Allocation* piece = nullptr;
    HRESULT hr;
    if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::Allocate));
    if (info->SizeInBytes > heaps->block) {
        D3D12MA::ALLOCATION_DESC own = {};
        own.HeapType = D3D12_HEAP_TYPE_DEFAULT;
        own.ExtraHeapFlags = holds(target);
        own.Flags = D3D12MA::ALLOCATION_FLAG_COMMITTED;
        hr = heaps->allocator->AllocateMemory(&own, info, &piece);
        *how = 2;
    } else {
        const D3D12MA::ALLOCATION_FLAGS strat = d3d12ma_strategy_flag();
        D3D12MA::ALLOCATION_DESC in = {};
        in.CustomPool = heaps->pools[on_small ? 2 : target];
        in.Flags = (grow ? D3D12MA::ALLOCATION_FLAG_NONE : D3D12MA::ALLOCATION_FLAG_NEVER_ALLOCATE) | strat;
        hr = heaps->allocator->AllocateMemory(&in, info, &piece);
        if (FAILED(hr) && !grow) {
            in.Flags = strat;
            hr = heaps->allocator->AllocateMemory(&in, info, &piece);
            *how = 1;
        }
    }
    if (FAILED(hr)) {
        if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::End));
        return hr;
    }
    if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::Create));
    hr = device->CreatePlacedResource(piece->GetHeap(), piece->GetOffset(), desc, state, nullptr, IID_PPV_ARGS(texture));
    if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::Attach));
    if (SUCCEEDED(hr)) hr = (*texture)->SetPrivateDataInterface(PIECE, piece);
    // The texture holds the piece now; where it does not, this gives the piece back.
    piece->Release();
    if (FAILED(hr) && *texture) {
        (*texture)->Release();
        *texture = nullptr;
    }
    if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::End));
    return hr;
}

// A texture of `asked` in `state`, placed in a piece of a heap; `bytes` is the piece's size. With
// `grow` its pool may make a heap for it; without, it is placed in the heaps there are, and only
// where none has room is a heap made all the same (`how` 1: the texture is needed). A texture
// larger than a heap gets a heap of its own (`how` 2). `how` has 4 added for a texture placed on
// 4 KiB, and `saved` is what that took less than the default alignment would have. A texture the
// device said it places on 4 KiB and then does not is placed at the default alignment.
extern "C" HRESULT larp_d3d12ma_texture(Heaps* heaps, ID3D12Device* device, const D3D12_RESOURCE_DESC* asked,
                                           D3D12_RESOURCE_STATES state, BOOL grow, BOOL cache_sizes, ID3D12Resource** texture,
                                           UINT64* bytes, UINT32* how, UINT64* saved,
                                           TextureTrace trace, void* trace_data) {
    *texture = nullptr;
    *how = 0;
    *saved = 0;
    D3D12_RESOURCE_DESC desc = *asked;
    if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::Size));
    const D3D12_RESOURCE_ALLOCATION_INFO whole = texture_size(heaps, device, desc, cache_sizes);
    if (whole.SizeInBytes == UINT64_MAX) {
        if (trace) trace(trace_data, static_cast<UINT32>(TexturePhase::End));
        return E_INVALIDARG;
    }
    D3D12_RESOURCE_ALLOCATION_INFO info = whole;
    if (on_4k(heaps, device, &desc, &info, cache_sizes)) {
        *bytes = info.SizeInBytes;
        if (SUCCEEDED(place(heaps, device, &desc, &info, true, state, grow, texture, how, trace, trace_data))) {
            *how += 4;
            *saved = whole.SizeInBytes - info.SizeInBytes;
            return S_OK;
        }
        desc.Alignment = 0;
    }
    *bytes = whole.SizeInBytes;
    return place(heaps, device, &desc, &whole, false, state, grow, texture, how, trace, trace_data);
}

// The bytes of the allocator's heaps of the card's own memory, and those of them in pieces taken (the
// allocator's own counts; no pass over its heaps).
extern "C" void larp_d3d12ma_bytes(Heaps* heaps, UINT64* all, UINT64* taken, BOOL stats_only) {
    D3D12MA::Budget own = {};
    if (stats_only) {
        heaps->allocator->GetLocalStatistics(&own.Stats);
    } else {
        heaps->allocator->GetBudget(&own, nullptr);
    }
    *all = own.Stats.BlockBytes;
    *taken = own.Stats.AllocationBytes;
}

// The pools' heaps: their count and bytes (a pass over them, for a line said now and then). What
// `larp_d3d12ma_bytes` counts beyond these bytes is in heaps of one texture.
extern "C" void larp_d3d12ma_blocks(Heaps* heaps, UINT64* count, UINT64* bytes) {
    *count = 0;
    *bytes = 0;
    for (D3D12MA::Pool* pool : heaps->pools) {
        D3D12MA::Statistics s = {};
        pool->GetStatistics(&s);
        *count += s.BlockCount;
        *bytes += s.BlockBytes;
    }
}

// Allocates a non-RT/DS piece from `pools[0]` (default 64 KiB alignment) or `pools[2]` (4 KiB
// small alignment) without creating the D3D12 resource, returning the borrowed `ID3D12Heap*`,
// heap byte offset, and owned `D3D12MA::Allocation*` (as `IUnknown*`) for `CreatePlacedResource2`
// callers (`resource::host_texture`). Caller must attach `*piece_out` via `SetPrivateDataInterface`
// with `PIECE` and release its own reference (or release immediately on failure).
extern "C" HRESULT larp_d3d12ma_alloc_piece(
    Heaps* heaps, UINT64 size, UINT64 alignment, BOOL on_small, BOOL grow,
    ID3D12Heap** heap_out, UINT64* offset_out, IUnknown** piece_out, UINT32* how_out) {
    *heap_out = nullptr;
    *offset_out = 0;
    *piece_out = nullptr;
    *how_out = 0;
    if (!heaps || size == 0 || alignment == 0 || size > heaps->block) {
        return E_INVALIDARG;
    }
    D3D12_RESOURCE_ALLOCATION_INFO info = {};
    info.SizeInBytes = size;
    info.Alignment = alignment;
    const D3D12MA::ALLOCATION_FLAGS strat = d3d12ma_strategy_flag();
    D3D12MA::ALLOCATION_DESC in = {};
    in.CustomPool = heaps->pools[on_small ? 2 : 0];
    in.Flags = (grow ? D3D12MA::ALLOCATION_FLAG_NONE : D3D12MA::ALLOCATION_FLAG_NEVER_ALLOCATE) | strat;
    D3D12MA::Allocation* piece = nullptr;
    HRESULT hr = heaps->allocator->AllocateMemory(&in, &info, &piece);
    if (FAILED(hr) && !grow) {
        in.Flags = strat;
        hr = heaps->allocator->AllocateMemory(&in, &info, &piece);
        *how_out = 1;
    }
    if (FAILED(hr) || !piece) {
        return FAILED(hr) ? hr : E_FAIL;
    }
    *heap_out = piece->GetHeap();
    *offset_out = piece->GetOffset();
    *piece_out = piece;
    return S_OK;
}

// How many empty heaps each pool keeps instead of giving them back to the driver (the number is
// `crate::cardmem`'s word); the empty heaps of a pool past `count` go back now.
extern "C" void larp_d3d12ma_spares(Heaps* heaps, UINT64 count) {
    for (D3D12MA::Pool* pool : heaps->pools) pool->SetSpareBlocks(static_cast<size_t>(count));
}

// Queries current free bytes (`BlockBytes - AllocationBytes`) and empty 64 MiB block count
// for a single custom pool (`0` = default 64 KiB non-RT/DS, `1` = RT/DS, `2` = 4 KiB small).
// Thread-safe: `Pool::GetStatistics` and `Pool::GetEmptyBlockCount` acquire the pool's mutex.
extern "C" void larp_d3d12ma_pool_free(Heaps* heaps, UINT32 pool_idx, UINT64* free_bytes, UINT64* empty_blocks) {
    *free_bytes = 0;
    *empty_blocks = 0;
    if (!heaps || pool_idx >= 3 || !heaps->pools[pool_idx]) return;
    D3D12MA::Pool* pool = heaps->pools[pool_idx];
    D3D12MA::Statistics s = {};
    pool->GetStatistics(&s);
    *free_bytes = (s.BlockBytes >= s.AllocationBytes) ? (s.BlockBytes - s.AllocationBytes) : 0;
    *empty_blocks = static_cast<UINT64>(pool->GetEmptyBlockCount());
}

// Pre-warms one additional 64 MiB block in `pools[pool_idx]` (`0` or `2`) when the pool has
// fewer than `target_empty` empty blocks. The direct path prepares the heap before locking the pool
// to publish it. The control holds existing empty blocks plus one new full-block
// allocation briefly so D3D12MA creates one new heap, then immediately releases all temporary
// allocations so D3D12MA retains the new empty block (caller ensures `SetSpareBlocks >= target_empty`).
// Thread-safe: `Allocator::AllocateMemory`, `Pool::GetEmptyBlockCount`, and `Allocation::Release`
// all synchronize via D3D12MA's internal `BlockVector::m_Mutex`.
// Returns 1 if a new empty block was pre-warmed and retained, 0 if already at target,
// allocation failed, or D3D12MA immediately evicted the block on release.
extern "C" UINT32 larp_d3d12ma_prealloc_one(Heaps* heaps, UINT32 pool_idx, UINT32 target_empty, BOOL direct) {
    if (!heaps || (pool_idx != 0 && pool_idx != 2) || !heaps->pools[pool_idx] || heaps->block == 0 || target_empty == 0) {
        return 0;
    }
    D3D12MA::Pool* pool = heaps->pools[pool_idx];
    if (direct) return pool->PrewarmEmptyBlock(target_empty) ? 1 : 0;

    static constexpr UINT32 MAX_TARGET = 4;
    if (target_empty > MAX_TARGET) target_empty = MAX_TARGET;
    const size_t current_empty = pool->GetEmptyBlockCount();
    if (current_empty >= target_empty) {
        return 0;
    }
    const UINT32 need = static_cast<UINT32>(current_empty) + 1;
    if (need > MAX_TARGET) {
        return 0;
    }
    D3D12_RESOURCE_ALLOCATION_INFO info = {};
    info.SizeInBytes = heaps->block;
    info.Alignment = D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT;
    D3D12MA::ALLOCATION_DESC desc = {};
    desc.CustomPool = pool;
    desc.Flags = D3D12MA::ALLOCATION_FLAG_NONE;

    D3D12MA::Allocation* held[MAX_TARGET] = {};
    UINT32 count = 0;
    for (UINT32 i = 0; i < need; ++i) {
        D3D12MA::Allocation* piece = nullptr;
        if (FAILED(heaps->allocator->AllocateMemory(&desc, &info, &piece)) || !piece) {
            break;
        }
        held[count++] = piece;
    }
    for (UINT32 i = 0; i < count; ++i) {
        held[i]->Release();
    }
    return (count == need && pool->GetEmptyBlockCount() > current_empty) ? 1 : 0;
}

// SEH-guarded 4 KiB-stride read-only page toucher for post-prewarm working-set
// residency (`pipeline/make.rs`). Faults Standby pages back into hardware PTEs
// while remaining 100% immune to TOCTOU `0xc0000005` faults if another thread
// concurrently decommits or unmaps a page.
extern "C" size_t larp_seh_touch_pages(const void* base, size_t len) {
    if (!base || len == 0) {
        return 0;
    }
    const volatile unsigned char* p = static_cast<const volatile unsigned char*>(base);
    size_t off = 0;
    volatile unsigned char acc = 0;
#ifdef _MSC_VER
    __try {
        while (off < len) {
            acc = static_cast<unsigned char>(acc ^ p[off]);
            off += 4096;
        }
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return off;
    }
#else
    while (off < len) {
        acc = static_cast<unsigned char>(acc ^ p[off]);
        off += 4096;
    }
#endif
    (void)acc;
    return len;
}
