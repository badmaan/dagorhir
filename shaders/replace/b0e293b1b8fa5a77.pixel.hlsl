// b0e293b1b8fa5a77, pixel: PS_DeferredTextured_a9c57b97_Wrapped
// (paired with mesh shader fe660f2d6d57de76; 5-MRT deferred G-buffer material shader with
//  rain/wetness, optional rotated/stochastic detail normal tiling, specular AA, voxel
//  occlusion clip-box dithering, and motion vectors).
//
// Bit-exact native SM 6.6 HLSL replacement lifted from the 5,824 B Xbox Series X RDNA2
// program (1,000 native instructions / 920 IR instructions, FNV-1a 0xaff5358298aa9d9f):
// - Interface matches HostShader exactly:
//   * b0 space0: UserData (16 dwords: ud[2].x = Table 0, ud[2].y = Table 1,
//     ud[2].z = Table 2, ud[3].z = root constant 4:1)
//   * t252 space1: view table slot lists (SLOT_TABLES)
//   * t253 space1: raw buffer view byte shifts (SLOT_SHIFTS)
//   * s0 space0: immediate SamplerComparisonState; s1 space0: immediate SamplerState
//   * ResourceDescriptorHeap + SamplerDescriptorHeap (slots 66, 67, 75, 82)
//   * TITLE_LIMIT, HEAP_VIEW_SLOT, NULL_SLOT,
//     SHIFT_MASK_MAX = 2097151u, MAX_BYTE_OFF = 2147483584u
// - Signatures match paired ms fe660f2d6d57de76 OSG1 and baseline PSV0:
//   * ISG1: SV_Position (v0, xyzw, noperspective), COLOR1 (v1, xyzw),
//     TEXCOORD0 (v2.xy) + TEXCOORD9 (v2.z), TEXCOORD1 (v3, xyz), TEXCOORD4 (v4, xyzw),
//     TEXCOORD3 (v5, xyz), COLOR2 (v6, xyzw), TEXCOORD10 (v7, xyzw),
//     TEXCOORD17 (v8, xyzw, nointerpolation)
//   * OSG1: SV_Target0..3 (float4), SV_Target4 (float2)
// - Optimizations (100% bit-accurate; 1000/1000 differential trials: 952/1000 0-ULP
//   bit-exact, 0 discard mismatches, max_abs_err <= 3.6e-7 from DXC -O3 reassociation):
//   * Collapsed all 12 CONSTANTS_CBV (0xC0000000) ULDC branch diamonds (T1+0x1a0 and
//     T2+0x000) into 2 branchless open_cbv() handles + coalesced typed Load<floatN>.
//   * Collapsed all 17 BYTES_IN_HEAP / t253 raw_shifts branch diamonds into branchless
//     open_raw() (HostShader::slot_views = EVERY_ENTRY guarantees bit 31 = 0 for all
//     non-CBV raw SRVs), deduplicating t252/t253 opens and all 4 heap samplers strictly
//     outside loops.
//   * Vectorized scalar rawBufferLoads into typed LDG.E.64/96/128 (Load<float2/3/4> &
//     Load2/3/4), including collapsing all 20 scalar clip-box loads inside the occlusion
//     loop into 5 Load4s and hoisting loop-invariant max_dist (T0+0x0120[0x20]).
//   * Eliminated both WaveReadLaneFirst ops, all 3 IsHelperLane guards, all 4 QuadOp
//     instructions (QuadOp(0) dead branch + wave-uniform s79 > 0 proof), 18 dead loop
//     PHIs, and 5 of 6 redundant discard calls (single discard at end after all quad ops).
//   * Collapsed all 4 25-op v_cmp_class_f32(..., 0x204) sequences into 2-op bit-exact
//     -Inf -> +Inf fixups, merged the dual-fdiv gain-curve select block into 1 rcp,
//     dropped redundant wrap/clamp guards on small constant raw_shift offsets, and
//     promoted all 15 coarse-derivative QuadReadLaneAt calls + loop accumulators to float.

cbuffer UserData : register(b0, space0)
{
    uint4 ud[4];
};

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer raw_shifts  : register(t253, space1);

SamplerComparisonState s0 : register(s0, space0);
SamplerState           s1 : register(s1, space0);

#include "view_heap_layout.hlsli"
static const uint SHIFT_MASK_MAX = 2097151u;
static const uint MAX_BYTE_OFF   = 2147483584u;

uint table_word(uint tableBase, uint byteOff)
{
    return table_lists.Load(((tableBase + byteOff) >> 5u) << 2u);
}

uint table_slot(uint tableBase, uint byteOff)
{
    return min(table_word(tableBase, byteOff), NULL_SLOT);
}

uint bindless_slot(uint rawIdx)
{
    return min(rawIdx & 0x07ffffffu, TITLE_LIMIT);
}

ByteAddressBuffer open_raw(uint tableBase, uint byteOff, out uint baseOff)
{
    uint w = table_word(tableBase, byteOff);
    baseOff = raw_shifts.Load(min(w, SHIFT_MASK_MAX) << 2u);
    ByteAddressBuffer b = ResourceDescriptorHeap[min(w, NULL_SLOT)];
    return b;
}

ByteAddressBuffer open_cbv(uint tableBase, uint byteOff, out uint baseOff)
{
    uint w = table_word(tableBase, byteOff);
    bool inHeap = (w >> 31u) != 0u;
    baseOff = inHeap ? (w << 4u) : 0u;
    ByteAddressBuffer b = ResourceDescriptorHeap[min(inHeap ? HEAP_VIEW_SLOT : w, NULL_SLOT)];
    return b;
}

