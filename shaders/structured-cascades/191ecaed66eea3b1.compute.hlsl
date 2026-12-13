// 191ecaed66eea3b1, compute: CS_ShadowRenderTiledCascades_9945271c_Wrapped. One group per tile of 16 x 16
// pixels in the title's tile list: the tile's word (table 0 +0x780, a typed buffer, at the index table 1
// +0x20 gives for the list plus the group) holds its x and y in tiles and 16 bits of flags. For each pixel
// inside the target (table 1 +0x80, dwords 0x44 and 0x48: width and height) the program reads the
// G-buffer and the depth (table 0 +0x680, +0x3c0, +0x560, +0x540, +0x320, +0x440), rebuilds the position
// and a normal, picks a shadow cascade, takes three compares against its shadow map (+0x360) and a march
// of depth samples, and writes two targets (table 0 +0x7e0: one value in all four channels, its square
// root; +0x7c0: four values). A tile with a pixel whose result is the mark -1 (0x7d94) gets bit 14 of
// its flag word set. What each value means is not read here beyond what the code does with it.
//
// The instruction addresses refer to the title's wave64 program. Each
// thread keeps that lane's vector registers, EXEC, VCC and mask bits.
// Forward skips become nested branches when the ranges are contained.
// A skip across a group barrier still uses live and a saved jump bit so
// all 256 threads reach the barrier. Vector writes keep an explicit EXEC
// test wherever reaching that instruction does not guarantee EXEC.
//
// The two paths after 0x101c perform the same shadow calculation. The
// second skips the facing test. Both use 0x1084 to 0x46ec here, including
// the contact depth march, which can stop at zero visibility. For
// the depth vote at 0x3f88 / 0x7610 they use disjoint sets of four words.
// Each word represents one 64-thread console wave within one path.
// Probe mode uses two uniform barriers to initialize and publish the votes.
// Outside probe mode both barriers and all shared accesses are unnecessary.
// The tile flag epilogue retains the original per-host-wave update.
//
//
// The interface is the translation's (README "The one rule"): user data b0 space0, 8 dwords (4: table 0,
// 5: table 1, 7: Other(260), the first group of this part of the dispatch); t252 and t253 space1; the
// immediate samplers s0..s4, numbered as the translation numbers them (each one's words below); views
// from the heap typed as the translation's handles. [numthreads(256, 1, 1)] as the translation; no
// [WaveSize]: nothing depends on it.
//
// Arithmetic as the translation does it (larp-shader emit/lower.rs): v_mul_legacy_f32 is mul_legacy
// (0 times anything is +0); v_fma_f32, v_fmac_f32, v_fmaak_f32 are mad; v_mad_f32 and v_madak_f32 a
// multiply then an add; v_max_f32 / v_min_f32 order -0 below +0 (vmax, vmin); v_med3_f32 gives the least
// of three with a NaN among them; v_rcp_f32 is 1 / x; v_fract_f32 never reaches 1.0; v_sin_f32 and
// v_cos_f32 take turns (sin_turns, cos_turns); a negated operand is -0.0 - x; the clamp modifier is
// saturate, after mul:2 / div:2; every float value is precise; v_cvt_* are the HLSL conversions.
//
// Float forms. v_max_f32 and v_min_f32 are the host's max and min (pmax, pmin) where the select for two
// zeros of opposite sign cannot be taken: one operand a nonzero constant (v_min_f32 at 0x23a8-0x25d4,
// 0x5a30-0x5c5c; v_max_f32 at 0x1aac, 0x234c, 0x2390, 0x5134, 0x59d4, 0x5a18), both an absolute value
// (0x1468, 0x1538, 0x157c, 0x15d8, 0x4af0, 0x4bc0, 0x4c04, 0x4c60), the same operand twice (0x35c, 0xae4,
// 0x1b1c, 0x51a4). v_max_f32 of 0 and x (0x122c, 0x1484, 0x1554, 0x15a8, 0x15fc, 0x1aec, 0x48b4, 0x4b0c,
// 0x4bdc, 0x4c30, 0x4c84, 0x5174) is max_zero: x > 0 ? x : +0, which is what the select and max give for
// -0, +0, a NaN and every other x. The other 24 v_max_f32, 10 v_min_f32 and 2 v_min3_f32 keep the select. v_med3_f32 at 0x13e8 and 0x4a70
// stays: its bounds (0x13b8, 0x13e0: a constant s88 times -0.5 and 0.5) are ordered only where s88 is
// positive, which the listing does not show.
// Views and bounds. Each view's list word (t252) is read once, at the start, and a raw view's shift
// (t253) with it; the table's list does not change within a dispatch. The constants the console reads
// again on one path are read once at the start too: table 1 +0x0 bytes 272-287 (0x1034, 0x1684, 0x2678,
// 0x2b1c; 0x4d0c, 0x5d00, 0x61a4) and table 1 +0xe0 bytes 80-111 (0x13c4, 0x1b14, 0x1bbc; 0x4a4c, 0x519c,
// 0x5244). What stays as translated: every slot clamped to 999999 (the heap's null slot); a constant
// view (table 1 +0xc0, +0xe0, +0x100, +0x120; table 0 +0x840, +0x860, +0x880, +0x8a0) read at its list
// word's offset in the heap view (606783) where the word's top bit is set, that offset plus the read's
// bounded to 2147483584; the index into t253 bounded to 2097151; the reads at an offset made from a
// lane's value (0xbfc, 0xc04, 0x1324, 0x1334, 0x14f0, 0x168c, 0x49ac, 0x49bc, 0x4b78, 0x4d14) with the wrap
// test of the offset plus the shift and the bound 2147483584; every typed element index (0xb8, 0xa4c,
// 0x7e44, 0x7e68) bounded to 134217727. Element strides of the views read by index (48, 32, 32, 4 and
// 16 bytes) are the translation's, from the program's resource list. Bounds gone, each where the
// listing gives the offset: the list read itself (its offset is below 2^29 by its arithmetic); the
// byte offset of every s_buffer_load, a constant of at most 1856, where it is not added to a list
// word's; the wrap test and the bound on a raw view's constant offset, and on the tile list's offset at
// 0xa4, at most 248 (0x98, 0xa0), plus a shift of at most 12; the second bound (999999) on the heap view
// at 0x30f0 and 0x6774, after min(offset >> 5, 606782); the bound 2147483584 on the index into t253, after
// its own bound 2097151.
//
// Not established:
// - v_mul_legacy_f32 (717) keeps its tests: where an operand can be infinite or NaN and whether the sign
//   of a zero product is read later were not traced.
// - The offsets made from a lane's value (above) were not traced to their sources; their bounds stay.
// - The results were not compared with the translation's or the console's by running either; the
//   statements were made from the listing and compiled.
// - v_rcp_f32, v_rsq_f32, v_sqrt_f32, v_log_f32, v_exp_f32, v_sin_f32, v_cos_f32 and the conversions are
//   the host's, which may differ from the console's in the last bits and out of range; the host's sampler
//   filters its own way.

// ---------------------------------------------------------------------------------------------------
// Bindings: the translation's interface (README "Bindings").

#include "../replace/view_heap_layout.hlsli"

cbuffer UserData : register(b0, space0) { uint4 ud[2]; };   // ud[1].x table 0, .y table 1, .w Other(260)

// The lists of host view slots the tables are read through, and the bytes (0, 4, 8, 12) the raw view at
// each slot begins before the console's view.
ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

// The immediate samplers, from the console's words (s[0:3] of each sample), numbered in the order the
// translation numbers them.
SamplerState samp_0 : register(s0, space0);               // 0x0, 0x00c00000, 0x18500000, 0 (table 0 +0x2c0)
SamplerState samp_1 : register(s1, space0);               // 0x92, 0x00c00000, 0x14500000, 0
SamplerState samp_2 : register(s2, space0);               // 0x92, 0x00c00000, 0x14000000, 0
SamplerComparisonState samp_3 : register(s3, space0);     // 0x3092, 0x00c00000, 0x18500000, 0 (the compares)
SamplerState samp_4 : register(s4, space0);               // 0x1b6, 0x00c00000, 0x14000000, 0
#define SAMPLER_00000000_00c00000_18500000_00000000 samp_0
#define SAMPLER_00000092_00c00000_14500000_00000000 samp_1
#define SAMPLER_00000092_00c00000_14000000_00000000 samp_2
#define SAMPLER_00003092_00c00000_18500000_00000000 samp_3
#define SAMPLER_000001b6_00c00000_14000000_00000000 samp_4

static const uint TITLE_SLOTS_END = TITLE_LIMIT;  // the null slot that ends the title's slots
static const uint MAX_BYTE = 2147483584u;     // the translation's bound on a raw byte offset
static const uint MAX_INDEX = 134217727u;     // and on a typed element index

// Four console waves per material path.
groupshared uint wave_flags[8];

// ---------------------------------------------------------------------------------------------------
// Views. A view is named by its table (0: user data 4, 1: user data 5) and the byte offset of its
// descriptor in the table, as the console loads it (s_load_dwordx4/x8 from s[4:5] or s[80:81]).

uint table_base(uint t) { return t == 0u ? ud[1].x : ud[1].y; }
// The word of the table's list for that descriptor (t252). No bound: the offset is below 2^29 by its
// arithmetic and the list's view is a bounded one.
uint list_word(uint t, uint b) { return table_lists.Load(((table_base(t) + b) >> 5u) << 2u); }
// The bytes (0, 4, 8, 12) the raw view at a slot begins before the console's view (t253, a root view:
// its index bounded).
uint view_shift(uint e) { return view_shifts.Load(min(e, 2097151u) << 2u); }

