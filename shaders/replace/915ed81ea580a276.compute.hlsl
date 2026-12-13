// 915ed81ea580a276, compute: CS_Gather_Classified_3_255b235d_Wrapped
//
// 100% bit-exact replacement generated from the translator's DXIL (dxil-spirv + SPIRV-Cross):
// - Preserves every float op (`precise`, `mad`, `v_mul_legacy_f32` zero-selects,
//   `v_max_f32`/`v_min_f32` sign-zero selects, exact bounds, ZERO FP16, ZERO fast-math).
// - Hoists 577 dispatch-invariant SSA decls + 24 unique
//   inline `table_lists` lookups out of 2 loop(s) (eliminating 11
//   `table_lists` + 4 `view_shifts` + 381 `ByteAddressBuffer` loads per
//   lane per iteration) into `groupshared uint march_k[531]`, populated once by lane 0
//   before any branch with a single `GroupMemoryBarrierWithGroupSync()`.
// - Uses view_heap_layout.hlsli (`NULL_SLOT` / `HEAP_VIEW_SLOT`).
#include "lighting_raw_loads.hlsli"

#include "view_heap_layout.hlsli"

static uint _800;
static bool _11849;
static const uint _78[75] = { 0u, 2u, 1u, 3u, 0u, 0u, 0u, 1056964608u, 0u, 0u, 0u, 1056964608u, 0u, 0u, 0u, 1056964608u, 1056964608u, 1056964608u, 0u, 1056964608u, 0u, 1056964608u, 0u, 1056964608u, 1056964608u, 1056964608u, 1056964608u, 1056964608u, 0u, 0u, 0u, 3212902400u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u, 3214868480u };

cbuffer UserData : register(b0, space0) { uint4 ud[2]; };

ByteAddressBuffer table_lists : register(t252, space1);
ByteAddressBuffer view_shifts : register(t253, space1);

SamplerState samp0 : register(s0, space0);
SamplerState samp1 : register(s1, space0);
SamplerState samp2 : register(s2, space0);
SamplerState samp3 : register(s3, space0);
SamplerState samp4 : register(s4, space0);
SamplerState samp5 : register(s5, space0);
SamplerState samp6 : register(s6, space0);
SamplerComparisonState samp7 : register(s7, space0);

ByteAddressBuffer heap_bab(uint i) { ByteAddressBuffer r = ResourceDescriptorHeap[i]; return r; }
Buffer<float4> heap_buf(uint i) { Buffer<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<float4> heap_tex2d(uint i) { Texture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture2D<uint4> heap_tex2du(uint i) { Texture2D<uint4> r = ResourceDescriptorHeap[i]; return r; }
Texture2DArray<float4> heap_tex2darr(uint i) { Texture2DArray<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture3D<float4> heap_tex3d(uint i) { Texture3D<float4> r = ResourceDescriptorHeap[i]; return r; }
Texture3D<uint4> heap_tex3du(uint i) { Texture3D<uint4> r = ResourceDescriptorHeap[i]; return r; }
Texture1D<float4> heap_tex1d(uint i) { Texture1D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture3D<float4> heap_rwtex3d(uint i) { RWTexture3D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float4> heap_rwtex2d(uint i) { RWTexture2D<float4> r = ResourceDescriptorHeap[i]; return r; }
RWTexture2D<float> heap_rwtex2df(uint i) { RWTexture2D<float> r = ResourceDescriptorHeap[i]; return r; }


groupshared uint march_k[531];
#ifdef LARP_GATHER_CASCADES
#include "../structured-cascades/gather_cascades.hlsli"
// Only for uniform values read from single-writer shared slots after sync.
#define GATHER_DELTA(value) (value)
#else
#define GATHER_DELTA(value) asfloat(WaveReadLaneFirst(asuint(value)))
#endif

static uint3 gl_WorkGroupID;
static uint gl_LocalInvocationIndex;
struct SPIRV_Cross_Input
{
    uint3 gl_WorkGroupID : SV_GroupID;
    uint gl_LocalInvocationIndex : SV_GroupIndex;
};

uint spvPackHalf2x16(float2 value)
{
    uint2 Packed = f32tof16(value);
    return Packed.x | (Packed.y << 16);
}

float2 spvUnpackHalf2x16(uint value)
{
    return f16tof32(uint2(value & 0xffff, value >> 16));
}

void comp_main()
{
    // dispatch-invariant table words & constants hoisted out of 2 loop(s).
    if (gl_LocalInvocationIndex == 0u)
    {
        uint4 p_91 = ud[1u];
        uint p_107 = p_91.y;
        uint p_108 = p_91.x;
        uint p_122 = asuint(asfloat(table_lists.Load((min((((p_108 + 3232u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_125 = (p_122 >> 31u) != 0u;
        uint p_130 = p_125 ? (p_122 << 4u) : 0u;
        uint p_131 = min((p_125 ? HEAP_VIEW_SLOT : p_122), NULL_SLOT);
        uint p_153 = min((p_130 + 2400u), 2147483584u) >> 2u;
        float4 p_166 = asfloat(larp_raw_load4(p_131, p_153));
        uint p_193 = asuint(asfloat(table_lists.Load((min((((p_107 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_195 = (p_193 >> 31u) != 0u;
        uint p_211 = p_195 ? (p_193 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_193, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_276 = asuint(asfloat(table_lists.Load((min((((p_108 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_278 = (p_276 >> 31u) != 0u;
        uint p_281 = min((p_278 ? HEAP_VIEW_SLOT : p_276), NULL_SLOT);
        uint p_292 = p_278 ? (p_276 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_276, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_744 = asuint(asfloat(table_lists.Load((min((((p_108 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_746 = (p_744 >> 31u) != 0u;
        uint p_749 = min((p_746 ? HEAP_VIEW_SLOT : p_744), NULL_SLOT);
        uint p_760 = p_746 ? (p_744 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_744, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_899 = asuint(asfloat(table_lists.Load((min((((p_108 + 3168u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_901 = (p_899 >> 31u) != 0u;
        uint p_904 = p_901 ? (p_899 << 4u) : 0u;
        uint p_905 = min((p_901 ? HEAP_VIEW_SLOT : p_899), NULL_SLOT);
        uint p_910 = min((p_904 + 32u), 2147483584u) >> 2u;
        float4 p_923 = asfloat(larp_raw_load4(p_905, p_910));
        float p_924 = p_923.x;
        uint p_1216 = min((p_130 + 1040u), 2147483584u) >> 2u;
        float4 p_1224 = asfloat(uint4(_800, _800, heap_bab(p_131).Load((p_1216 + 2u) << 2u), heap_bab(p_131).Load((p_1216 + 3u) << 2u)));
        float p_1226 = p_1224.w;
        uint p_1337 = min((p_130 + 2848u), 2147483584u) >> 2u;
        float2 p_1344 = asfloat(larp_raw_load2(p_131, p_1337));
        float p_1346 = p_1344.y;
        uint p_1350 = min((p_130 + 2448u), 2147483584u) >> 2u;
        float3 p_1360 = asfloat(larp_raw_load3(p_131, p_1350));
        float p_1362 = p_1360.y;
        float p_1363 = p_1360.z;
        precise float p_1721 = 0.0500000007450580596923828125f + p_924;
        march_k[0] = asuint(p_1721);
        precise float p_1797 = asfloat(heap_bab(p_905).Load((min((p_904 + 80u), 2147483584u) >> 2u) << 2u)) - p_924;
        march_k[1] = asuint(p_1797);
        precise float p_1958 = 1.0f - p_924;
        march_k[2] = asuint(p_1958);
        uint p_1962 = min((p_904 + 176u), 2147483584u) >> 2u;
        float4 p_1973 = asfloat(uint4(_800, heap_bab(p_905).Load((p_1962 + 1u) << 2u), heap_bab(p_905).Load((p_1962 + 2u) << 2u), heap_bab(p_905).Load((p_1962 + 3u) << 2u)));
        float p_1975 = p_1973.z;
        march_k[3] = asuint(p_1975);
        float p_1976 = p_1973.w;
        march_k[4] = asuint(p_1976);
        uint p_1979 = min((p_904 + 192u), 2147483584u) >> 2u;
        float2 p_1986 = asfloat(larp_raw_load2(p_905, p_1979));
        float p_1987 = p_1986.x;
        march_k[5] = asuint(p_1987);
        uint p_1991 = min((p_904 + 224u), 2147483584u) >> 2u;
        float3 p_2001 = asfloat(larp_raw_load3(p_905, p_1991));
        march_k[6] = asuint(p_2001.x); march_k[7] = asuint(p_2001.y); march_k[8] = asuint(p_2001.z);
        float p_2002 = p_2001.x;
        march_k[9] = asuint(p_2002);
        precise float p_2077 = 1.0f - p_1975;
        march_k[10] = asuint(p_2077);
        precise float p_2102 = p_1973.y + (-1.0f);
        march_k[11] = asuint(p_2102);
        uint p_2119 = min((p_130 + 2592u), 2147483584u) >> 2u;
        float4 p_2132 = asfloat(larp_raw_load4(p_131, p_2119));
        float p_2133 = p_2132.x;
        march_k[12] = asuint(p_2133);
        float p_2134 = p_2132.y;
        march_k[13] = asuint(p_2134);
        float p_2135 = p_2132.z;
        march_k[14] = asuint(p_2135);
        float p_2136 = p_2132.w;
        march_k[15] = asuint(p_2136);
        uint p_2140 = min((p_130 + 1152u), 2147483584u) >> 2u;
        float2 p_2147 = asfloat(larp_raw_load2(p_131, p_2140));
        march_k[16] = asuint(p_2147.x); march_k[17] = asuint(p_2147.y);
        float p_2148 = p_2147.x;
        march_k[18] = asuint(p_2148);
        precise float p_2150 = p_1986.y - p_1987;
        march_k[19] = asuint(p_2150);
        float p_2244 = asfloat(heap_bab(p_131).Load((min((p_130 + 1008u), 2147483584u) >> 2u) << 2u));
        march_k[20] = asuint(p_2244);
        uint p_2285 = min((p_130 + 2624u), 2147483584u) >> 2u;
        float3 p_2295 = asfloat(larp_raw_load3(p_131, p_2285));
        march_k[21] = asuint(p_2295.x); march_k[22] = asuint(p_2295.y); march_k[23] = asuint(p_2295.z);
        float p_2298 = p_2295.z;
        march_k[24] = asuint(p_2298);
        uint p_2355 = min((p_130 + 2608u), 2147483584u) >> 2u;
        float4 p_2368 = asfloat(larp_raw_load4(p_131, p_2355));
        march_k[25] = asuint(p_2368.x); march_k[26] = asuint(p_2368.y); march_k[27] = asuint(p_2368.z); march_k[28] = asuint(p_2368.w);
        float p_2370 = p_2368.y;
        march_k[29] = asuint(p_2370);
        uint p_2421 = min((p_130 + 1968u), 2147483584u) >> 2u;
        float3 p_2431 = asfloat(larp_raw_load3(p_131, p_2421));
        march_k[30] = asuint(p_2431.x); march_k[31] = asuint(p_2431.y); march_k[32] = asuint(p_2431.z);
        uint p_2438 = min((p_130 + 1984u), 2147483584u) >> 2u;
        float3 p_2448 = asfloat(larp_raw_load3(p_131, p_2438));
        march_k[33] = asuint(p_2448.x); march_k[34] = asuint(p_2448.y); march_k[35] = asuint(p_2448.z);
        float p_2452 = p_166.x;
        march_k[36] = asuint(p_2452);
        float p_2453 = p_166.y;
        march_k[37] = asuint(p_2453);
        float p_2454 = p_166.z;
        march_k[38] = asuint(p_2454);
        uint p_2470 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 768u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[39] = p_2470;
        uint p_2489 = min((p_130 + 2000u), 2147483584u) >> 2u;
        float3 p_2499 = asfloat(larp_raw_load3(p_131, p_2489));
        march_k[40] = asuint(p_2499.x); march_k[41] = asuint(p_2499.y); march_k[42] = asuint(p_2499.z);
        uint p_2528 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_2541 = asfloat(larp_raw_load4(p_131, p_2528));
        march_k[43] = asuint(p_2541.x); march_k[44] = asuint(p_2541.y); march_k[45] = asuint(p_2541.z); march_k[46] = asuint(p_2541.w);
        float p_2544 = p_2541.z;
        march_k[47] = asuint(p_2544);
        uint p_2549 = min((p_130 + 2976u), 2147483584u) >> 2u;
        float4 p_2562 = asfloat(larp_raw_load4(p_131, p_2549));
        float p_2563 = p_2562.x;
        march_k[48] = asuint(p_2563);
        float p_2564 = p_2562.y;
        march_k[49] = asuint(p_2564);
        float p_2565 = p_2562.z;
        march_k[50] = asuint(p_2565);
        float p_2566 = p_2562.w;
        march_k[51] = asuint(p_2566);
        uint p_2570 = min((p_130 + 2992u), 2147483584u) >> 2u;
        float4 p_2583 = asfloat(larp_raw_load4(p_131, p_2570));
        uint p_2591 = min((p_130 + 3008u), 2147483584u) >> 2u;
        float4 p_2601 = asfloat(uint4(heap_bab(p_131).Load((p_2591) << 2u), _800, heap_bab(p_131).Load((p_2591 + 2u) << 2u), heap_bab(p_131).Load((p_2591 + 3u) << 2u)));
        march_k[52] = asuint(p_2601.x); march_k[53] = asuint(p_2601.y); march_k[54] = asuint(p_2601.z); march_k[55] = asuint(p_2601.w);
        float p_2602 = p_2601.x;
        march_k[56] = asuint(p_2602);
        uint p_2608 = min((p_130 + 3024u), 2147483584u) >> 2u;
        float4 p_2621 = asfloat(larp_raw_load4(p_131, p_2608));
        float p_2622 = p_2621.x;
        march_k[57] = asuint(p_2622);
        float p_2623 = p_2621.y;
        march_k[58] = asuint(p_2623);
        float p_2624 = p_2621.z;
        march_k[59] = asuint(p_2624);
        float p_2625 = p_2621.w;
        march_k[60] = asuint(p_2625);
        uint p_2629 = min((p_130 + 3040u), 2147483584u) >> 2u;
        float4 p_2642 = asfloat(larp_raw_load4(p_131, p_2629));
        march_k[61] = asuint(p_2642.x); march_k[62] = asuint(p_2642.y); march_k[63] = asuint(p_2642.z); march_k[64] = asuint(p_2642.w);
        precise float p_2647 = p_2541.w - p_2544;
        march_k[65] = asuint(p_2647);
        precise float p_2653 = p_2583.y - p_2564;
        march_k[66] = asuint(p_2653);
        precise float p_2656 = p_2583.x - p_2563;
        march_k[67] = asuint(p_2656);
        precise float p_2669 = p_2583.z - p_2565;
        march_k[68] = asuint(p_2669);
        precise float p_2672 = p_2642.w - p_2625;
        march_k[69] = asuint(p_2672);
        precise float p_2679 = p_2583.w - p_2566;
        march_k[70] = asuint(p_2679);
        uint p_2728 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_2741 = asfloat(larp_raw_load4(p_131, p_2728));
        march_k[71] = asuint(p_2741.x); march_k[72] = asuint(p_2741.y); march_k[73] = asuint(p_2741.z); march_k[74] = asuint(p_2741.w);
        float p_2744 = p_2741.z;
        march_k[75] = asuint(p_2744);
        uint p_2749 = min((p_130 + 3088u), 2147483584u) >> 2u;
        float4 p_2762 = asfloat(larp_raw_load4(p_131, p_2749));
        float p_2763 = p_2762.x;
        march_k[76] = asuint(p_2763);
        float p_2764 = p_2762.y;
        march_k[77] = asuint(p_2764);
        float p_2765 = p_2762.z;
        march_k[78] = asuint(p_2765);
        float p_2766 = p_2762.w;
        march_k[79] = asuint(p_2766);
        uint p_2770 = min((p_130 + 3104u), 2147483584u) >> 2u;
        float4 p_2783 = asfloat(larp_raw_load4(p_131, p_2770));
        uint p_2791 = min((p_130 + 3120u), 2147483584u) >> 2u;
        float4 p_2801 = asfloat(uint4(heap_bab(p_131).Load((p_2791) << 2u), _800, heap_bab(p_131).Load((p_2791 + 2u) << 2u), heap_bab(p_131).Load((p_2791 + 3u) << 2u)));
        march_k[80] = asuint(p_2801.x); march_k[81] = asuint(p_2801.y); march_k[82] = asuint(p_2801.z); march_k[83] = asuint(p_2801.w);
        float p_2802 = p_2801.x;
        march_k[84] = asuint(p_2802);
        uint p_2808 = min((p_130 + 3136u), 2147483584u) >> 2u;
        float4 p_2821 = asfloat(larp_raw_load4(p_131, p_2808));
        float p_2822 = p_2821.x;
        march_k[85] = asuint(p_2822);
        float p_2823 = p_2821.y;
        march_k[86] = asuint(p_2823);
        float p_2824 = p_2821.z;
        march_k[87] = asuint(p_2824);
        float p_2825 = p_2821.w;
        march_k[88] = asuint(p_2825);
        uint p_2829 = min((p_130 + 3152u), 2147483584u) >> 2u;
        float4 p_2842 = asfloat(larp_raw_load4(p_131, p_2829));
        march_k[89] = asuint(p_2842.x); march_k[90] = asuint(p_2842.y); march_k[91] = asuint(p_2842.z); march_k[92] = asuint(p_2842.w);
        precise float p_2847 = p_2741.w - p_2744;
        march_k[93] = asuint(p_2847);
        precise float p_2853 = p_2783.y - p_2764;
        march_k[94] = asuint(p_2853);
        precise float p_2856 = p_2783.x - p_2763;
        march_k[95] = asuint(p_2856);
        precise float p_2869 = p_2783.z - p_2765;
        march_k[96] = asuint(p_2869);
        precise float p_2872 = p_2842.w - p_2825;
        march_k[97] = asuint(p_2872);
        precise float p_2879 = p_2783.w - p_2766;
        march_k[98] = asuint(p_2879);
        uint p_2932 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_2945 = asfloat(larp_raw_load4(p_131, p_2932));
        march_k[99] = asuint(p_2945.x); march_k[100] = asuint(p_2945.y); march_k[101] = asuint(p_2945.z); march_k[102] = asuint(p_2945.w);
        float p_2948 = p_2945.z;
        march_k[103] = asuint(p_2948);
        uint p_2952 = min((p_130 + 3200u), 2147483584u) >> 2u;
        float4 p_2965 = asfloat(larp_raw_load4(p_131, p_2952));
        float p_2966 = p_2965.x;
        march_k[104] = asuint(p_2966);
        float p_2967 = p_2965.y;
        march_k[105] = asuint(p_2967);
        float p_2968 = p_2965.z;
        march_k[106] = asuint(p_2968);
        float p_2969 = p_2965.w;
        march_k[107] = asuint(p_2969);
        uint p_2973 = min((p_130 + 3216u), 2147483584u) >> 2u;
        float4 p_2986 = asfloat(larp_raw_load4(p_131, p_2973));
        uint p_2993 = min((p_130 + 3232u), 2147483584u) >> 2u;
        float4 p_3003 = asfloat(uint4(heap_bab(p_131).Load((p_2993) << 2u), _800, heap_bab(p_131).Load((p_2993 + 2u) << 2u), heap_bab(p_131).Load((p_2993 + 3u) << 2u)));
        march_k[108] = asuint(p_3003.x); march_k[109] = asuint(p_3003.y); march_k[110] = asuint(p_3003.z); march_k[111] = asuint(p_3003.w);
        float p_3004 = p_3003.x;
        march_k[112] = asuint(p_3004);
        uint p_3010 = min((p_130 + 3248u), 2147483584u) >> 2u;
        float4 p_3023 = asfloat(larp_raw_load4(p_131, p_3010));
        float p_3024 = p_3023.x;
        march_k[113] = asuint(p_3024);
        float p_3025 = p_3023.y;
        march_k[114] = asuint(p_3025);
        float p_3026 = p_3023.z;
        march_k[115] = asuint(p_3026);
        float p_3027 = p_3023.w;
        march_k[116] = asuint(p_3027);
        uint p_3031 = min((p_130 + 3264u), 2147483584u) >> 2u;
        float4 p_3044 = asfloat(larp_raw_load4(p_131, p_3031));
        march_k[117] = asuint(p_3044.x); march_k[118] = asuint(p_3044.y); march_k[119] = asuint(p_3044.z); march_k[120] = asuint(p_3044.w);
        precise float p_3049 = p_2945.w - p_2948;
        march_k[121] = asuint(p_3049);
        precise float p_3055 = p_2986.y - p_2967;
        march_k[122] = asuint(p_3055);
        precise float p_3058 = p_2986.x - p_2966;
        march_k[123] = asuint(p_3058);
        precise float p_3071 = p_2986.z - p_2968;
        march_k[124] = asuint(p_3071);
        precise float p_3074 = p_3044.w - p_3027;
        march_k[125] = asuint(p_3074);
        precise float p_3081 = p_2986.w - p_2969;
        march_k[126] = asuint(p_3081);
        uint p_3134 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_3147 = asfloat(larp_raw_load4(p_131, p_3134));
        march_k[127] = asuint(p_3147.x); march_k[128] = asuint(p_3147.y); march_k[129] = asuint(p_3147.z); march_k[130] = asuint(p_3147.w);
        float p_3150 = p_3147.z;
        march_k[131] = asuint(p_3150);
        uint p_3155 = min((p_130 + 3312u), 2147483584u) >> 2u;
        float4 p_3168 = asfloat(larp_raw_load4(p_131, p_3155));
        float p_3169 = p_3168.x;
        march_k[132] = asuint(p_3169);
        float p_3170 = p_3168.y;
        march_k[133] = asuint(p_3170);
        float p_3171 = p_3168.z;
        march_k[134] = asuint(p_3171);
        float p_3172 = p_3168.w;
        march_k[135] = asuint(p_3172);
        uint p_3176 = min((p_130 + 3328u), 2147483584u) >> 2u;
        float4 p_3189 = asfloat(larp_raw_load4(p_131, p_3176));
        uint p_3197 = min((p_130 + 3344u), 2147483584u) >> 2u;
        float4 p_3207 = asfloat(uint4(heap_bab(p_131).Load((p_3197) << 2u), _800, heap_bab(p_131).Load((p_3197 + 2u) << 2u), heap_bab(p_131).Load((p_3197 + 3u) << 2u)));
        march_k[136] = asuint(p_3207.x); march_k[137] = asuint(p_3207.y); march_k[138] = asuint(p_3207.z); march_k[139] = asuint(p_3207.w);
        float p_3208 = p_3207.x;
        march_k[140] = asuint(p_3208);
        uint p_3214 = min((p_130 + 3360u), 2147483584u) >> 2u;
        float4 p_3227 = asfloat(larp_raw_load4(p_131, p_3214));
        float p_3228 = p_3227.x;
        march_k[141] = asuint(p_3228);
        float p_3229 = p_3227.y;
        march_k[142] = asuint(p_3229);
        float p_3230 = p_3227.z;
        march_k[143] = asuint(p_3230);
        float p_3231 = p_3227.w;
        march_k[144] = asuint(p_3231);
        uint p_3235 = min((p_130 + 3376u), 2147483584u) >> 2u;
        float4 p_3248 = asfloat(larp_raw_load4(p_131, p_3235));
        march_k[145] = asuint(p_3248.x); march_k[146] = asuint(p_3248.y); march_k[147] = asuint(p_3248.z); march_k[148] = asuint(p_3248.w);
        precise float p_3253 = p_3147.w - p_3150;
        march_k[149] = asuint(p_3253);
        precise float p_3259 = p_3189.y - p_3170;
        march_k[150] = asuint(p_3259);
        precise float p_3262 = p_3189.x - p_3169;
        march_k[151] = asuint(p_3262);
        precise float p_3275 = p_3189.z - p_3171;
        march_k[152] = asuint(p_3275);
        precise float p_3284 = p_3189.w - p_3172;
        march_k[153] = asuint(p_3284);
        precise float p_3285 = p_3248.w - p_3231;
        march_k[154] = asuint(p_3285);
        uint p_3344 = min((p_130 + 656u), 2147483584u) >> 2u;
        float3 p_3354 = asfloat(larp_raw_load3(p_131, p_3344));
        float p_3355 = p_3354.x;
        march_k[155] = asuint(p_3355);
        float p_3356 = p_3354.y;
        march_k[156] = asuint(p_3356);
        float p_3357 = p_3354.z;
        march_k[157] = asuint(p_3357);
        uint p_3361 = min((p_130 + 848u), 2147483584u) >> 2u;
        float3 p_3371 = asfloat(larp_raw_load3(p_131, p_3361));
        float p_3372 = p_3371.x;
        march_k[158] = asuint(p_3372);
        float p_3373 = p_3371.y;
        march_k[159] = asuint(p_3373);
        float p_3374 = p_3371.z;
        march_k[160] = asuint(p_3374);
        uint p_3378 = min((p_130 + 944u), 2147483584u) >> 2u;
        float3 p_3388 = asfloat(larp_raw_load3(p_131, p_3378));
        float p_3389 = p_3388.x;
        march_k[161] = asuint(p_3389);
        float p_3390 = p_3388.y;
        march_k[162] = asuint(p_3390);
        float p_3391 = p_3388.z;
        march_k[163] = asuint(p_3391);
        uint p_3395 = min((p_130 + 1952u), 2147483584u) >> 2u;
        float3 p_3405 = asfloat(larp_raw_load3(p_131, p_3395));
        precise float p_3481 = (-0.0f) - p_3405.x;
        march_k[164] = asuint(p_3481);
        precise float p_3488 = (-0.0f) - p_3405.y;
        march_k[165] = asuint(p_3488);
        precise float p_3494 = (-0.0f) - p_3405.z;
        march_k[166] = asuint(p_3494);
        uint p_3515 = 1756u + p_292;
        march_k[167] = p_3515;
        float4 p_3532 = asfloat(uint4(_800, _800, _800, heap_bab(p_131).Load(((min((p_130 + 1968u), 2147483584u) >> 2u) + 3u) << 2u)));
        float p_3533 = p_3532.w;
        march_k[168] = asuint(p_3533);
        uint p_3536 = min((p_130 + 2624u), 2147483584u) >> 2u;
        float2 p_3543 = asfloat(larp_raw_load2(p_131, p_3536));
        march_k[169] = asuint(p_3543.x); march_k[170] = asuint(p_3543.y);
        uint p_3557 = min((p_130 + 2032u), 2147483584u) >> 2u;
        float3 p_3567 = asfloat(larp_raw_load3(p_131, p_3557));
        march_k[171] = asuint(p_3567.x); march_k[172] = asuint(p_3567.y); march_k[173] = asuint(p_3567.z);
        float3 p_3579 = asfloat(uint3(_800, _800, heap_bab(p_131).Load(((min((p_130 + 2640u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_3580 = p_3579.z;
        march_k[174] = asuint(p_3580);
        uint p_3625 = min((p_130 + 528u), 2147483584u) >> 2u;
        float2 p_3632 = asfloat(larp_raw_load2(p_131, p_3625));
        march_k[175] = asuint(p_3632.x); march_k[176] = asuint(p_3632.y);
        uint p_3638 = min((p_130 + 544u), 2147483584u) >> 2u;
        float2 p_3645 = asfloat(larp_raw_load2(p_131, p_3638));
        march_k[177] = asuint(p_3645.x); march_k[178] = asuint(p_3645.y);
        uint p_3665 = 56u + p_211;
        march_k[179] = p_3665;
        precise float p_3673 = 1.0f - p_3645.y;
        march_k[180] = asuint(p_3673);
        precise float p_3675 = 1.0000000116860974230803549289703e-07f + asfloat(uint4(_800, _800, _800, heap_bab(p_131).Load(((min((p_130 + 2672u), 2147483584u) >> 2u) + 3u) << 2u))).w;
        precise float p_3677 = (-0.0f) - p_3632.y;
        march_k[181] = asuint(p_3677);
        precise float p_3679 = 1.0f / p_3675;
        march_k[182] = asuint(p_3679);
        uint p_3725 = min((p_130 + 624u), 2147483584u) >> 2u;
        float3 p_3735 = asfloat(larp_raw_load3(p_131, p_3725));
        march_k[183] = asuint(p_3735.x); march_k[184] = asuint(p_3735.y); march_k[185] = asuint(p_3735.z);
        uint p_3742 = min((p_130 + 720u), 2147483584u) >> 2u;
        float2 p_3749 = asfloat(larp_raw_load2(p_131, p_3742));
        float p_3750 = p_3749.x;
        march_k[186] = asuint(p_3750);
        float p_3751 = p_3749.y;
        march_k[187] = asuint(p_3751);
        uint p_3755 = min((p_130 + 816u), 2147483584u) >> 2u;
        float3 p_3765 = asfloat(larp_raw_load3(p_131, p_3755));
        float p_3766 = p_3765.x;
        march_k[188] = asuint(p_3766);
        float p_3767 = p_3765.y;
        march_k[189] = asuint(p_3767);
        float p_3768 = p_3765.z;
        march_k[190] = asuint(p_3768);
        uint p_3772 = min((p_130 + 912u), 2147483584u) >> 2u;
        float3 p_3782 = asfloat(larp_raw_load3(p_131, p_3772));
        march_k[191] = asuint(p_3782.x); march_k[192] = asuint(p_3782.y); march_k[193] = asuint(p_3782.z);
        uint p_3879 = min((p_130 + 496u), 2147483584u) >> 2u;
        float4 p_3892 = asfloat(larp_raw_load4(p_131, p_3879));
        march_k[194] = asuint(p_3892.x); march_k[195] = asuint(p_3892.y); march_k[196] = asuint(p_3892.z); march_k[197] = asuint(p_3892.w);
        float p_3897 = p_3892.w;
        march_k[198] = asuint(p_3897);
        uint p_3900 = min((p_130 + 512u), 2147483584u) >> 2u;
        float4 p_3913 = asfloat(larp_raw_load4(p_131, p_3900));
        float p_3914 = p_3913.x;
        march_k[199] = asuint(p_3914);
        float p_3915 = p_3913.y;
        march_k[200] = asuint(p_3915);
        float p_3916 = p_3913.z;
        march_k[201] = asuint(p_3916);
        float p_3917 = p_3913.w;
        march_k[202] = asuint(p_3917);
        uint p_3944 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 1856u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[203] = p_3944;
        uint p_4087 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[204] = p_4087;
        uint p_5031 = min((p_130 + 480u), 2147483584u) >> 2u;
        float4 p_5039 = asfloat(uint4(_800, _800, heap_bab(p_131).Load((p_5031 + 2u) << 2u), heap_bab(p_131).Load((p_5031 + 3u) << 2u)));
        float p_5040 = p_5039.z;
        march_k[205] = asuint(p_5040);
        float p_5041 = p_5039.w;
        march_k[206] = asuint(p_5041);
        bool p_5043 = p_5040 == 0.0f;
        march_k[207] = p_5043 ? 1u : 0u;
        uint p_5046 = asuint(p_3892.z) * 3u;
        uint p_5070 = ((uint((uint64_t(p_5046) | (uint64_t(uint(int(p_5046) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[208] = p_5070;
        uint p_5075 = p_5046 + 1u;
        precise float p_5076 = p_3897 + (-1.0f);
        march_k[209] = asuint(p_5076);
        bool p_5094 = p_5076 == 0.0f;
        march_k[210] = p_5094 ? 1u : 0u;
        uint p_5099 = ((uint((uint64_t(p_5075) | (uint64_t(uint(int(p_5075) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[211] = p_5099;
        uint p_5104 = p_5046 + 2u;
        bool p_5124 = p_3897 == 0.0f;
        march_k[212] = p_5124 ? 1u : 0u;
        uint p_5128 = ((uint((uint64_t(p_5104) | (uint64_t(uint(int(p_5104) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[213] = p_5128;
        uint p_5133 = p_5046 + 3u;
        uint p_5153 = ((uint((uint64_t(p_5133) | (uint64_t(uint(int(p_5133) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[214] = p_5153;
        uint p_5158 = p_5046 + 4u;
        uint p_5173 = p_5046 + 5u;
        uint p_5175 = ((uint((uint64_t(p_5158) | (uint64_t(uint(int(p_5158) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[215] = p_5175;
        uint p_5195 = ((uint((uint64_t(p_5173) | (uint64_t(uint(int(p_5173) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[216] = p_5195;
        uint p_5215 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 1376u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[217] = p_5215;
        uint p_5298 = asuint(asfloat(table_lists.Load((min((((p_107 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_5300 = (p_5298 >> 31u) != 0u;
        uint p_5303 = p_5300 ? (p_5298 << 4u) : 0u;
        uint p_5304 = min((p_5300 ? HEAP_VIEW_SLOT : p_5298), NULL_SLOT);
        uint p_5309 = min((p_5303 + 528u), 2147483584u) >> 2u;
        float4 p_5322 = asfloat(larp_raw_load4(p_5304, p_5309));
        march_k[218] = asuint(p_5322.x); march_k[219] = asuint(p_5322.y); march_k[220] = asuint(p_5322.z); march_k[221] = asuint(p_5322.w);
        float p_5323 = p_5322.x;
        march_k[222] = asuint(p_5323);
        uint p_5329 = min((p_5303 + 544u), 2147483584u) >> 2u;
        float4 p_5342 = asfloat(larp_raw_load4(p_5304, p_5329));
        march_k[223] = asuint(p_5342.x); march_k[224] = asuint(p_5342.y); march_k[225] = asuint(p_5342.z); march_k[226] = asuint(p_5342.w);
        float p_5343 = p_5342.x;
        march_k[227] = asuint(p_5343);
        uint p_5350 = min((p_5303 + 560u), 2147483584u) >> 2u;
        float4 p_5363 = asfloat(larp_raw_load4(p_5304, p_5350));
        march_k[228] = asuint(p_5363.x); march_k[229] = asuint(p_5363.y); march_k[230] = asuint(p_5363.z); march_k[231] = asuint(p_5363.w);
        float p_5364 = p_5363.x;
        march_k[232] = asuint(p_5364);
        uint p_5466 = min((p_130 + 1088u), 2147483584u) >> 2u;
        float3 p_5474 = asfloat(uint3(_800, heap_bab(p_131).Load((p_5466 + 1u) << 2u), heap_bab(p_131).Load((p_5466 + 2u) << 2u)));
        march_k[233] = asuint(p_5474.x); march_k[234] = asuint(p_5474.y); march_k[235] = asuint(p_5474.z);
        uint p_5480 = min((p_130 + 2960u), 2147483584u) >> 2u;
        float4 p_5488 = asfloat(uint4(_800, _800, heap_bab(p_131).Load((p_5480 + 2u) << 2u), heap_bab(p_131).Load((p_5480 + 3u) << 2u)));
        march_k[236] = asuint(p_5488.x); march_k[237] = asuint(p_5488.y); march_k[238] = asuint(p_5488.z); march_k[239] = asuint(p_5488.w);
        bool p_5506 = asuint(asfloat(uint4(_800, _800, _800, heap_bab(p_5304).Load(((min((p_5303 + 48u), 2147483584u) >> 2u) + 3u) << 2u))).w) == 0u;
        march_k[240] = p_5506 ? 1u : 0u;
        uint p_5543 = asuint(asfloat(table_lists.Load((min(((p_107 >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_5545 = (p_5543 >> 31u) != 0u;
        uint p_5548 = min((p_5545 ? HEAP_VIEW_SLOT : p_5543), NULL_SLOT);
        uint p_5559 = p_5545 ? (p_5543 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_5543, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_5560 = 272u + p_5559;
        uint p_5569 = 276u + p_5559;
        uint p_5578 = 280u + p_5559;
        uint p_5597 = asuint(asfloat(uint2(_800, heap_bab(p_5304).Load(((min((p_5303 + 448u), 2147483584u) >> 2u) + 1u) << 2u))).y);
        march_k[241] = p_5597;
        float3 p_5606 = asfloat(uint3(_800, _800, heap_bab(p_5304).Load(((min((p_5303 + 368u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_5607 = p_5606.z;
        precise float p_5608 = (-0.0f) - asfloat(heap_bab(p_5548).Load((min(((p_5569 < p_5559) ? 276u : p_5569), 2147483584u) >> 2u) << 2u));
        march_k[242] = asuint(p_5608);
        bool p_5613 = p_5597 != 0u;
        march_k[243] = p_5613 ? 1u : 0u;
        precise float p_5614 = p_5607 + p_5607;
        precise float p_5615 = (-0.0f) - asfloat(heap_bab(p_5548).Load((min(((p_5560 < p_5559) ? 272u : p_5560), 2147483584u) >> 2u) << 2u));
        march_k[244] = asuint(p_5615);
        precise float p_5618 = 0.5f - p_5614;
        march_k[245] = asuint(p_5618);
        precise float p_5619 = (-0.0f) - asfloat(heap_bab(p_5548).Load((min(((p_5578 < p_5559) ? 280u : p_5578), 2147483584u) >> 2u) << 2u));
        march_k[246] = asuint(p_5619);
        uint p_5622 = min(p_5303, 2147483584u) >> 2u;
        float3 p_5632 = asfloat(larp_raw_load3(p_5304, p_5622));
        float p_5633 = p_5632.x;
        march_k[247] = asuint(p_5633);
        float p_5634 = p_5632.y;
        march_k[248] = asuint(p_5634);
        float p_5635 = p_5632.z;
        march_k[249] = asuint(p_5635);
        uint p_5638 = min((p_5303 + 16u), 2147483584u) >> 2u;
        float3 p_5648 = asfloat(larp_raw_load3(p_5304, p_5638));
        float p_5649 = p_5648.x;
        march_k[250] = asuint(p_5649);
        float p_5650 = p_5648.y;
        march_k[251] = asuint(p_5650);
        float p_5651 = p_5648.z;
        march_k[252] = asuint(p_5651);
        uint p_5654 = min((p_5303 + 32u), 2147483584u) >> 2u;
        float3 p_5664 = asfloat(larp_raw_load3(p_5304, p_5654));
        float p_5665 = p_5664.x;
        march_k[253] = asuint(p_5665);
        float p_5666 = p_5664.y;
        march_k[254] = asuint(p_5666);
        float p_5667 = p_5664.z;
        march_k[255] = asuint(p_5667);
        precise float p_5674 = p_1346 + (-2.0f);
        march_k[256] = asuint(p_5674);
        bool p_5683 = p_5633 == 0.0f;
        march_k[257] = p_5683 ? 1u : 0u;
        bool p_5687 = p_5634 == 0.0f;
        march_k[258] = p_5687 ? 1u : 0u;
        bool p_5691 = p_5635 == 0.0f;
        march_k[259] = p_5691 ? 1u : 0u;
        uint p_5701 = min((p_5303 + 144u), 2147483584u) >> 2u;
        float3 p_5711 = asfloat(larp_raw_load3(p_5304, p_5701));
        float p_5712 = p_5711.x;
        march_k[260] = asuint(p_5712);
        float p_5713 = p_5711.y;
        march_k[261] = asuint(p_5713);
        float p_5714 = p_5711.z;
        march_k[262] = asuint(p_5714);
        uint p_5717 = min((p_5303 + 160u), 2147483584u) >> 2u;
        float3 p_5727 = asfloat(larp_raw_load3(p_5304, p_5717));
        float p_5728 = p_5727.x;
        march_k[263] = asuint(p_5728);
        float p_5729 = p_5727.y;
        march_k[264] = asuint(p_5729);
        float p_5730 = p_5727.z;
        march_k[265] = asuint(p_5730);
        uint p_5733 = min((p_5303 + 176u), 2147483584u) >> 2u;
        float3 p_5743 = asfloat(larp_raw_load3(p_5304, p_5733));
        float p_5744 = p_5743.x;
        march_k[266] = asuint(p_5744);
        float p_5745 = p_5743.y;
        march_k[267] = asuint(p_5745);
        float p_5746 = p_5743.z;
        march_k[268] = asuint(p_5746);
        uint p_5749 = min((p_5303 + 192u), 2147483584u) >> 2u;
        float3 p_5759 = asfloat(larp_raw_load3(p_5304, p_5749));
        float p_5760 = p_5759.x;
        march_k[269] = asuint(p_5760);
        float p_5761 = p_5759.y;
        march_k[270] = asuint(p_5761);
        float p_5762 = p_5759.z;
        march_k[271] = asuint(p_5762);
        uint p_5766 = min((p_5303 + 208u), 2147483584u) >> 2u;
        float3 p_5776 = asfloat(larp_raw_load3(p_5304, p_5766));
        float p_5777 = p_5776.x;
        march_k[272] = asuint(p_5777);
        uint p_5778 = asuint(p_5777);
        march_k[273] = p_5778;
        float p_5779 = p_5776.y;
        march_k[274] = asuint(p_5779);
        uint p_5780 = asuint(p_5779);
        march_k[275] = p_5780;
        float p_5781 = p_5776.z;
        march_k[276] = asuint(p_5781);
        uint p_5782 = asuint(p_5781);
        march_k[277] = p_5782;
        uint p_5785 = min((p_5303 + 224u), 2147483584u) >> 2u;
        float3 p_5795 = asfloat(larp_raw_load3(p_5304, p_5785));
        float p_5796 = p_5795.x;
        march_k[278] = asuint(p_5796);
        float p_5797 = p_5795.y;
        march_k[279] = asuint(p_5797);
        float p_5798 = p_5795.z;
        march_k[280] = asuint(p_5798);
        uint p_5802 = min((p_5303 + 240u), 2147483584u) >> 2u;
        float3 p_5812 = asfloat(larp_raw_load3(p_5304, p_5802));
        float p_5813 = p_5812.x;
        march_k[281] = asuint(p_5813);
        float p_5814 = p_5812.y;
        march_k[282] = asuint(p_5814);
        float p_5815 = p_5812.z;
        march_k[283] = asuint(p_5815);
        uint p_5818 = min((p_5303 + 256u), 2147483584u) >> 2u;
        float3 p_5828 = asfloat(larp_raw_load3(p_5304, p_5818));
        float p_5829 = p_5828.x;
        march_k[284] = asuint(p_5829);
        float p_5830 = p_5828.y;
        march_k[285] = asuint(p_5830);
        float p_5831 = p_5828.z;
        march_k[286] = asuint(p_5831);
#ifdef LARP_GATHER_CASCADES
        uint p_5891 = 1324u + p_292;
        // The same read-only CBV supplies bit 0 of every cascade mask.
        march_k[287] = (heap_bab(p_281).Load((min(((p_5891 < p_292) ? 1324u : p_5891), 2147483584u) >> 2u) << 2u) == 1065353216u) ? 1u : 0u;
        uint p_6568 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[290] = p_6568;
#else
        uint p_5891 = 1324u + p_292;
        march_k[287] = p_5891;
        uint p_6165 = 1324u + p_292;
        march_k[288] = p_6165;
        uint p_6365 = 1324u + p_292;
        march_k[289] = p_6365;
        uint p_6568 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[290] = p_6568;
        uint p_6717 = 1324u + p_292;
        march_k[291] = p_6717;
#endif
        uint p_7063 = 1024u + p_760;
        float p_7071 = asfloat(heap_bab(p_749).Load((min(((p_7063 < p_760) ? 1024u : p_7063), 2147483584u) >> 2u) << 2u));
        march_k[292] = asuint(p_7071);
        uint p_7072 = 1028u + p_760;
        march_k[293] = p_7072;
        uint p_7089 = asuint(asfloat(table_lists.Load((min((((p_108 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_7091 = (p_7089 >> 31u) != 0u;
        uint p_7094 = min((p_7091 ? HEAP_VIEW_SLOT : p_7089), NULL_SLOT);
        uint p_7105 = p_7091 ? (p_7089 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_7089, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_7106 = 8u + p_7105;
        float p_7113 = asfloat(heap_bab(p_7094).Load((min(((p_7106 < p_7105) ? 8u : p_7106), 2147483584u) >> 2u) << 2u));
        march_k[294] = asuint(p_7113);
        uint p_7114 = 1996u + p_760;
        march_k[295] = p_7114;
        uint p_7123 = 2000u + p_760;
        march_k[296] = p_7123;
        uint p_7131 = 2004u + p_760;
        float p_7139 = asfloat(heap_bab(p_749).Load((min(((p_7131 < p_760) ? 2004u : p_7131), 2147483584u) >> 2u) << 2u));
        march_k[297] = asuint(p_7139);
        uint p_7192 = asuint(asfloat(table_lists.Load((min((((p_108 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_7194 = (p_7192 >> 31u) != 0u;
        uint p_7197 = min((p_7194 ? HEAP_VIEW_SLOT : p_7192), NULL_SLOT);
        uint p_7208 = p_7194 ? (p_7192 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_7192, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_7209 = 144u + p_7208;
        float p_7216 = asfloat(heap_bab(p_7197).Load((min(((p_7209 < p_7208) ? 144u : p_7209), 2147483584u) >> 2u) << 2u));
        march_k[298] = asuint(p_7216);
        uint p_7217 = 148u + p_7208;
        float p_7225 = asfloat(heap_bab(p_7197).Load((min(((p_7217 < p_7208) ? 148u : p_7217), 2147483584u) >> 2u) << 2u));
        march_k[299] = asuint(p_7225);
        uint p_7226 = 152u + p_7208;
        float p_7234 = asfloat(heap_bab(p_7197).Load((min(((p_7226 < p_7208) ? 152u : p_7226), 2147483584u) >> 2u) << 2u));
        march_k[300] = asuint(p_7234);
        uint p_7235 = 156u + p_7208;
        float p_7243 = asfloat(heap_bab(p_7197).Load((min(((p_7235 < p_7208) ? 156u : p_7235), 2147483584u) >> 2u) << 2u));
        march_k[301] = asuint(p_7243);
        uint p_7266 = min((p_130 + 1104u), 2147483584u) >> 2u;
        float4 p_7279 = asfloat(larp_raw_load4(p_131, p_7266));
        float p_7280 = p_7279.x;
        march_k[302] = asuint(p_7280);
        float p_7281 = p_7279.y;
        march_k[303] = asuint(p_7281);
        float p_7282 = p_7279.z;
        march_k[304] = asuint(p_7282);
        float4 p_7291 = asfloat(uint4(_800, _800, _800, heap_bab(p_131).Load(((min((p_130 + 2144u), 2147483584u) >> 2u) + 3u) << 2u)));
        float p_7292 = p_7291.w;
        march_k[305] = asuint(p_7292);
        uint p_7300 = asuint(asfloat(table_lists.Load((min(((p_107 >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_7302 = (p_7300 >> 31u) != 0u;
        uint p_7305 = min((p_7302 ? HEAP_VIEW_SLOT : p_7300), NULL_SLOT);
        uint p_7316 = p_7302 ? (p_7300 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_7300, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_7317 = 328u + p_7316;
        uint p_7326 = 332u + p_7316;
        uint p_7335 = 336u + p_7316;
        precise float p_7344 = asfloat(heap_bab(p_7305).Load((min(((p_7326 < p_7316) ? 332u : p_7326), 2147483584u) >> 2u) << 2u)) + (-1.0f);
        march_k[306] = asuint(p_7344);
        precise float p_7345 = asfloat(heap_bab(p_7305).Load((min(((p_7335 < p_7316) ? 336u : p_7335), 2147483584u) >> 2u) << 2u)) + (-1.0f);
        march_k[307] = asuint(p_7345);
        bool p_7368 = p_7113 == 0.0f;
        march_k[308] = p_7368 ? 1u : 0u;
        precise float p_7393 = asfloat(heap_bab(p_7305).Load((min(((p_7317 < p_7316) ? 328u : p_7317), 2147483584u) >> 2u) << 2u)) + (-1.0f);
        march_k[309] = asuint(p_7393);
        uint p_7417 = 240u + p_7208;
        float p_7424 = asfloat(heap_bab(p_7197).Load((min(((p_7417 < p_7208) ? 240u : p_7417), 2147483584u) >> 2u) << 2u));
        march_k[310] = asuint(p_7424);
        bool p_7473 = p_7243 == 0.0f;
        march_k[311] = p_7473 ? 1u : 0u;
        float p_7490 = asfloat(heap_bab(p_7094).Load((min(p_7105, 2147483584u) >> 2u) << 2u));
        march_k[312] = asuint(p_7490);
        uint p_7491 = 1012u + p_760;
        precise float p_7502 = 1.0f / float(asuint(asfloat(heap_bab(p_749).Load((min(((p_7491 < p_760) ? 1012u : p_7491), 2147483584u) >> 2u) << 2u))));
        march_k[313] = asuint(p_7502);
        precise float p_7559 = (-0.0f) - p_7490;
        march_k[314] = asuint(p_7559);
        bool p_7562 = p_7490 == 0.0f;
        march_k[315] = p_7562 ? 1u : 0u;
        float3 p_7607 = asfloat(uint3(_800, _800, heap_bab(p_131).Load(((min((p_130 + 2576u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_7608 = p_7607.z;
        march_k[316] = asuint(p_7608);
        bool p_7632 = p_2136 == 0.0f;
        march_k[317] = p_7632 ? 1u : 0u;
        float p_7649 = asfloat(heap_bab(p_131).Load((min((p_130 + 1008u), 2147483584u) >> 2u) << 2u));
        march_k[318] = asuint(p_7649);
        uint p_7710 = min((p_130 + 2368u), 2147483584u) >> 2u;
        float4 p_7718 = asfloat(uint4(_800, _800, heap_bab(p_131).Load((p_7710 + 2u) << 2u), heap_bab(p_131).Load((p_7710 + 3u) << 2u)));
        march_k[319] = asuint(p_7718.x); march_k[320] = asuint(p_7718.y); march_k[321] = asuint(p_7718.z); march_k[322] = asuint(p_7718.w);
        bool p_7843 = p_7424 == 0.0f;
        march_k[323] = p_7843 ? 1u : 0u;
        uint p_8001 = min((p_130 + 1184u), 2147483584u) >> 2u;
        float3 p_8011 = asfloat(larp_raw_load3(p_131, p_8001));
        float p_8012 = p_8011.x;
        march_k[324] = asuint(p_8012);
        float p_8013 = p_8011.y;
        march_k[325] = asuint(p_8013);
        float p_8014 = p_8011.z;
        march_k[326] = asuint(p_8014);
        float p_8021 = asfloat(heap_bab(p_131).Load((min((p_130 + 3072u), 2147483584u) >> 2u) << 2u));
        march_k[327] = asuint(p_8021);
        float p_8028 = asfloat(heap_bab(p_131).Load((min((p_130 + 3184u), 2147483584u) >> 2u) << 2u));
        march_k[328] = asuint(p_8028);
        float p_8035 = asfloat(heap_bab(p_131).Load((min((p_130 + 3296u), 2147483584u) >> 2u) << 2u));
        march_k[329] = asuint(p_8035);
        float p_8042 = asfloat(heap_bab(p_131).Load((min((p_130 + 3408u), 2147483584u) >> 2u) << 2u));
        march_k[330] = asuint(p_8042);
        float p_8095 = asfloat(heap_bab(p_131).Load((min((p_130 + 1008u), 2147483584u) >> 2u) << 2u));
        march_k[331] = asuint(p_8095);
        uint p_8128 = min((p_130 + 1968u), 2147483584u) >> 2u;
        float3 p_8138 = asfloat(larp_raw_load3(p_131, p_8128));
        march_k[332] = asuint(p_8138.x); march_k[333] = asuint(p_8138.y); march_k[334] = asuint(p_8138.z);
        float p_8142 = p_166.x;
        march_k[335] = asuint(p_8142);
        float p_8143 = p_166.y;
        march_k[336] = asuint(p_8143);
        uint p_8146 = min((p_130 + 1984u), 2147483584u) >> 2u;
        float3 p_8156 = asfloat(larp_raw_load3(p_131, p_8146));
        march_k[337] = asuint(p_8156.x); march_k[338] = asuint(p_8156.y); march_k[339] = asuint(p_8156.z);
        uint p_8175 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 768u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[340] = p_8175;
        uint p_8217 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8230 = asfloat(larp_raw_load4(p_131, p_8217));
        march_k[341] = asuint(p_8230.x); march_k[342] = asuint(p_8230.y); march_k[343] = asuint(p_8230.z); march_k[344] = asuint(p_8230.w);
        float p_8233 = p_8230.z;
        march_k[345] = asuint(p_8233);
        uint p_8237 = min((p_130 + 2976u), 2147483584u) >> 2u;
        float4 p_8247 = asfloat(uint4(heap_bab(p_131).Load((p_8237) << 2u), heap_bab(p_131).Load((p_8237 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8237 + 3u) << 2u)));
        float p_8248 = p_8247.x;
        march_k[346] = asuint(p_8248);
        float p_8249 = p_8247.y;
        march_k[347] = asuint(p_8249);
        float p_8250 = p_8247.w;
        march_k[348] = asuint(p_8250);
        uint p_8253 = min((p_130 + 2992u), 2147483584u) >> 2u;
        float4 p_8263 = asfloat(uint4(heap_bab(p_131).Load((p_8253) << 2u), heap_bab(p_131).Load((p_8253 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8253 + 3u) << 2u)));
        uint p_8269 = min((p_130 + 3008u), 2147483584u) >> 2u;
        float4 p_8279 = asfloat(uint4(heap_bab(p_131).Load((p_8269) << 2u), _800, heap_bab(p_131).Load((p_8269 + 2u) << 2u), heap_bab(p_131).Load((p_8269 + 3u) << 2u)));
        march_k[349] = asuint(p_8279.x); march_k[350] = asuint(p_8279.y); march_k[351] = asuint(p_8279.z); march_k[352] = asuint(p_8279.w);
        float p_8280 = p_8279.x;
        march_k[353] = asuint(p_8280);
        uint p_8285 = min((p_130 + 3024u), 2147483584u) >> 2u;
        float4 p_8295 = asfloat(uint4(heap_bab(p_131).Load((p_8285) << 2u), heap_bab(p_131).Load((p_8285 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8285 + 3u) << 2u)));
        float p_8296 = p_8295.x;
        march_k[354] = asuint(p_8296);
        float p_8297 = p_8295.y;
        march_k[355] = asuint(p_8297);
        float p_8298 = p_8295.w;
        march_k[356] = asuint(p_8298);
        uint p_8301 = min((p_130 + 3040u), 2147483584u) >> 2u;
        float4 p_8311 = asfloat(uint4(heap_bab(p_131).Load((p_8301) << 2u), heap_bab(p_131).Load((p_8301 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8301 + 3u) << 2u)));
        march_k[357] = asuint(p_8311.x); march_k[358] = asuint(p_8311.y); march_k[359] = asuint(p_8311.z); march_k[360] = asuint(p_8311.w);
        precise float p_8315 = p_8263.y - p_8249;
        march_k[361] = asuint(p_8315);
        precise float p_8317 = p_8311.w - p_8298;
        march_k[362] = asuint(p_8317);
        precise float p_8319 = p_8263.x - p_8248;
        march_k[363] = asuint(p_8319);
        precise float p_8321 = p_8263.w - p_8250;
        march_k[364] = asuint(p_8321);
        precise float p_8362 = p_8230.w - p_8233;
        march_k[365] = asuint(p_8362);
        uint p_8403 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8416 = asfloat(larp_raw_load4(p_131, p_8403));
        march_k[366] = asuint(p_8416.x); march_k[367] = asuint(p_8416.y); march_k[368] = asuint(p_8416.z); march_k[369] = asuint(p_8416.w);
        float p_8419 = p_8416.z;
        march_k[370] = asuint(p_8419);
        uint p_8423 = min((p_130 + 3088u), 2147483584u) >> 2u;
        float4 p_8433 = asfloat(uint4(heap_bab(p_131).Load((p_8423) << 2u), heap_bab(p_131).Load((p_8423 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8423 + 3u) << 2u)));
        float p_8434 = p_8433.x;
        march_k[371] = asuint(p_8434);
        float p_8435 = p_8433.y;
        march_k[372] = asuint(p_8435);
        float p_8436 = p_8433.w;
        march_k[373] = asuint(p_8436);
        uint p_8439 = min((p_130 + 3104u), 2147483584u) >> 2u;
        float4 p_8449 = asfloat(uint4(heap_bab(p_131).Load((p_8439) << 2u), heap_bab(p_131).Load((p_8439 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8439 + 3u) << 2u)));
        uint p_8455 = min((p_130 + 3120u), 2147483584u) >> 2u;
        float4 p_8465 = asfloat(uint4(heap_bab(p_131).Load((p_8455) << 2u), _800, heap_bab(p_131).Load((p_8455 + 2u) << 2u), heap_bab(p_131).Load((p_8455 + 3u) << 2u)));
        march_k[374] = asuint(p_8465.x); march_k[375] = asuint(p_8465.y); march_k[376] = asuint(p_8465.z); march_k[377] = asuint(p_8465.w);
        float p_8466 = p_8465.x;
        march_k[378] = asuint(p_8466);
        uint p_8471 = min((p_130 + 3136u), 2147483584u) >> 2u;
        float4 p_8481 = asfloat(uint4(heap_bab(p_131).Load((p_8471) << 2u), heap_bab(p_131).Load((p_8471 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8471 + 3u) << 2u)));
        float p_8482 = p_8481.x;
        march_k[379] = asuint(p_8482);
        float p_8483 = p_8481.y;
        march_k[380] = asuint(p_8483);
        float p_8484 = p_8481.w;
        march_k[381] = asuint(p_8484);
        uint p_8487 = min((p_130 + 3152u), 2147483584u) >> 2u;
        float4 p_8497 = asfloat(uint4(heap_bab(p_131).Load((p_8487) << 2u), heap_bab(p_131).Load((p_8487 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8487 + 3u) << 2u)));
        march_k[382] = asuint(p_8497.x); march_k[383] = asuint(p_8497.y); march_k[384] = asuint(p_8497.z); march_k[385] = asuint(p_8497.w);
        precise float p_8501 = p_8449.y - p_8435;
        march_k[386] = asuint(p_8501);
        precise float p_8503 = p_8497.w - p_8484;
        march_k[387] = asuint(p_8503);
        precise float p_8505 = p_8449.x - p_8434;
        march_k[388] = asuint(p_8505);
        precise float p_8507 = p_8449.w - p_8436;
        march_k[389] = asuint(p_8507);
        precise float p_8548 = p_8416.w - p_8419;
        march_k[390] = asuint(p_8548);
        uint p_8593 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8606 = asfloat(larp_raw_load4(p_131, p_8593));
        march_k[391] = asuint(p_8606.x); march_k[392] = asuint(p_8606.y); march_k[393] = asuint(p_8606.z); march_k[394] = asuint(p_8606.w);
        float p_8609 = p_8606.z;
        march_k[395] = asuint(p_8609);
        uint p_8613 = min((p_130 + 3200u), 2147483584u) >> 2u;
        float4 p_8623 = asfloat(uint4(heap_bab(p_131).Load((p_8613) << 2u), heap_bab(p_131).Load((p_8613 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8613 + 3u) << 2u)));
        float p_8624 = p_8623.x;
        march_k[396] = asuint(p_8624);
        float p_8625 = p_8623.y;
        march_k[397] = asuint(p_8625);
        float p_8626 = p_8623.w;
        march_k[398] = asuint(p_8626);
        uint p_8629 = min((p_130 + 3216u), 2147483584u) >> 2u;
        float4 p_8639 = asfloat(uint4(heap_bab(p_131).Load((p_8629) << 2u), heap_bab(p_131).Load((p_8629 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8629 + 3u) << 2u)));
        uint p_8645 = min((p_130 + 3232u), 2147483584u) >> 2u;
        float4 p_8655 = asfloat(uint4(heap_bab(p_131).Load((p_8645) << 2u), _800, heap_bab(p_131).Load((p_8645 + 2u) << 2u), heap_bab(p_131).Load((p_8645 + 3u) << 2u)));
        march_k[399] = asuint(p_8655.x); march_k[400] = asuint(p_8655.y); march_k[401] = asuint(p_8655.z); march_k[402] = asuint(p_8655.w);
        float p_8656 = p_8655.x;
        march_k[403] = asuint(p_8656);
        uint p_8661 = min((p_130 + 3248u), 2147483584u) >> 2u;
        float4 p_8671 = asfloat(uint4(heap_bab(p_131).Load((p_8661) << 2u), heap_bab(p_131).Load((p_8661 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8661 + 3u) << 2u)));
        float p_8672 = p_8671.x;
        march_k[404] = asuint(p_8672);
        float p_8673 = p_8671.y;
        march_k[405] = asuint(p_8673);
        float p_8674 = p_8671.w;
        march_k[406] = asuint(p_8674);
        uint p_8677 = min((p_130 + 3264u), 2147483584u) >> 2u;
        float4 p_8687 = asfloat(uint4(heap_bab(p_131).Load((p_8677) << 2u), heap_bab(p_131).Load((p_8677 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8677 + 3u) << 2u)));
        march_k[407] = asuint(p_8687.x); march_k[408] = asuint(p_8687.y); march_k[409] = asuint(p_8687.z); march_k[410] = asuint(p_8687.w);
        precise float p_8691 = p_8639.y - p_8625;
        march_k[411] = asuint(p_8691);
        precise float p_8693 = p_8687.w - p_8674;
        march_k[412] = asuint(p_8693);
        precise float p_8695 = p_8639.x - p_8624;
        march_k[413] = asuint(p_8695);
        precise float p_8697 = p_8639.w - p_8626;
        march_k[414] = asuint(p_8697);
        precise float p_8738 = p_8606.w - p_8609;
        march_k[415] = asuint(p_8738);
        uint p_8783 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8796 = asfloat(larp_raw_load4(p_131, p_8783));
        march_k[416] = asuint(p_8796.x); march_k[417] = asuint(p_8796.y); march_k[418] = asuint(p_8796.z); march_k[419] = asuint(p_8796.w);
        float p_8799 = p_8796.z;
        march_k[420] = asuint(p_8799);
        uint p_8803 = min((p_130 + 3312u), 2147483584u) >> 2u;
        float4 p_8813 = asfloat(uint4(heap_bab(p_131).Load((p_8803) << 2u), heap_bab(p_131).Load((p_8803 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8803 + 3u) << 2u)));
        float p_8814 = p_8813.x;
        march_k[421] = asuint(p_8814);
        float p_8815 = p_8813.y;
        march_k[422] = asuint(p_8815);
        float p_8816 = p_8813.w;
        march_k[423] = asuint(p_8816);
        uint p_8819 = min((p_130 + 3328u), 2147483584u) >> 2u;
        float4 p_8829 = asfloat(uint4(heap_bab(p_131).Load((p_8819) << 2u), heap_bab(p_131).Load((p_8819 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8819 + 3u) << 2u)));
        uint p_8835 = min((p_130 + 3344u), 2147483584u) >> 2u;
        float4 p_8845 = asfloat(uint4(heap_bab(p_131).Load((p_8835) << 2u), _800, heap_bab(p_131).Load((p_8835 + 2u) << 2u), heap_bab(p_131).Load((p_8835 + 3u) << 2u)));
        march_k[424] = asuint(p_8845.x); march_k[425] = asuint(p_8845.y); march_k[426] = asuint(p_8845.z); march_k[427] = asuint(p_8845.w);
        float p_8846 = p_8845.x;
        march_k[428] = asuint(p_8846);
        uint p_8851 = min((p_130 + 3360u), 2147483584u) >> 2u;
        float4 p_8861 = asfloat(uint4(heap_bab(p_131).Load((p_8851) << 2u), heap_bab(p_131).Load((p_8851 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8851 + 3u) << 2u)));
        float p_8862 = p_8861.x;
        march_k[429] = asuint(p_8862);
        float p_8863 = p_8861.y;
        march_k[430] = asuint(p_8863);
        float p_8864 = p_8861.w;
        march_k[431] = asuint(p_8864);
        uint p_8867 = min((p_130 + 3376u), 2147483584u) >> 2u;
        float4 p_8877 = asfloat(uint4(heap_bab(p_131).Load((p_8867) << 2u), heap_bab(p_131).Load((p_8867 + 1u) << 2u), _800, heap_bab(p_131).Load((p_8867 + 3u) << 2u)));
        march_k[432] = asuint(p_8877.x); march_k[433] = asuint(p_8877.y); march_k[434] = asuint(p_8877.z); march_k[435] = asuint(p_8877.w);
        precise float p_8881 = p_8796.w - p_8799;
        march_k[436] = asuint(p_8881);
        precise float p_8882 = p_8829.y - p_8815;
        march_k[437] = asuint(p_8882);
        precise float p_8884 = p_8877.w - p_8864;
        march_k[438] = asuint(p_8884);
        precise float p_8886 = p_8829.x - p_8814;
        march_k[439] = asuint(p_8886);
        precise float p_8888 = p_8829.w - p_8816;
        march_k[440] = asuint(p_8888);
        uint p_8974 = min((p_130 + 944u), 2147483584u) >> 2u;
        float3 p_8984 = asfloat(larp_raw_load3(p_131, p_8974));
        float p_8985 = p_8984.x;
        march_k[441] = asuint(p_8985);
        float p_8986 = p_8984.y;
        march_k[442] = asuint(p_8986);
        float p_8987 = p_8984.z;
        march_k[443] = asuint(p_8987);
        uint p_9136 = min((p_130 + 2080u), 2147483584u) >> 2u;
        float3 p_9146 = asfloat(larp_raw_load3(p_131, p_9136));
        march_k[444] = asuint(p_9146.x); march_k[445] = asuint(p_9146.y); march_k[446] = asuint(p_9146.z);
        uint p_9153 = min((p_130 + 2096u), 2147483584u) >> 2u;
        float3 p_9163 = asfloat(larp_raw_load3(p_131, p_9153));
        march_k[447] = asuint(p_9163.x); march_k[448] = asuint(p_9163.y); march_k[449] = asuint(p_9163.z);
        float p_9191 = abs(p_7279.w);
        march_k[450] = asuint(p_9191);
        uint p_9293 = min((p_130 + 2176u), 2147483584u) >> 2u;
        float3 p_9303 = asfloat(larp_raw_load3(p_131, p_9293));
        march_k[451] = asuint(p_9303.x); march_k[452] = asuint(p_9303.y); march_k[453] = asuint(p_9303.z);
        uint p_9320 = min((p_130 + 2224u), 2147483584u) >> 2u;
        float4 p_9333 = asfloat(larp_raw_load4(p_131, p_9320));
        march_k[454] = asuint(p_9333.x); march_k[455] = asuint(p_9333.y); march_k[456] = asuint(p_9333.z); march_k[457] = asuint(p_9333.w);
        uint p_9341 = min((p_130 + 2240u), 2147483584u) >> 2u;
        float4 p_9354 = asfloat(larp_raw_load4(p_131, p_9341));
        march_k[458] = asuint(p_9354.x); march_k[459] = asuint(p_9354.y); march_k[460] = asuint(p_9354.z); march_k[461] = asuint(p_9354.w);
        float p_9357 = p_9354.z;
        march_k[462] = asuint(p_9357);
        precise float p_9359 = 1.0f / asfloat(uint3(_800, _800, heap_bab(p_131).Load(((min((p_130 + 2208u), 2147483584u) >> 2u) + 2u) << 2u))).z;
        march_k[463] = asuint(p_9359);
        uint p_9365 = min((p_130 + 2256u), 2147483584u) >> 2u;
        float4 p_9378 = asfloat(larp_raw_load4(p_131, p_9365));
        march_k[464] = asuint(p_9378.x); march_k[465] = asuint(p_9378.y); march_k[466] = asuint(p_9378.z); march_k[467] = asuint(p_9378.w);
        float p_9381 = p_9378.z;
        march_k[468] = asuint(p_9381);
        float p_9382 = p_9378.w;
        uint p_9419 = min((p_130 + 2192u), 2147483584u) >> 2u;
        float4 p_9430 = asfloat(uint4(_800, heap_bab(p_131).Load((p_9419 + 1u) << 2u), heap_bab(p_131).Load((p_9419 + 2u) << 2u), heap_bab(p_131).Load((p_9419 + 3u) << 2u)));
        march_k[469] = asuint(p_9430.x); march_k[470] = asuint(p_9430.y); march_k[471] = asuint(p_9430.z); march_k[472] = asuint(p_9430.w);
        float p_9433 = p_9430.w;
        march_k[473] = asuint(p_9433);
        uint p_9438 = min((p_130 + 2880u), 2147483584u) >> 2u;
        float4 p_9449 = asfloat(uint4(_800, heap_bab(p_131).Load((p_9438 + 1u) << 2u), heap_bab(p_131).Load((p_9438 + 2u) << 2u), heap_bab(p_131).Load((p_9438 + 3u) << 2u)));
        march_k[474] = asuint(p_9449.x); march_k[475] = asuint(p_9449.y); march_k[476] = asuint(p_9449.z); march_k[477] = asuint(p_9449.w);
        precise float p_9455 = p_9354.w - p_9357;
        march_k[478] = asuint(p_9455);
        precise float p_9501 = 1.0f - p_9382;
        precise float p_9505 = 1.0f / p_9501;
        march_k[479] = asuint(p_9505);
        precise float p_9506 = (-0.0f) - p_9382;
        march_k[480] = asuint(p_9506);
        uint p_9574 = 1224u + p_292;
        float p_9582 = asfloat(heap_bab(p_281).Load((min(((p_9574 < p_292) ? 1224u : p_9574), 2147483584u) >> 2u) << 2u));
        march_k[481] = asuint(p_9582);
        bool p_9647 = (asuint(p_9582) & 2147483647u) > 2139095040u;
        march_k[482] = p_9647 ? 1u : 0u;
        precise float p_9895 = 1.0f / p_1226;
        march_k[483] = asuint(p_9895);
        precise float p_9985 = p_1363 + (-1.0f);
        march_k[484] = asuint(p_9985);
        uint p_9989 = min((p_130 + 2464u), 2147483584u) >> 2u;
        float4 p_10002 = asfloat(larp_raw_load4(p_131, p_9989));
        march_k[485] = asuint(p_10002.x); march_k[486] = asuint(p_10002.y); march_k[487] = asuint(p_10002.z); march_k[488] = asuint(p_10002.w);
        float p_10003 = p_10002.x;
        march_k[489] = asuint(p_10003);
        float p_10004 = p_10002.y;
        march_k[490] = asuint(p_10004);
        float p_10006 = p_10002.w;
        march_k[491] = asuint(p_10006);
        uint p_10010 = min((p_130 + 2480u), 2147483584u) >> 2u;
        float4 p_10023 = asfloat(larp_raw_load4(p_131, p_10010));
        float p_10030 = p_10023.w;
        march_k[492] = asuint(p_10030);
        float3 p_10039 = asfloat(uint3(_800, _800, heap_bab(p_131).Load(((min((p_130 + 2496u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_10040 = p_10039.z;
        march_k[493] = asuint(p_10040);
        float p_10049 = float(asuint(p_10023.y));
        march_k[494] = asuint(p_10049);
        float p_10050 = float(asuint(p_10023.x));
        march_k[495] = asuint(p_10050);
        float p_10051 = float(asuint(p_10023.z));
        march_k[496] = asuint(p_10051);
        precise float p_10053 = (-1.0f) + p_10049;
        march_k[497] = asuint(p_10053);
        precise float p_10059 = (-1.0f) + p_10050;
        march_k[498] = asuint(p_10059);
        precise float p_10065 = (-1.0f) + p_10051;
        march_k[499] = asuint(p_10065);
        precise float p_10082 = p_1362 + (-1.0f);
        march_k[500] = asuint(p_10082);
        precise float p_10186 = (-0.0f) - asfloat(heap_bab(p_131).Load((min((p_130 + 2512u), 2147483584u) >> 2u) << 2u));
        march_k[501] = asuint(p_10186);
        uint p_10234 = 576u + p_760;
        uint p_10243 = 592u + p_760;
        float p_10251 = asfloat(heap_bab(p_749).Load((min(((p_10243 < p_760) ? 592u : p_10243), 2147483584u) >> 2u) << 2u));
        uint p_10252 = 596u + p_760;
        float p_10260 = asfloat(heap_bab(p_749).Load((min(((p_10252 < p_760) ? 596u : p_10252), 2147483584u) >> 2u) << 2u));
        march_k[502] = asuint(p_10260);
        precise float p_10261 = 1.0f / asfloat(heap_bab(p_749).Load((min(((p_10234 < p_760) ? 576u : p_10234), 2147483584u) >> 2u) << 2u));
        march_k[503] = asuint(p_10261);
        precise float p_10262 = 68.0f * p_10251;
        float p_10265 = (p_10251 == 0.0f) ? 0.0f : p_10262;
        march_k[504] = asuint(p_10265);
        bool p_10269 = p_10261 == 0.0f;
        march_k[505] = p_10269 ? 1u : 0u;
        bool p_10282 = p_10265 == 0.0f;
        march_k[506] = p_10282 ? 1u : 0u;
        march_k[507] = min(table_lists.Load((min((((p_108 + 2784u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[508] = min(table_lists.Load((min((((p_108 + 1280u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[509] = min(table_lists.Load((min((((p_108 + 2560u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[510] = min(table_lists.Load((min((((p_108 + 2944u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[511] = min(table_lists.Load((min((((p_108 + 2656u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[512] = min(table_lists.Load((min((((p_108 + 832u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[513] = min(table_lists.Load((min((((p_108 + 768u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[514] = min(table_lists.Load((min((((p_108 + 800u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[515] = min(table_lists.Load((min((((p_108 + 1376u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[516] = min(table_lists.Load((min((((p_108 + 2048u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[517] = min(table_lists.Load((min((((p_108 + 1600u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[518] = min(table_lists.Load((min((((p_108 + 1344u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[519] = min(table_lists.Load((min((((p_108 + 2144u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[520] = min(table_lists.Load((min((((p_108 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[521] = min(table_lists.Load((min((((p_108 + 992u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[522] = min(table_lists.Load((min((((p_108 + 1152u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[523] = min(table_lists.Load((min((((p_108 + 2848u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[524] = min(table_lists.Load((min((((p_108 + 2528u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[525] = min(table_lists.Load((min((((p_108 + 3104u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[526] = min(table_lists.Load((min((((p_108 + 2112u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[527] = min(table_lists.Load((min((((p_108 + 1120u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[528] = min(table_lists.Load((min((((p_108 + 1696u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[529] = min(table_lists.Load((min((((p_107 + 384u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
        march_k[530] = min(table_lists.Load((min((((p_107 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u), NULL_SLOT);
    }
    GroupMemoryBarrierWithGroupSync();

    uint4 _91 = ud[1u];
    uint _96 = WaveReadLaneFirst(gl_LocalInvocationIndex);
    uint _101 = (_96 & 4294967264u) + WaveGetLaneIndex();
    uint _107 = _91.y;
    uint _108 = _91.x;
    uint _122 = asuint(asfloat(table_lists.Load((min((((_108 + 3232u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _125 = (_122 >> 31u) != 0u;
    uint _130 = _125 ? (_122 << 4u) : 0u;
    uint _131 = min((_125 ? HEAP_VIEW_SLOT : _122), NULL_SLOT);
    uint _138 = min((_130 + 432u), 2147483584u) >> 2u;
    float2 _147 = asfloat(larp_raw_load2(_131, _138));
    uint _153 = min((_130 + 2400u), 2147483584u) >> 2u;
    float4 _166 = asfloat(larp_raw_load4(_131, _153));
    uint _168 = asuint(_166.w);
    uint _172 = min((_130 + 2416u), 2147483584u) >> 2u;
    float2 _179 = asfloat(larp_raw_load2(_131, _172));
    uint _193 = asuint(asfloat(table_lists.Load((min((((_107 + 64u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _195 = (_193 >> 31u) != 0u;
    uint _198 = min((_195 ? HEAP_VIEW_SLOT : _193), NULL_SLOT);
    uint _211 = _195 ? (_193 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_193, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
    uint _212 = 40u + _211;
    uint _221 = 44u + _211;
    uint _230 = 48u + _211;
    uint _239 = 52u + _211;
    float _247 = asfloat(heap_bab(_198).Load((min(((_239 < _211) ? 52u : _239), 2147483584u) >> 2u) << 2u));
    uint _249 = 68u + _211;
    uint _258 = 72u + _211;
    uint _276 = asuint(asfloat(table_lists.Load((min((((_108 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _278 = (_276 >> 31u) != 0u;
    uint _281 = min((_278 ? HEAP_VIEW_SLOT : _276), NULL_SLOT);
    uint _292 = _278 ? (_276 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_276, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
    uint _293 = 900u + _292;
    uint _303 = 904u + _292;
    uint _313 = 16u + _211;
    uint _322 = 20u + _211;
    uint _331 = 24u + _211;
    uint _340 = 28u + _211;
    uint _349 = 32u + _211;
    uint _358 = 36u + _211;
    uint _369 = asuint(asfloat(heap_bab(_281).Load((min(((_293 < _292) ? 900u : _293), 2147483584u) >> 2u) << 2u))) + 4294967295u;
    uint _372 = asuint(asfloat(heap_bab(_281).Load((min(((_303 < _292) ? 904u : _303), 2147483584u) >> 2u) << 2u))) + 4294967295u;
    uint _391 = WaveReadLaneFirst(asuint(heap_buf(min(asuint(asfloat(table_lists.Load((min((((_107 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(min((((asuint(_179.x) * asuint(_179.y)) * 3u) + (gl_WorkGroupID.x + _91.w)), 134217727u)).x));
    uint _399 = (((_391 >> 8u) & 255u) << 2u) + ((_101 / 8u) % 4u);
    uint _400 = ((_391 << 3u) & 2040u) + (_101 % 8u);
    uint _401 = _399 << 1u;
    uint _412 = min(asuint(asfloat(table_lists.Load((min((((_107 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
    float4 _416 = heap_tex2d(_412).Load(int3(uint2(_400, _399), 0u));
    float _419 = _416.y;
    uint _420 = asuint(_419);
    uint _421 = _400 << 1u;
    uint _435 = uint((2863311531ull * uint64_t(_400)) >> 32ull) >> 1u;
    uint _436 = uint((2863311531ull * uint64_t(_399)) >> 32ull) >> 1u;
    uint _438 = (_435 << 1u) + _435;
    uint _440 = (_436 << 1u) + _436;
    uint _441 = 1u + _438;
    float4 _442 = heap_tex2d(_412).Load(int3(uint2(_438, _440), 0u));
    float _444 = _442.y;
    uint _446 = 2u + _438;
    uint _447 = 1u + _440;
    uint _448 = 2u + _440;
    float4 _449 = heap_tex2d(_412).Load(int3(uint2(_441, _440), 0u));
    float _451 = _449.y;
    uint _452 = asuint(_451);
    float4 _453 = heap_tex2d(_412).Load(int3(uint2(_446, _440), 0u));
    float _455 = _453.y;
    uint _456 = asuint(_455);
    float4 _457 = heap_tex2d(_412).Load(int3(uint2(_438, _447), 0u));
    float _459 = _457.y;
    uint _460 = asuint(_459);
    float4 _461 = heap_tex2d(_412).Load(int3(uint2(_441, _447), 0u));
    float _463 = _461.y;
    uint _464 = asuint(_463);
    uint _465 = uint(_416.x);
    bool _467 = 2u == _465;
    bool _468 = 3u == _465;
    uint _472 = (_468 || _467) ? (1u | _401) : _401;
    float4 _473 = heap_tex2d(_412).Load(int3(uint2(_438, _448), 0u));
    float _475 = _473.y;
    uint _476 = asuint(_475);
    float4 _477 = heap_tex2d(_412).Load(int3(uint2(_446, _447), 0u));
    float _479 = _477.y;
    uint _480 = asuint(_479);
    float4 _481 = heap_tex2d(_412).Load(int3(uint2(_441, _448), 0u));
    float _483 = _481.y;
    uint _484 = asuint(_483);
    uint _485 = _468 ? _421 : ((_467 || (1u == _465)) ? (1u | _421) : _421);
    float4 _487 = heap_tex2d(_412).Load(int3(uint2(_446, _448), 0u));
    float _489 = _487.y;
    uint _490 = asuint(_489);
    float _496 = ((asuint(_444) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _444);
    uint _497 = asuint(_496);
    precise float _499 = 0.5f + float(_472);
    float _507 = (((_497 | _452) & 2147483647u) == 0u) ? asfloat(_497 & _452) : max(_496, _451);
    uint _509 = asuint(_507);
    float _515 = (((_509 | _456) & 2147483647u) == 0u) ? asfloat(_509 & _456) : max(_507, _455);
    uint _516 = asuint(_515);
    precise float _517 = 0.5f + float(_485);
    precise float _518 = _147.y * _499;
    float _525 = (((_516 | _460) & 2147483647u) == 0u) ? asfloat(_516 & _460) : max(_515, _459);
    uint _527 = asuint(_525);
    float _533 = (((_527 | _464) & 2147483647u) == 0u) ? asfloat(_527 & _464) : max(_525, _463);
    uint _534 = asuint(_533);
    precise float _535 = _147.x * _517;
    precise float _536 = asfloat(heap_bab(_198).Load((min(((_258 < _211) ? 72u : _258), 2147483584u) >> 2u) << 2u)) * _518;
    precise float _537 = asfloat(heap_bab(_198).Load((min(((_249 < _211) ? 68u : _249), 2147483584u) >> 2u) << 2u)) * _535;
    uint _538 = uint(_536);
    float _539 = mad(_535, 2.0f, -1.0f);
    uint _542 = uint(_537);
    uint _543 = _538 >> 4u;
    float _573 = (((_534 | _480) & 2147483647u) == 0u) ? asfloat(_534 & _480) : max(_533, _479);
    uint _575 = asuint(_573);
    float _581 = (((_575 | _476) & 2147483647u) == 0u) ? asfloat(_575 & _476) : max(_573, _475);
    uint _582 = asuint(_581);
    float _583 = mad(_518, -2.0f, 1.0f);
    float _592 = (((_582 | _484) & 2147483647u) == 0u) ? asfloat(_582 & _484) : max(_581, _483);
    uint _594 = asuint(_592);
    bool _606 = _419 == ((((_594 | _490) & 2147483647u) == 0u) ? asfloat(_594 & _490) : max(_592, _489));
    float _607 = mad(asfloat(heap_bab(_198).Load((min(((_313 < _211) ? 16u : _313), 2147483584u) >> 2u) << 2u)), _539, mad(_583, asfloat(heap_bab(_198).Load((min(((_322 < _211) ? 20u : _322), 2147483584u) >> 2u) << 2u)), asfloat(heap_bab(_198).Load((min(((_331 < _211) ? 24u : _331), 2147483584u) >> 2u) << 2u))));
    float _608 = mad(asfloat(heap_bab(_198).Load((min(((_340 < _211) ? 28u : _340), 2147483584u) >> 2u) << 2u)), _539, mad(_583, asfloat(heap_bab(_198).Load((min(((_349 < _211) ? 32u : _349), 2147483584u) >> 2u) << 2u)), asfloat(heap_bab(_198).Load((min(((_358 < _211) ? 36u : _358), 2147483584u) >> 2u) << 2u))));
    float _609 = mad(asfloat(heap_bab(_198).Load((min(((_212 < _211) ? 40u : _212), 2147483584u) >> 2u) << 2u)), _539, mad(_583, asfloat(heap_bab(_198).Load((min(((_221 < _211) ? 44u : _221), 2147483584u) >> 2u) << 2u)), asfloat(heap_bab(_198).Load((min(((_230 < _211) ? 48u : _230), 2147483584u) >> 2u) << 2u))));
    uint _690;
    if (0u != (heap_tex2du(min(asuint(asfloat(table_lists.Load((min((((_108 + 2272u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2((_369 < _542) ? _369 : _542, (_372 < _543) ? _372 : _543), 0u)).x & (1u << ((15u & _538) & 31u))))
    {
        float4 _629 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).GatherRed(samp0, float2(_535, _518));
        float _630 = _629.x;
        float _632 = _629.y;
        float _634 = _629.z;
        float _636 = _629.w;
        uint _639 = asuint(_630) | asuint(_632);
        float _643 = ((_639 & 2147483647u) == 0u) ? asfloat(_639) : min(_630, _632);
        uint _646 = asuint(_643) | asuint(_634);
        float _650 = ((_646 & 2147483647u) == 0u) ? asfloat(_646) : min(_643, _634);
        uint _653 = asuint(_650) | asuint(_636);
        float _657 = ((_653 & 2147483647u) == 0u) ? asfloat(_653) : min(_650, _636);
        uint _11846;
        if (0.0f < _657)
        {
            uint _659 = 8u + _211;
            float _666 = asfloat(heap_bab(_198).Load((min(((_659 < _211) ? 8u : _659), 2147483584u) >> 2u) << 2u));
            uint _667 = 12u + _211;
            precise float _676 = asfloat(heap_bab(_198).Load((min(((_667 < _211) ? 12u : _667), 2147483584u) >> 2u) << 2u)) + 1.0f;
            precise float _677 = _676 - _657;
            precise float _678 = 1.0f / _677;
            precise float _679 = _666 * _678;
            float _683 = ((_666 == 0.0f) || (_678 == 0.0f)) ? 0.0f : _679;
            _11846 = asuint(((asuint(_683) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _683));
        }
        else
        {
            _11846 = 0u;
        }
        _690 = _11846;
    }
    else
    {
        _690 = 0u;
    }
    precise float _691 = _608 * _608;
    float _693 = mad(_609, _609, mad(_607, _607, _691));
    precise float _694 = 4.0f * _693;
    float _697 = (_693 == 0.0f) ? 0.0f : _694;
    uint _708 = asuint(asfloat(table_lists.Load((min((((_107 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _710 = (_708 >> 31u) != 0u;
    uint _713 = _710 ? (_708 << 4u) : 0u;
    uint _714 = min((_710 ? HEAP_VIEW_SLOT : _708), NULL_SLOT);
    uint _720 = min((_713 + 192u), 2147483584u) >> 2u;
    float3 _731 = asfloat(larp_raw_load3(_714, _720));
    float _732 = _731.x;
    float _733 = _731.y;
    float _734 = _731.z;
    uint _744 = asuint(asfloat(table_lists.Load((min((((_108 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _746 = (_744 >> 31u) != 0u;
    uint _749 = min((_746 ? HEAP_VIEW_SLOT : _744), NULL_SLOT);
    uint _760 = _746 ? (_744 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_744, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
    uint _761 = 600u + _760;
    float _769 = asfloat(heap_bab(_749).Load((min(((_761 < _760) ? 600u : _761), 2147483584u) >> 2u) << 2u));
    uint _770 = 604u + _760;
    float _778 = asfloat(heap_bab(_749).Load((min(((_770 < _760) ? 604u : _770), 2147483584u) >> 2u) << 2u));
    uint _782 = min((_130 + 992u), 2147483584u) >> 2u;
    float3 _792 = asfloat(larp_raw_load3(_131, _782));
    float _793 = _792.x;
    float _795 = _792.z;
    uint _799 = min((_130 + 2320u), 2147483584u) >> 2u;
    float4 _811 = asfloat(uint4(_800, heap_bab(_131).Load((_799 + 1u) << 2u), heap_bab(_131).Load((_799 + 2u) << 2u), heap_bab(_131).Load((_799 + 3u) << 2u)));
    uint _813 = asuint(_811.y);
    float _814 = _811.z;
    float _815 = _811.w;
    precise float _816 = 0.0f - _732;
    precise float _818 = (-0.0f) - _733;
    precise float _820 = _818 - _778;
    precise float _821 = (-0.0f) - _732;
    precise float _822 = _821 - _769;
    precise float _823 = (-0.0f) - _734;
    precise float _824 = _814 + _823;
    precise float _825 = _792.y + _814;
    uint _826 = WaveReadLaneFirst(asuint(_816));
    precise float _827 = _820 * _820;
    precise float _828 = _822 * _822;
    precise float _829 = _824 * _824;
    precise float _830 = _820 * _608;
    bool _832 = _608 == 0.0f;
    precise float _835 = _825 * _825;
    precise float _836 = 0.0f - _733;
    precise float _837 = _827 + _828;
    precise float _838 = 0.0f - _734;
    precise float _840 = _829 + _837;
    precise float _842 = mad(_824, _609, mad(_822, _607, ((_820 == 0.0f) || _832) ? 0.0f : _830)) * 2.0f;
    precise float _843 = _840 - _835;
    precise float _844 = _843 * _697;
    bool _846 = _697 == 0.0f;
    precise float _849 = (-0.0f) - (((_843 == 0.0f) || _846) ? 0.0f : _844);
    float _850 = mad(_842, _842, _849);
    bool _852 = !(0.0f == _693);
    bool _853 = (0.0f > _850) ? false : _852;
    float _856 = _853 ? sqrt(_850) : (-1.0f);
    precise float _857 = _693 + _693;
    precise float _859 = 1.0f / (_853 ? _857 : (-1.0f));
    float _860 = _853 ? _859 : _850;
    precise float _861 = (-0.0f) - _842;
    precise float _862 = _861 - _856;
    float _863 = _853 ? _862 : _820;
    precise float _864 = _856 - _842;
    float _865 = _853 ? _864 : (-1.0f);
    precise float _866 = _863 * _860;
    bool _868 = _860 == 0.0f;
    float _871 = _853 ? (((_863 == 0.0f) || _868) ? 0.0f : _866) : (-1.0f);
    uint _872 = asuint(_871);
    precise float _873 = _865 * _860;
    float _877 = _853 ? (((_865 == 0.0f) || _868) ? 0.0f : _873) : (-1.0f);
    uint _878 = asuint(_877);
    precise float _879 = 0.001000000047497451305389404296875f * _838;
    float _883 = asfloat(_826);
    precise float _884 = 0.001000000047497451305389404296875f * _883;
    precise float _887 = 0.001000000047497451305389404296875f * _836;
    uint _899 = asuint(asfloat(table_lists.Load((min((((_108 + 3168u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _901 = (_899 >> 31u) != 0u;
    uint _904 = _901 ? (_899 << 4u) : 0u;
    uint _905 = min((_901 ? HEAP_VIEW_SLOT : _899), NULL_SLOT);
    uint _910 = min((_904 + 32u), 2147483584u) >> 2u;
    float4 _923 = asfloat(larp_raw_load4(_905, _910));
    float _924 = _923.x;
    precise float _928 = ((_838 == 0.0f) ? 0.0f : _879) - _923.w;
    precise float _929 = ((_883 == 0.0f) ? 0.0f : _884) - _923.y;
    precise float _930 = ((_836 == 0.0f) ? 0.0f : _887) - _923.z;
    precise float _931 = _924 + _928;
    precise float _932 = _929 * _929;
    precise float _933 = _930 * _930;
    precise float _934 = _930 * _608;
    precise float _938 = _931 * _931;
    precise float _939 = _933 + _932;
    precise float _940 = _924 * _924;
    precise float _942 = _938 + _939;
    precise float _944 = mad(_931, _609, mad(_929, _607, ((_930 == 0.0f) || _832) ? 0.0f : _934)) * 2.0f;
    precise float _945 = _942 - _940;
    precise float _946 = _945 * _697;
    precise float _950 = (-0.0f) - (((_945 == 0.0f) || _846) ? 0.0f : _946);
    float _951 = mad(_944, _944, _950);
    bool _953 = (0.0f > _951) ? false : _852;
    float _955 = _953 ? sqrt(_951) : (-1000.0f);
    precise float _958 = 1.0f / (_953 ? _857 : (-1000.0f));
    float _959 = _953 ? _958 : (-1000.0f);
    precise float _960 = (-0.0f) - _944;
    precise float _961 = _960 - _955;
    float _962 = _953 ? _961 : _951;
    precise float _963 = _955 - _944;
    float _964 = _953 ? _963 : (-1000.0f);
    precise float _965 = _964 * _959;
    bool _967 = _959 == 0.0f;
    precise float _971 = _962 * _959;
    precise float _976 = 1000.0f * (_953 ? (((_964 == 0.0f) || _967) ? 0.0f : _965) : (-1000.0f));
    float _978 = _953 ? _976 : (-1000.0f);
    uint _979 = asuint(_978);
    precise float _980 = 1000.0f * (_953 ? (((_962 == 0.0f) || _967) ? 0.0f : _971) : _944);
    float _981 = _953 ? _980 : (-1000.0f);
    uint _982 = asuint(_981);
    bool _986 = (0.0f < _978) ? (!(0.0f < _981)) : true;
    uint _1016;
    uint _1017;
    if (_986)
    {
        _1016 = _979;
        _1017 = _982;
    }
    else
    {
        uint _988 = 56u + _211;
        bool _997 = asfloat(heap_bab(_198).Load((min(((_988 < _211) ? 56u : _988), 2147483584u) >> 2u) << 2u)) < _419;
        uint _999 = _420 | _982;
        float _1003 = ((_999 & 2147483647u) == 0u) ? asfloat(_999) : min(_419, _981);
        uint _1006 = asuint(_1003) | _979;
        _1016 = asuint(_997 ? (((_1006 & 2147483647u) == 0u) ? asfloat(_1006) : min(_1003, _978)) : _978);
        _1017 = (!_997) ? 1u : (_997 ? 0u : _982);
    }
    bool _1019 = 0u != (_986 ? 1u : _1017);
    float _1028 = _1019 ? ((((_872 | _878) & 2147483647u) == 0u) ? asfloat(_872 & _878) : max(_871, _877)) : asfloat(_1016);
    uint _1029 = asuint(_1028);
    uint _1033 = _420 | _1029;
    uint _1043 = _1019 ? (((0.0f < _871) ? _1019 : ((0.0f < _877) && _1019)) ? asuint(_1019 ? (((_1033 & 2147483647u) == 0u) ? asfloat(_1033) : min(_419, _1028)) : _877) : 0u) : _1029;
    uint _1072 = asuint(asfloat(table_lists.Load((min((((_108 + 3200u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _1074 = (_1072 >> 31u) != 0u;
    uint _1077 = _1074 ? (_1072 << 4u) : 0u;
    uint _1078 = min((_1074 ? HEAP_VIEW_SLOT : _1072), NULL_SLOT);
    uint _1082 = min(_1077, 2147483584u) >> 2u;
    float4 _1090 = asfloat(uint4(_800, _800, heap_bab(_1078).Load((_1082 + 2u) << 2u), heap_bab(_1078).Load((_1082 + 3u) << 2u)));
    float _1091 = _1090.z;
    float _1092 = _1090.w;
    uint _1103 = min((_130 + 2048u), 2147483584u) >> 2u;
    float4 _1114 = asfloat(uint4(_800, heap_bab(_131).Load((_1103 + 1u) << 2u), heap_bab(_131).Load((_1103 + 2u) << 2u), heap_bab(_131).Load((_1103 + 3u) << 2u)));
    float _1115 = _1114.y;
    float _1116 = _1114.z;
    float _1118 = _1114.w;
    precise float _1119 = _1091 * _535;
    bool _1121 = _535 == 0.0f;
    precise float _1124 = _1092 * _518;
    bool _1126 = _518 == 0.0f;
    uint _1131 = asuint(_1116) | _1043;
    float _1135 = ((_1131 & 2147483647u) == 0u) ? asfloat(_1131) : min(_1116, asfloat(_1043));
    uint _1136 = asuint(_1135);
    uint _1137 = uint(((_1091 == 0.0f) || _1121) ? 0.0f : _1119);
    uint _1138 = uint(((_1092 == 0.0f) || _1126) ? 0.0f : _1124);
    float4 _1152 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2(_1137, _1138), 0u));
    float _1154 = _1152.x;
    uint _1155 = WaveReadLaneFirst(uint(int(asfloat(heap_bab(_131).Load((min((_130 + 1200u), 2147483584u) >> 2u) << 2u)))));
    uint _1167 = ((uint((uint64_t(_1155) | (uint64_t(uint(int(_1155) >> int(31u))) << 32ull)) << 2ull) + 19796u) - 19796u) >> 2u;
    float _1176 = float(int(_78[(_1167 > 74u) ? 74u : _1167]));
    uint _1179 = (_168 >> 9u) & 1u;
    precise float _1181 = 0.25f * _1176;
    precise float _1185 = ((_1176 == 0.0f) ? 0.0f : _1181) + heap_tex2darr(min(asuint(asfloat(table_lists.Load((min((((_108 + 2400u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int4(uint3(63u & _485, 63u & _472, 0u), 0u)).x;
    float _1186 = frac(_1185);
    float _1188 = (_1186 >= 1.0f) ? 0.999999940395355224609375f : _1186;
    uint _1209;
    uint _1210;
    if ((_168 & 512u) == 0u)
    {
        _1209 = 4294967295u;
        _1210 = _1179;
    }
    else
    {
        uint _1205 = asuint(heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2(_400, _399), 0u)).x);
        _1209 = _1205;
        _1210 = _1179 & uint(4294967295u != _1205);
    }
    float _1211 = asfloat(_690);
    bool _1212 = _1211 <= _1135;
    uint _1216 = min((_130 + 1040u), 2147483584u) >> 2u;
    float4 _1224 = asfloat(uint4(_800, _800, heap_bab(_131).Load((_1216 + 2u) << 2u), heap_bab(_131).Load((_1216 + 3u) << 2u)));
    float _1225 = _1224.z;
    float _1226 = _1224.w;
    bool _1227 = _1225 < 1.0f;
    uint _10356;
    uint _10357;
    uint _10358;
    uint _10359;
    uint _10360;
    uint _10361;
    uint _10362;
    uint _10363;
    uint _10364;
    uint _10365;
    uint _10366;
    uint _10367;
    uint _10368;
    uint _10369;
    uint _10370;
    uint _10371;
    uint _10372;
    uint _10373;
    uint _10374;
    uint _10375;
    uint _10376;
    uint _10377;
    uint _10378;
    uint _10379;
    uint _10380;
    bool _11608;
    if (_1227 ? (!_1212) : true)
    {
        _10356 = 0u;
        _10357 = 0u;
        _10358 = 0u;
        _10359 = 0u;
        _10360 = 0u;
        _10361 = 0u;
        _10362 = 0u;
        _10363 = 0u;
        _10364 = 0u;
        _10365 = 0u;
        _10366 = _690;
        _10367 = 0u;
        _10368 = 0u;
        _10369 = 0u;
        _10370 = 0u;
        _10371 = 1065353216u;
        _10372 = 1065353216u;
        _10373 = 1065353216u;
        _10374 = 0u;
        _10375 = 1065353216u;
        _10376 = 1065353216u;
        _10377 = 1065353216u;
        _10378 = _690;
        _10379 = 0u;
        _10380 = 0u;
        _11608 = true;
    }
    else
    {
        float _1230 = rsqrt(_693);
        precise float _1231 = _1230 * _608;
        bool _1232 = _1230 == 0.0f;
        float _1234 = (_1232 || _832) ? 0.0f : _1231;
        precise float _1235 = _1230 * _607;
        float _1238 = (_1232 || (_607 == 0.0f)) ? 0.0f : _1235;
        precise float _1239 = _1230 * _609;
        float _1242 = (_1232 || (_609 == 0.0f)) ? 0.0f : _1239;
        uint _1246 = min((_130 + 1168u), 2147483584u) >> 2u;
        float3 _1256 = asfloat(larp_raw_load3(_131, _1246));
        float _1257 = _1256.x;
        float _1258 = _1256.y;
        float _1259 = _1256.z;
        uint _1263 = min((_130 + 2016u), 2147483584u) >> 2u;
        float4 _1276 = asfloat(larp_raw_load4(_131, _1263));
        float _1277 = _1276.x;
        float _1278 = _1276.y;
        float _1279 = _1276.z;
        float _1280 = _1276.w;
        float4 _1294 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_108 + 1728u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2(_1137, _1138), 0u));
        float _1296 = _1294.y;
        uint _1301 = min((_130 + 2560u), 2147483584u) >> 2u;
        float4 _1314 = asfloat(larp_raw_load4(_131, _1301));
        float _1315 = _1314.x;
        float _1316 = _1314.y;
        float _1317 = _1314.z;
        float _1318 = _1314.w;
        uint _1322 = min((_130 + 1136u), 2147483584u) >> 2u;
        float2 _1329 = asfloat(larp_raw_load2(_131, _1322));
        uint _1337 = min((_130 + 2848u), 2147483584u) >> 2u;
        float2 _1344 = asfloat(larp_raw_load2(_131, _1337));
        float _1345 = _1344.x;
        float _1346 = _1344.y;
        uint _1350 = min((_130 + 2448u), 2147483584u) >> 2u;
        float3 _1360 = asfloat(larp_raw_load3(_131, _1350));
        float _1361 = _1360.x;
        float _1362 = _1360.y;
        float _1363 = _1360.z;
        float4 _1372 = asfloat(uint4(_800, _800, _800, heap_bab(_905).Load(((min((_904 + 96u), 2147483584u) >> 2u) + 3u) << 2u)));
        float _1373 = _1372.w;
        precise float _1374 = _1258 * _1234;
        bool _1375 = _1258 == 0.0f;
        bool _1376 = _1234 == 0.0f;
        precise float _1379 = 3.9102900028228759765625f + _1280;
        precise float _1381 = (-1.6715400218963623046875f) + _1280;
        precise float _1383 = 5.528250217437744140625f + _1280;
        precise float _1385 = (-0.641583025455474853515625f) + _1280;
        precise float _1388 = 1.0f / _1379;
        precise float _1389 = _1315 * _1315;
        float _1390 = mad(_1259, _1242, mad(_1257, _1238, (_1375 || _1376) ? 0.0f : _1374));
        precise float _1392 = 1.0f / _1381;
        precise float _1393 = _1373 * _1373;
        precise float _1394 = 1.0f - _1389;
        precise float _1395 = 1.0f + _1389;
        float _1396 = min(_1390, -1.0f);
        float _1404 = ((asuint(_1390) & 2147483647u) > 2139095040u) ? min(_1396, 1.0f) : max(_1396, min(max(_1390, -1.0f), 1.0f));
        precise float _1405 = 3.183724880218505859375f * _1388;
        precise float _1409 = 1.0f / _1383;
        precise float _1410 = 2.0f + _1393;
        precise float _1411 = 1.0f - _1393;
        float _1412 = abs(_1404);
        precise float _1416 = 1.0f - _1412;
        precise float _1419 = (-0.618820965290069580078125f) - ((_1388 == 0.0f) ? 0.0f : _1405);
        float _1423 = sqrt(_1416);
        precise float _1424 = (-0.1429086029529571533203125f) * _1392;
        bool _1428 = _1227 && _1212;
        bool _1429 = (0.0f < _1404) && _1428;
        precise float _1433 = 11.96409702301025390625f * _1409;
        float _1437 = mad(_1412, mad(_1412, mad(_1412, -0.0187292993068695068359375f, 0.074261002242565155029296875f), -0.212114393711090087890625f), 1.570728778839111328125f);
        float _1439 = exp2(_1419);
        precise float _1440 = _1404 + _1404;
        precise float _1441 = 0.119366206228733062744140625f * _1411;
        float _1444 = (_1411 == 0.0f) ? 0.0f : _1441;
        precise float _1445 = 5.229610919952392578125f - ((_1409 == 0.0f) ? 0.0f : _1433);
        precise float _1447 = 1.0f + _1393;
        precise float _1448 = _1423 * _1437;
        uint _1449 = asuint(_1448);
        precise float _1450 = (-0.0f) - _1423;
        uint _1453 = asuint(mad(_1450, _1437, 3.1415927410125732421875f));
        float _1454 = exp2((_1392 == 0.0f) ? 0.0f : _1424);
        precise float _1455 = (-0.0f) - _1440;
        precise float _1458 = _1439 * _1439;
        precise float _1461 = 1.0f / _1385;
        uint _1464 = min((_1077 + 16u), 2147483584u) >> 2u;
        float2 _1471 = asfloat(larp_raw_load2(_1078, _1464));
        float _1472 = _1471.x;
        float _1473 = _1471.y;
        precise float _1475 = 1.0f + _1458;
        float _1476 = asfloat(((!(_1412 >= 0.0f)) && _1428) ? _1453 : _1449);
        precise float _1477 = 2.86478900909423828125f * _1476;
        precise float _1482 = _1454 * _1454;
        precise float _1483 = 1.0f / _1410;
        float _1484 = mad(_1404, _1404, 1.0f);
        uint _1496 = min(asuint(asfloat(table_lists.Load((min((((_108 + 1088u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        float4 _1502 = heap_tex2d(_1496).SampleLevel(samp0, float2(asfloat(_1429 ? 1054867456u : 1058013184u), clamp((_1476 == 0.0f) ? 0.0f : _1477, 0.0f, 1.0f)), 0.0f);
        float _1504 = _1502.x;
        float _1505 = _1502.y;
        float _1506 = _1502.z;
        precise float _1507 = 1.0f + _1482;
        precise float _1508 = 0.86429691314697265625f * _1461;
        float _1512 = log2(mad(_1315, _1455, _1395));
        precise float _1513 = 0.0596831031143665313720703125f * _1484;
        bool _1515 = _1484 == 0.0f;
        float _1516 = _1515 ? 0.0f : _1513;
        precise float _1519 = _1444 * _1483;
        float _1523 = ((_1444 == 0.0f) || (_1483 == 0.0f)) ? 0.0f : _1519;
        float _1524 = log2(mad(_1455, _1439, _1475));
        precise float _1525 = _1458 + _1458;
        precise float _1526 = (-0.96067333221435546875f) - ((_1461 == 0.0f) ? 0.0f : _1508);
        precise float _1528 = _1404 * _1404;
        precise float _1529 = _1523 * _1484;
        float _1532 = ((_1523 == 0.0f) || _1515) ? 0.0f : _1529;
        float _1533 = exp2(_1445);
        precise float _1534 = 1.5f * _1512;
        precise float _1538 = 1.0f + _1525;
        precise float _1539 = 1.0f - _1458;
        float _1541 = log2(mad(_1455, _1454, _1507));
        precise float _1542 = 1.5f * _1524;
        precise float _1545 = 0.079577468335628509521484375f * _1539;
        float _1548 = (_1539 == 0.0f) ? 0.0f : _1545;
        precise float _1552 = 0.3333333432674407958984375f * _1533;
        float _1555 = (_1533 == 0.0f) ? 0.0f : _1552;
        float _1556 = mad(_1528, _1533, 1.0f);
        precise float _1558 = (-0.52359879016876220703125f) + asfloat(((!((-0.0f) >= _1404)) && _1428) ? _1453 : _1449);
        float _1560 = log2(mad(_1373, _1455, _1447));
        precise float _1561 = _1538 * _1555;
        precise float _1566 = 1.5f * _1541;
        precise float _1570 = 1.0f - _1482;
        precise float _1571 = 1.0f + (((_1538 == 0.0f) || (_1555 == 0.0f)) ? 0.0f : _1561);
        precise float _1573 = 1.5f * _1560;
        precise float _1576 = 0.079577468335628509521484375f * _1570;
        float _1578 = (_1570 == 0.0f) ? 0.0f : _1576;
        precise float _1580 = 1.0f / exp2((_1512 == 0.0f) ? 0.0f : _1534);
        precise float _1581 = 1.0f / exp2((_1524 == 0.0f) ? 0.0f : _1542);
        precise float _1583 = _1394 * _1580;
        float _1587 = ((_1394 == 0.0f) || (_1580 == 0.0f)) ? 0.0f : _1583;
        precise float _1588 = 1.0f / exp2((_1541 == 0.0f) ? 0.0f : _1566);
        precise float _1589 = 1.0f / _1571;
        precise float _1590 = _1548 * _1581;
        float _1594 = ((_1548 == 0.0f) || (_1581 == 0.0f)) ? 0.0f : _1590;
        precise float _1595 = 1.0f / exp2((_1560 == 0.0f) ? 0.0f : _1573);
        precise float _1596 = _1594 * _1556;
        precise float _1601 = _1578 * _1588;
        float _1605 = ((_1578 == 0.0f) || (_1588 == 0.0f)) ? 0.0f : _1601;
        precise float _1606 = 0.079577468335628509521484375f * _1587;
        float _1608 = (_1587 == 0.0f) ? 0.0f : _1606;
        precise float _1609 = (-0.0f) - _1605;
        precise float _1611 = _1316 * _1608;
        float _1615 = ((_1316 == 0.0f) || (_1608 == 0.0f)) ? 0.0f : _1611;
        precise float _1616 = 1.90985929965972900390625f * _1558;
        float _1620 = clamp((_1558 == 0.0f) ? 0.0f : _1616, 0.0f, 1.0f);
        float _1621 = mad(exp2(_1526), mad(((_1594 == 0.0f) || (_1556 == 0.0f)) ? 0.0f : _1596, _1589, _1609), _1605);
        float _1622 = min(_1296, _247);
        precise float _1636 = (((((asuint(_1296) & 2147483647u) > 2139095040u) || ((asuint(_247) & 2147483647u) > 2139095040u)) || ((asuint(_1473) & 2147483647u) > 2139095040u)) ? min(_1622, _1473) : max(_1622, min(max(_1296, _247), _1473))) - _1472;
        precise float _1637 = _1532 * _1595;
        float _1641 = ((_1532 == 0.0f) || (_1595 == 0.0f)) ? 0.0f : _1637;
        precise float _1642 = 1.0f / _1636;
        float _1643 = asfloat(_1429 ? asuint(_1329.x) : asuint(_1329.y));
        precise float _1644 = _1643 * _1504;
        bool _1645 = _1643 == 0.0f;
        float _1648 = (_1645 || (_1504 == 0.0f)) ? 0.0f : _1644;
        precise float _1649 = _1643 * _1505;
        float _1652 = (_1645 || (_1505 == 0.0f)) ? 0.0f : _1649;
        precise float _1653 = _1643 * _1506;
        float _1656 = (_1645 || (_1506 == 0.0f)) ? 0.0f : _1653;
        uint _1660;
        uint _1662;
        uint _1664;
        uint _1666;
        uint _1668;
        uint _1670;
        uint _1672;
        uint _1674;
        uint _1676;
        uint _1678;
        uint _1680;
        uint _1682;
        uint _1684;
        uint _1686;
        uint _1697;
        uint _1699;
        uint _1701;
        uint _1715;
        uint _1688;
        uint _1690;
        uint _1692;
        uint _1694;
        uint _1704;
        uint _1706;
        uint _1708;
        uint _1710;
        uint _1712;
        uint _1717;
        bool _11610;
        uint _11630;
        uint _11632;
        uint _11634;
        uint _11636;
        uint _11638;
        uint _11640;
        uint _11642;
        uint _11644;
        uint _11646;
        uint _11648;
        uint _11650;
        uint _11652;
        uint _11654;
        uint _11656;
        uint _11658;
        uint _11660;
        uint _11662;
        uint _11664;
        uint _11666;
        uint _11668;
        uint _11670;
        uint _11672;
        uint _11674;
        uint _1657 = 0u;
        uint _1659 = 0u;
        uint _1661 = 0u;
        uint _1663 = 0u;
        uint _1665 = 0u;
        uint _1667 = 0u;
        uint _1669 = 0u;
        uint _1671 = _690;
        uint _1673 = 0u;
        uint _1675 = 0u;
        uint _1677 = 0u;
        uint _1679 = 0u;
        uint _1681 = 0u;
        uint _1683 = 0u;
        uint _1685 = _690;
        uint _1687 = 0u;
        uint _1689 = 0u;
        uint _1691 = 0u;
        uint _1693 = 0u;
        uint _1695 = 1065353216u;
        uint _1698 = 1065353216u;
        uint _1700 = 1065353216u;
        uint _1702 = 0u;
        uint _1703 = 0u;
        uint _1705 = 1065353216u;
        uint _1707 = 1065353216u;
        uint _1709 = 1065353216u;
        uint _1711 = _813;
        uint _1713 = 1036831949u;
        uint _1716 = 0u;
        float _1718;
        float _1739;
        uint _1740;
        float _1741;
        float _1748;
        float _1749;
        float _1750;
        float _1751;
        bool _1753;
        float _1754;
        uint _1755;
        bool _1757;
        float _1758;
        uint _1759;
        float _1761;
        uint _1762;
        float _1770;
        float _1772;
        bool _1777;
        float _1780;
        bool _1781;
        for (;;)
        {
            _1718 = asfloat(_1671);
            precise float _1719 = _1135 - _1718;
            uint _1720 = asuint(_1719);
            precise float _1721 = asfloat(march_k[0]);
            float _1731 = (((1008981770u | _1720) & 2147483647u) == 0u) ? asfloat(1008981770u & _1720) : max(0.00999999977648258209228515625f, _1719);
            uint _1735 = _1713 | asuint(_1731);
            _1739 = ((_1735 & 2147483647u) == 0u) ? asfloat(_1735) : min(asfloat(_1713), _1731);
            _1740 = asuint(_1739);
            _1741 = mad(_1739, _1188, _1718);
            uint _1744 = asuint(_1741) | _1136;
            _1748 = ((_1744 & 2147483647u) == 0u) ? asfloat(_1744) : min(_1741, _1135);
            _1749 = mad(_1748, _608, _836);
            _1750 = mad(_1748, _607, _883);
            _1751 = mad(_1748, _609, _838);
            precise float _1752 = 0.001000000047497451305389404296875f * _1749;
            _1753 = _1749 == 0.0f;
            _1754 = _1753 ? 0.0f : _1752;
            _1755 = asuint(_1754);
            precise float _1756 = 0.001000000047497451305389404296875f * _1750;
            _1757 = _1750 == 0.0f;
            _1758 = _1757 ? 0.0f : _1756;
            _1759 = asuint(_1758);
            precise float _1760 = _814 + _1751;
            _1761 = mad(0.001000000047497451305389404296875f, _1751, _924);
            _1762 = asuint(_1761);
            precise float _1763 = _1749 - _778;
            precise float _1764 = _1750 - _769;
            precise float _1765 = _1763 * _1763;
            precise float _1767 = _1754 * _1754;
            _1770 = sqrt(mad(_1760, _1760, mad(_1764, _1764, _1765)));
            _1772 = sqrt(mad(_1761, _1761, mad(_1758, _1758, _1767)));
            precise float _1773 = _1770 - _814;
            precise float _1774 = _1773 - _793;
            precise float _1775 = _1774 * _795;
            _1777 = _795 == 0.0f;
            _1780 = clamp(((_1774 == 0.0f) || _1777) ? 0.0f : _1775, 0.0f, 1.0f);
            _1781 = _1721 >= _1772;
            uint _1835;
            uint _1836;
            uint _1837;
            if (_1781)
            {
                precise float _1782 = _1772 - _924;
                precise float _1784 = 1.0f / _1772;
                precise float _1785 = _1754 * _1784;
                bool _1787 = _1784 == 0.0f;
                float _1789 = ((_1754 == 0.0f) || _1787) ? 0.0f : _1785;
                precise float _1797 = asfloat(march_k[1]);
                float _1799 = min(_1782, 0.0500000007450580596923828125f);
                precise float _1810 = _1758 * _1784;
                float _1813 = ((_1758 == 0.0f) || _1787) ? 0.0f : _1810;
                precise float _1814 = _1761 * _1784;
                float _1817 = ((_1761 == 0.0f) || _1787) ? 0.0f : _1814;
                precise float _1818 = _924 + ((((asuint(_1782) & 2147483647u) > 2139095040u) || ((asuint(_1797) & 2147483647u) > 2139095040u)) ? min(_1799, _1797) : max(_1799, min(max(_1782, 0.0500000007450580596923828125f), _1797)));
                precise float _1819 = _1818 * _1813;
                bool _1820 = _1818 == 0.0f;
                precise float _1825 = _1818 * _1789;
                precise float _1830 = _1818 * _1817;
                _1835 = asuint((_1820 || (_1817 == 0.0f)) ? 0.0f : _1830);
                _1836 = asuint((_1820 || (_1813 == 0.0f)) ? 0.0f : _1819);
                _1837 = asuint((_1820 || (_1789 == 0.0f)) ? 0.0f : _1825);
            }
            else
            {
                _1835 = _1762;
                _1836 = _1759;
                _1837 = _1755;
            }
            precise float _1838 = _1118 * _1748;
            bool _1840 = _1748 == 0.0f;
            float _1843 = sqrt(((_1118 == 0.0f) || _1840) ? 0.0f : _1838);
            float _1844 = asfloat(_1837);
            precise float _1845 = _1258 * _1844;
            float _1849 = asfloat(_1836);
            float4 _1868 = heap_tex3d(march_k[507]).SampleLevel(samp1, float3(_535, _518, _1843), 0.0f);
            float _1870 = _1868.x;
            float _1871 = _1868.y;
            float _1872 = _1868.z;
            float4 _1887 = heap_tex3d(march_k[508]).SampleLevel(samp1, float3(_535, _518, _1843), 0.0f);
            float _1889 = _1887.x;
            float _1890 = _1887.y;
            float _1891 = _1887.z;
            float _1892 = asfloat(_1835);
            float _1893 = mad(_1259, _1892, mad(_1257, _1849, (_1375 || (_1844 == 0.0f)) ? 0.0f : _1845));
            float4 _1907 = heap_tex3d(march_k[509]).SampleLevel(samp1, float3(_535, _518, _1843), 0.0f);
            float _1909 = _1907.x;
            float _1910 = _1907.y;
            float _1911 = _1907.z;
            float4 _1926 = heap_tex3d(march_k[510]).SampleLevel(samp1, float3(_535, _518, _1843), 0.0f);
            float _1928 = _1926.x;
            float _1929 = _1926.y;
            float _1930 = _1926.z;
            float4 _1945 = heap_tex3d(march_k[511]).SampleLevel(samp1, float3(_535, _518, _1843), 0.0f);
            precise float _1950 = (-0.0f) - _1893;
            float _1951 = mad(_1950, _1258, _1844);
            float _1952 = mad(_1950, _1257, _1849);
            float _1953 = mad(_1950, _1259, _1892);
            precise float _1955 = _1951 * _1951;
            precise float _1958 = asfloat(march_k[2]);
            float _1975 = asfloat(march_k[3]);
            float _1976 = asfloat(march_k[4]);
            float _1987 = asfloat(march_k[5]);
            float3 _2001 = float3(asfloat(march_k[6]), asfloat(march_k[7]), asfloat(march_k[8]));
            float _2002 = asfloat(march_k[9]);
            uint _2006 = (0.0f < _1893) ? 1065353216u : 0u;
            precise float _2007 = _1958 + sqrt(mad(_1953, _1953, mad(_1952, _1952, _1955)));
            float _2008 = clamp(_2007, 0.0f, 1.0f);
            uint _2009 = asuint(_2008);
            float _2017 = (((_2006 | _2009) & 2147483647u) == 0u) ? asfloat(_2006 & _2009) : max(asfloat(_2006), _2008);
            precise float _2018 = _2002 * _1748;
            float _2022 = clamp(((_2002 == 0.0f) || _1840) ? 0.0f : _2018, 0.0f, 1.0f);
            precise float _2023 = _1975 - _2022;
            precise float _2024 = _1976 * _2023;
            float _2028 = ((_1976 == 0.0f) || (_2023 == 0.0f)) ? 0.0f : _2024;
            precise float _2029 = _1870 * _1516;
            bool _2031 = _1516 == 0.0f;
            precise float _2034 = _1871 * _1516;
            precise float _2038 = _1872 * _1516;
            precise float _2042 = _1889 * _1641;
            bool _2044 = _1641 == 0.0f;
            precise float _2047 = _1890 * _1641;
            precise float _2051 = _1891 * _1641;
            bool _2055 = _1975 > _2022;
            precise float _2056 = _2028 + _2022;
            precise float _2058 = _1975 * _2022;
            float _2063 = _2055 ? (((_1975 == 0.0f) || (_2022 == 0.0f)) ? 0.0f : _2058) : _2022;
            precise float _2064 = 1.0f / (_2055 ? _2056 : _2028);
            float _2065 = _2055 ? _2064 : _2028;
            precise float _2066 = _2063 * _2065;
            float _2071 = _2055 ? (((_2063 == 0.0f) || (_2065 == 0.0f)) ? 0.0f : _2066) : _2022;
            bool _2072 = !_2055;
            precise float _2073 = 1.00000095367431640625f - _2071;
            precise float _2077 = asfloat(march_k[10]);
            float _2078 = _2072 ? _2077 : _1889;
            precise float _2079 = (-1.0f) + _2071;
            float _2080 = _2072 ? _2079 : _2071;
            precise float _2081 = (_2072 ? _2073 : asfloat(_1716)) - _2065;
            precise float _2083 = _2078 * _2080;
            precise float _2089 = 1.0f / (_2072 ? _2081 : _2065);
            float _2092 = _2072 ? mad(_2072 ? (((_2078 == 0.0f) || (_2080 == 0.0f)) ? 0.0f : _2083) : _2071, _2072 ? _2089 : _2065, 1.0f) : _2071;
            precise float _2094 = (((_1889 == 0.0f) || _2044) ? 0.0f : _2042) + (((_1870 == 0.0f) || _2031) ? 0.0f : _2029);
            precise float _2095 = (((_1891 == 0.0f) || _2044) ? 0.0f : _2051) + (((_1872 == 0.0f) || _2031) ? 0.0f : _2038);
            precise float _2096 = (((_1890 == 0.0f) || _2044) ? 0.0f : _2047) + (((_1871 == 0.0f) || _2031) ? 0.0f : _2034);
            precise float _2102 = asfloat(march_k[11]);
            float _2105 = mad(_2094, _2017, _1945.x);
            float _2106 = mad(_2096, _2017, _1945.y);
            float _2107 = mad(_2095, _2017, _1945.z);
            float _2108 = mad(_2102, clamp(((asuint(_2092) & 2147483647u) == 0u) ? _2092 : max(_2092, _2092), 0.0f, 1.0f), 1.0f);
            precise float _2111 = 9.9999997473787516355514526367188e-05f * _2108;
            float _2114 = (_2108 == 0.0f) ? 0.0f : _2111;
            float _2133 = asfloat(march_k[12]);
            float _2134 = asfloat(march_k[13]);
            float _2135 = asfloat(march_k[14]);
            float _2136 = asfloat(march_k[15]);
            float2 _2147 = float2(asfloat(march_k[16]), asfloat(march_k[17]));
            float _2148 = asfloat(march_k[18]);
            precise float _2150 = asfloat(march_k[19]);
            precise float _2151 = _2133 * _2105;
            float _2155 = ((_2133 == 0.0f) || (_2105 == 0.0f)) ? 0.0f : _2151;
            precise float _2156 = _2134 * _2106;
            float _2160 = ((_2134 == 0.0f) || (_2106 == 0.0f)) ? 0.0f : _2156;
            precise float _2161 = _2135 * _2107;
            float _2165 = ((_2135 == 0.0f) || (_2107 == 0.0f)) ? 0.0f : _2161;
            float _2166 = mad(_2150, clamp(mad(_1770, _2001.y, _2001.z), 0.0f, 1.0f), _1987);
            precise float _2167 = _2114 * _2166;
            float _2171 = ((_2114 == 0.0f) || (_2166 == 0.0f)) ? 0.0f : _2167;
            precise float _2172 = _2171 * _1909;
            bool _2173 = _2171 == 0.0f;
            float _2176 = (_2173 || (_1909 == 0.0f)) ? 0.0f : _2172;
            uint _2177 = asuint(_2176);
            precise float _2178 = _2171 * _1910;
            float _2181 = (_2173 || (_1910 == 0.0f)) ? 0.0f : _2178;
            uint _2182 = asuint(_2181);
            precise float _2183 = _2171 * _1911;
            float _2186 = (_2173 || (_1911 == 0.0f)) ? 0.0f : _2183;
            uint _2187 = asuint(_2186);
            precise float _2188 = _2171 * _1928;
            float _2191 = (_2173 || (_1928 == 0.0f)) ? 0.0f : _2188;
            precise float _2193 = _2171 * _1929;
            float _2196 = (_2173 || (_1929 == 0.0f)) ? 0.0f : _2193;
            precise float _2198 = _2171 * _1930;
            float _2201 = (_2173 || (_1930 == 0.0f)) ? 0.0f : _2198;
            precise float _2203 = _2165 * _2171;
            float _2206 = ((_2165 == 0.0f) || _2173) ? 0.0f : _2203;
            float _2213 = (((_2177 | _2182) & 2147483647u) == 0u) ? asfloat(_2177 & _2182) : max(_2176, _2181);
            uint _2215 = asuint(_2213);
            float _2221 = (((_2215 | _2187) & 2147483647u) == 0u) ? asfloat(_2215 & _2187) : max(_2213, _2186);
            precise float _2223 = _2155 * _2171;
            float _2226 = ((_2155 == 0.0f) || _2173) ? 0.0f : _2223;
            precise float _2227 = _2160 * _2171;
            float _2230 = ((_2160 == 0.0f) || _2173) ? 0.0f : _2227;
            precise float _2231 = _2148 * _2221;
            uint _3500;
            uint _3501;
            uint _3502;
            uint _3503;
            uint _3504;
            uint _3505;
            uint _3506;
            uint _3507;
            uint _3508;
            uint _3509;
            uint _3510;
            uint _3511;
            uint _3512;
            uint _3513;
            uint _3514;
            if ((_1345 > _1780) ? (!(0.0f < _1780)) : true)
            {
                _3500 = asuint(_2196);
                _3501 = asuint(_2191);
                _3502 = asuint(_2201);
                _3503 = 0u;
                _3504 = 0u;
                _3505 = 0u;
                _3506 = 0u;
                _3507 = 0u;
                _3508 = 0u;
                _3509 = 0u;
                _3510 = asuint(_2221);
                _3511 = 0u;
                _3512 = 0u;
                _3513 = 0u;
                _3514 = 0u;
            }
            else
            {
                float _2244 = asfloat(march_k[20]);
                float4 _2262 = heap_tex3d(march_k[512]).SampleLevel(samp2, float3(mad(_2244, _1750, 0.5f), mad(_2244, _1749, 0.5f), _1780), 0.0f);
                float _2264 = _2262.x;
                float _2265 = _2262.y;
                float _2266 = _2262.z;
                float _2267 = _2262.w;
                bool _2268 = 0.0f < _2265;
                bool _2269 = 0.0f < _2264;
                bool _2270 = 0.0f < _2266;
                bool _2271 = 0.0f < _2267;
                uint _3333;
                if (_2271 ? false : (_2270 ? false : (_2269 ? false : (!_2268))))
                {
                    _3333 = 0u;
                }
                else
                {
                    precise float _2276 = _733 + _1749;
                    precise float _2277 = _732 + _1750;
                    precise float _2278 = _734 + _1751;
                    precise float _2279 = _2276 * _2276;
                    float3 _2295 = float3(asfloat(march_k[21]), asfloat(march_k[22]), asfloat(march_k[23]));
                    float _2298 = asfloat(march_k[24]);
                    float _2299 = sqrt(mad(_2278, _2278, mad(_2277, _2277, _2279)));
                    precise float _2300 = 32.0f * _1780;
                    float _2304 = clamp((_1780 == 0.0f) ? 0.0f : _2300, 0.0f, 1.0f);
                    precise float _2305 = _2304 * _2264;
                    bool _2306 = _2304 == 0.0f;
                    float _2309 = (_2306 || (_2264 == 0.0f)) ? 0.0f : _2305;
                    precise float _2310 = _2304 * _2265;
                    float _2313 = (_2306 || (_2265 == 0.0f)) ? 0.0f : _2310;
                    precise float _2314 = _2304 * _2266;
                    float _2317 = (_2306 || (_2266 == 0.0f)) ? 0.0f : _2314;
                    precise float _2318 = _2304 * _2267;
                    float _2321 = (_2306 || (_2267 == 0.0f)) ? 0.0f : _2318;
                    float _2323 = clamp(mad(_2299, _2295.x, _2295.y), 0.0f, 1.0f);
                    bool _2324 = 0.0f < _2323;
                    uint _2405;
                    uint _2406;
                    if (_2324 ? false : true)
                    {
                        _2405 = 0u;
                        _2406 = 0u;
                    }
                    else
                    {
                        precise float _2329 = _2317 + _2321;
                        float4 _2345 = heap_tex3d(march_k[513]).SampleLevel(samp3, float3(mad(_2298, _1750, _1277), mad(_2298, _1749, _1278), mad(_2298, _1751, _1279)), 0.0f);
                        precise float _2349 = _2309 + _2313;
                        precise float _2350 = _2349 + _2329;
                        precise float _2351 = 1.0f / _2350;
                        float4 _2368 = float4(asfloat(march_k[25]), asfloat(march_k[26]), asfloat(march_k[27]), asfloat(march_k[28]));
                        float _2370 = asfloat(march_k[29]);
                        precise float _2373 = _2370 * _2313;
                        float _2380 = mad(_2368.z, _2317, mad(_2368.w, _2321, mad(_2368.x, _2309, ((_2370 == 0.0f) || (_2313 == 0.0f)) ? 0.0f : _2373)));
                        precise float _2381 = _2380 * _2351;
                        float _2385 = ((_2380 == 0.0f) || (_2351 == 0.0f)) ? 0.0f : _2381;
                        precise float _2386 = _2385 * _2323;
                        float _2390 = ((_2385 == 0.0f) || (_2323 == 0.0f)) ? 0.0f : _2386;
                        precise float _2391 = (-0.5f) + _2345.x;
                        precise float _2393 = (-0.5f) + _2345.y;
                        precise float _2394 = _2391 * _2390;
                        bool _2396 = _2390 == 0.0f;
                        precise float _2400 = _2393 * _2390;
                        _2405 = asuint(((_2393 == 0.0f) || _2396) ? 0.0f : _2400);
                        _2406 = asuint(((_2391 == 0.0f) || _2396) ? 0.0f : _2394);
                    }
                    bool _2410 = _2324 ? false : (_2271 || (_2270 || (_2269 || _2268)));
                    float _2413 = asfloat(_2410 ? 0u : _2406);
                    precise float _2414 = _2413 + _1751;
                    precise float _2416 = asfloat(_2410 ? 0u : _2405) + _1749;
                    precise float _2417 = _2413 + _1750;
                    float3 _2431 = float3(asfloat(march_k[30]), asfloat(march_k[31]), asfloat(march_k[32]));
                    float3 _2448 = float3(asfloat(march_k[33]), asfloat(march_k[34]), asfloat(march_k[35]));
                    float _2452 = asfloat(march_k[36]);
                    float _2453 = asfloat(march_k[37]);
                    float _2454 = asfloat(march_k[38]);
                    uint _2470 = march_k[39];
                    float4 _2475 = heap_tex3d(_2470).SampleLevel(samp4, float3(mad(_2453, _2417, _2448.x), mad(_2453, _2416, _2448.y), mad(_2453, _2414, _2448.z)), 0.0f);
                    float4 _2479 = heap_tex3d(_2470).SampleLevel(samp4, float3(mad(_2452, _2417, _2431.x), mad(_2452, _2416, _2431.y), mad(_2452, _2414, _2431.z)), 0.0f);
                    uint _2513;
                    uint _2514;
                    if ((_2299 < abs(_1115)) ? false : true)
                    {
                        _2513 = 1056964608u;
                        _2514 = 1056964608u;
                    }
                    else
                    {
                        float3 _2499 = float3(asfloat(march_k[40]), asfloat(march_k[41]), asfloat(march_k[42]));
                        float4 _2507 = heap_tex3d(_2470).SampleLevel(samp4, float3(mad(_2454, _2417, _2499.x), mad(_2454, _2416, _2499.y), mad(_2454, _2414, _2499.z)), 0.0f);
                        _2513 = asuint(_2507.x);
                        _2514 = asuint(_2507.y);
                    }
                    float _2515 = mad(_2479.x, 2.0f, -1.0f);
                    float _2516 = mad(_2475.x, 2.0f, -1.0f);
                    float _2518 = mad(asfloat(_2513), 2.0f, -1.0f);
                    float _2519 = mad(_2479.y, 2.0f, -1.0f);
                    float _2520 = mad(_2475.y, 2.0f, -1.0f);
                    float _2522 = mad(asfloat(_2514), 2.0f, -1.0f);
                    uint _2723;
                    if ((0.0f < _2309) ? false : true)
                    {
                        _2723 = 0u;
                    }
                    else
                    {
                        float4 _2541 = float4(asfloat(march_k[43]), asfloat(march_k[44]), asfloat(march_k[45]), asfloat(march_k[46]));
                        float _2544 = asfloat(march_k[47]);
                        float _2563 = asfloat(march_k[48]);
                        float _2564 = asfloat(march_k[49]);
                        float _2565 = asfloat(march_k[50]);
                        float _2566 = asfloat(march_k[51]);
                        float4 _2601 = float4(asfloat(march_k[52]), asfloat(march_k[53]), asfloat(march_k[54]), asfloat(march_k[55]));
                        float _2602 = asfloat(march_k[56]);
                        float _2622 = asfloat(march_k[57]);
                        float _2623 = asfloat(march_k[58]);
                        float _2624 = asfloat(march_k[59]);
                        float _2625 = asfloat(march_k[60]);
                        float4 _2642 = float4(asfloat(march_k[61]), asfloat(march_k[62]), asfloat(march_k[63]), asfloat(march_k[64]));
                        precise float _2647 = asfloat(march_k[65]);
                        precise float _2648 = _2623 * _2516;
                        precise float _2653 = asfloat(march_k[66]);
                        float _2655 = clamp(mad(_1780, _2601.w, _2601.z), 0.0f, 1.0f);
                        precise float _2656 = asfloat(march_k[67]);
                        precise float _2657 = _2622 * _2515;
                        float _2662 = mad(_2642.y, _2520, ((_2623 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _2648);
                        precise float _2663 = _2624 * _2518;
                        float _2668 = mad(_2653, _2655, _2564);
                        precise float _2669 = asfloat(march_k[68]);
                        precise float _2672 = asfloat(march_k[69]);
                        precise float _2673 = _2662 * _2668;
                        precise float _2679 = asfloat(march_k[70]);
                        precise float _2683 = _2602 * _2309;
                        float _2688 = clamp(((_2602 == 0.0f) || (_2309 == 0.0f)) ? 0.0f : _2683, 0.0f, 1.0f);
                        float _2689 = mad(_2679, _2655, _2566);
                        precise float _2691 = _2689 * _2688;
                        float _2695 = ((_2689 == 0.0f) || (_2688 == 0.0f)) ? 0.0f : _2691;
                        precise float _2696 = mad(_2672, _2309, _2625) + mad(mad(_2642.z, _2522, ((_2624 == 0.0f) || (_2518 == 0.0f)) ? 0.0f : _2663), mad(_2669, _2655, _2565), mad(mad(_2642.x, _2519, ((_2622 == 0.0f) || (_2515 == 0.0f)) ? 0.0f : _2657), mad(_2656, _2655, _2563), ((_2662 == 0.0f) || (_2668 == 0.0f)) ? 0.0f : _2673));
                        precise float _2697 = _2695 * _2696;
                        float _2701 = ((_2695 == 0.0f) || (_2696 == 0.0f)) ? 0.0f : _2697;
                        float _2706 = ((asuint(_2701) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2701);
                        precise float _2707 = _2309 - _2706;
                        float _2711 = mad(_2647, clamp(mad(abs(_2707), _2541.y, _2541.x), 0.0f, 1.0f), _2544);
                        precise float _2712 = _2711 * _2706;
                        float _2716 = ((_2711 == 0.0f) || (_2706 == 0.0f)) ? 0.0f : _2712;
                        _2723 = asuint(((asuint(_2716) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2716));
                    }
                    uint _2927;
                    if ((0.0f < _2313) ? false : true)
                    {
                        _2927 = _2723;
                    }
                    else
                    {
                        float4 _2741 = float4(asfloat(march_k[71]), asfloat(march_k[72]), asfloat(march_k[73]), asfloat(march_k[74]));
                        float _2744 = asfloat(march_k[75]);
                        float _2763 = asfloat(march_k[76]);
                        float _2764 = asfloat(march_k[77]);
                        float _2765 = asfloat(march_k[78]);
                        float _2766 = asfloat(march_k[79]);
                        float4 _2801 = float4(asfloat(march_k[80]), asfloat(march_k[81]), asfloat(march_k[82]), asfloat(march_k[83]));
                        float _2802 = asfloat(march_k[84]);
                        float _2822 = asfloat(march_k[85]);
                        float _2823 = asfloat(march_k[86]);
                        float _2824 = asfloat(march_k[87]);
                        float _2825 = asfloat(march_k[88]);
                        float4 _2842 = float4(asfloat(march_k[89]), asfloat(march_k[90]), asfloat(march_k[91]), asfloat(march_k[92]));
                        precise float _2847 = asfloat(march_k[93]);
                        precise float _2848 = _2823 * _2516;
                        precise float _2853 = asfloat(march_k[94]);
                        float _2855 = clamp(mad(_1780, _2801.w, _2801.z), 0.0f, 1.0f);
                        precise float _2856 = asfloat(march_k[95]);
                        precise float _2857 = _2822 * _2515;
                        float _2862 = mad(_2842.y, _2520, ((_2823 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _2848);
                        precise float _2863 = _2824 * _2518;
                        float _2868 = mad(_2853, _2855, _2764);
                        precise float _2869 = asfloat(march_k[96]);
                        precise float _2872 = asfloat(march_k[97]);
                        precise float _2873 = _2862 * _2868;
                        precise float _2879 = asfloat(march_k[98]);
                        precise float _2883 = _2802 * _2313;
                        float _2888 = clamp(((_2802 == 0.0f) || (_2313 == 0.0f)) ? 0.0f : _2883, 0.0f, 1.0f);
                        float _2889 = mad(_2879, _2855, _2766);
                        precise float _2891 = _2889 * _2888;
                        float _2895 = ((_2889 == 0.0f) || (_2888 == 0.0f)) ? 0.0f : _2891;
                        precise float _2896 = mad(_2872, _2313, _2825) + mad(mad(_2842.z, _2522, ((_2824 == 0.0f) || (_2518 == 0.0f)) ? 0.0f : _2863), mad(_2869, _2855, _2765), mad(mad(_2842.x, _2519, ((_2822 == 0.0f) || (_2515 == 0.0f)) ? 0.0f : _2857), mad(_2856, _2855, _2763), ((_2862 == 0.0f) || (_2868 == 0.0f)) ? 0.0f : _2873));
                        precise float _2897 = _2895 * _2896;
                        float _2901 = ((_2895 == 0.0f) || (_2896 == 0.0f)) ? 0.0f : _2897;
                        float _2906 = ((asuint(_2901) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2901);
                        precise float _2907 = _2313 - _2906;
                        float _2911 = mad(_2847, clamp(mad(abs(_2907), _2741.y, _2741.x), 0.0f, 1.0f), _2744);
                        precise float _2912 = _2911 * _2906;
                        float _2916 = ((_2911 == 0.0f) || (_2906 == 0.0f)) ? 0.0f : _2912;
                        uint _2917 = asuint(_2916);
                        _2927 = asuint((((_2723 | _2917) & 2147483647u) == 0u) ? asfloat(_2723 & _2917) : max(asfloat(_2723), _2916));
                    }
                    uint _3129;
                    if ((0.0f < _2317) ? false : true)
                    {
                        _3129 = _2927;
                    }
                    else
                    {
                        float4 _2945 = float4(asfloat(march_k[99]), asfloat(march_k[100]), asfloat(march_k[101]), asfloat(march_k[102]));
                        float _2948 = asfloat(march_k[103]);
                        float _2966 = asfloat(march_k[104]);
                        float _2967 = asfloat(march_k[105]);
                        float _2968 = asfloat(march_k[106]);
                        float _2969 = asfloat(march_k[107]);
                        float4 _3003 = float4(asfloat(march_k[108]), asfloat(march_k[109]), asfloat(march_k[110]), asfloat(march_k[111]));
                        float _3004 = asfloat(march_k[112]);
                        float _3024 = asfloat(march_k[113]);
                        float _3025 = asfloat(march_k[114]);
                        float _3026 = asfloat(march_k[115]);
                        float _3027 = asfloat(march_k[116]);
                        float4 _3044 = float4(asfloat(march_k[117]), asfloat(march_k[118]), asfloat(march_k[119]), asfloat(march_k[120]));
                        precise float _3049 = asfloat(march_k[121]);
                        precise float _3050 = _3025 * _2516;
                        precise float _3055 = asfloat(march_k[122]);
                        float _3057 = clamp(mad(_1780, _3003.w, _3003.z), 0.0f, 1.0f);
                        precise float _3058 = asfloat(march_k[123]);
                        precise float _3059 = _3024 * _2515;
                        float _3064 = mad(_3044.y, _2520, ((_3025 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _3050);
                        precise float _3065 = _3026 * _2518;
                        float _3070 = mad(_3055, _3057, _2967);
                        precise float _3071 = asfloat(march_k[124]);
                        precise float _3074 = asfloat(march_k[125]);
                        precise float _3075 = _3064 * _3070;
                        precise float _3081 = asfloat(march_k[126]);
                        precise float _3085 = _3004 * _2317;
                        float _3090 = clamp(((_3004 == 0.0f) || (_2317 == 0.0f)) ? 0.0f : _3085, 0.0f, 1.0f);
                        float _3091 = mad(_3081, _3057, _2969);
                        precise float _3093 = _3091 * _3090;
                        float _3097 = ((_3091 == 0.0f) || (_3090 == 0.0f)) ? 0.0f : _3093;
                        precise float _3098 = mad(_3074, _2317, _3027) + mad(mad(_3044.z, _2522, ((_3026 == 0.0f) || (_2518 == 0.0f)) ? 0.0f : _3065), mad(_3071, _3057, _2968), mad(mad(_3044.x, _2519, ((_3024 == 0.0f) || (_2515 == 0.0f)) ? 0.0f : _3059), mad(_3058, _3057, _2966), ((_3064 == 0.0f) || (_3070 == 0.0f)) ? 0.0f : _3075));
                        precise float _3099 = _3097 * _3098;
                        float _3103 = ((_3097 == 0.0f) || (_3098 == 0.0f)) ? 0.0f : _3099;
                        float _3108 = ((asuint(_3103) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3103);
                        precise float _3109 = _2317 - _3108;
                        float _3113 = mad(_3049, clamp(mad(abs(_3109), _2945.y, _2945.x), 0.0f, 1.0f), _2948);
                        precise float _3114 = _3113 * _3108;
                        float _3118 = ((_3113 == 0.0f) || (_3108 == 0.0f)) ? 0.0f : _3114;
                        uint _3119 = asuint(_3118);
                        _3129 = asuint((((_2927 | _3119) & 2147483647u) == 0u) ? asfloat(_2927 & _3119) : max(asfloat(_2927), _3118));
                    }
                    uint _11845;
                    if ((0.0f < _2321) ? false : true)
                    {
                        _11845 = _3129;
                    }
                    else
                    {
                        float4 _3147 = float4(asfloat(march_k[127]), asfloat(march_k[128]), asfloat(march_k[129]), asfloat(march_k[130]));
                        float _3150 = asfloat(march_k[131]);
                        float _3169 = asfloat(march_k[132]);
                        float _3170 = asfloat(march_k[133]);
                        float _3171 = asfloat(march_k[134]);
                        float _3172 = asfloat(march_k[135]);
                        float4 _3207 = float4(asfloat(march_k[136]), asfloat(march_k[137]), asfloat(march_k[138]), asfloat(march_k[139]));
                        float _3208 = asfloat(march_k[140]);
                        float _3228 = asfloat(march_k[141]);
                        float _3229 = asfloat(march_k[142]);
                        float _3230 = asfloat(march_k[143]);
                        float _3231 = asfloat(march_k[144]);
                        float4 _3248 = float4(asfloat(march_k[145]), asfloat(march_k[146]), asfloat(march_k[147]), asfloat(march_k[148]));
                        precise float _3253 = asfloat(march_k[149]);
                        precise float _3254 = _3229 * _2516;
                        precise float _3259 = asfloat(march_k[150]);
                        float _3261 = clamp(mad(_1780, _3207.w, _3207.z), 0.0f, 1.0f);
                        precise float _3262 = asfloat(march_k[151]);
                        precise float _3263 = _3228 * _2515;
                        float _3268 = mad(_3248.y, _2520, ((_3229 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _3254);
                        precise float _3269 = _3230 * _2518;
                        float _3274 = mad(_3259, _3261, _3170);
                        precise float _3275 = asfloat(march_k[152]);
                        precise float _3279 = _3268 * _3274;
                        precise float _3284 = asfloat(march_k[153]);
                        precise float _3285 = asfloat(march_k[154]);
                        precise float _3287 = _3208 * _2321;
                        float _3292 = clamp(((_3208 == 0.0f) || (_2321 == 0.0f)) ? 0.0f : _3287, 0.0f, 1.0f);
                        float _3294 = mad(_3284, _3261, _3172);
                        precise float _3297 = _3294 * _3292;
                        float _3301 = ((_3294 == 0.0f) || (_3292 == 0.0f)) ? 0.0f : _3297;
                        precise float _3302 = mad(_3285, _2321, _3231) + mad(mad(_3248.z, _2522, ((_3230 == 0.0f) || (_2518 == 0.0f)) ? 0.0f : _3269), mad(_3275, _3261, _3171), mad(mad(_3248.x, _2519, ((_3228 == 0.0f) || (_2515 == 0.0f)) ? 0.0f : _3263), mad(_3262, _3261, _3169), ((_3268 == 0.0f) || (_3274 == 0.0f)) ? 0.0f : _3279));
                        precise float _3303 = _3301 * _3302;
                        float _3307 = ((_3301 == 0.0f) || (_3302 == 0.0f)) ? 0.0f : _3303;
                        float _3312 = ((asuint(_3307) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3307);
                        precise float _3313 = _2321 - _3312;
                        float _3317 = mad(_3253, clamp(mad(abs(_3313), _3147.y, _3147.x), 0.0f, 1.0f), _3150);
                        precise float _3318 = _3317 * _3312;
                        float _3322 = ((_3317 == 0.0f) || (_3312 == 0.0f)) ? 0.0f : _3318;
                        uint _3323 = asuint(_3322);
                        _11845 = asuint((((_3129 | _3323) & 2147483647u) == 0u) ? asfloat(_3129 & _3323) : max(asfloat(_3129), _3322));
                    }
                    _3333 = _11845;
                }
                float _3334 = asfloat(_3333);
                float _3339 = clamp(((_3333 & 2147483647u) == 0u) ? _3334 : max(_3334, _3334), 0.0f, 1.0f);
                float _3355 = asfloat(march_k[155]);
                float _3356 = asfloat(march_k[156]);
                float _3357 = asfloat(march_k[157]);
                float _3372 = asfloat(march_k[158]);
                float _3373 = asfloat(march_k[159]);
                float _3374 = asfloat(march_k[160]);
                float _3389 = asfloat(march_k[161]);
                float _3390 = asfloat(march_k[162]);
                float _3391 = asfloat(march_k[163]);
                precise float _3409 = _3372 * _3339;
                bool _3411 = _3339 == 0.0f;
                float _3413 = ((_3372 == 0.0f) || _3411) ? 0.0f : _3409;
                uint _3414 = asuint(_3413);
                precise float _3415 = _3373 * _3339;
                float _3418 = ((_3373 == 0.0f) || _3411) ? 0.0f : _3415;
                uint _3419 = asuint(_3418);
                precise float _3420 = _3374 * _3339;
                float _3423 = ((_3374 == 0.0f) || _3411) ? 0.0f : _3420;
                uint _3424 = asuint(_3423);
                float _3437 = (((_3414 | _3419) & 2147483647u) == 0u) ? asfloat(_3414 & _3419) : max(_3413, _3418);
                uint _3439 = asuint(_3437);
                float _3445 = (((_3439 | _3424) & 2147483647u) == 0u) ? asfloat(_3439 & _3424) : max(_3437, _3423);
                precise float _3446 = _3390 * _3445;
                bool _3448 = _3445 == 0.0f;
                float _3450 = ((_3390 == 0.0f) || _3448) ? 0.0f : _3446;
                precise float _3451 = _3389 * _3445;
                float _3454 = ((_3389 == 0.0f) || _3448) ? 0.0f : _3451;
                precise float _3455 = _3391 * _3445;
                float _3458 = ((_3391 == 0.0f) || _3448) ? 0.0f : _3455;
                precise float _3459 = _3355 * _3445;
                precise float _3464 = _3356 * _3445;
                precise float _3469 = _3450 * _3450;
                precise float _3470 = _3357 * _3445;
                precise float _3475 = _3445 + _2221;
                float _3479 = sqrt(mad(_3458, _3458, mad(_3454, _3454, _3469)));
                precise float _3481 = asfloat(march_k[164]);
                precise float _3482 = _3479 * _3481;
                bool _3483 = _3479 == 0.0f;
                precise float _3488 = asfloat(march_k[165]);
                precise float _3489 = _3479 * _3488;
                precise float _3494 = asfloat(march_k[166]);
                precise float _3495 = _3479 * _3494;
                _3500 = asuint(mad(_3390, _3339, _2196));
                _3501 = asuint(mad(_3389, _3339, _2191));
                _3502 = asuint(mad(_3391, _3339, _2201));
                _3503 = asuint((_3483 || (_3494 == 0.0f)) ? 0.0f : _3495);
                _3504 = asuint(_3479);
                _3505 = asuint((_3483 || (_3488 == 0.0f)) ? 0.0f : _3489);
                _3506 = asuint((_3483 || (_3481 == 0.0f)) ? 0.0f : _3482);
                _3507 = _3424;
                _3508 = _3419;
                _3509 = _3414;
                _3510 = asuint(_3475);
                _3511 = asuint(((_3357 == 0.0f) || _3448) ? 0.0f : _3470);
                _3512 = asuint(((_3355 == 0.0f) || _3448) ? 0.0f : _3459);
                _3513 = asuint(((_3356 == 0.0f) || _3448) ? 0.0f : _3464);
                _3514 = asuint(_3339);
            }
            uint _3515 = march_k[167];
            uint _3847;
            uint _3848;
            uint _3849;
            uint _3850;
            uint _3851;
            uint _3852;
            uint _3853;
            uint _3854;
            uint _3855;
            uint _3856;
            uint _3857;
            uint _3858;
            uint _3859;
            if (asfloat(heap_bab(_281).Load((min(((_3515 < _292) ? 1756u : _3515), 2147483584u) >> 2u) << 2u)) > _1751)
            {
                float _3533 = asfloat(march_k[168]);
                float2 _3543 = float2(asfloat(march_k[169]), asfloat(march_k[170]));
                float _3547 = clamp(mad(_1748, _3543.x, _3543.y), 0.0f, 1.0f);
                precise float _3548 = _3533 * _3547;
                float _3552 = ((_3533 == 0.0f) || (_3547 == 0.0f)) ? 0.0f : _3548;
                uint _3615;
                uint _3616;
                if (0.0f < _3552)
                {
                    float3 _3567 = float3(asfloat(march_k[171]), asfloat(march_k[172]), asfloat(march_k[173]));
                    float _3580 = asfloat(march_k[174]);
                    float4 _3598 = heap_tex3d(march_k[513]).SampleLevel(samp3, float3(mad(_3580, _1750, _3567.x), mad(_3580, _1749, _3567.y), mad(_3580, _1751, _3567.z)), 0.0f);
                    precise float _3602 = (-0.5f) + _3598.x;
                    precise float _3603 = (-0.5f) + _3598.y;
                    precise float _3604 = _3602 * _3552;
                    bool _3606 = _3552 == 0.0f;
                    precise float _3610 = _3603 * _3552;
                    _3615 = asuint(((_3602 == 0.0f) || _3606) ? 0.0f : _3604);
                    _3616 = asuint(((_3603 == 0.0f) || _3606) ? 0.0f : _3610);
                }
                else
                {
                    _3615 = 0u;
                    _3616 = 0u;
                }
                float _3617 = asfloat(_3615);
                precise float _3618 = _3617 + _1750;
                precise float _3620 = asfloat(_3616) + _1749;
                precise float _3621 = _3617 + _1751;
                float2 _3632 = float2(asfloat(march_k[175]), asfloat(march_k[176]));
                float2 _3645 = float2(asfloat(march_k[177]), asfloat(march_k[178]));
                uint _3665 = march_k[179];
                precise float _3673 = asfloat(march_k[180]);
                precise float _3677 = asfloat(march_k[181]);
                precise float _3679 = asfloat(march_k[182]);
                float4 _3695 = heap_tex2d(march_k[514]).SampleLevel(samp5, float2(mad(_3632.x, _3618, _3645.x), mad(_3620, _3677, _3673)), 0.0f);
                float _3698 = _3695.y;
                float _3699 = _3695.z;
                precise float _3702 = _3698 - asfloat(heap_bab(_131).Load((min((_130 + 2864u), 2147483584u) >> 2u) << 2u));
                precise float _3703 = _3695.x - _3621;
                precise float _3705 = _3703 * _3679;
                float _3710 = clamp(((_3703 == 0.0f) || (_3679 == 0.0f)) ? 0.0f : _3705, 0.0f, 1.0f);
                uint _3713 = (_1751 < _3702) ? 0u : 1065353216u;
                precise float _3715 = _3710 * _3699;
                float _3719 = ((_3710 == 0.0f) || (_3699 == 0.0f)) ? 0.0f : _3715;
                uint _3720 = (asfloat(heap_bab(_198).Load((min(((_3665 < _211) ? 56u : _3665), 2147483584u) >> 2u) << 2u)) < _1718) ? (((_3621 < _3698) && (0.0f < _3698)) ? 1065353216u : 0u) : _1703;
                uint _11831;
                uint _11832;
                uint _11833;
                uint _11834;
                uint _11835;
                uint _11836;
                uint _11837;
                uint _11838;
                uint _11839;
                uint _11840;
                uint _11841;
                uint _11842;
                uint _11843;
                uint _11844;
                if (0.0f < _3719)
                {
                    float3 _3735 = float3(asfloat(march_k[183]), asfloat(march_k[184]), asfloat(march_k[185]));
                    float _3750 = asfloat(march_k[186]);
                    float _3751 = asfloat(march_k[187]);
                    float _3766 = asfloat(march_k[188]);
                    float _3767 = asfloat(march_k[189]);
                    float _3768 = asfloat(march_k[190]);
                    float3 _3782 = float3(asfloat(march_k[191]), asfloat(march_k[192]), asfloat(march_k[193]));
                    precise float _3786 = _3766 * _3719;
                    bool _3788 = _3719 == 0.0f;
                    float _3790 = ((_3766 == 0.0f) || _3788) ? 0.0f : _3786;
                    uint _3791 = asuint(_3790);
                    precise float _3792 = _3767 * _3719;
                    float _3795 = ((_3767 == 0.0f) || _3788) ? 0.0f : _3792;
                    uint _3796 = asuint(_3795);
                    precise float _3797 = _3768 * _3719;
                    float _3800 = ((_3768 == 0.0f) || _3788) ? 0.0f : _3797;
                    uint _3801 = asuint(_3800);
                    float _3817 = (((_3791 | _3796) & 2147483647u) == 0u) ? asfloat(_3791 & _3796) : max(_3790, _3795);
                    uint _3819 = asuint(_3817);
                    float _3825 = (((_3819 | _3801) & 2147483647u) == 0u) ? asfloat(_3819 & _3801) : max(_3817, _3800);
                    precise float _3836 = _3750 * _3825;
                    bool _3838 = _3825 == 0.0f;
                    precise float _3842 = _3751 * _3825;
                    _11831 = _3720;
                    _11832 = asuint(mad(_3782.y, _3719, asfloat(_3500)));
                    _11833 = asuint(mad(_3782.x, _3719, asfloat(_3501)));
                    _11834 = asuint(mad(_3782.z, _3719, asfloat(_3502)));
                    _11835 = _3801;
                    _11836 = _3713;
                    _11837 = _3796;
                    _11838 = _3791;
                    _11839 = asuint(_3825);
                    _11840 = asuint(mad(_3735.z, _3825, asfloat(_3511)));
                    _11841 = asuint(mad(_3735.x, _3825, asfloat(_3512)));
                    _11842 = asuint(mad(_3735.y, _3825, asfloat(_3513)));
                    _11843 = asuint(((_3751 == 0.0f) || _3838) ? 0.0f : _3842);
                    _11844 = asuint(((_3750 == 0.0f) || _3838) ? 0.0f : _3836);
                }
                else
                {
                    _11831 = _3720;
                    _11832 = _3500;
                    _11833 = _3501;
                    _11834 = _3502;
                    _11835 = 0u;
                    _11836 = _3713;
                    _11837 = 0u;
                    _11838 = 0u;
                    _11839 = 0u;
                    _11840 = _3511;
                    _11841 = _3512;
                    _11842 = _3513;
                    _11843 = 0u;
                    _11844 = 0u;
                }
                _1704 = _11831;
                _3847 = _11832;
                _3848 = _11833;
                _3849 = _11834;
                _3850 = _11835;
                _3851 = _11836;
                _3852 = _11837;
                _3853 = _11838;
                _3854 = _11839;
                _3855 = _11840;
                _3856 = _11841;
                _3857 = _11842;
                _3858 = _11843;
                _3859 = _11844;
            }
            else
            {
                _1704 = _1703;
                _3847 = _3500;
                _3848 = _3501;
                _3849 = _3502;
                _3850 = 0u;
                _3851 = 1065353216u;
                _3852 = 0u;
                _3853 = 0u;
                _3854 = 0u;
                _3855 = _3511;
                _3856 = _3512;
                _3857 = _3513;
                _3858 = 0u;
                _3859 = 0u;
            }
            float _3860 = asfloat(_3854);
            precise float _3862 = _3860 + asfloat(_3510);
            uint _3863 = asuint(_3862);
            precise float _3864 = _1748 - _1472;
            precise float _3865 = _733 + _1749;
            precise float _3866 = _732 + _1750;
            precise float _3867 = _3864 * _1642;
            float _3872 = clamp(((_3864 == 0.0f) || (_1642 == 0.0f)) ? 0.0f : _3867, 0.0f, 1.0f);
            precise float _3873 = _734 + _1751;
            uint _3875 = asuint(mad(_2147.y, _3860, ((_2148 == 0.0f) || (_2221 == 0.0f)) ? 0.0f : _2231));
            float4 _3892 = float4(asfloat(march_k[194]), asfloat(march_k[195]), asfloat(march_k[196]), asfloat(march_k[197]));
            float _3897 = asfloat(march_k[198]);
            float _3914 = asfloat(march_k[199]);
            float _3915 = asfloat(march_k[200]);
            float _3916 = asfloat(march_k[201]);
            float _3917 = asfloat(march_k[202]);
            precise float _3918 = _3917 * _3860;
            uint _3923 = asuint(((_3917 == 0.0f) || (_3860 == 0.0f)) ? 0.0f : _3918);
            uint _4940;
            uint _4941;
            uint _4942;
            uint _4943;
            uint _4944;
            uint _4945;
            uint _4946;
            uint _4947;
            uint _4948;
            uint _4949;
            uint _4950;
            uint _4951;
            uint _4952;
            uint _4953;
            uint _4954;
            uint _4955;
            uint _4956;
            uint _4957;
            uint _4958;
            uint _4959;
            uint _4960;
            uint _4961;
            if (1.00000011920928955078125f > _3872)
            {
                precise float _3926 = 32.0f * _3872;
                uint _3929 = uint((_3872 == 0.0f) ? 0.0f : _3926);
                uint _3932 = (_3929 << 2u) + (_3929 << 1u);
                uint _3944 = march_k[203];
                uint _3951 = WaveActiveBitOr(heap_tex3du(_3944).Load(int4(uint3(_1137, _1138, 5u + _3932), 0u)).x);
                uint _11788;
                uint _11790;
                uint _11792;
                uint _11794;
                uint _11796;
                uint _11798;
                uint _11800;
                uint _11802;
                uint _11804;
                uint _11806;
                uint _11808;
                uint _11810;
                uint _11812;
                uint _11814;
                uint _11816;
                uint _11818;
                uint _11820;
                uint _11822;
                uint _11824;
                uint _11826;
                uint _11828;
                uint _11830;
                if (_3951 == 0u)
                {
                    _11788 = _3847;
                    _11790 = _3848;
                    _11792 = _3849;
                    _11794 = _2187;
                    _11796 = _2182;
                    _11798 = _2177;
                    _11800 = _3507;
                    _11802 = _3508;
                    _11804 = _3509;
                    _11806 = _3850;
                    _11808 = _3852;
                    _11810 = _3853;
                    _11812 = _3875;
                    _11814 = _3855;
                    _11816 = _3856;
                    _11818 = _3857;
                    _11820 = _3858;
                    _11822 = _3859;
                    _11824 = _3923;
                    _11826 = 0u;
                    _11828 = _3863;
                    _11830 = _3863;
                }
                else
                {
                    uint _3953 = firstbithigh(_3951);
                    uint _3957 = firstbitlow(_3951);
                    uint _3958 = 31u - ((_3953 == 4294967295u) ? 4294967295u : (31u - _3953));
                    uint _11787;
                    uint _11789;
                    uint _11791;
                    uint _11793;
                    uint _11795;
                    uint _11797;
                    uint _11799;
                    uint _11801;
                    uint _11803;
                    uint _11805;
                    uint _11807;
                    uint _11809;
                    uint _11811;
                    uint _11813;
                    uint _11815;
                    uint _11817;
                    uint _11819;
                    uint _11821;
                    uint _11823;
                    uint _11825;
                    uint _11827;
                    uint _11829;
                    if (_3957 > _3958)
                    {
                        _11787 = _3847;
                        _11789 = _3848;
                        _11791 = _3849;
                        _11793 = _2187;
                        _11795 = _2182;
                        _11797 = _2177;
                        _11799 = _3507;
                        _11801 = _3508;
                        _11803 = _3509;
                        _11805 = _3850;
                        _11807 = _3852;
                        _11809 = _3853;
                        _11811 = _3875;
                        _11813 = _3855;
                        _11815 = _3856;
                        _11817 = _3857;
                        _11819 = _3858;
                        _11821 = _3859;
                        _11823 = _3923;
                        _11825 = 0u;
                        _11827 = _3863;
                        _11829 = _3863;
                    }
                    else
                    {
                        uint _4007;
                        uint _3963;
                        uint _3965;
                        uint _3967;
                        uint _3969;
                        uint _3971;
                        uint _3973;
                        uint _3975;
                        uint _3977;
                        uint _3979;
                        uint _3981;
                        uint _3983;
                        uint _3985;
                        uint _3987;
                        uint _3989;
                        uint _3991;
                        uint _3993;
                        uint _3995;
                        uint _3997;
                        uint _3999;
                        uint _4001;
                        uint _4003;
                        uint _4005;
                        bool _11614;
                        uint _11676;
                        uint _11678;
                        uint _11680;
                        uint _11682;
                        uint _11684;
                        uint _11686;
                        uint _11688;
                        uint _11690;
                        uint _11692;
                        uint _11694;
                        uint _11696;
                        uint _11698;
                        uint _11700;
                        uint _11702;
                        uint _11704;
                        uint _11706;
                        uint _11708;
                        uint _11710;
                        uint _11712;
                        uint _11714;
                        uint _11716;
                        uint _11718;
                        uint _3960 = 0u;
                        uint _3962 = _3847;
                        uint _3964 = _3848;
                        uint _3966 = _3849;
                        uint _3968 = _2187;
                        uint _3970 = _2182;
                        uint _3972 = _2177;
                        uint _3974 = _3507;
                        uint _3976 = _3508;
                        uint _3978 = _3509;
                        uint _3980 = _3850;
                        uint _3982 = _3852;
                        uint _3984 = _3853;
                        uint _3986 = _3875;
                        uint _3988 = _3855;
                        uint _3990 = _3856;
                        uint _3992 = _3857;
                        uint _3994 = _3858;
                        uint _3996 = _3859;
                        uint _3998 = _3923;
                        uint _4000 = 0u;
                        uint _4002 = _3863;
                        uint _4004 = _3863;
                        uint _4006 = _3957;
                        uint _4008;
                        uint _4013;
                        bool _4014;
                        for (;;)
                        {
                            _4008 = WaveReadLaneFirst(_4006);
                            _4013 = WaveActiveBitOr(heap_tex3du(_3944).Load(int4(uint3(_1137, _1138, _4008 + _3932), 0u)).x);
                            _4014 = _4013 == 0u;
                            if (_4014)
                            {
                                _3963 = _3962;
                                _3965 = _3964;
                                _3967 = _3966;
                                _3969 = _3968;
                                _3971 = _3970;
                                _3973 = _3972;
                                _3975 = _3974;
                                _3977 = _3976;
                                _3979 = _3978;
                                _3981 = _3980;
                                _3983 = _3982;
                                _3985 = _3984;
                                _3987 = _3986;
                                _3989 = _3988;
                                _3991 = _3990;
                                _3993 = _3992;
                                _3995 = _3994;
                                _3997 = _3996;
                                _3999 = _3998;
                                _4001 = _4000;
                                _4003 = _4002;
                                _4005 = _4004;
                            }
                            else
                            {
                                uint _4018;
                                uint _4020;
                                uint _4022;
                                uint _4036;
                                uint _4038;
                                uint _4040;
                                uint _4042;
                                uint _4046;
                                uint _4048;
                                uint _4050;
                                uint _4052;
                                uint _4054;
                                uint _4056;
                                uint _4058;
                                uint _4060;
                                uint _4062;
                                uint _4024;
                                uint _4026;
                                uint _4028;
                                uint _4030;
                                uint _4032;
                                uint _4034;
                                uint _4044;
                                bool _11613;
                                bool _11848;
                                uint _4015 = 0u;
                                uint _4017 = _3962;
                                uint _4019 = _3964;
                                uint _4021 = _3966;
                                uint _4023 = _3968;
                                uint _4025 = _3970;
                                uint _4027 = _3972;
                                uint _4029 = _3974;
                                uint _4031 = _3976;
                                uint _4033 = _3978;
                                uint _4035 = _3980;
                                uint _4037 = _3982;
                                uint _4039 = _3984;
                                uint _4041 = _3986;
                                uint _4043 = _3988;
                                uint _4045 = _3990;
                                uint _4047 = _3992;
                                uint _4049 = _3994;
                                uint _4051 = _3996;
                                uint _4053 = _3998;
                                uint _4055 = _4000;
                                uint _4057 = _4002;
                                uint _4059 = _4004;
                                uint _4061 = _4013;
                                uint _4063;
                                uint _4069;
                                uint _4077;
                                float _4092;
                                float _4093;
                                float _4094;
                                float _4097;
                                float _4098;
                                float _4099;
                                uint _4132;
                                uint _4141;
                                uint _4150;
                                uint _4159;
                                uint _4168;
                                float _4199;
                                float _4231;
                                float _4263;
                                bool _4324;
                                float _4345;
                                uint _4346;
                                float _4354;
                                uint _4355;
                                float _4362;
                                uint _4363;
                                for (;;)
                                {
                                    _4063 = WaveReadLaneFirst(_4061);
                                    uint _4065 = firstbitlow(_4063);
                                    uint _4066 = _4065 + (_4008 << 5u);
                                    uint _4068 = _4066 << 1u;
                                    _4069 = _4066 * 9u;
                                    uint _4074 = (_4069 + 2u) << 4u;
                                    uint _4075 = (_4069 + 7u) << 4u;
                                    _4077 = 1u << ((_4065 & 31u) & 31u);
                                    uint _4087 = march_k[204];
                                    float4 _4091 = heap_buf(_4087).Load(min(_4068, 134217727u));
                                    _4092 = _4091.x;
                                    _4093 = _4091.y;
                                    _4094 = _4091.z;
                                    float4 _4096 = heap_buf(_4087).Load(min((_4068 | 1u), 134217727u));
                                    _4097 = _4096.x;
                                    _4098 = _4096.y;
                                    _4099 = _4096.z;
                                    _4132 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4141 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 16u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4150 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 20u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4159 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 24u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4168 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 28u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    float _4175 = asfloat(heap_bab(_1078).Load((min((_1077 + (_4075 & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    float _4183 = asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 4u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    float _4191 = asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 8u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    _4199 = asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    _4231 = asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 28u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    _4263 = asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 44u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    float _4287 = asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 56u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4298 = _3866 - asfloat(heap_bab(_1078).Load((min((_1077 + (_4074 & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4299 = _3865 - asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 4u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4300 = _3873 - asfloat(heap_bab(_1078).Load((min((_1077 + ((_4074 + 8u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4304 = _4191 * _4298;
                                    bool _4306 = _4298 == 0.0f;
                                    precise float _4309 = _4183 * _4298;
                                    precise float _4313 = _4175 * _4298;
                                    _4324 = ((_4168 >> 2u) & 1u) != 1u;
                                    float _4325 = asfloat(((_4287 < 0.0f) || (_4287 > 0.0f)) ? asuint(_4287) : 953267991u);
                                    precise float _4326 = _4325 + _4325;
                                    float _4327 = mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 40u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4300, mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 24u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4299, ((_4191 == 0.0f) || _4306) ? 0.0f : _4304));
                                    float _4328 = mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 36u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4300, mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 20u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4299, ((_4183 == 0.0f) || _4306) ? 0.0f : _4309));
                                    float _4329 = mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 32u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4300, mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 16u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4299, ((_4175 == 0.0f) || _4306) ? 0.0f : _4313));
                                    precise float _4330 = 1.0f / _4326;
                                    precise float _4332 = 4.0f * _4328;
                                    precise float _4335 = (-0.0f) - _4287;
                                    float _4336 = mad(_4335, _4328, mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 52u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4327, 1.0f));
                                    precise float _4337 = _4336 * _4336;
                                    precise float _4340 = sqrt(mad(_4325, (_4328 == 0.0f) ? 0.0f : _4332, _4337)) - _4336;
                                    precise float _4341 = _4340 * _4330;
                                    _4345 = ((_4340 == 0.0f) || (_4330 == 0.0f)) ? 0.0f : _4341;
                                    _4346 = asuint(_4345);
                                    precise float _4349 = 1.0f / mad(_4345, _4287, 1.0f);
                                    precise float _4350 = _4327 * _4349;
                                    _4354 = ((_4327 == 0.0f) || (_4349 == 0.0f)) ? 0.0f : _4350;
                                    _4355 = asuint(_4354);
                                    precise float _4357 = 1.0f / mad(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 48u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4354, mad(_4345, asfloat(heap_bab(_1078).Load((min((_1077 + ((_4075 + 60u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), 1.0f));
                                    precise float _4358 = _4329 * _4357;
                                    _4362 = ((_4329 == 0.0f) || (_4357 == 0.0f)) ? 0.0f : _4358;
                                    _4363 = asuint(_4362);
                                    uint _4372;
                                    uint _4373;
                                    uint _4374;
                                    if (_4324)
                                    {
                                        precise float _4367 = _4345 * _4345;
                                        uint _4371 = asuint(sqrt(mad(_4362, _4362, mad(_4354, _4354, _4367))));
                                        _4372 = _4371;
                                        _4373 = _4371;
                                        _4374 = _4371;
                                    }
                                    else
                                    {
                                        _4372 = 2147483647u & _4355;
                                        _4373 = 2147483647u & _4346;
                                        _4374 = 2147483647u & _4363;
                                    }
                                    _4062 = _4077 ^ _4063;
                                    precise float _4376 = (-0.0f) - asfloat(_4374);
                                    precise float _4380 = (-0.0f) - asfloat(_4373);
                                    precise float _4385 = (-0.0f) - asfloat(_4372);
                                    float2 _4390 = spvUnpackHalf2x16((_4132 >> 16u) & 65535u);
                                    float _4391 = _4390.x;
                                    float _4392 = log2(clamp(mad(_4199, _4376, _4199), 0.0f, 1.0f));
                                    float2 _4396 = spvUnpackHalf2x16(_4132 & 65535u);
                                    float _4397 = _4396.x;
                                    float _4400 = log2(clamp(mad(_4231, _4380, _4231), 0.0f, 1.0f));
                                    float2 _4403 = spvUnpackHalf2x16((_4168 >> 16u) & 65535u);
                                    float _4404 = _4403.x;
                                    float _4414 = log2(clamp(mad(_4263, _4385, _4263), 0.0f, 1.0f));
                                    precise float _4415 = _4391 * _4392;
                                    precise float _4420 = _4397 * _4400;
                                    float _4426 = clamp(exp2(((_4391 == 0.0f) || (_4392 == 0.0f)) ? 0.0f : _4415), 0.0f, 1.0f);
                                    precise float _4427 = _4404 * _4414;
                                    float _4433 = clamp(exp2(((_4397 == 0.0f) || (_4400 == 0.0f)) ? 0.0f : _4420), 0.0f, 1.0f);
                                    float2 _4435 = spvUnpackHalf2x16(_4150 & 65535u);
                                    float _4436 = _4435.x;
                                    precise float _4437 = 0.0039215688593685626983642578125f * _4426;
                                    float _4440 = (_4426 == 0.0f) ? 0.0f : _4437;
                                    float _4442 = clamp(exp2(((_4404 == 0.0f) || (_4414 == 0.0f)) ? 0.0f : _4427), 0.0f, 1.0f);
                                    float2 _4444 = spvUnpackHalf2x16((_4150 >> 16u) & 65535u);
                                    float _4445 = _4444.x;
                                    float _4447 = float(asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((((_4069 + 6u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u))) & 255u);
                                    precise float _4449 = _4440 * _4433;
                                    float _4453 = ((_4440 == 0.0f) || (_4433 == 0.0f)) ? 0.0f : _4449;
                                    precise float _4456 = _4453 * _4442;
                                    float _4460 = ((_4453 == 0.0f) || (_4442 == 0.0f)) ? 0.0f : _4456;
                                    precise float _4462 = _4447 * _4460;
                                    float _4466 = ((_4447 == 0.0f) || (_4460 == 0.0f)) ? 0.0f : _4462;
                                    uint _4468 = (_4069 + 4u) << 4u;
                                    uint _4581;
                                    if ((10000.0f <= _4445) || (0.0f == _4436))
                                    {
                                        _4581 = asuint(_4466);
                                    }
                                    else
                                    {
                                        uint _4477 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + (_4468 & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                        uint _4486 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4468 + 4u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                        uint _4495 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4468 + 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                        precise float _4538 = (-1.0f) + _4466;
                                        float _4540 = clamp(mad(heap_tex3d(march_k[515]).SampleLevel(samp4, float3(mad(spvUnpackHalf2x16((_4477 >> 16u) & 65535u).x, _4362, spvUnpackHalf2x16(_4477 & 65535u).x), mad(spvUnpackHalf2x16((_4495 >> 16u) & 65535u).x, _4345, spvUnpackHalf2x16((_4486 >> 16u) & 65535u).x), mad(spvUnpackHalf2x16(_4495 & 65535u).x, _4354, spvUnpackHalf2x16(_4486 & 65535u).x)), 0.0f).x, _4445, _4436), 0.0f, 1.0f);
                                        precise float _4541 = 1.0f / _4540;
                                        uint _4542 = asuint(_4541);
                                        precise float _4543 = _4538 + _4540;
                                        uint _4547 = (_4542 >> 23u) & 255u;
                                        bool _4552 = _4547 == 255u;
                                        bool _4553 = (_4542 & 8388607u) == 0u;
                                        uint _4559 = _4552 ? 9u : ((_4547 == 0u) ? (_4553 ? 6u : 7u) : 8u);
                                        float _4573 = asfloat((((516u >> (((!_4553) && _4552) ? uint((_4542 & 4194304u) != 0u) : (((_4542 >> 31u) != 0u) ? (11u - _4559) : _4559))) & 1u) != 0u) ? (2147483647u & _4542) : _4542);
                                        precise float _4574 = _4573 * _4543;
                                        _4581 = asuint(clamp(((_4573 == 0.0f) || (_4543 == 0.0f)) ? 0.0f : _4574, 0.0f, 1.0f));
                                    }
                                    float _4585 = asfloat(_4581);
                                    precise float _4586 = _4092 * _4585;
                                    bool _4588 = _4585 == 0.0f;
                                    float _4590 = ((_4092 == 0.0f) || _4588) ? 0.0f : _4586;
                                    uint _4591 = asuint(_4590);
                                    precise float _4593 = _4093 * _4585;
                                    float _4596 = ((_4093 == 0.0f) || _4588) ? 0.0f : _4593;
                                    uint _4597 = asuint(_4596);
                                    precise float _4598 = _4094 * _4585;
                                    float _4601 = ((_4094 == 0.0f) || _4588) ? 0.0f : _4598;
                                    uint _4602 = asuint(_4601);
                                    precise float _4603 = _4097 * _4585;
                                    float _4606 = ((_4097 == 0.0f) || _4588) ? 0.0f : _4603;
                                    precise float _4608 = _4098 * _4585;
                                    float _4611 = ((_4098 == 0.0f) || _4588) ? 0.0f : _4608;
                                    precise float _4613 = _4099 * _4585;
                                    float _4616 = ((_4099 == 0.0f) || _4588) ? 0.0f : _4613;
                                    float _4624 = (((_4591 | _4597) & 2147483647u) == 0u) ? asfloat(_4591 & _4597) : max(_4590, _4596);
                                    uint _4626 = asuint(_4624);
                                    float _4632 = (((_4626 | _4602) & 2147483647u) == 0u) ? asfloat(_4626 & _4602) : max(_4624, _4601);
                                    float2 _4635 = spvUnpackHalf2x16(_4141 & 65535u);
                                    float _4636 = _4635.x;
                                    uint _4652 = asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((((_4069 + 5u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    float _4655 = float((_4159 >> 8u) & 255u);
                                    float _4657 = float(_4159 & 255u);
                                    float _4664 = float(((_4168 >> 3u) & 31u) & 255u);
                                    float2 _4666 = spvUnpackHalf2x16((_4159 >> 16u) & 65535u);
                                    float _4667 = _4666.x;
                                    precise float _4668 = 0.0039215688593685626983642578125f * _4657;
                                    float _4670 = (_4657 == 0.0f) ? 0.0f : _4668;
                                    float _4672 = float(((_4168 >> 8u) & 31u) & 255u);
                                    precise float _4673 = 0.0039215688593685626983642578125f * _4655;
                                    float _4675 = (_4655 == 0.0f) ? 0.0f : _4673;
                                    precise float _4676 = _4636 * _4632;
                                    bool _4678 = _4632 == 0.0f;
                                    float _4680 = ((_4636 == 0.0f) || _4678) ? 0.0f : _4676;
                                    precise float _4682 = 0.0322580635547637939453125f * _4664;
                                    float _4685 = (_4664 == 0.0f) ? 0.0f : _4682;
                                    precise float _4686 = _4667 * _4632;
                                    float _4689 = ((_4667 == 0.0f) || _4678) ? 0.0f : _4686;
                                    precise float _4691 = 0.0322580635547637939453125f * _4672;
                                    precise float _4694 = _4675 * _4632;
                                    float _4697 = ((_4675 == 0.0f) || _4678) ? 0.0f : _4694;
                                    precise float _4699 = _4670 * _4632;
                                    float _4702 = ((_4670 == 0.0f) || _4678) ? 0.0f : _4699;
                                    float2 _4706 = spvUnpackHalf2x16(asuint(asfloat(heap_bab(_1078).Load((min((_1077 + ((_4468 + 8u) & 4294967292u)), 2147483584u) >> 2u) << 2u))) & 65535u);
                                    float _4707 = _4706.x;
                                    float2 _4710 = spvUnpackHalf2x16(_4652 & 65535u);
                                    float _4711 = _4710.x;
                                    float2 _4713 = spvUnpackHalf2x16((_4652 >> 16u) & 65535u);
                                    float _4714 = _4713.x;
                                    precise float _4716 = _4711 * _4632;
                                    float _4719 = ((_4711 == 0.0f) || _4678) ? 0.0f : _4716;
                                    precise float _4721 = _4714 * _4632;
                                    float _4724 = ((_4714 == 0.0f) || _4678) ? 0.0f : _4721;
                                    precise float _4726 = _4707 * _4632;
                                    float _4729 = ((_4707 == 0.0f) || _4678) ? 0.0f : _4726;
                                    uint _4874;
                                    uint _4875;
                                    uint _4876;
                                    uint _4877;
                                    uint _4878;
                                    uint _4879;
                                    uint _4880;
                                    uint _4881;
                                    uint _4882;
                                    uint _4883;
                                    uint _4884;
                                    uint _4885;
                                    uint _4886;
                                    uint _4887;
                                    if ((_4168 & 3u) == 0u)
                                    {
                                        _4024 = _4023;
                                        _4026 = _4025;
                                        _4028 = _4027;
                                        _4030 = _4029;
                                        _4032 = _4031;
                                        _4034 = _4033;
                                        _4044 = _4043;
                                        _4874 = asuint(_4606);
                                        _4875 = asuint(_4611);
                                        _4876 = asuint(_4616);
                                        _4877 = asuint(_4632);
                                        _4878 = _4597;
                                        _4879 = _4602;
                                        _4880 = _4591;
                                        _4881 = asuint(_4680);
                                        _4882 = asuint(_4689);
                                        _4883 = asuint(_4697);
                                        _4884 = asuint(_4702);
                                        _4885 = asuint(_4719);
                                        _4886 = asuint(_4724);
                                        _4887 = asuint(_4729);
                                    }
                                    else
                                    {
                                        precise float _4731 = 1.0f - _4466;
                                        precise float _4733 = _4590 - asfloat(_4039);
                                        precise float _4735 = _4596 - asfloat(_4037);
                                        precise float _4737 = _4601 - asfloat(_4035);
                                        precise float _4739 = _4606 - asfloat(_4019);
                                        precise float _4741 = _4611 - asfloat(_4017);
                                        precise float _4743 = _4616 - asfloat(_4021);
                                        precise float _4745 = _4680 - asfloat(_4059);
                                        precise float _4747 = _4689 - asfloat(_4041);
                                        precise float _4749 = _4697 - asfloat(_4047);
                                        precise float _4751 = _4702 - asfloat(_4045);
                                        precise float _4753 = _4724 - asfloat(_4051);
                                        precise float _4755 = _4719 - asfloat(_4049);
                                        precise float _4757 = _4729 - asfloat(_4053);
                                        precise float _4759 = _4632 - asfloat(_4057);
                                        precise float _4760 = _4733 * _4466;
                                        bool _4762 = _4466 == 0.0f;
                                        precise float _4766 = _4735 * _4466;
                                        precise float _4771 = _4737 * _4466;
                                        float _4776 = asfloat(_4033);
                                        precise float _4777 = _4731 * _4776;
                                        bool _4778 = _4731 == 0.0f;
                                        float _4783 = asfloat(_4031);
                                        precise float _4784 = _4731 * _4783;
                                        float _4789 = asfloat(_4029);
                                        precise float _4790 = _4731 * _4789;
                                        float _4795 = asfloat(_4027);
                                        precise float _4796 = _4731 * _4795;
                                        float _4801 = asfloat(_4025);
                                        precise float _4802 = _4731 * _4801;
                                        float _4807 = asfloat(_4023);
                                        precise float _4808 = _4731 * _4807;
                                        float _4813 = asfloat(_4043);
                                        precise float _4814 = _4731 * _4813;
                                        precise float _4819 = _4739 * _4466;
                                        precise float _4824 = _4741 * _4466;
                                        precise float _4829 = _4743 * _4466;
                                        precise float _4834 = _4745 * _4466;
                                        precise float _4839 = _4747 * _4466;
                                        precise float _4844 = _4749 * _4466;
                                        precise float _4849 = _4751 * _4466;
                                        precise float _4854 = _4753 * _4466;
                                        precise float _4859 = _4755 * _4466;
                                        precise float _4864 = _4757 * _4466;
                                        precise float _4869 = _4759 * _4466;
                                        _4024 = asuint((_4778 || (_4807 == 0.0f)) ? 0.0f : _4808);
                                        _4026 = asuint((_4778 || (_4801 == 0.0f)) ? 0.0f : _4802);
                                        _4028 = asuint((_4778 || (_4795 == 0.0f)) ? 0.0f : _4796);
                                        _4030 = asuint((_4778 || (_4789 == 0.0f)) ? 0.0f : _4790);
                                        _4032 = asuint((_4778 || (_4783 == 0.0f)) ? 0.0f : _4784);
                                        _4034 = asuint((_4778 || (_4776 == 0.0f)) ? 0.0f : _4777);
                                        _4044 = asuint((_4778 || (_4813 == 0.0f)) ? 0.0f : _4814);
                                        _4874 = asuint(((_4739 == 0.0f) || _4762) ? 0.0f : _4819);
                                        _4875 = asuint(((_4741 == 0.0f) || _4762) ? 0.0f : _4824);
                                        _4876 = asuint(((_4743 == 0.0f) || _4762) ? 0.0f : _4829);
                                        _4877 = asuint(((_4759 == 0.0f) || _4762) ? 0.0f : _4869);
                                        _4878 = asuint(((_4735 == 0.0f) || _4762) ? 0.0f : _4766);
                                        _4879 = asuint(((_4737 == 0.0f) || _4762) ? 0.0f : _4771);
                                        _4880 = asuint(((_4733 == 0.0f) || _4762) ? 0.0f : _4760);
                                        _4881 = asuint(((_4745 == 0.0f) || _4762) ? 0.0f : _4834);
                                        _4882 = asuint(((_4747 == 0.0f) || _4762) ? 0.0f : _4839);
                                        _4883 = asuint(((_4749 == 0.0f) || _4762) ? 0.0f : _4844);
                                        _4884 = asuint(((_4751 == 0.0f) || _4762) ? 0.0f : _4849);
                                        _4885 = asuint(((_4755 == 0.0f) || _4762) ? 0.0f : _4859);
                                        _4886 = asuint(((_4753 == 0.0f) || _4762) ? 0.0f : _4854);
                                        _4887 = asuint(((_4757 == 0.0f) || _4762) ? 0.0f : _4864);
                                    }
                                    precise float _4890 = asfloat(_4035) + asfloat(_4879);
                                    _4036 = asuint(_4890);
                                    precise float _4893 = asfloat(_4037) + asfloat(_4878);
                                    _4038 = asuint(_4893);
                                    float _4894 = asfloat(_4055);
                                    precise float _4895 = _4894 - _4685;
                                    precise float _4896 = _4685 - _4894;
                                    precise float _4899 = asfloat(_4039) + asfloat(_4880);
                                    _4040 = asuint(_4899);
                                    precise float _4902 = asfloat(_4049) + asfloat(_4885);
                                    _4050 = asuint(_4902);
                                    precise float _4905 = asfloat(_4051) + asfloat(_4886);
                                    _4052 = asuint(_4905);
                                    precise float _4908 = asfloat(_4053) + asfloat(_4887);
                                    _4054 = asuint(_4908);
                                    precise float _4912 = asfloat(_4047) + asfloat(_4883);
                                    _4048 = asuint(_4912);
                                    precise float _4915 = asfloat(_4045) + asfloat(_4884);
                                    _4046 = asuint(_4915);
                                    precise float _4918 = asfloat(_4059) + asfloat(_4881);
                                    _4060 = asuint(_4918);
                                    precise float _4921 = asfloat(_4041) + asfloat(_4882);
                                    _4042 = asuint(_4921);
                                    precise float _4924 = asfloat(_4021) + asfloat(_4876);
                                    _4022 = asuint(_4924);
                                    precise float _4927 = asfloat(_4017) + asfloat(_4875);
                                    _4018 = asuint(_4927);
                                    precise float _4930 = asfloat(_4019) + asfloat(_4874);
                                    _4020 = asuint(_4930);
                                    precise float _4933 = asfloat(_4877) + asfloat(_4057);
                                    _4058 = asuint(_4933);
                                    _4056 = asuint(mad(mad((_4672 == 0.0f) ? 0.0f : _4691, _4895, _4896), _4466, _4894));
                                    if (_4063 == _4077)
                                    {
                                        _11848 = false;
                                        _11613 = false;
                                        break;
                                    }
                                    else
                                    {
                                        uint _4016 = _4015 + 1u;
                                        if (_4016 < 4096u)
                                        {
                                            _4015 = _4016;
                                            _4017 = _4018;
                                            _4019 = _4020;
                                            _4021 = _4022;
                                            _4023 = _4024;
                                            _4025 = _4026;
                                            _4027 = _4028;
                                            _4029 = _4030;
                                            _4031 = _4032;
                                            _4033 = _4034;
                                            _4035 = _4036;
                                            _4037 = _4038;
                                            _4039 = _4040;
                                            _4041 = _4042;
                                            _4043 = _4044;
                                            _4045 = _4046;
                                            _4047 = _4048;
                                            _4049 = _4050;
                                            _4051 = _4052;
                                            _4053 = _4054;
                                            _4055 = _4056;
                                            _4057 = _4058;
                                            _4059 = _4060;
                                            _4061 = _4062;
                                            continue;
                                        }
                                        else
                                        {
                                            _11848 = true;
                                            _11613 = true;
                                            break;
                                        }
                                    }
                                }
                                if (_11613)
                                {
                                    _11614 = _11848;
                                    _11676 = _800;
                                    _11678 = _800;
                                    _11680 = _800;
                                    _11682 = _800;
                                    _11684 = _800;
                                    _11686 = _800;
                                    _11688 = _800;
                                    _11690 = _800;
                                    _11692 = _800;
                                    _11694 = _800;
                                    _11696 = _800;
                                    _11698 = _800;
                                    _11700 = _800;
                                    _11702 = _800;
                                    _11704 = _800;
                                    _11706 = _800;
                                    _11708 = _800;
                                    _11710 = _800;
                                    _11712 = _800;
                                    _11714 = _800;
                                    _11716 = _800;
                                    _11718 = _800;
                                    break;
                                }
                                _3963 = _4018;
                                _3965 = _4020;
                                _3967 = _4022;
                                _3969 = _4024;
                                _3971 = _4026;
                                _3973 = _4028;
                                _3975 = _4030;
                                _3977 = _4032;
                                _3979 = _4034;
                                _3981 = _4036;
                                _3983 = _4038;
                                _3985 = _4040;
                                _3987 = _4042;
                                _3989 = _4044;
                                _3991 = _4046;
                                _3993 = _4048;
                                _3995 = _4050;
                                _3997 = _4052;
                                _3999 = _4054;
                                _4001 = _4056;
                                _4003 = _4058;
                                _4005 = _4060;
                            }
                            _4007 = _4008 + 1u;
                            if (_4007 > _3958)
                            {
                                _11614 = false;
                                _11676 = _3963;
                                _11678 = _3965;
                                _11680 = _3967;
                                _11682 = _3969;
                                _11684 = _3971;
                                _11686 = _3973;
                                _11688 = _3975;
                                _11690 = _3977;
                                _11692 = _3979;
                                _11694 = _3981;
                                _11696 = _3983;
                                _11698 = _3985;
                                _11700 = _3987;
                                _11702 = _3989;
                                _11704 = _3991;
                                _11706 = _3993;
                                _11708 = _3995;
                                _11710 = _3997;
                                _11712 = _3999;
                                _11714 = _4001;
                                _11716 = _4003;
                                _11718 = _4005;
                                break;
                            }
                            else
                            {
                                uint _3961 = _3960 + 1u;
                                if (_3961 < 4096u)
                                {
                                    _3960 = _3961;
                                    _3962 = _3963;
                                    _3964 = _3965;
                                    _3966 = _3967;
                                    _3968 = _3969;
                                    _3970 = _3971;
                                    _3972 = _3973;
                                    _3974 = _3975;
                                    _3976 = _3977;
                                    _3978 = _3979;
                                    _3980 = _3981;
                                    _3982 = _3983;
                                    _3984 = _3985;
                                    _3986 = _3987;
                                    _3988 = _3989;
                                    _3990 = _3991;
                                    _3992 = _3993;
                                    _3994 = _3995;
                                    _3996 = _3997;
                                    _3998 = _3999;
                                    _4000 = _4001;
                                    _4002 = _4003;
                                    _4004 = _4005;
                                    _4006 = _4007;
                                    continue;
                                }
                                else
                                {
                                    _11614 = true;
                                    _11676 = _3963;
                                    _11678 = _3965;
                                    _11680 = _3967;
                                    _11682 = _3969;
                                    _11684 = _3971;
                                    _11686 = _3973;
                                    _11688 = _3975;
                                    _11690 = _3977;
                                    _11692 = _3979;
                                    _11694 = _3981;
                                    _11696 = _3983;
                                    _11698 = _3985;
                                    _11700 = _3987;
                                    _11702 = _3989;
                                    _11704 = _3991;
                                    _11706 = _3993;
                                    _11708 = _3995;
                                    _11710 = _3997;
                                    _11712 = _3999;
                                    _11714 = _4001;
                                    _11716 = _4003;
                                    _11718 = _4005;
                                    break;
                                }
                            }
                        }
                        if (_11614)
                        {
                            _11610 = false;
                            _11630 = _800;
                            _11632 = _800;
                            _11634 = _800;
                            _11636 = _800;
                            _11638 = _800;
                            _11640 = _800;
                            _11642 = _800;
                            _11644 = _800;
                            _11646 = _800;
                            _11648 = _800;
                            _11650 = _800;
                            _11652 = _800;
                            _11654 = _800;
                            _11656 = _800;
                            _11658 = _800;
                            _11660 = _800;
                            _11662 = _800;
                            _11664 = _800;
                            _11666 = _800;
                            _11668 = _800;
                            _11670 = _800;
                            _11672 = _800;
                            _11674 = _800;
                            break;
                        }
                        _11787 = _11676;
                        _11789 = _11678;
                        _11791 = _11680;
                        _11793 = _11682;
                        _11795 = _11684;
                        _11797 = _11686;
                        _11799 = _11688;
                        _11801 = _11690;
                        _11803 = _11692;
                        _11805 = _11694;
                        _11807 = _11696;
                        _11809 = _11698;
                        _11811 = _11700;
                        _11813 = _11702;
                        _11815 = _11704;
                        _11817 = _11706;
                        _11819 = _11708;
                        _11821 = _11710;
                        _11823 = _11712;
                        _11825 = _11714;
                        _11827 = _11716;
                        _11829 = _11718;
                    }
                    _11788 = _11787;
                    _11790 = _11789;
                    _11792 = _11791;
                    _11794 = _11793;
                    _11796 = _11795;
                    _11798 = _11797;
                    _11800 = _11799;
                    _11802 = _11801;
                    _11804 = _11803;
                    _11806 = _11805;
                    _11808 = _11807;
                    _11810 = _11809;
                    _11812 = _11811;
                    _11814 = _11813;
                    _11816 = _11815;
                    _11818 = _11817;
                    _11820 = _11819;
                    _11822 = _11821;
                    _11824 = _11823;
                    _11826 = _11825;
                    _11828 = _11827;
                    _11830 = _11829;
                }
                _4940 = _11788;
                _4941 = _11790;
                _4942 = _11792;
                _4943 = _11794;
                _4944 = _11796;
                _4945 = _11798;
                _4946 = _11800;
                _4947 = _11802;
                _4948 = _11804;
                _4949 = _11806;
                _4950 = _11808;
                _4951 = _11810;
                _4952 = _11812;
                _4953 = _11814;
                _4954 = _11816;
                _4955 = _11818;
                _4956 = _11820;
                _4957 = _11822;
                _4958 = _11824;
                _4959 = _11826;
                _4960 = _11828;
                _4961 = _11830;
            }
            else
            {
                _4940 = _3847;
                _4941 = _3848;
                _4942 = _3849;
                _4943 = _2187;
                _4944 = _2182;
                _4945 = _2177;
                _4946 = _3507;
                _4947 = _3508;
                _4948 = _3509;
                _4949 = _3850;
                _4950 = _3852;
                _4951 = _3853;
                _4952 = _3875;
                _4953 = _3855;
                _4954 = _3856;
                _4955 = _3857;
                _4956 = _3858;
                _4957 = _3859;
                _4958 = _3923;
                _4959 = 0u;
                _4960 = _3863;
                _4961 = _3863;
            }
            float _4962 = asfloat(_4960);
            bool _4963 = 0.0f < _4962;
            precise float _4964 = 1.0f / _4962;
            float _4965 = _4963 ? _4964 : _4962;
            float _4966 = asfloat(_4952);
            precise float _4967 = _4965 * _4966;
            bool _4968 = _4965 == 0.0f;
            float _4972 = _4963 ? ((_4968 || (_4966 == 0.0f)) ? 0.0f : _4967) : _4966;
            float _4973 = asfloat(_4961);
            precise float _4974 = _4965 * _4973;
            float _4978 = _4963 ? ((_4968 || (_4973 == 0.0f)) ? 0.0f : _4974) : 1.0f;
            uint _4979 = asuint(_4978);
            float _4980 = asfloat(_4958);
            precise float _4981 = _4965 * _4980;
            float _4985 = _4963 ? ((_4968 || (_4980 == 0.0f)) ? 0.0f : _4981) : _4980;
            float _4986 = asfloat(_4957);
            precise float _4987 = _4965 * _4986;
            float _4991 = _4963 ? ((_4968 || (_4986 == 0.0f)) ? 0.0f : _4987) : _4986;
            float _4992 = asfloat(_4956);
            precise float _4993 = _4965 * _4992;
            float _4997 = _4963 ? ((_4968 || (_4992 == 0.0f)) ? 0.0f : _4993) : _4992;
            float _4998 = asfloat(_4954);
            precise float _4999 = _4965 * _4998;
            float _5003 = _4963 ? ((_4968 || (_4998 == 0.0f)) ? 0.0f : _4999) : _4998;
            float _5004 = asfloat(_4955);
            precise float _5005 = _4965 * _5004;
            float _5009 = _4963 ? ((_4968 || (_5004 == 0.0f)) ? 0.0f : _5005) : _5004;
            float _5010 = asfloat(_4953);
            precise float _5011 = _4965 * _5010;
            float _5015 = _4963 ? ((_4968 || (_5010 == 0.0f)) ? 0.0f : _5011) : _5010;
            float _5017 = clamp(mad(_3892.x, _1718, _3892.y), 0.0f, 1.0f);
            uint _5284;
            uint _5285;
            uint _5286;
            uint _5287;
            uint _5288;
            if (1.0f > _5017)
            {
                uint _11781;
                uint _11782;
                uint _11783;
                uint _11784;
                uint _11785;
                uint _11786;
                if (((0.0f < _4997) || (0.0f > _4997)) ? (!((0.0f < _4991) || (0.0f > _4991))) : true)
                {
                    _11781 = _4940;
                    _11782 = _4941;
                    _11783 = _4942;
                    _11784 = _4949;
                    _11785 = _4950;
                    _11786 = _4951;
                }
                else
                {
                    precise float _5027 = 1.0f / _4997;
                    float _5040 = asfloat(march_k[205]);
                    float _5041 = asfloat(march_k[206]);
                    precise float _5042 = _5040 * _1750;
                    bool _5043 = march_k[207] != 0u;
                    float _5045 = (_5043 || _1757) ? 0.0f : _5042;
                    precise float _5047 = _5040 * _1749;
                    float _5049 = (_5043 || _1753) ? 0.0f : _5047;
                    precise float _5051 = _5041 * _1751;
                    float _5055 = ((_5041 == 0.0f) || (_1751 == 0.0f)) ? 0.0f : _5051;
                    precise float _5064 = _3914 * _4985;
                    bool _5066 = _4985 == 0.0f;
                    float _5068 = ((_3914 == 0.0f) || _5066) ? 0.0f : _5064;
                    uint _5070 = march_k[208];
                    precise float _5076 = asfloat(march_k[209]);
                    precise float _5078 = _3915 * _4985;
                    float _5081 = ((_3915 == 0.0f) || _5066) ? 0.0f : _5078;
                    precise float _5088 = _3916 * _4985;
                    float _5091 = ((_3916 == 0.0f) || _5066) ? 0.0f : _5088;
                    precise float _5093 = _5076 * _5068;
                    bool _5094 = march_k[210] != 0u;
                    bool _5095 = _5068 == 0.0f;
                    uint _5099 = march_k[211];
                    precise float _5105 = _5076 * _5081;
                    bool _5106 = _5081 == 0.0f;
                    precise float _5110 = (-0.0f) - ((_5094 || _5095) ? 0.0f : _5093);
                    precise float _5118 = _5076 * _5091;
                    bool _5119 = _5091 == 0.0f;
                    precise float _5123 = _3897 * _5068;
                    bool _5124 = march_k[212] != 0u;
                    uint _5128 = march_k[213];
                    precise float _5134 = _3897 * _5081;
                    precise float _5138 = _3897 * _5091;
                    precise float _5147 = (-0.0f) - ((_5124 || _5095) ? 0.0f : _5123);
                    precise float _5150 = (-0.0f) - ((_5094 || _5106) ? 0.0f : _5105);
                    uint _5153 = march_k[214];
                    precise float _5159 = (-0.0f) - ((_5124 || _5106) ? 0.0f : _5134);
                    precise float _5162 = (-0.0f) - ((_5094 || _5119) ? 0.0f : _5118);
                    precise float _5170 = (-0.0f) - ((_5124 || _5119) ? 0.0f : _5138);
                    uint _5175 = march_k[215];
                    uint _5195 = march_k[216];
                    uint _5215 = march_k[217];
                    float4 _5220 = heap_tex3d(_5215).SampleLevel(samp4, float3(mad(asfloat(_78[(_5070 > 74u) ? 74u : _5070]), _4985, mad(_5045, 4.0f, _5147)), mad(asfloat(_78[(_5099 > 74u) ? 74u : _5099]), _4985, mad(_5049, 4.0f, _5159)), mad(asfloat(_78[(_5128 > 74u) ? 74u : _5128]), _4985, mad(_5055, 4.0f, _5170))), 0.0f);
                    float _5222 = _5220.x;
                    precise float _5226 = _5222 - _4991;
                    precise float _5227 = heap_tex3d(_5215).SampleLevel(samp4, float3(mad(asfloat(_78[(_5153 > 74u) ? 74u : _5153]), _4985, mad(_5045, 4.0f, _5110)), mad(asfloat(_78[(_5175 > 74u) ? 74u : _5175]), _4985, mad(_5049, 4.0f, _5150)), mad(asfloat(_78[(_5195 > 74u) ? 74u : _5195]), _4985, mad(_5055, 4.0f, _5162))), 0.0f).x - _5222;
                    float _5228 = mad(_3897, _5227, _5226);
                    precise float _5229 = _5228 * _5027;
                    float _5234 = clamp(((_5228 == 0.0f) || (_5027 == 0.0f)) ? 0.0f : _5229, 0.0f, 1.0f);
                    precise float _5235 = _5234 * _5234;
                    precise float _5236 = (-2.0f) * _5234;
                    precise float _5237 = _5236 + 3.0f;
                    precise float _5239 = _5235 * _5237;
                    precise float _5244 = (-0.0f) - _5235;
                    float _5246 = mad(mad(_5244, _5237, 1.0f), _5017, ((_5235 == 0.0f) || (_5237 == 0.0f)) ? 0.0f : _5239);
                    float _5247 = asfloat(_4951);
                    precise float _5248 = _5246 * _5247;
                    bool _5249 = _5246 == 0.0f;
                    float _5254 = asfloat(_4950);
                    precise float _5255 = _5246 * _5254;
                    float _5260 = asfloat(_4949);
                    precise float _5261 = _5246 * _5260;
                    float _5266 = asfloat(_4941);
                    precise float _5267 = _5246 * _5266;
                    float _5272 = asfloat(_4940);
                    precise float _5273 = _5246 * _5272;
                    float _5278 = asfloat(_4942);
                    precise float _5279 = _5246 * _5278;
                    _11781 = asuint((_5249 || (_5272 == 0.0f)) ? 0.0f : _5273);
                    _11782 = asuint((_5249 || (_5266 == 0.0f)) ? 0.0f : _5267);
                    _11783 = asuint((_5249 || (_5278 == 0.0f)) ? 0.0f : _5279);
                    _11784 = asuint((_5249 || (_5260 == 0.0f)) ? 0.0f : _5261);
                    _11785 = asuint((_5249 || (_5254 == 0.0f)) ? 0.0f : _5255);
                    _11786 = asuint((_5249 || (_5247 == 0.0f)) ? 0.0f : _5248);
                }
                _5284 = _11781;
                _5285 = _11782;
                _5286 = _11783;
                _5287 = _11784;
                _5288 = _11785;
                _1717 = _11786;
            }
            else
            {
                _5284 = _4940;
                _5285 = _4941;
                _5286 = _4942;
                _5287 = _4949;
                _5288 = _4950;
                _1717 = _4951;
            }
            float4 _5322 = float4(asfloat(march_k[218]), asfloat(march_k[219]), asfloat(march_k[220]), asfloat(march_k[221]));
            float _5323 = asfloat(march_k[222]);
            float4 _5342 = float4(asfloat(march_k[223]), asfloat(march_k[224]), asfloat(march_k[225]), asfloat(march_k[226]));
            float _5343 = asfloat(march_k[227]);
            float4 _5363 = float4(asfloat(march_k[228]), asfloat(march_k[229]), asfloat(march_k[230]), asfloat(march_k[231]));
            float _5364 = asfloat(march_k[232]);
            precise float _5368 = _5323 * _3866;
            bool _5370 = _3866 == 0.0f;
            precise float _5373 = _5343 * _3866;
            precise float _5377 = _5364 * _3866;
            precise float _5387 = _5322.w + mad(_5322.z, _3873, mad(_5322.y, _3865, ((_5323 == 0.0f) || _5370) ? 0.0f : _5368));
            precise float _5388 = _5342.w + mad(_5342.z, _3873, mad(_5342.y, _3865, ((_5343 == 0.0f) || _5370) ? 0.0f : _5373));
            precise float _5389 = _5363.w + mad(_5363.z, _3873, mad(_5363.y, _3865, ((_5364 == 0.0f) || _5370) ? 0.0f : _5377));
            float _5390 = mad(_5387, 2.0f, -1.0f);
            float _5392 = mad(_5388, 2.0f, -1.0f);
            uint _5398 = 2147483647u & asuint(_5390);
            uint _5399 = 2147483647u & asuint(_5392);
            uint _5439;
            uint _5440;
            uint _5441;
            uint _5442;
            if ((abs(_5392) > 1.0f) || (abs(_5390) > 1.0f))
            {
                _5439 = 1065353216u;
                _5440 = 0u;
                _5441 = 0u;
                _5442 = 0u;
            }
            else
            {
                float4 _5414 = heap_tex2d(march_k[516]).SampleLevel(samp0, float2(_5387, _5388), 1.0f);
                precise float _5431 = (-0.89999997615814208984375f) + ((((_5398 | _5399) & 2147483647u) == 0u) ? asfloat(_5398 & _5399) : max(asfloat(_5398), asfloat(_5399)));
                precise float _5433 = 10.0f * _5431;
                _5439 = asuint(clamp((_5431 == 0.0f) ? 0.0f : _5433, 0.0f, 1.0f));
                _5440 = asuint(_5414.x);
                _5441 = asuint(_5414.y);
                _5442 = asuint(_5414.z);
            }
            precise float _5445 = (-0.0f) - asfloat(_5440);
            float _5446 = mad(asfloat(_5441), _5389, _5445);
            float _5451 = ((asuint(_5446) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5446);
            uint _5455 = _5442 | asuint(_5451);
            float _5459 = ((_5455 & 2147483647u) == 0u) ? asfloat(_5455) : min(asfloat(_5442), _5451);
            precise float _5460 = (-1.44269502162933349609375f) * _5459;
            float3 _5474 = float3(asfloat(march_k[233]), asfloat(march_k[234]), asfloat(march_k[235]));
            float4 _5488 = float4(asfloat(march_k[236]), asfloat(march_k[237]), asfloat(march_k[238]), asfloat(march_k[239]));
            precise float _5502 = _5474.y + exp2((_5459 == 0.0f) ? 0.0f : _5460);
            float _5505 = clamp(mad(_1718, _5488.z, _5488.w), 0.0f, 1.0f);
            bool _5506 = march_k[240] != 0u;
            float _5511 = clamp(((asuint(_5502) & 2147483647u) == 0u) ? _5502 : max(_5502, _5502), 0.0f, 1.0f);
            precise float _5512 = 1.0f - _5502;
            float _5513 = clamp(_5512, 0.0f, 1.0f);
            precise float _5514 = _5505 * _4978;
            bool _5516 = _4978 == 0.0f;
            float _5518 = ((_5505 == 0.0f) || _5516) ? 0.0f : _5514;
            uint _5519 = asuint(_5518);
            precise float _5520 = _5474.z - _5511;
            float _5521 = asfloat(_5439);
            precise float _5522 = _5513 * _5521;
            float _5527 = mad(_5520, _5521, _5511);
            uint _7045;
            uint _7046;
            uint _7047;
            uint _7048;
            uint _7049;
            uint _7050;
            if (_5506)
            {
                _7045 = 1065353216u;
                _7046 = 1065353216u;
                _7047 = 1065353216u;
                _7048 = _5519;
                _7049 = _5519;
                _7050 = _5519;
            }
            else
            {
                uint _11750;
                uint _11753;
                uint _11756;
                uint _11759;
                uint _11762;
                uint _11765;
                if (_1317 > _1741)
                {
                    precise float _5529 = (-16.0f) + _1718;
                    precise float _5531 = 0.071428574621677398681640625f * _5529;
                    uint _5597 = march_k[241];
                    precise float _5608 = asfloat(march_k[242]);
                    precise float _5609 = _1234 * _5608;
                    bool _5613 = march_k[243] != 0u;
                    precise float _5615 = asfloat(march_k[244]);
                    precise float _5618 = asfloat(march_k[245]);
                    precise float _5619 = asfloat(march_k[246]);
                    float _5620 = mad(_1242, _5619, mad(_1238, _5615, (_1376 || (_5608 == 0.0f)) ? 0.0f : _5609));
                    float _5633 = asfloat(march_k[247]);
                    float _5634 = asfloat(march_k[248]);
                    float _5635 = asfloat(march_k[249]);
                    float _5649 = asfloat(march_k[250]);
                    float _5650 = asfloat(march_k[251]);
                    float _5651 = asfloat(march_k[252]);
                    float _5665 = asfloat(march_k[253]);
                    float _5666 = asfloat(march_k[254]);
                    float _5667 = asfloat(march_k[255]);
                    precise float _5668 = _5620 * _5620;
                    precise float _5674 = asfloat(march_k[256]);
                    precise float _5675 = (-0.0f) - mad(mad(_5668, -0.698131024837493896484375f, -0.872663974761962890625f), _5620, 1.57079637050628662109375f);
                    precise float _5676 = 0.3183098733425140380859375f * _5675;
                    precise float _5680 = ((_5675 == 0.0f) ? 0.0f : _5676) + 1.0f;
                    float _5681 = clamp(_5680, 0.0f, 1.0f);
                    precise float _5682 = _5633 * _3866;
                    bool _5683 = march_k[257] != 0u;
                    precise float _5686 = _5634 * _3866;
                    bool _5687 = march_k[258] != 0u;
                    precise float _5690 = _5635 * _3866;
                    bool _5691 = march_k[259] != 0u;
#ifndef LARP_GATHER_CASCADES
                    float _5712 = asfloat(march_k[260]);
                    float _5713 = asfloat(march_k[261]);
                    float _5714 = asfloat(march_k[262]);
                    float _5728 = asfloat(march_k[263]);
                    float _5729 = asfloat(march_k[264]);
                    float _5730 = asfloat(march_k[265]);
                    float _5744 = asfloat(march_k[266]);
                    float _5745 = asfloat(march_k[267]);
                    float _5746 = asfloat(march_k[268]);
                    float _5760 = asfloat(march_k[269]);
                    float _5761 = asfloat(march_k[270]);
                    float _5762 = asfloat(march_k[271]);
                    float _5777 = asfloat(march_k[272]);
                    uint _5778 = march_k[273];
                    float _5779 = asfloat(march_k[274]);
                    uint _5780 = march_k[275];
                    float _5781 = asfloat(march_k[276]);
                    uint _5782 = march_k[277];
                    float _5796 = asfloat(march_k[278]);
                    float _5797 = asfloat(march_k[279]);
                    float _5798 = asfloat(march_k[280]);
                    float _5813 = asfloat(march_k[281]);
                    float _5814 = asfloat(march_k[282]);
                    float _5815 = asfloat(march_k[283]);
                    float _5829 = asfloat(march_k[284]);
                    float _5830 = asfloat(march_k[285]);
                    float _5831 = asfloat(march_k[286]);
#endif
                    precise float _5832 = (-0.0f) - _5681;
                    float _5834 = mad(_5665, _3873, mad(_5649, _3865, (_5683 || _5370) ? 0.0f : _5682));
                    float _5835 = mad(_5666, _3873, mad(_5650, _3865, (_5687 || _5370) ? 0.0f : _5686));
                    float _5836 = mad(_5667, _3873, mad(_5651, _3865, (_5691 || _5370) ? 0.0f : _5690));
                    float _5838 = round(mad(mad(_5832, _5674, -1.0f), clamp((_5529 == 0.0f) ? 0.0f : _5531, 0.0f, 1.0f), mad(_5681, _5674, 2.0f)));
                    uint _5839 = asuint(_5838);
                    float _5846 = (((1065353216u | _5839) & 2147483647u) == 0u) ? asfloat(1065353216u & _5839) : max(1.0f, _5838);
#ifdef LARP_GATHER_CASCADES
                    uint shadowR, shadowG, shadowB;
                    if (!gather_shadow_terms(
                        _1188, _1718, _1739, _5846, _4979,
                        _607, _608, _609, _732, _733, _734,
                        _836, _838, _883,
                        _5633, _5634, _5635, _5649, _5650, _5651,
                        _5665, _5666, _5667, _5683, _5687, _5691,
                        _5834, _5835, _5836,
                        shadowR, shadowG, shadowB))
                    {
                        _11610 = false;
                        _11630 = _800;
                        _11632 = _800;
                        _11634 = _800;
                        _11636 = _800;
                        _11638 = _800;
                        _11640 = _800;
                        _11642 = _800;
                        _11644 = _800;
                        _11646 = _800;
                        _11648 = _800;
                        _11650 = _800;
                        _11652 = _800;
                        _11654 = _800;
                        _11656 = _800;
                        _11658 = _800;
                        _11660 = _800;
                        _11662 = _800;
                        _11664 = _800;
                        _11666 = _800;
                        _11668 = _800;
                        _11670 = _800;
                        _11672 = _800;
                        _11674 = _800;
                        break;
                    }
                    _11750 = shadowR;
                    _11753 = shadowG;
                    _11756 = shadowB;
                    _11759 = shadowG;
                    _11762 = shadowR;
                    _11765 = shadowB;
#else
                    float _5848 = mad(_5712, _5834, _5777);
                    float _5850 = mad(_5713, _5835, _5779);
                    float _5852 = mad(_5714, _5836, _5781);
                    float _5854 = abs(_5848);
                    float _5855 = abs(_5850);
                    uint _5857 = asuint(_5854);
                    uint _5858 = asuint(_5855);
                    float _5864 = (((_5857 | _5858) & 2147483647u) == 0u) ? asfloat(_5857 & _5858) : max(_5854, _5855);
                    uint _5865 = asuint(_5864);
                    uint _5888;
                    if (_5597 == 0u)
                    {
                        _5888 = _5865;
                    }
                    else
                    {
                        precise float _5866 = (-0.5f) + _5852;
                        precise float _5868 = (-0.4000000059604644775390625f) + abs(_5866);
                        float _5874 = ((asuint(_5868) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5868);
                        precise float _5875 = 5.000000476837158203125f * _5874;
                        float _5878 = (_5874 == 0.0f) ? 0.0f : _5875;
                        uint _5879 = asuint(_5878);
                        _5888 = asuint((((_5879 | _5865) & 2147483647u) == 0u) ? asfloat(_5879 & _5865) : max(_5878, _5864));
                    }
                    uint _5903;
                    if (_5618 > asfloat(_5888))
                    {
                        uint _5891 = march_k[287];
                        _5903 = (asuint(asfloat(heap_bab(_281).Load((min(((_5891 < _292) ? 1324u : _5891), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                    }
                    else
                    {
                        _5903 = 8u;
                    }
                    float _5904 = mad(_5728, _5834, _5796);
                    float _5906 = mad(_5729, _5835, _5797);
                    float _5908 = mad(_5730, _5836, _5798);
                    float _5910 = abs(_5904);
                    float _5911 = abs(_5906);
                    uint _5913 = asuint(_5910);
                    uint _5914 = asuint(_5911);
                    float _5920 = (((_5913 | _5914) & 2147483647u) == 0u) ? asfloat(_5913 & _5914) : max(_5910, _5911);
                    uint _5921 = asuint(_5920);
                    uint _5942;
                    if (_5613)
                    {
                        precise float _5922 = (-0.5f) + _5908;
                        precise float _5924 = (-0.4000000059604644775390625f) + abs(_5922);
                        float _5929 = ((asuint(_5924) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5924);
                        precise float _5930 = 5.000000476837158203125f * _5929;
                        float _5932 = (_5929 == 0.0f) ? 0.0f : _5930;
                        uint _5933 = asuint(_5932);
                        _5942 = asuint((((_5933 | _5921) & 2147483647u) == 0u) ? asfloat(_5933 & _5921) : max(_5932, _5920));
                    }
                    else
                    {
                        _5942 = _5921;
                    }
                    uint _5946 = (_5618 > asfloat(_5942)) ? (2u | _5903) : _5903;
                    float _5947 = mad(_5744, _5834, _5813);
                    float _5949 = mad(_5745, _5835, _5814);
                    float _5951 = mad(_5746, _5836, _5815);
                    float _5953 = abs(_5947);
                    float _5954 = abs(_5949);
                    uint _5956 = asuint(_5953);
                    uint _5957 = asuint(_5954);
                    float _5963 = (((_5956 | _5957) & 2147483647u) == 0u) ? asfloat(_5956 & _5957) : max(_5953, _5954);
                    uint _5964 = asuint(_5963);
                    uint _5985;
                    if (_5613)
                    {
                        precise float _5965 = (-0.5f) + _5951;
                        precise float _5967 = (-0.4000000059604644775390625f) + abs(_5965);
                        float _5972 = ((asuint(_5967) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5967);
                        precise float _5973 = 5.000000476837158203125f * _5972;
                        float _5975 = (_5972 == 0.0f) ? 0.0f : _5973;
                        uint _5976 = asuint(_5975);
                        _5985 = asuint((((_5976 | _5964) & 2147483647u) == 0u) ? asfloat(_5976 & _5964) : max(_5975, _5963));
                    }
                    else
                    {
                        _5985 = _5964;
                    }
                    float _5990 = mad(_5761, _5835, _5830);
                    float _5992 = mad(_5760, _5834, _5829);
                    float _5994 = mad(_5762, _5836, _5831);
                    float _5996 = abs(_5992);
                    float _5997 = abs(_5990);
                    uint _5999 = asuint(_5996);
                    uint _6000 = asuint(_5997);
                    float _6006 = (((_5999 | _6000) & 2147483647u) == 0u) ? asfloat(_5999 & _6000) : max(_5996, _5997);
                    uint _6007 = asuint(_6006);
                    uint _6028;
                    if (_5613)
                    {
                        precise float _6008 = (-0.5f) + _5994;
                        precise float _6010 = (-0.4000000059604644775390625f) + abs(_6008);
                        float _6015 = ((asuint(_6010) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6010);
                        precise float _6016 = 5.000000476837158203125f * _6015;
                        float _6018 = (_6015 == 0.0f) ? 0.0f : _6016;
                        uint _6019 = asuint(_6018);
                        _6028 = asuint((((_6019 | _6007) & 2147483647u) == 0u) ? asfloat(_6019 & _6007) : max(_6018, _6006));
                    }
                    else
                    {
                        _6028 = _6007;
                    }
                    uint _6029 = firstbitlow((_5618 > asfloat(_5985)) ? (4u | _5946) : _5946);
                    bool _6030 = 1u == _6029;
                    bool _6031 = 2u == _6029;
                    bool _6032 = 3u == _6029;
                    precise float _6037 = 0.5f + float(int(_6029));
                    uint _6040 = _6031 ? asuint(_5951) : (_6030 ? asuint(_5908) : asuint(_5852));
                    uint _6042 = _6032 ? asuint(_5992) : (_6031 ? asuint(_5947) : (_6030 ? asuint(_5904) : asuint(_5848)));
                    uint _6043 = _6032 ? asuint(_5994) : _6040;
                    precise float _6045 = _6037 + asfloat(_6032 ? asuint(_5990) : (_6031 ? asuint(_5949) : (_6030 ? asuint(_5906) : asuint(_5850))));
                    precise float _6047 = 0.5f + asfloat(_6042);
                    uint _6048 = asuint(_6047);
                    precise float _6049 = 0.25f * _6045;
                    float _6051 = (_6045 == 0.0f) ? 0.0f : _6049;
                    uint _6052 = asuint(_6051);
                    bool _6053 = 1.0f < _5846;
                    uint _6900;
                    uint _6901;
                    uint _6902;
                    uint _6903;
                    uint _6904;
                    uint _6905;
                    uint _6906;
                    uint _6907;
                    uint _6908;
                    uint _6909;
                    uint _6910;
                    uint _6911;
                    if (_6053)
                    {
                        precise float _6054 = _1739 + _1718;
                        precise float _6058 = 1.0f / _5846;
                        precise float _6061 = _732 + mad(_1718, _607, _883);
                        precise float _6063 = _733 + mad(_1718, _608, _836);
                        precise float _6064 = _732 + mad(_6054, _607, _883);
                        precise float _6065 = _733 + mad(_6054, _608, _836);
                        precise float _6066 = _734 + mad(_6054, _609, _838);
                        precise float _6067 = _734 + mad(_1718, _609, _838);
                        precise float _6068 = _1188 * _6058;
                        bool _6070 = _6058 == 0.0f;
                        float _6072 = ((_1188 == 0.0f) || _6070) ? 0.0f : _6068;
                        precise float _6073 = _5633 * _6061;
                        bool _6074 = _6061 == 0.0f;
                        precise float _6077 = _5634 * _6061;
                        precise float _6080 = _5635 * _6061;
                        precise float _6083 = _5633 * _6064;
                        bool _6084 = _6064 == 0.0f;
                        precise float _6087 = _5634 * _6064;
                        precise float _6090 = _5635 * _6064;
                        float _6099 = mad(_5665, _6067, mad(_5649, _6063, (_5683 || _6074) ? 0.0f : _6073));
                        float _6101 = mad(_5666, _6067, mad(_5650, _6063, (_5687 || _6074) ? 0.0f : _6077));
                        precise float _6103 = (-1.0f) + _1188;
                        float _6105 = mad(_5667, _6067, mad(_5651, _6063, (_5691 || _6074) ? 0.0f : _6080));
                        precise float _6106 = mad(_5665, _6066, mad(_5649, _6065, (_5683 || _6084) ? 0.0f : _6083)) - _6099;
                        uint _6107 = asuint(_6106);
                        precise float _6108 = mad(_5666, _6066, mad(_5650, _6065, (_5687 || _6084) ? 0.0f : _6087)) - _6101;
                        precise float _6109 = _6103 + _5846;
                        uint _6110 = asuint(_6109);
                        precise float _6111 = mad(_5667, _6066, mad(_5651, _6065, (_5691 || _6084) ? 0.0f : _6090)) - _6105;
                        float _6112 = mad(_6072, _6106, _6099);
                        uint _6113 = asuint(_6112);
                        float _6114 = mad(_6072, _6108, _6101);
                        precise float _6115 = _6109 * _6058;
                        float _6118 = ((_6109 == 0.0f) || _6070) ? 0.0f : _6115;
                        float _6119 = mad(_6072, _6111, _6105);
                        uint _6120 = asuint(_6119);
                        float _6121 = mad(_5712, _6112, _5777);
                        float _6123 = mad(_5713, _6114, _5779);
                        float _6125 = mad(_6118, _6106, _6099);
                        float _6126 = mad(_6118, _6108, _6101);
                        float _6127 = mad(_6118, _6111, _6105);
                        float _6128 = mad(_5714, _6119, _5781);
                        float _6130 = abs(_6121);
                        float _6131 = abs(_6123);
                        uint _6133 = asuint(_6130);
                        uint _6134 = asuint(_6131);
                        float _6140 = (((_6133 | _6134) & 2147483647u) == 0u) ? asfloat(_6133 & _6134) : max(_6130, _6131);
                        uint _6141 = asuint(_6140);
                        uint _6162;
                        if (_5613)
                        {
                            precise float _6142 = (-0.5f) + _6128;
                            precise float _6144 = (-0.4000000059604644775390625f) + abs(_6142);
                            float _6149 = ((asuint(_6144) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6144);
                            precise float _6150 = 5.000000476837158203125f * _6149;
                            float _6152 = (_6149 == 0.0f) ? 0.0f : _6150;
                            uint _6153 = asuint(_6152);
                            _6162 = asuint((((_6153 | _6141) & 2147483647u) == 0u) ? asfloat(_6153 & _6141) : max(_6152, _6140));
                        }
                        else
                        {
                            _6162 = _6141;
                        }
                        uint _6176;
                        if (_5618 > asfloat(_6162))
                        {
                            uint _6165 = march_k[288];
                            _6176 = (asuint(asfloat(heap_bab(_281).Load((min(((_6165 < _292) ? 1324u : _6165), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                        }
                        else
                        {
                            _6176 = 8u;
                        }
                        float _6177 = mad(_5728, _6112, _5796);
                        float _6179 = mad(_5729, _6114, _5797);
                        float _6181 = mad(_5730, _6119, _5798);
                        float _6183 = abs(_6177);
                        float _6184 = abs(_6179);
                        uint _6186 = asuint(_6183);
                        uint _6187 = asuint(_6184);
                        float _6193 = (((_6186 | _6187) & 2147483647u) == 0u) ? asfloat(_6186 & _6187) : max(_6183, _6184);
                        uint _6194 = asuint(_6193);
                        uint _6215;
                        if (_5613)
                        {
                            precise float _6195 = (-0.5f) + _6181;
                            precise float _6197 = (-0.4000000059604644775390625f) + abs(_6195);
                            float _6202 = ((asuint(_6197) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6197);
                            precise float _6203 = 5.000000476837158203125f * _6202;
                            float _6205 = (_6202 == 0.0f) ? 0.0f : _6203;
                            uint _6206 = asuint(_6205);
                            _6215 = asuint((((_6206 | _6194) & 2147483647u) == 0u) ? asfloat(_6206 & _6194) : max(_6205, _6193));
                        }
                        else
                        {
                            _6215 = _6194;
                        }
                        uint _6219 = (_5618 > asfloat(_6215)) ? (2u | _6176) : _6176;
                        float _6220 = mad(_5744, _6112, _5813);
                        float _6222 = mad(_5745, _6114, _5814);
                        float _6224 = mad(_5746, _6119, _5815);
                        float _6226 = abs(_6220);
                        float _6227 = abs(_6222);
                        uint _6229 = asuint(_6226);
                        uint _6230 = asuint(_6227);
                        float _6236 = (((_6229 | _6230) & 2147483647u) == 0u) ? asfloat(_6229 & _6230) : max(_6226, _6227);
                        uint _6237 = asuint(_6236);
                        uint _6258;
                        if (_5613)
                        {
                            precise float _6238 = (-0.5f) + _6224;
                            precise float _6240 = (-0.4000000059604644775390625f) + abs(_6238);
                            float _6245 = ((asuint(_6240) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6240);
                            precise float _6246 = 5.000000476837158203125f * _6245;
                            float _6248 = (_6245 == 0.0f) ? 0.0f : _6246;
                            uint _6249 = asuint(_6248);
                            _6258 = asuint((((_6249 | _6237) & 2147483647u) == 0u) ? asfloat(_6249 & _6237) : max(_6248, _6236));
                        }
                        else
                        {
                            _6258 = _6237;
                        }
                        float _6263 = mad(_5760, _6112, _5829);
                        float _6265 = mad(_5761, _6114, _5830);
                        float _6267 = mad(_5762, _6119, _5831);
                        float _6269 = abs(_6263);
                        float _6270 = abs(_6265);
                        uint _6272 = asuint(_6269);
                        uint _6273 = asuint(_6270);
                        float _6279 = (((_6272 | _6273) & 2147483647u) == 0u) ? asfloat(_6272 & _6273) : max(_6269, _6270);
                        uint _6280 = asuint(_6279);
                        uint _6301;
                        if (_5613)
                        {
                            precise float _6281 = (-0.5f) + _6267;
                            precise float _6283 = (-0.4000000059604644775390625f) + abs(_6281);
                            float _6288 = ((asuint(_6283) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6283);
                            precise float _6289 = 5.000000476837158203125f * _6288;
                            float _6291 = (_6288 == 0.0f) ? 0.0f : _6289;
                            uint _6292 = asuint(_6291);
                            _6301 = asuint((((_6292 | _6280) & 2147483647u) == 0u) ? asfloat(_6292 & _6280) : max(_6291, _6279));
                        }
                        else
                        {
                            _6301 = _6280;
                        }
                        uint _6302 = firstbitlow((_5618 > asfloat(_6258)) ? (4u | _6219) : _6219);
                        bool _6303 = 1u == _6302;
                        bool _6304 = 2u == _6302;
                        bool _6305 = 3u == _6302;
                        precise float _6312 = 0.5f + float(int(_6302));
                        float _6316 = mad(_5712, _6125, _5777);
                        float _6318 = mad(_5713, _6126, _5779);
                        precise float _6321 = _6312 + asfloat(_6305 ? asuint(_6265) : (_6304 ? asuint(_6222) : (_6303 ? asuint(_6179) : asuint(_6123))));
                        float _6323 = mad(_5714, _6127, _5781);
                        precise float _6326 = 0.5f + asfloat(_6305 ? asuint(_6263) : (_6304 ? asuint(_6220) : (_6303 ? asuint(_6177) : asuint(_6121))));
                        float _6327 = abs(_6316);
                        float _6328 = abs(_6318);
                        uint _6330 = asuint(_6327);
                        uint _6331 = asuint(_6328);
                        float _6337 = (((_6330 | _6331) & 2147483647u) == 0u) ? asfloat(_6330 & _6331) : max(_6327, _6328);
                        uint _6338 = asuint(_6337);
                        precise float _6339 = 0.25f * _6321;
                        float _6341 = (_6321 == 0.0f) ? 0.0f : _6339;
                        uint _6362;
                        if (_5613)
                        {
                            precise float _6342 = (-0.5f) + _6323;
                            precise float _6344 = (-0.4000000059604644775390625f) + abs(_6342);
                            float _6349 = ((asuint(_6344) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6344);
                            precise float _6350 = 5.000000476837158203125f * _6349;
                            float _6352 = (_6349 == 0.0f) ? 0.0f : _6350;
                            uint _6353 = asuint(_6352);
                            _6362 = asuint((((_6353 | _6338) & 2147483647u) == 0u) ? asfloat(_6353 & _6338) : max(_6352, _6337));
                        }
                        else
                        {
                            _6362 = _6338;
                        }
                        uint _6376;
                        if (_5618 > asfloat(_6362))
                        {
                            uint _6365 = march_k[289];
                            _6376 = (asuint(asfloat(heap_bab(_281).Load((min(((_6365 < _292) ? 1324u : _6365), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                        }
                        else
                        {
                            _6376 = 8u;
                        }
                        float _6377 = mad(_5728, _6125, _5796);
                        float _6379 = mad(_5729, _6126, _5797);
                        float _6381 = mad(_5730, _6127, _5798);
                        float _6383 = abs(_6377);
                        float _6384 = abs(_6379);
                        uint _6386 = asuint(_6383);
                        uint _6387 = asuint(_6384);
                        float _6393 = (((_6386 | _6387) & 2147483647u) == 0u) ? asfloat(_6386 & _6387) : max(_6383, _6384);
                        uint _6394 = asuint(_6393);
                        uint _6415;
                        if (_5613)
                        {
                            precise float _6395 = (-0.5f) + _6381;
                            precise float _6397 = (-0.4000000059604644775390625f) + abs(_6395);
                            float _6402 = ((asuint(_6397) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6397);
                            precise float _6403 = 5.000000476837158203125f * _6402;
                            float _6405 = (_6402 == 0.0f) ? 0.0f : _6403;
                            uint _6406 = asuint(_6405);
                            _6415 = asuint((((_6406 | _6394) & 2147483647u) == 0u) ? asfloat(_6406 & _6394) : max(_6405, _6393));
                        }
                        else
                        {
                            _6415 = _6394;
                        }
                        uint _6419 = (_5618 > asfloat(_6415)) ? (2u | _6376) : _6376;
                        float _6420 = mad(_5744, _6125, _5813);
                        float _6422 = mad(_5745, _6126, _5814);
                        float _6424 = mad(_5746, _6127, _5815);
                        float _6426 = abs(_6420);
                        float _6427 = abs(_6422);
                        uint _6429 = asuint(_6426);
                        uint _6430 = asuint(_6427);
                        float _6436 = (((_6429 | _6430) & 2147483647u) == 0u) ? asfloat(_6429 & _6430) : max(_6426, _6427);
                        uint _6437 = asuint(_6436);
                        uint _6458;
                        if (_5613)
                        {
                            precise float _6438 = (-0.5f) + _6424;
                            precise float _6440 = (-0.4000000059604644775390625f) + abs(_6438);
                            float _6445 = ((asuint(_6440) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6440);
                            precise float _6446 = 5.000000476837158203125f * _6445;
                            float _6448 = (_6445 == 0.0f) ? 0.0f : _6446;
                            uint _6449 = asuint(_6448);
                            _6458 = asuint((((_6449 | _6437) & 2147483647u) == 0u) ? asfloat(_6449 & _6437) : max(_6448, _6436));
                        }
                        else
                        {
                            _6458 = _6437;
                        }
                        float _6462 = asfloat(_6305 ? asuint(_6267) : (_6304 ? asuint(_6224) : (_6303 ? asuint(_6181) : asuint(_6128))));
                        bool _6463 = 1.0f < _6462;
                        bool _6465 = 0.0f > _6462;
                        uint _6466 = firstbitlow((_5618 > asfloat(_6458)) ? (4u | _6419) : _6419);
                        bool _6467 = 1u == _6466;
                        bool _6468 = 2u == _6466;
                        bool _6469 = 3u == _6466;
                        precise float _6480 = 0.5f + float(int(_6466));
                        uint _6485 = _6469 ? asuint(mad(_5760, _6125, _5829)) : (_6468 ? asuint(_6420) : (_6467 ? asuint(_6377) : asuint(_6316)));
                        precise float _6487 = _6480 + asfloat(_6469 ? asuint(mad(_5761, _6126, _5830)) : (_6468 ? asuint(_6422) : (_6467 ? asuint(_6379) : asuint(_6318))));
                        uint _6488 = _6469 ? asuint(mad(_5762, _6127, _5831)) : (_6468 ? asuint(_6424) : (_6467 ? asuint(_6381) : asuint(_6323)));
                        precise float _6490 = 0.5f + asfloat(_6485);
                        precise float _6491 = 0.25f * _6487;
                        float _6493 = (_6487 == 0.0f) ? 0.0f : _6491;
                        bool _6495 = _6465 ? false : (!_6463);
                        uint _11769;
                        uint _11770;
                        uint _11771;
                        uint _11772;
                        uint _11773;
                        uint _11774;
                        uint _11775;
                        uint _11776;
                        uint _11777;
                        uint _11778;
                        uint _11779;
                        uint _11780;
                        if (4294967295u == (_6495 ? (((abs(asfloat(_6495 ? (_6305 ? _6301 : (_6495 ? (_6304 ? _6258 : (_6495 ? (_6303 ? _6215 : _6162) : _6485)) : _6485)) : _6485)) <= 0.5f) && (_6465 ? false : (_6463 ? false : true))) ? 4294967295u : 0u) : 0u))
                        {
                            uint _6553;
                            uint _6554;
                            uint _6555;
                            if (heap_tex2d(march_k[517]).SampleLevel(samp6, float2(_6047, _6051), 0.0f).x < asfloat(_6043))
                            {
                                float4 _6545 = heap_tex2d(march_k[518]).SampleLevel(samp0, float2(_6047, _6051), 0.0f);
                                _6553 = asuint(_6545.x);
                                _6554 = asuint(_6545.y);
                                _6555 = asuint(_6545.z);
                            }
                            else
                            {
                                _6553 = 1065353216u;
                                _6554 = 1065353216u;
                                _6555 = 1065353216u;
                            }
                            precise float _6556 = (-1.0f) + _5846;
                            bool _6558 = 1.0f < _6556;
                            uint _6568 = march_k[290];
                            uint _6579 = asuint(heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(_6326, _6341), _6462).xxxx.x);
                            bool _6580 = _6302 == _6466;
                            uint _6631;
                            uint _6632;
                            uint _6633;
                            uint _6634;
                            uint _6635;
                            uint _6636;
                            if (_6580)
                            {
                                uint _6617;
                                uint _6618;
                                uint _6619;
                                uint _6620;
                                uint _6621;
                                if (_6558)
                                {
                                    bool _11616;
                                    uint _6581 = 0u;
                                    uint _6583 = 1065353216u;
                                    uint _6585 = _6579;
                                    uint _6584;
                                    uint _6586;
                                    uint _6592;
                                    uint _6604;
                                    uint _6606;
                                    bool _6615;
                                    for (;;)
                                    {
                                        precise float _6587 = 1.0f / _6556;
                                        precise float _6588 = _6487 - _6321;
                                        precise float _6589 = _6490 - _6326;
                                        precise float _6591 = asfloat(_6488) - _6462;
                                        _6592 = asuint(_6591);
                                        precise float _6593 = 0.25f * _6588;
                                        float _6596 = asfloat(_6583);
                                        precise float _6597 = _6596 * _6587;
                                        float _6601 = ((_6596 == 0.0f) || (_6587 == 0.0f)) ? 0.0f : _6597;
                                        precise float _6602 = 1.0f + _6596;
                                        _6584 = asuint(_6602);
                                        float _6603 = mad(_6601, _6589, _6326);
                                        _6604 = asuint(_6603);
                                        float _6605 = mad((_6588 == 0.0f) ? 0.0f : _6593, _6601, _6341);
                                        _6606 = asuint(_6605);
                                        precise float _6614 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(_6603, _6605), mad(_6601, _6591, _6462)).xxxx.x + asfloat(_6585);
                                        _6586 = asuint(_6614);
                                        _6615 = _6602 >= _6556;
                                        if (_6615)
                                        {
                                            _11616 = false;
                                            break;
                                        }
                                        else
                                        {
                                            uint _6582 = _6581 + 1u;
                                            if (_6582 < 4096u)
                                            {
                                                _6581 = _6582;
                                                _6583 = _6584;
                                                _6585 = _6586;
                                                continue;
                                            }
                                            else
                                            {
                                                _11616 = true;
                                                break;
                                            }
                                        }
                                    }
                                    if (_11616)
                                    {
                                        _11610 = false;
                                        _11630 = _800;
                                        _11632 = _800;
                                        _11634 = _800;
                                        _11636 = _800;
                                        _11638 = _800;
                                        _11640 = _800;
                                        _11642 = _800;
                                        _11644 = _800;
                                        _11646 = _800;
                                        _11648 = _800;
                                        _11650 = _800;
                                        _11652 = _800;
                                        _11654 = _800;
                                        _11656 = _800;
                                        _11658 = _800;
                                        _11660 = _800;
                                        _11662 = _800;
                                        _11664 = _800;
                                        _11666 = _800;
                                        _11668 = _800;
                                        _11670 = _800;
                                        _11672 = _800;
                                        _11674 = _800;
                                        break;
                                    }
                                    _6617 = _6606;
                                    _6618 = _6604;
                                    _6619 = _6592;
                                    _6620 = _6584;
                                    _6621 = _6586;
                                }
                                else
                                {
                                    _6617 = _5780;
                                    _6618 = _5782;
                                    _6619 = _6113;
                                    _6620 = _6110;
                                    _6621 = _6579;
                                }
                                precise float _6629 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(_6490, _6493), asfloat(_6488)).xxxx.x + asfloat(_6621);
                                _6631 = asuint(_6629);
                                _6632 = _6617;
                                _6633 = _6618;
                                _6634 = _6619;
                                _6635 = _6620;
                                _6636 = _6621;
                            }
                            else
                            {
                                _6631 = _5778;
                                _6632 = _5780;
                                _6633 = _5782;
                                _6634 = _6113;
                                _6635 = _6110;
                                _6636 = _6579;
                            }
                            uint _6866;
                            uint _6867;
                            uint _6868;
                            if (_6580)
                            {
                                _6866 = _6631;
                                _6867 = _6636;
                                _6868 = _6043;
                            }
                            else
                            {
                                uint _6855;
                                uint _6856;
                                if (_6558)
                                {
                                    uint _6640;
                                    uint _6642;
                                    uint _6850;
                                    bool _11618;
                                    uint _6637 = 0u;
                                    uint _6639 = _6636;
                                    uint _6641 = 1065353216u;
                                    float _6650;
                                    float _6670;
                                    float _6671;
                                    float _6672;
                                    uint _6675;
                                    uint _6678;
                                    float _6680;
                                    uint _6681;
                                    float _6692;
                                    uint _6693;
                                    for (;;)
                                    {
                                        precise float _6644 = asfloat(_6635) - _1188;
                                        precise float _6645 = 1.0f / _6556;
                                        precise float _6646 = _6644 * _6058;
                                        float _6649 = ((_6644 == 0.0f) || _6070) ? 0.0f : _6646;
                                        _6650 = asfloat(_6641);
                                        precise float _6651 = _6650 * _6645;
                                        float _6655 = ((_6650 == 0.0f) || (_6645 == 0.0f)) ? 0.0f : _6651;
                                        precise float _6656 = _6106 * _6649;
                                        bool _6658 = _6649 == 0.0f;
                                        precise float _6661 = _6108 * _6649;
                                        precise float _6665 = _6111 * _6649;
                                        _6670 = mad(_6655, ((_6106 == 0.0f) || _6658) ? 0.0f : _6656, asfloat(_6634));
                                        _6671 = mad(_6655, ((_6108 == 0.0f) || _6658) ? 0.0f : _6661, _6114);
                                        _6672 = mad(_6655, ((_6111 == 0.0f) || _6658) ? 0.0f : _6665, _6119);
                                        float _6674 = mad(_5712, _6670, asfloat(_6631));
                                        _6675 = asuint(_6674);
                                        float _6677 = mad(_5713, _6671, asfloat(_6632));
                                        _6678 = asuint(_6677);
                                        _6680 = mad(_5714, _6672, asfloat(_6633));
                                        _6681 = asuint(_6680);
                                        float _6682 = abs(_6674);
                                        float _6683 = abs(_6677);
                                        uint _6685 = asuint(_6682);
                                        uint _6686 = asuint(_6683);
                                        _6692 = (((_6685 | _6686) & 2147483647u) == 0u) ? asfloat(_6685 & _6686) : max(_6682, _6683);
                                        _6693 = asuint(_6692);
                                        uint _6714;
                                        if (_5613)
                                        {
                                            precise float _6694 = (-0.5f) + _6680;
                                            precise float _6696 = (-0.4000000059604644775390625f) + abs(_6694);
                                            float _6701 = ((asuint(_6696) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6696);
                                            precise float _6702 = 5.000000476837158203125f * _6701;
                                            float _6704 = (_6701 == 0.0f) ? 0.0f : _6702;
                                            uint _6705 = asuint(_6704);
                                            _6714 = asuint((((_6705 | _6693) & 2147483647u) == 0u) ? asfloat(_6705 & _6693) : max(_6704, _6692));
                                        }
                                        else
                                        {
                                            _6714 = _6693;
                                        }
                                        uint _6728;
                                        if (_5618 > asfloat(_6714))
                                        {
                                            uint _6717 = march_k[291];
                                            _6728 = (asuint(asfloat(heap_bab(_281).Load((min(((_6717 < _292) ? 1324u : _6717), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                                        }
                                        else
                                        {
                                            _6728 = 8u;
                                        }
                                        float _6729 = mad(_5728, _6670, _5796);
                                        float _6731 = mad(_5729, _6671, _5797);
                                        float _6733 = mad(_5730, _6672, _5798);
                                        float _6735 = abs(_6729);
                                        float _6736 = abs(_6731);
                                        uint _6738 = asuint(_6735);
                                        uint _6739 = asuint(_6736);
                                        float _6745 = (((_6738 | _6739) & 2147483647u) == 0u) ? asfloat(_6738 & _6739) : max(_6735, _6736);
                                        uint _6746 = asuint(_6745);
                                        uint _6767;
                                        if (_5613)
                                        {
                                            precise float _6747 = (-0.5f) + _6733;
                                            precise float _6749 = (-0.4000000059604644775390625f) + abs(_6747);
                                            float _6754 = ((asuint(_6749) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6749);
                                            precise float _6755 = 5.000000476837158203125f * _6754;
                                            float _6757 = (_6754 == 0.0f) ? 0.0f : _6755;
                                            uint _6758 = asuint(_6757);
                                            _6767 = asuint((((_6758 | _6746) & 2147483647u) == 0u) ? asfloat(_6758 & _6746) : max(_6757, _6745));
                                        }
                                        else
                                        {
                                            _6767 = _6746;
                                        }
                                        uint _6771 = (_5618 > asfloat(_6767)) ? (2u | _6728) : _6728;
                                        float _6772 = mad(_5744, _6670, _5813);
                                        float _6774 = mad(_5745, _6671, _5814);
                                        float _6776 = mad(_5746, _6672, _5815);
                                        float _6778 = abs(_6772);
                                        float _6779 = abs(_6774);
                                        uint _6781 = asuint(_6778);
                                        uint _6782 = asuint(_6779);
                                        float _6788 = (((_6781 | _6782) & 2147483647u) == 0u) ? asfloat(_6781 & _6782) : max(_6778, _6779);
                                        uint _6789 = asuint(_6788);
                                        uint _6810;
                                        if (_5613)
                                        {
                                            precise float _6790 = (-0.5f) + _6776;
                                            precise float _6792 = (-0.4000000059604644775390625f) + abs(_6790);
                                            float _6797 = ((asuint(_6792) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6792);
                                            precise float _6798 = 5.000000476837158203125f * _6797;
                                            float _6800 = (_6797 == 0.0f) ? 0.0f : _6798;
                                            uint _6801 = asuint(_6800);
                                            _6810 = asuint((((_6801 | _6789) & 2147483647u) == 0u) ? asfloat(_6801 & _6789) : max(_6800, _6788));
                                        }
                                        else
                                        {
                                            _6810 = _6789;
                                        }
                                        precise float _6815 = 1.0f + _6650;
                                        _6642 = asuint(_6815);
                                        uint _6816 = firstbitlow((_5618 > asfloat(_6810)) ? (4u | _6771) : _6771);
                                        bool _6817 = 1u == _6816;
                                        bool _6818 = 2u == _6816;
                                        bool _6819 = 3u == _6816;
                                        precise float _6830 = 0.5f + float(int(_6816));
                                        precise float _6837 = _6830 + asfloat(_6819 ? asuint(mad(_5761, _6671, _5830)) : (_6818 ? asuint(_6774) : (_6817 ? asuint(_6731) : _6678)));
                                        precise float _6840 = 0.5f + asfloat(_6819 ? asuint(mad(_5760, _6670, _5829)) : (_6818 ? asuint(_6772) : (_6817 ? asuint(_6729) : _6675)));
                                        precise float _6841 = 0.25f * _6837;
                                        float4 _6848 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(_6840, (_6837 == 0.0f) ? 0.0f : _6841), asfloat(_6819 ? asuint(mad(_5762, _6672, _5831)) : (_6818 ? asuint(_6776) : (_6817 ? asuint(_6733) : _6681)))).xxxx;
                                        float _6849 = _6848.x;
                                        _6850 = asuint(_6849);
                                        precise float _6852 = _6849 + asfloat(_6639);
                                        _6640 = asuint(_6852);
                                        if (_6815 >= _6556)
                                        {
                                            _11618 = false;
                                            break;
                                        }
                                        else
                                        {
                                            uint _6638 = _6637 + 1u;
                                            if (_6638 < 4096u)
                                            {
                                                _6637 = _6638;
                                                _6639 = _6640;
                                                _6641 = _6642;
                                                continue;
                                            }
                                            else
                                            {
                                                _11618 = true;
                                                break;
                                            }
                                        }
                                    }
                                    if (_11618)
                                    {
                                        _11610 = false;
                                        _11630 = _800;
                                        _11632 = _800;
                                        _11634 = _800;
                                        _11636 = _800;
                                        _11638 = _800;
                                        _11640 = _800;
                                        _11642 = _800;
                                        _11644 = _800;
                                        _11646 = _800;
                                        _11648 = _800;
                                        _11650 = _800;
                                        _11652 = _800;
                                        _11654 = _800;
                                        _11656 = _800;
                                        _11658 = _800;
                                        _11660 = _800;
                                        _11662 = _800;
                                        _11664 = _800;
                                        _11666 = _800;
                                        _11668 = _800;
                                        _11670 = _800;
                                        _11672 = _800;
                                        _11674 = _800;
                                        break;
                                    }
                                    _6855 = _6640;
                                    _6856 = _6850;
                                }
                                else
                                {
                                    _6855 = _6636;
                                    _6856 = _6043;
                                }
                                precise float _6864 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(_6490, _6493), asfloat(_6488)).xxxx.x + asfloat(_6855);
                                _6866 = asuint(_6864);
                                _6867 = _6855;
                                _6868 = _6856;
                            }
                            float _6869 = asfloat(_6866);
                            precise float _6870 = _6869 * _6058;
                            float _6873 = ((_6869 == 0.0f) || _6070) ? 0.0f : _6870;
                            float _6874 = asfloat(_6553);
                            precise float _6875 = _6873 * _6874;
                            bool _6876 = _6873 == 0.0f;
                            uint _6880 = asuint((_6876 || (_6874 == 0.0f)) ? 0.0f : _6875);
                            float _6881 = asfloat(_6554);
                            precise float _6882 = _6873 * _6881;
                            uint _6886 = asuint((_6876 || (_6881 == 0.0f)) ? 0.0f : _6882);
                            float _6887 = asfloat(_6555);
                            precise float _6888 = _6873 * _6887;
                            uint _6892 = asuint((_6876 || (_6887 == 0.0f)) ? 0.0f : _6888);
                            _11769 = _6880;
                            _11770 = _6886;
                            _11771 = _6892;
                            _11772 = _6886;
                            _11773 = _6880;
                            _11774 = _6892;
                            _11775 = _6635;
                            _11776 = _6107;
                            _11777 = _6120;
                            _11778 = _6867;
                            _11779 = asuint(_6556);
                            _11780 = _6868;
                        }
                        else
                        {
                            _11769 = _4979;
                            _11770 = _4979;
                            _11771 = _4979;
                            _11772 = _4979;
                            _11773 = _4979;
                            _11774 = _4979;
                            _11775 = _6110;
                            _11776 = _6107;
                            _11777 = _6120;
                            _11778 = _6048;
                            _11779 = _6052;
                            _11780 = _6043;
                        }
                        _6900 = _11769;
                        _6901 = _11770;
                        _6902 = _11771;
                        _6903 = _11772;
                        _6904 = _11773;
                        _6905 = _11774;
                        _6906 = _11775;
                        _6907 = _11776;
                        _6908 = _11777;
                        _6909 = _11778;
                        _6910 = _11779;
                        _6911 = _11780;
                    }
                    else
                    {
                        _6900 = _5888;
                        _6901 = _6040;
                        _6902 = _6042;
                        _6903 = asuint(_5846);
                        _6904 = _5778;
                        _6905 = _5780;
                        _6906 = _5942;
                        _6907 = _6028;
                        _6908 = _5985;
                        _6909 = _6048;
                        _6910 = _6052;
                        _6911 = _6043;
                    }
                    uint _11749;
                    uint _11752;
                    uint _11755;
                    uint _11758;
                    uint _11761;
                    uint _11764;
                    if (_6053)
                    {
                        _11749 = _6900;
                        _11752 = _6901;
                        _11755 = _6902;
                        _11758 = _6903;
                        _11761 = _6904;
                        _11764 = _6905;
                    }
                    else
                    {
                        float _6912 = asfloat(_6911);
                        bool _6913 = 0.0f > _6912;
                        bool _6914 = 1.0f < _6912;
                        bool _6916 = _6914 ? false : (!_6913);
                        uint _11748;
                        uint _11751;
                        uint _11754;
                        uint _11757;
                        uint _11760;
                        uint _11763;
                        if (4294967295u == (_6916 ? (((abs(asfloat(_6916 ? (_6032 ? _6907 : (_6916 ? (_6031 ? _6908 : (_6916 ? (_6030 ? _6906 : _6900) : _6900)) : _6900)) : _6900)) <= 0.5f) && (_6914 ? false : (_6913 ? false : true))) ? 4294967295u : 0u) : 0u))
                        {
                            float _6946 = asfloat(_6909);
                            float _6947 = asfloat(_6910);
                            float4 _6949 = heap_tex2d(march_k[519]).SampleLevel(samp6, float2(_6946, _6947), 0.0f);
                            uint _7036;
                            uint _7037;
                            uint _7038;
                            if (_6912 <= _6949.y)
                            {
                                uint _6992;
                                uint _6993;
                                uint _6994;
                                if (heap_tex2d(march_k[517]).SampleLevel(samp6, float2(_6946, _6947), 0.0f).x < _6912)
                                {
                                    float4 _6984 = heap_tex2d(march_k[518]).SampleLevel(samp0, float2(_6946, _6947), 0.0f);
                                    _6992 = asuint(_6984.x);
                                    _6993 = asuint(_6984.y);
                                    _6994 = asuint(_6984.z);
                                }
                                else
                                {
                                    _6992 = 1065353216u;
                                    _6993 = 1065353216u;
                                    _6994 = 1065353216u;
                                }
                                uint _11766;
                                uint _11767;
                                uint _11768;
                                if (_6912 >= _6949.x)
                                {
                                    float4 _7012 = heap_tex2d(march_k[520]).SampleCmpLevelZero(samp7, float2(_6946, _6947), _6912).xxxx;
                                    float _7013 = _7012.x;
                                    float _7014 = asfloat(_6992);
                                    precise float _7015 = _7013 * _7014;
                                    bool _7016 = _7013 == 0.0f;
                                    float _7021 = asfloat(_6993);
                                    precise float _7022 = _7013 * _7021;
                                    float _7027 = asfloat(_6994);
                                    precise float _7028 = _7013 * _7027;
                                    _11766 = asuint((_7016 || (_7014 == 0.0f)) ? 0.0f : _7015);
                                    _11767 = asuint((_7016 || (_7021 == 0.0f)) ? 0.0f : _7022);
                                    _11768 = asuint((_7016 || (_7027 == 0.0f)) ? 0.0f : _7028);
                                }
                                else
                                {
                                    _11766 = _6992;
                                    _11767 = _6993;
                                    _11768 = _6994;
                                }
                                _7036 = _11766;
                                _7037 = _11767;
                                _7038 = _11768;
                            }
                            else
                            {
                                _7036 = 0u;
                                _7037 = 0u;
                                _7038 = 0u;
                            }
                            _11748 = _7036;
                            _11751 = _7037;
                            _11754 = _7038;
                            _11757 = _7037;
                            _11760 = _7036;
                            _11763 = _7038;
                        }
                        else
                        {
                            _11748 = _4979;
                            _11751 = _4979;
                            _11754 = _4979;
                            _11757 = _4979;
                            _11760 = _4979;
                            _11763 = _4979;
                        }
                        _11749 = _11748;
                        _11752 = _11751;
                        _11755 = _11754;
                        _11758 = _11757;
                        _11761 = _11760;
                        _11764 = _11763;
                    }
                    _11750 = _11749;
                    _11753 = _11752;
                    _11756 = _11755;
                    _11759 = _11758;
                    _11762 = _11761;
                    _11765 = _11764;
#endif
                }
                else
                {
                    _11750 = 1065353216u;
                    _11753 = 1065353216u;
                    _11756 = 1065353216u;
                    _11759 = _4979;
                    _11762 = _4979;
                    _11765 = _4979;
                }
                _7045 = _11750;
                _7046 = _11753;
                _7047 = _11756;
                _7048 = _11759;
                _7049 = _11762;
                _7050 = _11765;
            }
            precise float _7051 = 0.00012500000593718141317367553710938f * _1751;
            bool _7053 = _1751 == 0.0f;
            precise float _7056 = asfloat(_7048) - _5518;
            precise float _7058 = asfloat(_7049) - _5518;
            precise float _7060 = asfloat(_7050) - _5518;
            float _7061 = log2(_7053 ? 0.0f : _7051);
            float _7062 = mad(_1318, _7056, _5518);
            float _7071 = asfloat(march_k[292]);
            uint _7072 = march_k[293];
            float _7113 = asfloat(march_k[294]);
            uint _7114 = march_k[295];
            uint _7123 = march_k[296];
            float _7139 = asfloat(march_k[297]);
            precise float _7140 = 0.25f * _7061;
            float _7144 = mad(_7139, _3866, asfloat(heap_bab(_749).Load((min(((_7114 < _760) ? 1996u : _7114), 2147483584u) >> 2u) << 2u)));
            float _7145 = mad(_7139, _3865, asfloat(heap_bab(_749).Load((min(((_7123 < _760) ? 2000u : _7123), 2147483584u) >> 2u) << 2u)));
            float4 _7160 = heap_tex2darr(march_k[521]).SampleLevel(samp0, float3(_7144, _7145, 0.0f), 0.0f);
            float4 _7178 = heap_tex2darr(march_k[522]).SampleLevel(samp0, float3(_7144, _7145, 0.0f), 0.0f);
            float _7180 = _7178.x;
            float _7181 = _7178.y;
            float _7182 = _7178.z;
            float _7216 = asfloat(march_k[298]);
            float _7225 = asfloat(march_k[299]);
            float _7234 = asfloat(march_k[300]);
            float _7243 = asfloat(march_k[301]);
            float4 _7259 = heap_tex1d(march_k[523]).SampleLevel(samp0, exp2((_7061 == 0.0f) ? 0.0f : _7140), 0.0f);
            float _7260 = _7259.x;
            float _7261 = _7259.y;
            float _7262 = _7259.z;
            float _7280 = asfloat(march_k[302]);
            float _7281 = asfloat(march_k[303]);
            float _7282 = asfloat(march_k[304]);
            float _7292 = asfloat(march_k[305]);
            precise float _7344 = asfloat(march_k[306]);
            precise float _7345 = asfloat(march_k[307]);
            float _7346 = asfloat(_4959);
            float _7347 = mad(_7344, _7346, 1.0f);
            float _7348 = mad(_7345, _7346, 1.0f);
            precise float _7349 = _7160.y - _7181;
            precise float _7350 = _7160.x - _7180;
            precise float _7351 = 0.886227548122406005859375f * _7181;
            float _7354 = (_7181 == 0.0f) ? 0.0f : _7351;
            precise float _7355 = _7160.z - _7182;
            precise float _7356 = _7292 * _1751;
            float _7360 = clamp(((_7292 == 0.0f) || _7053) ? 0.0f : _7356, 0.0f, 1.0f);
            precise float _7361 = 0.886227548122406005859375f * _7349;
            float _7363 = (_7349 == 0.0f) ? 0.0f : _7361;
            precise float _7364 = 0.886227548122406005859375f * _7180;
            float _7366 = (_7180 == 0.0f) ? 0.0f : _7364;
            precise float _7367 = _7113 * _7354;
            bool _7368 = march_k[308] != 0u;
            precise float _7372 = 0.886227548122406005859375f * _7350;
            float _7374 = (_7350 == 0.0f) ? 0.0f : _7372;
            precise float _7375 = 0.886227548122406005859375f * _7355;
            float _7377 = (_7355 == 0.0f) ? 0.0f : _7375;
            precise float _7378 = _7113 * _7363;
            precise float _7382 = _7113 * _7366;
            precise float _7386 = 0.886227548122406005859375f * _7182;
            float _7388 = (_7182 == 0.0f) ? 0.0f : _7386;
            precise float _7389 = _7113 * _7374;
            precise float _7393 = asfloat(march_k[309]);
            float _7394 = mad((_7368 || (_7363 == 0.0f)) ? 0.0f : _7378, _7360, (_7368 || (_7354 == 0.0f)) ? 0.0f : _7367);
            precise float _7395 = _7113 * _7377;
            precise float _7399 = _7113 * _7388;
            float _7403 = mad((_7368 || (_7374 == 0.0f)) ? 0.0f : _7389, _7360, (_7368 || (_7366 == 0.0f)) ? 0.0f : _7382);
            float _7404 = mad(_7393, _7346, 1.0f);
            precise float _7405 = _7394 * _4978;
            float _7408 = ((_7394 == 0.0f) || _5516) ? 0.0f : _7405;
            float _7411 = mad((_7368 || (_7377 == 0.0f)) ? 0.0f : _7395, _7360, (_7368 || (_7388 == 0.0f)) ? 0.0f : _7399);
            precise float _7412 = _7403 * _4978;
            float _7415 = ((_7403 == 0.0f) || _5516) ? 0.0f : _7412;
            float _7424 = asfloat(march_k[310]);
            precise float _7425 = _7408 * _7408;
            float _7426 = log2(mad(asfloat(heap_bab(_749).Load((min(((_7072 < _760) ? 1028u : _7072), 2147483584u) >> 2u) << 2u)), _1741, 1.0f));
            precise float _7427 = _7411 * _4978;
            float _7430 = ((_7411 == 0.0f) || _5516) ? 0.0f : _7427;
            precise float _7432 = _7280 * _7404;
            bool _7434 = _7404 == 0.0f;
            float _7436 = ((_7280 == 0.0f) || _7434) ? 0.0f : _7432;
            precise float _7437 = _7282 * _7348;
            bool _7439 = _7348 == 0.0f;
            float _7441 = ((_7282 == 0.0f) || _7439) ? 0.0f : _7437;
            precise float _7443 = _7281 * _7347;
            bool _7445 = _7347 == 0.0f;
            float _7447 = ((_7281 == 0.0f) || _7445) ? 0.0f : _7443;
            precise float _7448 = _7436 * _7260;
            float _7452 = ((_7436 == 0.0f) || (_7260 == 0.0f)) ? 0.0f : _7448;
            precise float _7453 = _7441 * _7262;
            float _7457 = ((_7441 == 0.0f) || (_7262 == 0.0f)) ? 0.0f : _7453;
            precise float _7459 = _7447 * _7261;
            float _7463 = ((_7447 == 0.0f) || (_7261 == 0.0f)) ? 0.0f : _7459;
            precise float _7464 = _7071 * _7426;
            float _7468 = ((_7071 == 0.0f) || (_7426 == 0.0f)) ? 0.0f : _7464;
            float _7469 = mad(_1318, _7060, _5518);
            float _7470 = mad(_1318, _7058, _5518);
            float _7471 = sqrt(mad(_7430, _7430, mad(_7415, _7415, _7425)));
            precise float _7472 = _7243 * _7457;
            bool _7473 = march_k[311] != 0u;
            bool _7474 = _7457 == 0.0f;
            float _7476 = (_7473 || _7474) ? 0.0f : _7472;
            precise float _7477 = _7243 * _7463;
            bool _7478 = _7463 == 0.0f;
            float _7480 = (_7473 || _7478) ? 0.0f : _7477;
            precise float _7481 = _7243 * _7452;
            bool _7482 = _7452 == 0.0f;
            float _7484 = (_7473 || _7482) ? 0.0f : _7481;
            uint _7594;
            uint _7595;
            uint _7596;
            if (1.0f > _7468)
            {
                float _7490 = asfloat(march_k[312]);
                precise float _7502 = asfloat(march_k[313]);
                precise float _7503 = _7468 - _7502;
                precise float _7505 = (-0.949999988079071044921875f) + _7468;
                precise float _7511 = 19.999996185302734375f * _7505;
                float _7515 = clamp((_7505 == 0.0f) ? 0.0f : _7511, 0.0f, 1.0f);
                float4 _7530 = heap_tex3d(march_k[524]).SampleLevel(samp0, float3(_535, _518, ((asuint(_7503) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7503)), 0.0f);
                float _7532 = _7530.x;
                float _7533 = _7530.y;
                float _7534 = _7530.z;
                precise float _7535 = 0.886227548122406005859375f * _7534;
                float _7537 = (_7534 == 0.0f) ? 0.0f : _7535;
                precise float _7539 = 0.886227548122406005859375f * _7533;
                float _7541 = (_7533 == 0.0f) ? 0.0f : _7539;
                precise float _7543 = 0.886227548122406005859375f * _7532;
                float _7545 = (_7532 == 0.0f) ? 0.0f : _7543;
                float _7550 = ((asuint(_7537) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7537);
                float _7554 = ((asuint(_7541) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7541);
                float _7558 = ((asuint(_7545) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7545);
                precise float _7559 = asfloat(march_k[314]);
                precise float _7561 = _7490 * _7550;
                bool _7562 = march_k[315] != 0u;
                precise float _7567 = _7490 * _7554;
                precise float _7572 = _7490 * _7558;
                float _7576 = mad(mad(_7559, _7550, _7411), _7515, (_7562 || (_7550 == 0.0f)) ? 0.0f : _7561);
                float _7577 = mad(mad(_7559, _7554, _7394), _7515, (_7562 || (_7554 == 0.0f)) ? 0.0f : _7567);
                float _7578 = mad(mad(_7559, _7558, _7403), _7515, (_7562 || (_7558 == 0.0f)) ? 0.0f : _7572);
                precise float _7579 = _7576 * _4978;
                precise float _7584 = _7577 * _4978;
                precise float _7589 = _7578 * _4978;
                _7594 = asuint(((_7577 == 0.0f) || _5516) ? 0.0f : _7584);
                _7595 = asuint(((_7578 == 0.0f) || _5516) ? 0.0f : _7589);
                _7596 = asuint(((_7576 == 0.0f) || _5516) ? 0.0f : _7579);
            }
            else
            {
                _7594 = asuint(_7408);
                _7595 = asuint(_7415);
                _7596 = asuint(_7430);
            }
            bool _7598 = 0.0f < asfloat(_3514);
            float _7608 = asfloat(march_k[316]);
            float _7609 = asfloat(_3851);
            precise float _7610 = _7608 * _7609;
            bool _7612 = _7609 == 0.0f;
            float _7614 = ((_7608 == 0.0f) || _7612) ? 0.0f : _7610;
            float _7615 = asfloat(_7594);
            precise float _7616 = _7614 * _7615;
            bool _7617 = _7614 == 0.0f;
            float _7620 = (_7617 || (_7615 == 0.0f)) ? 0.0f : _7616;
            float _7621 = asfloat(_7595);
            precise float _7622 = _7614 * _7621;
            float _7625 = (_7617 || (_7621 == 0.0f)) ? 0.0f : _7622;
            float _7626 = asfloat(_7596);
            precise float _7627 = _7614 * _7626;
            float _7630 = (_7617 || (_7626 == 0.0f)) ? 0.0f : _7627;
            precise float _7631 = _2136 * _7620;
            bool _7632 = march_k[317] != 0u;
            precise float _7636 = _2136 * _7625;
            precise float _7640 = _2136 * _7630;
            uint _7686;
            uint _7687;
            uint _7688;
            if (_7598)
            {
                float _7649 = asfloat(march_k[318]);
                float4 _7666 = heap_tex3d(march_k[525]).SampleLevel(samp2, float3(mad(_7649, _1750, 0.5f), mad(_7649, _1749, 0.5f), _1780), 0.0f);
                float _7668 = _7666.x;
                float _7669 = _7666.y;
                float _7670 = _7666.z;
                precise float _7671 = _7113 * _7668;
                precise float _7676 = _7113 * _7669;
                precise float _7681 = _7113 * _7670;
                _7686 = asuint((_7368 || (_7670 == 0.0f)) ? 0.0f : _7681);
                _7687 = asuint((_7368 || (_7669 == 0.0f)) ? 0.0f : _7676);
                _7688 = asuint((_7368 || (_7668 == 0.0f)) ? 0.0f : _7671);
            }
            else
            {
                _7686 = 0u;
                _7687 = 0u;
                _7688 = 0u;
            }
            float _7689 = asfloat(_1717);
            float _7690 = asfloat(_5288);
            float _7691 = asfloat(_5287);
            float _7698 = (((_1717 | _5288) & 2147483647u) == 0u) ? asfloat(_1717 & _5288) : max(_7689, _7690);
            uint _7700 = asuint(_7698);
            float4 _7718 = float4(asfloat(march_k[319]), asfloat(march_k[320]), asfloat(march_k[321]), asfloat(march_k[322]));
            float _7721 = mad(_7718.z, (((_7700 | _5287) & 2147483647u) == 0u) ? asfloat(_7700 & _5287) : max(_7698, _7691), -1.0f);
            precise float _7722 = _7721 * (-2.0f);
            float _7725 = clamp((_7721 == 0.0f) ? 0.0f : _7722, 0.0f, 1.0f);
            precise float _7726 = _7725 * _4972;
            float _7730 = ((_7725 == 0.0f) || (_4972 == 0.0f)) ? 0.0f : _7726;
            precise float _7733 = (-0.0f) - _7730;
            float _7734 = mad(_7733, _7730, 1.0f);
            float _7735 = log2(mad(_1455, _7730, mad(_7730, _7730, 1.0f)));
            precise float _7736 = 1.5f * _7735;
            precise float _7740 = 1.0f / exp2((_7735 == 0.0f) ? 0.0f : _7736);
            precise float _7741 = _7734 * _7740;
            float _7745 = ((_7734 == 0.0f) || (_7740 == 0.0f)) ? 0.0f : _7741;
            precise float _7746 = 0.079577468335628509521484375f * _7745;
            float _7748 = (_7745 == 0.0f) ? 0.0f : _7746;
            uint _7776;
            uint _7777;
            uint _7778;
            if (0.0f < _5003)
            {
                precise float _7750 = 0.3125f * _5009;
                float4 _7755 = heap_tex2d(_1496).SampleLevel(samp0, float2((_5009 == 0.0f) ? 0.0f : _7750, _1620), 0.0f);
                float _7757 = _7755.x;
                float _7758 = _7755.y;
                float _7759 = _7755.z;
                precise float _7760 = _7757 * _5003;
                bool _7762 = _5003 == 0.0f;
                precise float _7766 = _7758 * _5003;
                precise float _7771 = _7759 * _5003;
                _7776 = asuint(((_7759 == 0.0f) || _7762) ? 0.0f : _7771);
                _7777 = asuint(((_7758 == 0.0f) || _7762) ? 0.0f : _7766);
                _7778 = asuint(((_7757 == 0.0f) || _7762) ? 0.0f : _7760);
            }
            else
            {
                _7776 = 0u;
                _7777 = 0u;
                _7778 = 0u;
            }
            bool _7779 = 0.0f < _5015;
            precise float _7780 = 1.25f * _1780;
            float _7785 = _7779 ? clamp((_1780 == 0.0f) ? 0.0f : _7780, 0.0f, 1.0f) : _1780;
            precise float _7786 = _1648 * _5015;
            bool _7788 = _5015 == 0.0f;
            precise float _7792 = _1652 * _5015;
            precise float _7797 = _1656 * _5015;
            float _7802 = asfloat(_7778);
            float _7804 = _7779 ? mad(_7779 ? (((_1648 == 0.0f) || _7788) ? 0.0f : _7786) : _5003, _7785, _7802) : _7802;
            float _7805 = asfloat(_7777);
            float _7807 = _7779 ? mad(_7779 ? (((_1652 == 0.0f) || _7788) ? 0.0f : _7792) : _5009, _7785, _7805) : _7805;
            float _7808 = asfloat(_7776);
            float _7810 = _7779 ? mad(_7779 ? (((_1656 == 0.0f) || _7788) ? 0.0f : _7797) : _5015, _7785, _7808) : _7808;
            precise float _7811 = _7470 * _5527;
            bool _7812 = _7470 == 0.0f;
            bool _7813 = _5527 == 0.0f;
            float _7815 = (_7812 || _7813) ? 0.0f : _7811;
            precise float _7816 = _5527 + (-0.5f);
            precise float _7817 = _7816 * 2.0f;
            float _7818 = clamp(_7817, 0.0f, 1.0f);
            precise float _7819 = _7062 * _5527;
            bool _7820 = _7062 == 0.0f;
            float _7822 = (_7820 || _7813) ? 0.0f : _7819;
            precise float _7823 = _7609 * _1615;
            float _7826 = (_7612 || (_1615 == 0.0f)) ? 0.0f : _7823;
            precise float _7827 = _7815 * _7452;
            float _7830 = ((_7815 == 0.0f) || _7482) ? 0.0f : _7827;
            precise float _7831 = _7818 * _7804;
            bool _7832 = _7818 == 0.0f;
            precise float _7836 = _7822 * _7463;
            float _7839 = ((_7822 == 0.0f) || _7478) ? 0.0f : _7836;
            float _7840 = mad(_7818, _7804, _7748);
            float _7841 = mad(_7818, _7807, _7748);
            precise float _7842 = _7424 * _7830;
            bool _7843 = march_k[323] != 0u;
            float _7846 = (_7843 || (_7830 == 0.0f)) ? 0.0f : _7842;
            precise float _7847 = _7818 * _7807;
            precise float _7851 = _7818 * _7810;
            float _7855 = mad(_7818, _7810, _7748);
            precise float _7856 = _7826 * _7470;
            bool _7857 = _7826 == 0.0f;
            float _7859 = (_7857 || _7812) ? 0.0f : _7856;
            precise float _7860 = _7846 * _7840;
            precise float _7865 = _7826 * _7062;
            float _7867 = (_7857 || _7820) ? 0.0f : _7865;
            precise float _7868 = _7424 * _7839;
            float _7871 = (_7843 || (_7839 == 0.0f)) ? 0.0f : _7868;
            precise float _7872 = _7826 * _7469;
            bool _7873 = _7469 == 0.0f;
            float _7875 = (_7857 || _7873) ? 0.0f : _7872;
            precise float _7876 = _7859 * _7404;
            float _7879 = ((_7859 == 0.0f) || _7434) ? 0.0f : _7876;
            precise float _7880 = _7469 * _5527;
            float _7882 = (_7873 || _7813) ? 0.0f : _7880;
            precise float _7883 = _7867 * _7347;
            float _7886 = ((_7867 == 0.0f) || _7445) ? 0.0f : _7883;
            precise float _7887 = _7871 * _7841;
            precise float _7892 = _7875 * _7348;
            float _7895 = ((_7875 == 0.0f) || _7439) ? 0.0f : _7892;
            precise float _7896 = _7879 * _7471;
            bool _7898 = _7471 == 0.0f;
            float _7900 = ((_7879 == 0.0f) || _7898) ? 0.0f : _7896;
            precise float _7901 = _7882 * _7457;
            float _7904 = ((_7882 == 0.0f) || _7474) ? 0.0f : _7901;
            precise float _7905 = 1.0f - _5527;
            precise float _7906 = _7886 * _7471;
            float _7909 = ((_7886 == 0.0f) || _7898) ? 0.0f : _7906;
            precise float _7910 = _7895 * _7471;
            float _7913 = ((_7895 == 0.0f) || _7898) ? 0.0f : _7910;
            precise float _7914 = _7216 * _7900;
            float _7918 = ((_7216 == 0.0f) || (_7900 == 0.0f)) ? 0.0f : _7914;
            float _7919 = mad(0.5f, _7905, _5527);
            precise float _7920 = _7424 * _7904;
            float _7923 = (_7843 || (_7904 == 0.0f)) ? 0.0f : _7920;
            precise float _7924 = _7225 * _7909;
            float _7928 = ((_7225 == 0.0f) || (_7909 == 0.0f)) ? 0.0f : _7924;
            precise float _7929 = _7234 * _7913;
            float _7933 = ((_7234 == 0.0f) || (_7913 == 0.0f)) ? 0.0f : _7929;
            precise float _7934 = _7918 * _7919;
            bool _7935 = _7918 == 0.0f;
            bool _7936 = _7919 == 0.0f;
            precise float _7939 = _7923 * _7855;
            precise float _7944 = _7928 * _7919;
            bool _7945 = _7928 == 0.0f;
            precise float _7948 = _7933 * _7919;
            bool _7949 = _7933 == 0.0f;
            uint _9287;
            uint _9288;
            uint _9289;
            if (_7598)
            {
                float _7961 = (((_1695 | _1698) & 2147483647u) == 0u) ? asfloat(_1695 & _1698) : max(asfloat(_1695), asfloat(_1698));
                uint _7963 = asuint(_7961);
                precise float _7970 = (-0.0f) - _1741;
                precise float _7971 = 0.00019999999494757503271102905273438f * _7970;
                precise float _7975 = ((_7970 == 0.0f) ? 0.0f : _7971) + 1.0f;
                float _7976 = clamp(_7975, 0.0f, 1.0f);
                float _7977 = sqrt((((_7963 | _1700) & 2147483647u) == 0u) ? asfloat(_7963 & _1700) : max(_7961, asfloat(_1700)));
                precise float _7978 = 8.0f * _7976;
                float _7981 = (_7976 == 0.0f) ? 0.0f : _7978;
                precise float _7982 = _7981 * _7977;
                float _7986 = ((_7981 == 0.0f) || (_7977 == 0.0f)) ? 0.0f : _7982;
                uint _7987 = asuint(_7986);
                uint _7996 = uint(int((((1082130432u | _7987) & 2147483647u) == 0u) ? asfloat(1082130432u & _7987) : max(4.0f, _7986)));
                uint _9056;
                uint _9057;
                uint _9058;
                if (int(0u) < int(_7996))
                {
                    float _8012 = asfloat(march_k[324]);
                    float _8013 = asfloat(march_k[325]);
                    float _8014 = asfloat(march_k[326]);
                    float _8021 = asfloat(march_k[327]);
                    float _8028 = asfloat(march_k[328]);
                    float _8035 = asfloat(march_k[329]);
                    float _8042 = asfloat(march_k[330]);
                    uint _8046;
                    uint _8048;
                    uint _8050;
                    uint _8052;
                    bool _11620;
                    bool _11622;
                    uint _8043 = 0u;
                    uint _8045 = 0u;
                    uint _8047 = 1065353216u;
                    uint _8049 = 1065353216u;
                    uint _8051 = 1065353216u;
                    uint _8053 = 0u;
                    uint _8054;
                    float _8068;
                    float _8069;
                    float _8070;
                    float _8074;
                    float _8085;
                    bool _8089;
                    for (;;)
                    {
                        precise float _8056 = 0.5f + float(int(_8045));
                        precise float _8058 = 1.0f / float(int(_7996));
                        precise float _8059 = _8056 * _8058;
                        float _8063 = ((_8056 == 0.0f) || (_8058 == 0.0f)) ? 0.0f : _8059;
                        precise float _8064 = _8063 * _8063;
                        precise float _8065 = 500.0f * _8064;
                        _8068 = (_8064 == 0.0f) ? 0.0f : _8065;
                        _8054 = asuint(_8068);
                        _8069 = mad(_8013, _8068, _1749);
                        _8070 = mad(_8012, _8068, _1750);
                        precise float _8071 = _8069 - _778;
                        precise float _8072 = _8070 - _769;
                        precise float _8073 = _8071 * _8071;
                        _8074 = mad(_8014, _8068, _1751);
                        precise float _8076 = _814 + _8074;
                        precise float _8079 = sqrt(mad(_8076, _8076, mad(_8072, _8072, _8073))) - _814;
                        precise float _8080 = _8079 - _793;
                        precise float _8081 = _8080 * _795;
                        _8085 = clamp(((_8080 == 0.0f) || _1777) ? 0.0f : _8081, 0.0f, 1.0f);
                        _8089 = (1.0f > _8085) ? (!(0.0f < _8085)) : true;
                        uint _9004;
                        uint _9005;
                        uint _9006;
                        if (_8089)
                        {
                            _9004 = 0u;
                            _9005 = 0u;
                            _9006 = 0u;
                        }
                        else
                        {
                            float _8095 = asfloat(march_k[331]);
                            float4 _8112 = heap_tex3d(march_k[512]).SampleLevel(samp2, float3(mad(_8095, _8070, 0.5f), mad(_8095, _8069, 0.5f), _8085), 0.0f);
                            float _8114 = _8112.x;
                            float _8115 = _8112.y;
                            float _8116 = _8112.z;
                            float _8117 = _8112.w;
                            uint _8965;
                            if ((0.0f < _8117) ? false : ((0.0f < _8116) ? false : ((0.0f < _8114) ? false : (!(0.0f < _8115)))))
                            {
                                _8965 = 0u;
                            }
                            else
                            {
                                float3 _8138 = float3(asfloat(march_k[332]), asfloat(march_k[333]), asfloat(march_k[334]));
                                float _8142 = asfloat(march_k[335]);
                                float _8143 = asfloat(march_k[336]);
                                float3 _8156 = float3(asfloat(march_k[337]), asfloat(march_k[338]), asfloat(march_k[339]));
                                uint _8175 = march_k[340];
                                float4 _8180 = heap_tex3d(_8175).SampleLevel(samp4, float3(mad(_8142, _8070, _8138.x), mad(_8142, _8069, _8138.y), mad(_8142, _8074, _8138.z)), 2.0f);
                                float4 _8184 = heap_tex3d(_8175).SampleLevel(samp4, float3(mad(_8143, _8070, _8156.x), mad(_8143, _8069, _8156.y), mad(_8143, _8074, _8156.z)), 2.0f);
                                precise float _8188 = 32.0f * _8085;
                                float _8191 = clamp((_8085 == 0.0f) ? 0.0f : _8188, 0.0f, 1.0f);
                                precise float _8192 = _8191 * _8114;
                                bool _8193 = _8191 == 0.0f;
                                float _8196 = (_8193 || (_8114 == 0.0f)) ? 0.0f : _8192;
                                precise float _8197 = _8191 * _8115;
                                float _8200 = (_8193 || (_8115 == 0.0f)) ? 0.0f : _8197;
                                precise float _8201 = _8191 * _8116;
                                float _8204 = (_8193 || (_8116 == 0.0f)) ? 0.0f : _8201;
                                precise float _8205 = _8191 * _8117;
                                float _8208 = (_8193 || (_8117 == 0.0f)) ? 0.0f : _8205;
                                float _8209 = mad(_8180.x, 2.0f, -1.0f);
                                float _8210 = mad(_8180.y, 2.0f, -1.0f);
                                float _8211 = mad(_8184.y, 2.0f, -1.0f);
                                float _8212 = mad(_8184.x, 2.0f, -1.0f);
                                uint _8398;
                                if ((0.0f < _8196) ? false : true)
                                {
                                    _8398 = 0u;
                                }
                                else
                                {
                                    float4 _8230 = float4(asfloat(march_k[341]), asfloat(march_k[342]), asfloat(march_k[343]), asfloat(march_k[344]));
                                    float _8233 = asfloat(march_k[345]);
                                    float _8248 = asfloat(march_k[346]);
                                    float _8249 = asfloat(march_k[347]);
                                    float _8250 = asfloat(march_k[348]);
                                    float4 _8279 = float4(asfloat(march_k[349]), asfloat(march_k[350]), asfloat(march_k[351]), asfloat(march_k[352]));
                                    float _8280 = asfloat(march_k[353]);
                                    float _8296 = asfloat(march_k[354]);
                                    float _8297 = asfloat(march_k[355]);
                                    float _8298 = asfloat(march_k[356]);
                                    float4 _8311 = float4(asfloat(march_k[357]), asfloat(march_k[358]), asfloat(march_k[359]), asfloat(march_k[360]));
                                    precise float _8315 = asfloat(march_k[361]);
                                    precise float _8317 = asfloat(march_k[362]);
                                    precise float _8319 = asfloat(march_k[363]);
                                    precise float _8321 = asfloat(march_k[364]);
                                    precise float _8323 = _8297 * _8212;
                                    float _8329 = clamp(mad(_8085, _8279.w, _8279.z), 0.0f, 1.0f);
                                    precise float _8334 = _8296 * _8209;
                                    float _8345 = mad(GATHER_DELTA(_8321), _8329, _8250);
                                    precise float _8346 = _8280 * _8196;
                                    float _8351 = clamp(((_8280 == 0.0f) || (_8196 == 0.0f)) ? 0.0f : _8346, 0.0f, 1.0f);
                                    precise float _8356 = _8345 * _8351;
                                    float _8360 = ((_8345 == 0.0f) || (_8351 == 0.0f)) ? 0.0f : _8356;
                                    float _8361 = mad(mad(_8311.x, _8210, ((_8296 == 0.0f) || (_8209 == 0.0f)) ? 0.0f : _8334), mad(GATHER_DELTA(_8319), _8329, _8248), mad(mad(_8311.y, _8211, ((_8297 == 0.0f) || (_8212 == 0.0f)) ? 0.0f : _8323), mad(GATHER_DELTA(_8315), _8329, _8249), mad(GATHER_DELTA(_8317), _8196, _8298)));
                                    precise float _8362 = asfloat(march_k[365]);
                                    precise float _8364 = _8360 * _8361;
                                    float _8368 = ((_8360 == 0.0f) || (_8361 == 0.0f)) ? 0.0f : _8364;
                                    float _8374 = ((asuint(_8368) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8368);
                                    precise float _8375 = (-0.0f) - _8374;
                                    precise float _8377 = _8021 * _8374;
                                    float _8381 = ((_8021 == 0.0f) || (_8374 == 0.0f)) ? 0.0f : _8377;
                                    float _8386 = mad(GATHER_DELTA(_8362), clamp(mad(abs(mad(_8375, _8021, _8196)), _8230.y, _8230.x), 0.0f, 1.0f), _8233);
                                    precise float _8387 = _8386 * _8381;
                                    float _8391 = ((_8386 == 0.0f) || (_8381 == 0.0f)) ? 0.0f : _8387;
                                    _8398 = asuint(((asuint(_8391) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8391));
                                }
                                uint _8588;
                                if ((0.0f < _8200) ? false : true)
                                {
                                    _8588 = _8398;
                                }
                                else
                                {
                                    float4 _8416 = float4(asfloat(march_k[366]), asfloat(march_k[367]), asfloat(march_k[368]), asfloat(march_k[369]));
                                    float _8419 = asfloat(march_k[370]);
                                    float _8434 = asfloat(march_k[371]);
                                    float _8435 = asfloat(march_k[372]);
                                    float _8436 = asfloat(march_k[373]);
                                    float4 _8465 = float4(asfloat(march_k[374]), asfloat(march_k[375]), asfloat(march_k[376]), asfloat(march_k[377]));
                                    float _8466 = asfloat(march_k[378]);
                                    float _8482 = asfloat(march_k[379]);
                                    float _8483 = asfloat(march_k[380]);
                                    float _8484 = asfloat(march_k[381]);
                                    float4 _8497 = float4(asfloat(march_k[382]), asfloat(march_k[383]), asfloat(march_k[384]), asfloat(march_k[385]));
                                    precise float _8501 = asfloat(march_k[386]);
                                    precise float _8503 = asfloat(march_k[387]);
                                    precise float _8505 = asfloat(march_k[388]);
                                    precise float _8507 = asfloat(march_k[389]);
                                    precise float _8509 = _8483 * _8212;
                                    float _8515 = clamp(mad(_8085, _8465.w, _8465.z), 0.0f, 1.0f);
                                    precise float _8520 = _8482 * _8209;
                                    float _8531 = mad(GATHER_DELTA(_8507), _8515, _8436);
                                    precise float _8532 = _8466 * _8200;
                                    float _8537 = clamp(((_8466 == 0.0f) || (_8200 == 0.0f)) ? 0.0f : _8532, 0.0f, 1.0f);
                                    precise float _8542 = _8531 * _8537;
                                    float _8546 = ((_8531 == 0.0f) || (_8537 == 0.0f)) ? 0.0f : _8542;
                                    float _8547 = mad(mad(_8497.x, _8210, ((_8482 == 0.0f) || (_8209 == 0.0f)) ? 0.0f : _8520), mad(GATHER_DELTA(_8505), _8515, _8434), mad(mad(_8497.y, _8211, ((_8483 == 0.0f) || (_8212 == 0.0f)) ? 0.0f : _8509), mad(GATHER_DELTA(_8501), _8515, _8435), mad(GATHER_DELTA(_8503), _8200, _8484)));
                                    precise float _8548 = asfloat(march_k[390]);
                                    precise float _8550 = _8546 * _8547;
                                    float _8554 = ((_8546 == 0.0f) || (_8547 == 0.0f)) ? 0.0f : _8550;
                                    float _8560 = ((asuint(_8554) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8554);
                                    precise float _8561 = (-0.0f) - _8560;
                                    precise float _8563 = _8028 * _8560;
                                    float _8567 = ((_8028 == 0.0f) || (_8560 == 0.0f)) ? 0.0f : _8563;
                                    float _8572 = mad(GATHER_DELTA(_8548), clamp(mad(abs(mad(_8561, _8028, _8200)), _8416.y, _8416.x), 0.0f, 1.0f), _8419);
                                    precise float _8573 = _8572 * _8567;
                                    float _8577 = ((_8572 == 0.0f) || (_8567 == 0.0f)) ? 0.0f : _8573;
                                    uint _8578 = asuint(_8577);
                                    _8588 = asuint((((_8398 | _8578) & 2147483647u) == 0u) ? asfloat(_8398 & _8578) : max(asfloat(_8398), _8577));
                                }
                                uint _8778;
                                if ((0.0f < _8204) ? false : true)
                                {
                                    _8778 = _8588;
                                }
                                else
                                {
                                    float4 _8606 = float4(asfloat(march_k[391]), asfloat(march_k[392]), asfloat(march_k[393]), asfloat(march_k[394]));
                                    float _8609 = asfloat(march_k[395]);
                                    float _8624 = asfloat(march_k[396]);
                                    float _8625 = asfloat(march_k[397]);
                                    float _8626 = asfloat(march_k[398]);
                                    float4 _8655 = float4(asfloat(march_k[399]), asfloat(march_k[400]), asfloat(march_k[401]), asfloat(march_k[402]));
                                    float _8656 = asfloat(march_k[403]);
                                    float _8672 = asfloat(march_k[404]);
                                    float _8673 = asfloat(march_k[405]);
                                    float _8674 = asfloat(march_k[406]);
                                    float4 _8687 = float4(asfloat(march_k[407]), asfloat(march_k[408]), asfloat(march_k[409]), asfloat(march_k[410]));
                                    precise float _8691 = asfloat(march_k[411]);
                                    precise float _8693 = asfloat(march_k[412]);
                                    precise float _8695 = asfloat(march_k[413]);
                                    precise float _8697 = asfloat(march_k[414]);
                                    precise float _8699 = _8673 * _8212;
                                    float _8705 = clamp(mad(_8085, _8655.w, _8655.z), 0.0f, 1.0f);
                                    precise float _8710 = _8672 * _8209;
                                    float _8721 = mad(GATHER_DELTA(_8697), _8705, _8626);
                                    precise float _8722 = _8656 * _8204;
                                    float _8727 = clamp(((_8656 == 0.0f) || (_8204 == 0.0f)) ? 0.0f : _8722, 0.0f, 1.0f);
                                    precise float _8732 = _8721 * _8727;
                                    float _8736 = ((_8721 == 0.0f) || (_8727 == 0.0f)) ? 0.0f : _8732;
                                    float _8737 = mad(mad(_8687.x, _8210, ((_8672 == 0.0f) || (_8209 == 0.0f)) ? 0.0f : _8710), mad(GATHER_DELTA(_8695), _8705, _8624), mad(mad(_8687.y, _8211, ((_8673 == 0.0f) || (_8212 == 0.0f)) ? 0.0f : _8699), mad(GATHER_DELTA(_8691), _8705, _8625), mad(GATHER_DELTA(_8693), _8204, _8674)));
                                    precise float _8738 = asfloat(march_k[415]);
                                    precise float _8740 = _8736 * _8737;
                                    float _8744 = ((_8736 == 0.0f) || (_8737 == 0.0f)) ? 0.0f : _8740;
                                    float _8750 = ((asuint(_8744) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8744);
                                    precise float _8751 = (-0.0f) - _8750;
                                    precise float _8753 = _8035 * _8750;
                                    float _8757 = ((_8035 == 0.0f) || (_8750 == 0.0f)) ? 0.0f : _8753;
                                    float _8762 = mad(GATHER_DELTA(_8738), clamp(mad(abs(mad(_8751, _8035, _8204)), _8606.y, _8606.x), 0.0f, 1.0f), _8609);
                                    precise float _8763 = _8762 * _8757;
                                    float _8767 = ((_8762 == 0.0f) || (_8757 == 0.0f)) ? 0.0f : _8763;
                                    uint _8768 = asuint(_8767);
                                    _8778 = asuint((((_8588 | _8768) & 2147483647u) == 0u) ? asfloat(_8588 & _8768) : max(asfloat(_8588), _8767));
                                }
                                uint _11747;
                                if ((0.0f < _8208) ? false : true)
                                {
                                    _11747 = _8778;
                                }
                                else
                                {
                                    float4 _8796 = float4(asfloat(march_k[416]), asfloat(march_k[417]), asfloat(march_k[418]), asfloat(march_k[419]));
                                    float _8799 = asfloat(march_k[420]);
                                    float _8814 = asfloat(march_k[421]);
                                    float _8815 = asfloat(march_k[422]);
                                    float _8816 = asfloat(march_k[423]);
                                    float4 _8845 = float4(asfloat(march_k[424]), asfloat(march_k[425]), asfloat(march_k[426]), asfloat(march_k[427]));
                                    float _8846 = asfloat(march_k[428]);
                                    float _8862 = asfloat(march_k[429]);
                                    float _8863 = asfloat(march_k[430]);
                                    float _8864 = asfloat(march_k[431]);
                                    float4 _8877 = float4(asfloat(march_k[432]), asfloat(march_k[433]), asfloat(march_k[434]), asfloat(march_k[435]));
                                    precise float _8881 = asfloat(march_k[436]);
                                    precise float _8882 = asfloat(march_k[437]);
                                    precise float _8884 = asfloat(march_k[438]);
                                    precise float _8886 = asfloat(march_k[439]);
                                    precise float _8888 = asfloat(march_k[440]);
                                    precise float _8890 = _8863 * _8212;
                                    float _8896 = clamp(mad(_8085, _8845.w, _8845.z), 0.0f, 1.0f);
                                    precise float _8901 = _8862 * _8209;
                                    float _8913 = mad(GATHER_DELTA(_8888), _8896, _8816);
                                    precise float _8914 = _8846 * _8208;
                                    float _8919 = clamp(((_8846 == 0.0f) || (_8208 == 0.0f)) ? 0.0f : _8914, 0.0f, 1.0f);
                                    precise float _8923 = _8913 * _8919;
                                    float _8927 = ((_8913 == 0.0f) || (_8919 == 0.0f)) ? 0.0f : _8923;
                                    float _8928 = mad(mad(_8877.x, _8210, ((_8862 == 0.0f) || (_8209 == 0.0f)) ? 0.0f : _8901), mad(GATHER_DELTA(_8886), _8896, _8814), mad(mad(_8877.y, _8211, ((_8863 == 0.0f) || (_8212 == 0.0f)) ? 0.0f : _8890), mad(GATHER_DELTA(_8882), _8896, _8815), mad(GATHER_DELTA(_8884), _8208, _8864)));
                                    precise float _8929 = _8927 * _8928;
                                    float _8933 = ((_8927 == 0.0f) || (_8928 == 0.0f)) ? 0.0f : _8929;
                                    float _8938 = ((asuint(_8933) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8933);
                                    precise float _8939 = (-0.0f) - _8938;
                                    precise float _8941 = _8042 * _8938;
                                    float _8945 = ((_8042 == 0.0f) || (_8938 == 0.0f)) ? 0.0f : _8941;
                                    float _8949 = mad(_8881, clamp(mad(abs(mad(_8939, _8042, _8208)), _8796.y, _8796.x), 0.0f, 1.0f), _8799);
                                    precise float _8950 = _8949 * _8945;
                                    float _8954 = ((_8949 == 0.0f) || (_8945 == 0.0f)) ? 0.0f : _8950;
                                    uint _8955 = asuint(_8954);
                                    _11747 = asuint((((_8778 | _8955) & 2147483647u) == 0u) ? asfloat(_8778 & _8955) : max(asfloat(_8778), _8954));
                                }
                                _8965 = _11747;
                            }
                            float _8966 = asfloat(_8965);
                            float _8971 = clamp(((_8965 & 2147483647u) == 0u) ? _8966 : max(_8966, _8966), 0.0f, 1.0f);
                            float _8985 = asfloat(march_k[441]);
                            float _8986 = asfloat(march_k[442]);
                            float _8987 = asfloat(march_k[443]);
                            precise float _8988 = _8985 * _8971;
                            bool _8990 = _8971 == 0.0f;
                            precise float _8994 = _8986 * _8971;
                            precise float _8999 = _8987 * _8971;
                            _9004 = asuint(((_8987 == 0.0f) || _8990) ? 0.0f : _8999);
                            _9005 = asuint(((_8986 == 0.0f) || _8990) ? 0.0f : _8994);
                            _9006 = asuint(((_8985 == 0.0f) || _8990) ? 0.0f : _8988);
                        }
                        precise float _9008 = _8068 - asfloat(_8053);
                        precise float _9009 = (-1.44269502162933349609375f) * _9008;
                        float _9011 = (_9008 == 0.0f) ? 0.0f : _9009;
                        float _9012 = asfloat(_9006);
                        precise float _9013 = _9011 * _9012;
                        bool _9014 = _9011 == 0.0f;
                        float _9018 = asfloat(_9005);
                        precise float _9019 = _9011 * _9018;
                        float _9023 = asfloat(_9004);
                        precise float _9024 = _9011 * _9023;
                        float _9028 = exp2((_9014 || (_9012 == 0.0f)) ? 0.0f : _9013);
                        float _9029 = exp2((_9014 || (_9018 == 0.0f)) ? 0.0f : _9019);
                        float _9030 = exp2((_9014 || (_9023 == 0.0f)) ? 0.0f : _9024);
                        float _9031 = asfloat(_8051);
                        precise float _9032 = _9028 * _9031;
                        float _9036 = ((_9028 == 0.0f) || (_9031 == 0.0f)) ? 0.0f : _9032;
                        _8052 = asuint(_9036);
                        float _9037 = asfloat(_8049);
                        precise float _9038 = _9029 * _9037;
                        float _9042 = ((_9029 == 0.0f) || (_9037 == 0.0f)) ? 0.0f : _9038;
                        _8050 = asuint(_9042);
                        float _9044 = asfloat(_8047);
                        precise float _9045 = _9030 * _9044;
                        float _9049 = ((_9030 == 0.0f) || (_9044 == 0.0f)) ? 0.0f : _9045;
                        _8048 = asuint(_9049);
                        if ((0.0f == _9049) || ((0.0f == _9042) || (0.0f == _9036)))
                        {
                            _11620 = false;
                            _11622 = false;
                            break;
                        }
                        _8046 = _8045 + 1u;
                        if (int(_8046) >= int(_7996))
                        {
                            _11620 = true;
                            _11622 = false;
                            break;
                        }
                        else
                        {
                            uint _8044 = _8043 + 1u;
                            if (_8044 < 4096u)
                            {
                                _8043 = _8044;
                                _8045 = _8046;
                                _8047 = _8048;
                                _8049 = _8050;
                                _8051 = _8052;
                                _8053 = _8054;
                                continue;
                            }
                            else
                            {
                                _11620 = _11849;
                                _11622 = true;
                                break;
                            }
                        }
                    }
                    if (_11622)
                    {
                        _11610 = false;
                        _11630 = _800;
                        _11632 = _800;
                        _11634 = _800;
                        _11636 = _800;
                        _11638 = _800;
                        _11640 = _800;
                        _11642 = _800;
                        _11644 = _800;
                        _11646 = _800;
                        _11648 = _800;
                        _11650 = _800;
                        _11652 = _800;
                        _11654 = _800;
                        _11656 = _800;
                        _11658 = _800;
                        _11660 = _800;
                        _11662 = _800;
                        _11664 = _800;
                        _11666 = _800;
                        _11668 = _800;
                        _11670 = _800;
                        _11672 = _800;
                        _11674 = _800;
                        break;
                    }
                    uint _11744;
                    uint _11745;
                    uint _11746;
                    if (_11620)
                    {
                        _11744 = _8048;
                        _11745 = _8050;
                        _11746 = _8052;
                    }
                    else
                    {
                        _11744 = _8048;
                        _11745 = _8050;
                        _11746 = _8052;
                    }
                    _9056 = _11744;
                    _9057 = _11745;
                    _9058 = _11746;
                }
                else
                {
                    _9056 = 1065353216u;
                    _9057 = 1065353216u;
                    _9058 = 1065353216u;
                }
                precise float _9059 = (-0.100000001490116119384765625f) + _5511;
                precise float _9062 = (-0.00999999977648258209228515625f) + asfloat(_9058);
                precise float _9065 = (-0.00999999977648258209228515625f) + asfloat(_9057);
                precise float _9067 = (-0.00999999977648258209228515625f) + asfloat(_9056);
                precise float _9068 = _9059 + (((_5513 == 0.0f) || (_5521 == 0.0f)) ? 0.0f : _5522);
                precise float _9069 = 1.01010096073150634765625f * _9062;
                float _9073 = clamp((_9062 == 0.0f) ? 0.0f : _9069, 0.0f, 1.0f);
                precise float _9074 = (-0.0f) - _9062;
                precise float _9075 = _9074 * 1.01010096073150634765625f;
                precise float _9078 = ((_9074 == 0.0f) ? 0.0f : _9075) + 1.0f;
                precise float _9080 = 1.01010096073150634765625f * _9067;
                float _9083 = clamp((_9067 == 0.0f) ? 0.0f : _9080, 0.0f, 1.0f);
                precise float _9084 = (-0.0f) - _9067;
                precise float _9085 = _9084 * 1.01010096073150634765625f;
                precise float _9088 = ((_9084 == 0.0f) ? 0.0f : _9085) + 1.0f;
                precise float _9090 = 1.01010096073150634765625f * _9065;
                float _9093 = clamp((_9065 == 0.0f) ? 0.0f : _9090, 0.0f, 1.0f);
                precise float _9094 = (-0.0f) - _9065;
                precise float _9095 = _9094 * 1.01010096073150634765625f;
                precise float _9098 = ((_9094 == 0.0f) ? 0.0f : _9095) + 1.0f;
                precise float _9100 = 1.111111164093017578125f * _9068;
                float _9104 = clamp((_9068 == 0.0f) ? 0.0f : _9100, 0.0f, 1.0f);
                float _9114 = (((_4948 | _4947) & 2147483647u) == 0u) ? asfloat(_4948 & _4947) : max(asfloat(_4948), asfloat(_4947));
                uint _9116 = asuint(_9114);
                float _9122 = (((_9116 | _4946) & 2147483647u) == 0u) ? asfloat(_9116 & _4946) : max(_9114, asfloat(_4946));
                float _9123 = mad(0.5f, clamp(_9088, 0.0f, 1.0f), _9083);
                float _9124 = mad(0.5f, clamp(_9078, 0.0f, 1.0f), _9073);
                float _9125 = mad(0.5f, clamp(_9098, 0.0f, 1.0f), _9093);
                float _9126 = asfloat(_7045);
                precise float _9127 = _9104 * _9126;
                bool _9128 = _9104 == 0.0f;
                float3 _9146 = float3(asfloat(march_k[444]), asfloat(march_k[445]), asfloat(march_k[446]));
                float3 _9163 = float3(asfloat(march_k[447]), asfloat(march_k[448]), asfloat(march_k[449]));
                precise float _9167 = _9124 * _7918;
                precise float _9171 = _9125 * _7928;
                precise float _9175 = _9123 * _7933;
                float _9179 = asfloat(_7046);
                precise float _9181 = _9104 * _9179;
                float _9185 = asfloat(_7047);
                precise float _9186 = _9104 * _9185;
                float _9191 = asfloat(march_k[450]);
                float _9192 = mad(_9191, mad(_9104, _9126, -1.0f), 1.0f);
                float _9193 = mad(_9191, mad(_9104, _9179, -1.0f), 1.0f);
                precise float _9194 = _7484 * _9073;
                bool _9196 = _9073 == 0.0f;
                float _9198 = ((_7484 == 0.0f) || _9196) ? 0.0f : _9194;
                precise float _9199 = _7480 * _9093;
                bool _9201 = _9093 == 0.0f;
                float _9203 = ((_7480 == 0.0f) || _9201) ? 0.0f : _9199;
                float _9204 = mad(_9191, mad(_9104, _9185, -1.0f), 1.0f);
                precise float _9205 = _9192 * _9073;
                precise float _9209 = (-0.0f) - _9192;
                precise float _9211 = _9193 * _9093;
                precise float _9215 = (-0.0f) - _9193;
                precise float _9217 = _7476 * _9083;
                bool _9219 = _9083 == 0.0f;
                float _9221 = ((_7476 == 0.0f) || _9219) ? 0.0f : _9217;
                precise float _9222 = _9204 * _9083;
                float _9229 = clamp(mad(_9122, _9146.x, _9163.x), 0.0f, 1.0f);
                precise float _9232 = (-0.0f) - _9204;
                float _9236 = clamp(mad(_9122, _9146.z, _9163.z), 0.0f, 1.0f);
                precise float _9237 = _9229 * _1621;
                float _9243 = asfloat(_7688);
                precise float _9244 = _9236 * _9243;
                bool _9245 = _9236 == 0.0f;
                float _9249 = mad(0.3183098733425140380859375f, clamp(mad(_9122, _9146.y, _9163.y), 0.0f, 1.0f), ((_9229 == 0.0f) || (_1621 == 0.0f)) ? 0.0f : _9237);
                precise float _9250 = _9249 + ((_7832 || (_7804 == 0.0f)) ? 0.0f : _7831);
                precise float _9251 = _9249 + ((_7832 || (_7807 == 0.0f)) ? 0.0f : _7847);
                precise float _9252 = _9249 + ((_7832 || (_7810 == 0.0f)) ? 0.0f : _7851);
                precise float _9253 = _9198 * _9250;
                precise float _9258 = _9203 * _9251;
                precise float _9263 = _9221 * _9252;
                float _9268 = asfloat(_7687);
                precise float _9269 = _9236 * _9268;
                float _9273 = asfloat(_7686);
                precise float _9274 = _9236 * _9273;
                _9287 = asuint(mad((_9245 || (_9273 == 0.0f)) ? 0.0f : _9274, mad(0.75f, mad(_9232, _9083, 1.0f), ((_9204 == 0.0f) || _9219) ? 0.0f : _9222), mad(((_9221 == 0.0f) || (_9252 == 0.0f)) ? 0.0f : _9263, (_9128 || (_9185 == 0.0f)) ? 0.0f : _9186, ((_9123 == 0.0f) || _7949) ? 0.0f : _9175)));
                _9288 = asuint(mad((_9245 || (_9268 == 0.0f)) ? 0.0f : _9269, mad(0.75f, mad(_9215, _9093, 1.0f), ((_9193 == 0.0f) || _9201) ? 0.0f : _9211), mad(((_9203 == 0.0f) || (_9251 == 0.0f)) ? 0.0f : _9258, (_9128 || (_9179 == 0.0f)) ? 0.0f : _9181, ((_9125 == 0.0f) || _7945) ? 0.0f : _9171)));
                _9289 = asuint(mad((_9245 || (_9243 == 0.0f)) ? 0.0f : _9244, mad(0.75f, mad(_9209, _9073, 1.0f), ((_9192 == 0.0f) || _9196) ? 0.0f : _9205), mad(((_9198 == 0.0f) || (_9250 == 0.0f)) ? 0.0f : _9253, (_9128 || (_9126 == 0.0f)) ? 0.0f : _9127, ((_9124 == 0.0f) || _7935) ? 0.0f : _9167)));
            }
            else
            {
                _9287 = 0u;
                _9288 = 0u;
                _9289 = 0u;
            }
            float3 _9303 = float3(asfloat(march_k[451]), asfloat(march_k[452]), asfloat(march_k[453]));
            float4 _9333 = float4(asfloat(march_k[454]), asfloat(march_k[455]), asfloat(march_k[456]), asfloat(march_k[457]));
            float4 _9354 = float4(asfloat(march_k[458]), asfloat(march_k[459]), asfloat(march_k[460]), asfloat(march_k[461]));
            float _9357 = asfloat(march_k[462]);
            precise float _9359 = asfloat(march_k[463]);
            float4 _9378 = float4(asfloat(march_k[464]), asfloat(march_k[465]), asfloat(march_k[466]), asfloat(march_k[467]));
            float _9381 = asfloat(march_k[468]);
            precise float _9383 = _1751 * _9359;
            precise float _9389 = 1.0f + log2((_7053 || (_9359 == 0.0f)) ? 0.0f : _9383);
            precise float _9390 = _7718.w + _9389;
            float4 _9411 = heap_tex2d(march_k[526]).SampleLevel(samp5, float2(mad(_9333.z, _1750, _9333.x), mad(_9333.w, _1749, _9333.y)), ((asuint(_9390) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _9390));
            float4 _9430 = float4(asfloat(march_k[469]), asfloat(march_k[470]), asfloat(march_k[471]), asfloat(march_k[472]));
            float _9433 = asfloat(march_k[473]);
            precise float _9434 = _3865 * _3865;
            float4 _9449 = float4(asfloat(march_k[474]), asfloat(march_k[475]), asfloat(march_k[476]), asfloat(march_k[477]));
            precise float _9455 = asfloat(march_k[478]);
            precise float _9458 = 1.0f - mad(_9430.z, _1751, _9430.y);
            float _9462 = log2(clamp(_9458, 0.0f, 1.0f));
            float _9463 = mad(_9455, clamp(mad(sqrt(mad(_3873, _3873, mad(_3866, _3866, _9434))), _9354.x, _9354.y), 0.0f, 1.0f), _9357);
            precise float _9464 = _9433 * _9462;
            float _9469 = exp2(((_9433 == 0.0f) || (_9462 == 0.0f)) ? 0.0f : _9464);
            float _9470 = mad(_9303.x, _9411.x, _9449.y);
            float _9471 = mad(_9303.y, _9411.y, _9449.z);
            float _9472 = mad(_9303.z, _9411.z, _9449.w);
            precise float _9473 = _9469 * _9470;
            bool _9474 = _9469 == 0.0f;
            float _9477 = (_9474 || (_9470 == 0.0f)) ? 0.0f : _9473;
            precise float _9478 = _9469 * _9471;
            float _9481 = (_9474 || (_9471 == 0.0f)) ? 0.0f : _9478;
            precise float _9482 = _9469 * _9472;
            float _9485 = (_9474 || (_9472 == 0.0f)) ? 0.0f : _9482;
            precise float _9486 = _9477 * _9463;
            bool _9488 = _9463 == 0.0f;
            float _9490 = ((_9477 == 0.0f) || _9488) ? 0.0f : _9486;
            precise float _9491 = _9481 * _9463;
            float _9494 = ((_9481 == 0.0f) || _9488) ? 0.0f : _9491;
            precise float _9495 = _9485 * _9463;
            float _9498 = ((_9485 == 0.0f) || _9488) ? 0.0f : _9495;
            uint _9519;
            if (_9381 == (-1.0f))
            {
                _9519 = 1065353216u;
            }
            else
            {
                precise float _9499 = _1749 - _9378.y;
                precise float _9500 = _1750 - _9378.x;
                precise float _9502 = _9499 * _9499;
                precise float _9505 = asfloat(march_k[479]);
                precise float _9506 = asfloat(march_k[480]);
                float _9507 = mad(_9381, sqrt(mad(_9500, _9500, _9502)), _9506);
                precise float _9508 = _9507 * _9505;
                float _9513 = clamp(((_9507 == 0.0f) || (_9505 == 0.0f)) ? 0.0f : _9508, 0.0f, 1.0f);
                precise float _9514 = (-2.0f) * _9513;
                precise float _9515 = _9514 + 3.0f;
                precise float _9516 = _9513 * _9513;
                _9519 = asuint(mad(_9516, _9515, 9.9999997473787516355514526367188e-05f));
            }
            float _9520 = asfloat(_9519);
            precise float _9521 = _9494 * _9520;
            bool _9523 = _9520 == 0.0f;
            float _9525 = ((_9494 == 0.0f) || _9523) ? 0.0f : _9521;
            precise float _9527 = _7630 + ((_7949 || _7936) ? 0.0f : _7948);
            precise float _9528 = (-0.25f) + _5527;
            precise float _9530 = _9490 * _9520;
            float _9533 = ((_9490 == 0.0f) || _9523) ? 0.0f : _9530;
            precise float _9534 = _9498 * _9520;
            float _9537 = ((_9498 == 0.0f) || _9523) ? 0.0f : _9534;
            precise float _9538 = _7625 + ((_7935 || _7936) ? 0.0f : _7934);
            precise float _9539 = _2230 * _7062;
            float _9542 = ((_2230 == 0.0f) || _7820) ? 0.0f : _9539;
            float _9543 = asfloat(_5506 ? _4979 : 1065353216u);
            precise float _9545 = _9525 * _7609;
            precise float _9549 = 1.33333337306976318359375f * _9528;
            float _9553 = clamp((_9528 == 0.0f) ? 0.0f : _9549, 0.0f, 1.0f);
            precise float _9554 = _7620 + ((_7945 || _7936) ? 0.0f : _7944);
            precise float _9557 = _2226 * _7470;
            float _9560 = ((_2226 == 0.0f) || _7812) ? 0.0f : _9557;
            precise float _9561 = _2206 * _7469;
            float _9564 = ((_2206 == 0.0f) || _7873) ? 0.0f : _9561;
            precise float _9565 = _9533 * _7609;
            precise float _9569 = _9537 * _7609;
            float _9582 = asfloat(march_k[481]);
            precise float _9584 = _9542 * _9553;
            bool _9586 = _9553 == 0.0f;
            float _9588 = ((_9542 == 0.0f) || _9586) ? 0.0f : _9584;
            float _9590 = asfloat(_9288);
            float _9591 = asfloat(_4947);
            precise float _9592 = _9590 * _9591;
            float _9597 = asfloat(_9289);
            float _9598 = asfloat(_4948);
            precise float _9599 = _9597 * _9598;
            precise float _9605 = _9560 * _9553;
            float _9608 = ((_9560 == 0.0f) || _9586) ? 0.0f : _9605;
            float _9610 = asfloat(_9287);
            float _9611 = asfloat(_4946);
            precise float _9612 = _9610 * _9611;
            precise float _9618 = _9564 * _9553;
            float _9621 = ((_9564 == 0.0f) || _9586) ? 0.0f : _9618;
            float _9623 = asfloat(_4945);
            precise float _9624 = _9598 + _9623;
            float _9625 = asfloat(_4944);
            precise float _9626 = _9591 + _9625;
            float _9627 = asfloat(_4943);
            precise float _9628 = _9611 + _9627;
            precise float _9635 = _9624 + _7689;
            uint _9636 = asuint(_9635);
            precise float _9637 = _9626 + _7690;
            uint _9638 = asuint(_9637);
            float _9639 = min(_9588, 0.0f);
            bool _9647 = march_k[482] != 0u;
            float _9649 = (((asuint(_9588) & 2147483647u) > 2139095040u) || _9647) ? min(_9639, _9582) : max(_9639, min(max(_9588, 0.0f), _9582));
            float _9650 = min(_9608, 0.0f);
            float _9658 = (((asuint(_9608) & 2147483647u) > 2139095040u) || _9647) ? min(_9650, _9582) : max(_9650, min(max(_9608, 0.0f), _9582));
            float _9659 = min(_9621, 0.0f);
            float _9667 = (((asuint(_9621) & 2147483647u) > 2139095040u) || _9647) ? min(_9659, _9582) : max(_9659, min(max(_9621, 0.0f), _9582));
            precise float _9670 = _9649 * _7609;
            precise float _9674 = _1739 + _1718;
            _1672 = asuint(_9674);
            precise float _9675 = _9658 * _7609;
            precise float _9680 = _9667 * _7609;
            precise float _9684 = _9628 + _7691;
            uint _9685 = asuint(_9684);
            float _9686 = asfloat(_1209);
            float _9689 = mad(((_9658 == 0.0f) || _7612) ? 0.0f : _9675, _9543, mad(mad(mad(_9543, _9533, ((_7846 == 0.0f) || (_7840 == 0.0f)) ? 0.0f : _7860), _7609, _9538), _7689, mad(mad(((_9533 == 0.0f) || _7612) ? 0.0f : _9565, _9543, (_7632 || (_7625 == 0.0f)) ? 0.0f : _7636), _9623, ((_9597 == 0.0f) || (_9598 == 0.0f)) ? 0.0f : _9599)));
            float _9690 = mad(((_9649 == 0.0f) || _7612) ? 0.0f : _9670, _9543, mad(mad(mad(_9543, _9525, ((_7871 == 0.0f) || (_7841 == 0.0f)) ? 0.0f : _7887), _7609, _9554), _7690, mad(mad(((_9525 == 0.0f) || _7612) ? 0.0f : _9545, _9543, (_7632 || (_7620 == 0.0f)) ? 0.0f : _7631), _9625, ((_9590 == 0.0f) || (_9591 == 0.0f)) ? 0.0f : _9592)));
            float _9691 = mad(((_9667 == 0.0f) || _7612) ? 0.0f : _9680, _9543, mad(mad(mad(_9543, _9537, ((_7923 == 0.0f) || (_7855 == 0.0f)) ? 0.0f : _7939), _7609, _9527), _7691, mad(mad(((_9537 == 0.0f) || _7612) ? 0.0f : _9569, _9543, (_7632 || (_7630 == 0.0f)) ? 0.0f : _7640), _9627, ((_9610 == 0.0f) || (_9611 == 0.0f)) ? 0.0f : _9612)));
            float _9698 = (((_9636 | _9638) & 2147483647u) == 0u) ? asfloat(_9636 & _9638) : max(_9635, _9637);
            uint _9700 = asuint(_9698);
            float _9706 = (((_9700 | _9685) & 2147483647u) == 0u) ? asfloat(_9700 & _9685) : max(_9698, _9684);
            uint _9707 = asuint(_9706);
            float _9708 = asfloat(_5285);
            float _9717 = (((897988541u | _5285) & 2147483647u) == 0u) ? asfloat(897988541u & _5285) : max(9.9999999747524270787835121154785e-07f, _9708);
            float _9718 = asfloat(_5284);
            float _9725 = (((897988541u | _5284) & 2147483647u) == 0u) ? asfloat(897988541u & _5284) : max(9.9999999747524270787835121154785e-07f, _9718);
            float _9726 = asfloat(_5286);
            float _9733 = (((897988541u | _5286) & 2147483647u) == 0u) ? asfloat(897988541u & _5286) : max(9.9999999747524270787835121154785e-07f, _9726);
            if ((_9686 < _9674) ? (!(_1718 < _9686)) : true)
            {
                _1688 = _1687;
                _1690 = _1689;
                _1692 = _1691;
                _1694 = _1693;
                _1706 = _1705;
                _1708 = _1707;
                _1710 = _1709;
            }
            else
            {
                precise float _9736 = _9686 - _1718;
                precise float _9737 = 1.0f / _9717;
                precise float _9738 = (-1.44269502162933349609375f) * _9736;
                float _9740 = (_9736 == 0.0f) ? 0.0f : _9738;
                precise float _9741 = 1.0f / _9733;
                precise float _9742 = _9740 * _9708;
                bool _9743 = _9740 == 0.0f;
                precise float _9747 = _9740 * _9718;
                precise float _9751 = _9740 * _9726;
                precise float _9755 = 1.0f / _9725;
                float _9756 = exp2((_9743 || (_9708 == 0.0f)) ? 0.0f : _9742);
                float _9757 = exp2((_9743 || (_9718 == 0.0f)) ? 0.0f : _9747);
                float _9758 = exp2((_9743 || (_9726 == 0.0f)) ? 0.0f : _9751);
                precise float _9759 = 1.0f - _9756;
                precise float _9760 = 1.0f - _9757;
                precise float _9761 = _9759 * _9689;
                float _9765 = ((_9759 == 0.0f) || (_9689 == 0.0f)) ? 0.0f : _9761;
                float _9766 = asfloat(_1695);
                precise float _9767 = _9756 * _9766;
                precise float _9773 = 1.0f - _9758;
                precise float _9774 = _9760 * _9690;
                float _9778 = ((_9760 == 0.0f) || (_9690 == 0.0f)) ? 0.0f : _9774;
                precise float _9779 = _9765 * _9737;
                precise float _9784 = _9773 * _9691;
                float _9788 = ((_9773 == 0.0f) || (_9691 == 0.0f)) ? 0.0f : _9784;
                precise float _9789 = _9778 * _9755;
                float _9794 = asfloat(_1700);
                precise float _9795 = _9758 * _9794;
                precise float _9804 = _9788 * _9741;
                float _9809 = asfloat(_1698);
                precise float _9810 = _9757 * _9809;
                _1688 = 1u;
                _1690 = asuint(mad(((_9788 == 0.0f) || (_9741 == 0.0f)) ? 0.0f : _9804, _9794, asfloat(_1669)));
                _1692 = asuint(mad(((_9778 == 0.0f) || (_9755 == 0.0f)) ? 0.0f : _9789, _9809, asfloat(_1667)));
                _1694 = asuint(mad(((_9765 == 0.0f) || (_9737 == 0.0f)) ? 0.0f : _9779, _9766, asfloat(_1665)));
                _1706 = asuint(((_9758 == 0.0f) || (_9794 == 0.0f)) ? 0.0f : _9795);
                _1708 = asuint(((_9756 == 0.0f) || (_9766 == 0.0f)) ? 0.0f : _9767);
                _1710 = asuint(((_9757 == 0.0f) || (_9809 == 0.0f)) ? 0.0f : _9810);
            }
            precise float _9822 = (-1.44269502162933349609375f) * _1739;
            float _9824 = (_1739 == 0.0f) ? 0.0f : _9822;
            float _9825 = asfloat(_3504);
            precise float _9826 = 1.0f / _9825;
            bool _9827 = 0.0f < _9825;
            float _9828 = asfloat(_1685);
            precise float _9829 = _1718 - _9828;
            precise float _9830 = _9824 * _9708;
            bool _9831 = _9824 == 0.0f;
            precise float _9835 = _9824 * _9726;
            precise float _9839 = _9824 * _9718;
            precise float _9843 = 1.0f / _9717;
            float _9844 = asfloat(_3506);
            precise float _9845 = _9844 * _9826;
            bool _9847 = _9826 == 0.0f;
            float _9851 = asfloat(_3503);
            precise float _9852 = _9851 * _9826;
            float _9857 = exp2((_9831 || (_9708 == 0.0f)) ? 0.0f : _9830);
            float _9858 = exp2((_9831 || (_9718 == 0.0f)) ? 0.0f : _9839);
            precise float _9860 = asfloat(_1659) + 1.0f;
            float _9862 = exp2((_9831 || (_9726 == 0.0f)) ? 0.0f : _9835);
            precise float _9863 = 1.0f - _9857;
            _1660 = WaveReadLaneFirst(asuint(_9860));
            precise float _9864 = 1.0f / _9733;
            precise float _9865 = _9863 * _9689;
            float _9869 = ((_9863 == 0.0f) || (_9689 == 0.0f)) ? 0.0f : _9865;
            precise float _9870 = 1.0f - _9858;
            float _9871 = asfloat(_3505);
            precise float _9872 = _9871 * _9826;
            precise float _9877 = 1.0f - _9862;
            precise float _9878 = 1.0f / _9725;
            precise float _9879 = _9870 * _9690;
            float _9883 = ((_9870 == 0.0f) || (_9690 == 0.0f)) ? 0.0f : _9879;
            precise float _9884 = _9869 * _9843;
            float _9888 = ((_9869 == 0.0f) || (_9843 == 0.0f)) ? 0.0f : _9884;
            uint _9889 = asuint(_9888);
            precise float _9890 = _9877 * _9691;
            float _9894 = ((_9877 == 0.0f) || (_9691 == 0.0f)) ? 0.0f : _9890;
            precise float _9895 = asfloat(march_k[483]);
            float _9896 = asfloat(_1695);
            float _9898 = mad(_9888, _9896, asfloat(_1665));
            _1666 = asuint(_9898);
            precise float _9899 = _9857 * _9896;
            float _9903 = ((_9857 == 0.0f) || (_9896 == 0.0f)) ? 0.0f : _9899;
            _1697 = asuint(_9903);
            precise float _9904 = _9894 * _9864;
            float _9908 = ((_9894 == 0.0f) || (_9864 == 0.0f)) ? 0.0f : _9904;
            uint _9909 = asuint(_9908);
            precise float _9910 = _9883 * _9878;
            float _9914 = ((_9883 == 0.0f) || (_9878 == 0.0f)) ? 0.0f : _9910;
            uint _9915 = asuint(_9914);
            float _9918 = asfloat(_1700);
            float _9920 = mad(_9908, _9918, asfloat(_1669));
            _1670 = asuint(_9920);
            float _9927 = (((_9889 | _9915) & 2147483647u) == 0u) ? asfloat(_9889 & _9915) : max(_9888, _9914);
            uint _9929 = asuint(_9927);
            float _9935 = (((_9929 | _9909) & 2147483647u) == 0u) ? asfloat(_9929 & _9909) : max(_9927, _9908);
            uint _9936 = asuint(_9935);
            float _9937 = asfloat(_1698);
            float _9939 = mad(_9914, _9937, asfloat(_1667));
            _1668 = asuint(_9939);
            precise float _9940 = _9903 * _9903;
            precise float _9941 = _9862 * _9918;
            float _9945 = ((_9862 == 0.0f) || (_9918 == 0.0f)) ? 0.0f : _9941;
            _1701 = asuint(_9945);
            float _9955 = (((730643660u | _9936) & 2147483647u) == 0u) ? asfloat(730643660u & _9936) : max(9.9999999600419720025001879548654e-13f, _9935);
            precise float _9956 = _9674 * _9895;
            bool _9957 = _9674 == 0.0f;
            float _9961 = clamp((_9957 || (_9895 == 0.0f)) ? 0.0f : _9956, 0.0f, 1.0f);
            precise float _9962 = _9940 * _9940;
            precise float _9963 = _9858 * _9937;
            float _9967 = ((_9858 == 0.0f) || (_9937 == 0.0f)) ? 0.0f : _9963;
            _1699 = asuint(_9967);
            _1680 = asuint(mad(_9955, _1718, asfloat(_1679)));
            precise float _9971 = _9955 + asfloat(_1673);
            _1674 = asuint(_9971);
            _1682 = asuint(mad(asfloat(_9827 ? asuint(((_9844 == 0.0f) || _9847) ? 0.0f : _9845) : 0u), _9955, asfloat(_1681)));
            _1678 = asuint(mad(asfloat(_9827 ? asuint(((_9871 == 0.0f) || _9847) ? 0.0f : _9872) : 0u), _9955, asfloat(_1677)));
            _1676 = asuint(mad(asfloat(_9827 ? asuint(((_9851 == 0.0f) || _9847) ? 0.0f : _9852) : 0u), _9955, asfloat(_1675)));
            _1686 = asuint(mad(_9962, _9829, _9828));
            precise float _9983 = _9955 + asfloat(_1683);
            _1684 = asuint(_9983);
            uint _10225;
            if (1.0f > _9961)
            {
                precise float _9985 = asfloat(march_k[484]);
                float4 _10002 = float4(asfloat(march_k[485]), asfloat(march_k[486]), asfloat(march_k[487]), asfloat(march_k[488]));
                float _10003 = asfloat(march_k[489]);
                float _10004 = asfloat(march_k[490]);
                float _10006 = asfloat(march_k[491]);
                float _10030 = asfloat(march_k[492]);
                float _10040 = asfloat(march_k[493]);
                float _10049 = asfloat(march_k[494]);
                float _10050 = asfloat(march_k[495]);
                float _10051 = asfloat(march_k[496]);
                float _10052 = log2(mad(_10002.z, _9674, 1.0f));
                precise float _10053 = asfloat(march_k[497]);
                precise float _10055 = _10049 * _518;
                precise float _10059 = asfloat(march_k[498]);
                precise float _10061 = _10050 * _535;
                precise float _10065 = asfloat(march_k[499]);
                float _10067 = floor(((_10049 == 0.0f) || _1126) ? 0.0f : _10055);
                float _10069 = floor(((_10050 == 0.0f) || _1121) ? 0.0f : _10061);
                precise float _10071 = _10006 * _10052;
                float _10075 = ((_10006 == 0.0f) || (_10052 == 0.0f)) ? 0.0f : _10071;
                uint _10077 = asuint(_10053) | asuint(_10067);
                precise float _10082 = asfloat(march_k[500]);
                uint _10084 = asuint(_10059) | asuint(_10069);
                precise float _10089 = _10051 * _10075;
                float _10114 = floor(((_10051 == 0.0f) || (_10075 == 0.0f)) ? 0.0f : _10089);
                float _10116 = asfloat(_1711);
                precise float _10117 = 1.0f - _10116;
                uint _10121 = asuint(_10065) | asuint(_10114);
                float _10132 = (((_1697 | _1699) & 2147483647u) == 0u) ? asfloat(_1697 & _1699) : max(_9903, _9967);
                uint _10134 = asuint(_10132);
                uint _10141 = uint(int(((_10121 & 2147483647u) == 0u) ? asfloat(_10121) : min(_10065, _10114)));
                precise float _10142 = 1.0f - ((((_10134 | _1701) & 2147483647u) == 0u) ? asfloat(_10134 & _1701) : max(_10132, _9945));
                float _10159 = float(int(_10141));
                precise float _10160 = _10003 * _9674;
                precise float _10164 = _10040 * _10159;
                float _10168 = ((_10040 == 0.0f) || (_10159 == 0.0f)) ? 0.0f : _10164;
                precise float _10170 = _10030 * _10168;
                precise float _10176 = (-1.0f) + exp2(((_10003 == 0.0f) || _9957) ? 0.0f : _10160);
                precise float _10177 = _10004 * _10176;
                precise float _10183 = (-1.0f) + exp2(((_10030 == 0.0f) || (_10168 == 0.0f)) ? 0.0f : _10170);
                float _10184 = mad(clamp(((_10004 == 0.0f) || (_10176 == 0.0f)) ? 0.0f : _10177, 0.0f, 1.0f), mad(mad(_9961, _10082, 1.0f), _1361, -0.100000001490116119384765625f), 0.100000001490116119384765625f);
                precise float _10186 = asfloat(march_k[501]);
                float _10187 = mad(_10183, _10186, _9674);
                precise float _10193 = (-0.0f) - clamp(_10117, 0.0f, 1.0f);
                float _10195 = clamp(mad(_10193, _9961, heap_tex3d(march_k[527]).SampleLevel(samp0, float3(_535, _518, _10075), 0.0f).x), 0.0f, 1.0f);
                float _10196 = mad(0.100000001490116119384765625f, _10142, 1.0f);
                float _10197 = mad(_9985, _10195, 1.0f);
                precise float _10198 = _10116 - _10195;
                precise float _10205 = heap_tex3d(march_k[528]).Load(int4(uint3(uint(int(((_10084 & 2147483647u) == 0u) ? asfloat(_10084) : min(_10059, _10069))), uint(int(((_10077 & 2147483647u) == 0u) ? asfloat(_10077) : min(_10053, _10067))), _10141), 0u)).x - (((asuint(_10187) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _10187));
                precise float _10206 = _10197 * _10184;
                float _10210 = ((_10197 == 0.0f) || (_10184 == 0.0f)) ? 0.0f : _10206;
                precise float _10212 = _10196 * _10205;
                float _10216 = ((_10196 == 0.0f) || (_10205 == 0.0f)) ? 0.0f : _10212;
                uint _10219 = asuint(_10210) | asuint(_10216);
                _1712 = asuint(((asuint(_10198) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _10198));
                _10225 = asuint(((_10219 & 2147483647u) == 0u) ? asfloat(_10219) : min(_10210, _10216));
            }
            else
            {
                _1712 = _1711;
                _10225 = _1740;
            }
            _1715 = asuint((((1036831949u | _10225) & 2147483647u) == 0u) ? asfloat(1036831949u & _10225) : max(0.100000001490116119384765625f, asfloat(_10225)));
            if (_606)
            {
                float _10260 = asfloat(march_k[502]);
                precise float _10261 = asfloat(march_k[503]);
                float _10265 = asfloat(march_k[504]);
                float _10266 = asfloat(_1702);
                precise float _10267 = _10266 * _10261;
                bool _10269 = march_k[505] != 0u;
                precise float _10273 = _9674 * _10261;
                float _10279 = log2(mad(clamp(((_10266 == 0.0f) || _10269) ? 0.0f : _10267, 0.0f, 1.0f), _10260, 1.0f));
                float _10280 = log2(mad(clamp((_9957 || _10269) ? 0.0f : _10273, 0.0f, 1.0f), _10260, 1.0f));
                precise float _10281 = _10265 * _10279;
                bool _10282 = march_k[506] != 0u;
                precise float _10286 = _10265 * _10280;
                uint _10290 = uint(int((_10282 || (_10279 == 0.0f)) ? 0.0f : _10281));
                uint _10291 = uint(int((_10282 || (_10280 == 0.0f)) ? 0.0f : _10286));
                if (int(_10290) < int(_10291))
                {
                    bool _11624;
                    uint _10293 = 0u;
                    uint _10295 = _10290;
                    uint _10296;
                    bool _10327;
                    for (;;)
                    {
                        heap_rwtex3d(march_k[529])[uint3(_435, _436, _10295)] = float4(_9898, _9939, _9920, 0.0f);
                        heap_rwtex3d(march_k[530])[uint3(_435, _436, _10295)] = float4(_9903, _9967, _9945, 1.0f);
                        _10296 = 1u + _10295;
                        _10327 = _10296 == _10291;
                        if (_10327)
                        {
                            _11624 = false;
                            break;
                        }
                        else
                        {
                            uint _10294 = _10293 + 1u;
                            if (_10294 < 4096u)
                            {
                                _10293 = _10294;
                                _10295 = _10296;
                                continue;
                            }
                            else
                            {
                                _11624 = true;
                                break;
                            }
                        }
                    }
                    if (_11624)
                    {
                        _11610 = false;
                        _11630 = _1660;
                        _11632 = _800;
                        _11634 = _1666;
                        _11636 = _1668;
                        _11638 = _1670;
                        _11640 = _1672;
                        _11642 = _1674;
                        _11644 = _1676;
                        _11646 = _1678;
                        _11648 = _1680;
                        _11650 = _1682;
                        _11652 = _1684;
                        _11654 = _1686;
                        _11656 = _1688;
                        _11658 = _1690;
                        _11660 = _1692;
                        _11662 = _1694;
                        _11664 = _1697;
                        _11666 = _1699;
                        _11668 = _1701;
                        _11670 = _1706;
                        _11672 = _1708;
                        _11674 = _1710;
                        break;
                    }
                }
            }
            _1662 = _1661 + 1u;
            float _10342 = asfloat(_1704);
            _1664 = (_9674 > _1154) ? _1663 : asuint((((_1663 | _9707) & 2147483647u) == 0u) ? asfloat(_1663 & _9707) : max(asfloat(_1663), _9706));
            if ((int(_1662) > int(9999u)) ? false : (((0.0f < _10342) || (0.0f > _10342)) ? false : ((_9674 > _1135) ? false : ((_1225 >= _9945) ? ((_1225 >= _9967) ? (!(_1225 >= _9903)) : true) : true))))
            {
                uint _1658 = _1657 + 1u;
                if (_1658 < 4096u)
                {
                    _1657 = _1658;
                    _1659 = _1660;
                    _1661 = _1662;
                    _1663 = _1664;
                    _1665 = _1666;
                    _1667 = _1668;
                    _1669 = _1670;
                    _1671 = _1672;
                    _1673 = _1674;
                    _1675 = _1676;
                    _1677 = _1678;
                    _1679 = _1680;
                    _1681 = _1682;
                    _1683 = _1684;
                    _1685 = _1686;
                    _1687 = _1688;
                    _1689 = _1690;
                    _1691 = _1692;
                    _1693 = _1694;
                    _1695 = _1697;
                    _1698 = _1699;
                    _1700 = _1701;
                    _1702 = _1672;
                    _1703 = _1704;
                    _1705 = _1706;
                    _1707 = _1708;
                    _1709 = _1710;
                    _1711 = _1712;
                    _1713 = _1715;
                    _1716 = _1717;
                    continue;
                }
                else
                {
                    _11610 = false;
                    _11630 = _1660;
                    _11632 = _1664;
                    _11634 = _1666;
                    _11636 = _1668;
                    _11638 = _1670;
                    _11640 = _1672;
                    _11642 = _1674;
                    _11644 = _1676;
                    _11646 = _1678;
                    _11648 = _1680;
                    _11650 = _1682;
                    _11652 = _1684;
                    _11654 = _1686;
                    _11656 = _1688;
                    _11658 = _1690;
                    _11660 = _1692;
                    _11662 = _1694;
                    _11664 = _1697;
                    _11666 = _1699;
                    _11668 = _1701;
                    _11670 = _1706;
                    _11672 = _1708;
                    _11674 = _1710;
                    break;
                }
            }
            else
            {
                _11610 = true;
                _11630 = _1660;
                _11632 = _1664;
                _11634 = _1666;
                _11636 = _1668;
                _11638 = _1670;
                _11640 = _1672;
                _11642 = _1674;
                _11644 = _1676;
                _11646 = _1678;
                _11648 = _1680;
                _11650 = _1682;
                _11652 = _1684;
                _11654 = _1686;
                _11656 = _1688;
                _11658 = _1690;
                _11660 = _1692;
                _11662 = _1694;
                _11664 = _1697;
                _11666 = _1699;
                _11668 = _1701;
                _11670 = _1706;
                _11672 = _1708;
                _11674 = _1710;
                break;
            }
        }
        uint _11719;
        uint _11720;
        uint _11721;
        uint _11722;
        uint _11723;
        uint _11724;
        uint _11725;
        uint _11726;
        uint _11727;
        uint _11728;
        uint _11729;
        uint _11730;
        uint _11731;
        uint _11732;
        uint _11733;
        uint _11734;
        uint _11735;
        uint _11736;
        uint _11737;
        uint _11738;
        uint _11739;
        uint _11740;
        uint _11741;
        uint _11742;
        uint _11743;
        bool _11847;
        if (_11610)
        {
            _11719 = _11632;
            _11720 = _11634;
            _11721 = _11636;
            _11722 = _11638;
            _11723 = _11642;
            _11724 = _11644;
            _11725 = _11646;
            _11726 = _11648;
            _11727 = _11650;
            _11728 = _11652;
            _11729 = _11654;
            _11730 = _11656;
            _11731 = _11658;
            _11732 = _11660;
            _11733 = _11662;
            _11734 = _11664;
            _11735 = _11666;
            _11736 = _11668;
            _11737 = _1704;
            _11738 = _11670;
            _11739 = _11672;
            _11740 = _11674;
            _11741 = _11640;
            _11742 = _11630;
            _11743 = _11640;
            _11847 = true;
        }
        else
        {
            _11719 = _800;
            _11720 = _800;
            _11721 = _800;
            _11722 = _800;
            _11723 = _800;
            _11724 = _800;
            _11725 = _800;
            _11726 = _800;
            _11727 = _800;
            _11728 = _800;
            _11729 = _800;
            _11730 = _800;
            _11731 = _800;
            _11732 = _800;
            _11733 = _800;
            _11734 = _800;
            _11735 = _800;
            _11736 = _800;
            _11737 = _800;
            _11738 = _800;
            _11739 = _800;
            _11740 = _800;
            _11741 = _800;
            _11742 = _800;
            _11743 = _800;
            _11847 = false;
        }
        _10356 = _11719;
        _10357 = _11720;
        _10358 = _11721;
        _10359 = _11722;
        _10360 = _11723;
        _10361 = _11724;
        _10362 = _11725;
        _10363 = _11726;
        _10364 = _11727;
        _10365 = _11728;
        _10366 = _11729;
        _10367 = _11730;
        _10368 = _11731;
        _10369 = _11732;
        _10370 = _11733;
        _10371 = _11734;
        _10372 = _11735;
        _10373 = _11736;
        _10374 = _11737;
        _10375 = _11738;
        _10376 = _11739;
        _10377 = _11740;
        _10378 = _11741;
        _10379 = _11742;
        _10380 = _11743;
        _11608 = _11847;
    }
    if (_11608)
    {
        bool _11626;
        if (_606)
        {
            uint _10381 = 576u + _760;
            uint _10389 = 592u + _760;
            float _10396 = asfloat(heap_bab(_749).Load((min(((_10389 < _760) ? 592u : _10389), 2147483584u) >> 2u) << 2u));
            uint _10397 = 596u + _760;
            float _10404 = asfloat(heap_bab(_749).Load((min(((_10397 < _760) ? 596u : _10397), 2147483584u) >> 2u) << 2u));
            precise float _10405 = 1.0f / asfloat(heap_bab(_749).Load((min(((_10381 < _760) ? 576u : _10381), 2147483584u) >> 2u) << 2u));
            float _10406 = asfloat(_10380);
            precise float _10407 = _10406 * _10405;
            bool _10409 = _10405 == 0.0f;
            precise float _10414 = 68.0f * _10396;
            float _10416 = (_10396 == 0.0f) ? 0.0f : _10414;
            float _10417 = log2(mad(clamp(((_10406 == 0.0f) || _10409) ? 0.0f : _10407, 0.0f, 1.0f), _10404, 1.0f));
            precise float _10418 = _10416 * _10417;
            bool _10419 = _10416 == 0.0f;
            uint _10423 = uint(int((_10419 || (_10417 == 0.0f)) ? 0.0f : _10418));
            bool _11851;
            if (int(68u) > int(_10423))
            {
                precise float _10425 = _1135 * _10405;
                float _10431 = log2(mad(clamp(((_1135 == 0.0f) || _10409) ? 0.0f : _10425, 0.0f, 1.0f), _10404, 1.0f));
                precise float _10432 = _10416 * _10431;
                uint _10436 = uint(int((_10419 || (_10431 == 0.0f)) ? 0.0f : _10432));
                bool _11628;
                uint _10437 = 0u;
                uint _10439 = _10423;
                uint _10440;
                bool _10478;
                for (;;)
                {
                    heap_rwtex3d(march_k[529])[uint3(_435, _436, _10439)] = float4(asfloat(_10357), asfloat(_10358), asfloat(_10359), 0.0f);
                    heap_rwtex3d(march_k[530])[uint3(_435, _436, _10439)] = float4(asfloat(_10371), asfloat(_10372), asfloat(_10373), asfloat((int(_10439) > int(_10436)) ? 0u : 1065353216u));
                    _10440 = 1u + _10439;
                    _10478 = 68u == _10440;
                    if (_10478)
                    {
                        _11628 = true;
                        break;
                    }
                    else
                    {
                        uint _10438 = _10437 + 1u;
                        if (_10438 < 4096u)
                        {
                            _10437 = _10438;
                            _10439 = _10440;
                            continue;
                        }
                        else
                        {
                            _11628 = false;
                            break;
                        }
                    }
                }
                bool _11850;
                if (_11628)
                {
                    _11850 = true;
                }
                else
                {
                    _11850 = false;
                }
                _11851 = _11850;
            }
            else
            {
                _11851 = true;
            }
            _11626 = _11851;
        }
        else
        {
            _11626 = true;
        }
        if (_11626)
        {
            precise float _10480 = 1.0f - _1225;
            precise float _10482 = asfloat(_10372) - _1225;
            precise float _10484 = asfloat(_10373) - _1225;
            precise float _10486 = asfloat(_10376) - _1225;
            precise float _10488 = asfloat(_10377) - _1225;
            precise float _10489 = 1.0f / _10480;
            uint _10491 = WaveReadLaneFirst(asuint(_10489));
            uint _10492 = 56u + _211;
            uint _10502 = (_10491 >> 23u) & 255u;
            bool _10506 = _10502 == 255u;
            bool _10507 = (_10491 & 8388607u) == 0u;
            uint _10512 = _10506 ? 9u : ((_10502 == 0u) ? (_10507 ? 6u : 7u) : 8u);
            precise float _10525 = asfloat(_10371) - _1225;
            precise float _10527 = asfloat(_10375) - _1225;
            float _10530 = asfloat((((516u >> (((!_10507) && _10506) ? uint((_10491 & 4194304u) != 0u) : (((_10491 >> 31u) != 0u) ? (11u - _10512) : _10512))) & 1u) != 0u) ? (_10491 & 2147483647u) : _10491);
            precise float _10531 = _10530 * _10488;
            bool _10532 = _10530 == 0.0f;
            precise float _10538 = _10530 * _10525;
            float _10542 = clamp((_10532 || (_10525 == 0.0f)) ? 0.0f : _10538, 0.0f, 1.0f);
            precise float _10544 = _10530 * _10484;
            float _10548 = clamp((_10532 || (_10484 == 0.0f)) ? 0.0f : _10544, 0.0f, 1.0f);
            precise float _10550 = _10530 * _10482;
            float _10554 = clamp((_10532 || (_10482 == 0.0f)) ? 0.0f : _10550, 0.0f, 1.0f);
            precise float _10556 = _10530 * _10486;
            precise float _10562 = _10530 * _10527;
            float _10568 = asfloat(_10378);
            uint _10748;
            uint _10749;
            uint _10750;
            uint _10751;
            uint _10752;
            uint _10753;
            uint _10754;
            uint _10755;
            uint _10756;
            if ((asfloat(heap_bab(_198).Load((min(((_10492 < _211) ? 56u : _10492), 2147483584u) >> 2u) << 2u)) < _10568) ? (!(0.0f < asfloat(_10374))) : true)
            {
                _10748 = asuint(_10548);
                _10749 = asuint(_10554);
                _10750 = _10357;
                _10751 = _10358;
                _10752 = _10359;
                _10753 = _10360;
                _10754 = _10363;
                _10755 = _10366;
                _10756 = asuint(_10542);
            }
            else
            {
                uint _10574 = 1772u + _292;
                uint _10583 = 1776u + _292;
                uint _10592 = 1760u + _292;
                uint _10601 = 1764u + _292;
                float4 _10626 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_108 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).SampleLevel(samp0, float2(mad(asfloat(heap_bab(_281).Load((min(((_10592 < _292) ? 1760u : _10592), 2147483584u) >> 2u) << 2u)), mad(_10568, _607, _883), asfloat(heap_bab(_281).Load((min(((_10574 < _292) ? 1772u : _10574), 2147483584u) >> 2u) << 2u))), mad(asfloat(heap_bab(_281).Load((min(((_10601 < _292) ? 1764u : _10601), 2147483584u) >> 2u) << 2u)), mad(_10568, _608, _836), asfloat(heap_bab(_281).Load((min(((_10583 < _292) ? 1776u : _10583), 2147483584u) >> 2u) << 2u)))), 0.0f);
                float _10628 = _10626.x;
                float _10629 = _10626.y;
                float _10630 = _10626.z;
                uint _10633 = min((_130 + 2576u), 2147483584u) >> 2u;
                float2 _10640 = asfloat(larp_raw_load2(_131, _10633));
                uint _10651 = asuint(asfloat(table_lists.Load((min((((_108 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
                bool _10653 = (_10651 >> 31u) != 0u;
                uint _10667 = _10653 ? (_10651 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_10651, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
                uint _10668 = 8u + _10667;
                float _10675 = asfloat(heap_bab(min((_10653 ? HEAP_VIEW_SLOT : _10651), NULL_SLOT)).Load((min(((_10668 < _10667) ? 8u : _10668), 2147483584u) >> 2u) << 2u));
                float _10677 = clamp(mad(_10568, _10640.x, _10640.y), 0.0f, 1.0f);
                uint _10678 = asuint(_10677);
                float _10686 = (((1028443341u | _10678) & 2147483647u) == 0u) ? asfloat(1028443341u & _10678) : max(0.0500000007450580596923828125f, _10677);
                precise float _10687 = _10675 * _10628;
                bool _10688 = _10675 == 0.0f;
                float _10691 = (_10688 || (_10628 == 0.0f)) ? 0.0f : _10687;
                uint _10692 = asuint(_10691);
                precise float _10693 = _10675 * _10629;
                float _10696 = (_10688 || (_10629 == 0.0f)) ? 0.0f : _10693;
                uint _10697 = asuint(_10696);
                precise float _10698 = _10675 * _10630;
                float _10701 = (_10688 || (_10630 == 0.0f)) ? 0.0f : _10698;
                uint _10702 = asuint(_10701);
                precise float _10703 = _10691 * _10542;
                precise float _10708 = _10696 * _10554;
                precise float _10713 = _10701 * _10548;
                float _10724 = (((_10692 | _10697) & 2147483647u) == 0u) ? asfloat(_10692 & _10697) : max(_10691, _10696);
                uint _10726 = asuint(_10724);
                float _10732 = (((_10726 | _10702) & 2147483647u) == 0u) ? asfloat(_10726 & _10702) : max(_10724, _10701);
                precise float _10746 = _10732 + asfloat(_10360);
                _10748 = 0u;
                _10749 = 0u;
                _10750 = asuint(mad(((_10691 == 0.0f) || (_10542 == 0.0f)) ? 0.0f : _10703, _10686, asfloat(_10357)));
                _10751 = asuint(mad(((_10696 == 0.0f) || (_10554 == 0.0f)) ? 0.0f : _10708, _10686, asfloat(_10358)));
                _10752 = asuint(mad(((_10701 == 0.0f) || (_10548 == 0.0f)) ? 0.0f : _10713, _10686, asfloat(_10359)));
                _10753 = asuint(_10746);
                _10754 = asuint(mad(_10732, _10568, asfloat(_10363)));
                _10755 = _10378;
                _10756 = 0u;
            }
            precise float _10759 = _815 + _815;
            bool _10760 = (0u != _10367) || (0u == _1210);
            float _10765 = asfloat(_10755);
            uint _10767 = _10755 | _420;
            uint _10819;
            uint _10820;
            uint _10821;
            if (_10759 > _419)
            {
                uint _10780 = min((_130 + 2576u), 2147483584u) >> 2u;
                float2 _10787 = asfloat(larp_raw_load2(_131, _10780));
                float _10791 = clamp(mad(_419, _10787.x, _10787.y), 0.0f, 1.0f);
                uint _10792 = asuint(_10791);
                float _10799 = (((1028443341u | _10792) & 2147483647u) == 0u) ? asfloat(1028443341u & _10792) : max(0.0500000007450580596923828125f, _10791);
                float _10800 = asfloat(_10756);
                precise float _10801 = _10799 * _10800;
                bool _10802 = _10799 == 0.0f;
                float _10807 = asfloat(_10749);
                precise float _10808 = _10799 * _10807;
                float _10813 = asfloat(_10748);
                precise float _10814 = _10799 * _10813;
                _10819 = asuint((_10802 || (_10813 == 0.0f)) ? 0.0f : _10814);
                _10820 = asuint((_10802 || (_10807 == 0.0f)) ? 0.0f : _10808);
                _10821 = asuint((_10802 || (_10800 == 0.0f)) ? 0.0f : _10801);
            }
            else
            {
                _10819 = _10748;
                _10820 = _10749;
                _10821 = _10756;
            }
            float _10822 = asfloat(_10753);
            precise float _10823 = 1.0f / _10822;
            bool _10824 = 0.0f < _10822;
            float _10825 = asfloat(_10365);
            precise float _10826 = 1.0f / _10825;
            bool _10827 = 0.0f < _10825;
            float _10836 = asfloat(_10754);
            precise float _10837 = _10836 * _10823;
            float _10843 = asfloat(_10364);
            precise float _10844 = _10843 * _10826;
            bool _10846 = _10826 == 0.0f;
            uint _10850 = _10824 ? asuint(((_10836 == 0.0f) || (_10823 == 0.0f)) ? 0.0f : _10837) : _10754;
            float _10853 = asfloat(_10362);
            precise float _10854 = _10853 * _10826;
            float _10859 = asfloat(_10361);
            precise float _10860 = _10859 * _10826;
            precise float _10866 = 0.5f - _535;
            uint _10870 = min((_130 + 2576u), 2147483584u) >> 2u;
            float2 _10877 = asfloat(larp_raw_load2(_131, _10870));
            uint _10883 = min((_713 + 416u), 2147483584u) >> 2u;
            float4 _10893 = asfloat(uint4(heap_bab(_714).Load((_10883) << 2u), heap_bab(_714).Load((_10883 + 1u) << 2u), _800, heap_bab(_714).Load((_10883 + 3u) << 2u)));
            float _10894 = _10893.x;
            float _10895 = _10893.y;
            float _10896 = _10893.w;
            uint _10899 = min((_713 + 432u), 2147483584u) >> 2u;
            float4 _10909 = asfloat(uint4(heap_bab(_714).Load((_10899) << 2u), heap_bab(_714).Load((_10899 + 1u) << 2u), _800, heap_bab(_714).Load((_10899 + 3u) << 2u)));
            uint _10915 = min((_713 + 448u), 2147483584u) >> 2u;
            float4 _10925 = asfloat(uint4(heap_bab(_714).Load((_10915) << 2u), heap_bab(_714).Load((_10915 + 1u) << 2u), _800, heap_bab(_714).Load((_10915 + 3u) << 2u)));
            uint _10932 = min((_713 + 464u), 2147483584u) >> 2u;
            float4 _10942 = asfloat(uint4(heap_bab(_714).Load((_10932) << 2u), heap_bab(_714).Load((_10932 + 1u) << 2u), _800, heap_bab(_714).Load((_10932 + 3u) << 2u)));
            float _10948 = asfloat((_10824 || (0.0f > _10822)) ? _10850 : ((_10765 > _1211) ? asuint(((_10767 & 2147483647u) == 0u) ? asfloat(_10767) : min(_10765, _419)) : _420));
            uint _10960 = asuint(asfloat(table_lists.Load((min((((_108 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
            bool _10962 = (_10960 >> 31u) != 0u;
            uint _10976 = _10962 ? (_10960 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_10960, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
            uint _10977 = 4u + _10976;
            float _10984 = asfloat(heap_bab(min((_10962 ? HEAP_VIEW_SLOT : _10960), NULL_SLOT)).Load((min(((_10977 < _10976) ? 4u : _10977), 2147483584u) >> 2u) << 2u));
            precise float _10985 = 0.5f - _518;
            precise float _10987 = mad(_10948, _607, _883) + asfloat(_10827 ? asuint(((_10843 == 0.0f) || _10846) ? 0.0f : _10844) : 0u);
            precise float _10989 = mad(_10948, _608, _836) + asfloat(_10827 ? asuint(((_10853 == 0.0f) || _10846) ? 0.0f : _10854) : 0u);
            precise float _10990 = 1.0f / ((((1065353216u | _10379) & 2147483647u) == 0u) ? asfloat(1065353216u & _10379) : max(1.0f, asfloat(_10379)));
            precise float _10992 = mad(_10948, _609, _838) + asfloat(_10827 ? asuint(((_10859 == 0.0f) || _10846) ? 0.0f : _10860) : 0u);
            precise float _10993 = _732 + _10987;
            precise float _10994 = _733 + _10989;
            precise float _10995 = _734 + _10992;
            float _10998 = clamp(mad(asfloat(_1209), _10877.x, _10877.y), 0.0f, 1.0f);
            uint _10999 = asuint(_10998);
            precise float _11000 = _10822 * _10990;
            precise float _11005 = _10896 * _10993;
            bool _11007 = _10993 == 0.0f;
            precise float _11010 = _10894 * _10993;
            precise float _11014 = _10895 * _10993;
            float _11024 = (((1028443341u | _10999) & 2147483647u) == 0u) ? asfloat(1028443341u & _10999) : max(0.0500000007450580596923828125f, _10998);
            float _11028 = asfloat(_10750);
            precise float _11029 = _10984 * _11028;
            bool _11030 = _10984 == 0.0f;
            float _11033 = (_11030 || (_11028 == 0.0f)) ? 0.0f : _11029;
            float _11034 = asfloat(_10760 ? asuint(clamp((_10532 || (_10486 == 0.0f)) ? 0.0f : _10556, 0.0f, 1.0f)) : _10756);
            precise float _11035 = _11024 * _11034;
            bool _11036 = _11024 == 0.0f;
            float _11043 = asfloat(_10760 ? asuint(clamp((_10532 || (_10527 == 0.0f)) ? 0.0f : _10562, 0.0f, 1.0f)) : _10748);
            precise float _11044 = _11024 * _11043;
            float _11048 = asfloat(_10760 ? asuint(clamp((_10532 || (_10488 == 0.0f)) ? 0.0f : _10531, 0.0f, 1.0f)) : _10749);
            precise float _11049 = _11024 * _11048;
            precise float _11053 = _10942.w + mad(_10925.w, _10995, mad(_10909.w, _10994, ((_10896 == 0.0f) || _11007) ? 0.0f : _11005));
            precise float _11054 = _10942.x + mad(_10925.x, _10995, mad(_10909.x, _10994, ((_10894 == 0.0f) || _11007) ? 0.0f : _11010));
            precise float _11055 = _10942.y + mad(_10925.y, _10995, mad(_10909.y, _10994, ((_10895 == 0.0f) || _11007) ? 0.0f : _11014));
            float _11056 = asfloat(_10751);
            precise float _11057 = _10984 * _11056;
            float _11060 = (_11030 || (_11056 == 0.0f)) ? 0.0f : _11057;
            float _11061 = asfloat(_10752);
            precise float _11062 = _10984 * _11061;
            float _11065 = (_11030 || (_11061 == 0.0f)) ? 0.0f : _11062;
            precise float _11066 = 1.0f / _11053;
            float _11067 = asfloat(_10760 ? _10370 : _10750);
            precise float _11068 = _10984 * _11067;
            float _11072 = asfloat(_10760 ? _10369 : _10751);
            precise float _11073 = _10984 * _11072;
            float _11077 = asfloat(_10760 ? _10368 : _10752);
            precise float _11078 = _10984 * _11077;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_400, _399)] = float4(_11033, _11060, _11065, 0.0f);
            precise float _11097 = 0.7153999805450439453125f * _11060;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_400, _399)] = float4((_11030 || (_11067 == 0.0f)) ? 0.0f : _11068, (_11030 || (_11072 == 0.0f)) ? 0.0f : _11073, (_11030 || (_11077 == 0.0f)) ? 0.0f : _11078, 0.0f);
            float _11115 = asfloat(_10821);
            float _11116 = asfloat(_10820);
            float _11117 = asfloat(_10819);
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_400, _399)] = float4(_11115, _11116, _11117, 0.0f);
            precise float _11133 = _11054 * _11066;
            bool _11135 = _11066 == 0.0f;
            precise float _11138 = _11055 * _11066;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_400, _399)] = float4((_11036 || (_11034 == 0.0f)) ? 0.0f : _11035, (_11036 || (_11048 == 0.0f)) ? 0.0f : _11049, (_11036 || (_11043 == 0.0f)) ? 0.0f : _11044, 0.0f);
            float _11176 = (((_10821 | _10820) & 2147483647u) == 0u) ? asfloat(_10821 & _10820) : max(_11115, _11116);
            uint _11178 = asuint(_11176);
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_400, _399)] = float4(mad(0.5f, ((_11054 == 0.0f) || _11135) ? 0.0f : _11133, _10866), mad(-0.5f, ((_11055 == 0.0f) || _11135) ? 0.0f : _11138, _10985), asfloat(_10850), ((_10822 == 0.0f) || (_10990 == 0.0f)) ? 0.0f : _11000);
            uint _11209 = min(asuint(asfloat(table_lists.Load((min((((_107 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
            heap_rwtex2df(_11209)[uint2(_400, _399)] = float4((((897988541u | _10356) & 2147483647u) == 0u) ? asfloat(897988541u & _10356) : max(9.9999999747524270787835121154785e-07f, asfloat(_10356)), heap_rwtex2df(_11209)[uint2(_400, _399)].xxxx.yzw).x;
            uint _11229 = min(asuint(asfloat(table_lists.Load((min((((_107 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
            float4 _11232 = heap_rwtex2df(_11229)[uint2(_400, _399)].xxxx;
            heap_rwtex2df(_11229)[uint2(_400, _399)] = float4(mad(_11232.x, (((_11178 | _10819) & 2147483647u) == 0u) ? asfloat(_11178 & _10819) : max(_11176, _11117), mad(0.07209999859333038330078125f, _11065, mad(0.2125000059604644775390625f, _11033, (_11060 == 0.0f) ? 0.0f : _11097))), _11232.yzw).x;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_400, _399)] = 0.0f.xxxx;
            return;
        }
    }
}

[numthreads(32, 1, 1)]
void main(SPIRV_Cross_Input stage_input)
{
    gl_WorkGroupID = stage_input.gl_WorkGroupID;
    gl_LocalInvocationIndex = stage_input.gl_LocalInvocationIndex;
    comp_main();
}