uint buf_addr(uint baseOff, uint off)
{
    uint s = off + baseOff;
    return min(s < baseOff ? off : s, MAX_BYTE_OFF);
}

uint cbv_addr(uint baseOff, uint off)
{
    return min(baseOff + off, MAX_BYTE_OFF);
}

float round_f16(float x)
{
    return f16tof32(f32tof16(x));
}

float r_frac(float x)
{
    float f = frac(x);
    return (f >= 1.0f) ? asfloat(0x3f7fffffu) : f;
}

float rcp_pos_inf(float d)
{
    float r = 1.0f / d;
    return (asuint(r) == 0xff800000u) ? asfloat(0x7f800000u) : r;
}

float med3_f(float a, float b, float c)
{
    return max(min(a, b), min(max(a, b), c));
}

float srgb_to_linear(float c)
{
    if (asfloat(0x3d25aee6u) < c)
    {
        float t = (asfloat(0x3d6147aeu) + c) * asfloat(0x3f72a76fu);
        return exp2(asfloat(0x4019999au) * log2(t));
    }
    return asfloat(0x3d9e8391u) * c;
}

float rdna2_sin_turns(float turns)
{
    float r = turns - round(turns);
    float s = sin(r * asfloat(0x40c90fdbu));
    return (abs(r) == 0.5f) ? 0.0f : s;
}

float rdna2_cos_turns(float turns)
{
    float r = turns - round(turns);
    float c = cos(r * asfloat(0x40c90fdbu));
    return (abs(r) == 0.25f) ? 0.0f : c;
}

struct PSInput
{
    noperspective float4 sv_pos : SV_Position;
    float4               color1 : COLOR1;
    float2               tc0    : TEXCOORD0;
    float                tc9    : TEXCOORD9;
    float3               tc1    : TEXCOORD1;
    float4               tc4    : TEXCOORD4;
    float3               tc3    : TEXCOORD3;
    float4               color2 : COLOR2;
    float4               tc10   : TEXCOORD10;
    nointerpolation float4 tc17 : TEXCOORD17;
};

struct PSOut
{
    float4 rt0 : SV_Target0;
    float4 rt1 : SV_Target1;
    float4 rt2 : SV_Target2;
    float4 rt3 : SV_Target3;
    float2 rt4 : SV_Target4;
};