ByteAddressBuffer heap_bab(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Buffer<uint> heap_buffer(uint i) { Buffer<uint> r = ResourceDescriptorHeap[i]; return r; }
RWBuffer<float4> heap_rwbuffer(uint i) { RWBuffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_texture(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_texture_array(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_rwtexture(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }

// Where the dwords of a read through a buffer view lie: (the heap slot, the dword index of the first).
// e is the view's list word. A constant view (table 1 +0xc0, +0xe0, +0x100, +0x120; table 0 +0x840 ..
// +0x8a0): with the word's top bit set its constants lie in the heap view at the word's low bits times
// 16, else at byte 0 of the raw view at that slot. Every s_buffer_load in the program has a constant
// offset (at most 1856): the byte offset is bounded only where it is added to the word's.
uint2 cbv_at(uint e, uint off)
{
    bool placed = (e >> 31u) != 0u;
    return uint2(min(placed ? HEAP_VIEW_SLOT : e, NULL_SLOT), (placed ? min((e << 4u) + off, MAX_BYTE) : off) >> 2u);
}
// A constant view read by an element index (buffer_load idxen at 0x168c, 0x4d14): the byte offset rounded
// down to a dword, bounded.
uint2 cbv_at_index(uint e, uint off)
{
    bool placed = (e >> 31u) != 0u;
    return uint2(min(placed ? HEAP_VIEW_SLOT : e, NULL_SLOT), min((placed ? (e << 4u) : 0u) + (off & 0xfffffffcu), MAX_BYTE) >> 2u);
}
// A raw buffer view (table 1 +0x0, +0x20, +0x80; table 0 +0x60, +0x120, +0x140, +0x1e0, +0x220,
// +0x260), sh its shift. At a byte offset the listing bounds (a constant, at most 1856; the tile list's
// at 0x98-0xa0, at most 248): the offset plus the shift, which neither wraps nor reaches the bound.
uint2 raw_const(uint e, uint sh, uint off) { return uint2(min(e, NULL_SLOT), (off + sh) >> 2u); }
// At an offset made from a lane's value (buffer_load idxen): the wrap test and the bound as translated.
uint2 raw_at(uint e, uint sh, uint off)
{
    uint x = off + sh;
    return uint2(min(e, NULL_SLOT), min(x < sh ? off : x, MAX_BYTE) >> 2u);
}
uint view_dword(uint2 w, uint k) { return heap_bab(w.x).Load((w.y + k) << 2u); }

// The element strides of the views read by index, as the translation takes them.
static const uint STRIDE_0_260 = 48u, STRIDE_0_60 = 32u, STRIDE_0_1e0 = 32u, STRIDE_0_220 = 4u, STRIDE_1_e0 = 16u;

// Typed views: table 0 +0xa0 (read), +0x780 (read and written).
uint typed_x(uint e, uint i) { return heap_buffer(min(e, NULL_SLOT)).Load(min(i, MAX_INDEX)); }
uint typed_rw_x(uint e, uint i) { return asuint(heap_rwbuffer(min(e, NULL_SLOT))[min(i, MAX_INDEX)].x); }
void typed_rw_store(uint e, uint i, uint w) { heap_rwbuffer(min(e, NULL_SLOT))[min(i, MAX_INDEX)] = asfloat(uint4(w, w, w, w)); }

// Textures from a table, and from the heap at a byte offset the code computes (s_load from s[6:7] at
// 0x30f0, 0x6774: a constant of table 0 +0x880 shifted left 5 at 0x30ec, 0x6770): one bound on the slot.
Texture2D<float4> tex(uint e) { return heap_texture(min(e, NULL_SLOT)); }
Texture2DArray<float4> tex_array(uint e) { return heap_texture_array(min(e, NULL_SLOT)); }
RWTexture2D<float4> rwtex(uint e) { return heap_rwtexture(min(e, NULL_SLOT)); }
Texture2D<float4> heap_tex(uint x) { return heap_texture(min(x >> 5u, TITLE_SLOTS_END)); }

// ---------------------------------------------------------------------------------------------------
// The console's operations, as the translation computes them (larp-shader emit/lower.rs).

float fadd(float a, float b) { precise float r = a + b; return r; }
float fsub(float a, float b) { precise float r = a - b; return r; }
float fmul(float a, float b) { precise float r = a * b; return r; }
float fneg(float a) { precise float r = -0.0f - a; return r; }
float fmad(float a, float b, float c) { precise float r = mad(a, b, c); return r; }
// v_mul_legacy_f32: 0 times anything is +0.
float mul_legacy(float a, float b) { precise float p = a * b; return (a == 0.0f || b == 0.0f) ? 0.0f : p; }
// v_max_f32 / v_min_f32: -0 orders below +0.
float vmax(float a, float b)
{
    precise float r = max(a, b);
    uint ia = asuint(a), ib = asuint(b);
    return ((ia | ib) & 0x7fffffffu) == 0u ? asfloat(ia & ib) : r;
}
float vmin(float a, float b)
{
    precise float r = min(a, b);
    uint ia = asuint(a), ib = asuint(b);
    return ((ia | ib) & 0x7fffffffu) == 0u ? asfloat(ia | ib) : r;
}
// Where the two zeros of opposite sign cannot both come (0x...: the header, "Float forms").
float pmax(float a, float b) { precise float r = max(a, b); return r; }
float pmin(float a, float b) { precise float r = min(a, b); return r; }
// v_max_f32 of +0 and x: +0 for -0, +0, a NaN and every x below 0.
float max_zero(float x) { precise float r = x > 0.0f ? x : 0.0f; return r; }
bool is_nan(float x) { return (asuint(x) & 0x7fffffffu) > 0x7f800000u; }
// v_med3_f32: with a NaN among them, the least of the three.
float med3_f32(float a, float b, float c)
{
    precise float lo = min(a, b);
    precise float hi = max(a, b);
    precise float median = max(lo, min(hi, c));
    precise float least = min(lo, c);
    return (is_nan(a) || is_nan(b) || is_nan(c)) ? least : median;
}
float rcp_(float a) { precise float r = 1.0f / a; return r; }
float rsq_(float a) { precise float r = rsqrt(a); return r; }
float sqrt_(float a) { precise float r = sqrt(a); return r; }
float exp2_(float a) { precise float r = exp2(a); return r; }
float log2_(float a) { precise float r = log2(a); return r; }
float trunc_(float a) { precise float r = trunc(a); return r; }
// v_fract_f32: never 1.0.
float fract_(float a) { precise float r = frac(a); return r >= 1.0f ? asfloat(0x3f7fffffu) : r; }
// v_sin_f32 / v_cos_f32 of an angle in turns.
float sin_turns(float x)
{
    precise float part = (x == 0.0f) ? x : x - round(x);
    precise float r = sin(part * 6.28318548f);
    return abs(part) == 0.5f ? 0.0f : r;
}
float cos_turns(float x)
{
    precise float part = (x == 0.0f) ? x : x - round(x);
    precise float r = cos(part * 6.28318548f);
    return abs(part) == 0.25f ? 0.0f : r;
}
uint bfe_u32(uint a, uint off, uint w)
{
    uint m = w >= 32u ? 0xffffffffu : ((1u << (w & 31u)) - 1u);
    return (a >> (off & 31u)) & m;
}
int med3_i32_(int a, int b, int c) { int lo = min(a, b), hi = max(a, b); return max(lo, min(hi, c)); }
uint med3_i32(uint a, uint b, uint c) { return uint(med3_i32_(int(a), int(b), int(c))); }
uint mul_hi_u32(uint a, uint b) { return uint((uint64_t(a) * uint64_t(b)) >> 32u); }

// Contact shadows (0x30ac..0x4688). All instructions use precise helpers.
// Keep operand order, including the reversed FMAs in the last eight taps.
struct ContactRay {
    float x, y, z, dx, dy, dz, t;
};
struct ContactMaterial {
    float thick, scale, jitter;
    float opacityNeg, opacityPos, biasNeg, biasPos, farDepth;
    bool relative;
};

struct ContactSample {
    float depth, z, t;
};

float evaluate_contact(ContactMaterial mat, ContactSample s, bool tail, bool reverse)
{
    float depth = s.depth, z = s.z, t = s.t;
    bool neg = depth < 0.0f;
    float ad = abs(depth);
    float opacity = neg ? mat.opacityNeg : mat.opacityPos;
    if (mat.relative) {
        float bias = neg ? mat.biasNeg : mat.biasPos;
        float limit = mul_legacy(bias, fsub(mat.farDepth, ad));
        float w = ad < z ? 0.0f : -1.0f;
        float vis = tail ? fmad(opacity, w, 1.0f) : fmad(w, opacity, 1.0f);
        return fsub(mat.farDepth, z) < limit ? vis : 1.0f;
    }
    float a = reverse ? t : mat.thick;
    float b = reverse ? mat.thick : t;
    float dist = abs(fsub(fmad(a, b, z), ad));
    return dist < mul_legacy(a, b) ? fsub(1.0f, opacity) : 1.0f;
}

void contact_step(inout ContactRay ray, float scale, bool probeMode)
{
    ray.x = fadd(ray.x, ray.dx);
    ray.y = fadd(ray.y, ray.dy);
    ray.z = fadd(ray.z, ray.dz);
    ray.dx = probeMode ? fmul(scale, ray.dx) : mul_legacy(ray.dx, scale);
    ray.dy = probeMode ? fmul(scale, ray.dy) : mul_legacy(ray.dy, scale);
    ray.dz = probeMode ? fmul(scale, ray.dz) : mul_legacy(ray.dz, scale);
    ray.t = probeMode ? fmul(scale, ray.t) : mul_legacy(ray.t, scale);
}

ContactSample contact_sample(Texture2D<float4> depthTex, ContactRay ray, float jitter)
{
    float u = fmad(ray.dx, jitter, ray.x);
    float v = fmad(ray.dy, jitter, ray.y);
    ContactSample s;
    s.depth = depthTex.SampleLevel(samp_4, float2(u, v), 0.0f).x;
    s.z = fmad(ray.dz, jitter, ray.z);
    s.t = ray.t;
    return s;
}


[numthreads(256, 1, 1)]
void main(uint3 group_id : SV_GroupID, uint gi : SV_GroupIndex)
{
    ContactRay ray = (ContactRay)0;
    ContactMaterial mat = (ContactMaterial)0;
    float visibility = 0.0f;
    // The console's registers (the header: "The code").
    uint v0 = 0u, v1 = 0u, v2 = 0u, v3 = 0u, v4 = 0u, v5 = 0u, v6 = 0u, v7 = 0u, v8 = 0u, v9 = 0u, v10 = 0u,
        v11 = 0u, v12 = 0u, v13 = 0u, v14 = 0u, v15 = 0u, v16 = 0u, v17 = 0u, v18 = 0u, v19 = 0u, v20 = 0u,
        v21 = 0u, v22 = 0u, v23 = 0u, v24 = 0u, v25 = 0u, v26 = 0u, v27 = 0u, v28 = 0u, v29 = 0u, v30 = 0u,
        v31 = 0u, v32 = 0u, v33 = 0u, v34 = 0u, v35 = 0u, v36 = 0u, v37 = 0u, v38 = 0u, v39 = 0u, v40 = 0u,
        v41 = 0u, v42 = 0u, v43 = 0u, v44 = 0u, v45 = 0u, v46 = 0u, v47 = 0u, v48 = 0u, v49 = 0u, v50 = 0u,
        v51 = 0u, v52 = 0u, v53 = 0u, v54 = 0u, v55 = 0u;
    uint s0 = 0u, s1 = 0u, s2 = 0u, s3 = 0u, s7 = 0u, s8 = 0u, s9 = 0u, s10 = 0u, s11 = 0u, s12 = 0u, s13 = 0u,
        s14 = 0u, s15 = 0u, s16 = 0u, s17 = 0u, s18 = 0u, s19 = 0u, s20 = 0u, s21 = 0u, s22 = 0u, s23 = 0u,
        s24 = 0u, s25 = 0u, s26 = 0u, s27 = 0u, s28 = 0u, s29 = 0u, s30 = 0u, s31 = 0u, s32 = 0u, s33 = 0u,
        s34 = 0u, s35 = 0u, s36 = 0u, s37 = 0u, s38 = 0u, s39 = 0u, s40 = 0u, s41 = 0u, s42 = 0u, s43 = 0u,
        s44 = 0u, s45 = 0u, s46 = 0u, s47 = 0u, s48 = 0u, s49 = 0u, s50 = 0u, s51 = 0u, s52 = 0u, s53 = 0u,
        s54 = 0u, s55 = 0u, s56 = 0u, s57 = 0u, s58 = 0u, s59 = 0u, s64 = 0u, s65 = 0u, s66 = 0u, s67 = 0u,
        s68 = 0u, s69 = 0u, s70 = 0u, s71 = 0u, s74 = 0u, s82 = 0u, s83 = 0u, s84 = 0u, s85 = 0u, s86 = 0u,
        s87 = 0u, s88 = 0u, s89 = 0u;
    bool m0 = false, m2 = false, m6 = false, m8 = false, m10 = false, m12 = false, m14 = false, m16 = false,
        m18 = false, m20 = false, m22 = false, m24 = false, m26 = false, m28 = false, m30 = false, m32 = false,
        m34 = false, m36 = false, m38 = false, m40 = false, m42 = false, m44 = false, m46 = false, m48 = false,
        m50 = false, m52 = false, m54 = false, m56 = false, m58 = false, m60 = false, m62 = false, m66 = false,
        m68 = false, m72 = false, m76 = false, m78 = false, m82 = false, m84 = false;
    bool ex = true, vcc = false, scc = false, live = true;
    bool j_02648 = false, j_02658 = false, j_02a6c = false, j_02a74 = false, j_02aa0 = false,
        j_02ab0 = false, j_046b4 = false, j_046f0 = false, j_046f4 = false,
        j_07d78 = false, j_07e70 = false;

    // The list words of the views (table, byte offset of the descriptor), each read once.
    uint e_0_60 = list_word(0u, 0x60u);
    uint e_0_a0 = list_word(0u, 0xa0u);
    uint e_0_120 = list_word(0u, 0x120u);
    uint e_0_140 = list_word(0u, 0x140u);
    uint e_0_1e0 = list_word(0u, 0x1e0u);
    uint e_0_220 = list_word(0u, 0x220u);
    uint e_0_260 = list_word(0u, 0x260u);
    uint e_0_2c0 = list_word(0u, 0x2c0u);
    uint e_0_320 = list_word(0u, 0x320u);
    uint e_0_340 = list_word(0u, 0x340u);
    uint e_0_360 = list_word(0u, 0x360u);
    uint e_0_380 = list_word(0u, 0x380u);
    uint e_0_3c0 = list_word(0u, 0x3c0u);
    uint e_0_3e0 = list_word(0u, 0x3e0u);
    uint e_0_420 = list_word(0u, 0x420u);
    uint e_0_440 = list_word(0u, 0x440u);
    uint e_0_480 = list_word(0u, 0x480u);
    uint e_0_4a0 = list_word(0u, 0x4a0u);
    uint e_0_4c0 = list_word(0u, 0x4c0u);
    uint e_0_4e0 = list_word(0u, 0x4e0u);
    uint e_0_520 = list_word(0u, 0x520u);
    uint e_0_540 = list_word(0u, 0x540u);
    uint e_0_560 = list_word(0u, 0x560u);
    uint e_0_5e0 = list_word(0u, 0x5e0u);
    uint e_0_680 = list_word(0u, 0x680u);
    uint e_0_6a0 = list_word(0u, 0x6a0u);
    uint e_0_6e0 = list_word(0u, 0x6e0u);
    uint e_0_720 = list_word(0u, 0x720u);
    uint e_0_740 = list_word(0u, 0x740u);
    uint e_0_760 = list_word(0u, 0x760u);
    uint e_0_780 = list_word(0u, 0x780u);
    uint e_0_7c0 = list_word(0u, 0x7c0u);
    uint e_0_7e0 = list_word(0u, 0x7e0u);
    uint e_0_840 = list_word(0u, 0x840u);
    uint e_0_860 = list_word(0u, 0x860u);
    uint e_0_880 = list_word(0u, 0x880u);
    uint e_0_8a0 = list_word(0u, 0x8a0u);
    uint e_1_0 = list_word(1u, 0x0u);
    uint e_1_20 = list_word(1u, 0x20u);
    uint e_1_80 = list_word(1u, 0x80u);
    uint e_1_c0 = list_word(1u, 0xc0u);
    uint e_1_e0 = list_word(1u, 0xe0u);
    uint e_1_100 = list_word(1u, 0x100u);
    uint e_1_120 = list_word(1u, 0x120u);
    uint sh_0_60 = view_shift(e_0_60);
    uint sh_0_120 = view_shift(e_0_120);
    uint sh_0_140 = view_shift(e_0_140);
    uint sh_0_1e0 = view_shift(e_0_1e0);
    uint sh_0_220 = view_shift(e_0_220);
    uint sh_0_260 = view_shift(e_0_260);
    uint sh_1_0 = view_shift(e_1_0);
    uint sh_1_20 = view_shift(e_1_20);
    uint sh_1_80 = view_shift(e_1_80);
    Texture2D<float4> tex_heap01 = heap_tex(view_dword(cbv_at(e_0_880, 536u), 0u) << 5u);

    // table 1 +0x0 dwords 272..287 (0x1034, 0x1684, 0x2678, 0x2b1c; 0x4d0c, 0x5d00, 0x61a4)
    uint2 w_c_1_0_272 = raw_const(e_1_0, sh_1_0, 272u);
    uint c_1_0_272_0 = view_dword(w_c_1_0_272, 0u);
    uint c_1_0_272_1 = view_dword(w_c_1_0_272, 1u);
    uint c_1_0_272_2 = view_dword(w_c_1_0_272, 2u);
    uint c_1_0_272_3 = view_dword(w_c_1_0_272, 3u);
    // table 1 +0xe0 dwords 80..111 (0x13c4, 0x1b14, 0x1bbc; 0x4a4c, 0x519c, 0x5244)
    uint2 w_c_1_e0_80 = cbv_at(e_1_e0, 80u);
    uint c_1_e0_80_0 = view_dword(w_c_1_e0_80, 0u);
    uint c_1_e0_80_1 = view_dword(w_c_1_e0_80, 1u);
    uint c_1_e0_80_2 = view_dword(w_c_1_e0_80, 2u);
    uint c_1_e0_80_3 = view_dword(w_c_1_e0_80, 3u);
    uint c_1_e0_80_4 = view_dword(w_c_1_e0_80, 4u);
    uint c_1_e0_80_5 = view_dword(w_c_1_e0_80, 5u);
    uint c_1_e0_80_6 = view_dword(w_c_1_e0_80, 6u);
    uint c_1_e0_80_7 = view_dword(w_c_1_e0_80, 7u);

    // ---- 0x00-0x110: the tile. The console's first lane reads it and passes it to the wave
    // (v_readfirstlane at 0xc4, 0x104-0x10c); its address is the same for every thread, which reads it
    // itself. ----
    v0 = gi & 15u;                                    // the console's thread id x
    v1 = gi >> 4u;                                    // and y (the group is 16 x 16)
    v5 = gi & 63u;                                    // v_mbcnt (0x34, 0x50): the lane in its console wave
    {
        uint group = group_id.x + ud[1].w;            // s7 (0x48), with Other(260)
        uint2 w0 = cbv_at(e_1_c0, 0u);             // 0x7c
        uint k = (view_dword(w0, 0u) & 31u) << 3u;    // 0x98, 0xa0
        uint2 w1 = raw_const(e_1_20, sh_1_20, k);              // 0xa4
        uint tile = typed_rw_x(e_0_780, view_dword(w1, 0u) + group); // 0xb0, 0xb8
        s87 = (tile & 0xffu) << 4u;                   // 0xc8, 0xe4: x of the tile's first pixel
        s86 = ((tile >> 8u) & 0xffu) << 4u;           // 0xd0, 0xe0: its y
        s85 = tile >> 16u;                            // 0xd8: the tile's flags
    }

    // All lanes read the same immutable constant. 0x2e48 and 0x2e80
    // differ only by the optional clear of bit 4, so bits 5 (probe)
    // and 9 (depth test) are uniform even on lanes skipping the march.
    uint contactFlags = view_dword(cbv_at(e_1_120, 252u), 0u);
    bool probeMode = (contactFlags & 32u) != 0u;
    if (probeMode) {
        if (gi < 8u) wave_flags[gi] = 0u;
        GroupMemoryBarrierWithGroupSync();
    }

    if (live) {
        { uint2 w = raw_const(e_1_80, sh_1_80, 68u); s64 = view_dword(w, 0u); s65 = view_dword(w, 1u); s66 = view_dword(w, 2u); s67 = view_dword(w, 3u); } // 000fc
        s7 = 0x0u; // 00110
        v0 = s87 + v0; // 00114
        v1 = s86 + v1; // 00118
        v3 = asuint(float(v0)); // 0011c
        v4 = asuint(float(v1)); // 00120
        vcc = ex && (asfloat(s64) > asfloat(v3)); // 00128
        m0 = ex && (asfloat(s65) > asfloat(v4)); // 0012c
        m0 = vcc && m0; scc = m0; // 00134
        { bool t = m0; m0 = ex; ex = ex && t; scc = ex; } // 00138
        j_07e70 = j_07e70 || (!ex); live = !(!ex); // 0013c
    }
    if (live) {
        v24 = asuint(float(int(v0))); // 00158
        v29 = asuint(float(int(v1))); // 0015c
        v2 = asuint(fadd(0.5f, asfloat(v24))); // 00178
        v22 = uint(asfloat(v24)); // 0017c
        v21 = uint(asfloat(v29)); // 00180
        v7 = asuint(mul_legacy(asfloat(s66), asfloat(v2))); // 00194
        v3 = asuint(fadd(0.5f, asfloat(v29))); // 001a0
        s88 = s85 & 0x2004u; scc = s88 != 0u; // 001a4
        s84 = 0x40b84a12u; // 001ac
        v8 = asuint(fmad(asfloat(v7), 2.0f, -1.0f)); // 001b4
        scc = s88 == 0x0u; // 001bc
        v9 = asuint(mul_legacy(asfloat(s67), asfloat(v3))); // 001c0
        { uint2 w = cbv_at(e_1_e0, 32u); s68 = view_dword(w, 0u); s69 = view_dword(w, 1u); s70 = view_dword(w, 2u); s71 = view_dword(w, 3u); } // 001c8
        { float4 t = tex(e_0_680).Load(int3(uint2(v22, v21), 0)); v40 = asuint(t.x); v41 = asuint(t.y); v42 = asuint(t.z); v43 = asuint(t.w); } // 001d0
        { uint2 w = cbv_at(e_1_120, 32u); s0 = view_dword(w, 0u); s1 = view_dword(w, 1u); s2 = view_dword(w, 2u); s3 = view_dword(w, 3u); } // 001dc
        { uint2 w = cbv_at(e_1_120, 64u); s82 = view_dword(w, 0u); s83 = view_dword(w, 1u); } // 001e4
        { float4 t = tex(e_0_3c0).Load(int3(uint2(v22, v21), 0)); v2 = asuint(t.w); } // 001ec
        { float4 t = tex(e_0_560).Load(int3(uint2(v22, v21), 0)); v37 = asuint(t.x); v38 = asuint(t.z); v39 = asuint(t.w); } // 001f8
        { float4 t = tex(e_0_540).Load(int3(uint2(v22, v21), 0)); v6 = asuint(t.x); } // 00204
        { uint2 w = cbv_at(e_1_120, 0u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); s20 = view_dword(w, 4u); s21 = view_dword(w, 5u); s22 = view_dword(w, 6u); s23 = view_dword(w, 7u); } // 00214
        { uint2 w = cbv_at(e_1_e0, 0u); s8 = view_dword(w, 0u); s9 = view_dword(w, 1u); s10 = view_dword(w, 2u); s11 = view_dword(w, 3u); s12 = view_dword(w, 4u); s13 = view_dword(w, 5u); s14 = view_dword(w, 6u); s15 = view_dword(w, 7u); } // 0021c
        v10 = asuint(fmad(asfloat(v9), -2.0f, 1.0f)); // 00224
        { uint2 w = raw_const(e_0_140, sh_0_140, 308u); s88 = view_dword(w, 0u); } // 0022c
        { float4 t = tex(e_0_320).Load(int3(uint2(v22, v21), 0)); v13 = asuint(t.y); } // 00234
        m76 = scc ? ex : false; // 00240
        { float4 t = tex(e_0_440).Load(int3(uint2(v22, v21), 0)); v3 = asuint(t.y); v4 = asuint(t.z); v5 = asuint(t.w); } // 00244
        s3 = s85 & 0x8u; scc = s3 != 0u; // 00254
        scc = s3 == 0x0u; // 00258
        m72 = scc ? ex : false; // 0025c
        v8 = asuint(fadd(asfloat(s82), asfloat(v8))); // 00260
        v10 = asuint(fadd(asfloat(s83), asfloat(v10))); // 00264
        v8 = asuint(mul_legacy(asfloat(s19), asfloat(v8))); // 00268
        v10 = asuint(mul_legacy(asfloat(s23), asfloat(v10))); // 0026c
        v15 = asuint(mul_legacy(asfloat(s16), asfloat(v8))); // 00270
        v16 = asuint(mul_legacy(asfloat(s17), asfloat(v8))); // 00274
        v8 = asuint(mul_legacy(asfloat(s18), asfloat(v8))); // 00278
        v15 = asuint(fmad(asfloat(s20), asfloat(v10), asfloat(v15))); // 0027c
        v16 = asuint(fmad(asfloat(s21), asfloat(v10), asfloat(v16))); // 00280
        v8 = asuint(fmad(asfloat(s22), asfloat(v10), asfloat(v8))); // 00284
        v28 = asuint(fsub(asfloat(v15), asfloat(s0))); // 00288
        v25 = asuint(fsub(asfloat(v16), asfloat(s1))); // 0028c
        v26 = asuint(fsub(asfloat(v8), asfloat(s2))); // 00290
        m0 = ex; // 00294
        v31 = asuint(mul_legacy(asfloat(s8), asfloat(v28))); // 00298
        v32 = asuint(mul_legacy(asfloat(s9), asfloat(v28))); // 0029c
        v33 = asuint(mul_legacy(asfloat(s10), asfloat(v28))); // 002a0
        v31 = asuint(fmad(asfloat(s12), asfloat(v25), asfloat(v31))); // 002a4
        v32 = asuint(fmad(asfloat(s13), asfloat(v25), asfloat(v32))); // 002a8
        v33 = asuint(fmad(asfloat(s14), asfloat(v25), asfloat(v33))); // 002ac
        v31 = asuint(fmad(asfloat(s68), asfloat(v26), asfloat(v31))); // 002b0
        v32 = asuint(fmad(asfloat(s69), asfloat(v26), asfloat(v32))); // 002b4
        v33 = asuint(fmad(asfloat(s70), asfloat(v26), asfloat(v33))); // 002b8
        v11 = asuint(mul_legacy(255.0f, asfloat(v41))); // 002c0
        v12 = asuint(mul_legacy(255.0f, asfloat(v42))); // 002c8
        v14 = asuint(mul_legacy(255.0f, asfloat(v43))); // 002d0
        v2 = asuint(mul_legacy(255.0f, asfloat(v2))); // 002dc
        v15 = asuint(fmad(asfloat(v37), asfloat(s84), -2.879521f)); // 002e8
        v11 = uint(asfloat(v11)); // 002f4
        v12 = uint(asfloat(v12)); // 002f8
        v14 = uint(asfloat(v14)); // 002fc
        v16 = asuint(mul_legacy(255.0f, asfloat(v38))); // 00300
        v11 = (v12 << (0x8u & 31u)) | v11; // 00308
        v12 = (v14 << (0x10u & 31u)) | v11; // 00310
        v11 = 0xfffu & v11; // 00318
        v12 = bfe_u32(v12, 0xcu, 0xcu); // 00320
        v11 = asuint(float(v11)); // 00328
        v12 = asuint(float(v12)); // 0032c
        v11 = asuint(fmad(0.000488400517f, asfloat(v11), -1.0f)); // 00330
        v12 = asuint(fmad(0.000488400517f, asfloat(v12), -1.0f)); // 0033c
        v14 = asuint(fsub(1.0f, abs(asfloat(v11)))); // 00348
        vcc = ex && (0.0f <= asfloat(v12)); // 00350
        v20 = asuint(fsub(asfloat(v14), abs(asfloat(v12)))); // 00354
        v17 = asuint(saturate(pmax(fneg(asfloat(v20)), fneg(asfloat(v20))))); // 0035c
        v10 = vcc ? asuint(fneg(asfloat(v17))) : asuint(asfloat(v17)); // 00364
        vcc = ex && (0.0f <= asfloat(v11)); // 0036c
        v19 = asuint(fadd(asfloat(v10), asfloat(v12))); // 00370
        v18 = vcc ? asuint(fneg(asfloat(v17))) : asuint(asfloat(v17)); // 00374
        v12 = asuint(fmad(asfloat(v37), 2.0f, -1.0f)); // 0037c
        v17 = asuint(mul_legacy(255.0f, asfloat(v39))); // 00384
        v8 = asuint(fadd(asfloat(v18), asfloat(v11))); // 0038c
        v11 = asuint(mul_legacy(asfloat(v19), asfloat(v19))); // 00390
        v12 = asuint(mul_legacy(asfloat(v15), abs(asfloat(v12)))); // 00394
        v15 = uint(asfloat(v16)); // 0039c
        v16 = uint(asfloat(v17)); // 003a0
        v17 = 0x0u; // 003a4
        v11 = asuint(fmad(asfloat(v8), asfloat(v8), asfloat(v11))); // 003a8
        v35 = asuint(mul_legacy(asfloat(s88), asfloat(v12))); // 003ac
        v30 = (v16 << (0x8u & 31u)) | v15; // 003b0
        v11 = asuint(fmad(asfloat(v20), asfloat(v20), asfloat(v11))); // 003b8
        v18 = asuint(rsq_(asfloat(v11))); // 003bc
        v11 = uint(asfloat(v2)); // 003c0
        v2 = 0x7fffffffu & v6; // 003c8
        v27 = 0x1fu & v11; // 003d0
        v11 = asuint(mul_legacy(asfloat(v8), asfloat(v18))); // 003d4
        v12 = asuint(mul_legacy(asfloat(v19), asfloat(v18))); // 003d8
        v10 = asuint(mul_legacy(asfloat(v18), asfloat(v20))); // 003dc
        ex = ex && (0x0u != v27); // 003e0
        if (ex) { // 003e4
            v17 = 0x1u; // 003e8
            m2 = ex; // 003ec
            ex = ex && (0x1u != v27); // 003f0
            if (ex) { // 003f4
                v17 = 0x4u; // 003f8
                m8 = ex; // 003fc
                ex = ex && (0x2u != v27); // 00400
                if (ex) { // 00404
                    v17 = 0x2u; // 00408
                    m10 = ex; // 0040c
                    ex = ex && (0x3u != v27); // 00410
                    if (ex) { // 00414
                        v17 = 0x40u; // 00418
                        m12 = ex; // 0041c
                        ex = ex && (0x4u != v27); // 00420
                        if (ex) { // 00424
                            v17 = 0x10u; // 00428
                            m14 = ex; // 0042c
                            ex = ex && (0x5u != v27); // 00430
                            if (ex) { // 00434
                                v17 = 0x80u; // 00438
                                m16 = ex; // 00440
                                ex = ex && (0x6u != v27); // 00444
                                if (ex) { // 00448
                                    v17 = 0x8u; // 0044c
                                    m18 = ex; // 00450
                                    ex = ex && (0x7u != v27); // 00454
                                    if (ex) { // 00458
                                        v17 = 0x1000u; // 0045c
                                        m20 = ex; // 00464
                                        ex = ex && (0x8u != v27); // 00468
                                        if (ex) { // 0046c
                                            v17 = 0x200u; // 00470
                                            m22 = ex; // 00478
                                            ex = ex && (0x9u != v27); // 0047c
                                            if (ex) { // 00480
                                                v17 = 0x4000u; // 00484
                                                m24 = ex; // 0048c
                                                ex = ex && (0xau != v27); // 00490
                                                if (ex) { // 00494
                                                    v17 = 0x8000u; // 00498
                                                    m26 = ex; // 004a0
                                                    ex = ex && (0xbu != v27); // 004a4
                                                    if (ex) { // 004a8
                                                        v17 = 0x18000u; // 004ac
                                                        m28 = ex; // 004b4
                                                        ex = ex && (0xcu != v27); // 004b8
                                                        if (ex) { // 004bc
                                                            v17 = 0x40000u; // 004c0
                                                            m30 = ex; // 004c8
                                                            ex = ex && (0x1cu != v27); // 004cc
                                                            if (ex) { // 004d0
                                                                v17 = 0x2020u; // 004d4
                                                                m32 = ex; // 004dc
                                                                ex = ex && (0x1du != v27); // 004e0
                                                                if (ex) { // 004e4
                                                                    v17 = 0x5u; // 004e8
                                                                    m34 = ex; // 004ec
                                                                    ex = ex && (0xdu != v27); // 004f0
                                                                    if (ex) { // 004f4
                                                                        v17 = 0x8001u; // 004f8
                                                                        m36 = ex; // 00500
                                                                        ex = ex && (0xeu != v27); // 00504
                                                                        if (ex) { // 00508
                                                                            v17 = 0x18001u; // 0050c
                                                                            m38 = ex; // 00514
                                                                            ex = ex && (0xfu != v27); // 00518
                                                                            if (ex) { // 0051c
                                                                                v17 = 0x3u; // 00520
                                                                                m40 = ex; // 00524
                                                                                ex = ex && (0x10u != v27); // 00528
                                                                                if (ex) { // 0052c
                                                                                    v17 = 0x1001u; // 00530
                                                                                    m42 = ex; // 00538
                                                                                    ex = ex && (0x11u != v27); // 0053c
                                                                                    if (ex) { // 00540
                                                                                        v17 = 0xcu; // 00544
                                                                                        m44 = ex; // 00548
                                                                                        ex = ex && (0x12u != v27); // 0054c
                                                                                        if (ex) { // 00550
                                                                                            v17 = 0x2cu; // 00554
                                                                                            m46 = ex; // 00558
                                                                                            ex = ex && (0x13u != v27); // 0055c
                                                                                            if (ex) { // 00560
                                                                                                v17 = 0xau; // 00564
                                                                                                m48 = ex; // 00568
                                                                                                ex = ex && (0x14u != v27); // 0056c
                                                                                                if (ex) { // 00570
                                                                                                    v17 = 0x422u; // 00574
                                                                                                    m50 = ex; // 0057c
                                                                                                    ex = ex && (0x15u != v27); // 00580
                                                                                                    if (ex) { // 00584
                                                                                                        v17 = 0x622u; // 00588
                                                                                                        m52 = ex; // 00590
                                                                                                        ex = ex && (0x16u != v27); // 00594
                                                                                                        if (ex) { // 00598
                                                                                                            v17 = 0x240u; // 0059c
                                                                                                            m54 = ex; // 005a4
                                                                                                            ex = ex && (0x17u != v27); // 005a8
                                                                                                            if (ex) { // 005ac
                                                                                                                v17 = 0x8040u; // 005b0
                                                                                                                m56 = ex; // 005b8
                                                                                                                ex = ex && (0x18u != v27); // 005bc
                                                                                                                if (ex) v17 = 0x8200u; // 005c0
                                                                                                                m58 = ex; // 005c8
                                                                                                                ex = ex && (0x19u != v27); // 005cc
                                                                                                                vcc = ex && (0x1bu == v27); // 005d0
                                                                                                                if (ex) v6 = vcc ? 0x21010u : 0x0u; // 005d4
                                                                                                                vcc = ex && (0x1au != v27); // 005e0
                                                                                                                if (ex) v17 = vcc ? v6 : 0x21000u; // 005e4
                                                                                                            }
                                                                                                        }
                                                                                                    }
                                                                                                }
                                                                                            }
                                                                                        }
                                                                                    }
                                                                                }
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        ex = m0; // 005ec
        v8 = asuint(fadd(asfloat(s64), -1.0f)); // 005f0
        v6 = asuint(float(int(v22))); // 005f8
        v14 = asuint(fadd(asfloat(s65), -1.0f)); // 00604
        v38 = v5; // 00610
        v23 = uint(int(asfloat(v8))); // 00614
        vcc = ex && (asfloat(v6) == asfloat(v8)); // 00618
        v6 = asuint(fmul(fadd(asfloat(v6), 0.5f), 2.0f)); // 0061c
        v15 = uint(int(asfloat(v14))); // 00624
        m24 = ex; // 00628
        v8 = med3_i32(v22, 0x0u, v23); // 0062c
        v18 = vcc ? 0xffffffffu : 0x1u; // 00634
        v6 = asuint(fmad(asfloat(v6), asfloat(s66), -1.0f)); // 0063c
        v20 = med3_i32(v21, 0x0u, v15); // 00644
        v16 = v18 + v22; // 0064c
        v19 = med3_i32(v16, 0x0u, v23); // 00650
        { float4 t = tex(e_0_540).Load(int3(uint2(v19, v20), 0)); v16 = asuint(t.x); } // 0065c
        v19 = asuint(float(int(v21))); // 00664
        vcc = ex && (asfloat(v19) == asfloat(v14)); // 00668
        v20 = vcc ? 0xffffffffu : 0x1u; // 0066c
        v14 = v20 + v21; // 00674
        vcc = ex && (v18 != v20); // 00678
        v14 = med3_i32(v14, 0x0u, v15); // 0067c
        v15 = asuint(fmul(asfloat(asuint(float(int(v20)))), 2.0f)); // 00684
        { float4 t = tex(e_0_540).Load(int3(uint2(v8, v14), 0)); v8 = asuint(t.x); } // 0068c
        v14 = asuint(fmul(fadd(asfloat(v19), 0.5f), 2.0f)); // 006a0
        v14 = asuint(fmad(fneg(asfloat(v14)), asfloat(s67), 1.0f)); // 006a8
        { uint2 w = raw_const(e_1_80, sh_1_80, 8u); s8 = view_dword(w, 0u); s9 = view_dword(w, 1u); s10 = view_dword(w, 2u); s11 = view_dword(w, 3u); s12 = view_dword(w, 4u); s13 = view_dword(w, 5u); s14 = view_dword(w, 6u); s15 = view_dword(w, 7u); } // 006b4
        { uint2 w = raw_const(e_1_80, sh_1_80, 40u); s0 = view_dword(w, 0u); s1 = view_dword(w, 1u); s2 = view_dword(w, 2u); s3 = view_dword(w, 3u); } // 006bc
        v34 = asuint(fadd(asfloat(s9), 1.0f)); // 006c8
        v19 = asuint(fmad(asfloat(s11), asfloat(v14), asfloat(s12))); // 006d0
        v23 = asuint(fmad(asfloat(s14), asfloat(v14), asfloat(s15))); // 006d8
        v36 = asuint(fmad(asfloat(v14), asfloat(s1), asfloat(s2))); // 006e0
        v14 = asuint(fmad(fneg(asfloat(v15)), asfloat(s67), asfloat(v14))); // 006e8
        v15 = asuint(fmul(asfloat(asuint(float(int(v18)))), 2.0f)); // 006f0
        v2 = asuint(fsub(asfloat(v34), asfloat(v2))); // 006f8
        v39 = asuint(fmad(asfloat(s11), asfloat(v14), asfloat(s12))); // 006fc
        v41 = asuint(fmad(asfloat(s14), asfloat(v14), asfloat(s15))); // 00704
        v42 = asuint(fmad(asfloat(v14), asfloat(s1), asfloat(s2))); // 0070c
        v15 = asuint(fmad(asfloat(v15), asfloat(s66), asfloat(v6))); // 00714
        v2 = asuint(rcp_(asfloat(v2))); // 0071c
        v39 = asuint(fmad(asfloat(s10), asfloat(v6), asfloat(v39))); // 00720
        v41 = asuint(fmad(asfloat(s13), asfloat(v6), asfloat(v41))); // 00724
        v42 = asuint(fmad(asfloat(s0), asfloat(v6), asfloat(v42))); // 00728
        v19 = asuint(fmad(asfloat(s10), asfloat(v15), asfloat(v19))); // 0072c
        v23 = asuint(fmad(asfloat(s13), asfloat(v15), asfloat(v23))); // 00730
        v36 = asuint(fmad(asfloat(s0), asfloat(v15), asfloat(v36))); // 00734
        v2 = asuint(mul_legacy(asfloat(s8), asfloat(v2))); // 00738
        v14 = asuint(mul_legacy(asfloat(v2), asfloat(v25))); // 0073c
        v15 = asuint(mul_legacy(asfloat(v2), asfloat(v26))); // 00740
        v6 = asuint(fsub(asfloat(v34), abs(asfloat(v16)))); // 00748
        v16 = asuint(mul_legacy(asfloat(v2), asfloat(v28))); // 00750
        v6 = asuint(rcp_(asfloat(v6))); // 00754
        v6 = asuint(mul_legacy(asfloat(s8), asfloat(v6))); // 00758
        v19 = asuint(fmad(asfloat(v19), asfloat(v6), fneg(asfloat(v16)))); // 0075c
        v23 = asuint(fmad(asfloat(v23), asfloat(v6), fneg(asfloat(v14)))); // 00764
        v6 = asuint(fmad(asfloat(v36), asfloat(v6), fneg(asfloat(v15)))); // 0076c
        v8 = asuint(fsub(asfloat(v34), abs(asfloat(v8)))); // 00778
        v8 = asuint(rcp_(asfloat(v8))); // 00780
        v8 = asuint(mul_legacy(asfloat(s8), asfloat(v8))); // 00784
        v36 = asuint(fmad(asfloat(v42), asfloat(v8), fneg(asfloat(v15)))); // 00788
        v39 = asuint(fmad(asfloat(v39), asfloat(v8), fneg(asfloat(v16)))); // 00790
        v8 = asuint(fmad(asfloat(v41), asfloat(v8), fneg(asfloat(v14)))); // 00798
        v41 = asuint(mul_legacy(asfloat(v36), asfloat(v23))); // 007a0
        v41 = asuint(fmad(asfloat(v8), asfloat(v6), fneg(asfloat(v41)))); // 007a4
        v6 = asuint(mul_legacy(asfloat(v39), asfloat(v6))); // 007ac
        v8 = asuint(mul_legacy(asfloat(v8), asfloat(v19))); // 007b0
        v6 = asuint(fmad(asfloat(v36), asfloat(v19), fneg(asfloat(v6)))); // 007b4
        v8 = asuint(fmad(asfloat(v39), asfloat(v23), fneg(asfloat(v8)))); // 007bc
        v19 = vcc ? 0xbf800000u : 0x3f800000u; // 007c4
        v36 = asuint(fsub(1.0f, asfloat(v40))); // 007cc
        v39 = 0x80u & v17; // 007d0
        v18 = asuint(mul_legacy(asfloat(v6), asfloat(v6))); // 007d8
        v18 = asuint(fmad(asfloat(v41), asfloat(v41), asfloat(v18))); // 007dc
        v18 = asuint(fmad(asfloat(v8), asfloat(v8), asfloat(v18))); // 007e0
        v18 = asuint(rsq_(asfloat(v18))); // 007e4
        v23 = asuint(mul_legacy(asfloat(v18), asfloat(v19))); // 007e8
        v6 = asuint(mul_legacy(asfloat(v23), asfloat(v6))); // 007ec
        v18 = asuint(mul_legacy(asfloat(v23), asfloat(v41))); // 007f0
        v8 = asuint(mul_legacy(asfloat(v23), asfloat(v8))); // 007f4
        v20 = asuint(mul_legacy(asfloat(v6), asfloat(v6))); // 007f8
        v20 = asuint(fmad(asfloat(v18), asfloat(v18), asfloat(v20))); // 007fc
        v20 = asuint(fmad(asfloat(v8), asfloat(v8), asfloat(v20))); // 00800
        v23 = asuint(rsq_(asfloat(v20))); // 00804
        v20 = asuint(mul_legacy(asfloat(v18), asfloat(v23))); // 00808
        v18 = asuint(mul_legacy(asfloat(v6), asfloat(v23))); // 0080c
        v19 = asuint(mul_legacy(asfloat(v8), asfloat(v23))); // 00810
        ex = ex && (0x0u == v39); // 00814
        if (ex) { // 00818
            v6 = 0x2400u & v17; // 0081c
            m26 = ex; // 00824
            ex = ex && (0x0u == v6); // 00828
            if (ex) { // 0082c
                v4 = 0x5u & v17; // 00830
                v3 = 0x0u; // 00834
                m8 = ex; // 00838
                ex = ex && (0x5u != v4); // 0083c
                if (ex) { // 00840
                    v3 = 0x8001u & v17; // 00844
                    v4 = 0x3u & v17; // 0084c
                    v6 = 0x1001u & v17; // 00850
                    m2 = ex && (0x8001u == v3); // 00858
                    vcc = ex && (0x3u == v4); // 00864
                    m0 = ex && (0x1001u == v6); // 00868
                    v3 = 0x0u; // 00874
                    m2 = m2 || vcc; scc = m2; // 00878
                    m0 = m0 || m2; scc = m0; // 0087c
                    m0 = m0 != true; scc = m0; // 00880
                    { bool t = m0; m2 = ex; ex = ex && t; scc = ex; } // 00884
                    if (ex) { // 00888
                        v3 = 0xcu & v17; // 0088c
                        m10 = ex; // 00890
                        ex = ex && (0xcu == v3); // 00894
                        if (ex) v3 = 0x10u | v17; // 00898
                        vcc = ex && (0.0f < asfloat(v5)); // 0089c
                        if (ex) v4 = vcc ? v3 : v17; // 008a0
                        ex = m10 && !ex; scc = ex; // 008a4
                        if (ex) { // 008a8
                            v3 = 0xau & v17; // 008ac
                            m12 = ex; // 008b0
                            ex = ex && (0xau == v3); // 008b4
                            if (ex) v3 = 0x10u | v17; // 008b8
                            vcc = ex && (0.0f < asfloat(v5)); // 008bc
                            if (ex) v4 = vcc ? v3 : v17; // 008c0
                            ex = m12 && !ex; scc = ex; // 008c4
                            if (ex) { // 008c8
                                v4 = 0x8040u & v17; // 008cc
                                v3 = 0x0u; // 008d4
                                m14 = ex; // 008d8
                                ex = ex && (0x8040u != v4); // 008dc
                                if (ex) { // 008e4
                                    v3 = 0x1000u & v17; // 008e8
                                    m16 = ex; // 008f0
                                    ex = ex && (0x0u == v3); // 008f4
                                    if (ex) { // 008f8
                                        v3 = 0x10u & v17; // 008fc
                                        m18 = ex; // 00900
                                        ex = ex && (0x0u == v3); // 00904
                                        if (ex) { // 00908
                                            v6 = 0x4201u & v17; // 0090c
                                            v3 = 0x0u; // 00914
                                            v4 = v17; // 00918
                                            m20 = ex; // 0091c
                                            ex = ex && (0x0u == v6); // 00920
                                            vcc = ex && (0x0u != v17); // 00924
                                            m0 = ex && (0.0f < asfloat(v5)); // 00928
                                            if (ex) v4 = 0x10u | v17; // 00930
                                            vcc = m0 && vcc; scc = vcc; // 00934
                                            if (ex) v3 = vcc ? v5 : 0x0u; // 00938
                                            if (ex) v4 = vcc ? v4 : v17; // 0093c
                                            ex = m20; // 00940
                                        }
                                        ex = m18 && !ex; scc = ex; // 00944
                                        if (ex) { // 00948
                                            m0 = ex; // 0094c
                                            ex = ex && (0x1bu == v27); // 00950
                                            if (ex) v3 = asuint(mul_legacy(255.0f, asfloat(v5))); // 00954
                                            if (ex) v3 = uint(asfloat(v3)); // 0095c
                                            if (ex) v3 = bfe_u32(v3, 0x4u, 0x4u); // 00960
                                            if (ex) v3 = asuint(float(v3 & 0xffu)); // 00968
                                            if (ex) v38 = asuint(mul_legacy(0.0666666701f, asfloat(v3))); // 0096c
                                            ex = m0; // 00974
                                            v4 = v17; // 00978
                                            v3 = v38; // 0097c
                                        }
                                        ex = m18; // 00980
                                    }
                                    ex = m16 && !ex; scc = ex; // 00984
                                    if (ex) { // 00988
                                        v4 = 0x20010u & v17; // 0098c
                                        v3 = 0x0u; // 00994
                                        m0 = ex; // 00998
                                        ex = ex && (0x20010u == v4); // 0099c
                                        if (ex) v3 = asuint(mul_legacy(255.0f, asfloat(v5))); // 009a4
                                        if (ex) v3 = uint(asfloat(v3)); // 009ac
                                        if (ex) v3 = bfe_u32(v3, 0x4u, 0x4u); // 009b0
                                        if (ex) v3 = asuint(float(v3 & 0xffu)); // 009b8
                                        if (ex) v3 = asuint(mul_legacy(0.0666666701f, asfloat(v3))); // 009bc
                                        ex = m0; // 009c4
                                        v4 = v17; // 009c8
                                    }
                                    ex = m16; // 009cc
                                    v17 = v4; // 009d0
                                }
                                ex = m14; // 009d4
                                v4 = v17; // 009d8
                                v38 = v3; // 009dc
                            }
                        }
                        ex = m10; // 009e0
                        v17 = v4; // 009e4
                        v3 = v38; // 009e8
                    }
                }
                ex = m8; // 009ec
            }
            ex = m26 && !ex; scc = ex; // 009f0
            if (ex) { // 009f4
                v5 = asuint(float(v21)); // 00a10
                v6 = asuint(float(v22)); // 00a14
                v39 = 0x2000u & v17; // 00a18
                v6 = asuint(fmad(asfloat(s64), asfloat(v5), asfloat(v6))); // 00a20
                v5 = uint(asfloat(v6)); // 00a24
                v6 = v5 >> (0x5u & 31u); // 00a28
                v5 = 0x1u << (v5 & 31u); // 00a2c
                { float4 t = tex(e_0_480).Load(int3(uint2(v22, v21), 0)); v44 = asuint(t.x); v45 = asuint(t.y); v46 = asuint(t.z); v47 = asuint(t.w); } // 00a38
                m20 = ex; // 00a48
                v38 = typed_x(e_0_a0, v6); // 00a4c
                { float4 t = tex(e_0_740).Load(int3(uint2(v22, v21), 0)); v40 = asuint(t.x); v41 = asuint(t.y); v42 = asuint(t.z); v43 = asuint(t.w); } // 00a54
                v6 = asuint(mul_legacy(255.0f, asfloat(v44))); // 00a64
                v8 = asuint(mul_legacy(255.0f, asfloat(v45))); // 00a6c
                v23 = asuint(mul_legacy(255.0f, asfloat(v46))); // 00a74
                v5 = v5 & v38; // 00a80
                v6 = uint(asfloat(v6)); // 00a84
                v8 = uint(asfloat(v8)); // 00a88
                v23 = uint(asfloat(v23)); // 00a8c
                v6 = (v8 << (0x8u & 31u)) | v6; // 00a90
                v8 = (v23 << (0x10u & 31u)) | v6; // 00a98
                v6 = 0xfffu & v6; // 00aa0
                v8 = bfe_u32(v8, 0xcu, 0xcu); // 00aa8
                v6 = asuint(float(v6)); // 00ab0
                v8 = asuint(float(v8)); // 00ab4
                v6 = asuint(fmad(0.000488400517f, asfloat(v6), -1.0f)); // 00ab8
                v8 = asuint(fmad(0.000488400517f, asfloat(v8), -1.0f)); // 00ac4
                v23 = asuint(fsub(1.0f, abs(asfloat(v6)))); // 00ad0
                vcc = ex && (0.0f <= asfloat(v8)); // 00ad8
                v44 = asuint(fsub(asfloat(v23), abs(asfloat(v8)))); // 00adc
                v23 = asuint(saturate(pmax(fneg(asfloat(v44)), fneg(asfloat(v44))))); // 00ae4
                v38 = vcc ? asuint(fneg(asfloat(v23))) : asuint(asfloat(v23)); // 00aec
                vcc = ex && (0.0f <= asfloat(v6)); // 00af4
                v38 = asuint(fadd(asfloat(v38), asfloat(v8))); // 00af8
                v23 = vcc ? asuint(fneg(asfloat(v23))) : asuint(asfloat(v23)); // 00afc
                v6 = asuint(fadd(asfloat(v23), asfloat(v6))); // 00b04
                v23 = asuint(mul_legacy(asfloat(v38), asfloat(v38))); // 00b08
                v23 = asuint(fmad(asfloat(v6), asfloat(v6), asfloat(v23))); // 00b0c
                v23 = asuint(fmad(asfloat(v44), asfloat(v44), asfloat(v23))); // 00b10
                v45 = asuint(rsq_(asfloat(v23))); // 00b14
                v23 = asuint(fsub(1.0f, asfloat(v47))); // 00b18
                v8 = asuint(mul_legacy(asfloat(v6), asfloat(v45))); // 00b1c
                v38 = asuint(mul_legacy(asfloat(v38), asfloat(v45))); // 00b20
                v6 = asuint(mul_legacy(asfloat(v45), asfloat(v44))); // 00b24
                ex = ex && (0x0u == v39); // 00b28
                if (ex) { // 00b2c
                    v39 = v17 >> (0xau & 31u); // 00b30
                    v44 = 0x0u; // 00b34
                    m22 = ex; // 00b38
                    v43 = 0x1u & v39; // 00b40
                    v39 = 0x0u; // 00b44
                    ex = ex && (0x1u == v43); // 00b48
                    if (ex) { // 00b4c
                        v35 = asuint(mul_legacy(255.0f, asfloat(v37))); // 00b50
                        v37 = asuint(mul_legacy(255.0f, asfloat(v41))); // 00b58
                        v41 = 0x0u; // 00b68
                        v47 = 0x3f800000u; // 00b6c
                        v39 = uint(asfloat(v35)); // 00b70
                        v35 = asuint(mul_legacy(255.0f, asfloat(v40))); // 00b74
                        v40 = uint(asfloat(v37)); // 00b7c
                        v44 = v41; // 00b80
                        v45 = v47; // 00b84
                        v39 = bfe_u32(v39, 0x6u, 0x1u); // 00b88
                        v35 = uint(asfloat(v35)); // 00b90
                        v37 = v40 << (0x8u & 31u); // 00b94
                        v43 = v41; // 00b98
                        v48 = v41; // 00b9c
                        v46 = v41; // 00ba0
                        v49 = v47; // 00ba4
                        v37 = (v37 & 0x700u) | v35; // 00ba8
                        v35 = 0x8u & v40; // 00bb4
                        v40 = v41; // 00bb8
                        v50 = v10; // 00bbc
                        v51 = v12; // 00bc0
                        v52 = v11; // 00bc4
                        vcc = ex && (0x0u == v35); // 00bc8
                        m28 = ex; // 00bcc
                        v35 = vcc ? v42 : 0x0u; // 00bd0
                        ex = ex && (0x7ffu != v37); // 00bd4
                        if (ex) { // 00bdc
                            v50 = v10; // 00be8
                            v51 = v12; // 00bec
                            v52 = v11; // 00bf0
                            m30 = ex; // 00bf4
                            { uint2 w = raw_at(e_0_1e0, sh_0_1e0, v37 * STRIDE_0_1e0 + 0u); v53 = view_dword(w, 0u); v54 = view_dword(w, 1u); v55 = view_dword(w, 2u); } // 00bfc
                            { uint2 w = raw_at(e_0_1e0, sh_0_1e0, v37 * STRIDE_0_1e0 + 12u); v43 = view_dword(w, 0u); v44 = view_dword(w, 1u); v45 = view_dword(w, 2u); } // 00c04
                            v40 = asuint(mul_legacy(asfloat(v54), asfloat(v44))); // 00c10
                            v40 = asuint(fmad(asfloat(v53), asfloat(v43), asfloat(v40))); // 00c14
                            v40 = asuint(fmad(asfloat(v55), asfloat(v45), asfloat(v40))); // 00c18
                            v41 = asuint(fmad(asfloat(v44), fneg(asfloat(v40)), asfloat(v54))); // 00c1c
                            v47 = asuint(fmad(asfloat(v43), fneg(asfloat(v40)), asfloat(v53))); // 00c24
                            v40 = asuint(fmad(asfloat(v45), fneg(asfloat(v40)), asfloat(v55))); // 00c2c
                            v46 = asuint(mul_legacy(asfloat(v41), asfloat(v41))); // 00c34
                            v46 = asuint(fmad(asfloat(v47), asfloat(v47), asfloat(v46))); // 00c38
                            v46 = asuint(fmad(asfloat(v40), asfloat(v40), asfloat(v46))); // 00c3c
                            v48 = asuint(rsq_(asfloat(v46))); // 00c40
                            v49 = asuint(mul_legacy(asfloat(v47), asfloat(v48))); // 00c44
                            v47 = asuint(mul_legacy(asfloat(v45), asfloat(v53))); // 00c48
                            v46 = asuint(mul_legacy(asfloat(v41), asfloat(v48))); // 00c4c
                            v41 = asuint(mul_legacy(asfloat(v44), asfloat(v55))); // 00c50
                            v40 = asuint(mul_legacy(asfloat(v40), asfloat(v48))); // 00c54
                            v47 = asuint(fmad(asfloat(v43), asfloat(v55), fneg(asfloat(v47)))); // 00c58
                            v41 = asuint(fmad(asfloat(v45), asfloat(v54), fneg(asfloat(v41)))); // 00c60
                            v54 = asuint(mul_legacy(asfloat(v43), asfloat(v54))); // 00c68
                            v48 = asuint(mul_legacy(asfloat(v47), asfloat(v47))); // 00c6c
                            v53 = asuint(fmad(asfloat(v44), asfloat(v53), fneg(asfloat(v54)))); // 00c70
                            v48 = asuint(fmad(asfloat(v41), asfloat(v41), asfloat(v48))); // 00c78
                            v48 = asuint(fmad(asfloat(v53), asfloat(v53), asfloat(v48))); // 00c7c
                            v54 = asuint(rsq_(asfloat(v48))); // 00c80
                            v48 = asuint(mul_legacy(asfloat(v41), asfloat(v54))); // 00c84
                            v47 = asuint(mul_legacy(asfloat(v47), asfloat(v54))); // 00c88
                            v41 = asuint(mul_legacy(asfloat(v53), asfloat(v54))); // 00c8c
                            ex = ex && (1.0f > asfloat(v42)); // 00c90
                            if (ex) { // 00c94
                                { uint2 w = cbv_at(e_0_840, 56u); s32 = view_dword(w, 0u); s33 = view_dword(w, 1u); } // 00c98
                                s0 = 0x0u; // 00ca8
                                s1 = 0xc00000u; // 00cac
                                s2 = 0x18500000u; // 00cb4
                                s3 = 0x0u; // 00cbc
                                v42 = asuint(fsub(1.0f, asfloat(v42))); // 00cc0
                                v50 = asuint(mul_legacy(asfloat(s33), asfloat(v3))); // 00cc8
                                v51 = asuint(mul_legacy(asfloat(s33), asfloat(v4))); // 00ccc
                                { float4 t = tex(e_0_2c0).SampleLevel(SAMPLER_00000000_00c00000_18500000_00000000, float2(asfloat(v50), asfloat(v51)), 0.0f); v50 = asuint(t.x); v51 = asuint(t.y); } // 00cd0
                                v51 = asuint(fmad(asfloat(v51), 2.0f, -1.0f)); // 00ce0
                                v50 = asuint(fmad(asfloat(v50), 2.0f, -1.0f)); // 00ce8
                                v51 = asuint(mul_legacy(asfloat(s32), asfloat(v51))); // 00cf0
                                v50 = asuint(mul_legacy(asfloat(s32), asfloat(v50))); // 00cf4
                                v52 = asuint(mul_legacy(asfloat(v51), asfloat(v47))); // 00cf8
                                v53 = asuint(mul_legacy(asfloat(v51), asfloat(v48))); // 00cfc
                                v51 = asuint(mul_legacy(asfloat(v51), asfloat(v41))); // 00d00
                                v52 = asuint(fmad(asfloat(v50), asfloat(v46), asfloat(v52))); // 00d04
                                v53 = asuint(fmad(asfloat(v50), asfloat(v49), asfloat(v53))); // 00d08
                                v51 = asuint(fmad(asfloat(v50), asfloat(v40), asfloat(v51))); // 00d0c
                                v54 = asuint(fmad(asfloat(v52), asfloat(v42), asfloat(v12))); // 00d10
                                v50 = asuint(fmad(asfloat(v53), asfloat(v42), asfloat(v11))); // 00d18
                                v42 = asuint(fmad(asfloat(v51), asfloat(v42), asfloat(v10))); // 00d20
                                v52 = asuint(mul_legacy(asfloat(v54), asfloat(v54))); // 00d28
                                v52 = asuint(fmad(asfloat(v50), asfloat(v50), asfloat(v52))); // 00d2c
                                v52 = asuint(fmad(asfloat(v42), asfloat(v42), asfloat(v52))); // 00d30
                                v53 = asuint(rsq_(asfloat(v52))); // 00d34
                                v52 = asuint(mul_legacy(asfloat(v50), asfloat(v53))); // 00d38
                                v51 = asuint(mul_legacy(asfloat(v54), asfloat(v53))); // 00d3c
                                v50 = asuint(mul_legacy(asfloat(v42), asfloat(v53))); // 00d40
                            }
                        }
                        ex = m28; // 00d44
                        v38 = asuint(fsub(asfloat(v38), asfloat(v51))); // 00d48
                        v8 = asuint(fsub(asfloat(v8), asfloat(v52))); // 00d4c
                        v6 = asuint(fsub(asfloat(v6), asfloat(v50))); // 00d50
                        vcc = ex && (0x7ffu != v37); // 00d54
                        m0 = ex && (0.0196078438f < asfloat(v35)); // 00d5c
                        v51 = asuint(fmad(asfloat(v38), asfloat(v23), asfloat(v51))); // 00d68
                        v52 = asuint(fmad(asfloat(v8), asfloat(v23), asfloat(v52))); // 00d6c
                        v50 = asuint(fmad(asfloat(v6), asfloat(v23), asfloat(v50))); // 00d70
                        v37 = 0x1u | v17; // 00d74
                        m0 = m0 && vcc; scc = m0; // 00d78
                        v8 = asuint(mul_legacy(asfloat(v51), asfloat(v51))); // 00d7c
                        v8 = asuint(fmad(asfloat(v52), asfloat(v52), asfloat(v8))); // 00d80
                        v8 = asuint(fmad(asfloat(v50), asfloat(v50), asfloat(v8))); // 00d84
                        v6 = asuint(rsq_(asfloat(v8))); // 00d88
                        v8 = asuint(mul_legacy(asfloat(v6), asfloat(v52))); // 00d8c
                        v38 = asuint(mul_legacy(asfloat(v6), asfloat(v51))); // 00d90
                        v6 = asuint(mul_legacy(asfloat(v6), asfloat(v50))); // 00d94
                        { bool t = m0; m8 = ex; ex = ex && t; scc = ex; } // 00d98
                        if (ex) { // 00d9c
                            v4 = asuint(fmad(asfloat(v4), 2.0f, -1.0f)); // 00da0
                            v3 = asuint(fmad(asfloat(v3), 2.0f, -1.0f)); // 00da8
                            { uint2 w = cbv_at(e_0_840, 80u); s0 = view_dword(w, 0u); s1 = view_dword(w, 1u); s2 = view_dword(w, 2u); s3 = view_dword(w, 3u); } // 00db4
                            v37 = 0x805u | v17; // 00dbc
                            { uint2 w = cbv_at(e_0_840, 64u); s10 = view_dword(w, 0u); } // 00dc4
                            v36 = asuint(mul_legacy(asfloat(v4), asfloat(v4))); // 00dcc
                            v42 = asuint(mul_legacy(asfloat(v46), asfloat(v3))); // 00dd0
                            v17 = asuint(mul_legacy(asfloat(v49), asfloat(v3))); // 00dd4
                            v36 = asuint(fmad(asfloat(v3), asfloat(v3), asfloat(v36))); // 00dd8
                            v42 = asuint(fmad(asfloat(v47), asfloat(v4), asfloat(v42))); // 00ddc
                            v3 = asuint(mul_legacy(asfloat(v40), asfloat(v3))); // 00de0
                            v17 = asuint(fmad(asfloat(v48), asfloat(v4), asfloat(v17))); // 00de4
                            v36 = asuint(sqrt_(asfloat(v36))); // 00de8
                            v46 = asuint(mul_legacy(asfloat(v42), asfloat(v42))); // 00dec
                            v3 = asuint(fmad(asfloat(v41), asfloat(v4), asfloat(v3))); // 00df0
                            v46 = asuint(fmad(asfloat(v17), asfloat(v17), asfloat(v46))); // 00df4
                            v36 = asuint(saturate(mul_legacy(asfloat(s0), asfloat(v36)))); // 00dfc
                            v46 = asuint(fmad(asfloat(v3), asfloat(v3), asfloat(v46))); // 00e04
                            v36 = asuint(log2_(asfloat(v36))); // 00e08
                            v4 = asuint(rsq_(asfloat(v46))); // 00e0c
                            v36 = asuint(mul_legacy(asfloat(s2), asfloat(v36))); // 00e10
                            v17 = asuint(fmad(fneg(asfloat(v17)), asfloat(v4), fneg(asfloat(v43)))); // 00e14
                            v36 = asuint(exp2_(asfloat(v36))); // 00e1c
                            v3 = asuint(fmad(fneg(asfloat(v3)), asfloat(v4), fneg(asfloat(v45)))); // 00e20
                            v40 = asuint(mul_legacy(asfloat(s1), asfloat(v17))); // 00e28
                            v43 = asuint(fmad(asfloat(s1), asfloat(v17), asfloat(v43))); // 00e2c
                            v17 = asuint(fmad(fneg(asfloat(v42)), asfloat(v4), fneg(asfloat(v44)))); // 00e30
                            v4 = asuint(mul_legacy(asfloat(s1), asfloat(v3))); // 00e38
                            v45 = asuint(fmad(asfloat(s1), asfloat(v3), asfloat(v45))); // 00e3c
                            v43 = asuint(fmad(fneg(asfloat(v36)), asfloat(v40), asfloat(v43))); // 00e40
                            v40 = asuint(mul_legacy(asfloat(s1), asfloat(v17))); // 00e48
                            v44 = asuint(fmad(asfloat(s1), asfloat(v17), asfloat(v44))); // 00e4c
                            v45 = asuint(fmad(fneg(asfloat(v36)), asfloat(v4), asfloat(v45))); // 00e50
                            v44 = asuint(fmad(fneg(asfloat(v36)), asfloat(v40), asfloat(v44))); // 00e58
                            v36 = s10; // 00e60
                            v17 = asuint(mul_legacy(asfloat(v44), asfloat(v44))); // 00e64
                            v17 = asuint(fmad(asfloat(v43), asfloat(v43), asfloat(v17))); // 00e68
                            v17 = asuint(fmad(asfloat(v45), asfloat(v45), asfloat(v17))); // 00e6c
                            v3 = asuint(rsq_(asfloat(v17))); // 00e70
                            v17 = asuint(fmad(asfloat(v44), asfloat(v3), fneg(asfloat(v12)))); // 00e74
                            v4 = asuint(fmad(asfloat(v43), asfloat(v3), fneg(asfloat(v11)))); // 00e7c
                            v12 = asuint(fmad(asfloat(v17), asfloat(v35), asfloat(v12))); // 00e84
                            v17 = asuint(fmad(asfloat(v45), asfloat(v3), fneg(asfloat(v10)))); // 00e88
                            v11 = asuint(fmad(asfloat(v4), asfloat(v35), asfloat(v11))); // 00e90
                            v4 = asuint(mul_legacy(asfloat(v12), asfloat(v12))); // 00e94
                            v10 = asuint(fmad(asfloat(v17), asfloat(v35), asfloat(v10))); // 00e98
                            v4 = asuint(fmad(asfloat(v11), asfloat(v11), asfloat(v4))); // 00e9c
                            v4 = asuint(fmad(asfloat(v10), asfloat(v10), asfloat(v4))); // 00ea0
                            v17 = asuint(rsq_(asfloat(v4))); // 00ea4
                            v11 = asuint(mul_legacy(asfloat(v11), asfloat(v17))); // 00ea8
                            v12 = asuint(mul_legacy(asfloat(v12), asfloat(v17))); // 00eac
                            v10 = asuint(mul_legacy(asfloat(v10), asfloat(v17))); // 00eb0
                        }
                        ex = m8; // 00eb4
                        v17 = v37; // 00eb8
                        v44 = v23; // 00ebc
                        v35 = 0x0u; // 00ec0
                    }
                    ex = m22; // 00ec4
                    v3 = 0x0u; // 00ec8
                }
                ex = m20 && !ex; scc = ex; // 00ecc
                if (ex) { // 00ed0
                    v3 = asuint(mul_legacy(255.0f, asfloat(v40))); // 00ed8
                    vcc = ex && (0x0u != v5); // 00ee0
                    v17 = 0x10u | v17; // 00ee4
                    v39 = 0x0u; // 00ee8
                    m0 = ex; // 00eec
                    v4 = uint(asfloat(v3)); // 00ef0
                    v3 = vcc ? v23 : 0x0u; // 00ef4
                    v4 = (v4 & 0x80u) | v5; // 00ef8
                    ex = ex && (0x0u != v4); // 00f04
                    if (ex) v4 = asuint(mul_legacy(255.0f, asfloat(v37))); // 00f08
                    if (ex) v4 = uint(asfloat(v4)); // 00f10
                    if (ex) v39 = bfe_u32(v4, 0x6u, 0x1u); // 00f14
                    ex = m0; // 00f1c
                    v44 = 0x0u; // 00f20
                    { bool t = vcc; m0 = ex; ex = ex && t; scc = ex; } // 00f24
                    if (ex) { // 00f28
                        v4 = asuint(fsub(asfloat(v38), asfloat(v12))); // 00f2c
                        v8 = asuint(fsub(asfloat(v8), asfloat(v11))); // 00f30
                        v6 = asuint(fsub(asfloat(v6), asfloat(v10))); // 00f34
                        v44 = v23; // 00f38
                        v4 = asuint(fmad(asfloat(v3), asfloat(v4), asfloat(v12))); // 00f3c
                        v8 = asuint(fmad(asfloat(v3), asfloat(v8), asfloat(v11))); // 00f44
                        v3 = asuint(fmad(asfloat(v3), asfloat(v6), asfloat(v10))); // 00f4c
                        v35 = asuint(mul_legacy(asfloat(v4), asfloat(v4))); // 00f54
                        v35 = asuint(fmad(asfloat(v8), asfloat(v8), asfloat(v35))); // 00f58
                        v35 = asuint(fmad(asfloat(v3), asfloat(v3), asfloat(v35))); // 00f5c
                        v6 = asuint(rsq_(asfloat(v35))); // 00f60
                        v8 = asuint(mul_legacy(asfloat(v6), asfloat(v8))); // 00f64
                        v38 = asuint(mul_legacy(asfloat(v6), asfloat(v4))); // 00f68
                        v6 = asuint(mul_legacy(asfloat(v6), asfloat(v3))); // 00f6c
                    }
                    ex = m0; // 00f70
                    v35 = 0x0u; // 00f74
                    v3 = v43; // 00f78
                }
                ex = m20; // 00f7c
                v4 = (v17 & 0x400u) | v5; // 00f80
                m0 = ex && (0x0u != v39); // 00f8c
                vcc = ex && (0x0u != v4); // 00f94
                m0 = vcc && m0; scc = m0; // 00f98
                { bool t = m0; m0 = ex; ex = ex && t; scc = ex; } // 00f9c
                if (ex) { // 00fa0
                    v23 = asuint(fsub(asfloat(v38), asfloat(v12))); // 00fa4
                    v5 = asuint(fsub(asfloat(v8), asfloat(v11))); // 00fa8
                    v12 = asuint(fmad(asfloat(v44), asfloat(v23), asfloat(v12))); // 00fac
                    v23 = asuint(fsub(asfloat(v6), asfloat(v10))); // 00fb0
                    v11 = asuint(fmad(asfloat(v44), asfloat(v5), asfloat(v11))); // 00fb4
                    v5 = asuint(mul_legacy(asfloat(v12), asfloat(v12))); // 00fb8
                    v10 = asuint(fmad(asfloat(v44), asfloat(v23), asfloat(v10))); // 00fbc
                    v5 = asuint(fmad(asfloat(v11), asfloat(v11), asfloat(v5))); // 00fc0
                    v5 = asuint(fmad(asfloat(v10), asfloat(v10), asfloat(v5))); // 00fc4
                    v5 = asuint(rsq_(asfloat(v5))); // 00fc8
                    v11 = asuint(mul_legacy(asfloat(v5), asfloat(v11))); // 00fcc
                    v12 = asuint(mul_legacy(asfloat(v5), asfloat(v12))); // 00fd0
                    v10 = asuint(mul_legacy(asfloat(v5), asfloat(v10))); // 00fd4
                }
            }
            ex = m26; // 00fd8
            v38 = v3; // 00fdc
        }
        ex = m24; // 00fe0
        v3 = 0x0u; // 00fe4
        v23 = 0x7u & v13; // 00fe8
        v6 = 0x0u; // 00fec
        m66 = ex; // 00ff0
        v4 = v3; // 00ff4
        v5 = v3; // 00ff8
        v8 = v3; // 00ffc
        ex = ex && (0x7u != v23); // 01000
        j_07d78 = j_07d78 || (!ex); live = !(!ex); // 01004
    }
    if (live) {
        v3 = 0x490u & v17; // 01010
        m68 = ex; // 01018
        ex = ex && (0x0u == v3); // 0101c
        j_046f4 = j_046f4 || (!ex); live = !(!ex); // 01020
    }
    if (live) {
        { s0 = c_1_0_272_0; s1 = c_1_0_272_1; s2 = c_1_0_272_2; s3 = c_1_0_272_3; } // 01034
        v6 = asuint(mul_legacy(asfloat(s1), asfloat(v12))); // 01040
        v3 = asuint(fmad(asfloat(v11), fneg(asfloat(s0)), fneg(asfloat(v6)))); // 01044
        v6 = 0x0u; // 0104c
        v3 = asuint(fmad(fneg(asfloat(v10)), asfloat(s2), asfloat(v3))); // 01050
        v37 = asuint(fadd(0.01f, asfloat(v3))); // 01058
        v3 = 0x0u; // 01060
        v4 = v3; // 01064
        v5 = v3; // 01068
        v8 = v3; // 0106c
        ex = ex && (0.0f <= asfloat(v37)); // 01070
        j_046f0 = j_046f0 || (!ex); live = !(!ex); // 01074
    }
    // Material path B skips the facing test. Run the same shadow and
    // contact filter for both paths, keeping their 64-lane votes separate.
    if (j_046f4) {
        live = true;
        ex = m68;
    }
    uint wave_slot = (j_046f4 ? 4u : 0u) + (gi >> 6u);
    if (live) {
        { float4 t = tex(e_0_4a0).Load(int3(uint2(v22, v21), 0)); v3 = asuint(t.x); } // 01084
        { uint2 w = raw_const(e_1_80, sh_1_80, 8u); s8 = view_dword(w, 0u); } // 0109c
        v4 = v17 >> (0x6u & 31u); // 010a4
        vcc = ex && (0.0f == asfloat(v36)); // 010a8
        v8 = 0x3f800000u; // 010ac
        v4 = 0x1u & v4; // 010b0
        { uint2 w = cbv_at(e_1_120, 280u); s20 = view_dword(w, 0u); } // 010b8
        { uint2 w = cbv_at(e_1_120, 48u); s52 = view_dword(w, 0u); s53 = view_dword(w, 1u); s54 = view_dword(w, 2u); s55 = view_dword(w, 3u); } // 010c0
        m0 = ex && (0x1u == v4); // 010cc
        vcc = vcc && m0; scc = vcc; // 010d4
        s2 = s20 >> (0x1u & 31u); scc = s2 != 0u; // 010dc
        s2 = 0x1u & s2; scc = s2 != 0u; // 010e0
        scc = s2 == 0x1u; // 010e4
        m78 = scc ? ex : false; // 010e8
        v3 = asuint(fsub(asfloat(v34), asfloat(v3))); // 010f0
        v3 = asuint(rcp_(asfloat(v3))); // 010f4
        v3 = asuint(mul_legacy(asfloat(s8), asfloat(v3))); // 010f8
        v34 = vcc ? v3 : v2; // 010fc
        vcc = ex && !m72; scc = vcc; // 01100
        v39 = asuint(fmad(asfloat(v34), asfloat(v28), asfloat(s52))); // 01104
        v40 = asuint(fmad(asfloat(v34), asfloat(v25), asfloat(s53))); // 0110c
        v41 = asuint(fmad(asfloat(v34), asfloat(v26), asfloat(s54))); // 01114
        if (vcc) { // 0111c
            v3 = 0x0u; // 01130
            v37 = 0x3f800000u; // 01134
            { uint2 w = raw_const(e_0_120, sh_0_120, 580u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); } // 0113c
            { uint2 w = cbv_at(e_1_e0, 528u); s8 = view_dword(w, 0u); s9 = view_dword(w, 1u); s10 = view_dword(w, 2u); s11 = view_dword(w, 3u); s12 = view_dword(w, 4u); s13 = view_dword(w, 5u); s14 = view_dword(w, 6u); s15 = view_dword(w, 7u); } // 01144
            { uint2 w = cbv_at(e_1_e0, 560u); s0 = view_dword(w, 0u); s1 = view_dword(w, 1u); s2 = view_dword(w, 2u); s3 = view_dword(w, 3u); } // 0114c
            v4 = asuint(mul_legacy(asfloat(s8), asfloat(v39))); // 01158
            v5 = asuint(mul_legacy(asfloat(s12), asfloat(v39))); // 0115c
            v6 = asuint(mul_legacy(asfloat(s0), asfloat(v39))); // 01160
            v4 = asuint(fmad(asfloat(s9), asfloat(v40), asfloat(v4))); // 01164
            v5 = asuint(fmad(asfloat(s13), asfloat(v40), asfloat(v5))); // 01168
            v6 = asuint(fmad(asfloat(s1), asfloat(v40), asfloat(v6))); // 0116c
            v4 = asuint(fmad(asfloat(s10), asfloat(v41), asfloat(v4))); // 01170
            v5 = asuint(fmad(asfloat(s14), asfloat(v41), asfloat(v5))); // 01174
            v6 = asuint(fmad(asfloat(s2), asfloat(v41), asfloat(v6))); // 01178
            v8 = asuint(fadd(asfloat(s11), asfloat(v4))); // 0117c
            v36 = asuint(fadd(asfloat(s15), asfloat(v5))); // 01180
            v6 = asuint(fadd(asfloat(s3), asfloat(v6))); // 01184
            v4 = asuint(fmad(asfloat(v8), 2.0f, -1.0f)); // 01188
            v5 = asuint(fmad(asfloat(v36), 2.0f, -1.0f)); // 01190
            m0 = ex && (abs(asfloat(v4)) <= 1.0f); // 0119c
            m2 = ex && (abs(asfloat(v5)) <= 1.0f); // 011a4
            v42 = 0x7fffffffu & v4; // 011ac
            v43 = 0x7fffffffu & v5; // 011b4
            v4 = v3; // 011bc
            v5 = v3; // 011c0
            m0 = m0 && m2; scc = m0; // 011c4
            { bool t = m0; m18 = ex; ex = ex && t; scc = ex; } // 011c8
            if (ex) { // 011cc
                v3 = 0x3f800000u; // 011d8
                s0 = 0x92u; // 011dc
                s1 = 0xc00000u; // 011e0
                s2 = 0x14500000u; // 011e8
                s3 = 0x0u; // 011f0
                { float4 t = tex(e_0_4e0).SampleLevel(SAMPLER_00000092_00c00000_14500000_00000000, float2(asfloat(v8), asfloat(v36)), asfloat(v3)); v3 = asuint(t.x); v4 = asuint(t.y); v5 = asuint(t.z); } // 011f8
                v8 = asuint(vmax(asfloat(v42), asfloat(v43))); // 01204
                v8 = asuint(fadd(-0.9f, asfloat(v8))); // 01208
                v37 = asuint(saturate(mul_legacy(10.0f, asfloat(v8)))); // 01210
            }
            ex = m18; // 0121c
            v3 = asuint(fmad(asfloat(v4), asfloat(v6), fneg(asfloat(v3)))); // 01224
            v3 = asuint(max_zero(asfloat(v3))); // 0122c
            v3 = asuint(vmin(asfloat(v5), asfloat(v3))); // 01230
            v3 = asuint(mul_legacy(-1.442695f, asfloat(v3))); // 01234
            v3 = asuint(exp2_(asfloat(v3))); // 0123c
            v8 = asuint(saturate(fadd(asfloat(v3), asfloat(s17)))); // 01240
            v3 = asuint(fsub(asfloat(s16), asfloat(v8))); // 01248
            v8 = asuint(fmad(asfloat(v3), asfloat(v37), asfloat(v8))); // 0124c
        }
        s89 = s20 & 0x2u; scc = s89 != 0u; // 01250
        v36 = uint(int(asfloat(v24))); // 01264
        v37 = uint(int(asfloat(v29))); // 01268
        v4 = 0x0u; // 0126c
        v6 = asuint(mul_legacy(asfloat(v34), asfloat(v31))); // 01278
        v3 = 0x3fu & v36; // 0127c
        v5 = 0x3fu & v37; // 01280
        m0 = ex && (0.0f < asfloat(v38)); // 01284
        vcc = ex && (0x0u == v23); // 0128c
        v38 = asuint(mul_legacy(asfloat(v34), asfloat(v32))); // 01290
        v32 = asuint(mul_legacy(asfloat(v34), asfloat(v33))); // 01294
        { uint2 w = raw_const(e_0_140, sh_0_140, 1520u); s54 = view_dword(w, 0u); } // 0129c
        { float4 t = tex_array(e_0_5e0).Load(int4(uint3(v3, v5, v4), 0)); v3 = asuint(t.x); } // 012a4
        s2 = s54 & 0x3fu; scc = s2 != 0u; // 012b4
        v5 = asuint(float(s2 & 0xffu)); // 012b8
        { uint2 w = cbv_at(e_1_e0, 136u); s52 = view_dword(w, 0u); s53 = view_dword(w, 1u); } // 012bc
        { uint2 w = cbv_at(e_1_e0, 452u); s2 = view_dword(w, 0u); } // 012c4
        scc = s2 != 0x0u; // 012d0
        m84 = scc ? ex : false; // 012d4
        scc = s52 != 0x0u; // 012d8
        m82 = scc ? ex : false; // 012dc
        m2 = vcc && m0; scc = m2; // 012e0
        v3 = asuint(fmad(0.618034f, asfloat(v5), asfloat(v3))); // 012e8
        v24 = asuint(fract_(asfloat(v3))); // 012f0
        v3 = asuint(trunc_(asfloat(v24))); // 012f4
        v3 = asuint(fsub(asfloat(v24), asfloat(v3))); // 012f8
        v29 = asuint(sin_turns(asfloat(v3))); // 012fc
        v31 = asuint(cos_turns(asfloat(v3))); // 01300
        v3 = v4; // 01304
        { bool t = m2; m2 = ex; ex = ex && t; scc = ex; } // 01308
        if (ex) { // 0130c
            { uint2 w = raw_at(e_0_260, sh_0_260, v30 * STRIDE_0_260 + 12u); v3 = view_dword(w, 0u); } // 01324
            v3 = v3 >> (0x10u & 31u); // 01330
            { uint2 w = raw_at(e_0_60, sh_0_60, v3 * STRIDE_0_60 + 24u); v3 = view_dword(w, 0u); } // 01334
            v4 = 0x300000u & v3; // 01340
            v3 = bfe_u32(v3, 0x14u, 0x1u); // 01348
            vcc = ex && (0x200000u == v4); // 01350
            v4 = vcc ? 0x1u : 0x0u; // 01358
        }
        ex = m2; // 01360
        m2 = ex && (0x0u != v3); // 0136c
        v30 = 0x0u; // 01374
        v3 = 0x3f800000u; // 01378
        { uint2 w = cbv_at(e_1_e0, 60u); s8 = view_dword(w, 0u); } // 01380
        scc = s8 != 0x0u; // 0138c
        j_02648 = j_02648 || (!scc); live = !(!scc); // 01390
    }
    if (live) {
        v5 = asuint(mul_legacy(asfloat(v12), asfloat(v25))); // 0139c
        vcc = ex && (0x6u != v27); // 013a0
        v5 = asuint(fmad(asfloat(v11), fneg(asfloat(v28)), fneg(asfloat(v5)))); // 013a4
        v5 = asuint(fmad(fneg(asfloat(v10)), asfloat(v26), asfloat(v5))); // 013ac
        v3 = asuint(mul_legacy(asfloat(v5), asfloat(v35))); // 013b4
        v5 = asuint(mul_legacy(asfloat(s88), -0.5f)); // 013b8
        { s12 = c_1_e0_80_0; s13 = c_1_e0_80_1; s14 = c_1_e0_80_2; s15 = c_1_e0_80_3; s16 = c_1_e0_80_4; s17 = c_1_e0_80_5; s18 = c_1_e0_80_6; s19 = c_1_e0_80_7; } // 013c4
        { uint2 w = cbv_at(e_1_e0, 336u); s56 = view_dword(w, 0u); s57 = view_dword(w, 1u); s58 = view_dword(w, 2u); s59 = view_dword(w, 3u); } // 013cc
        m14 = ex && (0x0u != v4); // 013d8
        v4 = asuint(mul_legacy(asfloat(s88), 0.5f)); // 013e0
        v3 = asuint(med3_f32(asfloat(v3), asfloat(v5), asfloat(v4))); // 013e8
        v4 = asuint(fmul(vmin(abs(asfloat(v35)), asfloat(v4)), 0.5f)); // 013f0
        v26 = vcc ? v4 : 0x0u; // 013f8
        vcc = ex && m84; scc = vcc; // 013fc
        v26 = asuint(fmad(1.5f, abs(asfloat(v3)), asfloat(v26))); // 01400
        v3 = asuint(fmad(fneg(asfloat(s71)), asfloat(v24), 0.5f)); // 0140c
        v30 = s16; // 01414
        v55 = asuint(mul_legacy(0.25f, asfloat(s59))); // 01418
        v4 = asuint(fmad(asfloat(s16), fneg(asfloat(s58)), asfloat(v3))); // 01424
        v5 = asuint(fmad(asfloat(s17), fneg(asfloat(s58)), asfloat(v3))); // 0142c
        v33 = asuint(fmad(asfloat(s18), fneg(asfloat(s58)), asfloat(v3))); // 01434
        { uint2 w = cbv_at(e_1_e0, 144u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); s20 = view_dword(w, 4u); s21 = view_dword(w, 5u); s22 = view_dword(w, 6u); s23 = view_dword(w, 7u); s24 = view_dword(w, 8u); s25 = view_dword(w, 9u); s26 = view_dword(w, 10u); s27 = view_dword(w, 11u); s28 = view_dword(w, 12u); s29 = view_dword(w, 13u); s30 = view_dword(w, 14u); s31 = view_dword(w, 15u); } // 0143c
        { uint2 w = cbv_at(e_1_e0, 208u); s32 = view_dword(w, 0u); s33 = view_dword(w, 1u); s34 = view_dword(w, 2u); s35 = view_dword(w, 3u); s36 = view_dword(w, 4u); s37 = view_dword(w, 5u); s38 = view_dword(w, 6u); s39 = view_dword(w, 7u); s40 = view_dword(w, 8u); s41 = view_dword(w, 9u); s42 = view_dword(w, 10u); s43 = view_dword(w, 11u); s44 = view_dword(w, 12u); s45 = view_dword(w, 13u); s46 = view_dword(w, 14u); s47 = view_dword(w, 15u); } // 01444
        v25 = asuint(fmad(asfloat(s16), asfloat(v6), asfloat(s32))); // 01450
        v27 = asuint(fmad(asfloat(s17), asfloat(v38), asfloat(s33))); // 01458
        v28 = asuint(fmad(asfloat(s18), asfloat(v32), asfloat(s34))); // 01460
        v3 = asuint(pmax(abs(asfloat(v25)), abs(asfloat(v27)))); // 01468
        if (vcc) { // 01470
            v35 = asuint(fadd(-0.5f, asfloat(v28))); // 01474
            v35 = asuint(fadd(-0.4f, abs(asfloat(v35)))); // 01478
            v35 = asuint(max_zero(asfloat(v35))); // 01484
            v35 = asuint(mul_legacy(5.00000048f, asfloat(v35))); // 01488
            v3 = asuint(vmax(asfloat(v35), asfloat(v3))); // 01490
        }
        v46 = 0x8u; // 01494
        m12 = ex; // 01498
        ex = ex && (asfloat(v3) < asfloat(v4)); // 0149c
        if (ex) { // 014a0
            v4 = 0xffffffffu; // 014ac
            { uint2 w = raw_const(e_0_140, sh_0_140, 1324u); s8 = view_dword(w, 0u); } // 014b4
            scc = s8 != 0x3f800000u; // 014c0
            if (scc) { // 014c4
                v4 = uint(asfloat(s64)); // 014c8
                v4 = v4 * v37; // 014d4
                v4 = v4 + v36; // 014dc
                v35 = v4 >> (0x5u & 31u); // 014e0
                v4 = 0x1u << (v4 & 31u); // 014e4
                { uint2 w = raw_at(e_0_220, sh_0_220, v35 * STRIDE_0_220 + 0u); v35 = view_dword(w, 0u); } // 014f0
                v4 = v4 & v35; // 014fc
                vcc = ex && (0x0u != v4); // 01500
                v4 = vcc ? 0xffffffffu : 0x0u; // 01504
            }
            vcc = ex && (0xffffffffu == v4); // 0150c
            v46 = vcc ? 0x9u : 0x8u; // 01510
        }
        ex = m12; // 01518
        v35 = asuint(fmad(asfloat(s20), asfloat(v6), asfloat(s36))); // 0151c
        v42 = asuint(fmad(asfloat(s21), asfloat(v38), asfloat(s37))); // 01524
        v43 = asuint(fmad(asfloat(s22), asfloat(v32), asfloat(s38))); // 0152c
        vcc = ex && m84; scc = vcc; // 01534
        v4 = asuint(pmax(abs(asfloat(v35)), abs(asfloat(v42)))); // 01538
        if (vcc) { // 01540
            v44 = asuint(fadd(-0.5f, asfloat(v43))); // 01544
            v44 = asuint(fadd(-0.4f, abs(asfloat(v44)))); // 01548
            v44 = asuint(max_zero(asfloat(v44))); // 01554
            v44 = asuint(mul_legacy(5.00000048f, asfloat(v44))); // 01558
            v4 = asuint(vmax(asfloat(v44), asfloat(v4))); // 01560
        }
        v44 = asuint(fmad(asfloat(s25), asfloat(v38), asfloat(s41))); // 01564
        v45 = asuint(fmad(asfloat(s24), asfloat(v6), asfloat(s40))); // 0156c
        vcc = ex && (asfloat(v4) < asfloat(v5)); // 01574
        v47 = 0x2u | v46; // 01578
        v5 = asuint(pmax(abs(asfloat(v45)), abs(asfloat(v44)))); // 0157c
        v50 = vcc ? v47 : v46; // 01584
        v46 = asuint(fmad(asfloat(s26), asfloat(v32), asfloat(s42))); // 01588
        vcc = ex && m84; scc = vcc; // 01590
        if (vcc) { // 01594
            v47 = asuint(fadd(-0.5f, asfloat(v46))); // 01598
            v47 = asuint(fadd(-0.4f, abs(asfloat(v47)))); // 0159c
            v47 = asuint(max_zero(asfloat(v47))); // 015a8
            v47 = asuint(mul_legacy(5.00000048f, asfloat(v47))); // 015ac
            v5 = asuint(vmax(asfloat(v47), asfloat(v5))); // 015b4
        }
        v47 = s46; // 015b8
        v48 = asuint(fmad(asfloat(s29), asfloat(v38), asfloat(s45))); // 015bc
        v49 = asuint(fmad(asfloat(s28), asfloat(v6), asfloat(s44))); // 015c4
        v38 = 0x4u | v50; // 015cc
        vcc = ex && (asfloat(v5) < asfloat(v33)); // 015d0
        v47 = asuint(fmad(asfloat(s30), asfloat(v32), asfloat(v47))); // 015d4
        v6 = asuint(pmax(abs(asfloat(v49)), abs(asfloat(v48)))); // 015d8
        v33 = vcc ? v38 : v50; // 015e0
        vcc = ex && m84; scc = vcc; // 015e4
        if (vcc) { // 015e8
            v32 = asuint(fadd(-0.5f, asfloat(v47))); // 015ec
            v32 = asuint(fadd(-0.4f, abs(asfloat(v32)))); // 015f0
            v32 = asuint(max_zero(asfloat(v32))); // 015fc
            v32 = asuint(mul_legacy(5.00000048f, asfloat(v32))); // 01600
            v6 = asuint(vmax(asfloat(v32), asfloat(v6))); // 01608
        }
        v32 = firstbitlow(v33); // 0161c
        v33 = asuint(fadd(-35.0f, asfloat(v34))); // 01620
        v52 = asuint(rcp_(asfloat(s56))); // 01630
        v38 = 0x9u + v32; // 01634
        v51 = asuint(saturate(mul_legacy(-0.05f, asfloat(v33)))); // 01638
        m10 = ex && (0x1u == v32); // 01644
        m12 = ex && (0x2u == v32); // 0164c
        v50 = asuint(float(int(v32))); // 01654
        vcc = ex && (0x3u == v32); // 01658
        v28 = m10 ? v43 : v28; // 0165c
        v25 = m10 ? v35 : v25; // 01664
        v27 = m10 ? v42 : v27; // 0166c
        v35 = asuint(fadd(0.5f, asfloat(v50))); // 01674
        v42 = m12 ? v46 : v28; // 01678
        { s32 = c_1_0_272_0; s33 = c_1_0_272_1; s34 = c_1_0_272_2; s35 = c_1_0_272_3; } // 01684
        { uint2 w = cbv_at_index(e_1_e0, v38 * STRIDE_1_e0 + 8u); v33 = view_dword(w, 0u); } // 0168c
        { uint2 w = cbv_at(e_1_e0, 272u); s20 = view_dword(w, 0u); s21 = view_dword(w, 1u); s22 = view_dword(w, 2u); s23 = view_dword(w, 3u); s24 = view_dword(w, 4u); s25 = view_dword(w, 5u); s26 = view_dword(w, 6u); s27 = view_dword(w, 7u); } // 01694
        v25 = m12 ? v45 : v25; // 0169c
        { uint2 w = cbv_at(e_1_120, 292u); s35 = view_dword(w, 0u); } // 016a8
        { uint2 w = cbv_at(e_1_e0, 304u); s28 = view_dword(w, 0u); s29 = view_dword(w, 1u); s30 = view_dword(w, 2u); s31 = view_dword(w, 3u); } // 016b0
        v27 = m12 ? v44 : v27; // 016b8
        m16 = ex && (0x0u == v32); // 016c4
        v32 = asuint(fadd(asfloat(v50), asfloat(v50))); // 016cc
        v25 = vcc ? v49 : v25; // 016d0
        v38 = v24; // 016d4
        v43 = vcc ? v48 : v27; // 016d8
        v27 = vcc ? v47 : v42; // 016dc
        v32 = asuint(fmad(asfloat(v32), asfloat(v51), 1.0f)); // 016e0
        v25 = asuint(fadd(0.5f, asfloat(v25))); // 016e8
        v35 = asuint(fadd(asfloat(v35), asfloat(v43))); // 016ec
        v46 = asuint(rcp_(asfloat(v32))); // 016f0
        v28 = asuint(mul_legacy(asfloat(s33), asfloat(v12))); // 016f4
        v44 = s25; // 016f8
        v45 = s21; // 016fc
        scc = s35 != 0x0u; // 01704
        v28 = asuint(fmad(asfloat(s32), asfloat(v11), asfloat(v28))); // 01708
        v42 = s29; // 0170c
        v44 = m10 ? v44 : s24; // 01710
        v45 = m10 ? v45 : s20; // 01718
        v43 = asuint(mul_legacy(asfloat(v46), asfloat(v26))); // 01720
        v28 = asuint(fmad(asfloat(s34), asfloat(v10), asfloat(v28))); // 01724
        v32 = m10 ? v42 : s28; // 01728
        v42 = m12 ? s26 : v44; // 01730
        v44 = m12 ? s22 : v45; // 01738
        v26 = asuint(mul_legacy(0.25f, asfloat(v35))); // 01740
        v45 = asuint(saturate(fadd(asfloat(v28), 1.0f))); // 01748
        v47 = m12 ? s30 : v32; // 01750
        v42 = vcc ? s27 : v42; // 01758
        v32 = vcc ? s23 : v44; // 01760
        m8 = ex && (0.0f < asfloat(v28)); // 01768
        v44 = asuint(mul_legacy(asfloat(v45), asfloat(v52))); // 01770
        v45 = vcc ? s31 : v47; // 01774
        m40 = scc ? ex : false; // 0177c
        m14 = m14 && m8; scc = m14; // 01780
        v42 = asuint(fmad(asfloat(v44), asfloat(v42), asfloat(v32))); // 01784
        m14 = m16 && m14; scc = m14; // 0178c
        v35 = asuint(vmin(asfloat(v42), asfloat(v45))); // 01790
        v42 = v32; // 01794
        v27 = asuint(fmad(fneg(asfloat(v43)), asfloat(v33), asfloat(v27))); // 0179c
        { bool t = m14; m14 = ex; ex = ex && t; scc = ex; } // 017a4
        if (ex) v28 = asuint(fsub(1.0f, abs(asfloat(v28)))); // 017a8
        if (ex) v28 = asuint(fmad(7.0f, asfloat(v28), 2.0f)); // 017b0
        if (ex) v38 = asuint(fadd(asfloat(v28), asfloat(v24))); // 017bc
        if (ex) v42 = asuint(mul_legacy(asfloat(v28), asfloat(v32))); // 017c0
        ex = m14; // 017c4
        v27 = asuint(fsub(asfloat(v27), asfloat(v42))); // 017d8
        v28 = asuint(fsub(1.0f, asfloat(v8))); // 017dc
        v27 = asuint(fmad(fneg(asfloat(v35)), asfloat(v38), asfloat(v27))); // 017e0
        v28 = asuint(saturate(mul_legacy(1.33333337f, asfloat(v28)))); // 017e8
        { uint2 w = cbv_at(e_1_100, 192u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); } // 017f8
        { uint2 w = cbv_at(e_0_860, 1852u); s42 = view_dword(w, 0u); } // 01800
        { uint2 w = cbv_at(e_0_860, 1856u); s28 = view_dword(w, 0u); s29 = view_dword(w, 1u); s30 = view_dword(w, 2u); s31 = view_dword(w, 3u); } // 01808
        v35 = asuint(fsub(asfloat(v41), asfloat(s18))); // 01814
        s18 = s42 & 0x3u; scc = s18 != 0u; // 01818
        scc = s18 != 0x0u; // 0181c
        m14 = ex && (asfloat(s31) > asfloat(v35)); // 01820
        m18 = scc ? ex : false; // 01828
        m14 = m14 && m18; scc = m14; // 0182c
        { bool t = m14; m14 = ex; ex = ex && t; scc = ex; } // 01830
        if (ex) { // 01834
            v41 = s30; // 01840
            v43 = s29; // 01844
            v45 = s28; // 01848
            s18 = s42 & 0x8u; scc = s18 != 0u; // 0184c
            scc = s18 != 0x0u; // 01850
            { uint2 w = cbv_at(e_0_860, 1840u); s32 = view_dword(w, 0u); s33 = view_dword(w, 1u); s34 = view_dword(w, 2u); s35 = view_dword(w, 3u); } // 01858
            v38 = s34; // 01864
            v42 = s33; // 01868
            v44 = s32; // 0186c
            if (scc) { // 01870
                v42 = asuint(fsub(asfloat(v39), asfloat(s16))); // 01874
                v43 = asuint(fsub(asfloat(v40), asfloat(s17))); // 01878
                s44 = 0x92u; // 01884
                s45 = 0xc00000u; // 01888
                s46 = 0x14500000u; // 01890
                s47 = 0x0u; // 01898
                { uint2 w = cbv_at(e_0_8a0, 0u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); s20 = view_dword(w, 4u); s21 = view_dword(w, 5u); s22 = view_dword(w, 6u); s23 = view_dword(w, 7u); } // 018a0
                v40 = asuint(mul_legacy(asfloat(s22), 0.5f)); // 018ac
                v41 = asuint(mul_legacy(asfloat(s23), 0.5f)); // 018b4
                v44 = asuint(fmad(-0.5f, asfloat(s22), asfloat(v42))); // 018bc
                v45 = asuint(fmad(-0.5f, asfloat(s23), asfloat(v43))); // 018c4
                v38 = asuint(rcp_(asfloat(s22))); // 018cc
                v44 = asuint(fsub(asfloat(v44), asfloat(s20))); // 018d0
                v45 = asuint(fsub(asfloat(v45), asfloat(s21))); // 018d4
                v40 = asuint(rcp_(asfloat(v40))); // 018d8
                v41 = asuint(rcp_(asfloat(v41))); // 018dc
                v40 = asuint(saturate(mul_legacy(abs(asfloat(v44)), asfloat(v40)))); // 018e0
                v39 = asuint(rcp_(asfloat(s23))); // 018e8
                v41 = asuint(saturate(mul_legacy(abs(asfloat(v45)), asfloat(v41)))); // 018ec
                v45 = asuint(rcp_(asfloat(s18))); // 018f4
                v46 = asuint(vmax(asfloat(v40), asfloat(v41))); // 018f8
                v40 = asuint(fsub(asfloat(v42), asfloat(s20))); // 018fc
                v41 = asuint(fsub(asfloat(v43), asfloat(s21))); // 01900
                v44 = asuint(rcp_(asfloat(s19))); // 0190c
                v42 = asuint(fsub(asfloat(v42), asfloat(s16))); // 01910
                v47 = asuint(mul_legacy(asfloat(v40), asfloat(v38))); // 01914
                v48 = asuint(fmad(fneg(asfloat(v41)), asfloat(v39), 1.0f)); // 01918
                v43 = asuint(fsub(asfloat(v43), asfloat(s17))); // 01920
                v49 = asuint(mul_legacy(asfloat(v42), asfloat(v45))); // 01924
                v46 = asuint(fadd(-0.8f, asfloat(v46))); // 01928
                v50 = asuint(fmad(fneg(asfloat(v43)), asfloat(v44), 1.0f)); // 01930
                v46 = asuint(saturate(mul_legacy(5.00000048f, asfloat(v46)))); // 01938
                v51 = asuint(fadd(fmul(-2.0f, asfloat(v46)), 3.0f)); // 01944
                v46 = asuint(mul_legacy(asfloat(v46), asfloat(v46))); // 0194c
                { float4 t = tex(e_0_4c0).SampleLevel(SAMPLER_00000092_00c00000_14500000_00000000, float2(asfloat(v47), asfloat(v48)), 0.0f); v38 = asuint(t.x); v39 = asuint(t.y); v40 = asuint(t.z); v41 = asuint(t.w); } // 01954
                v46 = asuint(mul_legacy(asfloat(v46), asfloat(v51))); // 0196c
                { float4 t = tex(e_0_380).SampleLevel(SAMPLER_00000092_00c00000_14500000_00000000, float2(asfloat(v49), asfloat(v50)), 0.0f); v42 = asuint(t.x); v43 = asuint(t.y); v44 = asuint(t.z); v45 = asuint(t.w); } // 01974
                v42 = asuint(fsub(asfloat(v42), asfloat(v38))); // 01990
                v43 = asuint(fsub(asfloat(v43), asfloat(v39))); // 01994
                v44 = asuint(fsub(asfloat(v44), asfloat(v40))); // 01998
                v45 = asuint(fsub(asfloat(v45), asfloat(v41))); // 0199c
                v51 = asuint(fmad(asfloat(v46), asfloat(v42), asfloat(v38))); // 019a0
                v52 = asuint(fmad(asfloat(v46), asfloat(v43), asfloat(v39))); // 019a8
                v53 = asuint(fmad(asfloat(v46), asfloat(v44), asfloat(v40))); // 019b0
                v54 = asuint(fmad(asfloat(v46), asfloat(v45), asfloat(v41))); // 019b8
                { float4 t = tex(e_0_720).SampleLevel(SAMPLER_00000092_00c00000_14500000_00000000, float2(asfloat(v47), asfloat(v48)), 0.0f); v38 = asuint(t.x); v39 = asuint(t.y); v40 = asuint(t.z); v41 = asuint(t.w); } // 019c4
                { float4 t = tex(e_0_340).SampleLevel(SAMPLER_00000092_00c00000_14500000_00000000, float2(asfloat(v49), asfloat(v50)), 0.0f); v42 = asuint(t.x); v43 = asuint(t.y); v44 = asuint(t.z); v45 = asuint(t.w); } // 019e0
                v43 = asuint(fsub(asfloat(v43), asfloat(v39))); // 019f0
                v44 = asuint(fsub(asfloat(v44), asfloat(v40))); // 019f4
                v45 = asuint(fsub(asfloat(v45), asfloat(v41))); // 019f8
                v42 = asuint(fsub(asfloat(v42), asfloat(v38))); // 019fc
                v39 = asuint(fmad(asfloat(v46), asfloat(v43), asfloat(v39))); // 01a00
                v40 = asuint(fmad(asfloat(v46), asfloat(v44), asfloat(v40))); // 01a04
                v41 = asuint(fmad(asfloat(v46), asfloat(v45), asfloat(v41))); // 01a08
                v47 = asuint(fmad(asfloat(v46), asfloat(v42), asfloat(v38))); // 01a0c
                v44 = asuint(mul_legacy(asfloat(v51), asfloat(v54))); // 01a14
                v42 = asuint(mul_legacy(asfloat(v52), asfloat(v54))); // 01a18
                v38 = asuint(mul_legacy(asfloat(v53), asfloat(v54))); // 01a1c
                v43 = asuint(mul_legacy(asfloat(v39), asfloat(v41))); // 01a20
                v45 = asuint(mul_legacy(asfloat(v47), asfloat(v41))); // 01a24
                v41 = asuint(mul_legacy(asfloat(v40), asfloat(v41))); // 01a28
            }
            s16 = s42 & 0x28u; scc = s16 != 0u; // 01a2c
            scc = s16 == 0x28u; // 01a30
            if (scc) { // 01a34
                v44 = asuint(mul_legacy(asfloat(s32), asfloat(v44))); // 01a38
                v42 = asuint(mul_legacy(asfloat(s33), asfloat(v42))); // 01a3c
                v38 = asuint(mul_legacy(asfloat(s34), asfloat(v38))); // 01a40
                v45 = asuint(mul_legacy(asfloat(s28), asfloat(v45))); // 01a44
                v43 = asuint(mul_legacy(asfloat(s29), asfloat(v43))); // 01a48
                v41 = asuint(mul_legacy(asfloat(s30), asfloat(v41))); // 01a4c
            }
            s16 = s42 & 0x10u; scc = s16 != 0u; // 01a50
            scc = s16 != 0x0u; // 01a54
            if (scc) { // 01a58
                { uint2 w = cbv_at(e_0_860, 1792u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); s20 = view_dword(w, 4u); s21 = view_dword(w, 5u); s22 = view_dword(w, 6u); s23 = view_dword(w, 7u); } // 01a68
                v39 = asuint(fsub(asfloat(s16), asfloat(v44))); // 01a74
                v40 = asuint(fsub(asfloat(s17), asfloat(v42))); // 01a78
                v46 = asuint(fsub(asfloat(s18), asfloat(v38))); // 01a7c
                v47 = asuint(fsub(asfloat(s20), asfloat(v45))); // 01a80
                v48 = asuint(fsub(asfloat(s21), asfloat(v43))); // 01a84
                v49 = asuint(fsub(asfloat(s22), asfloat(v41))); // 01a88
                v44 = asuint(fmad(asfloat(s19), asfloat(v39), asfloat(v44))); // 01a8c
                v42 = asuint(fmad(asfloat(s19), asfloat(v40), asfloat(v42))); // 01a90
                v38 = asuint(fmad(asfloat(s19), asfloat(v46), asfloat(v38))); // 01a94
                v45 = asuint(fmad(asfloat(s19), asfloat(v47), asfloat(v45))); // 01a98
                v43 = asuint(fmad(asfloat(s19), asfloat(v48), asfloat(v43))); // 01a9c
                v41 = asuint(fmad(asfloat(s19), asfloat(v49), asfloat(v41))); // 01aa0
            }
            v39 = asuint(pmax(0.0001f, fneg(asfloat(s70)))); // 01aac
            v40 = asuint(vmax(asfloat(v45), asfloat(v44))); // 01ab8
            v42 = asuint(vmax(asfloat(v43), asfloat(v42))); // 01abc
            v38 = asuint(vmax(asfloat(v41), asfloat(v38))); // 01ac0
            v35 = asuint(fsub(asfloat(s31), asfloat(v35))); // 01ac4
            v39 = asuint(rcp_(asfloat(v39))); // 01ac8
            v40 = asuint(fadd(asfloat(v42), asfloat(v40))); // 01acc
            v38 = asuint(fadd(asfloat(v40), asfloat(v38))); // 01ad0
            v35 = asuint(mul_legacy(asfloat(v35), asfloat(v39))); // 01ad4
            v38 = asuint(mul_legacy(-1.442695f, asfloat(v38))); // 01ad8
            { uint2 w = cbv_at(e_1_e0, 76u); s16 = view_dword(w, 0u); } // 01ae4
            v35 = asuint(max_zero(asfloat(v35))); // 01aec
            v35 = asuint(mul_legacy(asfloat(v38), asfloat(v35))); // 01af0
            v35 = asuint(mul_legacy(asfloat(s16), asfloat(v35))); // 01af8
            v35 = asuint(exp2_(asfloat(v35))); // 01afc
            v35 = asuint(fsub(1.0f, asfloat(v35))); // 01b00
            v28 = asuint(vmax(asfloat(v28), asfloat(v35))); // 01b04
        }
        ex = m14; // 01b08
        { s16 = c_1_e0_80_0; s17 = c_1_e0_80_1; s18 = c_1_e0_80_2; s19 = c_1_e0_80_3; s20 = c_1_e0_80_4; s21 = c_1_e0_80_5; s22 = c_1_e0_80_6; s23 = c_1_e0_80_7; } // 01b14
        v28 = asuint(saturate(pmax(asfloat(v28), asfloat(v28)))); // 01b1c
        v39 = 0x8u & v13; // 01b24
        { uint2 w = cbv_at(e_1_e0, 112u); s24 = view_dword(w, 0u); s25 = view_dword(w, 1u); s26 = view_dword(w, 2u); s27 = view_dword(w, 3u); } // 01b2c
        v30 = m10 ? s21 : v30; // 01b34
        v28 = asuint(fmad(asfloat(s17), asfloat(v28), asfloat(s16))); // 01b3c
        v30 = m12 ? s22 : v30; // 01b44
        v38 = vcc ? s23 : v30; // 01b4c
        v30 = s24; // 01b58
        v30 = m10 ? s25 : v30; // 01b5c
        m10 = ex; // 01b64
        v30 = m12 ? s26 : v30; // 01b68
        v30 = vcc ? s27 : v30; // 01b70
        v35 = asuint(mul_legacy(asfloat(v28), asfloat(v30))); // 01b78
        v28 = 0x3f800000u; // 01b7c
        ex = ex && (0x0u == v39); // 01b80
        if (ex) { // 01b84
            { float4 t = tex(e_0_760).Load(int3(uint2(v36, v37), 0)); v28 = asuint(t.x); } // 01b98
        }
        ex = m10; // 01ba4
        v30 = 0x0u; // 01ba8
        m10 = ex; // 01bac
        ex = ex && (0.0f < asfloat(v28)); // 01bb4
        if (ex) { // 01bb8
            { s12 = c_1_e0_80_0; s13 = c_1_e0_80_1; s14 = c_1_e0_80_2; s15 = c_1_e0_80_3; s16 = c_1_e0_80_4; s17 = c_1_e0_80_5; s18 = c_1_e0_80_6; s19 = c_1_e0_80_7; } // 01bbc
            v30 = asuint(fadd(asfloat(s14), -1.0f)); // 01bc8
            v30 = asuint(fmad(asfloat(v30), asfloat(v28), 1.0f)); // 01bd0
            v38 = asuint(mul_legacy(asfloat(v30), asfloat(v38))); // 01bd8
            v30 = v28; // 01bdc
        }
        ex = m10; // 01be0
        s20 = 0x92u; // 01bec
        s21 = 0xc00000u; // 01bf0
        s22 = 0x14000000u; // 01bf8
        s23 = 0x0u; // 01bfc
        m10 = ex && (2.0f > asfloat(v38)); // 01c00
        m10 = vcc || m10; scc = m10; // 01c08
        vcc = ex && m40; scc = vcc; // 01c0c
        v39 = m10 ? 0x1u : 0x0u; // 01c10
        { float4 t = tex(e_0_420).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v25), asfloat(v26)), 0.0f); v28 = asuint(t.x); } // 01c1c
        if (vcc) { // 01c28
            v36 = 0xffffffffu; // 01c2c
            m10 = m10 != true; scc = m10; // 01c30
            { bool t = m10; m24 = ex; ex = ex && t; scc = ex; } // 01c34
            if (ex) { // 01c38
                s20 = 0x92u; // 01c44
                s21 = 0xc00000u; // 01c48
                s22 = 0x14000000u; // 01c50
                s23 = 0x0u; // 01c54
                { float4 t = tex(e_0_520).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v25), asfloat(v26)), 0.0f); v36 = asuint(t.x); v37 = asuint(t.y); } // 01c5c
                v36 = asuint(fsub(asfloat(v27), asfloat(v36))); // 01c6c
                v33 = asuint(fmad(0.5f, asfloat(v33), asfloat(v37))); // 01c70
                v36 = asuint(mul_legacy(asfloat(v36), asfloat(v35))); // 01c78
                vcc = ex && (asfloat(v27) > asfloat(v33)); // 01c7c
                m10 = ex && (!(2.0f < asfloat(v36))); // 01c80
                m10 = m10 || vcc; scc = m10; // 01c88
                v36 = m10 ? 0xffffffffu : 0x0u; // 01c8c
            }
            ex = m24; // 01c94
            vcc = ex && (0xffffffffu == v36); // 01c98
            v39 = vcc ? 0x1u : 0x0u; // 01c9c
        }
        v33 = asuint(fadd(asfloat(v29), asfloat(v29))); // 01cb0
        v36 = asuint(mul_legacy(0.5f, asfloat(v31))); // 01cb4
        v37 = asuint(mul_legacy(0.25f, asfloat(v29))); // 01cb8
        v41 = asuint(mul_legacy(0.5f, asfloat(v29))); // 01cc0
        v42 = asuint(mul_legacy(-0.125f, asfloat(v31))); // 01cc4
        v33 = asuint(fmad(asfloat(s58), asfloat(v33), asfloat(v25))); // 01ccc
        v36 = asuint(fmad(asfloat(s59), asfloat(v36), asfloat(v26))); // 01cd4
        v40 = asuint(fmad(asfloat(s58), fneg(asfloat(v31)), asfloat(v25))); // 01cdc
        v37 = asuint(fmad(asfloat(s59), asfloat(v37), asfloat(v26))); // 01ce4
        s20 = 0x3092u; // 01cec
        s21 = 0xc00000u; // 01cf0
        s22 = 0x18500000u; // 01cf8
        s23 = 0x0u; // 01d00
        v41 = asuint(fmad(asfloat(s58), asfloat(v41), asfloat(v25))); // 01d04
        v42 = asuint(fmad(asfloat(s59), asfloat(v42), asfloat(v26))); // 01d0c
        m44 = ex; // 01d14
        { float4 t = float4(tex(e_0_360).SampleCmpLevelZero(SAMPLER_00003092_00c00000_18500000_00000000, float2(asfloat(v33), asfloat(v36)), asfloat(v27)), 0.0f, 0.0f, 0.0f); v33 = asuint(t.x); } // 01d1c
        { float4 t = float4(tex(e_0_360).SampleCmpLevelZero(SAMPLER_00003092_00c00000_18500000_00000000, float2(asfloat(v40), asfloat(v37)), asfloat(v27)), 0.0f, 0.0f, 0.0f); v36 = asuint(t.x); } // 01d28
        { float4 t = float4(tex(e_0_360).SampleCmpLevelZero(SAMPLER_00003092_00c00000_18500000_00000000, float2(asfloat(v41), asfloat(v42)), asfloat(v27)), 0.0f, 0.0f, 0.0f); v37 = asuint(t.x); } // 01d34
        v33 = asuint(fadd(asfloat(v33), asfloat(v36))); // 01d44
        v36 = asuint(fadd(asfloat(v33), asfloat(v37))); // 01d4c
        v37 = 0x0u; // 01d50
        v33 = asuint(mul_legacy(0.333333343f, asfloat(v36))); // 01d54
        ex = ex && (0x0u == v39); // 01d5c
        if (ex) { // 01d60
            vcc = ex && (0.0001f <= asfloat(v33)); // 01d64
            v39 = 0x0u; // 01d6c
            m10 = m8 != true; scc = m10; // 01d70
            m10 = m10 || vcc; scc = m10; // 01d74
            { bool t = m10; m46 = ex; ex = ex && t; scc = ex; } // 01d78
            if (ex) { // 01d7c
                v37 = asuint(fmul(fmad(asfloat(v30), 0.5f, 0.5f), 2.0f)); // 01d80
                v29 = asuint(mul_legacy(asfloat(v38), asfloat(v29))); // 01d88
                v39 = asuint(rcp_(asfloat(v38))); // 01d8c
                v31 = asuint(mul_legacy(asfloat(v38), asfloat(v31))); // 01d90
                v37 = asuint(mul_legacy(asfloat(v38), asfloat(v37))); // 01d9c
                v38 = asuint(mul_legacy(asfloat(s58), asfloat(v29))); // 01da0
                v29 = asuint(mul_legacy(asfloat(v29), asfloat(v55))); // 01da4
                v42 = v25; // 01da8
                s40 = 0x92u; // 01dac
                v32 = asuint(mul_legacy(asfloat(v37), asfloat(v32))); // 01db0
                v37 = asuint(mul_legacy(asfloat(s58), asfloat(v31))); // 01db4
                v40 = asuint(mul_legacy(0.965925813f, asfloat(v38))); // 01db8
                v31 = asuint(mul_legacy(asfloat(v31), asfloat(v55))); // 01dc0
                s41 = 0xc00000u; // 01dc4
                s42 = 0x14000000u; // 01dcc
                s43 = 0x0u; // 01dd0
                v40 = asuint(fmad(0.258819073f, asfloat(v37), fneg(asfloat(v40)))); // 01dd4
                v41 = asuint(mul_legacy(0.965925813f, asfloat(v31))); // 01de0
                v43 = asuint(mul_legacy(0.70710665f, asfloat(v29))); // 01de8
                v44 = v25; // 01df0
                v42 = asuint(fmad(0.0441941731f, asfloat(v40), asfloat(v42))); // 01df4
                v41 = asuint(fmad(0.258819073f, asfloat(v29), asfloat(v41))); // 01dfc
                v40 = v26; // 01e04
                v43 = asuint(fmad(-0.707106888f, asfloat(v31), fneg(asfloat(v43)))); // 01e08
                v40 = asuint(fmad(0.0441941731f, asfloat(v41), asfloat(v40))); // 01e14
                v41 = v27; // 01e1c
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v42), asfloat(v40)), 0.0f); v40 = asuint(t.x); } // 01e24
                v42 = asuint(mul_legacy(0.70710665f, asfloat(v37))); // 01e30
                v41 = asuint(fmad(-0.0441941731f, asfloat(v32), asfloat(v41))); // 01e38
                v42 = asuint(fmad(0.707106888f, asfloat(v38), fneg(asfloat(v42)))); // 01e40
                v44 = asuint(fmad(0.0950907245f, asfloat(v42), asfloat(v44))); // 01e4c
                v42 = v26; // 01e54
                v42 = asuint(fmad(0.0950907245f, asfloat(v43), asfloat(v42))); // 01e58
                v43 = v27; // 01e60
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 01e64
                v43 = asuint(fmad(-0.0950907245f, asfloat(v32), asfloat(v43))); // 01e70
                v44 = v25; // 01e78
                vcc = ex && (asfloat(v41) > asfloat(v40)); // 01e80
                v41 = vcc ? 0x3f74afb1u : 0x0u; // 01e84
                v40 = asuint(mul_legacy(asfloat(v41), asfloat(v40))); // 01e90
                m10 = ex && (asfloat(v43) > asfloat(v42)); // 01e98
                v43 = m10 ? 0x3f67a822u : 0x0u; // 01ea0
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 01eac
                v42 = asuint(mul_legacy(0.258819163f, asfloat(v38))); // 01eb0
                v41 = asuint(fadd(asfloat(v43), asfloat(v41))); // 01eb8
                v43 = asuint(mul_legacy(0.258819163f, asfloat(v31))); // 01ebc
                v42 = asuint(fmad(0.965925813f, asfloat(v37), fneg(asfloat(v42)))); // 01ec4
                v43 = asuint(fmad(0.965925813f, asfloat(v29), asfloat(v43))); // 01ed0
                v44 = asuint(fmad(0.157518f, asfloat(v42), asfloat(v44))); // 01ed8
                v42 = v26; // 01ee0
                v42 = asuint(fmad(0.157518f, asfloat(v43), asfloat(v42))); // 01ee4
                v43 = v27; // 01eec
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 01ef0
                v43 = asuint(fmad(-0.157518f, asfloat(v32), asfloat(v43))); // 01efc
                v44 = v25; // 01f04
                m12 = ex && (asfloat(v43) > asfloat(v42)); // 01f0c
                v43 = m12 ? 0x3f57ace6u : 0x0u; // 01f14
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 01f20
                v42 = asuint(mul_legacy(0.965925694f, asfloat(v37))); // 01f24
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 01f2c
                v43 = asuint(mul_legacy(0.965925694f, asfloat(v29))); // 01f30
                v42 = asuint(fmad(-0.258819431f, asfloat(v38), fneg(asfloat(v42)))); // 01f38
                v43 = asuint(fmad(0.258819431f, asfloat(v31), fneg(asfloat(v43)))); // 01f44
                v44 = asuint(fmad(0.229639664f, asfloat(v42), asfloat(v44))); // 01f50
                v42 = v26; // 01f58
                v42 = asuint(fmad(0.229639664f, asfloat(v43), asfloat(v42))); // 01f5c
                v43 = v27; // 01f64
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 01f68
                v43 = asuint(fmad(-0.229639664f, asfloat(v32), asfloat(v43))); // 01f74
                v44 = v25; // 01f7c
                m14 = ex && (asfloat(v43) > asfloat(v42)); // 01f84
                v43 = m14 ? 0x3f453656u : 0x0u; // 01f8c
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 01f98
                v42 = asuint(mul_legacy(0.707106769f, asfloat(v38))); // 01f9c
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 01fa4
                v43 = asuint(mul_legacy(0.707106769f, asfloat(v31))); // 01fa8
                v42 = asuint(fmad(0.707106829f, asfloat(v37), asfloat(v42))); // 01fb0
                v43 = asuint(fmad(0.707106829f, asfloat(v29), fneg(asfloat(v43)))); // 01fb8
                v44 = asuint(fmad(0.310293138f, asfloat(v42), asfloat(v44))); // 01fc4
                v42 = v26; // 01fcc
                v42 = asuint(fmad(0.310293138f, asfloat(v43), asfloat(v42))); // 01fd0
                v43 = v27; // 01fd8
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 01fdc
                v43 = asuint(fmad(-0.310293138f, asfloat(v32), asfloat(v43))); // 01fe8
                v44 = v25; // 01ff0
                m16 = ex && (asfloat(v43) > asfloat(v42)); // 01ff8
                v43 = m16 ? 0x3f3090a1u : 0x0u; // 02000
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 0200c
                v42 = asuint(mul_legacy(0.258819491f, asfloat(v37))); // 02010
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 02018
                v43 = asuint(mul_legacy(0.258819491f, asfloat(v29))); // 0201c
                v42 = asuint(fmad(-0.965925694f, asfloat(v38), fneg(asfloat(v42)))); // 02024
                v43 = asuint(fmad(0.965925694f, asfloat(v31), fneg(asfloat(v43)))); // 02030
                v44 = asuint(fmad(0.398655891f, asfloat(v42), asfloat(v44))); // 0203c
                v42 = v26; // 02044
                v42 = asuint(fmad(0.398655891f, asfloat(v43), asfloat(v42))); // 02048
                v43 = v27; // 02050
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 02054
                v43 = asuint(fmad(-0.398655891f, asfloat(v32), asfloat(v43))); // 02060
                v44 = v25; // 02068
                m18 = ex && (asfloat(v43) > asfloat(v42)); // 02070
                v43 = m18 ? 0x3f19f1b0u : 0x0u; // 02078
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 02084
                v42 = asuint(mul_legacy(0.258817255f, asfloat(v37))); // 02088
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 02090
                v43 = asuint(mul_legacy(0.258817255f, asfloat(v29))); // 02094
                v42 = asuint(fmad(0.96592629f, asfloat(v38), fneg(asfloat(v42)))); // 0209c
                v43 = asuint(fmad(-0.96592629f, asfloat(v31), fneg(asfloat(v43)))); // 020a8
                v44 = asuint(fmad(0.494105875f, asfloat(v42), asfloat(v44))); // 020b4
                v42 = v26; // 020bc
                v42 = asuint(fmad(0.494105875f, asfloat(v43), asfloat(v42))); // 020c0
                v43 = v27; // 020c8
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 020cc
                v43 = asuint(fmad(-0.494105875f, asfloat(v32), asfloat(v43))); // 020d8
                v44 = v25; // 020e0
                m20 = ex && (asfloat(v43) > asfloat(v42)); // 020e8
                v43 = m20 ? 0x3f018247u : 0x0u; // 020f0
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 020fc
                v42 = asuint(mul_legacy(0.707107067f, asfloat(v38))); // 02100
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 02108
                v43 = asuint(mul_legacy(0.707107067f, asfloat(v31))); // 0210c
                v42 = asuint(fmad(0.707106531f, asfloat(v37), fneg(asfloat(v42)))); // 02114
                v43 = asuint(fmad(0.707106531f, asfloat(v29), asfloat(v43))); // 02120
                v44 = asuint(fmad(0.596151292f, asfloat(v42), asfloat(v44))); // 02128
                v42 = v26; // 02130
                v42 = asuint(fmad(0.596151292f, asfloat(v43), asfloat(v42))); // 02134
                v43 = v27; // 0213c
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 02140
                v43 = asuint(fmad(-0.596151292f, asfloat(v32), asfloat(v43))); // 0214c
                v44 = v25; // 02154
                m22 = ex && (asfloat(v43) > asfloat(v42)); // 0215c
                v43 = m22 ? 0x3ecec542u : 0x0u; // 02164
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 02170
                v42 = asuint(mul_legacy(0.965925634f, asfloat(v37))); // 02174
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 0217c
                v43 = asuint(mul_legacy(0.965925634f, asfloat(v29))); // 02180
                v42 = asuint(fmad(0.258819818f, asfloat(v38), fneg(asfloat(v42)))); // 02188
                v43 = asuint(fmad(-0.258819818f, asfloat(v31), fneg(asfloat(v43)))); // 02194
                v44 = asuint(fmad(0.704390585f, asfloat(v42), asfloat(v44))); // 021a0
                v42 = v26; // 021a8
                v42 = asuint(fmad(0.704390585f, asfloat(v43), asfloat(v42))); // 021ac
                v43 = v27; // 021b4
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 021b8
                v43 = asuint(fmad(-0.704390585f, asfloat(v32), asfloat(v43))); // 021c4
                v44 = v25; // 021cc
                m24 = ex && (asfloat(v43) > asfloat(v42)); // 021d4
                v43 = m24 ? 0x3e975a1eu : 0x0u; // 021dc
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 021e8
                v42 = asuint(mul_legacy(0.258816f, asfloat(v38))); // 021ec
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 021f4
                v43 = asuint(mul_legacy(0.258816f, asfloat(v31))); // 021f8
                v42 = asuint(fmad(0.965926647f, asfloat(v37), asfloat(v42))); // 02200
                v43 = asuint(fmad(0.965926647f, asfloat(v29), fneg(asfloat(v43)))); // 02208
                v44 = asuint(fmad(0.818487585f, asfloat(v42), asfloat(v44))); // 02214
                v42 = v26; // 0221c
                v42 = asuint(fmad(0.818487585f, asfloat(v43), asfloat(v42))); // 02220
                v43 = v27; // 02228
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 0222c
                v43 = asuint(fmad(-0.818487585f, asfloat(v32), asfloat(v43))); // 02238
                v44 = v25; // 02240
                m26 = ex && (asfloat(v43) > asfloat(v42)); // 02248
                v43 = m26 ? 0x3e39de64u : 0x0u; // 02250
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 0225c
                v42 = asuint(mul_legacy(0.707107961f, asfloat(v37))); // 02260
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 02268
                v43 = asuint(mul_legacy(0.707107961f, asfloat(v29))); // 0226c
                v42 = asuint(fmad(-0.707105637f, asfloat(v38), fneg(asfloat(v42)))); // 02274
                v38 = asuint(mul_legacy(0.965925753f, asfloat(v38))); // 02280
                v43 = asuint(fmad(0.707105637f, asfloat(v31), fneg(asfloat(v43)))); // 02288
                v31 = asuint(mul_legacy(0.965925753f, asfloat(v31))); // 02294
                v44 = asuint(fmad(0.938155591f, asfloat(v42), asfloat(v44))); // 0229c
                v42 = v26; // 022a4
                v38 = asuint(fmad(0.258819222f, asfloat(v37), asfloat(v38))); // 022a8
                v29 = asuint(fmad(0.258819222f, asfloat(v29), fneg(asfloat(v31)))); // 022b0
                v31 = v25; // 022bc
                v37 = v26; // 022c0
                v42 = asuint(fmad(0.938155591f, asfloat(v43), asfloat(v42))); // 022c4
                v43 = v27; // 022cc
                v31 = asuint(fmad(1.06314647f, asfloat(v38), asfloat(v31))); // 022d0
                v37 = asuint(fmad(1.06314647f, asfloat(v29), asfloat(v37))); // 022d8
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v44), asfloat(v42)), 0.0f); v42 = asuint(t.x); } // 022e0
                v43 = asuint(fmad(-0.938155591f, asfloat(v32), asfloat(v43))); // 022ec
                { float4 t = tex(e_0_360).SampleLevel(SAMPLER_00000092_00c00000_14000000_00000000, float2(asfloat(v31), asfloat(v37)), 0.0f); v29 = asuint(t.x); } // 022f4
                v31 = v27; // 02300
                v31 = asuint(fmad(-1.06314647f, asfloat(v32), asfloat(v31))); // 02304
                m28 = ex && (asfloat(v43) > asfloat(v42)); // 02310
                m30 = ex && (asfloat(v31) > asfloat(v29)); // 0231c
                v43 = m28 ? 0x3d7d5090u : 0x0u; // 02324
                v31 = m30 ? 0xbd8152f0u : 0x0u; // 02330
                v40 = asuint(fmad(asfloat(v43), asfloat(v42), asfloat(v40))); // 0233c
                v41 = asuint(fadd(asfloat(v41), asfloat(v43))); // 02340
                v40 = asuint(fmad(asfloat(v31), asfloat(v29), asfloat(v40))); // 02344
                v29 = asuint(fadd(asfloat(v41), asfloat(v31))); // 02348
                v31 = asuint(pmax(0.000010f, asfloat(v29))); // 0234c
                m32 = ex && ((0.0f < asfloat(v29)) || (0.0f > asfloat(v29))); // 02354
                v31 = asuint(rcp_(asfloat(v31))); // 0235c
                v31 = asuint(fmad(asfloat(v31), fneg(asfloat(v40)), asfloat(v27))); // 02360
                v31 = asuint(mul_legacy(asfloat(v31), asfloat(v35))); // 02368
                v35 = asuint(mul_legacy(0.000325520843f, asfloat(v36))); // 0236c
                v29 = m32 ? v31 : 0x0u; // 02374
                v35 = m8 ? 0x3a800000u : v35; // 0237c
                v29 = asuint(saturate(mul_legacy(asfloat(v29), asfloat(v39)))); // 02388
                v29 = asuint(pmax(0.031250f, asfloat(v29))); // 02390
                v31 = asuint(mul_legacy(asfloat(v29), asfloat(v29))); // 02398
                v29 = asuint(saturate(mul_legacy(3.0f, asfloat(v29)))); // 0239c
                v36 = asuint(pmin(0.00195312488f, asfloat(v31))); // 023a8
                v32 = asuint(rcp_(asfloat(v31))); // 023b0
                v29 = asuint(mul_legacy(asfloat(v29), asfloat(v30))); // 023b4
                v36 = asuint(saturate(fadd(-0.0009765625f, asfloat(v36)))); // 023b8
                v36 = vcc ? 0x0u : v36; // 023c4
                v35 = asuint(fadd(asfloat(v36), asfloat(v35))); // 023cc
                v36 = asuint(pmin(0.00904224627f, asfloat(v31))); // 023d0
                v36 = asuint(saturate(fadd(-0.00195312488f, asfloat(v36)))); // 023d8
                v36 = m10 ? 0x0u : v36; // 023e4
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 023ec
                v36 = asuint(pmin(0.0248119198f, asfloat(v31))); // 023f0
                v36 = asuint(saturate(fadd(-0.00904224627f, asfloat(v36)))); // 023f8
                v36 = m12 ? 0x0u : v36; // 02404
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 0240c
                v36 = asuint(pmin(0.052734375f, asfloat(v31))); // 02410
                v36 = asuint(saturate(fadd(-0.0248119198f, asfloat(v36)))); // 02418
                v36 = m14 ? 0x0u : v36; // 02424
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 0242c
                v36 = asuint(pmin(0.0962818339f, asfloat(v31))); // 02430
                v36 = asuint(saturate(fadd(-0.052734375f, asfloat(v36)))); // 02438
                v36 = m16 ? 0x0u : v36; // 02444
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 0244c
                v36 = asuint(pmin(0.158926517f, asfloat(v31))); // 02450
                v36 = asuint(saturate(fadd(-0.0962818339f, asfloat(v36)))); // 02458
                v36 = m18 ? 0x0u : v36; // 02464
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 0246c
                v36 = asuint(pmin(0.24414061f, asfloat(v31))); // 02470
                v36 = asuint(saturate(fadd(-0.158926517f, asfloat(v36)))); // 02478
                v36 = m20 ? 0x0u : v36; // 02484
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 0248c
                v36 = asuint(pmin(0.35539636f, asfloat(v31))); // 02490
                v36 = asuint(saturate(fadd(-0.24414061f, asfloat(v36)))); // 02498
                v36 = m22 ? 0x0u : v36; // 024a4
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 024ac
                v36 = asuint(pmin(0.49616611f, asfloat(v31))); // 024b0
                v36 = asuint(saturate(fadd(-0.35539636f, asfloat(v36)))); // 024b8
                v36 = m24 ? 0x0u : v36; // 024c4
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 024cc
                v36 = asuint(pmin(0.669921935f, asfloat(v31))); // 024d0
                v36 = asuint(saturate(fadd(-0.49616611f, asfloat(v36)))); // 024d8
                v36 = m26 ? 0x0u : v36; // 024e4
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 024ec
                v36 = asuint(pmin(0.880135894f, asfloat(v31))); // 024f0
                v31 = asuint(pmin(1.13028038f, asfloat(v31))); // 024f8
                v36 = asuint(saturate(fadd(-0.669921935f, asfloat(v36)))); // 02500
                v31 = asuint(saturate(fadd(-0.880135894f, asfloat(v31)))); // 0250c
                v36 = m28 ? 0x0u : v36; // 02518
                v31 = m30 ? 0x0u : v31; // 02520
                v35 = asuint(fadd(asfloat(v35), asfloat(v36))); // 02528
                v31 = asuint(fadd(asfloat(v35), asfloat(v31))); // 0252c
                v31 = asuint(mul_legacy(asfloat(v31), asfloat(v32))); // 02530
                v32 = asuint(mul_legacy(asfloat(v31), asfloat(v33))); // 02534
                v31 = m8 ? v32 : v31; // 02538
                v39 = asuint(mul_legacy(asfloat(v31), asfloat(v31))); // 02540
                v30 = asuint(fmad(asfloat(v31), -2.0f, 3.0f)); // 02544
                v30 = asuint(fmad(asfloat(v39), asfloat(v30), fneg(asfloat(v39)))); // 02550
                v39 = asuint(fmad(asfloat(v29), asfloat(v30), asfloat(v39))); // 02558
            }
            ex = m46; // 0255c
            v37 = 0x1u; // 02560
            v33 = v39; // 02564
        }
        ex = m44; // 02568
        v29 = 0x3f800000u; // 0256c
        m20 = ex; // 02570
        v30 = v29; // 02574
        v31 = v29; // 02578
        ex = ex && (asfloat(v28) < asfloat(v27)); // 0257c
        if (ex) { // 02580
            s16 = 0x92u; // 0258c
            s17 = 0xc00000u; // 02590
            s18 = 0x14500000u; // 02598
            s19 = 0x0u; // 025a0
            { float4 t = tex(e_0_3e0).SampleLevel(SAMPLER_00000092_00c00000_14500000_00000000, float2(asfloat(v25), asfloat(v26)), 0.0f); v29 = asuint(t.x); v30 = asuint(t.y); v31 = asuint(t.z); } // 025a8
        }
        ex = m20; // 025b4
        v25 = 0x3f800000u; // 025b8
        v26 = 0x0u; // 025bc
        vcc = ex && m82; scc = vcc; // 025c0
        if (vcc) { // 025c4
            v3 = asuint(vmin(vmin(asfloat(v3), asfloat(v4)), asfloat(v5))); // 025c8
            v4 = uint(int(asfloat(s53))); // 025d0
            v3 = asuint(pmin(1.0f, asfloat(v3))); // 025d4
            s8 = v4; // v_readfirstlane: this lane // 025d8
            v4 = asuint(vmin(asfloat(v3), asfloat(v6))); // 025dc
            scc = s8 == 0x3u; // 025e0
            m8 = scc ? ex : false; // 025e4
            v3 = m8 ? v3 : v4; // 025e8
            s8 = 0x41855556u; // 025f0
            v4 = asuint(saturate(fmad(asfloat(v3), asfloat(s8), -7.0f))); // 025f8
            v25 = asuint(saturate(fmad(asfloat(v3), asfloat(s8), -6.0f))); // 02604
            v26 = asuint(mul_legacy(asfloat(v4), asfloat(v4))); // 02610
        }
        v6 = asuint(saturate(fadd(asfloat(v26), asfloat(v33)))); // 02614
        v27 = asuint(saturate(fadd(asfloat(v26), 1.0f))); // 0261c
        v4 = asuint(saturate(fadd(asfloat(v26), asfloat(v30)))); // 02628
        v3 = asuint(saturate(fadd(asfloat(v26), asfloat(v29)))); // 02630
        v5 = asuint(saturate(fadd(asfloat(v26), asfloat(v31)))); // 02638
        v30 = asuint(mul_legacy(asfloat(v27), asfloat(v6))); // 02640
        j_02658 = j_02658 || (true); live = !(true); // 02644
    }
    live = live || j_02648; // 02648
    if (live) {
        v25 = v30; // 02648
        v5 = v3; // 0264c
        v4 = v3; // 02650
        v37 = 0x0u; // 02654
    }
    live = live || j_02658; // 02658
    if (live) {
        vcc = ex && (0x0u != v37); // 02658
        v6 = vcc ? 0xffffffffu : 0x0u; // 0265c
        { bool t = m2; m2 = ex; ex = ex && t; scc = ex; } // 02664
        if (ex) { // 02668
            { s8 = c_1_0_272_0; s9 = c_1_0_272_1; s10 = c_1_0_272_2; s11 = c_1_0_272_3; } // 02678
            v26 = asuint(mul_legacy(asfloat(s9), asfloat(v12))); // 02684
            v26 = asuint(fmad(asfloat(s8), asfloat(v11), asfloat(v26))); // 02688
            v26 = asuint(fmad(asfloat(s10), asfloat(v10), asfloat(v26))); // 0268c
            v26 = asuint(saturate(mul_legacy(5.0f, asfloat(v26)))); // 02690
            v27 = asuint(fadd(fmul(-2.0f, asfloat(v26)), 3.0f)); // 0269c
            v26 = asuint(mul_legacy(asfloat(v26), asfloat(v26))); // 026a4
            v26 = asuint(saturate(fmad(fneg(asfloat(v26)), asfloat(v27), 1.0f))); // 026a8
            v30 = asuint(mul_legacy(asfloat(v26), asfloat(v30))); // 026b0
        }
        ex = m2; // 026b4
        v8 = asuint(mul_legacy(asfloat(v30), asfloat(v8))); // 026b8
        vcc = ex && (0.0001f < asfloat(v30)); // 026bc
        m24 = ex; // 026c4
        v8 = vcc ? v8 : v30; // 026c8
        ex = ex && (0.0001f < asfloat(v8)); // 026cc
        j_046b4 = j_046b4 || (!ex); live = !(!ex); // 026d4
    }
    if (live) {
        v25 = asuint(fsub(1.0f, asfloat(v25))); // 026d8
        vcc = ex && !m76; scc = vcc; // 026dc
        j_02a6c = j_02a6c || (!vcc); live = !(!vcc); // 026e0
    }
    if (live) {
        v26 = m78 ? 0x0u : v25; // 026ec
        scc = s89 == 0x0u; // 026f4
        j_02a74 = j_02a74 || (!scc); live = !(!scc); // 026f8
    }
    if (live) {
        { uint2 w = raw_const(e_0_140, sh_0_140, 1532u); s2 = view_dword(w, 0u); s3 = view_dword(w, 1u); } // 02708
        v27 = s2 + v22; // 02714
        v28 = s3 + v21; // 02718
        m2 = ex; // 0271c
        v27 = asuint(float(v27)); // 02720
        v28 = asuint(float(v28)); // 02724
        v27 = asuint(mul_legacy(0.333333343f, asfloat(v27))); // 02728
        v28 = asuint(mul_legacy(0.333333343f, asfloat(v28))); // 02730
        v29 = asuint(fract_(asfloat(v27))); // 02738
        vcc = ex && (asfloat(v27) >= fneg(asfloat(v27))); // 0273c
        v27 = vcc ? asuint(asfloat(v29)) : asuint(fneg(asfloat(v29))); // 02744
        v29 = asuint(fract_(asfloat(v28))); // 0274c
        vcc = ex && (asfloat(v28) >= fneg(asfloat(v28))); // 02750
        v27 = asuint(mul_legacy(3.0f, asfloat(v27))); // 02758
        v28 = vcc ? asuint(asfloat(v29)) : asuint(fneg(asfloat(v29))); // 02760
        v27 = asuint(fmad(9.0f, asfloat(v28), asfloat(v27))); // 02768
        v27 = uint(int(asfloat(v27))); // 02770
        v27 = s54 + v27; // 02774
        v28 = mul_hi_u32(0x38e38e39u, v27); // 02778
        v28 = v28 >> (0x1u & 31u); // 02784
        v28 = (v28 << (0x3u & 31u)) + v28; // 02788
        v28 = v27 - v28; // 02790
        v27 = 0x3f666666u; // 02794
        ex = ex && (0x0u != v28); // 0279c
        if (ex) v27 = (v28 << (0x2u & 31u)) + 0x1cu; // 027a0
        if (ex) v27 = 0x1cu & v27; // 027a8
        if (ex) v27 = bfe_u32(0x18476352u, v27, 0x4u); // 027ac
        if (ex) v27 = asuint(float(v27 & 0xffu)); // 027b8
        if (ex) v27 = asuint(mul_legacy(0.1f, asfloat(v27))); // 027bc
        ex = m2; // 027c4
        v28 = asuint(mul_legacy(0.5f, asfloat(v27))); // 027c8
        v29 = asuint(float(v22)); // 027cc
        v22 = v22 >> (0x1u & 31u); // 027d8
        v28 = asuint(trunc_(asfloat(v28))); // 027dc
        v31 = v29; // 027e0
        v33 = v29; // 027e4
        v27 = asuint(fmad(asfloat(v27), 0.5f, fneg(asfloat(v28)))); // 027e8
        v28 = asuint(float(v21)); // 027f0
        v21 = v21 >> (0x1u & 31u); // 027f4
        v30 = asuint(sin_turns(asfloat(v27))); // 027f8
        v32 = v28; // 027fc
        v35 = v28; // 02800
        v27 = asuint(cos_turns(asfloat(v27))); // 02804
        v33 = asuint(fmad(1.05f, asfloat(v30), asfloat(v33))); // 02808
        v32 = asuint(fmad(1.05f, asfloat(v30), asfloat(v32))); // 02810
        v28 = asuint(fmad(-1.05f, asfloat(v30), asfloat(v28))); // 02818
        v35 = asuint(fmad(1.05f, asfloat(v27), asfloat(v35))); // 02820
        v31 = asuint(fmad(-1.05f, asfloat(v27), asfloat(v31))); // 02828
        v29 = asuint(fmad(1.05f, asfloat(v27), asfloat(v29))); // 02830
        v30 = uint(asfloat(v32)); // 02838
        v28 = uint(asfloat(v28)); // 0283c
        v32 = uint(asfloat(v35)); // 02840
        v27 = uint(asfloat(v31)); // 02844
        v31 = uint(asfloat(v33)); // 02848
        v29 = uint(asfloat(v29)); // 0284c
        v30 = v30 >> (0x1u & 31u); // 02850
        v32 = v32 >> (0x1u & 31u); // 02854
        v27 = v27 >> (0x1u & 31u); // 02858
        v31 = v31 >> (0x1u & 31u); // 0285c
        v28 = v28 >> (0x1u & 31u); // 02860
        v29 = v29 >> (0x1u & 31u); // 02864
        { float4 t = tex(e_0_6a0).Load(int3(uint2(v27, v30), 0)); v33 = asuint(t.x); } // 0286c
        { float4 t = tex(e_0_6a0).Load(int3(uint2(v31, v32), 0)); v35 = asuint(t.x); } // 02878
        { float4 t = tex(e_0_6a0).Load(int3(uint2(v29, v28), 0)); v36 = asuint(t.x); } // 02884
        { float4 t = tex(e_0_6a0).Load(int3(uint2(v27, v28), 0)); v37 = asuint(t.x); } // 02890
        { float4 t = tex(e_0_6e0).Load(int3(uint2(v31, v32), 0)); v31 = asuint(t.x); } // 0289c
        { float4 t = tex(e_0_6e0).Load(int3(uint2(v27, v30), 0)); v30 = asuint(t.x); } // 028a8
        { float4 t = tex(e_0_6e0).Load(int3(uint2(v29, v28), 0)); v29 = asuint(t.x); } // 028b4
        { float4 t = tex(e_0_6e0).Load(int3(uint2(v27, v28), 0)); v27 = asuint(t.x); } // 028c0
        { float4 t = tex(e_0_6e0).Load(int3(uint2(v22, v21), 0)); v21 = asuint(t.x); } // 028cc
        v28 = asuint(rcp_(abs(asfloat(v33)))); // 028dc
        v22 = asuint(rcp_(abs(asfloat(v35)))); // 028e8
        v35 = asuint(float(v31 & 0xffu)); // 028f4
        v31 = bfe_u32(v31, 0xdu, 0x1u); // 028f8
        v38 = bfe_u32(v27, 0xdu, 0x1u); // 02904
        v27 = asuint(float(v27 & 0xffu)); // 0290c
        v32 = asuint(rcp_(abs(asfloat(v36)))); // 02910
        v28 = asuint(fmad(fneg(abs(asfloat(v34))), asfloat(v28), 1.0f)); // 02918
        v36 = bfe_u32(v30, 0xdu, 0x1u); // 02920
        v31 = asuint(float(v31 & 0xffu)); // 02928
        v27 = asuint(mul_legacy(0.00392156886f, asfloat(v27))); // 0292c
        v33 = asuint(rcp_(abs(asfloat(v37)))); // 02934
        v22 = asuint(fmad(fneg(abs(asfloat(v34))), asfloat(v22), 1.0f)); // 0293c
        m8 = ex && (0.075f > abs(asfloat(v28))); // 02944
        v28 = asuint(mul_legacy(0.00392156886f, asfloat(v35))); // 02950
        v37 = bfe_u32(v29, 0xdu, 0x1u); // 02958
        v36 = asuint(float(v36 & 0xffu)); // 02960
        m2 = ex && (0.075f > abs(asfloat(v22))); // 02964
        v22 = asuint(float(v30 & 0xffu)); // 02970
        v30 = asuint(fmad(fneg(abs(asfloat(v34))), asfloat(v32), 1.0f)); // 02974
        v32 = m8 ? 0x3f800000u : 0x0u; // 0297c
        v29 = asuint(float(v29 & 0xffu)); // 02984
        v35 = m2 ? 0x3f800000u : 0x0u; // 02988
        v22 = asuint(mul_legacy(0.00392156886f, asfloat(v22))); // 02990
        m2 = ex && (0.075f > abs(asfloat(v30))); // 02998
        v30 = asuint(fmad(fneg(abs(asfloat(v34))), asfloat(v33), 1.0f)); // 029a4
        v28 = asuint(mul_legacy(asfloat(v28), asfloat(v28))); // 029ac
        v33 = asuint(fadd(asfloat(v32), asfloat(v35))); // 029b0
        v31 = asuint(fadd(asfloat(v36), asfloat(v31))); // 029b4
        v34 = m2 ? 0x3f800000u : 0x0u; // 029b8
        m2 = ex && (0.075f > abs(asfloat(v30))); // 029c0
        v36 = asuint(float(v37 & 0xffu)); // 029cc
        v29 = asuint(mul_legacy(0.00392156886f, asfloat(v29))); // 029d0
        v28 = asuint(mul_legacy(asfloat(v28), asfloat(v35))); // 029d8
        v22 = asuint(mul_legacy(asfloat(v22), asfloat(v22))); // 029dc
        v30 = m2 ? 0x3f800000u : 0x0u; // 029e0
        v33 = asuint(fadd(asfloat(v33), asfloat(v34))); // 029e8
        v35 = v21 >> (0xdu & 31u); // 029f0
        v37 = asuint(float(v38 & 0xffu)); // 029f4
        v31 = asuint(fadd(asfloat(v31), asfloat(v36))); // 029f8
        v21 = asuint(float(v21 & 0xffu)); // 029fc
        v28 = asuint(fmad(asfloat(v22), asfloat(v32), asfloat(v28))); // 02a00
        v22 = asuint(fadd(asfloat(v33), asfloat(v30))); // 02a04
        v29 = asuint(mul_legacy(asfloat(v29), asfloat(v29))); // 02a08
        v32 = 0x1u & v35; // 02a0c
        v31 = asuint(fadd(asfloat(v31), asfloat(v37))); // 02a10
        v21 = asuint(mul_legacy(0.00392156886f, asfloat(v21))); // 02a14
        v27 = asuint(mul_legacy(asfloat(v27), asfloat(v27))); // 02a1c
        v28 = asuint(fmad(asfloat(v29), asfloat(v34), asfloat(v28))); // 02a20
        v33 = asuint(rcp_(asfloat(v22))); // 02a24
        vcc = ex && (0x1u == v32); // 02a28
        m2 = ex && (0.0f < asfloat(v31)); // 02a2c
        v21 = asuint(mul_legacy(asfloat(v21), asfloat(v21))); // 02a34
        v28 = asuint(fmad(asfloat(v27), asfloat(v30), asfloat(v28))); // 02a38
        vcc = vcc || m2; scc = vcc; // 02a3c
        m2 = ex && (0.0f == asfloat(v22)); // 02a40
        v21 = vcc ? 0x0u : v21; // 02a48
        v27 = asuint(mul_legacy(asfloat(v28), asfloat(v33))); // 02a50
        v21 = m2 ? v21 : v27; // 02a54
        v22 = asuint(saturate(fadd(asfloat(v21), asfloat(v26)))); // 02a5c
        v26 = vcc ? v21 : v22; // 02a64
        j_02aa0 = j_02aa0 || (true); live = !(true); // 02a68
    }
    live = live || j_02a6c; // 02a6c
    if (live) {
        v21 = v8; // 02a6c
        j_02ab0 = j_02ab0 || (true); live = !(true); // 02a70
    }
    live = live || j_02a74; // 02a74
    if (live) {
        { float4 t = tex(e_0_6e0).Load(int3(uint2(v22, v21), 0)); v21 = asuint(t.x); } // 02a78
        v21 = asuint(float(v21 & 0xffu)); // 02a88
        v21 = asuint(mul_legacy(0.00392156886f, asfloat(v21))); // 02a8c
        v26 = asuint(saturate(fmad(asfloat(v21), asfloat(v21), asfloat(v26)))); // 02a94
    }
    live = live || j_02aa0; // 02aa0
    if (live) {
        v22 = asuint(mul_legacy(asfloat(v26), asfloat(v8))); // 02aa0
        v21 = asuint(mul_legacy(asfloat(v26), asfloat(v8))); // 02aa4
        v8 = v22; // 02aa8
    }
    live = live || j_02ab0; // 02ab0
    if (live) {
        vcc = ex && (0.0001f < asfloat(v8)); // 02ab0
        m2 = ex && (0.0001f < asfloat(v21)); // 02ab8
        m2 = vcc || m2; scc = m2; // 02ac4
        { bool t = m2; m26 = ex; ex = ex && t; scc = ex; } // 02ac8
        j_046b4 = j_046b4 || (!ex); live = !(!ex); // 02acc
    }
    if (live) {
        v21 = v13 >> (0x3u & 31u); // 02ae0
        v22 = 0x3u & v13; // 02ae4
        v25 = asuint(saturate(fadd(fmul(asfloat(v25), -2.0f), 1.0f))); // 02ae8
        v26 = asuint(mul_legacy(asfloat(v11), asfloat(v2))); // 02af0
        v21 = 0x1u & v21; // 02af4
        vcc = ex && (0x1u == v22); // 02af8
        m2 = ex && (0.0f == asfloat(v25)); // 02afc
        v22 = asuint(mul_legacy(asfloat(v10), asfloat(v2))); // 02b04
        { uint2 w = cbv_at(e_1_120, 96u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); } // 02b0c
        { uint2 w = cbv_at(e_1_120, 296u); s20 = view_dword(w, 0u); } // 02b14
        { s12 = c_1_0_272_0; s13 = c_1_0_272_1; s14 = c_1_0_272_2; s15 = c_1_0_272_3; } // 02b1c
        m8 = ex && (0x1u == v21); // 02b28
        v21 = asuint(mul_legacy(asfloat(v12), asfloat(v2))); // 02b30
        m10 = vcc || m8; scc = m10; // 02b34
        vcc = m10 && m2; scc = vcc; // 02b38
        v16 = asuint(fmad(asfloat(s19), asfloat(v26), asfloat(v16))); // 02b40
        v14 = asuint(fmad(asfloat(s19), asfloat(v21), asfloat(v14))); // 02b44
        v15 = asuint(fmad(asfloat(s19), asfloat(v22), asfloat(v15))); // 02b48
        scc = s20 != 0x0u; // 02b4c
        m28 = scc ? ex : false; // 02b50
        { bool t = vcc; m10 = ex; ex = ex && t; scc = ex; } // 02b54
        if (ex) { // 02b58
            { uint2 w = cbv_at(e_1_120, 184u); s15 = view_dword(w, 0u); } // 02b68
            v21 = s15; // 02b74
        }
        ex = m10 && !ex; scc = ex; // 02b78
        if (ex) { // 02b7c
            { uint2 w = cbv_at(e_1_120, 116u); s15 = view_dword(w, 0u); } // 02b8c
            v21 = asuint(fmad(asfloat(s15), asfloat(v25), asfloat(s17))); // 02b98
        }
        ex = m10; // 02ba0
        v26 = s16; // 02ba4
        v27 = s18; // 02ba8
        { bool t = vcc; m10 = ex; ex = ex && t; scc = ex; } // 02bac
        if (ex) { // 02bb0
            { uint2 w = cbv_at(e_1_120, 152u); s15 = view_dword(w, 0u); } // 02bc0
            v27 = s15; // 02bcc
        }
        ex = m10 && !ex; scc = ex; // 02bd0
        if (ex) { // 02bd4
            { uint2 w = cbv_at(e_1_120, 120u); s15 = view_dword(w, 0u); } // 02be4
            v27 = asuint(fmad(asfloat(s15), asfloat(v25), asfloat(v27))); // 02bf0
        }
        ex = m10; // 02bf4
        { uint2 w = cbv_at(e_1_120, 240u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); } // 02c04
        { bool t = vcc; m10 = ex; ex = ex && t; scc = ex; } // 02c0c
        if (ex) { // 02c10
            v22 = s18; // 02c18
        }
        ex = m10 && !ex; scc = ex; // 02c1c
        if (ex) { // 02c20
            v22 = asuint(fmad(asfloat(s17), asfloat(v25), asfloat(s16))); // 02c28
        }
        ex = m10; // 02c30
        { bool t = vcc; m10 = ex; ex = ex && t; scc = ex; } // 02c34
        if (ex) { // 02c38
            { uint2 w = cbv_at(e_1_120, 180u); s15 = view_dword(w, 0u); } // 02c4c
            v28 = s15; // 02c58
        }
        ex = m10 && !ex; scc = ex; // 02c5c
        if (ex) { // 02c60
            { uint2 w = cbv_at(e_1_120, 112u); s15 = view_dword(w, 0u); } // 02c74
            v28 = asuint(fmad(asfloat(s15), asfloat(v25), asfloat(v26))); // 02c80
        }
        ex = m10; // 02c88
        m10 = m2 != true; scc = m10; // 02c8c
        { bool t = m10; m10 = ex; ex = ex && t; scc = ex; } // 02c90
        if (ex) { // 02c94
            { uint2 w = cbv_at(e_1_120, 256u); s16 = view_dword(w, 0u); s17 = view_dword(w, 1u); s18 = view_dword(w, 2u); s19 = view_dword(w, 3u); } // 02ca4
            { uint2 w = cbv_at(e_1_120, 272u); s15 = view_dword(w, 0u); } // 02cac
            v26 = asuint(fsub(asfloat(s17), asfloat(s16))); // 02cb8
            v29 = asuint(fsub(asfloat(v2), asfloat(s16))); // 02cc0
            v30 = asuint(fsub(asfloat(s18), asfloat(v22))); // 02cc4
            v31 = asuint(fsub(asfloat(s19), asfloat(v28))); // 02cc8
            v32 = asuint(fsub(asfloat(s15), asfloat(v27))); // 02ccc
            v26 = asuint(rcp_(asfloat(v26))); // 02cd0
            v26 = asuint(saturate(mul_legacy(asfloat(v29), asfloat(v26)))); // 02cd4
            v29 = asuint(mul_legacy(asfloat(v26), asfloat(v26))); // 02cdc
            v26 = asuint(fadd(fmul(-2.0f, asfloat(v26)), 3.0f)); // 02ce0
            v26 = asuint(mul_legacy(asfloat(v29), asfloat(v26))); // 02ce8
            v27 = asuint(fmad(asfloat(v32), asfloat(v26), asfloat(v27))); // 02cec
            v28 = asuint(fmad(asfloat(v31), asfloat(v26), asfloat(v28))); // 02cf0
            v22 = asuint(fmad(asfloat(v26), asfloat(v30), asfloat(v22))); // 02cf4
        }
        ex = m10; // 02cf8
        v26 = 0x3f666666u; // 02cfc
        m8 = m8 != true; scc = m8; // 02d04
        { bool t = m8; m16 = ex; ex = ex && t; scc = ex; } // 02d0c
        if (ex) { // 02d10
            { uint2 w = cbv_at(e_1_120, 276u); s8 = view_dword(w, 0u); } // 02d20
            v26 = s8; // 02d2c
        }
        ex = m16; // 02d30
        v13 = v13 >> (0x6u & 31u); // 02d34
        v13 = 0x1u & v13; // 02d38
        m8 = ex && (0x1u == v13); // 02d3c
        m8 = m8 || vcc; scc = m8; // 02d44
        { bool t = m8; m16 = ex; ex = ex && t; scc = ex; } // 02d48
        if (ex) { // 02d4c
            v13 = asuint(mul_legacy(asfloat(v18), asfloat(v12))); // 02d50
            s8 = 0x3ba3d70au; // 02d54
            v29 = asuint(fmad(0.005f, asfloat(v24), asfloat(s8))); // 02d5c
            v13 = asuint(fmad(asfloat(v20), asfloat(v11), asfloat(v13))); // 02d68
            v13 = asuint(fmad(asfloat(v19), asfloat(v10), asfloat(v13))); // 02d6c
            v13 = asuint(mul_legacy(asfloat(v13), asfloat(v13))); // 02d70
            v13 = asuint(saturate(fmad(fneg(asfloat(v13)), asfloat(v13), 1.0f))); // 02d74
            v13 = asuint(mul_legacy(asfloat(v13), asfloat(v29))); // 02d7c
            v16 = asuint(fmad(asfloat(v13), asfloat(v20), asfloat(v16))); // 02d80
            v14 = asuint(fmad(asfloat(v13), asfloat(v18), asfloat(v14))); // 02d84
            v15 = asuint(fmad(asfloat(v13), asfloat(v19), asfloat(v15))); // 02d88
        }
        ex = m16 && !ex; scc = ex; // 02d8c
        if (ex) { // 02d90
            v13 = 0xc20u & v17; // 02d94
            m10 = ex && (0x5u != v23); // 02d9c
            m8 = ex && (0x0u == v13); // 02da4
            m0 = m0 && m8; scc = m0; // 02dac
            m0 = m0 && m10; scc = m0; // 02db0
            { bool t = m0; m0 = ex; ex = ex && t; scc = ex; } // 02db4
            if (ex) v13 = asuint(mul_legacy(asfloat(v18), asfloat(v12))); // 02db8
            s8 = 0x3ba3d70au; // 02dbc
            if (ex) v17 = asuint(fmad(0.005f, asfloat(v24), asfloat(s8))); // 02dc4
            if (ex) v13 = asuint(fmad(asfloat(v20), asfloat(v11), asfloat(v13))); // 02dd0
            if (ex) v13 = asuint(fmad(asfloat(v19), asfloat(v10), asfloat(v13))); // 02dd4
            if (ex) v13 = asuint(mul_legacy(asfloat(v13), asfloat(v13))); // 02dd8
            if (ex) v13 = asuint(saturate(fmad(fneg(asfloat(v13)), asfloat(v13), 1.0f))); // 02ddc
            if (ex) v13 = asuint(mul_legacy(asfloat(v13), asfloat(v17))); // 02de4
            if (ex) v16 = asuint(fmad(asfloat(v13), asfloat(v20), asfloat(v16))); // 02de8
            if (ex) v14 = asuint(fmad(asfloat(v13), asfloat(v18), asfloat(v14))); // 02dec
            if (ex) v15 = asuint(fmad(asfloat(v13), asfloat(v19), asfloat(v15))); // 02df0
        }
        ex = m16; // 02df4
        v13 = 0x3ecccccdu; // 02e00
        v13 = vcc ? v13 : 0x40200000u; // 02e08
        v13 = asuint(vmax(asfloat(v2), asfloat(v13))); // 02e10
        v17 = asuint(mul_legacy(asfloat(v13), asfloat(v28))); // 02e14
        v13 = asuint(sqrt_(asfloat(v27))); // 02e18
        s8 = contactFlags; // 02e20
        { bool t = m2; m2 = ex; ex = ex && t; scc = ex; } // 02e28
        if (ex) { // 02e2c
            v18 = 0x3e4ccccdu; // 02e30
            v18 = vcc ? v18 : 0x41000000u; // 02e38
            v19 = asuint(vmin(asfloat(v18), asfloat(v17))); // 02e40
            v18 = s8; // 02e48
        }
        ex = m2 && !ex; scc = ex; // 02e4c
        if (ex) { // 02e50
            v18 = asuint(fmad(0.65f, asfloat(v25), 1.0f)); // 02e54
            s0 = s8 & 0xffffffefu; scc = s0 != 0u; // 02e64
            v19 = s0; // 02e6c
            m0 = ex && (asfloat(v25) > asfloat(v24)); // 02e70
            v20 = asuint(fmad(asfloat(v17), asfloat(v18), -8.0f)); // 02e78
            v18 = m0 ? v19 : s8; // 02e80
            v19 = asuint(fmad(asfloat(v20), asfloat(v25), 8.0f)); // 02e88
        }
        ex = m2; // 02e90
        v20 = asuint(mul_legacy(asfloat(s13), asfloat(v12))); // 02e94
        v12 = asuint(mul_legacy(asfloat(s12), asfloat(v19))); // 02e98
        v17 = asuint(mul_legacy(asfloat(s13), asfloat(v19))); // 02e9c
        v19 = asuint(mul_legacy(asfloat(s14), asfloat(v19))); // 02ea0
        m8 = vcc != true; scc = m8; // 02ea8
        v20 = asuint(fmad(asfloat(s12), asfloat(v11), asfloat(v20))); // 02eac
        v11 = 0xfffffffdu + v23; // 02eb0
        v20 = asuint(fmad(asfloat(s14), asfloat(v10), asfloat(v20))); // 02eb4
        m0 = ex && (0x1u < v11); // 02eb8
        v11 = 0x3c4ccccdu; // 02ec0
        m2 = ex && (-0.0f > asfloat(v20)); // 02ec8
        m0 = m0 && m8; scc = m0; // 02ed4
        v10 = m2 ? 0x3f800000u : 0x0u; // 02ed8
        { bool t = m0; m8 = ex; ex = ex && t; scc = ex; } // 02ee0
        if (ex) { // 02ee4
            { uint2 w = cbv_at(e_1_120, 156u); s0 = view_dword(w, 0u); } // 02ef4
            v11 = s0; // 02f00
        }
        ex = m8; // 02f04
        v20 = 0x3f933333u; // 02f18
        v25 = asuint(fsub(asfloat(v16), asfloat(v12))); // 02f20
        v17 = asuint(fsub(asfloat(v14), asfloat(v17))); // 02f24
        v29 = m28 ? 0x40000000u : 0x3f800000u; // 02f28
        v19 = asuint(fsub(asfloat(v15), asfloat(v19))); // 02f30
        v12 = vcc ? v20 : 0x3fa00000u; // 02f34
        v23 = 0x40c00000u; // 02f3c
        v28 = v18 >> (0x2u & 31u); // 02f44
        v30 = v18 >> (0x9u & 31u); // 02f48
        v23 = vcc ? v23 : 0x42000000u; // 02f4c
        v30 = 0x1u & v30; // 02f54
        v23 = asuint(rcp_(asfloat(v23))); // 02f58
        { uint2 w = cbv_at(e_1_100, 360u); s30 = view_dword(w, 0u); s31 = view_dword(w, 1u); } // 02f60
        { uint2 w = cbv_at(e_1_120, 496u); s8 = view_dword(w, 0u); s9 = view_dword(w, 1u); s10 = view_dword(w, 2u); s11 = view_dword(w, 3u); s12 = view_dword(w, 4u); s13 = view_dword(w, 5u); s14 = view_dword(w, 6u); s15 = view_dword(w, 7u); s16 = view_dword(w, 8u); s17 = view_dword(w, 9u); s18 = view_dword(w, 10u); s19 = view_dword(w, 11u); s20 = view_dword(w, 12u); s21 = view_dword(w, 13u); s22 = view_dword(w, 14u); s23 = view_dword(w, 15u); } // 02f68
        { uint2 w = cbv_at(e_1_100, 376u); s28 = view_dword(w, 0u); s29 = view_dword(w, 1u); } // 02f70
        v33 = asuint(mul_legacy(asfloat(s31), asfloat(v16))); // 02f7c
        v20 = asuint(mul_legacy(asfloat(s11), asfloat(v25))); // 02f80
        v27 = asuint(mul_legacy(asfloat(s9), asfloat(v25))); // 02f84
        v31 = asuint(mul_legacy(asfloat(s8), asfloat(v25))); // 02f88
        { uint2 w = cbv_at(e_1_100, 392u); s8 = view_dword(w, 0u); s9 = view_dword(w, 1u); } // 02f8c
        { uint2 w = cbv_at(e_1_100, 408u); s0 = view_dword(w, 0u); s1 = view_dword(w, 1u); } // 02f94
        v20 = asuint(fmad(asfloat(s15), asfloat(v17), asfloat(v20))); // 02f9c
        v27 = asuint(fmad(asfloat(s13), asfloat(v17), asfloat(v27))); // 02fa0
        v31 = asuint(fmad(asfloat(s12), asfloat(v17), asfloat(v31))); // 02fa4
        v35 = asuint(mul_legacy(asfloat(s10), asfloat(v25))); // 02fa8
        v33 = asuint(fmad(asfloat(s29), asfloat(v14), asfloat(v33))); // 02fac
        v20 = asuint(fmad(asfloat(s19), asfloat(v19), asfloat(v20))); // 02fb0
        v27 = asuint(fmad(asfloat(s17), asfloat(v19), asfloat(v27))); // 02fb4
        v31 = asuint(fmad(asfloat(s16), asfloat(v19), asfloat(v31))); // 02fb8
        v16 = asuint(mul_legacy(asfloat(s30), asfloat(v16))); // 02fbc
        v35 = asuint(fmad(asfloat(s14), asfloat(v17), asfloat(v35))); // 02fc0
        v20 = asuint(fadd(asfloat(s23), asfloat(v20))); // 02fc4
        v27 = asuint(fsub(fneg(asfloat(s21)), asfloat(v27))); // 02fc8
        v31 = asuint(fadd(asfloat(s20), asfloat(v31))); // 02fd0
        v16 = asuint(fmad(asfloat(s28), asfloat(v14), asfloat(v16))); // 02fd4
        v35 = asuint(fmad(asfloat(s18), asfloat(v19), asfloat(v35))); // 02fd8
        v32 = asuint(rcp_(asfloat(v20))); // 02fdc
        v34 = asuint(fmul(fadd(asfloat(v27), asfloat(v20)), 0.5f)); // 02fe0
        v20 = asuint(fmul(fadd(asfloat(v31), asfloat(v20)), 0.5f)); // 02fe8
        v33 = asuint(fmad(asfloat(s9), asfloat(v15), asfloat(v33))); // 02ff4
        v16 = asuint(fmad(asfloat(s8), asfloat(v15), asfloat(v16))); // 02ff8
        v15 = asuint(fadd(asfloat(s22), asfloat(v35))); // 02ffc
        v17 = asuint(fadd(asfloat(s1), asfloat(v33))); // 03000
        v33 = asuint(fadd(asfloat(s0), asfloat(v16))); // 03004
        v25 = asuint(fmad(asfloat(v34), asfloat(v32), fneg(asfloat(v9)))); // 03008
        v14 = asuint(fmad(asfloat(v20), asfloat(v32), fneg(asfloat(v7)))); // 03010
        v16 = 0xffffffffu; // 03018
        v19 = asuint(rcp_(asfloat(v17))); // 0301c
        v17 = 0x1u & v28; // 03020
        v25 = asuint(mul_legacy(asfloat(v25), asfloat(v23))); // 03024
        v27 = asuint(mul_legacy(asfloat(v14), asfloat(v23))); // 03028
        v28 = asuint(mul_legacy(asfloat(v15), asfloat(v32))); // 0302c
        v20 = asuint(mul_legacy(asfloat(v20), asfloat(v32))); // 03030
        vcc = ex && (0x1u == v17); // 03034
        v14 = asuint(mul_legacy(asfloat(s65), asfloat(v25))); // 03038
        v31 = asuint(mul_legacy(asfloat(s64), asfloat(v27))); // 0303c
        m0 = ex; // 03040
        v17 = asuint(fmad(asfloat(v19), fneg(asfloat(v33)), asfloat(v28))); // 03044
        v15 = vcc ? v22 : v21; // 0304c
        v14 = asuint(mul_legacy(asfloat(v14), asfloat(v14))); // 03050
        v22 = asuint(mul_legacy(asfloat(v17), asfloat(v23))); // 03054
        v17 = vcc ? v26 : v13; // 03058
        v14 = asuint(fmad(asfloat(v31), asfloat(v31), asfloat(v14))); // 0305c
        v26 = asuint(mul_legacy(asfloat(v33), asfloat(v19))); // 03060
        v31 = asuint(mul_legacy(asfloat(v27), asfloat(v29))); // 03064
        v33 = asuint(mul_legacy(asfloat(v25), asfloat(v29))); // 03068
        v29 = asuint(mul_legacy(asfloat(v22), asfloat(v29))); // 0306c
        v14 = asuint(rsq_(asfloat(v14))); // 03070
        v19 = asuint(mul_legacy(asfloat(v34), asfloat(v32))); // 03074
        v7 = asuint(fmad(asfloat(v31), asfloat(v14), asfloat(v7))); // 03078
        v9 = asuint(fmad(asfloat(v33), asfloat(v14), asfloat(v9))); // 0307c
        v26 = asuint(fmad(asfloat(v29), asfloat(v14), asfloat(v26))); // 03080
        v14 = 0x3f800000u; // 03084
        ex = ex && (0x1u == v30); // 03088
        if (ex) v14 = asuint(fsub(asfloat(v28), asfloat(v26))); // 0308c
        if (ex) v16 = asuint(fsub(asfloat(v26), asfloat(v14))); // 03090
        if (ex) v14 = asuint(vmax(abs(asfloat(v14)), asfloat(v16))); // 03094
        if (ex) v16 = 0x0u; // 0309c
        ex = m0; // 030a0
        m28 = ex;
        ray.x = asfloat(v7); ray.y = asfloat(v9); ray.z = asfloat(v26);
        ray.dx = asfloat(v27); ray.dy = asfloat(v25); ray.dz = asfloat(v22);
        ray.t = asfloat(v23);
        mat.thick = asfloat(v14);
        mat.scale = asfloat(v12);
        mat.jitter = asfloat(v24);
        mat.opacityNeg = asfloat(v13); mat.opacityPos = asfloat(v17);
        mat.biasNeg = asfloat(v15); mat.biasPos = asfloat(v21);
        mat.farDepth = fadd(asfloat(s55), 1.0f);
        mat.relative = (contactFlags & 512u) == 0u;

        // The two modes issue the same four initial taps. Keep them in
        // flight together, and retain tap 1 * tap 0 in that order.
        ContactSample sA = contact_sample(tex_heap01, ray, mat.jitter);
        contact_step(ray, mat.scale, false);
        ContactSample sB = contact_sample(tex_heap01, ray, mat.jitter);
        contact_step(ray, mat.scale, false);
        ContactSample sC = contact_sample(tex_heap01, ray, mat.jitter);
        contact_step(ray, mat.scale, false);
        ContactSample sD = contact_sample(tex_heap01, ray, mat.jitter);
        float cA = evaluate_contact(mat, sA, false, false);
        float cB = evaluate_contact(mat, sB, false, false);
        float cC = evaluate_contact(mat, sC, false, false);
        float cD = evaluate_contact(mat, sD, false, false);
        visibility = mul_legacy(mul_legacy(mul_legacy(cB, cA), cC), cD);

        // Probe even when this lane's visibility is zero. Other lanes in
        // its console wave may still need the result.
        if (probeMode) {
            float u = fadd(ray.x, ray.dx);
            float v = fadd(ray.y, ray.dy);
            float pu = fmad(fsub(asfloat(v20), u), mat.jitter, u);
            float pv = fmad(fsub(asfloat(v19), v), mat.jitter, v);
            float probe = tex(e_0_540).SampleLevel(samp_4, float2(pu, pv), 0.0f).x;
            if (probe < 0.0f) InterlockedOr(wave_flags[wave_slot], 1u);
        }
    }
    bool runTail = true;
    if (probeMode) {
        GroupMemoryBarrierWithGroupSync();
        runTail = wave_flags[wave_slot] != 0u;
    }
    if (live) {
        if (runTail) {
            // This factor is observed only for nonnegative depth.
            bool allow = !probeMode && (v18 & 16u) == 0u;
            mat.opacityPos = mul_legacy(allow ? 1.0f : 0.0f, mat.opacityPos);
            // The compiler can leave a forced unroll serialized. Issue four
            // independent depth requests before consuming any of them.
            [loop]
            for (uint block = 0; block < 2; ++block) {
                // A pending mul_legacy maps either signed zero to +0,
                // including when the other operand is NaN or infinity.
                if (visibility == 0.0f) {
                    visibility = 0.0f;
                    break;
                }
                contact_step(ray, mat.scale, probeMode);
                ContactSample sA = contact_sample(tex_heap01, ray, mat.jitter);
                contact_step(ray, mat.scale, probeMode);
                ContactSample sB = contact_sample(tex_heap01, ray, mat.jitter);
                contact_step(ray, mat.scale, probeMode);
                ContactSample sC = contact_sample(tex_heap01, ray, mat.jitter);
                ContactSample sD;
                if (!probeMode && block == 1) {
                    // 0x3b4c..0x3b7c has different rounding from a normal step.
                    float k = mul_legacy(mat.scale, mat.jitter);
                    float u = fadd(fmad(k, ray.dx, ray.dx), ray.x);
                    float v = fadd(fmad(k, ray.dy, ray.dy), ray.y);
                    sD.depth = tex_heap01.SampleLevel(samp_4, float2(u, v), 0.0f).x;
                    sD.z = fadd(fmad(k, ray.dz, ray.dz), ray.z);
                    sD.t = mul_legacy(ray.t, mat.scale);
                } else {
                    contact_step(ray, mat.scale, probeMode);
                    sD = contact_sample(tex_heap01, ray, mat.jitter);
                }
                float cA = evaluate_contact(mat, sA, true, probeMode);
                float cB = evaluate_contact(mat, sB, true, probeMode);
                float cC = evaluate_contact(mat, sC, true, probeMode);
                float cD = evaluate_contact(mat, sD, true, probeMode);
                visibility = probeMode ? mul_legacy(cA, visibility) : mul_legacy(visibility, cA);
                visibility = probeMode ? mul_legacy(cB, visibility) : mul_legacy(visibility, cB);
                visibility = probeMode ? mul_legacy(cC, visibility) : mul_legacy(visibility, cC);
                visibility = probeMode ? mul_legacy(cD, visibility) : mul_legacy(visibility, cD);
            }
        }
        v7 = asuint(visibility);
    }
    if (live) {
        ex = m28; // 0468c
        v9 = asuint(fadd(-1.0f, asfloat(v7))); // 04690
        v2 = asuint(saturate(mul_legacy(asfloat(v11), asfloat(v2)))); // 04694
        v9 = asuint(fmad(asfloat(v9), asfloat(v10), 1.0f)); // 0469c
        v7 = asuint(fsub(asfloat(v7), asfloat(v9))); // 046a4
        v9 = asuint(saturate(fmad(asfloat(v7), asfloat(v2), asfloat(v9)))); // 046a8
        v8 = asuint(mul_legacy(asfloat(v9), asfloat(v8))); // 046b0
    }
    live = live || j_046b4; // 046b4
    if (live) {
        ex = m24; // 046b4
        v2 = asuint(fsub(1.0f, asfloat(v8))); // 046c0
        v14 = asuint(fsub(1.0f, asfloat(v3))); // 046c4
        v9 = asuint(fsub(1.0f, asfloat(v4))); // 046c8
        v10 = asuint(fsub(1.0f, asfloat(v5))); // 046cc
        { uint2 w = cbv_at(e_1_120, 88u); s0 = view_dword(w, 0u); } // 046d4
        v8 = asuint(fmad(asfloat(s0), asfloat(v2), asfloat(v8))); // 046e0
        v3 = asuint(fmad(asfloat(s0), asfloat(v14), asfloat(v3))); // 046e4
        v4 = asuint(fmad(asfloat(s0), asfloat(v9), asfloat(v4))); // 046e8
        v5 = asuint(fmad(asfloat(s0), asfloat(v10), asfloat(v5))); // 046ec
    }
    live = live || j_046f0; // 046f0
    live = live || j_07d78; // 07d78
    if (live) {
        ex = m66; // 07d78
        v7 = asuint(sqrt_(asfloat(v8))); // 07d90
        vcc = ex && (0xffffffffu == v6); // 07d94
        v6 = v3; // 07d98
        scc = vcc; s0 = scc ? 1u : 0u; // s_bcnt1 of VCC: this lane's bit // 07d9c
        v8 = v7; // 07da0
        v9 = v7; // 07da4
        v10 = v7; // 07da8
        rwtex(e_0_7e0)[uint2(v0, v1)] = asfloat(uint4(v7, v8, v9, v10)); // 07db0
        rwtex(e_0_7c0)[uint2(v0, v1)] = asfloat(uint4(v3, v4, v5, v6)); // 07db8
    }
    // j_07e70: a target past the lifted range

    // ---- 0x7d9c-0x7e68: where any thread of the console wave has VCC set at 0x7d94 (v6 = -1 under the
    // EXEC of 0xff0), the first lane sets bit 14 of the tile's word in the buffer at table 0 +0x780,
    // index tx + ty * nx + 2 * nx * ny (nx, ny: the width and height of table 1 +0x80, dwords 0x44 and
    // 0x48, in tiles of 16, rounded up). The word and the value written are the same for every thread
    // of the group; here the first lane of each host wave that holds such a thread writes it. ----
    bool mark = live && scc;
    if (WaveActiveAnyTrue(mark) && WaveIsFirstLane())
    {
        uint2 wh = raw_const(e_1_80, sh_1_80, 0x44u);                          // 0x7dfc
        uint nx = (uint(asfloat(view_dword(wh, 0u))) + 15u) >> 4u;      // 0x7e08, 0x7e1c, 0x7e24
        uint ny = (uint(asfloat(view_dword(wh, 1u))) + 15u) >> 4u;      // 0x7e0c, 0x7e20, 0x7e28
        uint i = (nx * (s86 >> 4u) + (s87 >> 4u)) + ((ny * nx) << 1u);  // 0x7df0-0x7e3c
        uint w = typed_rw_x(e_0_780, i) | 0x4000u;                   // 0x7e44, 0x7e54
        typed_rw_store(e_0_780, i, w);                               // 0x7e68
    }
}