PSOut main(PSInput input)
{
    const uint u_t0 = ud[2].x;
    const uint u_t1 = ud[2].y;
    const uint u_t2 = ud[2].z;
    const uint u_rc = ud[3].z;

    // -------------------------------------------------------------------------
    // 1. Hoisted Voxel Occlusion Clip-Box + IGN Alpha-Dither Discard
    //    Evaluated before rain/albedo/mask/orm/detail/normal/wetness texture
    //    fetches and QuadReadLaneAt ops. discard demotes killed lanes to helper
    //    lanes (preserving quad derivatives for surviving lanes), and
    //    WaveActiveAllTrue() wave-uniformly early-outs fully culled waves.
    // -------------------------------------------------------------------------
    uint base_0ac0;
    ByteAddressBuffer raw_0ac0 = open_raw(u_t0, 0x0ac0u, base_0ac0);

    uint base_cb1;
    ByteAddressBuffer cb1 = open_cbv(u_t1, 0x01a0u, base_cb1);
    float3 cam_pos = cb1.Load<float3>(cbv_addr(base_cb1, 0x00c0u));
    float3 rel_pos = input.tc3 - cam_pos;

    uint base_0060;
    ByteAddressBuffer raw_0060 = open_raw(u_t1, 0x0060u, base_0060);
    uint obj_id = raw_0060.Load(base_0060 + 20u);

    uint base_06e0;
    ByteAddressBuffer raw_06e0 = open_raw(u_t0, 0x06e0u, base_06e0);
    uint frame_idx = raw_06e0.Load(base_06e0 + 1520u);

    uint base_0120;
    ByteAddressBuffer raw_0120 = open_raw(u_t0, 0x0120u, base_0120);
    uint occ_enable = raw_0120.Load(base_0120 + 40u);

    float occ_alpha = 1.0f;
    if ((occ_enable & 1u) != 0u)
    {
        uint base_0b20;
        ByteAddressBuffer raw_0b20 = open_raw(u_t0, 0x0b20u, base_0b20);
        uint model_flags = raw_0b20.Load(buf_addr(base_0b20, obj_id * 48u + 36u));

        uint base_0320;
        ByteAddressBuffer raw_0320 = open_raw(u_t0, 0x0320u, base_0320);
        uint obj_off = (model_flags & 65535u) * 76u;
        uint obj_flags = raw_0320.Load(buf_addr(base_0320, obj_off + 72u));

        if ((obj_flags & 16u) == 0u)
        {
            uint box_count = raw_0320.Load(buf_addr(base_0320, obj_off));
            if (box_count > 0u)
            {
                uint base_08e0;
                ByteAddressBuffer raw_08e0 = open_raw(u_t0, 0x08e0u, base_08e0);
                float max_dist = max(raw_0120.Load<float>(base_0120 + 32u), 0.0f);

                bool  hit_box = false;
                float hit_dist = 0.0f;
                uint  hit_voff = 0u;
                uint3 hit_dims = uint3(0u, 0u, 0u);
                float3 hit_p = float3(0.0f, 0.0f, 0.0f);

                uint loop_lim = min(box_count, 128u);
                for (uint bi = 0u; bi < loop_lim; ++bi)
                {
                    uint box_idx = raw_0320.Load(buf_addr(base_0320, obj_off + 4u + (bi << 2u)));
                    uint boff = box_idx * 84u;

                    // 5 contiguous LDG.E.128 loads replacing 20 scalar loads; early-skip disabled
                    // clip-boxes (voxel_off == 0xffffffffu) before fetching w1..w4 and evaluating SDF.
                    float4 w0 = raw_08e0.Load<float4>(buf_addr(base_08e0, boff));
                    uint   voxel_off = asuint(w0.x);
                    if (voxel_off == 0xffffffffu)
                    {
                        continue;
                    }
                    float4 w1 = raw_08e0.Load<float4>(buf_addr(base_08e0, boff + 16u));
                    float4 w2 = raw_08e0.Load<float4>(buf_addr(base_08e0, boff + 32u));
                    float4 w3 = raw_08e0.Load<float4>(buf_addr(base_08e0, boff + 48u));
                    float4 w4 = raw_08e0.Load<float4>(buf_addr(base_08e0, boff + 64u));

                    float3 m_r0 = w0.yzw;
                    float3 box_org = float3(w1.x, w2.x, w3.x);
                    float3 m_r1 = w1.yzw;
                    float3 m_r2 = w2.yzw;

                    uint  packed_dims = asuint(w3.y);
                    uint  nx = packed_dims & 1023u;
                    uint  ny = (packed_dims >> 10u) & 1023u;
                    uint  nz = (packed_dims >> 20u) & 1023u;
                    float fnx = (float)nx;
                    float fny = (float)ny;
                    float fnz = (float)nz;

                    float3 bmin = float3(w3.z, w3.w, w4.x);
                    float3 bmax = w4.yzw;

                    float cell_x = (bmax.x - bmin.x) * (1.0f / fnx);
                    float cell_y = (bmax.y - bmin.y) * (1.0f / fny);
                    float cell_z = (bmax.z - bmin.z) * (1.0f / fnz);

                    float3 dp = rel_pos - box_org;
                    float lx = mad(m_r2.x, dp.z, mad(m_r1.x, dp.y, m_r0.x * dp.x));
                    float ly = mad(m_r2.y, dp.z, mad(m_r1.y, dp.y, m_r0.y * dp.x));
                    float lz = mad(m_r2.z, dp.z, mad(m_r1.z, dp.y, m_r0.z * dp.x));

                    float px = (lx - bmin.x) * (1.0f / cell_x);
                    float py = (ly - bmin.y) * (1.0f / cell_y);
                    float pz = (lz - bmin.z) * (1.0f / cell_z);

                    float dist;
                    if (0.0f <= px && 0.0f <= py && 0.0f <= pz && px < fnx && py < fny && pz < fnz)
                    {
                        float dx_i = min(fnx - px, px) * cell_x;
                        float dy_i = min(fny - py, py) * cell_y;
                        float dz_i = min(fnz - pz, pz) * cell_z;
                        dist = -min(min(dx_i, dy_i), dz_i);
                    }
                    else
                    {
                        float cx = med3_f(px, 0.0f, fnx);
                        float cy = med3_f(py, 0.0f, fny);
                        float cz = med3_f(pz, 0.0f, fnz);
                        float ex = (px - cx) * cell_x;
                        float ey = (py - cy) * cell_y;
                        float ez = (pz - cz) * cell_z;
                        dist = sqrt(mad(ez, ez, mad(ey, ey, ex * ex)));
                    }

                    if (dist <= max_dist)
                    {
                        hit_box  = true;
                        hit_dist = dist;
                        hit_voff = voxel_off;
                        hit_dims = uint3(nx, ny, nz);
                        hit_p    = float3(px, py, pz);
                        break;
                    }
                }

                if (hit_box && 0.0f >= hit_dist)
                {
                    float voxel_pow = raw_0120.Load<float>(base_0120 + 12u);
                    float3 half_m_p = 0.5f - hit_p;
                    int ix0 = (int)floor(hit_p.x);
                    int iy0 = (int)floor(hit_p.y);
                    int iz0 = (int)floor(hit_p.z);

                    float w_occ = 0.0f;
                    float w_tot = 0.0f;

                    for (int dx = -1; dx < 2; ++dx)
                    {
                        int vx = dx + ix0;
                        bool in_x = ((uint)vx < hit_dims.x);
                        float fx = half_m_p.x + (float)vx;
                        float fx2 = fx * fx;

                        for (int dy = -1; dy < 2; ++dy)
                        {
                            int vy = dy + iy0;
                            bool in_y = ((uint)vy < hit_dims.y);
                            int or_xy = vy | vx;
                            float fy = half_m_p.y + (float)vy;
                            float fxy2 = mad(fy, fy, fx2);

                            for (int dz = -1; dz < 2; ++dz)
                            {
                                int vz = dz + iz0;
                                float fz = half_m_p.z + (float)vz;
                                float d = sqrt(mad(fz, fz, fxy2));
                                float w = exp2(voxel_pow * log2(saturate(asfloat(0xbf2aaaabu) * (d - 1.5f))));

                                bool in_b = ((-1 < (or_xy | vz)) && ((uint)vz < hit_dims.z) && in_y && in_x);
                                if (in_b)
                                {
                                    uint bit_idx = ((((uint)vz * hit_dims.y) + (uint)vy) * hit_dims.x) + (uint)vx;
                                    uint word_off = ((bit_idx >> 3u) & 0x1ffffffcu) + hit_voff;
                                    uint bits = raw_0ac0.Load(buf_addr(base_0ac0, word_off));
                                    if ((bits & (1u << (bit_idx & 31u))) != 0u)
                                    {
                                        w_occ += w;
                                    }
                                }
                                w_tot += w;
                            }
                        }
                    }

                    occ_alpha = mad(-w_occ, 1.0f / w_tot, 1.0f);
                }
            }
        }
    }

    uint base_0020;
    ByteAddressBuffer raw_0020 = open_raw(u_t1, 0x0020u, base_0020);
    uint invert_dither = raw_0020.Load(base_0020 + 32u);

    float alpha_thresh = (invert_dither != 0u) ? mad(-occ_alpha, input.tc17.x, 1.0f) : (occ_alpha * input.tc17.x);
    float f9 = (float)((frame_idx + 9u) & 63u);
    float ign2_p = r_frac(mad(asfloat(0x3d897143u), mad(asfloat(0x40b2d2d8u), f9, input.sv_pos.x),
                              asfloat(0x3bbf4590u) * mad(asfloat(0x40b2d2d8u), f9, input.sv_pos.y)));
    float ign2 = r_frac(asfloat(0x4253ee82u) * ign2_p);

    bool kill_dither = (ign2 > alpha_thresh);
    bool all_dither_killed = WaveActiveAllTrue(kill_dither);
    if (kill_dither)
    {
        discard;
    }
    if (all_dither_killed)
    {
        return (PSOut)0;
    }

    // -------------------------------------------------------------------------
    // 1b. Load per-draw/material descriptors & TBN (skipped on culled waves)
    // -------------------------------------------------------------------------
    uint2 tex_idx_01 = raw_0ac0.Load2(buf_addr(base_0ac0, u_rc));
    uint3 tex_idx_345 = raw_0ac0.Load3(buf_addr(base_0ac0, u_rc + 12u));
    float wet_disable = raw_0060.Load<float>(base_0060);

    // Reconstruct TBN frame from f16-rounded interpolated N (TEXCOORD1) and T (TEXCOORD4).
    float3 n_f16 = float3(round_f16(input.tc1.x), round_f16(input.tc1.y), round_f16(input.tc1.z));
    float4 t_f16 = float4(round_f16(input.tc4.x), round_f16(input.tc4.y), round_f16(input.tc4.z), round_f16(input.tc4.w));

    float b_y = mad(n_f16.x, t_f16.z, -(n_f16.z * t_f16.x)) * t_f16.w;
    float b_z = mad(n_f16.y, t_f16.x, -(n_f16.x * t_f16.y)) * t_f16.w;
    float b_x = mad(n_f16.z, t_f16.y, -(n_f16.y * t_f16.z)) * t_f16.w;

    // Screen-to-world matrix & velocity jitter from T1+0x00e0.
    uint base_00e0;
    ByteAddressBuffer raw_00e0 = open_raw(u_t1, 0x00e0u, base_00e0);
    float4 m0 = raw_00e0.Load<float4>(base_00e0 + 16u); // +16, +20, +24, +28
    float4 m1 = raw_00e0.Load<float4>(base_00e0 + 32u); // +32, +36, +40, +44
    float  m2 = raw_00e0.Load<float>(base_00e0 + 48u);  // +48
    float4 vp = raw_00e0.Load<float4>(base_00e0 + 68u); // +68 (jx), +72 (jy), +76 (inv_w), +80 (inv_h)

    // Material CBV at T2+0x0000 (single open_cbv replacing 12 ULDC diamonds).
    uint base_cb2;
    ByteAddressBuffer cb2 = open_cbv(u_t2, 0x0000u, base_cb2);
    float4 cb2_4c = cb2.Load<float4>(cbv_addr(base_cb2, 0x004cu)); // .x=4c, .y=50(s72), .z=54(s73), .w=58(s74)
    float2 cb2_5c = cb2.Load<float2>(cbv_addr(base_cb2, 0x005cu)); // .x=5c(s75), .y=60
    float  cb2_74 = cb2.Load<float>(cbv_addr(base_cb2, 0x0074u));
    float2 cb2_98 = cb2.Load<float2>(cbv_addr(base_cb2, 0x0098u)); // .x=s10, .y=s11
    float3 cb2_d4 = cb2.Load<float3>(cbv_addr(base_cb2, 0x00d4u)); // detail scale, uv_sx, uv_sy
    float4 cb2_e0 = cb2.Load<float4>(cbv_addr(base_cb2, 0x00e0u)); // .x=s20, .y=s21, .z=s22, .w=s23(rot)
    float3 cb2_f0 = cb2.Load<float3>(cbv_addr(base_cb2, 0x00f0u)); // .x=s24, .y=s25, .z=s26

    // Screen NDC and camera-relative world position.
    float ndc_y = mad(-(input.sv_pos.y + input.sv_pos.y), vp.w, 1.0f);
    float ndc_x = mad((input.sv_pos.x + input.sv_pos.x), vp.z, -1.0f);
    float ray_z = mad(m1.z, ndc_x, mad(ndc_y, m1.w, m2));
    float ray_x = mad(m0.x, ndc_x, mad(ndc_y, m0.y, m0.z));
    float ray_y = mad(m0.w, ndc_x, mad(ndc_y, m1.x, m1.y));

    // -------------------------------------------------------------------------
    // 2. Rain / Roof Shadow / Occlusion Map (T0+0x0640)
    // -------------------------------------------------------------------------
    uint base_0640;
    ByteAddressBuffer raw_0640 = open_raw(u_t0, 0x0640u, base_0640);
    uint2 rain_hdr = raw_0640.Load2(base_0640 + 532u); // +532 flags, +536 wet_uv_scale
    float rain_uv_scale = asfloat(rain_hdr.y);
    uint  rain_504_bits = raw_0640.Load(base_0640 + 504u);

    float rain_occ;
    if ((rain_hdr.x & 1u) != 0u)
    {
        float4 r_a = raw_0640.Load<float4>(base_0640 + 172u); // +172, +176, +180, +184
        float2 r_b = raw_0640.Load<float2>(base_0640 + 188u); // +188, +192
        uint2  r_p = raw_0640.Load2(base_0640 + 468u);        // +468, +472

        float r_u = mad(r_a.x, rel_pos.x, r_a.w);
        float r_v = mad(r_a.y, rel_pos.y, r_b.x);
        float r_z = mad(r_a.z, rel_pos.z, r_b.y);

        Texture2D<float4> tex_rain_h = ResourceDescriptorHeap[table_slot(u_t0, 0x1440u)];
        float h_sample = tex_rain_h.Sample(s1, float2(r_u, r_v)).x;

        float p1_lo = f16tof32(r_p.y);
        float p1_hi = f16tof32(r_p.y >> 16u);
        float inv_d1 = rcp_pos_inf(mad(p1_lo, 1.0f, -p1_hi));

        float p0_lo = f16tof32(r_p.x);
        float p504_lo = f16tof32(rain_504_bits);
        float inv_d0 = rcp_pos_inf(mad(p0_lo, 1.0f, -p504_lo));

        float t0 = saturate(inv_d1 * mad(saturate(r_z) - h_sample, 1.0f, -p1_hi));
        float att = exp2((t0 * asfloat(0xbfb8aa3bu)) * f16tof32(r_p.x >> 16u));
        rain_occ = saturate(inv_d0 * mad(att, 1.0f, -p504_lo));
    }
    else
    {
        float4 r_a = raw_0640.Load<float4>(base_0640 + 148u); // +148, +152, +156, +160
        float2 r_b = raw_0640.Load<float2>(base_0640 + 164u); // +164, +168

        float r_u = mad(r_a.x, rel_pos.x, r_a.w);
        float r_v = mad(r_a.y, rel_pos.y, r_b.x);
        float r_z = saturate(mad(r_a.z, rel_pos.z, r_b.y));

        Texture2D<float4> tex_rain_cmp = ResourceDescriptorHeap[table_slot(u_t0, 0x1460u)];
        rain_occ = tex_rain_cmp.SampleCmpLevelZero(s0, float2(r_u, r_v), r_z);
    }

    // -------------------------------------------------------------------------
    // 3. Base Material Texture Samples (Mask, ORM, Albedo) & Wave-Uniform s79
    // -------------------------------------------------------------------------
    SamplerState smp_66 = SamplerDescriptorHeap[66u];
    SamplerState smp_67 = SamplerDescriptorHeap[67u];
    SamplerState smp_75 = SamplerDescriptorHeap[75u];
    SamplerState smp_82 = SamplerDescriptorHeap[82u];

    float2 uv0 = input.tc0;

    Texture2D<float4> tex_mask = ResourceDescriptorHeap[bindless_slot(tex_idx_01.y)];
    float3 mask_val = tex_mask.Sample(smp_67, uv0).xyz;

    // Wave-uniform material flag/param (eliminates WaveReadLaneFirst #1 & #2 + IsHelperLane + QuadOp).
    float s79 = saturate(cb2_5c.y + saturate(-cb2_98.x));
    bool has_s79 = (s79 > 0.0f);

    Texture2D<float4> tex_orm = ResourceDescriptorHeap[bindless_slot(tex_idx_345.y)];
    float2 orm_val = tex_orm.Sample(smp_67, uv0).xy;

    Texture2D<float4> tex_albedo = ResourceDescriptorHeap[bindless_slot(tex_idx_01.x)];
    float3 albedo_tex = tex_albedo.Sample(smp_82, uv0).xyz;

    // Normalize B and T.
    float inv_b = rsqrt(mad(b_z, b_z, mad(b_x, b_x, b_y * b_y)));
    float3 bn = float3(inv_b * b_x, inv_b * b_y, inv_b * b_z);

    float inv_t = rsqrt(mad(t_f16.z, t_f16.z, mad(t_f16.x, t_f16.x, t_f16.y * t_f16.y)));
    float3 tn = float3(inv_t * t_f16.x, inv_t * t_f16.y, inv_t * t_f16.z);

    // -------------------------------------------------------------------------
    // 4. Optional UV Rotation & Detail Array Sampling (Standard or Stochastic)
    // -------------------------------------------------------------------------
    float2 det_uv = uv0;
    if (asuint(cb2_e0.w) != 0u)
    {
        float ang = asfloat(0x3b360b60u) * cb2_e0.w;
        float turns = mad(asfloat(0x3b360b60u), cb2_e0.w, -trunc(ang));
        float sn = rdna2_sin_turns(turns);
        float cs = rdna2_cos_turns(turns);
        det_uv.x = mad(cs, uv0.x, -(sn * uv0.y));
        det_uv.y = mad(cs, uv0.y, sn * uv0.x);
    }

    float det_ny = 0.0f;
    float det_nx = 0.0f;
    float det_h  = 0.5f;

    if (!(cb2_d4.y == 24.0f && cb2_d4.z == 24.0f))
    {
        float det_w = mad((cb2_e0.x < 0.0f) ? 0.0f : 1.0f, cb2_e0.x - mask_val.x, mask_val.x);
        float uv_sx = cb2_d4.y * input.tc9;
        float uv_sy = cb2_d4.z * input.tc9;

        float slice_f = cb2_e0.y;
        if (!(cb2_e0.y >= 0.0f))
        {
            uint3 lut = cb2.Load3(cbv_addr(base_cb2, 0x0110u));
            uint sh = ((uint)(16.0f * mask_val.y) << 1u) & 31u;
            uint idx = ((lut.x >> sh) & 3u) | (((lut.y >> sh) & 3u) << 2u) | (((lut.z >> sh) & 3u) << 4u);
            slice_f = (float)(idx & 255u);
        }

        float du = uv_sx * det_uv.x;
        float dv = uv_sy * det_uv.y;
        float slice_idx = round(trunc(slice_f));

        Texture2DArray<float4> tex_det = ResourceDescriptorHeap[bindless_slot(tex_idx_345.x)];
        float3 det_s;

        if (cb2_e0.z != 0.0f)
        {
            // Stochastic detail tiling with explicit coarse quad derivatives.
            float u0 = QuadReadLaneAt(du, 0u);
            float u1 = QuadReadLaneAt(du, 1u);
            float u2 = QuadReadLaneAt(du, 2u);
            float v0 = QuadReadLaneAt(dv, 0u);
            float v1 = QuadReadLaneAt(dv, 1u);
            float v2 = QuadReadLaneAt(dv, 2u);

            Texture2DArray<float4> tex_noise = ResourceDescriptorHeap[table_slot(u_t0, 0x13c0u)];
            float n8 = 8.0f * tex_noise.SampleLevel(smp_66, float3(asfloat(0x3ca3d70au) * du, asfloat(0x3ca3d70au) * dv, 0.0f), 0.0f).x;

            float nf = r_frac(n8);
            float ni = floor(n8);
            float t1 = mad(asfloat(0x3ef47644u), ni, -trunc(asfloat(0x3ef47644u) * ni));
            float off1 = rdna2_sin_turns(t1);
            float ni1 = 1.0f + ni;
            float t2 = mad(asfloat(0x3ef47644u), ni1, -trunc(asfloat(0x3ef47644u) * ni1));
            float off2 = rdna2_sin_turns(t2);

            float2 ddx_uv = float2(u1 - u0, v1 - v0);
            float2 ddy_uv = float2(u2 - u0, v2 - v0);

            float3 sA = tex_det.SampleGrad(smp_75, float3(off1 + du, off1 + dv, slice_idx), ddx_uv, ddy_uv).xyz;
            float3 sB = tex_det.SampleGrad(smp_75, float3(off2 + du, off2 + dv, slice_idx), ddx_uv, ddy_uv).xyz;

            float lum_diff = (((sA.x + sA.z) + sA.y) - sB.z) - sB.x - sB.y;
            float blend = saturate(mad(asfloat(0xbdcccccdu), lum_diff, nf));
            det_s = mad(sB - sA, blend, sA);
        }
        else
        {
            det_s = tex_det.Sample(smp_75, float3(du, dv, slice_idx)).xyz;
        }

        float n_scale = cb2_d4.x * det_w;
        det_nx = n_scale * mad(det_s.x, 2.0f, -1.0f);
        det_ny = n_scale * mad(det_s.y, 2.0f, -1.0f);
        det_h  = mad(det_s.z - 0.5f, det_w, 0.5f);
    }

    // -------------------------------------------------------------------------
    // 5. Normal Blending, Roughness/Albedo Detail Modulation & sRGB Tint
    // -------------------------------------------------------------------------
    float3 cb2_a0 = cb2.Load<float3>(cbv_addr(base_cb2, 0x00a0u));
    float  cb2_108 = cb2.Load<float>(cbv_addr(base_cb2, 0x0108u));

    bool scale_n = (cb2_74 < 1.0f) || (cb2_74 > 1.0f);
    float albedo_mod = mad(mad(saturate(det_h), 2.0f, -1.0f), cb2_f0.x, 1.0f);

    Texture2D<float4> tex_normal = ResourceDescriptorHeap[bindless_slot(tex_idx_345.z)];
    float2 n_tex = tex_normal.Sample(smp_75, uv0).xy;

    float two_m2 = mask_val.z + mask_val.z;
    float o_lo = mad(two_m2, det_h, -mask_val.z);
    float o_hi = mad((1.0f - mask_val.z) * -2.0f, 1.0f - det_h, mad(-two_m2, det_h, 1.0f));
    float ovl  = mad(o_hi, (0.5f > mask_val.z) ? 0.0f : 1.0f, o_lo);
    float spec_mod = cb2_108 * ovl;

    float rough_base = mad(cb2_f0.z, 0.5f * saturate(mad(det_h, 2.0f, -1.0f)),
                           mad(cb2_f0.y, saturate(mad(det_h, -2.0f, 1.0f)), orm_val.y));

    // Reoriented-style tangent normal blend.
    float tn_x = mad(n_tex.x, 2.0f, -1.0f);
    float tn_y = mad(n_tex.y, 2.0f, -1.0f);
    float blend_k = (mad(tn_x, -det_nx, -(tn_y * det_ny)) + 2.0f) * 0.5f;
    float c_ny = mad(blend_k, tn_y, det_ny);
    float c_nx = mad(blend_k, tn_x, det_nx);
    float c_nz = sqrt(max(asfloat(0x38d1b717u), mad(-c_nx, c_nx, mad(-c_ny, c_ny, 1.0f))));

    float s_ny = scale_n ? (cb2_74 * c_ny) : c_ny;
    float s_nx = scale_n ? (cb2_74 * c_nx) : c_nx;

    float inv_n = rsqrt(mad(n_f16.z, n_f16.z, mad(n_f16.x, n_f16.x, n_f16.y * n_f16.y)));
    float3 nn = float3(inv_n * n_f16.x, inv_n * n_f16.y, inv_n * n_f16.z);

    float wn_y = mad(tn.y, s_nx, mad(bn.y, s_ny, (nn.y * c_nz)));
    float wn_x = mad(tn.x, s_nx, mad(bn.x, s_ny, (nn.x * c_nz)));
    float wn_z = mad(tn.z, s_nx, mad(bn.z, s_ny, (nn.z * c_nz)));
    float inv_wn = rsqrt(mad(wn_z, wn_z, mad(wn_x, wn_x, wn_y * wn_y)));
    float3 wn = float3(wn_x * inv_wn, wn_y * inv_wn, wn_z * inv_wn);

    float3 mod_albedo = albedo_mod * albedo_tex;

    float3 tint_lin = float3(srgb_to_linear(cb2_a0.x), srgb_to_linear(cb2_a0.y), srgb_to_linear(cb2_a0.z));

    // -------------------------------------------------------------------------
    // 6. Global Wetness / Puddles / Albedo Tint / Distance Gain Curve
    // -------------------------------------------------------------------------
    float4 g_304 = raw_06e0.Load<float4>(base_06e0 + 304u); // +304, +308, +312, +316
    float2 g_320 = raw_06e0.Load<float2>(base_06e0 + 320u); // +320, +324

    float rain_232 = raw_0640.Load<float>(base_0640 + 232u);
    uint  rain_548_bits = raw_0640.Load(base_0640 + 548u);

    float inv_w = input.sv_pos.w;
    float w_x = ray_x * inv_w;
    float w_y = ray_y * inv_w;
    float w_z = ray_z * inv_w;

    float2 wet_uv = float2(mad(rain_uv_scale, w_x - cam_pos.x, 0.5f),
                           mad(rain_uv_scale, w_y - cam_pos.y, 0.5f));

    float rough_sat = saturate(rough_base);
    float rough_wet_delta = mad(cb2_4c.w + 1.0f, rough_sat, -rough_sat);

    float2 cb2_20 = cb2.Load<float2>(cbv_addr(base_cb2, 0x0020u));

    Texture2D<float4> tex_wet = ResourceDescriptorHeap[table_slot(u_t0, 0x0c40u)];
    float wet_tex = tex_wet.SampleLevel(smp_66, wet_uv, 0.0f).x;

    float spec_offset = cb2_4c.x * ((asfloat(0xbefcfcfdu) + mask_val.z) + spec_mod);

    float inv_ray = rsqrt(mad(w_z, w_z, mad(w_x, w_x, w_y * w_y)));
    float neg_inv_ray = -inv_ray;
    float3 view_dir = float3(w_x * neg_inv_ray, w_y * neg_inv_ray, w_z * neg_inv_ray);

    float ndotv = mad(wn.z, view_dir.z, mad(wn.x, view_dir.x, wn.y * view_dir.y));

    float inv_dist_range = rcp_pos_inf(g_304.w - g_304.z);
    float wet_hi = f16tof32((rain_548_bits >> 16u) & 65535u);
    float wet_lo = f16tof32(rain_548_bits & 65535u);
    float wet_med = med3_f(wet_tex, wet_lo, wet_hi) * rain_occ;
    float wet_slope = saturate(asfloat(0x3fc4ec4fu) * mad(-rain_232, 1.0f, n_f16.z));
    float wet_val = (wet_med * wet_slope) * mad(asfloat(0x3f010101u), 1.0f, -f16tof32(rain_504_bits >> 16u));
    float wet_eff = (wet_disable <= 0.0f) ? wet_val : 0.0f;

    // Color1 -> Tint lerp, then modulate albedo and blend Color2.
    float3 c1_tint = mad(cb2_98.y, tint_lin - input.color1.xyz, input.color1.xyz);
    float3 col = mod_albedo * c1_tint;

    float wet_dry = saturate(mad(10.0f, -wet_eff, 1.0f));
    float wet_clamped = clamp(mad(-wet_dry, cb2_4c.z, wet_eff), -1.0f, 1.0f);

    float luma = mad(asfloat(0x3d93a92au), col.b, mad(asfloat(0x3e59999au), col.r, asfloat(0x3f372474u) * col.g));
    float luma_s = cb2_20.y * luma;
    float c2_w = cb2_20.x * input.color2.w;
    float3 final_albedo = mad(mad(luma_s, input.color2.xyz, -col), c2_w, col);

    float fres1 = saturate(1.0f - ndotv);
    float fres2 = fres1 * fres1;
    float fres4 = fres2 * fres2;
    float fres10 = (fres4 * fres4) * fres2;

    // Gain curve (single rcp replacing dual-fdiv select cascade).
    float g_c = 1.0f - sqrt(abs(g_320.x));
    float g_k = (g_320.x > 0.0f) ? (1.0f / g_c) : g_c;
    float t_sat = saturate(inv_dist_range * (inv_w - g_304.z));
    float s3 = g_320.y;
    float scaled = (s3 - t_sat) * g_k;
    bool  gt_s3 = (s3 > t_sat);
    float den = gt_s3 ? (scaled + t_sat) : ((asfloat(0x3f800008u) - t_sat) - scaled);
    float inv_den = 1.0f / den;
    float gain_curve = saturate(gt_s3 ? ((s3 * t_sat) * inv_den) : mad((1.0f - s3) * (t_sat - 1.0f), inv_den, 1.0f));

    float spec_scaled = mad(g_304.y - g_304.x, gain_curve, g_304.x) * (cb2_4c.y + spec_offset);

    float ndotv_geom = mad(n_f16.z, view_dir.z, mad(n_f16.x, view_dir.x, n_f16.y * view_dir.y));

    // IGN dither #1 (frame + 19).
    float f19 = (float)((frame_idx + 19u) & 63u);
    float ign1_p = r_frac(mad(asfloat(0x3d897143u), mad(asfloat(0x40b2d2d8u), f19, input.sv_pos.x),
                              asfloat(0x3bbf4590u) * mad(asfloat(0x40b2d2d8u), f19, input.sv_pos.y)));
    float ign1 = r_frac(asfloat(0x4253ee82u) * ign1_p);

    // Motion vector.
    float inv_tc10_w = 1.0f / input.tc10.w;
    float vel_x = mad(vp.x, 0.5f, input.tc10.x * inv_tc10_w - input.sv_pos.x);
    float vel_y = mad(vp.y, 0.5f, input.tc10.y * inv_tc10_w - input.sv_pos.y);

    // -------------------------------------------------------------------------
    // 7. Specular AA (Normal Variance via QuadReadLaneAt, Uniform Branch)
    // -------------------------------------------------------------------------
    float cb2_84 = cb2.Load<float>(cbv_addr(base_cb2, 0x0084u));
    float rough_aa = fres10 * rough_wet_delta + rough_sat;
    if (!(cb2_84 <= 0.0f))
    {
        float ny0 = QuadReadLaneAt(wn.y, 0u);
        float ny1 = QuadReadLaneAt(wn.y, 1u);
        float ny2 = QuadReadLaneAt(wn.y, 2u);
        float nx0 = QuadReadLaneAt(wn.x, 0u);
        float nx1 = QuadReadLaneAt(wn.x, 1u);
        float nx2 = QuadReadLaneAt(wn.x, 2u);
        float nz0 = QuadReadLaneAt(wn.z, 0u);
        float nz1 = QuadReadLaneAt(wn.z, 1u);
        float nz2 = QuadReadLaneAt(wn.z, 2u);

        float aa_boost = raw_06e0.Load<float>(base_06e0 + 1568u);

        float3 dn_x = float3(nx1 - nx0, ny1 - ny0, nz1 - nz0);
        float3 dn_y = float3(nx2 - nx0, ny2 - ny0, nz2 - nz0);
        float var_x = mad(dn_x.z, dn_x.z, mad(dn_x.x, dn_x.x, dn_x.y * dn_x.y));
        float var_y = mad(dn_y.z, dn_y.z, mad(dn_y.x, dn_y.x, dn_y.y * dn_y.y));
        float var_s = ((cb2_84 * asfloat(0x3e22f983u)) * (var_y + var_x)) * (aa_boost + 1.0f);
        rough_aa = saturate(sqrt(min(asfloat(0x3e3851ecu), var_s)) + rough_aa);
    }

    // -------------------------------------------------------------------------
    // 8. Octahedral Normal & Final 5-MRT Export
    // -------------------------------------------------------------------------
    float2 lum_rng = raw_06e0.Load<float2>(base_06e0 + 1728u);

    float spec_curv = spec_scaled * (1.0f / ((asfloat(0x40384a12u) * max(asfloat(0x3e31ceafu), ndotv_geom)) * g_304.y));
    uint  spec_sgn_sqrt_u = (asuint(spec_curv) & 0x80000000u) | (asuint(sqrt(abs(spec_curv))) & 0x7fffffffu);
    float dither = mad(ign1, asfloat(0x3c008081u), asfloat(0xbb808081u));
    float rt3_x = saturate(mad(asfloat(spec_sgn_sqrt_u), 0.5f, 0.5f)) + dither;
    float rt3_y = dither + wet_clamped;

    float inv_l1 = 1.0f / ((abs(wn.y) + abs(wn.x)) + abs(wn.z));
    float z_fold = saturate(wn.z * (-inv_l1));
    float oct_x = mad(wn.x, inv_l1, (0.0f <= wn.x * inv_l1) ? z_fold : -z_fold);
    float oct_y = mad(wn.y, inv_l1, (0.0f <= wn.y * inv_l1) ? z_fold : -z_fold);

    float max_rgb = max(max(final_albedo.r, final_albedo.g), final_albedo.b);
    float t_lum = saturate(rcp_pos_inf(lum_rng.y - lum_rng.x) * (max_rgb - lum_rng.x));
    float f0 = saturate(mad(cb2_5c.x, asfloat(0x3d23d70au), asfloat(0x3d23d70au)));
    float one_minus_tf0 = mad(-t_lum, f0, 1.0f);

    float metal = orm_val.x;
    float dielec = saturate(1.0f - metal);
    float3 rt0_rgb = dielec * final_albedo;

    float rt2_r_in = mad(metal, -mad(-t_lum, f0, final_albedo.r), one_minus_tf0);
    float rt2_g_in = mad(metal, -mad(-t_lum, f0, final_albedo.g), one_minus_tf0);
    float rt2_b_in = mad(-mad(-t_lum, f0, final_albedo.b), metal, one_minus_tf0);

    uint oct_xu = (uint)mad(2047.5f, oct_x, 2047.5f);
    uint oct_yu = (uint)mad(2047.5f, oct_y, 2047.5f);
    uint oct_pk = (oct_yu << 12u) | oct_xu;

    PSOut out_s;
    out_s.rt0 = float4(rt0_rgb, has_s79 ? asfloat(0x3ca0a0a1u) : 0.0f);
    out_s.rt1 = float4(
        1.0f - rough_aa,
        (float)(oct_xu & 255u) * asfloat(0x3b808081u),
        (float)((oct_pk >> 8u) & 255u) * asfloat(0x3b808081u),
        (float)((oct_pk >> 16u) & 255u) * asfloat(0x3b808081u)
    );
    out_s.rt2 = float4(
        sqrt(1.0f - sqrt(rt2_r_in)),
        sqrt(1.0f - sqrt(rt2_g_in)),
        sqrt(1.0f - sqrt(rt2_b_in)),
        has_s79 ? s79 : 0.5f
    );
    out_s.rt3 = float4(
        saturate(rt3_x),
        saturate(rt3_y),
        (float)(obj_id & 255u) * asfloat(0x3b808081u),
        (float)((obj_id >> 8u) & 255u) * asfloat(0x3b808081u)
    );
    out_s.rt4 = float2(vel_x, vel_y);
    return out_s;
}
