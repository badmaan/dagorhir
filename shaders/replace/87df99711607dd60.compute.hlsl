// 87df99711607dd60, compute: CS_Gather_Classified_19_255b235d_Wrapped (volumetric ray-march,
// same shader family as upstream 7c1419b5888b6d38.compute.hlsl / CS_Gather_Classified_4).
//
// 100% bit-exact replacement generated from the translator's DXIL (dxil-spirv + SPIRV-Cross):
// - Preserves every float operation (`precise`, `mad`, `v_mul_legacy_f32` zero-selects,
//   `v_max_f32`/`v_min_f32` sign-zero selects, exact bounds, ZERO FP16, ZERO fast-math).
// - Hoists 577 provably dispatch-invariant SSA declarations out of the
//   main ray-march loop (eliminating 11 `table_lists` loads, 4 `view_shifts`
//   loads, and 381 `ByteAddressBuffer` constant loads per lane per ray-march step)
//   into `groupshared uint march_k[531]`, populated once by lane 0 before any branch
//   with a single `GroupMemoryBarrierWithGroupSync()`.
// - Uses `view_heap_layout.hlsli` (`NULL_SLOT` / `HEAP_VIEW_SLOT`) for both
//   descriptor heap sizes.

#include "view_heap_layout.hlsli"
#include "lighting_raw_loads.hlsli"

static uint _801;
static bool _11850;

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
    // dispatch-invariant march table words & constants hoisted out of L729 ray-march loop.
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
        uint p_745 = asuint(asfloat(table_lists.Load((min((((p_108 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_747 = (p_745 >> 31u) != 0u;
        uint p_750 = min((p_747 ? HEAP_VIEW_SLOT : p_745), NULL_SLOT);
        uint p_761 = p_747 ? (p_745 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_745, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_900 = asuint(asfloat(table_lists.Load((min((((p_108 + 3168u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_902 = (p_900 >> 31u) != 0u;
        uint p_905 = p_902 ? (p_900 << 4u) : 0u;
        uint p_906 = min((p_902 ? HEAP_VIEW_SLOT : p_900), NULL_SLOT);
        uint p_911 = min((p_905 + 32u), 2147483584u) >> 2u;
        float4 p_924 = asfloat(larp_raw_load4(p_906, p_911));
        float p_925 = p_924.x;
        uint p_1217 = min((p_130 + 1040u), 2147483584u) >> 2u;
        float4 p_1225 = asfloat(uint4(_801, _801, heap_bab(p_131).Load((p_1217 + 2u) << 2u), heap_bab(p_131).Load((p_1217 + 3u) << 2u)));
        float p_1227 = p_1225.w;
        uint p_1338 = min((p_130 + 2848u), 2147483584u) >> 2u;
        float2 p_1345 = asfloat(larp_raw_load2(p_131, p_1338));
        float p_1347 = p_1345.y;
        uint p_1351 = min((p_130 + 2448u), 2147483584u) >> 2u;
        float3 p_1361 = asfloat(larp_raw_load3(p_131, p_1351));
        float p_1363 = p_1361.y;
        float p_1364 = p_1361.z;
        precise float p_1722 = 0.0500000007450580596923828125f + p_925;
        march_k[0] = asuint(p_1722);
        precise float p_1798 = asfloat(heap_bab(p_906).Load((min((p_905 + 80u), 2147483584u) >> 2u) << 2u)) - p_925;
        march_k[1] = asuint(p_1798);
        precise float p_1959 = 1.0f - p_925;
        march_k[2] = asuint(p_1959);
        uint p_1963 = min((p_905 + 176u), 2147483584u) >> 2u;
        float4 p_1974 = asfloat(uint4(_801, heap_bab(p_906).Load((p_1963 + 1u) << 2u), heap_bab(p_906).Load((p_1963 + 2u) << 2u), heap_bab(p_906).Load((p_1963 + 3u) << 2u)));
        float p_1976 = p_1974.z;
        march_k[3] = asuint(p_1976);
        float p_1977 = p_1974.w;
        march_k[4] = asuint(p_1977);
        uint p_1980 = min((p_905 + 192u), 2147483584u) >> 2u;
        float2 p_1987 = asfloat(larp_raw_load2(p_906, p_1980));
        float p_1988 = p_1987.x;
        march_k[5] = asuint(p_1988);
        uint p_1992 = min((p_905 + 224u), 2147483584u) >> 2u;
        float3 p_2002 = asfloat(larp_raw_load3(p_906, p_1992));
        march_k[6] = asuint(p_2002.x); march_k[7] = asuint(p_2002.y); march_k[8] = asuint(p_2002.z);
        float p_2003 = p_2002.x;
        march_k[9] = asuint(p_2003);
        precise float p_2078 = 1.0f - p_1976;
        march_k[10] = asuint(p_2078);
        precise float p_2103 = p_1974.y + (-1.0f);
        march_k[11] = asuint(p_2103);
        uint p_2120 = min((p_130 + 2592u), 2147483584u) >> 2u;
        float4 p_2133 = asfloat(larp_raw_load4(p_131, p_2120));
        float p_2134 = p_2133.x;
        march_k[12] = asuint(p_2134);
        float p_2135 = p_2133.y;
        march_k[13] = asuint(p_2135);
        float p_2136 = p_2133.z;
        march_k[14] = asuint(p_2136);
        float p_2137 = p_2133.w;
        march_k[15] = asuint(p_2137);
        uint p_2141 = min((p_130 + 1152u), 2147483584u) >> 2u;
        float2 p_2148 = asfloat(larp_raw_load2(p_131, p_2141));
        march_k[16] = asuint(p_2148.x); march_k[17] = asuint(p_2148.y);
        float p_2149 = p_2148.x;
        march_k[18] = asuint(p_2149);
        precise float p_2151 = p_1987.y - p_1988;
        march_k[19] = asuint(p_2151);
        float p_2245 = asfloat(heap_bab(p_131).Load((min((p_130 + 1008u), 2147483584u) >> 2u) << 2u));
        march_k[20] = asuint(p_2245);
        uint p_2286 = min((p_130 + 2624u), 2147483584u) >> 2u;
        float3 p_2296 = asfloat(larp_raw_load3(p_131, p_2286));
        march_k[21] = asuint(p_2296.x); march_k[22] = asuint(p_2296.y); march_k[23] = asuint(p_2296.z);
        float p_2299 = p_2296.z;
        march_k[24] = asuint(p_2299);
        uint p_2356 = min((p_130 + 2608u), 2147483584u) >> 2u;
        float4 p_2369 = asfloat(larp_raw_load4(p_131, p_2356));
        march_k[25] = asuint(p_2369.x); march_k[26] = asuint(p_2369.y); march_k[27] = asuint(p_2369.z); march_k[28] = asuint(p_2369.w);
        float p_2371 = p_2369.y;
        march_k[29] = asuint(p_2371);
        uint p_2422 = min((p_130 + 1968u), 2147483584u) >> 2u;
        float3 p_2432 = asfloat(larp_raw_load3(p_131, p_2422));
        march_k[30] = asuint(p_2432.x); march_k[31] = asuint(p_2432.y); march_k[32] = asuint(p_2432.z);
        uint p_2439 = min((p_130 + 1984u), 2147483584u) >> 2u;
        float3 p_2449 = asfloat(larp_raw_load3(p_131, p_2439));
        march_k[33] = asuint(p_2449.x); march_k[34] = asuint(p_2449.y); march_k[35] = asuint(p_2449.z);
        float p_2453 = p_166.x;
        march_k[36] = asuint(p_2453);
        float p_2454 = p_166.y;
        march_k[37] = asuint(p_2454);
        float p_2455 = p_166.z;
        march_k[38] = asuint(p_2455);
        uint p_2471 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 768u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[39] = p_2471;
        uint p_2490 = min((p_130 + 2000u), 2147483584u) >> 2u;
        float3 p_2500 = asfloat(larp_raw_load3(p_131, p_2490));
        march_k[40] = asuint(p_2500.x); march_k[41] = asuint(p_2500.y); march_k[42] = asuint(p_2500.z);
        uint p_2529 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_2542 = asfloat(larp_raw_load4(p_131, p_2529));
        march_k[43] = asuint(p_2542.x); march_k[44] = asuint(p_2542.y); march_k[45] = asuint(p_2542.z); march_k[46] = asuint(p_2542.w);
        float p_2545 = p_2542.z;
        march_k[47] = asuint(p_2545);
        uint p_2550 = min((p_130 + 2976u), 2147483584u) >> 2u;
        float4 p_2563 = asfloat(larp_raw_load4(p_131, p_2550));
        float p_2564 = p_2563.x;
        march_k[48] = asuint(p_2564);
        float p_2565 = p_2563.y;
        march_k[49] = asuint(p_2565);
        float p_2566 = p_2563.z;
        march_k[50] = asuint(p_2566);
        float p_2567 = p_2563.w;
        march_k[51] = asuint(p_2567);
        uint p_2571 = min((p_130 + 2992u), 2147483584u) >> 2u;
        float4 p_2584 = asfloat(larp_raw_load4(p_131, p_2571));
        uint p_2592 = min((p_130 + 3008u), 2147483584u) >> 2u;
        float4 p_2602 = asfloat(uint4(heap_bab(p_131).Load((p_2592) << 2u), _801, heap_bab(p_131).Load((p_2592 + 2u) << 2u), heap_bab(p_131).Load((p_2592 + 3u) << 2u)));
        march_k[52] = asuint(p_2602.x); march_k[53] = asuint(p_2602.y); march_k[54] = asuint(p_2602.z); march_k[55] = asuint(p_2602.w);
        float p_2603 = p_2602.x;
        march_k[56] = asuint(p_2603);
        uint p_2609 = min((p_130 + 3024u), 2147483584u) >> 2u;
        float4 p_2622 = asfloat(larp_raw_load4(p_131, p_2609));
        float p_2623 = p_2622.x;
        march_k[57] = asuint(p_2623);
        float p_2624 = p_2622.y;
        march_k[58] = asuint(p_2624);
        float p_2625 = p_2622.z;
        march_k[59] = asuint(p_2625);
        float p_2626 = p_2622.w;
        march_k[60] = asuint(p_2626);
        uint p_2630 = min((p_130 + 3040u), 2147483584u) >> 2u;
        float4 p_2643 = asfloat(larp_raw_load4(p_131, p_2630));
        march_k[61] = asuint(p_2643.x); march_k[62] = asuint(p_2643.y); march_k[63] = asuint(p_2643.z); march_k[64] = asuint(p_2643.w);
        precise float p_2648 = p_2542.w - p_2545;
        march_k[65] = asuint(p_2648);
        precise float p_2654 = p_2584.y - p_2565;
        march_k[66] = asuint(p_2654);
        precise float p_2657 = p_2584.x - p_2564;
        march_k[67] = asuint(p_2657);
        precise float p_2670 = p_2584.z - p_2566;
        march_k[68] = asuint(p_2670);
        precise float p_2673 = p_2643.w - p_2626;
        march_k[69] = asuint(p_2673);
        precise float p_2680 = p_2584.w - p_2567;
        march_k[70] = asuint(p_2680);
        uint p_2729 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_2742 = asfloat(larp_raw_load4(p_131, p_2729));
        march_k[71] = asuint(p_2742.x); march_k[72] = asuint(p_2742.y); march_k[73] = asuint(p_2742.z); march_k[74] = asuint(p_2742.w);
        float p_2745 = p_2742.z;
        march_k[75] = asuint(p_2745);
        uint p_2750 = min((p_130 + 3088u), 2147483584u) >> 2u;
        float4 p_2763 = asfloat(larp_raw_load4(p_131, p_2750));
        float p_2764 = p_2763.x;
        march_k[76] = asuint(p_2764);
        float p_2765 = p_2763.y;
        march_k[77] = asuint(p_2765);
        float p_2766 = p_2763.z;
        march_k[78] = asuint(p_2766);
        float p_2767 = p_2763.w;
        march_k[79] = asuint(p_2767);
        uint p_2771 = min((p_130 + 3104u), 2147483584u) >> 2u;
        float4 p_2784 = asfloat(larp_raw_load4(p_131, p_2771));
        uint p_2792 = min((p_130 + 3120u), 2147483584u) >> 2u;
        float4 p_2802 = asfloat(uint4(heap_bab(p_131).Load((p_2792) << 2u), _801, heap_bab(p_131).Load((p_2792 + 2u) << 2u), heap_bab(p_131).Load((p_2792 + 3u) << 2u)));
        march_k[80] = asuint(p_2802.x); march_k[81] = asuint(p_2802.y); march_k[82] = asuint(p_2802.z); march_k[83] = asuint(p_2802.w);
        float p_2803 = p_2802.x;
        march_k[84] = asuint(p_2803);
        uint p_2809 = min((p_130 + 3136u), 2147483584u) >> 2u;
        float4 p_2822 = asfloat(larp_raw_load4(p_131, p_2809));
        float p_2823 = p_2822.x;
        march_k[85] = asuint(p_2823);
        float p_2824 = p_2822.y;
        march_k[86] = asuint(p_2824);
        float p_2825 = p_2822.z;
        march_k[87] = asuint(p_2825);
        float p_2826 = p_2822.w;
        march_k[88] = asuint(p_2826);
        uint p_2830 = min((p_130 + 3152u), 2147483584u) >> 2u;
        float4 p_2843 = asfloat(larp_raw_load4(p_131, p_2830));
        march_k[89] = asuint(p_2843.x); march_k[90] = asuint(p_2843.y); march_k[91] = asuint(p_2843.z); march_k[92] = asuint(p_2843.w);
        precise float p_2848 = p_2742.w - p_2745;
        march_k[93] = asuint(p_2848);
        precise float p_2854 = p_2784.y - p_2765;
        march_k[94] = asuint(p_2854);
        precise float p_2857 = p_2784.x - p_2764;
        march_k[95] = asuint(p_2857);
        precise float p_2870 = p_2784.z - p_2766;
        march_k[96] = asuint(p_2870);
        precise float p_2873 = p_2843.w - p_2826;
        march_k[97] = asuint(p_2873);
        precise float p_2880 = p_2784.w - p_2767;
        march_k[98] = asuint(p_2880);
        uint p_2933 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_2946 = asfloat(larp_raw_load4(p_131, p_2933));
        march_k[99] = asuint(p_2946.x); march_k[100] = asuint(p_2946.y); march_k[101] = asuint(p_2946.z); march_k[102] = asuint(p_2946.w);
        float p_2949 = p_2946.z;
        march_k[103] = asuint(p_2949);
        uint p_2953 = min((p_130 + 3200u), 2147483584u) >> 2u;
        float4 p_2966 = asfloat(larp_raw_load4(p_131, p_2953));
        float p_2967 = p_2966.x;
        march_k[104] = asuint(p_2967);
        float p_2968 = p_2966.y;
        march_k[105] = asuint(p_2968);
        float p_2969 = p_2966.z;
        march_k[106] = asuint(p_2969);
        float p_2970 = p_2966.w;
        march_k[107] = asuint(p_2970);
        uint p_2974 = min((p_130 + 3216u), 2147483584u) >> 2u;
        float4 p_2987 = asfloat(larp_raw_load4(p_131, p_2974));
        uint p_2994 = min((p_130 + 3232u), 2147483584u) >> 2u;
        float4 p_3004 = asfloat(uint4(heap_bab(p_131).Load((p_2994) << 2u), _801, heap_bab(p_131).Load((p_2994 + 2u) << 2u), heap_bab(p_131).Load((p_2994 + 3u) << 2u)));
        march_k[108] = asuint(p_3004.x); march_k[109] = asuint(p_3004.y); march_k[110] = asuint(p_3004.z); march_k[111] = asuint(p_3004.w);
        float p_3005 = p_3004.x;
        march_k[112] = asuint(p_3005);
        uint p_3011 = min((p_130 + 3248u), 2147483584u) >> 2u;
        float4 p_3024 = asfloat(larp_raw_load4(p_131, p_3011));
        float p_3025 = p_3024.x;
        march_k[113] = asuint(p_3025);
        float p_3026 = p_3024.y;
        march_k[114] = asuint(p_3026);
        float p_3027 = p_3024.z;
        march_k[115] = asuint(p_3027);
        float p_3028 = p_3024.w;
        march_k[116] = asuint(p_3028);
        uint p_3032 = min((p_130 + 3264u), 2147483584u) >> 2u;
        float4 p_3045 = asfloat(larp_raw_load4(p_131, p_3032));
        march_k[117] = asuint(p_3045.x); march_k[118] = asuint(p_3045.y); march_k[119] = asuint(p_3045.z); march_k[120] = asuint(p_3045.w);
        precise float p_3050 = p_2946.w - p_2949;
        march_k[121] = asuint(p_3050);
        precise float p_3056 = p_2987.y - p_2968;
        march_k[122] = asuint(p_3056);
        precise float p_3059 = p_2987.x - p_2967;
        march_k[123] = asuint(p_3059);
        precise float p_3072 = p_2987.z - p_2969;
        march_k[124] = asuint(p_3072);
        precise float p_3075 = p_3045.w - p_3028;
        march_k[125] = asuint(p_3075);
        precise float p_3082 = p_2987.w - p_2970;
        march_k[126] = asuint(p_3082);
        uint p_3135 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_3148 = asfloat(larp_raw_load4(p_131, p_3135));
        march_k[127] = asuint(p_3148.x); march_k[128] = asuint(p_3148.y); march_k[129] = asuint(p_3148.z); march_k[130] = asuint(p_3148.w);
        float p_3151 = p_3148.z;
        march_k[131] = asuint(p_3151);
        uint p_3156 = min((p_130 + 3312u), 2147483584u) >> 2u;
        float4 p_3169 = asfloat(larp_raw_load4(p_131, p_3156));
        float p_3170 = p_3169.x;
        march_k[132] = asuint(p_3170);
        float p_3171 = p_3169.y;
        march_k[133] = asuint(p_3171);
        float p_3172 = p_3169.z;
        march_k[134] = asuint(p_3172);
        float p_3173 = p_3169.w;
        march_k[135] = asuint(p_3173);
        uint p_3177 = min((p_130 + 3328u), 2147483584u) >> 2u;
        float4 p_3190 = asfloat(larp_raw_load4(p_131, p_3177));
        uint p_3198 = min((p_130 + 3344u), 2147483584u) >> 2u;
        float4 p_3208 = asfloat(uint4(heap_bab(p_131).Load((p_3198) << 2u), _801, heap_bab(p_131).Load((p_3198 + 2u) << 2u), heap_bab(p_131).Load((p_3198 + 3u) << 2u)));
        march_k[136] = asuint(p_3208.x); march_k[137] = asuint(p_3208.y); march_k[138] = asuint(p_3208.z); march_k[139] = asuint(p_3208.w);
        float p_3209 = p_3208.x;
        march_k[140] = asuint(p_3209);
        uint p_3215 = min((p_130 + 3360u), 2147483584u) >> 2u;
        float4 p_3228 = asfloat(larp_raw_load4(p_131, p_3215));
        float p_3229 = p_3228.x;
        march_k[141] = asuint(p_3229);
        float p_3230 = p_3228.y;
        march_k[142] = asuint(p_3230);
        float p_3231 = p_3228.z;
        march_k[143] = asuint(p_3231);
        float p_3232 = p_3228.w;
        march_k[144] = asuint(p_3232);
        uint p_3236 = min((p_130 + 3376u), 2147483584u) >> 2u;
        float4 p_3249 = asfloat(larp_raw_load4(p_131, p_3236));
        march_k[145] = asuint(p_3249.x); march_k[146] = asuint(p_3249.y); march_k[147] = asuint(p_3249.z); march_k[148] = asuint(p_3249.w);
        precise float p_3254 = p_3148.w - p_3151;
        march_k[149] = asuint(p_3254);
        precise float p_3260 = p_3190.y - p_3171;
        march_k[150] = asuint(p_3260);
        precise float p_3263 = p_3190.x - p_3170;
        march_k[151] = asuint(p_3263);
        precise float p_3276 = p_3190.z - p_3172;
        march_k[152] = asuint(p_3276);
        precise float p_3285 = p_3190.w - p_3173;
        march_k[153] = asuint(p_3285);
        precise float p_3286 = p_3249.w - p_3232;
        march_k[154] = asuint(p_3286);
        uint p_3345 = min((p_130 + 656u), 2147483584u) >> 2u;
        float3 p_3355 = asfloat(larp_raw_load3(p_131, p_3345));
        float p_3356 = p_3355.x;
        march_k[155] = asuint(p_3356);
        float p_3357 = p_3355.y;
        march_k[156] = asuint(p_3357);
        float p_3358 = p_3355.z;
        march_k[157] = asuint(p_3358);
        uint p_3362 = min((p_130 + 848u), 2147483584u) >> 2u;
        float3 p_3372 = asfloat(larp_raw_load3(p_131, p_3362));
        float p_3373 = p_3372.x;
        march_k[158] = asuint(p_3373);
        float p_3374 = p_3372.y;
        march_k[159] = asuint(p_3374);
        float p_3375 = p_3372.z;
        march_k[160] = asuint(p_3375);
        uint p_3379 = min((p_130 + 944u), 2147483584u) >> 2u;
        float3 p_3389 = asfloat(larp_raw_load3(p_131, p_3379));
        float p_3390 = p_3389.x;
        march_k[161] = asuint(p_3390);
        float p_3391 = p_3389.y;
        march_k[162] = asuint(p_3391);
        float p_3392 = p_3389.z;
        march_k[163] = asuint(p_3392);
        uint p_3396 = min((p_130 + 1952u), 2147483584u) >> 2u;
        float3 p_3406 = asfloat(larp_raw_load3(p_131, p_3396));
        precise float p_3482 = (-0.0f) - p_3406.x;
        march_k[164] = asuint(p_3482);
        precise float p_3489 = (-0.0f) - p_3406.y;
        march_k[165] = asuint(p_3489);
        precise float p_3495 = (-0.0f) - p_3406.z;
        march_k[166] = asuint(p_3495);
        uint p_3516 = 1756u + p_292;
        march_k[167] = p_3516;
        float4 p_3533 = asfloat(uint4(_801, _801, _801, heap_bab(p_131).Load(((min((p_130 + 1968u), 2147483584u) >> 2u) + 3u) << 2u)));
        float p_3534 = p_3533.w;
        march_k[168] = asuint(p_3534);
        uint p_3537 = min((p_130 + 2624u), 2147483584u) >> 2u;
        float2 p_3544 = asfloat(larp_raw_load2(p_131, p_3537));
        march_k[169] = asuint(p_3544.x); march_k[170] = asuint(p_3544.y);
        uint p_3558 = min((p_130 + 2032u), 2147483584u) >> 2u;
        float3 p_3568 = asfloat(larp_raw_load3(p_131, p_3558));
        march_k[171] = asuint(p_3568.x); march_k[172] = asuint(p_3568.y); march_k[173] = asuint(p_3568.z);
        float3 p_3580 = asfloat(uint3(_801, _801, heap_bab(p_131).Load(((min((p_130 + 2640u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_3581 = p_3580.z;
        march_k[174] = asuint(p_3581);
        uint p_3626 = min((p_130 + 528u), 2147483584u) >> 2u;
        float2 p_3633 = asfloat(larp_raw_load2(p_131, p_3626));
        march_k[175] = asuint(p_3633.x); march_k[176] = asuint(p_3633.y);
        uint p_3639 = min((p_130 + 544u), 2147483584u) >> 2u;
        float2 p_3646 = asfloat(larp_raw_load2(p_131, p_3639));
        march_k[177] = asuint(p_3646.x); march_k[178] = asuint(p_3646.y);
        uint p_3666 = 56u + p_211;
        march_k[179] = p_3666;
        precise float p_3674 = 1.0f - p_3646.y;
        march_k[180] = asuint(p_3674);
        precise float p_3676 = 1.0000000116860974230803549289703e-07f + asfloat(uint4(_801, _801, _801, heap_bab(p_131).Load(((min((p_130 + 2672u), 2147483584u) >> 2u) + 3u) << 2u))).w;
        precise float p_3678 = (-0.0f) - p_3633.y;
        march_k[181] = asuint(p_3678);
        precise float p_3680 = 1.0f / p_3676;
        march_k[182] = asuint(p_3680);
        uint p_3726 = min((p_130 + 624u), 2147483584u) >> 2u;
        float3 p_3736 = asfloat(larp_raw_load3(p_131, p_3726));
        march_k[183] = asuint(p_3736.x); march_k[184] = asuint(p_3736.y); march_k[185] = asuint(p_3736.z);
        uint p_3743 = min((p_130 + 720u), 2147483584u) >> 2u;
        float2 p_3750 = asfloat(larp_raw_load2(p_131, p_3743));
        float p_3751 = p_3750.x;
        march_k[186] = asuint(p_3751);
        float p_3752 = p_3750.y;
        march_k[187] = asuint(p_3752);
        uint p_3756 = min((p_130 + 816u), 2147483584u) >> 2u;
        float3 p_3766 = asfloat(larp_raw_load3(p_131, p_3756));
        float p_3767 = p_3766.x;
        march_k[188] = asuint(p_3767);
        float p_3768 = p_3766.y;
        march_k[189] = asuint(p_3768);
        float p_3769 = p_3766.z;
        march_k[190] = asuint(p_3769);
        uint p_3773 = min((p_130 + 912u), 2147483584u) >> 2u;
        float3 p_3783 = asfloat(larp_raw_load3(p_131, p_3773));
        march_k[191] = asuint(p_3783.x); march_k[192] = asuint(p_3783.y); march_k[193] = asuint(p_3783.z);
        uint p_3880 = min((p_130 + 496u), 2147483584u) >> 2u;
        float4 p_3893 = asfloat(larp_raw_load4(p_131, p_3880));
        march_k[194] = asuint(p_3893.x); march_k[195] = asuint(p_3893.y); march_k[196] = asuint(p_3893.z); march_k[197] = asuint(p_3893.w);
        float p_3898 = p_3893.w;
        march_k[198] = asuint(p_3898);
        uint p_3901 = min((p_130 + 512u), 2147483584u) >> 2u;
        float4 p_3914 = asfloat(larp_raw_load4(p_131, p_3901));
        float p_3915 = p_3914.x;
        march_k[199] = asuint(p_3915);
        float p_3916 = p_3914.y;
        march_k[200] = asuint(p_3916);
        float p_3917 = p_3914.z;
        march_k[201] = asuint(p_3917);
        float p_3918 = p_3914.w;
        march_k[202] = asuint(p_3918);
        uint p_3945 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 1856u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[203] = p_3945;
        uint p_4088 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[204] = p_4088;
        uint p_5032 = min((p_130 + 480u), 2147483584u) >> 2u;
        float4 p_5040 = asfloat(uint4(_801, _801, heap_bab(p_131).Load((p_5032 + 2u) << 2u), heap_bab(p_131).Load((p_5032 + 3u) << 2u)));
        float p_5041 = p_5040.z;
        march_k[205] = asuint(p_5041);
        float p_5042 = p_5040.w;
        march_k[206] = asuint(p_5042);
        bool p_5044 = p_5041 == 0.0f;
        march_k[207] = p_5044 ? 1u : 0u;
        uint p_5047 = asuint(p_3893.z) * 3u;
        uint p_5071 = ((uint((uint64_t(p_5047) | (uint64_t(uint(int(p_5047) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[208] = p_5071;
        uint p_5076 = p_5047 + 1u;
        precise float p_5077 = p_3898 + (-1.0f);
        march_k[209] = asuint(p_5077);
        bool p_5095 = p_5077 == 0.0f;
        march_k[210] = p_5095 ? 1u : 0u;
        uint p_5100 = ((uint((uint64_t(p_5076) | (uint64_t(uint(int(p_5076) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[211] = p_5100;
        uint p_5105 = p_5047 + 2u;
        bool p_5125 = p_3898 == 0.0f;
        march_k[212] = p_5125 ? 1u : 0u;
        uint p_5129 = ((uint((uint64_t(p_5105) | (uint64_t(uint(int(p_5105) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[213] = p_5129;
        uint p_5134 = p_5047 + 3u;
        uint p_5154 = ((uint((uint64_t(p_5134) | (uint64_t(uint(int(p_5134) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[214] = p_5154;
        uint p_5159 = p_5047 + 4u;
        uint p_5174 = p_5047 + 5u;
        uint p_5176 = ((uint((uint64_t(p_5159) | (uint64_t(uint(int(p_5159) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[215] = p_5176;
        uint p_5196 = ((uint((uint64_t(p_5174) | (uint64_t(uint(int(p_5174) >> int(31u))) << 32ull)) << 2ull) + 19812u) - 19796u) >> 2u;
        march_k[216] = p_5196;
        uint p_5216 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 1376u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[217] = p_5216;
        uint p_5299 = asuint(asfloat(table_lists.Load((min((((p_107 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_5301 = (p_5299 >> 31u) != 0u;
        uint p_5304 = p_5301 ? (p_5299 << 4u) : 0u;
        uint p_5305 = min((p_5301 ? HEAP_VIEW_SLOT : p_5299), NULL_SLOT);
        uint p_5310 = min((p_5304 + 528u), 2147483584u) >> 2u;
        float4 p_5323 = asfloat(larp_raw_load4(p_5305, p_5310));
        march_k[218] = asuint(p_5323.x); march_k[219] = asuint(p_5323.y); march_k[220] = asuint(p_5323.z); march_k[221] = asuint(p_5323.w);
        float p_5324 = p_5323.x;
        march_k[222] = asuint(p_5324);
        uint p_5330 = min((p_5304 + 544u), 2147483584u) >> 2u;
        float4 p_5343 = asfloat(larp_raw_load4(p_5305, p_5330));
        march_k[223] = asuint(p_5343.x); march_k[224] = asuint(p_5343.y); march_k[225] = asuint(p_5343.z); march_k[226] = asuint(p_5343.w);
        float p_5344 = p_5343.x;
        march_k[227] = asuint(p_5344);
        uint p_5351 = min((p_5304 + 560u), 2147483584u) >> 2u;
        float4 p_5364 = asfloat(larp_raw_load4(p_5305, p_5351));
        march_k[228] = asuint(p_5364.x); march_k[229] = asuint(p_5364.y); march_k[230] = asuint(p_5364.z); march_k[231] = asuint(p_5364.w);
        float p_5365 = p_5364.x;
        march_k[232] = asuint(p_5365);
        uint p_5467 = min((p_130 + 1088u), 2147483584u) >> 2u;
        float3 p_5475 = asfloat(uint3(_801, heap_bab(p_131).Load((p_5467 + 1u) << 2u), heap_bab(p_131).Load((p_5467 + 2u) << 2u)));
        march_k[233] = asuint(p_5475.x); march_k[234] = asuint(p_5475.y); march_k[235] = asuint(p_5475.z);
        uint p_5481 = min((p_130 + 2960u), 2147483584u) >> 2u;
        float4 p_5489 = asfloat(uint4(_801, _801, heap_bab(p_131).Load((p_5481 + 2u) << 2u), heap_bab(p_131).Load((p_5481 + 3u) << 2u)));
        march_k[236] = asuint(p_5489.x); march_k[237] = asuint(p_5489.y); march_k[238] = asuint(p_5489.z); march_k[239] = asuint(p_5489.w);
        bool p_5507 = asuint(asfloat(uint4(_801, _801, _801, heap_bab(p_5305).Load(((min((p_5304 + 48u), 2147483584u) >> 2u) + 3u) << 2u))).w) == 0u;
        march_k[240] = p_5507 ? 1u : 0u;
        uint p_5544 = asuint(asfloat(table_lists.Load((min(((p_107 >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_5546 = (p_5544 >> 31u) != 0u;
        uint p_5549 = min((p_5546 ? HEAP_VIEW_SLOT : p_5544), NULL_SLOT);
        uint p_5560 = p_5546 ? (p_5544 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_5544, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_5561 = 272u + p_5560;
        uint p_5570 = 276u + p_5560;
        uint p_5579 = 280u + p_5560;
        uint p_5598 = asuint(asfloat(uint2(_801, heap_bab(p_5305).Load(((min((p_5304 + 448u), 2147483584u) >> 2u) + 1u) << 2u))).y);
        march_k[241] = p_5598;
        float3 p_5607 = asfloat(uint3(_801, _801, heap_bab(p_5305).Load(((min((p_5304 + 368u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_5608 = p_5607.z;
        precise float p_5609 = (-0.0f) - asfloat(heap_bab(p_5549).Load((min(((p_5570 < p_5560) ? 276u : p_5570), 2147483584u) >> 2u) << 2u));
        march_k[242] = asuint(p_5609);
        bool p_5614 = p_5598 != 0u;
        march_k[243] = p_5614 ? 1u : 0u;
        precise float p_5615 = p_5608 + p_5608;
        precise float p_5616 = (-0.0f) - asfloat(heap_bab(p_5549).Load((min(((p_5561 < p_5560) ? 272u : p_5561), 2147483584u) >> 2u) << 2u));
        march_k[244] = asuint(p_5616);
        precise float p_5619 = 0.5f - p_5615;
        march_k[245] = asuint(p_5619);
        precise float p_5620 = (-0.0f) - asfloat(heap_bab(p_5549).Load((min(((p_5579 < p_5560) ? 280u : p_5579), 2147483584u) >> 2u) << 2u));
        march_k[246] = asuint(p_5620);
        uint p_5623 = min(p_5304, 2147483584u) >> 2u;
        float3 p_5633 = asfloat(larp_raw_load3(p_5305, p_5623));
        float p_5634 = p_5633.x;
        march_k[247] = asuint(p_5634);
        float p_5635 = p_5633.y;
        march_k[248] = asuint(p_5635);
        float p_5636 = p_5633.z;
        march_k[249] = asuint(p_5636);
        uint p_5639 = min((p_5304 + 16u), 2147483584u) >> 2u;
        float3 p_5649 = asfloat(larp_raw_load3(p_5305, p_5639));
        float p_5650 = p_5649.x;
        march_k[250] = asuint(p_5650);
        float p_5651 = p_5649.y;
        march_k[251] = asuint(p_5651);
        float p_5652 = p_5649.z;
        march_k[252] = asuint(p_5652);
        uint p_5655 = min((p_5304 + 32u), 2147483584u) >> 2u;
        float3 p_5665 = asfloat(larp_raw_load3(p_5305, p_5655));
        float p_5666 = p_5665.x;
        march_k[253] = asuint(p_5666);
        float p_5667 = p_5665.y;
        march_k[254] = asuint(p_5667);
        float p_5668 = p_5665.z;
        march_k[255] = asuint(p_5668);
        precise float p_5675 = p_1347 + (-2.0f);
        march_k[256] = asuint(p_5675);
        bool p_5684 = p_5634 == 0.0f;
        march_k[257] = p_5684 ? 1u : 0u;
        bool p_5688 = p_5635 == 0.0f;
        march_k[258] = p_5688 ? 1u : 0u;
        bool p_5692 = p_5636 == 0.0f;
        march_k[259] = p_5692 ? 1u : 0u;
        uint p_5702 = min((p_5304 + 144u), 2147483584u) >> 2u;
        float3 p_5712 = asfloat(larp_raw_load3(p_5305, p_5702));
        float p_5713 = p_5712.x;
        march_k[260] = asuint(p_5713);
        float p_5714 = p_5712.y;
        march_k[261] = asuint(p_5714);
        float p_5715 = p_5712.z;
        march_k[262] = asuint(p_5715);
        uint p_5718 = min((p_5304 + 160u), 2147483584u) >> 2u;
        float3 p_5728 = asfloat(larp_raw_load3(p_5305, p_5718));
        float p_5729 = p_5728.x;
        march_k[263] = asuint(p_5729);
        float p_5730 = p_5728.y;
        march_k[264] = asuint(p_5730);
        float p_5731 = p_5728.z;
        march_k[265] = asuint(p_5731);
        uint p_5734 = min((p_5304 + 176u), 2147483584u) >> 2u;
        float3 p_5744 = asfloat(larp_raw_load3(p_5305, p_5734));
        float p_5745 = p_5744.x;
        march_k[266] = asuint(p_5745);
        float p_5746 = p_5744.y;
        march_k[267] = asuint(p_5746);
        float p_5747 = p_5744.z;
        march_k[268] = asuint(p_5747);
        uint p_5750 = min((p_5304 + 192u), 2147483584u) >> 2u;
        float3 p_5760 = asfloat(larp_raw_load3(p_5305, p_5750));
        float p_5761 = p_5760.x;
        march_k[269] = asuint(p_5761);
        float p_5762 = p_5760.y;
        march_k[270] = asuint(p_5762);
        float p_5763 = p_5760.z;
        march_k[271] = asuint(p_5763);
        uint p_5767 = min((p_5304 + 208u), 2147483584u) >> 2u;
        float3 p_5777 = asfloat(larp_raw_load3(p_5305, p_5767));
        float p_5778 = p_5777.x;
        march_k[272] = asuint(p_5778);
        uint p_5779 = asuint(p_5778);
        march_k[273] = p_5779;
        float p_5780 = p_5777.y;
        march_k[274] = asuint(p_5780);
        uint p_5781 = asuint(p_5780);
        march_k[275] = p_5781;
        float p_5782 = p_5777.z;
        march_k[276] = asuint(p_5782);
        uint p_5783 = asuint(p_5782);
        march_k[277] = p_5783;
        uint p_5786 = min((p_5304 + 224u), 2147483584u) >> 2u;
        float3 p_5796 = asfloat(larp_raw_load3(p_5305, p_5786));
        float p_5797 = p_5796.x;
        march_k[278] = asuint(p_5797);
        float p_5798 = p_5796.y;
        march_k[279] = asuint(p_5798);
        float p_5799 = p_5796.z;
        march_k[280] = asuint(p_5799);
        uint p_5803 = min((p_5304 + 240u), 2147483584u) >> 2u;
        float3 p_5813 = asfloat(larp_raw_load3(p_5305, p_5803));
        float p_5814 = p_5813.x;
        march_k[281] = asuint(p_5814);
        float p_5815 = p_5813.y;
        march_k[282] = asuint(p_5815);
        float p_5816 = p_5813.z;
        march_k[283] = asuint(p_5816);
        uint p_5819 = min((p_5304 + 256u), 2147483584u) >> 2u;
        float3 p_5829 = asfloat(larp_raw_load3(p_5305, p_5819));
        float p_5830 = p_5829.x;
        march_k[284] = asuint(p_5830);
        float p_5831 = p_5829.y;
        march_k[285] = asuint(p_5831);
        float p_5832 = p_5829.z;
        march_k[286] = asuint(p_5832);
#ifdef LARP_GATHER_CASCADES
        uint p_5892 = 1324u + p_292;
        // The same read-only CBV supplies bit 0 of every cascade mask.
        march_k[287] = (heap_bab(p_281).Load((min(((p_5892 < p_292) ? 1324u : p_5892), 2147483584u) >> 2u) << 2u) == 1065353216u) ? 1u : 0u;
        uint p_6569 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[290] = p_6569;
#else
        uint p_5892 = 1324u + p_292;
        march_k[287] = p_5892;
        uint p_6166 = 1324u + p_292;
        march_k[288] = p_6166;
        uint p_6366 = 1324u + p_292;
        march_k[289] = p_6366;
        uint p_6569 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[290] = p_6569;
        uint p_6718 = 1324u + p_292;
        march_k[291] = p_6718;
#endif
        uint p_7064 = 1024u + p_761;
        float p_7072 = asfloat(heap_bab(p_750).Load((min(((p_7064 < p_761) ? 1024u : p_7064), 2147483584u) >> 2u) << 2u));
        march_k[292] = asuint(p_7072);
        uint p_7073 = 1028u + p_761;
        march_k[293] = p_7073;
        uint p_7090 = asuint(asfloat(table_lists.Load((min((((p_108 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_7092 = (p_7090 >> 31u) != 0u;
        uint p_7095 = min((p_7092 ? HEAP_VIEW_SLOT : p_7090), NULL_SLOT);
        uint p_7106 = p_7092 ? (p_7090 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_7090, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_7107 = 8u + p_7106;
        float p_7114 = asfloat(heap_bab(p_7095).Load((min(((p_7107 < p_7106) ? 8u : p_7107), 2147483584u) >> 2u) << 2u));
        march_k[294] = asuint(p_7114);
        uint p_7115 = 1996u + p_761;
        march_k[295] = p_7115;
        uint p_7124 = 2000u + p_761;
        march_k[296] = p_7124;
        uint p_7132 = 2004u + p_761;
        float p_7140 = asfloat(heap_bab(p_750).Load((min(((p_7132 < p_761) ? 2004u : p_7132), 2147483584u) >> 2u) << 2u));
        march_k[297] = asuint(p_7140);
        uint p_7193 = asuint(asfloat(table_lists.Load((min((((p_108 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_7195 = (p_7193 >> 31u) != 0u;
        uint p_7198 = min((p_7195 ? HEAP_VIEW_SLOT : p_7193), NULL_SLOT);
        uint p_7209 = p_7195 ? (p_7193 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_7193, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_7210 = 144u + p_7209;
        float p_7217 = asfloat(heap_bab(p_7198).Load((min(((p_7210 < p_7209) ? 144u : p_7210), 2147483584u) >> 2u) << 2u));
        march_k[298] = asuint(p_7217);
        uint p_7218 = 148u + p_7209;
        float p_7226 = asfloat(heap_bab(p_7198).Load((min(((p_7218 < p_7209) ? 148u : p_7218), 2147483584u) >> 2u) << 2u));
        march_k[299] = asuint(p_7226);
        uint p_7227 = 152u + p_7209;
        float p_7235 = asfloat(heap_bab(p_7198).Load((min(((p_7227 < p_7209) ? 152u : p_7227), 2147483584u) >> 2u) << 2u));
        march_k[300] = asuint(p_7235);
        uint p_7236 = 156u + p_7209;
        float p_7244 = asfloat(heap_bab(p_7198).Load((min(((p_7236 < p_7209) ? 156u : p_7236), 2147483584u) >> 2u) << 2u));
        march_k[301] = asuint(p_7244);
        uint p_7267 = min((p_130 + 1104u), 2147483584u) >> 2u;
        float4 p_7280 = asfloat(larp_raw_load4(p_131, p_7267));
        float p_7281 = p_7280.x;
        march_k[302] = asuint(p_7281);
        float p_7282 = p_7280.y;
        march_k[303] = asuint(p_7282);
        float p_7283 = p_7280.z;
        march_k[304] = asuint(p_7283);
        float4 p_7292 = asfloat(uint4(_801, _801, _801, heap_bab(p_131).Load(((min((p_130 + 2144u), 2147483584u) >> 2u) + 3u) << 2u)));
        float p_7293 = p_7292.w;
        march_k[305] = asuint(p_7293);
        uint p_7301 = asuint(asfloat(table_lists.Load((min(((p_107 >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
        bool p_7303 = (p_7301 >> 31u) != 0u;
        uint p_7306 = min((p_7303 ? HEAP_VIEW_SLOT : p_7301), NULL_SLOT);
        uint p_7317 = p_7303 ? (p_7301 << 4u) : asuint(asfloat(view_shifts.Load((min((min(p_7301, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
        uint p_7318 = 328u + p_7317;
        uint p_7327 = 332u + p_7317;
        uint p_7336 = 336u + p_7317;
        precise float p_7345 = asfloat(heap_bab(p_7306).Load((min(((p_7327 < p_7317) ? 332u : p_7327), 2147483584u) >> 2u) << 2u)) + (-1.0f);
        march_k[306] = asuint(p_7345);
        precise float p_7346 = asfloat(heap_bab(p_7306).Load((min(((p_7336 < p_7317) ? 336u : p_7336), 2147483584u) >> 2u) << 2u)) + (-1.0f);
        march_k[307] = asuint(p_7346);
        bool p_7369 = p_7114 == 0.0f;
        march_k[308] = p_7369 ? 1u : 0u;
        precise float p_7394 = asfloat(heap_bab(p_7306).Load((min(((p_7318 < p_7317) ? 328u : p_7318), 2147483584u) >> 2u) << 2u)) + (-1.0f);
        march_k[309] = asuint(p_7394);
        uint p_7418 = 240u + p_7209;
        float p_7425 = asfloat(heap_bab(p_7198).Load((min(((p_7418 < p_7209) ? 240u : p_7418), 2147483584u) >> 2u) << 2u));
        march_k[310] = asuint(p_7425);
        bool p_7474 = p_7244 == 0.0f;
        march_k[311] = p_7474 ? 1u : 0u;
        float p_7491 = asfloat(heap_bab(p_7095).Load((min(p_7106, 2147483584u) >> 2u) << 2u));
        march_k[312] = asuint(p_7491);
        uint p_7492 = 1012u + p_761;
        precise float p_7503 = 1.0f / float(asuint(asfloat(heap_bab(p_750).Load((min(((p_7492 < p_761) ? 1012u : p_7492), 2147483584u) >> 2u) << 2u))));
        march_k[313] = asuint(p_7503);
        precise float p_7560 = (-0.0f) - p_7491;
        march_k[314] = asuint(p_7560);
        bool p_7563 = p_7491 == 0.0f;
        march_k[315] = p_7563 ? 1u : 0u;
        float3 p_7608 = asfloat(uint3(_801, _801, heap_bab(p_131).Load(((min((p_130 + 2576u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_7609 = p_7608.z;
        march_k[316] = asuint(p_7609);
        bool p_7633 = p_2137 == 0.0f;
        march_k[317] = p_7633 ? 1u : 0u;
        float p_7650 = asfloat(heap_bab(p_131).Load((min((p_130 + 1008u), 2147483584u) >> 2u) << 2u));
        march_k[318] = asuint(p_7650);
        uint p_7711 = min((p_130 + 2368u), 2147483584u) >> 2u;
        float4 p_7719 = asfloat(uint4(_801, _801, heap_bab(p_131).Load((p_7711 + 2u) << 2u), heap_bab(p_131).Load((p_7711 + 3u) << 2u)));
        march_k[319] = asuint(p_7719.x); march_k[320] = asuint(p_7719.y); march_k[321] = asuint(p_7719.z); march_k[322] = asuint(p_7719.w);
        bool p_7844 = p_7425 == 0.0f;
        march_k[323] = p_7844 ? 1u : 0u;
        uint p_8002 = min((p_130 + 1184u), 2147483584u) >> 2u;
        float3 p_8012 = asfloat(larp_raw_load3(p_131, p_8002));
        float p_8013 = p_8012.x;
        march_k[324] = asuint(p_8013);
        float p_8014 = p_8012.y;
        march_k[325] = asuint(p_8014);
        float p_8015 = p_8012.z;
        march_k[326] = asuint(p_8015);
        float p_8022 = asfloat(heap_bab(p_131).Load((min((p_130 + 3072u), 2147483584u) >> 2u) << 2u));
        march_k[327] = asuint(p_8022);
        float p_8029 = asfloat(heap_bab(p_131).Load((min((p_130 + 3184u), 2147483584u) >> 2u) << 2u));
        march_k[328] = asuint(p_8029);
        float p_8036 = asfloat(heap_bab(p_131).Load((min((p_130 + 3296u), 2147483584u) >> 2u) << 2u));
        march_k[329] = asuint(p_8036);
        float p_8043 = asfloat(heap_bab(p_131).Load((min((p_130 + 3408u), 2147483584u) >> 2u) << 2u));
        march_k[330] = asuint(p_8043);
        float p_8096 = asfloat(heap_bab(p_131).Load((min((p_130 + 1008u), 2147483584u) >> 2u) << 2u));
        march_k[331] = asuint(p_8096);
        uint p_8129 = min((p_130 + 1968u), 2147483584u) >> 2u;
        float3 p_8139 = asfloat(larp_raw_load3(p_131, p_8129));
        march_k[332] = asuint(p_8139.x); march_k[333] = asuint(p_8139.y); march_k[334] = asuint(p_8139.z);
        float p_8143 = p_166.x;
        march_k[335] = asuint(p_8143);
        float p_8144 = p_166.y;
        march_k[336] = asuint(p_8144);
        uint p_8147 = min((p_130 + 1984u), 2147483584u) >> 2u;
        float3 p_8157 = asfloat(larp_raw_load3(p_131, p_8147));
        march_k[337] = asuint(p_8157.x); march_k[338] = asuint(p_8157.y); march_k[339] = asuint(p_8157.z);
        uint p_8176 = min(asuint(asfloat(table_lists.Load((min((((p_108 + 768u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        march_k[340] = p_8176;
        uint p_8218 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8231 = asfloat(larp_raw_load4(p_131, p_8218));
        march_k[341] = asuint(p_8231.x); march_k[342] = asuint(p_8231.y); march_k[343] = asuint(p_8231.z); march_k[344] = asuint(p_8231.w);
        float p_8234 = p_8231.z;
        march_k[345] = asuint(p_8234);
        uint p_8238 = min((p_130 + 2976u), 2147483584u) >> 2u;
        float4 p_8248 = asfloat(uint4(heap_bab(p_131).Load((p_8238) << 2u), heap_bab(p_131).Load((p_8238 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8238 + 3u) << 2u)));
        float p_8249 = p_8248.x;
        march_k[346] = asuint(p_8249);
        float p_8250 = p_8248.y;
        march_k[347] = asuint(p_8250);
        float p_8251 = p_8248.w;
        march_k[348] = asuint(p_8251);
        uint p_8254 = min((p_130 + 2992u), 2147483584u) >> 2u;
        float4 p_8264 = asfloat(uint4(heap_bab(p_131).Load((p_8254) << 2u), heap_bab(p_131).Load((p_8254 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8254 + 3u) << 2u)));
        uint p_8270 = min((p_130 + 3008u), 2147483584u) >> 2u;
        float4 p_8280 = asfloat(uint4(heap_bab(p_131).Load((p_8270) << 2u), _801, heap_bab(p_131).Load((p_8270 + 2u) << 2u), heap_bab(p_131).Load((p_8270 + 3u) << 2u)));
        march_k[349] = asuint(p_8280.x); march_k[350] = asuint(p_8280.y); march_k[351] = asuint(p_8280.z); march_k[352] = asuint(p_8280.w);
        float p_8281 = p_8280.x;
        march_k[353] = asuint(p_8281);
        uint p_8286 = min((p_130 + 3024u), 2147483584u) >> 2u;
        float4 p_8296 = asfloat(uint4(heap_bab(p_131).Load((p_8286) << 2u), heap_bab(p_131).Load((p_8286 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8286 + 3u) << 2u)));
        float p_8297 = p_8296.x;
        march_k[354] = asuint(p_8297);
        float p_8298 = p_8296.y;
        march_k[355] = asuint(p_8298);
        float p_8299 = p_8296.w;
        march_k[356] = asuint(p_8299);
        uint p_8302 = min((p_130 + 3040u), 2147483584u) >> 2u;
        float4 p_8312 = asfloat(uint4(heap_bab(p_131).Load((p_8302) << 2u), heap_bab(p_131).Load((p_8302 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8302 + 3u) << 2u)));
        march_k[357] = asuint(p_8312.x); march_k[358] = asuint(p_8312.y); march_k[359] = asuint(p_8312.z); march_k[360] = asuint(p_8312.w);
        precise float p_8316 = p_8264.y - p_8250;
        march_k[361] = asuint(p_8316);
        precise float p_8318 = p_8312.w - p_8299;
        march_k[362] = asuint(p_8318);
        precise float p_8320 = p_8264.x - p_8249;
        march_k[363] = asuint(p_8320);
        precise float p_8322 = p_8264.w - p_8251;
        march_k[364] = asuint(p_8322);
        precise float p_8363 = p_8231.w - p_8234;
        march_k[365] = asuint(p_8363);
        uint p_8404 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8417 = asfloat(larp_raw_load4(p_131, p_8404));
        march_k[366] = asuint(p_8417.x); march_k[367] = asuint(p_8417.y); march_k[368] = asuint(p_8417.z); march_k[369] = asuint(p_8417.w);
        float p_8420 = p_8417.z;
        march_k[370] = asuint(p_8420);
        uint p_8424 = min((p_130 + 3088u), 2147483584u) >> 2u;
        float4 p_8434 = asfloat(uint4(heap_bab(p_131).Load((p_8424) << 2u), heap_bab(p_131).Load((p_8424 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8424 + 3u) << 2u)));
        float p_8435 = p_8434.x;
        march_k[371] = asuint(p_8435);
        float p_8436 = p_8434.y;
        march_k[372] = asuint(p_8436);
        float p_8437 = p_8434.w;
        march_k[373] = asuint(p_8437);
        uint p_8440 = min((p_130 + 3104u), 2147483584u) >> 2u;
        float4 p_8450 = asfloat(uint4(heap_bab(p_131).Load((p_8440) << 2u), heap_bab(p_131).Load((p_8440 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8440 + 3u) << 2u)));
        uint p_8456 = min((p_130 + 3120u), 2147483584u) >> 2u;
        float4 p_8466 = asfloat(uint4(heap_bab(p_131).Load((p_8456) << 2u), _801, heap_bab(p_131).Load((p_8456 + 2u) << 2u), heap_bab(p_131).Load((p_8456 + 3u) << 2u)));
        march_k[374] = asuint(p_8466.x); march_k[375] = asuint(p_8466.y); march_k[376] = asuint(p_8466.z); march_k[377] = asuint(p_8466.w);
        float p_8467 = p_8466.x;
        march_k[378] = asuint(p_8467);
        uint p_8472 = min((p_130 + 3136u), 2147483584u) >> 2u;
        float4 p_8482 = asfloat(uint4(heap_bab(p_131).Load((p_8472) << 2u), heap_bab(p_131).Load((p_8472 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8472 + 3u) << 2u)));
        float p_8483 = p_8482.x;
        march_k[379] = asuint(p_8483);
        float p_8484 = p_8482.y;
        march_k[380] = asuint(p_8484);
        float p_8485 = p_8482.w;
        march_k[381] = asuint(p_8485);
        uint p_8488 = min((p_130 + 3152u), 2147483584u) >> 2u;
        float4 p_8498 = asfloat(uint4(heap_bab(p_131).Load((p_8488) << 2u), heap_bab(p_131).Load((p_8488 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8488 + 3u) << 2u)));
        march_k[382] = asuint(p_8498.x); march_k[383] = asuint(p_8498.y); march_k[384] = asuint(p_8498.z); march_k[385] = asuint(p_8498.w);
        precise float p_8502 = p_8450.y - p_8436;
        march_k[386] = asuint(p_8502);
        precise float p_8504 = p_8498.w - p_8485;
        march_k[387] = asuint(p_8504);
        precise float p_8506 = p_8450.x - p_8435;
        march_k[388] = asuint(p_8506);
        precise float p_8508 = p_8450.w - p_8437;
        march_k[389] = asuint(p_8508);
        precise float p_8549 = p_8417.w - p_8420;
        march_k[390] = asuint(p_8549);
        uint p_8594 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8607 = asfloat(larp_raw_load4(p_131, p_8594));
        march_k[391] = asuint(p_8607.x); march_k[392] = asuint(p_8607.y); march_k[393] = asuint(p_8607.z); march_k[394] = asuint(p_8607.w);
        float p_8610 = p_8607.z;
        march_k[395] = asuint(p_8610);
        uint p_8614 = min((p_130 + 3200u), 2147483584u) >> 2u;
        float4 p_8624 = asfloat(uint4(heap_bab(p_131).Load((p_8614) << 2u), heap_bab(p_131).Load((p_8614 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8614 + 3u) << 2u)));
        float p_8625 = p_8624.x;
        march_k[396] = asuint(p_8625);
        float p_8626 = p_8624.y;
        march_k[397] = asuint(p_8626);
        float p_8627 = p_8624.w;
        march_k[398] = asuint(p_8627);
        uint p_8630 = min((p_130 + 3216u), 2147483584u) >> 2u;
        float4 p_8640 = asfloat(uint4(heap_bab(p_131).Load((p_8630) << 2u), heap_bab(p_131).Load((p_8630 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8630 + 3u) << 2u)));
        uint p_8646 = min((p_130 + 3232u), 2147483584u) >> 2u;
        float4 p_8656 = asfloat(uint4(heap_bab(p_131).Load((p_8646) << 2u), _801, heap_bab(p_131).Load((p_8646 + 2u) << 2u), heap_bab(p_131).Load((p_8646 + 3u) << 2u)));
        march_k[399] = asuint(p_8656.x); march_k[400] = asuint(p_8656.y); march_k[401] = asuint(p_8656.z); march_k[402] = asuint(p_8656.w);
        float p_8657 = p_8656.x;
        march_k[403] = asuint(p_8657);
        uint p_8662 = min((p_130 + 3248u), 2147483584u) >> 2u;
        float4 p_8672 = asfloat(uint4(heap_bab(p_131).Load((p_8662) << 2u), heap_bab(p_131).Load((p_8662 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8662 + 3u) << 2u)));
        float p_8673 = p_8672.x;
        march_k[404] = asuint(p_8673);
        float p_8674 = p_8672.y;
        march_k[405] = asuint(p_8674);
        float p_8675 = p_8672.w;
        march_k[406] = asuint(p_8675);
        uint p_8678 = min((p_130 + 3264u), 2147483584u) >> 2u;
        float4 p_8688 = asfloat(uint4(heap_bab(p_131).Load((p_8678) << 2u), heap_bab(p_131).Load((p_8678 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8678 + 3u) << 2u)));
        march_k[407] = asuint(p_8688.x); march_k[408] = asuint(p_8688.y); march_k[409] = asuint(p_8688.z); march_k[410] = asuint(p_8688.w);
        precise float p_8692 = p_8640.y - p_8626;
        march_k[411] = asuint(p_8692);
        precise float p_8694 = p_8688.w - p_8675;
        march_k[412] = asuint(p_8694);
        precise float p_8696 = p_8640.x - p_8625;
        march_k[413] = asuint(p_8696);
        precise float p_8698 = p_8640.w - p_8627;
        march_k[414] = asuint(p_8698);
        precise float p_8739 = p_8607.w - p_8610;
        march_k[415] = asuint(p_8739);
        uint p_8784 = min((p_130 + 2384u), 2147483584u) >> 2u;
        float4 p_8797 = asfloat(larp_raw_load4(p_131, p_8784));
        march_k[416] = asuint(p_8797.x); march_k[417] = asuint(p_8797.y); march_k[418] = asuint(p_8797.z); march_k[419] = asuint(p_8797.w);
        float p_8800 = p_8797.z;
        march_k[420] = asuint(p_8800);
        uint p_8804 = min((p_130 + 3312u), 2147483584u) >> 2u;
        float4 p_8814 = asfloat(uint4(heap_bab(p_131).Load((p_8804) << 2u), heap_bab(p_131).Load((p_8804 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8804 + 3u) << 2u)));
        float p_8815 = p_8814.x;
        march_k[421] = asuint(p_8815);
        float p_8816 = p_8814.y;
        march_k[422] = asuint(p_8816);
        float p_8817 = p_8814.w;
        march_k[423] = asuint(p_8817);
        uint p_8820 = min((p_130 + 3328u), 2147483584u) >> 2u;
        float4 p_8830 = asfloat(uint4(heap_bab(p_131).Load((p_8820) << 2u), heap_bab(p_131).Load((p_8820 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8820 + 3u) << 2u)));
        uint p_8836 = min((p_130 + 3344u), 2147483584u) >> 2u;
        float4 p_8846 = asfloat(uint4(heap_bab(p_131).Load((p_8836) << 2u), _801, heap_bab(p_131).Load((p_8836 + 2u) << 2u), heap_bab(p_131).Load((p_8836 + 3u) << 2u)));
        march_k[424] = asuint(p_8846.x); march_k[425] = asuint(p_8846.y); march_k[426] = asuint(p_8846.z); march_k[427] = asuint(p_8846.w);
        float p_8847 = p_8846.x;
        march_k[428] = asuint(p_8847);
        uint p_8852 = min((p_130 + 3360u), 2147483584u) >> 2u;
        float4 p_8862 = asfloat(uint4(heap_bab(p_131).Load((p_8852) << 2u), heap_bab(p_131).Load((p_8852 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8852 + 3u) << 2u)));
        float p_8863 = p_8862.x;
        march_k[429] = asuint(p_8863);
        float p_8864 = p_8862.y;
        march_k[430] = asuint(p_8864);
        float p_8865 = p_8862.w;
        march_k[431] = asuint(p_8865);
        uint p_8868 = min((p_130 + 3376u), 2147483584u) >> 2u;
        float4 p_8878 = asfloat(uint4(heap_bab(p_131).Load((p_8868) << 2u), heap_bab(p_131).Load((p_8868 + 1u) << 2u), _801, heap_bab(p_131).Load((p_8868 + 3u) << 2u)));
        march_k[432] = asuint(p_8878.x); march_k[433] = asuint(p_8878.y); march_k[434] = asuint(p_8878.z); march_k[435] = asuint(p_8878.w);
        precise float p_8882 = p_8797.w - p_8800;
        march_k[436] = asuint(p_8882);
        precise float p_8883 = p_8830.y - p_8816;
        march_k[437] = asuint(p_8883);
        precise float p_8885 = p_8878.w - p_8865;
        march_k[438] = asuint(p_8885);
        precise float p_8887 = p_8830.x - p_8815;
        march_k[439] = asuint(p_8887);
        precise float p_8889 = p_8830.w - p_8817;
        march_k[440] = asuint(p_8889);
        uint p_8975 = min((p_130 + 944u), 2147483584u) >> 2u;
        float3 p_8985 = asfloat(larp_raw_load3(p_131, p_8975));
        float p_8986 = p_8985.x;
        march_k[441] = asuint(p_8986);
        float p_8987 = p_8985.y;
        march_k[442] = asuint(p_8987);
        float p_8988 = p_8985.z;
        march_k[443] = asuint(p_8988);
        uint p_9137 = min((p_130 + 2080u), 2147483584u) >> 2u;
        float3 p_9147 = asfloat(larp_raw_load3(p_131, p_9137));
        march_k[444] = asuint(p_9147.x); march_k[445] = asuint(p_9147.y); march_k[446] = asuint(p_9147.z);
        uint p_9154 = min((p_130 + 2096u), 2147483584u) >> 2u;
        float3 p_9164 = asfloat(larp_raw_load3(p_131, p_9154));
        march_k[447] = asuint(p_9164.x); march_k[448] = asuint(p_9164.y); march_k[449] = asuint(p_9164.z);
        float p_9192 = abs(p_7280.w);
        march_k[450] = asuint(p_9192);
        uint p_9294 = min((p_130 + 2176u), 2147483584u) >> 2u;
        float3 p_9304 = asfloat(larp_raw_load3(p_131, p_9294));
        march_k[451] = asuint(p_9304.x); march_k[452] = asuint(p_9304.y); march_k[453] = asuint(p_9304.z);
        uint p_9321 = min((p_130 + 2224u), 2147483584u) >> 2u;
        float4 p_9334 = asfloat(larp_raw_load4(p_131, p_9321));
        march_k[454] = asuint(p_9334.x); march_k[455] = asuint(p_9334.y); march_k[456] = asuint(p_9334.z); march_k[457] = asuint(p_9334.w);
        uint p_9342 = min((p_130 + 2240u), 2147483584u) >> 2u;
        float4 p_9355 = asfloat(larp_raw_load4(p_131, p_9342));
        march_k[458] = asuint(p_9355.x); march_k[459] = asuint(p_9355.y); march_k[460] = asuint(p_9355.z); march_k[461] = asuint(p_9355.w);
        float p_9358 = p_9355.z;
        march_k[462] = asuint(p_9358);
        precise float p_9360 = 1.0f / asfloat(uint3(_801, _801, heap_bab(p_131).Load(((min((p_130 + 2208u), 2147483584u) >> 2u) + 2u) << 2u))).z;
        march_k[463] = asuint(p_9360);
        uint p_9366 = min((p_130 + 2256u), 2147483584u) >> 2u;
        float4 p_9379 = asfloat(larp_raw_load4(p_131, p_9366));
        march_k[464] = asuint(p_9379.x); march_k[465] = asuint(p_9379.y); march_k[466] = asuint(p_9379.z); march_k[467] = asuint(p_9379.w);
        float p_9382 = p_9379.z;
        march_k[468] = asuint(p_9382);
        float p_9383 = p_9379.w;
        uint p_9420 = min((p_130 + 2192u), 2147483584u) >> 2u;
        float4 p_9431 = asfloat(uint4(_801, heap_bab(p_131).Load((p_9420 + 1u) << 2u), heap_bab(p_131).Load((p_9420 + 2u) << 2u), heap_bab(p_131).Load((p_9420 + 3u) << 2u)));
        march_k[469] = asuint(p_9431.x); march_k[470] = asuint(p_9431.y); march_k[471] = asuint(p_9431.z); march_k[472] = asuint(p_9431.w);
        float p_9434 = p_9431.w;
        march_k[473] = asuint(p_9434);
        uint p_9439 = min((p_130 + 2880u), 2147483584u) >> 2u;
        float4 p_9450 = asfloat(uint4(_801, heap_bab(p_131).Load((p_9439 + 1u) << 2u), heap_bab(p_131).Load((p_9439 + 2u) << 2u), heap_bab(p_131).Load((p_9439 + 3u) << 2u)));
        march_k[474] = asuint(p_9450.x); march_k[475] = asuint(p_9450.y); march_k[476] = asuint(p_9450.z); march_k[477] = asuint(p_9450.w);
        precise float p_9456 = p_9355.w - p_9358;
        march_k[478] = asuint(p_9456);
        precise float p_9502 = 1.0f - p_9383;
        precise float p_9506 = 1.0f / p_9502;
        march_k[479] = asuint(p_9506);
        precise float p_9507 = (-0.0f) - p_9383;
        march_k[480] = asuint(p_9507);
        uint p_9575 = 1224u + p_292;
        float p_9583 = asfloat(heap_bab(p_281).Load((min(((p_9575 < p_292) ? 1224u : p_9575), 2147483584u) >> 2u) << 2u));
        march_k[481] = asuint(p_9583);
        bool p_9648 = (asuint(p_9583) & 2147483647u) > 2139095040u;
        march_k[482] = p_9648 ? 1u : 0u;
        precise float p_9896 = 1.0f / p_1227;
        march_k[483] = asuint(p_9896);
        precise float p_9986 = p_1364 + (-1.0f);
        march_k[484] = asuint(p_9986);
        uint p_9990 = min((p_130 + 2464u), 2147483584u) >> 2u;
        float4 p_10003 = asfloat(larp_raw_load4(p_131, p_9990));
        march_k[485] = asuint(p_10003.x); march_k[486] = asuint(p_10003.y); march_k[487] = asuint(p_10003.z); march_k[488] = asuint(p_10003.w);
        float p_10004 = p_10003.x;
        march_k[489] = asuint(p_10004);
        float p_10005 = p_10003.y;
        march_k[490] = asuint(p_10005);
        float p_10007 = p_10003.w;
        march_k[491] = asuint(p_10007);
        uint p_10011 = min((p_130 + 2480u), 2147483584u) >> 2u;
        float4 p_10024 = asfloat(larp_raw_load4(p_131, p_10011));
        float p_10031 = p_10024.w;
        march_k[492] = asuint(p_10031);
        float3 p_10040 = asfloat(uint3(_801, _801, heap_bab(p_131).Load(((min((p_130 + 2496u), 2147483584u) >> 2u) + 2u) << 2u)));
        float p_10041 = p_10040.z;
        march_k[493] = asuint(p_10041);
        float p_10050 = float(asuint(p_10024.y));
        march_k[494] = asuint(p_10050);
        float p_10051 = float(asuint(p_10024.x));
        march_k[495] = asuint(p_10051);
        float p_10052 = float(asuint(p_10024.z));
        march_k[496] = asuint(p_10052);
        precise float p_10054 = (-1.0f) + p_10050;
        march_k[497] = asuint(p_10054);
        precise float p_10060 = (-1.0f) + p_10051;
        march_k[498] = asuint(p_10060);
        precise float p_10066 = (-1.0f) + p_10052;
        march_k[499] = asuint(p_10066);
        precise float p_10083 = p_1363 + (-1.0f);
        march_k[500] = asuint(p_10083);
        precise float p_10187 = (-0.0f) - asfloat(heap_bab(p_131).Load((min((p_130 + 2512u), 2147483584u) >> 2u) << 2u));
        march_k[501] = asuint(p_10187);
        uint p_10235 = 576u + p_761;
        uint p_10244 = 592u + p_761;
        float p_10252 = asfloat(heap_bab(p_750).Load((min(((p_10244 < p_761) ? 592u : p_10244), 2147483584u) >> 2u) << 2u));
        uint p_10253 = 596u + p_761;
        float p_10261 = asfloat(heap_bab(p_750).Load((min(((p_10253 < p_761) ? 596u : p_10253), 2147483584u) >> 2u) << 2u));
        march_k[502] = asuint(p_10261);
        precise float p_10262 = 1.0f / asfloat(heap_bab(p_750).Load((min(((p_10235 < p_761) ? 576u : p_10235), 2147483584u) >> 2u) << 2u));
        march_k[503] = asuint(p_10262);
        precise float p_10263 = 68.0f * p_10252;
        float p_10266 = (p_10252 == 0.0f) ? 0.0f : p_10263;
        march_k[504] = asuint(p_10266);
        bool p_10270 = p_10262 == 0.0f;
        march_k[505] = p_10270 ? 1u : 0u;
        bool p_10283 = p_10266 == 0.0f;
        march_k[506] = p_10283 ? 1u : 0u;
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
    uint _370 = asuint(asfloat(heap_bab(_281).Load((min(((_293 < _292) ? 900u : _293), 2147483584u) >> 2u) << 2u))) + 4294967295u;
    uint _373 = asuint(asfloat(heap_bab(_281).Load((min(((_303 < _292) ? 904u : _303), 2147483584u) >> 2u) << 2u))) + 4294967295u;
    uint _392 = WaveReadLaneFirst(asuint(heap_buf(min(asuint(asfloat(table_lists.Load((min((((_107 + 32u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(min((((asuint(_179.x) * asuint(_179.y)) * 19u) + (gl_WorkGroupID.x + _91.w)), 134217727u)).x));
    uint _400 = (((_392 >> 8u) & 255u) << 2u) + ((_101 / 8u) % 4u);
    uint _401 = ((_392 << 3u) & 2040u) + (_101 % 8u);
    uint _402 = _400 << 1u;
    uint _413 = min(asuint(asfloat(table_lists.Load((min((((_107 + 160u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
    float4 _417 = heap_tex2d(_413).Load(int3(uint2(_401, _400), 0u));
    float _420 = _417.y;
    uint _421 = asuint(_420);
    uint _422 = _401 << 1u;
    uint _436 = uint((2863311531ull * uint64_t(_401)) >> 32ull) >> 1u;
    uint _437 = uint((2863311531ull * uint64_t(_400)) >> 32ull) >> 1u;
    uint _439 = (_436 << 1u) + _436;
    uint _441 = (_437 << 1u) + _437;
    uint _442 = 1u + _439;
    float4 _443 = heap_tex2d(_413).Load(int3(uint2(_439, _441), 0u));
    float _445 = _443.y;
    uint _447 = 2u + _439;
    uint _448 = 1u + _441;
    uint _449 = 2u + _441;
    float4 _450 = heap_tex2d(_413).Load(int3(uint2(_442, _441), 0u));
    float _452 = _450.y;
    uint _453 = asuint(_452);
    float4 _454 = heap_tex2d(_413).Load(int3(uint2(_447, _441), 0u));
    float _456 = _454.y;
    uint _457 = asuint(_456);
    float4 _458 = heap_tex2d(_413).Load(int3(uint2(_439, _448), 0u));
    float _460 = _458.y;
    uint _461 = asuint(_460);
    float4 _462 = heap_tex2d(_413).Load(int3(uint2(_442, _448), 0u));
    float _464 = _462.y;
    uint _465 = asuint(_464);
    uint _466 = uint(_417.x);
    bool _468 = 2u == _466;
    bool _469 = 3u == _466;
    uint _473 = (_469 || _468) ? (1u | _402) : _402;
    float4 _474 = heap_tex2d(_413).Load(int3(uint2(_439, _449), 0u));
    float _476 = _474.y;
    uint _477 = asuint(_476);
    float4 _478 = heap_tex2d(_413).Load(int3(uint2(_447, _448), 0u));
    float _480 = _478.y;
    uint _481 = asuint(_480);
    float4 _482 = heap_tex2d(_413).Load(int3(uint2(_442, _449), 0u));
    float _484 = _482.y;
    uint _485 = asuint(_484);
    uint _486 = _469 ? _422 : ((_468 || (1u == _466)) ? (1u | _422) : _422);
    float4 _488 = heap_tex2d(_413).Load(int3(uint2(_447, _449), 0u));
    float _490 = _488.y;
    uint _491 = asuint(_490);
    float _497 = ((asuint(_445) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _445);
    uint _498 = asuint(_497);
    precise float _500 = 0.5f + float(_473);
    float _508 = (((_498 | _453) & 2147483647u) == 0u) ? asfloat(_498 & _453) : max(_497, _452);
    uint _510 = asuint(_508);
    float _516 = (((_510 | _457) & 2147483647u) == 0u) ? asfloat(_510 & _457) : max(_508, _456);
    uint _517 = asuint(_516);
    precise float _518 = 0.5f + float(_486);
    precise float _519 = _147.y * _500;
    float _526 = (((_517 | _461) & 2147483647u) == 0u) ? asfloat(_517 & _461) : max(_516, _460);
    uint _528 = asuint(_526);
    float _534 = (((_528 | _465) & 2147483647u) == 0u) ? asfloat(_528 & _465) : max(_526, _464);
    uint _535 = asuint(_534);
    precise float _536 = _147.x * _518;
    precise float _537 = asfloat(heap_bab(_198).Load((min(((_258 < _211) ? 72u : _258), 2147483584u) >> 2u) << 2u)) * _519;
    precise float _538 = asfloat(heap_bab(_198).Load((min(((_249 < _211) ? 68u : _249), 2147483584u) >> 2u) << 2u)) * _536;
    uint _539 = uint(_537);
    float _540 = mad(_536, 2.0f, -1.0f);
    uint _543 = uint(_538);
    uint _544 = _539 >> 4u;
    float _574 = (((_535 | _481) & 2147483647u) == 0u) ? asfloat(_535 & _481) : max(_534, _480);
    uint _576 = asuint(_574);
    float _582 = (((_576 | _477) & 2147483647u) == 0u) ? asfloat(_576 & _477) : max(_574, _476);
    uint _583 = asuint(_582);
    float _584 = mad(_519, -2.0f, 1.0f);
    float _593 = (((_583 | _485) & 2147483647u) == 0u) ? asfloat(_583 & _485) : max(_582, _484);
    uint _595 = asuint(_593);
    bool _607 = _420 == ((((_595 | _491) & 2147483647u) == 0u) ? asfloat(_595 & _491) : max(_593, _490));
    float _608 = mad(asfloat(heap_bab(_198).Load((min(((_313 < _211) ? 16u : _313), 2147483584u) >> 2u) << 2u)), _540, mad(_584, asfloat(heap_bab(_198).Load((min(((_322 < _211) ? 20u : _322), 2147483584u) >> 2u) << 2u)), asfloat(heap_bab(_198).Load((min(((_331 < _211) ? 24u : _331), 2147483584u) >> 2u) << 2u))));
    float _609 = mad(asfloat(heap_bab(_198).Load((min(((_340 < _211) ? 28u : _340), 2147483584u) >> 2u) << 2u)), _540, mad(_584, asfloat(heap_bab(_198).Load((min(((_349 < _211) ? 32u : _349), 2147483584u) >> 2u) << 2u)), asfloat(heap_bab(_198).Load((min(((_358 < _211) ? 36u : _358), 2147483584u) >> 2u) << 2u))));
    float _610 = mad(asfloat(heap_bab(_198).Load((min(((_212 < _211) ? 40u : _212), 2147483584u) >> 2u) << 2u)), _540, mad(_584, asfloat(heap_bab(_198).Load((min(((_221 < _211) ? 44u : _221), 2147483584u) >> 2u) << 2u)), asfloat(heap_bab(_198).Load((min(((_230 < _211) ? 48u : _230), 2147483584u) >> 2u) << 2u))));
    uint _691;
    if (0u != (heap_tex2du(min(asuint(asfloat(table_lists.Load((min((((_108 + 2272u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2((_370 < _543) ? _370 : _543, (_373 < _544) ? _373 : _544), 0u)).x & (1u << ((15u & _539) & 31u))))
    {
        float4 _630 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 128u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).GatherRed(samp0, float2(_536, _519));
        float _631 = _630.x;
        float _633 = _630.y;
        float _635 = _630.z;
        float _637 = _630.w;
        uint _640 = asuint(_631) | asuint(_633);
        float _644 = ((_640 & 2147483647u) == 0u) ? asfloat(_640) : min(_631, _633);
        uint _647 = asuint(_644) | asuint(_635);
        float _651 = ((_647 & 2147483647u) == 0u) ? asfloat(_647) : min(_644, _635);
        uint _654 = asuint(_651) | asuint(_637);
        float _658 = ((_654 & 2147483647u) == 0u) ? asfloat(_654) : min(_651, _637);
        uint _11847;
        if (0.0f < _658)
        {
            uint _660 = 8u + _211;
            float _667 = asfloat(heap_bab(_198).Load((min(((_660 < _211) ? 8u : _660), 2147483584u) >> 2u) << 2u));
            uint _668 = 12u + _211;
            precise float _677 = asfloat(heap_bab(_198).Load((min(((_668 < _211) ? 12u : _668), 2147483584u) >> 2u) << 2u)) + 1.0f;
            precise float _678 = _677 - _658;
            precise float _679 = 1.0f / _678;
            precise float _680 = _667 * _679;
            float _684 = ((_667 == 0.0f) || (_679 == 0.0f)) ? 0.0f : _680;
            _11847 = asuint(((asuint(_684) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _684));
        }
        else
        {
            _11847 = 0u;
        }
        _691 = _11847;
    }
    else
    {
        _691 = 0u;
    }
    precise float _692 = _609 * _609;
    float _694 = mad(_610, _610, mad(_608, _608, _692));
    precise float _695 = 4.0f * _694;
    float _698 = (_694 == 0.0f) ? 0.0f : _695;
    uint _709 = asuint(asfloat(table_lists.Load((min((((_107 + 640u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _711 = (_709 >> 31u) != 0u;
    uint _714 = _711 ? (_709 << 4u) : 0u;
    uint _715 = min((_711 ? HEAP_VIEW_SLOT : _709), NULL_SLOT);
    uint _721 = min((_714 + 192u), 2147483584u) >> 2u;
    float3 _732 = asfloat(larp_raw_load3(_715, _721));
    float _733 = _732.x;
    float _734 = _732.y;
    float _735 = _732.z;
    uint _745 = asuint(asfloat(table_lists.Load((min((((_108 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _747 = (_745 >> 31u) != 0u;
    uint _750 = min((_747 ? HEAP_VIEW_SLOT : _745), NULL_SLOT);
    uint _761 = _747 ? (_745 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_745, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
    uint _762 = 600u + _761;
    float _770 = asfloat(heap_bab(_750).Load((min(((_762 < _761) ? 600u : _762), 2147483584u) >> 2u) << 2u));
    uint _771 = 604u + _761;
    float _779 = asfloat(heap_bab(_750).Load((min(((_771 < _761) ? 604u : _771), 2147483584u) >> 2u) << 2u));
    uint _783 = min((_130 + 992u), 2147483584u) >> 2u;
    float3 _793 = asfloat(larp_raw_load3(_131, _783));
    float _794 = _793.x;
    float _796 = _793.z;
    uint _800 = min((_130 + 2320u), 2147483584u) >> 2u;
    float4 _812 = asfloat(uint4(_801, heap_bab(_131).Load((_800 + 1u) << 2u), heap_bab(_131).Load((_800 + 2u) << 2u), heap_bab(_131).Load((_800 + 3u) << 2u)));
    uint _814 = asuint(_812.y);
    float _815 = _812.z;
    float _816 = _812.w;
    precise float _817 = 0.0f - _733;
    precise float _819 = (-0.0f) - _734;
    precise float _821 = _819 - _779;
    precise float _822 = (-0.0f) - _733;
    precise float _823 = _822 - _770;
    precise float _824 = (-0.0f) - _735;
    precise float _825 = _815 + _824;
    precise float _826 = _793.y + _815;
    uint _827 = WaveReadLaneFirst(asuint(_817));
    precise float _828 = _821 * _821;
    precise float _829 = _823 * _823;
    precise float _830 = _825 * _825;
    precise float _831 = _821 * _609;
    bool _833 = _609 == 0.0f;
    precise float _836 = _826 * _826;
    precise float _837 = 0.0f - _734;
    precise float _838 = _828 + _829;
    precise float _839 = 0.0f - _735;
    precise float _841 = _830 + _838;
    precise float _843 = mad(_825, _610, mad(_823, _608, ((_821 == 0.0f) || _833) ? 0.0f : _831)) * 2.0f;
    precise float _844 = _841 - _836;
    precise float _845 = _844 * _698;
    bool _847 = _698 == 0.0f;
    precise float _850 = (-0.0f) - (((_844 == 0.0f) || _847) ? 0.0f : _845);
    float _851 = mad(_843, _843, _850);
    bool _853 = !(0.0f == _694);
    bool _854 = (0.0f > _851) ? false : _853;
    float _857 = _854 ? sqrt(_851) : (-1.0f);
    precise float _858 = _694 + _694;
    precise float _860 = 1.0f / (_854 ? _858 : (-1.0f));
    float _861 = _854 ? _860 : _851;
    precise float _862 = (-0.0f) - _843;
    precise float _863 = _862 - _857;
    float _864 = _854 ? _863 : _821;
    precise float _865 = _857 - _843;
    float _866 = _854 ? _865 : (-1.0f);
    precise float _867 = _864 * _861;
    bool _869 = _861 == 0.0f;
    float _872 = _854 ? (((_864 == 0.0f) || _869) ? 0.0f : _867) : (-1.0f);
    uint _873 = asuint(_872);
    precise float _874 = _866 * _861;
    float _878 = _854 ? (((_866 == 0.0f) || _869) ? 0.0f : _874) : (-1.0f);
    uint _879 = asuint(_878);
    precise float _880 = 0.001000000047497451305389404296875f * _839;
    float _884 = asfloat(_827);
    precise float _885 = 0.001000000047497451305389404296875f * _884;
    precise float _888 = 0.001000000047497451305389404296875f * _837;
    uint _900 = asuint(asfloat(table_lists.Load((min((((_108 + 3168u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _902 = (_900 >> 31u) != 0u;
    uint _905 = _902 ? (_900 << 4u) : 0u;
    uint _906 = min((_902 ? HEAP_VIEW_SLOT : _900), NULL_SLOT);
    uint _911 = min((_905 + 32u), 2147483584u) >> 2u;
    float4 _924 = asfloat(larp_raw_load4(_906, _911));
    float _925 = _924.x;
    precise float _929 = ((_839 == 0.0f) ? 0.0f : _880) - _924.w;
    precise float _930 = ((_884 == 0.0f) ? 0.0f : _885) - _924.y;
    precise float _931 = ((_837 == 0.0f) ? 0.0f : _888) - _924.z;
    precise float _932 = _925 + _929;
    precise float _933 = _930 * _930;
    precise float _934 = _931 * _931;
    precise float _935 = _931 * _609;
    precise float _939 = _932 * _932;
    precise float _940 = _934 + _933;
    precise float _941 = _925 * _925;
    precise float _943 = _939 + _940;
    precise float _945 = mad(_932, _610, mad(_930, _608, ((_931 == 0.0f) || _833) ? 0.0f : _935)) * 2.0f;
    precise float _946 = _943 - _941;
    precise float _947 = _946 * _698;
    precise float _951 = (-0.0f) - (((_946 == 0.0f) || _847) ? 0.0f : _947);
    float _952 = mad(_945, _945, _951);
    bool _954 = (0.0f > _952) ? false : _853;
    float _956 = _954 ? sqrt(_952) : (-1000.0f);
    precise float _959 = 1.0f / (_954 ? _858 : (-1000.0f));
    float _960 = _954 ? _959 : (-1000.0f);
    precise float _961 = (-0.0f) - _945;
    precise float _962 = _961 - _956;
    float _963 = _954 ? _962 : _952;
    precise float _964 = _956 - _945;
    float _965 = _954 ? _964 : (-1000.0f);
    precise float _966 = _965 * _960;
    bool _968 = _960 == 0.0f;
    precise float _972 = _963 * _960;
    precise float _977 = 1000.0f * (_954 ? (((_965 == 0.0f) || _968) ? 0.0f : _966) : (-1000.0f));
    float _979 = _954 ? _977 : (-1000.0f);
    uint _980 = asuint(_979);
    precise float _981 = 1000.0f * (_954 ? (((_963 == 0.0f) || _968) ? 0.0f : _972) : _945);
    float _982 = _954 ? _981 : (-1000.0f);
    uint _983 = asuint(_982);
    bool _987 = (0.0f < _979) ? (!(0.0f < _982)) : true;
    uint _1017;
    uint _1018;
    if (_987)
    {
        _1017 = _980;
        _1018 = _983;
    }
    else
    {
        uint _989 = 56u + _211;
        bool _998 = asfloat(heap_bab(_198).Load((min(((_989 < _211) ? 56u : _989), 2147483584u) >> 2u) << 2u)) < _420;
        uint _1000 = _421 | _983;
        float _1004 = ((_1000 & 2147483647u) == 0u) ? asfloat(_1000) : min(_420, _982);
        uint _1007 = asuint(_1004) | _980;
        _1017 = asuint(_998 ? (((_1007 & 2147483647u) == 0u) ? asfloat(_1007) : min(_1004, _979)) : _979);
        _1018 = (!_998) ? 1u : (_998 ? 0u : _983);
    }
    bool _1020 = 0u != (_987 ? 1u : _1018);
    float _1029 = _1020 ? ((((_873 | _879) & 2147483647u) == 0u) ? asfloat(_873 & _879) : max(_872, _878)) : asfloat(_1017);
    uint _1030 = asuint(_1029);
    uint _1034 = _421 | _1030;
    uint _1044 = _1020 ? (((0.0f < _872) ? _1020 : ((0.0f < _878) && _1020)) ? asuint(_1020 ? (((_1034 & 2147483647u) == 0u) ? asfloat(_1034) : min(_420, _1029)) : _878) : 0u) : _1030;
    uint _1073 = asuint(asfloat(table_lists.Load((min((((_108 + 3200u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
    bool _1075 = (_1073 >> 31u) != 0u;
    uint _1078 = _1075 ? (_1073 << 4u) : 0u;
    uint _1079 = min((_1075 ? HEAP_VIEW_SLOT : _1073), NULL_SLOT);
    uint _1083 = min(_1078, 2147483584u) >> 2u;
    float4 _1091 = asfloat(uint4(_801, _801, heap_bab(_1079).Load((_1083 + 2u) << 2u), heap_bab(_1079).Load((_1083 + 3u) << 2u)));
    float _1092 = _1091.z;
    float _1093 = _1091.w;
    uint _1104 = min((_130 + 2048u), 2147483584u) >> 2u;
    float4 _1115 = asfloat(uint4(_801, heap_bab(_131).Load((_1104 + 1u) << 2u), heap_bab(_131).Load((_1104 + 2u) << 2u), heap_bab(_131).Load((_1104 + 3u) << 2u)));
    float _1116 = _1115.y;
    float _1117 = _1115.z;
    float _1119 = _1115.w;
    precise float _1120 = _1092 * _536;
    bool _1122 = _536 == 0.0f;
    precise float _1125 = _1093 * _519;
    bool _1127 = _519 == 0.0f;
    uint _1132 = asuint(_1117) | _1044;
    float _1136 = ((_1132 & 2147483647u) == 0u) ? asfloat(_1132) : min(_1117, asfloat(_1044));
    uint _1137 = asuint(_1136);
    uint _1138 = uint(((_1092 == 0.0f) || _1122) ? 0.0f : _1120);
    uint _1139 = uint(((_1093 == 0.0f) || _1127) ? 0.0f : _1125);
    float4 _1153 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2(_1138, _1139), 0u));
    float _1155 = _1153.x;
    uint _1156 = WaveReadLaneFirst(uint(int(asfloat(heap_bab(_131).Load((min((_130 + 1200u), 2147483584u) >> 2u) << 2u)))));
    uint _1168 = ((uint((uint64_t(_1156) | (uint64_t(uint(int(_1156) >> int(31u))) << 32ull)) << 2ull) + 19796u) - 19796u) >> 2u;
    float _1177 = float(int(_78[(_1168 > 74u) ? 74u : _1168]));
    uint _1180 = (_168 >> 9u) & 1u;
    precise float _1182 = 0.25f * _1177;
    precise float _1186 = ((_1177 == 0.0f) ? 0.0f : _1182) + heap_tex2darr(min(asuint(asfloat(table_lists.Load((min((((_108 + 2400u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int4(uint3(63u & _486, 63u & _473, 0u), 0u)).x;
    float _1187 = frac(_1186);
    float _1189 = (_1187 >= 1.0f) ? 0.999999940395355224609375f : _1187;
    uint _1210;
    uint _1211;
    if ((_168 & 512u) == 0u)
    {
        _1210 = 4294967295u;
        _1211 = _1180;
    }
    else
    {
        uint _1206 = asuint(heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 256u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2(_401, _400), 0u)).x);
        _1210 = _1206;
        _1211 = _1180 & uint(4294967295u != _1206);
    }
    float _1212 = asfloat(_691);
    bool _1213 = _1212 <= _1136;
    uint _1217 = min((_130 + 1040u), 2147483584u) >> 2u;
    float4 _1225 = asfloat(uint4(_801, _801, heap_bab(_131).Load((_1217 + 2u) << 2u), heap_bab(_131).Load((_1217 + 3u) << 2u)));
    float _1226 = _1225.z;
    float _1227 = _1225.w;
    bool _1228 = _1226 < 1.0f;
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
    uint _10381;
    bool _11609;
    if (_1228 ? (!_1213) : true)
    {
        _10357 = 0u;
        _10358 = 0u;
        _10359 = 0u;
        _10360 = 0u;
        _10361 = 0u;
        _10362 = 0u;
        _10363 = 0u;
        _10364 = 0u;
        _10365 = 0u;
        _10366 = 0u;
        _10367 = _691;
        _10368 = 0u;
        _10369 = 0u;
        _10370 = 0u;
        _10371 = 0u;
        _10372 = 1065353216u;
        _10373 = 1065353216u;
        _10374 = 1065353216u;
        _10375 = 0u;
        _10376 = 1065353216u;
        _10377 = 1065353216u;
        _10378 = 1065353216u;
        _10379 = _691;
        _10380 = 0u;
        _10381 = 0u;
        _11609 = true;
    }
    else
    {
        float _1231 = rsqrt(_694);
        precise float _1232 = _1231 * _609;
        bool _1233 = _1231 == 0.0f;
        float _1235 = (_1233 || _833) ? 0.0f : _1232;
        precise float _1236 = _1231 * _608;
        float _1239 = (_1233 || (_608 == 0.0f)) ? 0.0f : _1236;
        precise float _1240 = _1231 * _610;
        float _1243 = (_1233 || (_610 == 0.0f)) ? 0.0f : _1240;
        uint _1247 = min((_130 + 1168u), 2147483584u) >> 2u;
        float3 _1257 = asfloat(larp_raw_load3(_131, _1247));
        float _1258 = _1257.x;
        float _1259 = _1257.y;
        float _1260 = _1257.z;
        uint _1264 = min((_130 + 2016u), 2147483584u) >> 2u;
        float4 _1277 = asfloat(larp_raw_load4(_131, _1264));
        float _1278 = _1277.x;
        float _1279 = _1277.y;
        float _1280 = _1277.z;
        float _1281 = _1277.w;
        float4 _1295 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_108 + 1728u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).Load(int3(uint2(_1138, _1139), 0u));
        float _1297 = _1295.y;
        uint _1302 = min((_130 + 2560u), 2147483584u) >> 2u;
        float4 _1315 = asfloat(larp_raw_load4(_131, _1302));
        float _1316 = _1315.x;
        float _1317 = _1315.y;
        float _1318 = _1315.z;
        float _1319 = _1315.w;
        uint _1323 = min((_130 + 1136u), 2147483584u) >> 2u;
        float2 _1330 = asfloat(larp_raw_load2(_131, _1323));
        uint _1338 = min((_130 + 2848u), 2147483584u) >> 2u;
        float2 _1345 = asfloat(larp_raw_load2(_131, _1338));
        float _1346 = _1345.x;
        float _1347 = _1345.y;
        uint _1351 = min((_130 + 2448u), 2147483584u) >> 2u;
        float3 _1361 = asfloat(larp_raw_load3(_131, _1351));
        float _1362 = _1361.x;
        float _1363 = _1361.y;
        float _1364 = _1361.z;
        float4 _1373 = asfloat(uint4(_801, _801, _801, heap_bab(_906).Load(((min((_905 + 96u), 2147483584u) >> 2u) + 3u) << 2u)));
        float _1374 = _1373.w;
        precise float _1375 = _1259 * _1235;
        bool _1376 = _1259 == 0.0f;
        bool _1377 = _1235 == 0.0f;
        precise float _1380 = 3.9102900028228759765625f + _1281;
        precise float _1382 = (-1.6715400218963623046875f) + _1281;
        precise float _1384 = 5.528250217437744140625f + _1281;
        precise float _1386 = (-0.641583025455474853515625f) + _1281;
        precise float _1389 = 1.0f / _1380;
        precise float _1390 = _1316 * _1316;
        float _1391 = mad(_1260, _1243, mad(_1258, _1239, (_1376 || _1377) ? 0.0f : _1375));
        precise float _1393 = 1.0f / _1382;
        precise float _1394 = _1374 * _1374;
        precise float _1395 = 1.0f - _1390;
        precise float _1396 = 1.0f + _1390;
        float _1397 = min(_1391, -1.0f);
        float _1405 = ((asuint(_1391) & 2147483647u) > 2139095040u) ? min(_1397, 1.0f) : max(_1397, min(max(_1391, -1.0f), 1.0f));
        precise float _1406 = 3.183724880218505859375f * _1389;
        precise float _1410 = 1.0f / _1384;
        precise float _1411 = 2.0f + _1394;
        precise float _1412 = 1.0f - _1394;
        float _1413 = abs(_1405);
        precise float _1417 = 1.0f - _1413;
        precise float _1420 = (-0.618820965290069580078125f) - ((_1389 == 0.0f) ? 0.0f : _1406);
        float _1424 = sqrt(_1417);
        precise float _1425 = (-0.1429086029529571533203125f) * _1393;
        bool _1429 = _1228 && _1213;
        bool _1430 = (0.0f < _1405) && _1429;
        precise float _1434 = 11.96409702301025390625f * _1410;
        float _1438 = mad(_1413, mad(_1413, mad(_1413, -0.0187292993068695068359375f, 0.074261002242565155029296875f), -0.212114393711090087890625f), 1.570728778839111328125f);
        float _1440 = exp2(_1420);
        precise float _1441 = _1405 + _1405;
        precise float _1442 = 0.119366206228733062744140625f * _1412;
        float _1445 = (_1412 == 0.0f) ? 0.0f : _1442;
        precise float _1446 = 5.229610919952392578125f - ((_1410 == 0.0f) ? 0.0f : _1434);
        precise float _1448 = 1.0f + _1394;
        precise float _1449 = _1424 * _1438;
        uint _1450 = asuint(_1449);
        precise float _1451 = (-0.0f) - _1424;
        uint _1454 = asuint(mad(_1451, _1438, 3.1415927410125732421875f));
        float _1455 = exp2((_1393 == 0.0f) ? 0.0f : _1425);
        precise float _1456 = (-0.0f) - _1441;
        precise float _1459 = _1440 * _1440;
        precise float _1462 = 1.0f / _1386;
        uint _1465 = min((_1078 + 16u), 2147483584u) >> 2u;
        float2 _1472 = asfloat(larp_raw_load2(_1079, _1465));
        float _1473 = _1472.x;
        float _1474 = _1472.y;
        precise float _1476 = 1.0f + _1459;
        float _1477 = asfloat(((!(_1413 >= 0.0f)) && _1429) ? _1454 : _1450);
        precise float _1478 = 2.86478900909423828125f * _1477;
        precise float _1483 = _1455 * _1455;
        precise float _1484 = 1.0f / _1411;
        float _1485 = mad(_1405, _1405, 1.0f);
        uint _1497 = min(asuint(asfloat(table_lists.Load((min((((_108 + 1088u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
        float4 _1503 = heap_tex2d(_1497).SampleLevel(samp0, float2(asfloat(_1430 ? 1054867456u : 1058013184u), clamp((_1477 == 0.0f) ? 0.0f : _1478, 0.0f, 1.0f)), 0.0f);
        float _1505 = _1503.x;
        float _1506 = _1503.y;
        float _1507 = _1503.z;
        precise float _1508 = 1.0f + _1483;
        precise float _1509 = 0.86429691314697265625f * _1462;
        float _1513 = log2(mad(_1316, _1456, _1396));
        precise float _1514 = 0.0596831031143665313720703125f * _1485;
        bool _1516 = _1485 == 0.0f;
        float _1517 = _1516 ? 0.0f : _1514;
        precise float _1520 = _1445 * _1484;
        float _1524 = ((_1445 == 0.0f) || (_1484 == 0.0f)) ? 0.0f : _1520;
        float _1525 = log2(mad(_1456, _1440, _1476));
        precise float _1526 = _1459 + _1459;
        precise float _1527 = (-0.96067333221435546875f) - ((_1462 == 0.0f) ? 0.0f : _1509);
        precise float _1529 = _1405 * _1405;
        precise float _1530 = _1524 * _1485;
        float _1533 = ((_1524 == 0.0f) || _1516) ? 0.0f : _1530;
        float _1534 = exp2(_1446);
        precise float _1535 = 1.5f * _1513;
        precise float _1539 = 1.0f + _1526;
        precise float _1540 = 1.0f - _1459;
        float _1542 = log2(mad(_1456, _1455, _1508));
        precise float _1543 = 1.5f * _1525;
        precise float _1546 = 0.079577468335628509521484375f * _1540;
        float _1549 = (_1540 == 0.0f) ? 0.0f : _1546;
        precise float _1553 = 0.3333333432674407958984375f * _1534;
        float _1556 = (_1534 == 0.0f) ? 0.0f : _1553;
        float _1557 = mad(_1529, _1534, 1.0f);
        precise float _1559 = (-0.52359879016876220703125f) + asfloat(((!((-0.0f) >= _1405)) && _1429) ? _1454 : _1450);
        float _1561 = log2(mad(_1374, _1456, _1448));
        precise float _1562 = _1539 * _1556;
        precise float _1567 = 1.5f * _1542;
        precise float _1571 = 1.0f - _1483;
        precise float _1572 = 1.0f + (((_1539 == 0.0f) || (_1556 == 0.0f)) ? 0.0f : _1562);
        precise float _1574 = 1.5f * _1561;
        precise float _1577 = 0.079577468335628509521484375f * _1571;
        float _1579 = (_1571 == 0.0f) ? 0.0f : _1577;
        precise float _1581 = 1.0f / exp2((_1513 == 0.0f) ? 0.0f : _1535);
        precise float _1582 = 1.0f / exp2((_1525 == 0.0f) ? 0.0f : _1543);
        precise float _1584 = _1395 * _1581;
        float _1588 = ((_1395 == 0.0f) || (_1581 == 0.0f)) ? 0.0f : _1584;
        precise float _1589 = 1.0f / exp2((_1542 == 0.0f) ? 0.0f : _1567);
        precise float _1590 = 1.0f / _1572;
        precise float _1591 = _1549 * _1582;
        float _1595 = ((_1549 == 0.0f) || (_1582 == 0.0f)) ? 0.0f : _1591;
        precise float _1596 = 1.0f / exp2((_1561 == 0.0f) ? 0.0f : _1574);
        precise float _1597 = _1595 * _1557;
        precise float _1602 = _1579 * _1589;
        float _1606 = ((_1579 == 0.0f) || (_1589 == 0.0f)) ? 0.0f : _1602;
        precise float _1607 = 0.079577468335628509521484375f * _1588;
        float _1609 = (_1588 == 0.0f) ? 0.0f : _1607;
        precise float _1610 = (-0.0f) - _1606;
        precise float _1612 = _1317 * _1609;
        float _1616 = ((_1317 == 0.0f) || (_1609 == 0.0f)) ? 0.0f : _1612;
        precise float _1617 = 1.90985929965972900390625f * _1559;
        float _1621 = clamp((_1559 == 0.0f) ? 0.0f : _1617, 0.0f, 1.0f);
        float _1622 = mad(exp2(_1527), mad(((_1595 == 0.0f) || (_1557 == 0.0f)) ? 0.0f : _1597, _1590, _1610), _1606);
        float _1623 = min(_1297, _247);
        precise float _1637 = (((((asuint(_1297) & 2147483647u) > 2139095040u) || ((asuint(_247) & 2147483647u) > 2139095040u)) || ((asuint(_1474) & 2147483647u) > 2139095040u)) ? min(_1623, _1474) : max(_1623, min(max(_1297, _247), _1474))) - _1473;
        precise float _1638 = _1533 * _1596;
        float _1642 = ((_1533 == 0.0f) || (_1596 == 0.0f)) ? 0.0f : _1638;
        precise float _1643 = 1.0f / _1637;
        float _1644 = asfloat(_1430 ? asuint(_1330.x) : asuint(_1330.y));
        precise float _1645 = _1644 * _1505;
        bool _1646 = _1644 == 0.0f;
        float _1649 = (_1646 || (_1505 == 0.0f)) ? 0.0f : _1645;
        precise float _1650 = _1644 * _1506;
        float _1653 = (_1646 || (_1506 == 0.0f)) ? 0.0f : _1650;
        precise float _1654 = _1644 * _1507;
        float _1657 = (_1646 || (_1507 == 0.0f)) ? 0.0f : _1654;
        uint _1661;
        uint _1663;
        uint _1665;
        uint _1667;
        uint _1669;
        uint _1671;
        uint _1673;
        uint _1675;
        uint _1677;
        uint _1679;
        uint _1681;
        uint _1683;
        uint _1685;
        uint _1687;
        uint _1698;
        uint _1700;
        uint _1702;
        uint _1716;
        uint _1689;
        uint _1691;
        uint _1693;
        uint _1695;
        uint _1705;
        uint _1707;
        uint _1709;
        uint _1711;
        uint _1713;
        uint _1718;
        bool _11611;
        uint _11631;
        uint _11633;
        uint _11635;
        uint _11637;
        uint _11639;
        uint _11641;
        uint _11643;
        uint _11645;
        uint _11647;
        uint _11649;
        uint _11651;
        uint _11653;
        uint _11655;
        uint _11657;
        uint _11659;
        uint _11661;
        uint _11663;
        uint _11665;
        uint _11667;
        uint _11669;
        uint _11671;
        uint _11673;
        uint _11675;
        uint _1658 = 0u;
        uint _1660 = 0u;
        uint _1662 = 0u;
        uint _1664 = 0u;
        uint _1666 = 0u;
        uint _1668 = 0u;
        uint _1670 = 0u;
        uint _1672 = _691;
        uint _1674 = 0u;
        uint _1676 = 0u;
        uint _1678 = 0u;
        uint _1680 = 0u;
        uint _1682 = 0u;
        uint _1684 = 0u;
        uint _1686 = _691;
        uint _1688 = 0u;
        uint _1690 = 0u;
        uint _1692 = 0u;
        uint _1694 = 0u;
        uint _1696 = 1065353216u;
        uint _1699 = 1065353216u;
        uint _1701 = 1065353216u;
        uint _1703 = 0u;
        uint _1704 = 0u;
        uint _1706 = 1065353216u;
        uint _1708 = 1065353216u;
        uint _1710 = 1065353216u;
        uint _1712 = _814;
        uint _1714 = 1036831949u;
        uint _1717 = 0u;
        float _1719;
        float _1740;
        uint _1741;
        float _1742;
        float _1749;
        float _1750;
        float _1751;
        float _1752;
        bool _1754;
        float _1755;
        uint _1756;
        bool _1758;
        float _1759;
        uint _1760;
        float _1762;
        uint _1763;
        float _1771;
        float _1773;
        bool _1778;
        float _1781;
        bool _1782;
        for (;;)
        {
            _1719 = asfloat(_1672);
            precise float _1720 = _1136 - _1719;
            uint _1721 = asuint(_1720);
            precise float _1722 = asfloat(march_k[0]);
            float _1732 = (((1008981770u | _1721) & 2147483647u) == 0u) ? asfloat(1008981770u & _1721) : max(0.00999999977648258209228515625f, _1720);
            uint _1736 = _1714 | asuint(_1732);
            _1740 = ((_1736 & 2147483647u) == 0u) ? asfloat(_1736) : min(asfloat(_1714), _1732);
            _1741 = asuint(_1740);
            _1742 = mad(_1740, _1189, _1719);
            uint _1745 = asuint(_1742) | _1137;
            _1749 = ((_1745 & 2147483647u) == 0u) ? asfloat(_1745) : min(_1742, _1136);
            _1750 = mad(_1749, _609, _837);
            _1751 = mad(_1749, _608, _884);
            _1752 = mad(_1749, _610, _839);
            precise float _1753 = 0.001000000047497451305389404296875f * _1750;
            _1754 = _1750 == 0.0f;
            _1755 = _1754 ? 0.0f : _1753;
            _1756 = asuint(_1755);
            precise float _1757 = 0.001000000047497451305389404296875f * _1751;
            _1758 = _1751 == 0.0f;
            _1759 = _1758 ? 0.0f : _1757;
            _1760 = asuint(_1759);
            precise float _1761 = _815 + _1752;
            _1762 = mad(0.001000000047497451305389404296875f, _1752, _925);
            _1763 = asuint(_1762);
            precise float _1764 = _1750 - _779;
            precise float _1765 = _1751 - _770;
            precise float _1766 = _1764 * _1764;
            precise float _1768 = _1755 * _1755;
            _1771 = sqrt(mad(_1761, _1761, mad(_1765, _1765, _1766)));
            _1773 = sqrt(mad(_1762, _1762, mad(_1759, _1759, _1768)));
            precise float _1774 = _1771 - _815;
            precise float _1775 = _1774 - _794;
            precise float _1776 = _1775 * _796;
            _1778 = _796 == 0.0f;
            _1781 = clamp(((_1775 == 0.0f) || _1778) ? 0.0f : _1776, 0.0f, 1.0f);
            _1782 = _1722 >= _1773;
            uint _1836;
            uint _1837;
            uint _1838;
            if (_1782)
            {
                precise float _1783 = _1773 - _925;
                precise float _1785 = 1.0f / _1773;
                precise float _1786 = _1755 * _1785;
                bool _1788 = _1785 == 0.0f;
                float _1790 = ((_1755 == 0.0f) || _1788) ? 0.0f : _1786;
                precise float _1798 = asfloat(march_k[1]);
                float _1800 = min(_1783, 0.0500000007450580596923828125f);
                precise float _1811 = _1759 * _1785;
                float _1814 = ((_1759 == 0.0f) || _1788) ? 0.0f : _1811;
                precise float _1815 = _1762 * _1785;
                float _1818 = ((_1762 == 0.0f) || _1788) ? 0.0f : _1815;
                precise float _1819 = _925 + ((((asuint(_1783) & 2147483647u) > 2139095040u) || ((asuint(_1798) & 2147483647u) > 2139095040u)) ? min(_1800, _1798) : max(_1800, min(max(_1783, 0.0500000007450580596923828125f), _1798)));
                precise float _1820 = _1819 * _1814;
                bool _1821 = _1819 == 0.0f;
                precise float _1826 = _1819 * _1790;
                precise float _1831 = _1819 * _1818;
                _1836 = asuint((_1821 || (_1818 == 0.0f)) ? 0.0f : _1831);
                _1837 = asuint((_1821 || (_1814 == 0.0f)) ? 0.0f : _1820);
                _1838 = asuint((_1821 || (_1790 == 0.0f)) ? 0.0f : _1826);
            }
            else
            {
                _1836 = _1763;
                _1837 = _1760;
                _1838 = _1756;
            }
            precise float _1839 = _1119 * _1749;
            bool _1841 = _1749 == 0.0f;
            float _1844 = sqrt(((_1119 == 0.0f) || _1841) ? 0.0f : _1839);
            float _1845 = asfloat(_1838);
            precise float _1846 = _1259 * _1845;
            float _1850 = asfloat(_1837);
            float4 _1869 = heap_tex3d(march_k[507]).SampleLevel(samp1, float3(_536, _519, _1844), 0.0f);
            float _1871 = _1869.x;
            float _1872 = _1869.y;
            float _1873 = _1869.z;
            float4 _1888 = heap_tex3d(march_k[508]).SampleLevel(samp1, float3(_536, _519, _1844), 0.0f);
            float _1890 = _1888.x;
            float _1891 = _1888.y;
            float _1892 = _1888.z;
            float _1893 = asfloat(_1836);
            float _1894 = mad(_1260, _1893, mad(_1258, _1850, (_1376 || (_1845 == 0.0f)) ? 0.0f : _1846));
            float4 _1908 = heap_tex3d(march_k[509]).SampleLevel(samp1, float3(_536, _519, _1844), 0.0f);
            float _1910 = _1908.x;
            float _1911 = _1908.y;
            float _1912 = _1908.z;
            float4 _1927 = heap_tex3d(march_k[510]).SampleLevel(samp1, float3(_536, _519, _1844), 0.0f);
            float _1929 = _1927.x;
            float _1930 = _1927.y;
            float _1931 = _1927.z;
            float4 _1946 = heap_tex3d(march_k[511]).SampleLevel(samp1, float3(_536, _519, _1844), 0.0f);
            precise float _1951 = (-0.0f) - _1894;
            float _1952 = mad(_1951, _1259, _1845);
            float _1953 = mad(_1951, _1258, _1850);
            float _1954 = mad(_1951, _1260, _1893);
            precise float _1956 = _1952 * _1952;
            precise float _1959 = asfloat(march_k[2]);
            float _1976 = asfloat(march_k[3]);
            float _1977 = asfloat(march_k[4]);
            float _1988 = asfloat(march_k[5]);
            float3 _2002 = float3(asfloat(march_k[6]), asfloat(march_k[7]), asfloat(march_k[8]));
            float _2003 = asfloat(march_k[9]);
            uint _2007 = (0.0f < _1894) ? 1065353216u : 0u;
            precise float _2008 = _1959 + sqrt(mad(_1954, _1954, mad(_1953, _1953, _1956)));
            float _2009 = clamp(_2008, 0.0f, 1.0f);
            uint _2010 = asuint(_2009);
            float _2018 = (((_2007 | _2010) & 2147483647u) == 0u) ? asfloat(_2007 & _2010) : max(asfloat(_2007), _2009);
            precise float _2019 = _2003 * _1749;
            float _2023 = clamp(((_2003 == 0.0f) || _1841) ? 0.0f : _2019, 0.0f, 1.0f);
            precise float _2024 = _1976 - _2023;
            precise float _2025 = _1977 * _2024;
            float _2029 = ((_1977 == 0.0f) || (_2024 == 0.0f)) ? 0.0f : _2025;
            precise float _2030 = _1871 * _1517;
            bool _2032 = _1517 == 0.0f;
            precise float _2035 = _1872 * _1517;
            precise float _2039 = _1873 * _1517;
            precise float _2043 = _1890 * _1642;
            bool _2045 = _1642 == 0.0f;
            precise float _2048 = _1891 * _1642;
            precise float _2052 = _1892 * _1642;
            bool _2056 = _1976 > _2023;
            precise float _2057 = _2029 + _2023;
            precise float _2059 = _1976 * _2023;
            float _2064 = _2056 ? (((_1976 == 0.0f) || (_2023 == 0.0f)) ? 0.0f : _2059) : _2023;
            precise float _2065 = 1.0f / (_2056 ? _2057 : _2029);
            float _2066 = _2056 ? _2065 : _2029;
            precise float _2067 = _2064 * _2066;
            float _2072 = _2056 ? (((_2064 == 0.0f) || (_2066 == 0.0f)) ? 0.0f : _2067) : _2023;
            bool _2073 = !_2056;
            precise float _2074 = 1.00000095367431640625f - _2072;
            precise float _2078 = asfloat(march_k[10]);
            float _2079 = _2073 ? _2078 : _1890;
            precise float _2080 = (-1.0f) + _2072;
            float _2081 = _2073 ? _2080 : _2072;
            precise float _2082 = (_2073 ? _2074 : asfloat(_1717)) - _2066;
            precise float _2084 = _2079 * _2081;
            precise float _2090 = 1.0f / (_2073 ? _2082 : _2066);
            float _2093 = _2073 ? mad(_2073 ? (((_2079 == 0.0f) || (_2081 == 0.0f)) ? 0.0f : _2084) : _2072, _2073 ? _2090 : _2066, 1.0f) : _2072;
            precise float _2095 = (((_1890 == 0.0f) || _2045) ? 0.0f : _2043) + (((_1871 == 0.0f) || _2032) ? 0.0f : _2030);
            precise float _2096 = (((_1892 == 0.0f) || _2045) ? 0.0f : _2052) + (((_1873 == 0.0f) || _2032) ? 0.0f : _2039);
            precise float _2097 = (((_1891 == 0.0f) || _2045) ? 0.0f : _2048) + (((_1872 == 0.0f) || _2032) ? 0.0f : _2035);
            precise float _2103 = asfloat(march_k[11]);
            float _2106 = mad(_2095, _2018, _1946.x);
            float _2107 = mad(_2097, _2018, _1946.y);
            float _2108 = mad(_2096, _2018, _1946.z);
            float _2109 = mad(_2103, clamp(((asuint(_2093) & 2147483647u) == 0u) ? _2093 : max(_2093, _2093), 0.0f, 1.0f), 1.0f);
            precise float _2112 = 9.9999997473787516355514526367188e-05f * _2109;
            float _2115 = (_2109 == 0.0f) ? 0.0f : _2112;
            float _2134 = asfloat(march_k[12]);
            float _2135 = asfloat(march_k[13]);
            float _2136 = asfloat(march_k[14]);
            float _2137 = asfloat(march_k[15]);
            float2 _2148 = float2(asfloat(march_k[16]), asfloat(march_k[17]));
            float _2149 = asfloat(march_k[18]);
            precise float _2151 = asfloat(march_k[19]);
            precise float _2152 = _2134 * _2106;
            float _2156 = ((_2134 == 0.0f) || (_2106 == 0.0f)) ? 0.0f : _2152;
            precise float _2157 = _2135 * _2107;
            float _2161 = ((_2135 == 0.0f) || (_2107 == 0.0f)) ? 0.0f : _2157;
            precise float _2162 = _2136 * _2108;
            float _2166 = ((_2136 == 0.0f) || (_2108 == 0.0f)) ? 0.0f : _2162;
            float _2167 = mad(_2151, clamp(mad(_1771, _2002.y, _2002.z), 0.0f, 1.0f), _1988);
            precise float _2168 = _2115 * _2167;
            float _2172 = ((_2115 == 0.0f) || (_2167 == 0.0f)) ? 0.0f : _2168;
            precise float _2173 = _2172 * _1910;
            bool _2174 = _2172 == 0.0f;
            float _2177 = (_2174 || (_1910 == 0.0f)) ? 0.0f : _2173;
            uint _2178 = asuint(_2177);
            precise float _2179 = _2172 * _1911;
            float _2182 = (_2174 || (_1911 == 0.0f)) ? 0.0f : _2179;
            uint _2183 = asuint(_2182);
            precise float _2184 = _2172 * _1912;
            float _2187 = (_2174 || (_1912 == 0.0f)) ? 0.0f : _2184;
            uint _2188 = asuint(_2187);
            precise float _2189 = _2172 * _1929;
            float _2192 = (_2174 || (_1929 == 0.0f)) ? 0.0f : _2189;
            precise float _2194 = _2172 * _1930;
            float _2197 = (_2174 || (_1930 == 0.0f)) ? 0.0f : _2194;
            precise float _2199 = _2172 * _1931;
            float _2202 = (_2174 || (_1931 == 0.0f)) ? 0.0f : _2199;
            precise float _2204 = _2166 * _2172;
            float _2207 = ((_2166 == 0.0f) || _2174) ? 0.0f : _2204;
            float _2214 = (((_2178 | _2183) & 2147483647u) == 0u) ? asfloat(_2178 & _2183) : max(_2177, _2182);
            uint _2216 = asuint(_2214);
            float _2222 = (((_2216 | _2188) & 2147483647u) == 0u) ? asfloat(_2216 & _2188) : max(_2214, _2187);
            precise float _2224 = _2156 * _2172;
            float _2227 = ((_2156 == 0.0f) || _2174) ? 0.0f : _2224;
            precise float _2228 = _2161 * _2172;
            float _2231 = ((_2161 == 0.0f) || _2174) ? 0.0f : _2228;
            precise float _2232 = _2149 * _2222;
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
            uint _3515;
            if ((_1346 > _1781) ? (!(0.0f < _1781)) : true)
            {
                _3501 = asuint(_2197);
                _3502 = asuint(_2192);
                _3503 = asuint(_2202);
                _3504 = 0u;
                _3505 = 0u;
                _3506 = 0u;
                _3507 = 0u;
                _3508 = 0u;
                _3509 = 0u;
                _3510 = 0u;
                _3511 = asuint(_2222);
                _3512 = 0u;
                _3513 = 0u;
                _3514 = 0u;
                _3515 = 0u;
            }
            else
            {
                float _2245 = asfloat(march_k[20]);
                float4 _2263 = heap_tex3d(march_k[512]).SampleLevel(samp2, float3(mad(_2245, _1751, 0.5f), mad(_2245, _1750, 0.5f), _1781), 0.0f);
                float _2265 = _2263.x;
                float _2266 = _2263.y;
                float _2267 = _2263.z;
                float _2268 = _2263.w;
                bool _2269 = 0.0f < _2266;
                bool _2270 = 0.0f < _2265;
                bool _2271 = 0.0f < _2267;
                bool _2272 = 0.0f < _2268;
                uint _3334;
                if (_2272 ? false : (_2271 ? false : (_2270 ? false : (!_2269))))
                {
                    _3334 = 0u;
                }
                else
                {
                    precise float _2277 = _734 + _1750;
                    precise float _2278 = _733 + _1751;
                    precise float _2279 = _735 + _1752;
                    precise float _2280 = _2277 * _2277;
                    float3 _2296 = float3(asfloat(march_k[21]), asfloat(march_k[22]), asfloat(march_k[23]));
                    float _2299 = asfloat(march_k[24]);
                    float _2300 = sqrt(mad(_2279, _2279, mad(_2278, _2278, _2280)));
                    precise float _2301 = 32.0f * _1781;
                    float _2305 = clamp((_1781 == 0.0f) ? 0.0f : _2301, 0.0f, 1.0f);
                    precise float _2306 = _2305 * _2265;
                    bool _2307 = _2305 == 0.0f;
                    float _2310 = (_2307 || (_2265 == 0.0f)) ? 0.0f : _2306;
                    precise float _2311 = _2305 * _2266;
                    float _2314 = (_2307 || (_2266 == 0.0f)) ? 0.0f : _2311;
                    precise float _2315 = _2305 * _2267;
                    float _2318 = (_2307 || (_2267 == 0.0f)) ? 0.0f : _2315;
                    precise float _2319 = _2305 * _2268;
                    float _2322 = (_2307 || (_2268 == 0.0f)) ? 0.0f : _2319;
                    float _2324 = clamp(mad(_2300, _2296.x, _2296.y), 0.0f, 1.0f);
                    bool _2325 = 0.0f < _2324;
                    uint _2406;
                    uint _2407;
                    if (_2325 ? false : true)
                    {
                        _2406 = 0u;
                        _2407 = 0u;
                    }
                    else
                    {
                        precise float _2330 = _2318 + _2322;
                        float4 _2346 = heap_tex3d(march_k[513]).SampleLevel(samp3, float3(mad(_2299, _1751, _1278), mad(_2299, _1750, _1279), mad(_2299, _1752, _1280)), 0.0f);
                        precise float _2350 = _2310 + _2314;
                        precise float _2351 = _2350 + _2330;
                        precise float _2352 = 1.0f / _2351;
                        float4 _2369 = float4(asfloat(march_k[25]), asfloat(march_k[26]), asfloat(march_k[27]), asfloat(march_k[28]));
                        float _2371 = asfloat(march_k[29]);
                        precise float _2374 = _2371 * _2314;
                        float _2381 = mad(_2369.z, _2318, mad(_2369.w, _2322, mad(_2369.x, _2310, ((_2371 == 0.0f) || (_2314 == 0.0f)) ? 0.0f : _2374)));
                        precise float _2382 = _2381 * _2352;
                        float _2386 = ((_2381 == 0.0f) || (_2352 == 0.0f)) ? 0.0f : _2382;
                        precise float _2387 = _2386 * _2324;
                        float _2391 = ((_2386 == 0.0f) || (_2324 == 0.0f)) ? 0.0f : _2387;
                        precise float _2392 = (-0.5f) + _2346.x;
                        precise float _2394 = (-0.5f) + _2346.y;
                        precise float _2395 = _2392 * _2391;
                        bool _2397 = _2391 == 0.0f;
                        precise float _2401 = _2394 * _2391;
                        _2406 = asuint(((_2394 == 0.0f) || _2397) ? 0.0f : _2401);
                        _2407 = asuint(((_2392 == 0.0f) || _2397) ? 0.0f : _2395);
                    }
                    bool _2411 = _2325 ? false : (_2272 || (_2271 || (_2270 || _2269)));
                    float _2414 = asfloat(_2411 ? 0u : _2407);
                    precise float _2415 = _2414 + _1752;
                    precise float _2417 = asfloat(_2411 ? 0u : _2406) + _1750;
                    precise float _2418 = _2414 + _1751;
                    float3 _2432 = float3(asfloat(march_k[30]), asfloat(march_k[31]), asfloat(march_k[32]));
                    float3 _2449 = float3(asfloat(march_k[33]), asfloat(march_k[34]), asfloat(march_k[35]));
                    float _2453 = asfloat(march_k[36]);
                    float _2454 = asfloat(march_k[37]);
                    float _2455 = asfloat(march_k[38]);
                    uint _2471 = march_k[39];
                    float4 _2476 = heap_tex3d(_2471).SampleLevel(samp4, float3(mad(_2454, _2418, _2449.x), mad(_2454, _2417, _2449.y), mad(_2454, _2415, _2449.z)), 0.0f);
                    float4 _2480 = heap_tex3d(_2471).SampleLevel(samp4, float3(mad(_2453, _2418, _2432.x), mad(_2453, _2417, _2432.y), mad(_2453, _2415, _2432.z)), 0.0f);
                    uint _2514;
                    uint _2515;
                    if ((_2300 < abs(_1116)) ? false : true)
                    {
                        _2514 = 1056964608u;
                        _2515 = 1056964608u;
                    }
                    else
                    {
                        float3 _2500 = float3(asfloat(march_k[40]), asfloat(march_k[41]), asfloat(march_k[42]));
                        float4 _2508 = heap_tex3d(_2471).SampleLevel(samp4, float3(mad(_2455, _2418, _2500.x), mad(_2455, _2417, _2500.y), mad(_2455, _2415, _2500.z)), 0.0f);
                        _2514 = asuint(_2508.x);
                        _2515 = asuint(_2508.y);
                    }
                    float _2516 = mad(_2480.x, 2.0f, -1.0f);
                    float _2517 = mad(_2476.x, 2.0f, -1.0f);
                    float _2519 = mad(asfloat(_2514), 2.0f, -1.0f);
                    float _2520 = mad(_2480.y, 2.0f, -1.0f);
                    float _2521 = mad(_2476.y, 2.0f, -1.0f);
                    float _2523 = mad(asfloat(_2515), 2.0f, -1.0f);
                    uint _2724;
                    if ((0.0f < _2310) ? false : true)
                    {
                        _2724 = 0u;
                    }
                    else
                    {
                        float4 _2542 = float4(asfloat(march_k[43]), asfloat(march_k[44]), asfloat(march_k[45]), asfloat(march_k[46]));
                        float _2545 = asfloat(march_k[47]);
                        float _2564 = asfloat(march_k[48]);
                        float _2565 = asfloat(march_k[49]);
                        float _2566 = asfloat(march_k[50]);
                        float _2567 = asfloat(march_k[51]);
                        float4 _2602 = float4(asfloat(march_k[52]), asfloat(march_k[53]), asfloat(march_k[54]), asfloat(march_k[55]));
                        float _2603 = asfloat(march_k[56]);
                        float _2623 = asfloat(march_k[57]);
                        float _2624 = asfloat(march_k[58]);
                        float _2625 = asfloat(march_k[59]);
                        float _2626 = asfloat(march_k[60]);
                        float4 _2643 = float4(asfloat(march_k[61]), asfloat(march_k[62]), asfloat(march_k[63]), asfloat(march_k[64]));
                        precise float _2648 = asfloat(march_k[65]);
                        precise float _2649 = _2624 * _2517;
                        precise float _2654 = asfloat(march_k[66]);
                        float _2656 = clamp(mad(_1781, _2602.w, _2602.z), 0.0f, 1.0f);
                        precise float _2657 = asfloat(march_k[67]);
                        precise float _2658 = _2623 * _2516;
                        float _2663 = mad(_2643.y, _2521, ((_2624 == 0.0f) || (_2517 == 0.0f)) ? 0.0f : _2649);
                        precise float _2664 = _2625 * _2519;
                        float _2669 = mad(_2654, _2656, _2565);
                        precise float _2670 = asfloat(march_k[68]);
                        precise float _2673 = asfloat(march_k[69]);
                        precise float _2674 = _2663 * _2669;
                        precise float _2680 = asfloat(march_k[70]);
                        precise float _2684 = _2603 * _2310;
                        float _2689 = clamp(((_2603 == 0.0f) || (_2310 == 0.0f)) ? 0.0f : _2684, 0.0f, 1.0f);
                        float _2690 = mad(_2680, _2656, _2567);
                        precise float _2692 = _2690 * _2689;
                        float _2696 = ((_2690 == 0.0f) || (_2689 == 0.0f)) ? 0.0f : _2692;
                        precise float _2697 = mad(_2673, _2310, _2626) + mad(mad(_2643.z, _2523, ((_2625 == 0.0f) || (_2519 == 0.0f)) ? 0.0f : _2664), mad(_2670, _2656, _2566), mad(mad(_2643.x, _2520, ((_2623 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _2658), mad(_2657, _2656, _2564), ((_2663 == 0.0f) || (_2669 == 0.0f)) ? 0.0f : _2674));
                        precise float _2698 = _2696 * _2697;
                        float _2702 = ((_2696 == 0.0f) || (_2697 == 0.0f)) ? 0.0f : _2698;
                        float _2707 = ((asuint(_2702) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2702);
                        precise float _2708 = _2310 - _2707;
                        float _2712 = mad(_2648, clamp(mad(abs(_2708), _2542.y, _2542.x), 0.0f, 1.0f), _2545);
                        precise float _2713 = _2712 * _2707;
                        float _2717 = ((_2712 == 0.0f) || (_2707 == 0.0f)) ? 0.0f : _2713;
                        _2724 = asuint(((asuint(_2717) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2717));
                    }
                    uint _2928;
                    if ((0.0f < _2314) ? false : true)
                    {
                        _2928 = _2724;
                    }
                    else
                    {
                        float4 _2742 = float4(asfloat(march_k[71]), asfloat(march_k[72]), asfloat(march_k[73]), asfloat(march_k[74]));
                        float _2745 = asfloat(march_k[75]);
                        float _2764 = asfloat(march_k[76]);
                        float _2765 = asfloat(march_k[77]);
                        float _2766 = asfloat(march_k[78]);
                        float _2767 = asfloat(march_k[79]);
                        float4 _2802 = float4(asfloat(march_k[80]), asfloat(march_k[81]), asfloat(march_k[82]), asfloat(march_k[83]));
                        float _2803 = asfloat(march_k[84]);
                        float _2823 = asfloat(march_k[85]);
                        float _2824 = asfloat(march_k[86]);
                        float _2825 = asfloat(march_k[87]);
                        float _2826 = asfloat(march_k[88]);
                        float4 _2843 = float4(asfloat(march_k[89]), asfloat(march_k[90]), asfloat(march_k[91]), asfloat(march_k[92]));
                        precise float _2848 = asfloat(march_k[93]);
                        precise float _2849 = _2824 * _2517;
                        precise float _2854 = asfloat(march_k[94]);
                        float _2856 = clamp(mad(_1781, _2802.w, _2802.z), 0.0f, 1.0f);
                        precise float _2857 = asfloat(march_k[95]);
                        precise float _2858 = _2823 * _2516;
                        float _2863 = mad(_2843.y, _2521, ((_2824 == 0.0f) || (_2517 == 0.0f)) ? 0.0f : _2849);
                        precise float _2864 = _2825 * _2519;
                        float _2869 = mad(_2854, _2856, _2765);
                        precise float _2870 = asfloat(march_k[96]);
                        precise float _2873 = asfloat(march_k[97]);
                        precise float _2874 = _2863 * _2869;
                        precise float _2880 = asfloat(march_k[98]);
                        precise float _2884 = _2803 * _2314;
                        float _2889 = clamp(((_2803 == 0.0f) || (_2314 == 0.0f)) ? 0.0f : _2884, 0.0f, 1.0f);
                        float _2890 = mad(_2880, _2856, _2767);
                        precise float _2892 = _2890 * _2889;
                        float _2896 = ((_2890 == 0.0f) || (_2889 == 0.0f)) ? 0.0f : _2892;
                        precise float _2897 = mad(_2873, _2314, _2826) + mad(mad(_2843.z, _2523, ((_2825 == 0.0f) || (_2519 == 0.0f)) ? 0.0f : _2864), mad(_2870, _2856, _2766), mad(mad(_2843.x, _2520, ((_2823 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _2858), mad(_2857, _2856, _2764), ((_2863 == 0.0f) || (_2869 == 0.0f)) ? 0.0f : _2874));
                        precise float _2898 = _2896 * _2897;
                        float _2902 = ((_2896 == 0.0f) || (_2897 == 0.0f)) ? 0.0f : _2898;
                        float _2907 = ((asuint(_2902) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _2902);
                        precise float _2908 = _2314 - _2907;
                        float _2912 = mad(_2848, clamp(mad(abs(_2908), _2742.y, _2742.x), 0.0f, 1.0f), _2745);
                        precise float _2913 = _2912 * _2907;
                        float _2917 = ((_2912 == 0.0f) || (_2907 == 0.0f)) ? 0.0f : _2913;
                        uint _2918 = asuint(_2917);
                        _2928 = asuint((((_2724 | _2918) & 2147483647u) == 0u) ? asfloat(_2724 & _2918) : max(asfloat(_2724), _2917));
                    }
                    uint _3130;
                    if ((0.0f < _2318) ? false : true)
                    {
                        _3130 = _2928;
                    }
                    else
                    {
                        float4 _2946 = float4(asfloat(march_k[99]), asfloat(march_k[100]), asfloat(march_k[101]), asfloat(march_k[102]));
                        float _2949 = asfloat(march_k[103]);
                        float _2967 = asfloat(march_k[104]);
                        float _2968 = asfloat(march_k[105]);
                        float _2969 = asfloat(march_k[106]);
                        float _2970 = asfloat(march_k[107]);
                        float4 _3004 = float4(asfloat(march_k[108]), asfloat(march_k[109]), asfloat(march_k[110]), asfloat(march_k[111]));
                        float _3005 = asfloat(march_k[112]);
                        float _3025 = asfloat(march_k[113]);
                        float _3026 = asfloat(march_k[114]);
                        float _3027 = asfloat(march_k[115]);
                        float _3028 = asfloat(march_k[116]);
                        float4 _3045 = float4(asfloat(march_k[117]), asfloat(march_k[118]), asfloat(march_k[119]), asfloat(march_k[120]));
                        precise float _3050 = asfloat(march_k[121]);
                        precise float _3051 = _3026 * _2517;
                        precise float _3056 = asfloat(march_k[122]);
                        float _3058 = clamp(mad(_1781, _3004.w, _3004.z), 0.0f, 1.0f);
                        precise float _3059 = asfloat(march_k[123]);
                        precise float _3060 = _3025 * _2516;
                        float _3065 = mad(_3045.y, _2521, ((_3026 == 0.0f) || (_2517 == 0.0f)) ? 0.0f : _3051);
                        precise float _3066 = _3027 * _2519;
                        float _3071 = mad(_3056, _3058, _2968);
                        precise float _3072 = asfloat(march_k[124]);
                        precise float _3075 = asfloat(march_k[125]);
                        precise float _3076 = _3065 * _3071;
                        precise float _3082 = asfloat(march_k[126]);
                        precise float _3086 = _3005 * _2318;
                        float _3091 = clamp(((_3005 == 0.0f) || (_2318 == 0.0f)) ? 0.0f : _3086, 0.0f, 1.0f);
                        float _3092 = mad(_3082, _3058, _2970);
                        precise float _3094 = _3092 * _3091;
                        float _3098 = ((_3092 == 0.0f) || (_3091 == 0.0f)) ? 0.0f : _3094;
                        precise float _3099 = mad(_3075, _2318, _3028) + mad(mad(_3045.z, _2523, ((_3027 == 0.0f) || (_2519 == 0.0f)) ? 0.0f : _3066), mad(_3072, _3058, _2969), mad(mad(_3045.x, _2520, ((_3025 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _3060), mad(_3059, _3058, _2967), ((_3065 == 0.0f) || (_3071 == 0.0f)) ? 0.0f : _3076));
                        precise float _3100 = _3098 * _3099;
                        float _3104 = ((_3098 == 0.0f) || (_3099 == 0.0f)) ? 0.0f : _3100;
                        float _3109 = ((asuint(_3104) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3104);
                        precise float _3110 = _2318 - _3109;
                        float _3114 = mad(_3050, clamp(mad(abs(_3110), _2946.y, _2946.x), 0.0f, 1.0f), _2949);
                        precise float _3115 = _3114 * _3109;
                        float _3119 = ((_3114 == 0.0f) || (_3109 == 0.0f)) ? 0.0f : _3115;
                        uint _3120 = asuint(_3119);
                        _3130 = asuint((((_2928 | _3120) & 2147483647u) == 0u) ? asfloat(_2928 & _3120) : max(asfloat(_2928), _3119));
                    }
                    uint _11846;
                    if ((0.0f < _2322) ? false : true)
                    {
                        _11846 = _3130;
                    }
                    else
                    {
                        float4 _3148 = float4(asfloat(march_k[127]), asfloat(march_k[128]), asfloat(march_k[129]), asfloat(march_k[130]));
                        float _3151 = asfloat(march_k[131]);
                        float _3170 = asfloat(march_k[132]);
                        float _3171 = asfloat(march_k[133]);
                        float _3172 = asfloat(march_k[134]);
                        float _3173 = asfloat(march_k[135]);
                        float4 _3208 = float4(asfloat(march_k[136]), asfloat(march_k[137]), asfloat(march_k[138]), asfloat(march_k[139]));
                        float _3209 = asfloat(march_k[140]);
                        float _3229 = asfloat(march_k[141]);
                        float _3230 = asfloat(march_k[142]);
                        float _3231 = asfloat(march_k[143]);
                        float _3232 = asfloat(march_k[144]);
                        float4 _3249 = float4(asfloat(march_k[145]), asfloat(march_k[146]), asfloat(march_k[147]), asfloat(march_k[148]));
                        precise float _3254 = asfloat(march_k[149]);
                        precise float _3255 = _3230 * _2517;
                        precise float _3260 = asfloat(march_k[150]);
                        float _3262 = clamp(mad(_1781, _3208.w, _3208.z), 0.0f, 1.0f);
                        precise float _3263 = asfloat(march_k[151]);
                        precise float _3264 = _3229 * _2516;
                        float _3269 = mad(_3249.y, _2521, ((_3230 == 0.0f) || (_2517 == 0.0f)) ? 0.0f : _3255);
                        precise float _3270 = _3231 * _2519;
                        float _3275 = mad(_3260, _3262, _3171);
                        precise float _3276 = asfloat(march_k[152]);
                        precise float _3280 = _3269 * _3275;
                        precise float _3285 = asfloat(march_k[153]);
                        precise float _3286 = asfloat(march_k[154]);
                        precise float _3288 = _3209 * _2322;
                        float _3293 = clamp(((_3209 == 0.0f) || (_2322 == 0.0f)) ? 0.0f : _3288, 0.0f, 1.0f);
                        float _3295 = mad(_3285, _3262, _3173);
                        precise float _3298 = _3295 * _3293;
                        float _3302 = ((_3295 == 0.0f) || (_3293 == 0.0f)) ? 0.0f : _3298;
                        precise float _3303 = mad(_3286, _2322, _3232) + mad(mad(_3249.z, _2523, ((_3231 == 0.0f) || (_2519 == 0.0f)) ? 0.0f : _3270), mad(_3276, _3262, _3172), mad(mad(_3249.x, _2520, ((_3229 == 0.0f) || (_2516 == 0.0f)) ? 0.0f : _3264), mad(_3263, _3262, _3170), ((_3269 == 0.0f) || (_3275 == 0.0f)) ? 0.0f : _3280));
                        precise float _3304 = _3302 * _3303;
                        float _3308 = ((_3302 == 0.0f) || (_3303 == 0.0f)) ? 0.0f : _3304;
                        float _3313 = ((asuint(_3308) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _3308);
                        precise float _3314 = _2322 - _3313;
                        float _3318 = mad(_3254, clamp(mad(abs(_3314), _3148.y, _3148.x), 0.0f, 1.0f), _3151);
                        precise float _3319 = _3318 * _3313;
                        float _3323 = ((_3318 == 0.0f) || (_3313 == 0.0f)) ? 0.0f : _3319;
                        uint _3324 = asuint(_3323);
                        _11846 = asuint((((_3130 | _3324) & 2147483647u) == 0u) ? asfloat(_3130 & _3324) : max(asfloat(_3130), _3323));
                    }
                    _3334 = _11846;
                }
                float _3335 = asfloat(_3334);
                float _3340 = clamp(((_3334 & 2147483647u) == 0u) ? _3335 : max(_3335, _3335), 0.0f, 1.0f);
                float _3356 = asfloat(march_k[155]);
                float _3357 = asfloat(march_k[156]);
                float _3358 = asfloat(march_k[157]);
                float _3373 = asfloat(march_k[158]);
                float _3374 = asfloat(march_k[159]);
                float _3375 = asfloat(march_k[160]);
                float _3390 = asfloat(march_k[161]);
                float _3391 = asfloat(march_k[162]);
                float _3392 = asfloat(march_k[163]);
                precise float _3410 = _3373 * _3340;
                bool _3412 = _3340 == 0.0f;
                float _3414 = ((_3373 == 0.0f) || _3412) ? 0.0f : _3410;
                uint _3415 = asuint(_3414);
                precise float _3416 = _3374 * _3340;
                float _3419 = ((_3374 == 0.0f) || _3412) ? 0.0f : _3416;
                uint _3420 = asuint(_3419);
                precise float _3421 = _3375 * _3340;
                float _3424 = ((_3375 == 0.0f) || _3412) ? 0.0f : _3421;
                uint _3425 = asuint(_3424);
                float _3438 = (((_3415 | _3420) & 2147483647u) == 0u) ? asfloat(_3415 & _3420) : max(_3414, _3419);
                uint _3440 = asuint(_3438);
                float _3446 = (((_3440 | _3425) & 2147483647u) == 0u) ? asfloat(_3440 & _3425) : max(_3438, _3424);
                precise float _3447 = _3391 * _3446;
                bool _3449 = _3446 == 0.0f;
                float _3451 = ((_3391 == 0.0f) || _3449) ? 0.0f : _3447;
                precise float _3452 = _3390 * _3446;
                float _3455 = ((_3390 == 0.0f) || _3449) ? 0.0f : _3452;
                precise float _3456 = _3392 * _3446;
                float _3459 = ((_3392 == 0.0f) || _3449) ? 0.0f : _3456;
                precise float _3460 = _3356 * _3446;
                precise float _3465 = _3357 * _3446;
                precise float _3470 = _3451 * _3451;
                precise float _3471 = _3358 * _3446;
                precise float _3476 = _3446 + _2222;
                float _3480 = sqrt(mad(_3459, _3459, mad(_3455, _3455, _3470)));
                precise float _3482 = asfloat(march_k[164]);
                precise float _3483 = _3480 * _3482;
                bool _3484 = _3480 == 0.0f;
                precise float _3489 = asfloat(march_k[165]);
                precise float _3490 = _3480 * _3489;
                precise float _3495 = asfloat(march_k[166]);
                precise float _3496 = _3480 * _3495;
                _3501 = asuint(mad(_3391, _3340, _2197));
                _3502 = asuint(mad(_3390, _3340, _2192));
                _3503 = asuint(mad(_3392, _3340, _2202));
                _3504 = asuint((_3484 || (_3495 == 0.0f)) ? 0.0f : _3496);
                _3505 = asuint(_3480);
                _3506 = asuint((_3484 || (_3489 == 0.0f)) ? 0.0f : _3490);
                _3507 = asuint((_3484 || (_3482 == 0.0f)) ? 0.0f : _3483);
                _3508 = _3425;
                _3509 = _3420;
                _3510 = _3415;
                _3511 = asuint(_3476);
                _3512 = asuint(((_3358 == 0.0f) || _3449) ? 0.0f : _3471);
                _3513 = asuint(((_3356 == 0.0f) || _3449) ? 0.0f : _3460);
                _3514 = asuint(((_3357 == 0.0f) || _3449) ? 0.0f : _3465);
                _3515 = asuint(_3340);
            }
            uint _3516 = march_k[167];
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
            uint _3860;
            if (asfloat(heap_bab(_281).Load((min(((_3516 < _292) ? 1756u : _3516), 2147483584u) >> 2u) << 2u)) > _1752)
            {
                float _3534 = asfloat(march_k[168]);
                float2 _3544 = float2(asfloat(march_k[169]), asfloat(march_k[170]));
                float _3548 = clamp(mad(_1749, _3544.x, _3544.y), 0.0f, 1.0f);
                precise float _3549 = _3534 * _3548;
                float _3553 = ((_3534 == 0.0f) || (_3548 == 0.0f)) ? 0.0f : _3549;
                uint _3616;
                uint _3617;
                if (0.0f < _3553)
                {
                    float3 _3568 = float3(asfloat(march_k[171]), asfloat(march_k[172]), asfloat(march_k[173]));
                    float _3581 = asfloat(march_k[174]);
                    float4 _3599 = heap_tex3d(march_k[513]).SampleLevel(samp3, float3(mad(_3581, _1751, _3568.x), mad(_3581, _1750, _3568.y), mad(_3581, _1752, _3568.z)), 0.0f);
                    precise float _3603 = (-0.5f) + _3599.x;
                    precise float _3604 = (-0.5f) + _3599.y;
                    precise float _3605 = _3603 * _3553;
                    bool _3607 = _3553 == 0.0f;
                    precise float _3611 = _3604 * _3553;
                    _3616 = asuint(((_3603 == 0.0f) || _3607) ? 0.0f : _3605);
                    _3617 = asuint(((_3604 == 0.0f) || _3607) ? 0.0f : _3611);
                }
                else
                {
                    _3616 = 0u;
                    _3617 = 0u;
                }
                float _3618 = asfloat(_3616);
                precise float _3619 = _3618 + _1751;
                precise float _3621 = asfloat(_3617) + _1750;
                precise float _3622 = _3618 + _1752;
                float2 _3633 = float2(asfloat(march_k[175]), asfloat(march_k[176]));
                float2 _3646 = float2(asfloat(march_k[177]), asfloat(march_k[178]));
                uint _3666 = march_k[179];
                precise float _3674 = asfloat(march_k[180]);
                precise float _3678 = asfloat(march_k[181]);
                precise float _3680 = asfloat(march_k[182]);
                float4 _3696 = heap_tex2d(march_k[514]).SampleLevel(samp5, float2(mad(_3633.x, _3619, _3646.x), mad(_3621, _3678, _3674)), 0.0f);
                float _3699 = _3696.y;
                float _3700 = _3696.z;
                precise float _3703 = _3699 - asfloat(heap_bab(_131).Load((min((_130 + 2864u), 2147483584u) >> 2u) << 2u));
                precise float _3704 = _3696.x - _3622;
                precise float _3706 = _3704 * _3680;
                float _3711 = clamp(((_3704 == 0.0f) || (_3680 == 0.0f)) ? 0.0f : _3706, 0.0f, 1.0f);
                uint _3714 = (_1752 < _3703) ? 0u : 1065353216u;
                precise float _3716 = _3711 * _3700;
                float _3720 = ((_3711 == 0.0f) || (_3700 == 0.0f)) ? 0.0f : _3716;
                uint _3721 = (asfloat(heap_bab(_198).Load((min(((_3666 < _211) ? 56u : _3666), 2147483584u) >> 2u) << 2u)) < _1719) ? (((_3622 < _3699) && (0.0f < _3699)) ? 1065353216u : 0u) : _1704;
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
                uint _11845;
                if (0.0f < _3720)
                {
                    float3 _3736 = float3(asfloat(march_k[183]), asfloat(march_k[184]), asfloat(march_k[185]));
                    float _3751 = asfloat(march_k[186]);
                    float _3752 = asfloat(march_k[187]);
                    float _3767 = asfloat(march_k[188]);
                    float _3768 = asfloat(march_k[189]);
                    float _3769 = asfloat(march_k[190]);
                    float3 _3783 = float3(asfloat(march_k[191]), asfloat(march_k[192]), asfloat(march_k[193]));
                    precise float _3787 = _3767 * _3720;
                    bool _3789 = _3720 == 0.0f;
                    float _3791 = ((_3767 == 0.0f) || _3789) ? 0.0f : _3787;
                    uint _3792 = asuint(_3791);
                    precise float _3793 = _3768 * _3720;
                    float _3796 = ((_3768 == 0.0f) || _3789) ? 0.0f : _3793;
                    uint _3797 = asuint(_3796);
                    precise float _3798 = _3769 * _3720;
                    float _3801 = ((_3769 == 0.0f) || _3789) ? 0.0f : _3798;
                    uint _3802 = asuint(_3801);
                    float _3818 = (((_3792 | _3797) & 2147483647u) == 0u) ? asfloat(_3792 & _3797) : max(_3791, _3796);
                    uint _3820 = asuint(_3818);
                    float _3826 = (((_3820 | _3802) & 2147483647u) == 0u) ? asfloat(_3820 & _3802) : max(_3818, _3801);
                    precise float _3837 = _3751 * _3826;
                    bool _3839 = _3826 == 0.0f;
                    precise float _3843 = _3752 * _3826;
                    _11832 = _3721;
                    _11833 = asuint(mad(_3783.y, _3720, asfloat(_3501)));
                    _11834 = asuint(mad(_3783.x, _3720, asfloat(_3502)));
                    _11835 = asuint(mad(_3783.z, _3720, asfloat(_3503)));
                    _11836 = _3802;
                    _11837 = _3714;
                    _11838 = _3797;
                    _11839 = _3792;
                    _11840 = asuint(_3826);
                    _11841 = asuint(mad(_3736.z, _3826, asfloat(_3512)));
                    _11842 = asuint(mad(_3736.x, _3826, asfloat(_3513)));
                    _11843 = asuint(mad(_3736.y, _3826, asfloat(_3514)));
                    _11844 = asuint(((_3752 == 0.0f) || _3839) ? 0.0f : _3843);
                    _11845 = asuint(((_3751 == 0.0f) || _3839) ? 0.0f : _3837);
                }
                else
                {
                    _11832 = _3721;
                    _11833 = _3501;
                    _11834 = _3502;
                    _11835 = _3503;
                    _11836 = 0u;
                    _11837 = _3714;
                    _11838 = 0u;
                    _11839 = 0u;
                    _11840 = 0u;
                    _11841 = _3512;
                    _11842 = _3513;
                    _11843 = _3514;
                    _11844 = 0u;
                    _11845 = 0u;
                }
                _1705 = _11832;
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
                _3860 = _11845;
            }
            else
            {
                _1705 = _1704;
                _3848 = _3501;
                _3849 = _3502;
                _3850 = _3503;
                _3851 = 0u;
                _3852 = 1065353216u;
                _3853 = 0u;
                _3854 = 0u;
                _3855 = 0u;
                _3856 = _3512;
                _3857 = _3513;
                _3858 = _3514;
                _3859 = 0u;
                _3860 = 0u;
            }
            float _3861 = asfloat(_3855);
            precise float _3863 = _3861 + asfloat(_3511);
            uint _3864 = asuint(_3863);
            precise float _3865 = _1749 - _1473;
            precise float _3866 = _734 + _1750;
            precise float _3867 = _733 + _1751;
            precise float _3868 = _3865 * _1643;
            float _3873 = clamp(((_3865 == 0.0f) || (_1643 == 0.0f)) ? 0.0f : _3868, 0.0f, 1.0f);
            precise float _3874 = _735 + _1752;
            uint _3876 = asuint(mad(_2148.y, _3861, ((_2149 == 0.0f) || (_2222 == 0.0f)) ? 0.0f : _2232));
            float4 _3893 = float4(asfloat(march_k[194]), asfloat(march_k[195]), asfloat(march_k[196]), asfloat(march_k[197]));
            float _3898 = asfloat(march_k[198]);
            float _3915 = asfloat(march_k[199]);
            float _3916 = asfloat(march_k[200]);
            float _3917 = asfloat(march_k[201]);
            float _3918 = asfloat(march_k[202]);
            precise float _3919 = _3918 * _3861;
            uint _3924 = asuint(((_3918 == 0.0f) || (_3861 == 0.0f)) ? 0.0f : _3919);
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
            uint _4962;
            if (1.00000011920928955078125f > _3873)
            {
                precise float _3927 = 32.0f * _3873;
                uint _3930 = uint((_3873 == 0.0f) ? 0.0f : _3927);
                uint _3933 = (_3930 << 2u) + (_3930 << 1u);
                uint _3945 = march_k[203];
                uint _3952 = WaveActiveBitOr(heap_tex3du(_3945).Load(int4(uint3(_1138, _1139, 5u + _3933), 0u)).x);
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
                uint _11831;
                if (_3952 == 0u)
                {
                    _11789 = _3848;
                    _11791 = _3849;
                    _11793 = _3850;
                    _11795 = _2188;
                    _11797 = _2183;
                    _11799 = _2178;
                    _11801 = _3508;
                    _11803 = _3509;
                    _11805 = _3510;
                    _11807 = _3851;
                    _11809 = _3853;
                    _11811 = _3854;
                    _11813 = _3876;
                    _11815 = _3856;
                    _11817 = _3857;
                    _11819 = _3858;
                    _11821 = _3859;
                    _11823 = _3860;
                    _11825 = _3924;
                    _11827 = 0u;
                    _11829 = _3864;
                    _11831 = _3864;
                }
                else
                {
                    uint _3954 = firstbithigh(_3952);
                    uint _3958 = firstbitlow(_3952);
                    uint _3959 = 31u - ((_3954 == 4294967295u) ? 4294967295u : (31u - _3954));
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
                    if (_3958 > _3959)
                    {
                        _11788 = _3848;
                        _11790 = _3849;
                        _11792 = _3850;
                        _11794 = _2188;
                        _11796 = _2183;
                        _11798 = _2178;
                        _11800 = _3508;
                        _11802 = _3509;
                        _11804 = _3510;
                        _11806 = _3851;
                        _11808 = _3853;
                        _11810 = _3854;
                        _11812 = _3876;
                        _11814 = _3856;
                        _11816 = _3857;
                        _11818 = _3858;
                        _11820 = _3859;
                        _11822 = _3860;
                        _11824 = _3924;
                        _11826 = 0u;
                        _11828 = _3864;
                        _11830 = _3864;
                    }
                    else
                    {
                        uint _4008;
                        uint _3964;
                        uint _3966;
                        uint _3968;
                        uint _3970;
                        uint _3972;
                        uint _3974;
                        uint _3976;
                        uint _3978;
                        uint _3980;
                        uint _3982;
                        uint _3984;
                        uint _3986;
                        uint _3988;
                        uint _3990;
                        uint _3992;
                        uint _3994;
                        uint _3996;
                        uint _3998;
                        uint _4000;
                        uint _4002;
                        uint _4004;
                        uint _4006;
                        bool _11615;
                        uint _11677;
                        uint _11679;
                        uint _11681;
                        uint _11683;
                        uint _11685;
                        uint _11687;
                        uint _11689;
                        uint _11691;
                        uint _11693;
                        uint _11695;
                        uint _11697;
                        uint _11699;
                        uint _11701;
                        uint _11703;
                        uint _11705;
                        uint _11707;
                        uint _11709;
                        uint _11711;
                        uint _11713;
                        uint _11715;
                        uint _11717;
                        uint _11719;
                        uint _3961 = 0u;
                        uint _3963 = _3848;
                        uint _3965 = _3849;
                        uint _3967 = _3850;
                        uint _3969 = _2188;
                        uint _3971 = _2183;
                        uint _3973 = _2178;
                        uint _3975 = _3508;
                        uint _3977 = _3509;
                        uint _3979 = _3510;
                        uint _3981 = _3851;
                        uint _3983 = _3853;
                        uint _3985 = _3854;
                        uint _3987 = _3876;
                        uint _3989 = _3856;
                        uint _3991 = _3857;
                        uint _3993 = _3858;
                        uint _3995 = _3859;
                        uint _3997 = _3860;
                        uint _3999 = _3924;
                        uint _4001 = 0u;
                        uint _4003 = _3864;
                        uint _4005 = _3864;
                        uint _4007 = _3958;
                        uint _4009;
                        uint _4014;
                        bool _4015;
                        for (;;)
                        {
                            _4009 = WaveReadLaneFirst(_4007);
                            _4014 = WaveActiveBitOr(heap_tex3du(_3945).Load(int4(uint3(_1138, _1139, _4009 + _3933), 0u)).x);
                            _4015 = _4014 == 0u;
                            if (_4015)
                            {
                                _3964 = _3963;
                                _3966 = _3965;
                                _3968 = _3967;
                                _3970 = _3969;
                                _3972 = _3971;
                                _3974 = _3973;
                                _3976 = _3975;
                                _3978 = _3977;
                                _3980 = _3979;
                                _3982 = _3981;
                                _3984 = _3983;
                                _3986 = _3985;
                                _3988 = _3987;
                                _3990 = _3989;
                                _3992 = _3991;
                                _3994 = _3993;
                                _3996 = _3995;
                                _3998 = _3997;
                                _4000 = _3999;
                                _4002 = _4001;
                                _4004 = _4003;
                                _4006 = _4005;
                            }
                            else
                            {
                                uint _4019;
                                uint _4021;
                                uint _4023;
                                uint _4037;
                                uint _4039;
                                uint _4041;
                                uint _4043;
                                uint _4047;
                                uint _4049;
                                uint _4051;
                                uint _4053;
                                uint _4055;
                                uint _4057;
                                uint _4059;
                                uint _4061;
                                uint _4063;
                                uint _4025;
                                uint _4027;
                                uint _4029;
                                uint _4031;
                                uint _4033;
                                uint _4035;
                                uint _4045;
                                bool _11614;
                                bool _11849;
                                uint _4016 = 0u;
                                uint _4018 = _3963;
                                uint _4020 = _3965;
                                uint _4022 = _3967;
                                uint _4024 = _3969;
                                uint _4026 = _3971;
                                uint _4028 = _3973;
                                uint _4030 = _3975;
                                uint _4032 = _3977;
                                uint _4034 = _3979;
                                uint _4036 = _3981;
                                uint _4038 = _3983;
                                uint _4040 = _3985;
                                uint _4042 = _3987;
                                uint _4044 = _3989;
                                uint _4046 = _3991;
                                uint _4048 = _3993;
                                uint _4050 = _3995;
                                uint _4052 = _3997;
                                uint _4054 = _3999;
                                uint _4056 = _4001;
                                uint _4058 = _4003;
                                uint _4060 = _4005;
                                uint _4062 = _4014;
                                uint _4064;
                                uint _4070;
                                uint _4078;
                                float _4093;
                                float _4094;
                                float _4095;
                                float _4098;
                                float _4099;
                                float _4100;
                                uint _4133;
                                uint _4142;
                                uint _4151;
                                uint _4160;
                                uint _4169;
                                float _4200;
                                float _4232;
                                float _4264;
                                bool _4325;
                                float _4346;
                                uint _4347;
                                float _4355;
                                uint _4356;
                                float _4363;
                                uint _4364;
                                for (;;)
                                {
                                    _4064 = WaveReadLaneFirst(_4062);
                                    uint _4066 = firstbitlow(_4064);
                                    uint _4067 = _4066 + (_4009 << 5u);
                                    uint _4069 = _4067 << 1u;
                                    _4070 = _4067 * 9u;
                                    uint _4075 = (_4070 + 2u) << 4u;
                                    uint _4076 = (_4070 + 7u) << 4u;
                                    _4078 = 1u << ((_4066 & 31u) & 31u);
                                    uint _4088 = march_k[204];
                                    float4 _4092 = heap_buf(_4088).Load(min(_4069, 134217727u));
                                    _4093 = _4092.x;
                                    _4094 = _4092.y;
                                    _4095 = _4092.z;
                                    float4 _4097 = heap_buf(_4088).Load(min((_4069 | 1u), 134217727u));
                                    _4098 = _4097.x;
                                    _4099 = _4097.y;
                                    _4100 = _4097.z;
                                    _4133 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4142 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 16u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4151 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 20u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4160 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 24u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    _4169 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 28u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    float _4176 = asfloat(heap_bab(_1079).Load((min((_1078 + (_4076 & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    float _4184 = asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 4u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    float _4192 = asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 8u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    _4200 = asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    _4232 = asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 28u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    _4264 = asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 44u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    float _4288 = asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 56u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4299 = _3867 - asfloat(heap_bab(_1079).Load((min((_1078 + (_4075 & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4300 = _3866 - asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 4u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4301 = _3874 - asfloat(heap_bab(_1079).Load((min((_1078 + ((_4075 + 8u) & 4294967292u)), 2147483584u) >> 2u) << 2u));
                                    precise float _4305 = _4192 * _4299;
                                    bool _4307 = _4299 == 0.0f;
                                    precise float _4310 = _4184 * _4299;
                                    precise float _4314 = _4176 * _4299;
                                    _4325 = ((_4169 >> 2u) & 1u) != 1u;
                                    float _4326 = asfloat(((_4288 < 0.0f) || (_4288 > 0.0f)) ? asuint(_4288) : 953267991u);
                                    precise float _4327 = _4326 + _4326;
                                    float _4328 = mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 40u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4301, mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 24u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4300, ((_4192 == 0.0f) || _4307) ? 0.0f : _4305));
                                    float _4329 = mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 36u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4301, mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 20u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4300, ((_4184 == 0.0f) || _4307) ? 0.0f : _4310));
                                    float _4330 = mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 32u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4301, mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 16u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4300, ((_4176 == 0.0f) || _4307) ? 0.0f : _4314));
                                    precise float _4331 = 1.0f / _4327;
                                    precise float _4333 = 4.0f * _4329;
                                    precise float _4336 = (-0.0f) - _4288;
                                    float _4337 = mad(_4336, _4329, mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 52u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4328, 1.0f));
                                    precise float _4338 = _4337 * _4337;
                                    precise float _4341 = sqrt(mad(_4326, (_4329 == 0.0f) ? 0.0f : _4333, _4338)) - _4337;
                                    precise float _4342 = _4341 * _4331;
                                    _4346 = ((_4341 == 0.0f) || (_4331 == 0.0f)) ? 0.0f : _4342;
                                    _4347 = asuint(_4346);
                                    precise float _4350 = 1.0f / mad(_4346, _4288, 1.0f);
                                    precise float _4351 = _4328 * _4350;
                                    _4355 = ((_4328 == 0.0f) || (_4350 == 0.0f)) ? 0.0f : _4351;
                                    _4356 = asuint(_4355);
                                    precise float _4358 = 1.0f / mad(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 48u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), _4355, mad(_4346, asfloat(heap_bab(_1079).Load((min((_1078 + ((_4076 + 60u) & 4294967292u)), 2147483584u) >> 2u) << 2u)), 1.0f));
                                    precise float _4359 = _4330 * _4358;
                                    _4363 = ((_4330 == 0.0f) || (_4358 == 0.0f)) ? 0.0f : _4359;
                                    _4364 = asuint(_4363);
                                    uint _4373;
                                    uint _4374;
                                    uint _4375;
                                    if (_4325)
                                    {
                                        precise float _4368 = _4346 * _4346;
                                        uint _4372 = asuint(sqrt(mad(_4363, _4363, mad(_4355, _4355, _4368))));
                                        _4373 = _4372;
                                        _4374 = _4372;
                                        _4375 = _4372;
                                    }
                                    else
                                    {
                                        _4373 = 2147483647u & _4356;
                                        _4374 = 2147483647u & _4347;
                                        _4375 = 2147483647u & _4364;
                                    }
                                    _4063 = _4078 ^ _4064;
                                    precise float _4377 = (-0.0f) - asfloat(_4375);
                                    precise float _4381 = (-0.0f) - asfloat(_4374);
                                    precise float _4386 = (-0.0f) - asfloat(_4373);
                                    float2 _4391 = spvUnpackHalf2x16((_4133 >> 16u) & 65535u);
                                    float _4392 = _4391.x;
                                    float _4393 = log2(clamp(mad(_4200, _4377, _4200), 0.0f, 1.0f));
                                    float2 _4397 = spvUnpackHalf2x16(_4133 & 65535u);
                                    float _4398 = _4397.x;
                                    float _4401 = log2(clamp(mad(_4232, _4381, _4232), 0.0f, 1.0f));
                                    float2 _4404 = spvUnpackHalf2x16((_4169 >> 16u) & 65535u);
                                    float _4405 = _4404.x;
                                    float _4415 = log2(clamp(mad(_4264, _4386, _4264), 0.0f, 1.0f));
                                    precise float _4416 = _4392 * _4393;
                                    precise float _4421 = _4398 * _4401;
                                    float _4427 = clamp(exp2(((_4392 == 0.0f) || (_4393 == 0.0f)) ? 0.0f : _4416), 0.0f, 1.0f);
                                    precise float _4428 = _4405 * _4415;
                                    float _4434 = clamp(exp2(((_4398 == 0.0f) || (_4401 == 0.0f)) ? 0.0f : _4421), 0.0f, 1.0f);
                                    float2 _4436 = spvUnpackHalf2x16(_4151 & 65535u);
                                    float _4437 = _4436.x;
                                    precise float _4438 = 0.0039215688593685626983642578125f * _4427;
                                    float _4441 = (_4427 == 0.0f) ? 0.0f : _4438;
                                    float _4443 = clamp(exp2(((_4405 == 0.0f) || (_4415 == 0.0f)) ? 0.0f : _4428), 0.0f, 1.0f);
                                    float2 _4445 = spvUnpackHalf2x16((_4151 >> 16u) & 65535u);
                                    float _4446 = _4445.x;
                                    float _4448 = float(asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((((_4070 + 6u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u))) & 255u);
                                    precise float _4450 = _4441 * _4434;
                                    float _4454 = ((_4441 == 0.0f) || (_4434 == 0.0f)) ? 0.0f : _4450;
                                    precise float _4457 = _4454 * _4443;
                                    float _4461 = ((_4454 == 0.0f) || (_4443 == 0.0f)) ? 0.0f : _4457;
                                    precise float _4463 = _4448 * _4461;
                                    float _4467 = ((_4448 == 0.0f) || (_4461 == 0.0f)) ? 0.0f : _4463;
                                    uint _4469 = (_4070 + 4u) << 4u;
                                    uint _4582;
                                    if ((10000.0f <= _4446) || (0.0f == _4437))
                                    {
                                        _4582 = asuint(_4467);
                                    }
                                    else
                                    {
                                        uint _4478 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + (_4469 & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                        uint _4487 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4469 + 4u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                        uint _4496 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4469 + 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                        precise float _4539 = (-1.0f) + _4467;
                                        float _4541 = clamp(mad(heap_tex3d(march_k[515]).SampleLevel(samp4, float3(mad(spvUnpackHalf2x16((_4478 >> 16u) & 65535u).x, _4363, spvUnpackHalf2x16(_4478 & 65535u).x), mad(spvUnpackHalf2x16((_4496 >> 16u) & 65535u).x, _4346, spvUnpackHalf2x16((_4487 >> 16u) & 65535u).x), mad(spvUnpackHalf2x16(_4496 & 65535u).x, _4355, spvUnpackHalf2x16(_4487 & 65535u).x)), 0.0f).x, _4446, _4437), 0.0f, 1.0f);
                                        precise float _4542 = 1.0f / _4541;
                                        uint _4543 = asuint(_4542);
                                        precise float _4544 = _4539 + _4541;
                                        uint _4548 = (_4543 >> 23u) & 255u;
                                        bool _4553 = _4548 == 255u;
                                        bool _4554 = (_4543 & 8388607u) == 0u;
                                        uint _4560 = _4553 ? 9u : ((_4548 == 0u) ? (_4554 ? 6u : 7u) : 8u);
                                        float _4574 = asfloat((((516u >> (((!_4554) && _4553) ? uint((_4543 & 4194304u) != 0u) : (((_4543 >> 31u) != 0u) ? (11u - _4560) : _4560))) & 1u) != 0u) ? (2147483647u & _4543) : _4543);
                                        precise float _4575 = _4574 * _4544;
                                        _4582 = asuint(clamp(((_4574 == 0.0f) || (_4544 == 0.0f)) ? 0.0f : _4575, 0.0f, 1.0f));
                                    }
                                    float _4586 = asfloat(_4582);
                                    precise float _4587 = _4093 * _4586;
                                    bool _4589 = _4586 == 0.0f;
                                    float _4591 = ((_4093 == 0.0f) || _4589) ? 0.0f : _4587;
                                    uint _4592 = asuint(_4591);
                                    precise float _4594 = _4094 * _4586;
                                    float _4597 = ((_4094 == 0.0f) || _4589) ? 0.0f : _4594;
                                    uint _4598 = asuint(_4597);
                                    precise float _4599 = _4095 * _4586;
                                    float _4602 = ((_4095 == 0.0f) || _4589) ? 0.0f : _4599;
                                    uint _4603 = asuint(_4602);
                                    precise float _4604 = _4098 * _4586;
                                    float _4607 = ((_4098 == 0.0f) || _4589) ? 0.0f : _4604;
                                    precise float _4609 = _4099 * _4586;
                                    float _4612 = ((_4099 == 0.0f) || _4589) ? 0.0f : _4609;
                                    precise float _4614 = _4100 * _4586;
                                    float _4617 = ((_4100 == 0.0f) || _4589) ? 0.0f : _4614;
                                    float _4625 = (((_4592 | _4598) & 2147483647u) == 0u) ? asfloat(_4592 & _4598) : max(_4591, _4597);
                                    uint _4627 = asuint(_4625);
                                    float _4633 = (((_4627 | _4603) & 2147483647u) == 0u) ? asfloat(_4627 & _4603) : max(_4625, _4602);
                                    float2 _4636 = spvUnpackHalf2x16(_4142 & 65535u);
                                    float _4637 = _4636.x;
                                    uint _4653 = asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((((_4070 + 5u) << 4u) | 12u) & 4294967292u)), 2147483584u) >> 2u) << 2u)));
                                    float _4656 = float((_4160 >> 8u) & 255u);
                                    float _4658 = float(_4160 & 255u);
                                    float _4665 = float(((_4169 >> 3u) & 31u) & 255u);
                                    float2 _4667 = spvUnpackHalf2x16((_4160 >> 16u) & 65535u);
                                    float _4668 = _4667.x;
                                    precise float _4669 = 0.0039215688593685626983642578125f * _4658;
                                    float _4671 = (_4658 == 0.0f) ? 0.0f : _4669;
                                    float _4673 = float(((_4169 >> 8u) & 31u) & 255u);
                                    precise float _4674 = 0.0039215688593685626983642578125f * _4656;
                                    float _4676 = (_4656 == 0.0f) ? 0.0f : _4674;
                                    precise float _4677 = _4637 * _4633;
                                    bool _4679 = _4633 == 0.0f;
                                    float _4681 = ((_4637 == 0.0f) || _4679) ? 0.0f : _4677;
                                    precise float _4683 = 0.0322580635547637939453125f * _4665;
                                    float _4686 = (_4665 == 0.0f) ? 0.0f : _4683;
                                    precise float _4687 = _4668 * _4633;
                                    float _4690 = ((_4668 == 0.0f) || _4679) ? 0.0f : _4687;
                                    precise float _4692 = 0.0322580635547637939453125f * _4673;
                                    precise float _4695 = _4676 * _4633;
                                    float _4698 = ((_4676 == 0.0f) || _4679) ? 0.0f : _4695;
                                    precise float _4700 = _4671 * _4633;
                                    float _4703 = ((_4671 == 0.0f) || _4679) ? 0.0f : _4700;
                                    float2 _4707 = spvUnpackHalf2x16(asuint(asfloat(heap_bab(_1079).Load((min((_1078 + ((_4469 + 8u) & 4294967292u)), 2147483584u) >> 2u) << 2u))) & 65535u);
                                    float _4708 = _4707.x;
                                    float2 _4711 = spvUnpackHalf2x16(_4653 & 65535u);
                                    float _4712 = _4711.x;
                                    float2 _4714 = spvUnpackHalf2x16((_4653 >> 16u) & 65535u);
                                    float _4715 = _4714.x;
                                    precise float _4717 = _4712 * _4633;
                                    float _4720 = ((_4712 == 0.0f) || _4679) ? 0.0f : _4717;
                                    precise float _4722 = _4715 * _4633;
                                    float _4725 = ((_4715 == 0.0f) || _4679) ? 0.0f : _4722;
                                    precise float _4727 = _4708 * _4633;
                                    float _4730 = ((_4708 == 0.0f) || _4679) ? 0.0f : _4727;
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
                                    uint _4888;
                                    if ((_4169 & 3u) == 0u)
                                    {
                                        _4025 = _4024;
                                        _4027 = _4026;
                                        _4029 = _4028;
                                        _4031 = _4030;
                                        _4033 = _4032;
                                        _4035 = _4034;
                                        _4045 = _4044;
                                        _4875 = asuint(_4607);
                                        _4876 = asuint(_4612);
                                        _4877 = asuint(_4617);
                                        _4878 = asuint(_4633);
                                        _4879 = _4598;
                                        _4880 = _4603;
                                        _4881 = _4592;
                                        _4882 = asuint(_4681);
                                        _4883 = asuint(_4690);
                                        _4884 = asuint(_4698);
                                        _4885 = asuint(_4703);
                                        _4886 = asuint(_4720);
                                        _4887 = asuint(_4725);
                                        _4888 = asuint(_4730);
                                    }
                                    else
                                    {
                                        precise float _4732 = 1.0f - _4467;
                                        precise float _4734 = _4591 - asfloat(_4040);
                                        precise float _4736 = _4597 - asfloat(_4038);
                                        precise float _4738 = _4602 - asfloat(_4036);
                                        precise float _4740 = _4607 - asfloat(_4020);
                                        precise float _4742 = _4612 - asfloat(_4018);
                                        precise float _4744 = _4617 - asfloat(_4022);
                                        precise float _4746 = _4681 - asfloat(_4060);
                                        precise float _4748 = _4690 - asfloat(_4042);
                                        precise float _4750 = _4698 - asfloat(_4048);
                                        precise float _4752 = _4703 - asfloat(_4046);
                                        precise float _4754 = _4725 - asfloat(_4052);
                                        precise float _4756 = _4720 - asfloat(_4050);
                                        precise float _4758 = _4730 - asfloat(_4054);
                                        precise float _4760 = _4633 - asfloat(_4058);
                                        precise float _4761 = _4734 * _4467;
                                        bool _4763 = _4467 == 0.0f;
                                        precise float _4767 = _4736 * _4467;
                                        precise float _4772 = _4738 * _4467;
                                        float _4777 = asfloat(_4034);
                                        precise float _4778 = _4732 * _4777;
                                        bool _4779 = _4732 == 0.0f;
                                        float _4784 = asfloat(_4032);
                                        precise float _4785 = _4732 * _4784;
                                        float _4790 = asfloat(_4030);
                                        precise float _4791 = _4732 * _4790;
                                        float _4796 = asfloat(_4028);
                                        precise float _4797 = _4732 * _4796;
                                        float _4802 = asfloat(_4026);
                                        precise float _4803 = _4732 * _4802;
                                        float _4808 = asfloat(_4024);
                                        precise float _4809 = _4732 * _4808;
                                        float _4814 = asfloat(_4044);
                                        precise float _4815 = _4732 * _4814;
                                        precise float _4820 = _4740 * _4467;
                                        precise float _4825 = _4742 * _4467;
                                        precise float _4830 = _4744 * _4467;
                                        precise float _4835 = _4746 * _4467;
                                        precise float _4840 = _4748 * _4467;
                                        precise float _4845 = _4750 * _4467;
                                        precise float _4850 = _4752 * _4467;
                                        precise float _4855 = _4754 * _4467;
                                        precise float _4860 = _4756 * _4467;
                                        precise float _4865 = _4758 * _4467;
                                        precise float _4870 = _4760 * _4467;
                                        _4025 = asuint((_4779 || (_4808 == 0.0f)) ? 0.0f : _4809);
                                        _4027 = asuint((_4779 || (_4802 == 0.0f)) ? 0.0f : _4803);
                                        _4029 = asuint((_4779 || (_4796 == 0.0f)) ? 0.0f : _4797);
                                        _4031 = asuint((_4779 || (_4790 == 0.0f)) ? 0.0f : _4791);
                                        _4033 = asuint((_4779 || (_4784 == 0.0f)) ? 0.0f : _4785);
                                        _4035 = asuint((_4779 || (_4777 == 0.0f)) ? 0.0f : _4778);
                                        _4045 = asuint((_4779 || (_4814 == 0.0f)) ? 0.0f : _4815);
                                        _4875 = asuint(((_4740 == 0.0f) || _4763) ? 0.0f : _4820);
                                        _4876 = asuint(((_4742 == 0.0f) || _4763) ? 0.0f : _4825);
                                        _4877 = asuint(((_4744 == 0.0f) || _4763) ? 0.0f : _4830);
                                        _4878 = asuint(((_4760 == 0.0f) || _4763) ? 0.0f : _4870);
                                        _4879 = asuint(((_4736 == 0.0f) || _4763) ? 0.0f : _4767);
                                        _4880 = asuint(((_4738 == 0.0f) || _4763) ? 0.0f : _4772);
                                        _4881 = asuint(((_4734 == 0.0f) || _4763) ? 0.0f : _4761);
                                        _4882 = asuint(((_4746 == 0.0f) || _4763) ? 0.0f : _4835);
                                        _4883 = asuint(((_4748 == 0.0f) || _4763) ? 0.0f : _4840);
                                        _4884 = asuint(((_4750 == 0.0f) || _4763) ? 0.0f : _4845);
                                        _4885 = asuint(((_4752 == 0.0f) || _4763) ? 0.0f : _4850);
                                        _4886 = asuint(((_4756 == 0.0f) || _4763) ? 0.0f : _4860);
                                        _4887 = asuint(((_4754 == 0.0f) || _4763) ? 0.0f : _4855);
                                        _4888 = asuint(((_4758 == 0.0f) || _4763) ? 0.0f : _4865);
                                    }
                                    precise float _4891 = asfloat(_4036) + asfloat(_4880);
                                    _4037 = asuint(_4891);
                                    precise float _4894 = asfloat(_4038) + asfloat(_4879);
                                    _4039 = asuint(_4894);
                                    float _4895 = asfloat(_4056);
                                    precise float _4896 = _4895 - _4686;
                                    precise float _4897 = _4686 - _4895;
                                    precise float _4900 = asfloat(_4040) + asfloat(_4881);
                                    _4041 = asuint(_4900);
                                    precise float _4903 = asfloat(_4050) + asfloat(_4886);
                                    _4051 = asuint(_4903);
                                    precise float _4906 = asfloat(_4052) + asfloat(_4887);
                                    _4053 = asuint(_4906);
                                    precise float _4909 = asfloat(_4054) + asfloat(_4888);
                                    _4055 = asuint(_4909);
                                    precise float _4913 = asfloat(_4048) + asfloat(_4884);
                                    _4049 = asuint(_4913);
                                    precise float _4916 = asfloat(_4046) + asfloat(_4885);
                                    _4047 = asuint(_4916);
                                    precise float _4919 = asfloat(_4060) + asfloat(_4882);
                                    _4061 = asuint(_4919);
                                    precise float _4922 = asfloat(_4042) + asfloat(_4883);
                                    _4043 = asuint(_4922);
                                    precise float _4925 = asfloat(_4022) + asfloat(_4877);
                                    _4023 = asuint(_4925);
                                    precise float _4928 = asfloat(_4018) + asfloat(_4876);
                                    _4019 = asuint(_4928);
                                    precise float _4931 = asfloat(_4020) + asfloat(_4875);
                                    _4021 = asuint(_4931);
                                    precise float _4934 = asfloat(_4878) + asfloat(_4058);
                                    _4059 = asuint(_4934);
                                    _4057 = asuint(mad(mad((_4673 == 0.0f) ? 0.0f : _4692, _4896, _4897), _4467, _4895));
                                    if (_4064 == _4078)
                                    {
                                        _11849 = false;
                                        _11614 = false;
                                        break;
                                    }
                                    else
                                    {
                                        uint _4017 = _4016 + 1u;
                                        if (_4017 < 4096u)
                                        {
                                            _4016 = _4017;
                                            _4018 = _4019;
                                            _4020 = _4021;
                                            _4022 = _4023;
                                            _4024 = _4025;
                                            _4026 = _4027;
                                            _4028 = _4029;
                                            _4030 = _4031;
                                            _4032 = _4033;
                                            _4034 = _4035;
                                            _4036 = _4037;
                                            _4038 = _4039;
                                            _4040 = _4041;
                                            _4042 = _4043;
                                            _4044 = _4045;
                                            _4046 = _4047;
                                            _4048 = _4049;
                                            _4050 = _4051;
                                            _4052 = _4053;
                                            _4054 = _4055;
                                            _4056 = _4057;
                                            _4058 = _4059;
                                            _4060 = _4061;
                                            _4062 = _4063;
                                            continue;
                                        }
                                        else
                                        {
                                            _11849 = true;
                                            _11614 = true;
                                            break;
                                        }
                                    }
                                }
                                if (_11614)
                                {
                                    _11615 = _11849;
                                    _11677 = _801;
                                    _11679 = _801;
                                    _11681 = _801;
                                    _11683 = _801;
                                    _11685 = _801;
                                    _11687 = _801;
                                    _11689 = _801;
                                    _11691 = _801;
                                    _11693 = _801;
                                    _11695 = _801;
                                    _11697 = _801;
                                    _11699 = _801;
                                    _11701 = _801;
                                    _11703 = _801;
                                    _11705 = _801;
                                    _11707 = _801;
                                    _11709 = _801;
                                    _11711 = _801;
                                    _11713 = _801;
                                    _11715 = _801;
                                    _11717 = _801;
                                    _11719 = _801;
                                    break;
                                }
                                _3964 = _4019;
                                _3966 = _4021;
                                _3968 = _4023;
                                _3970 = _4025;
                                _3972 = _4027;
                                _3974 = _4029;
                                _3976 = _4031;
                                _3978 = _4033;
                                _3980 = _4035;
                                _3982 = _4037;
                                _3984 = _4039;
                                _3986 = _4041;
                                _3988 = _4043;
                                _3990 = _4045;
                                _3992 = _4047;
                                _3994 = _4049;
                                _3996 = _4051;
                                _3998 = _4053;
                                _4000 = _4055;
                                _4002 = _4057;
                                _4004 = _4059;
                                _4006 = _4061;
                            }
                            _4008 = _4009 + 1u;
                            if (_4008 > _3959)
                            {
                                _11615 = false;
                                _11677 = _3964;
                                _11679 = _3966;
                                _11681 = _3968;
                                _11683 = _3970;
                                _11685 = _3972;
                                _11687 = _3974;
                                _11689 = _3976;
                                _11691 = _3978;
                                _11693 = _3980;
                                _11695 = _3982;
                                _11697 = _3984;
                                _11699 = _3986;
                                _11701 = _3988;
                                _11703 = _3990;
                                _11705 = _3992;
                                _11707 = _3994;
                                _11709 = _3996;
                                _11711 = _3998;
                                _11713 = _4000;
                                _11715 = _4002;
                                _11717 = _4004;
                                _11719 = _4006;
                                break;
                            }
                            else
                            {
                                uint _3962 = _3961 + 1u;
                                if (_3962 < 4096u)
                                {
                                    _3961 = _3962;
                                    _3963 = _3964;
                                    _3965 = _3966;
                                    _3967 = _3968;
                                    _3969 = _3970;
                                    _3971 = _3972;
                                    _3973 = _3974;
                                    _3975 = _3976;
                                    _3977 = _3978;
                                    _3979 = _3980;
                                    _3981 = _3982;
                                    _3983 = _3984;
                                    _3985 = _3986;
                                    _3987 = _3988;
                                    _3989 = _3990;
                                    _3991 = _3992;
                                    _3993 = _3994;
                                    _3995 = _3996;
                                    _3997 = _3998;
                                    _3999 = _4000;
                                    _4001 = _4002;
                                    _4003 = _4004;
                                    _4005 = _4006;
                                    _4007 = _4008;
                                    continue;
                                }
                                else
                                {
                                    _11615 = true;
                                    _11677 = _3964;
                                    _11679 = _3966;
                                    _11681 = _3968;
                                    _11683 = _3970;
                                    _11685 = _3972;
                                    _11687 = _3974;
                                    _11689 = _3976;
                                    _11691 = _3978;
                                    _11693 = _3980;
                                    _11695 = _3982;
                                    _11697 = _3984;
                                    _11699 = _3986;
                                    _11701 = _3988;
                                    _11703 = _3990;
                                    _11705 = _3992;
                                    _11707 = _3994;
                                    _11709 = _3996;
                                    _11711 = _3998;
                                    _11713 = _4000;
                                    _11715 = _4002;
                                    _11717 = _4004;
                                    _11719 = _4006;
                                    break;
                                }
                            }
                        }
                        if (_11615)
                        {
                            _11611 = false;
                            _11631 = _801;
                            _11633 = _801;
                            _11635 = _801;
                            _11637 = _801;
                            _11639 = _801;
                            _11641 = _801;
                            _11643 = _801;
                            _11645 = _801;
                            _11647 = _801;
                            _11649 = _801;
                            _11651 = _801;
                            _11653 = _801;
                            _11655 = _801;
                            _11657 = _801;
                            _11659 = _801;
                            _11661 = _801;
                            _11663 = _801;
                            _11665 = _801;
                            _11667 = _801;
                            _11669 = _801;
                            _11671 = _801;
                            _11673 = _801;
                            _11675 = _801;
                            break;
                        }
                        _11788 = _11677;
                        _11790 = _11679;
                        _11792 = _11681;
                        _11794 = _11683;
                        _11796 = _11685;
                        _11798 = _11687;
                        _11800 = _11689;
                        _11802 = _11691;
                        _11804 = _11693;
                        _11806 = _11695;
                        _11808 = _11697;
                        _11810 = _11699;
                        _11812 = _11701;
                        _11814 = _11703;
                        _11816 = _11705;
                        _11818 = _11707;
                        _11820 = _11709;
                        _11822 = _11711;
                        _11824 = _11713;
                        _11826 = _11715;
                        _11828 = _11717;
                        _11830 = _11719;
                    }
                    _11789 = _11788;
                    _11791 = _11790;
                    _11793 = _11792;
                    _11795 = _11794;
                    _11797 = _11796;
                    _11799 = _11798;
                    _11801 = _11800;
                    _11803 = _11802;
                    _11805 = _11804;
                    _11807 = _11806;
                    _11809 = _11808;
                    _11811 = _11810;
                    _11813 = _11812;
                    _11815 = _11814;
                    _11817 = _11816;
                    _11819 = _11818;
                    _11821 = _11820;
                    _11823 = _11822;
                    _11825 = _11824;
                    _11827 = _11826;
                    _11829 = _11828;
                    _11831 = _11830;
                }
                _4941 = _11789;
                _4942 = _11791;
                _4943 = _11793;
                _4944 = _11795;
                _4945 = _11797;
                _4946 = _11799;
                _4947 = _11801;
                _4948 = _11803;
                _4949 = _11805;
                _4950 = _11807;
                _4951 = _11809;
                _4952 = _11811;
                _4953 = _11813;
                _4954 = _11815;
                _4955 = _11817;
                _4956 = _11819;
                _4957 = _11821;
                _4958 = _11823;
                _4959 = _11825;
                _4960 = _11827;
                _4961 = _11829;
                _4962 = _11831;
            }
            else
            {
                _4941 = _3848;
                _4942 = _3849;
                _4943 = _3850;
                _4944 = _2188;
                _4945 = _2183;
                _4946 = _2178;
                _4947 = _3508;
                _4948 = _3509;
                _4949 = _3510;
                _4950 = _3851;
                _4951 = _3853;
                _4952 = _3854;
                _4953 = _3876;
                _4954 = _3856;
                _4955 = _3857;
                _4956 = _3858;
                _4957 = _3859;
                _4958 = _3860;
                _4959 = _3924;
                _4960 = 0u;
                _4961 = _3864;
                _4962 = _3864;
            }
            float _4963 = asfloat(_4961);
            bool _4964 = 0.0f < _4963;
            precise float _4965 = 1.0f / _4963;
            float _4966 = _4964 ? _4965 : _4963;
            float _4967 = asfloat(_4953);
            precise float _4968 = _4966 * _4967;
            bool _4969 = _4966 == 0.0f;
            float _4973 = _4964 ? ((_4969 || (_4967 == 0.0f)) ? 0.0f : _4968) : _4967;
            float _4974 = asfloat(_4962);
            precise float _4975 = _4966 * _4974;
            float _4979 = _4964 ? ((_4969 || (_4974 == 0.0f)) ? 0.0f : _4975) : 1.0f;
            uint _4980 = asuint(_4979);
            float _4981 = asfloat(_4959);
            precise float _4982 = _4966 * _4981;
            float _4986 = _4964 ? ((_4969 || (_4981 == 0.0f)) ? 0.0f : _4982) : _4981;
            float _4987 = asfloat(_4958);
            precise float _4988 = _4966 * _4987;
            float _4992 = _4964 ? ((_4969 || (_4987 == 0.0f)) ? 0.0f : _4988) : _4987;
            float _4993 = asfloat(_4957);
            precise float _4994 = _4966 * _4993;
            float _4998 = _4964 ? ((_4969 || (_4993 == 0.0f)) ? 0.0f : _4994) : _4993;
            float _4999 = asfloat(_4955);
            precise float _5000 = _4966 * _4999;
            float _5004 = _4964 ? ((_4969 || (_4999 == 0.0f)) ? 0.0f : _5000) : _4999;
            float _5005 = asfloat(_4956);
            precise float _5006 = _4966 * _5005;
            float _5010 = _4964 ? ((_4969 || (_5005 == 0.0f)) ? 0.0f : _5006) : _5005;
            float _5011 = asfloat(_4954);
            precise float _5012 = _4966 * _5011;
            float _5016 = _4964 ? ((_4969 || (_5011 == 0.0f)) ? 0.0f : _5012) : _5011;
            float _5018 = clamp(mad(_3893.x, _1719, _3893.y), 0.0f, 1.0f);
            uint _5285;
            uint _5286;
            uint _5287;
            uint _5288;
            uint _5289;
            if (1.0f > _5018)
            {
                uint _11782;
                uint _11783;
                uint _11784;
                uint _11785;
                uint _11786;
                uint _11787;
                if (((0.0f < _4998) || (0.0f > _4998)) ? (!((0.0f < _4992) || (0.0f > _4992))) : true)
                {
                    _11782 = _4941;
                    _11783 = _4942;
                    _11784 = _4943;
                    _11785 = _4950;
                    _11786 = _4951;
                    _11787 = _4952;
                }
                else
                {
                    precise float _5028 = 1.0f / _4998;
                    float _5041 = asfloat(march_k[205]);
                    float _5042 = asfloat(march_k[206]);
                    precise float _5043 = _5041 * _1751;
                    bool _5044 = march_k[207] != 0u;
                    float _5046 = (_5044 || _1758) ? 0.0f : _5043;
                    precise float _5048 = _5041 * _1750;
                    float _5050 = (_5044 || _1754) ? 0.0f : _5048;
                    precise float _5052 = _5042 * _1752;
                    float _5056 = ((_5042 == 0.0f) || (_1752 == 0.0f)) ? 0.0f : _5052;
                    precise float _5065 = _3915 * _4986;
                    bool _5067 = _4986 == 0.0f;
                    float _5069 = ((_3915 == 0.0f) || _5067) ? 0.0f : _5065;
                    uint _5071 = march_k[208];
                    precise float _5077 = asfloat(march_k[209]);
                    precise float _5079 = _3916 * _4986;
                    float _5082 = ((_3916 == 0.0f) || _5067) ? 0.0f : _5079;
                    precise float _5089 = _3917 * _4986;
                    float _5092 = ((_3917 == 0.0f) || _5067) ? 0.0f : _5089;
                    precise float _5094 = _5077 * _5069;
                    bool _5095 = march_k[210] != 0u;
                    bool _5096 = _5069 == 0.0f;
                    uint _5100 = march_k[211];
                    precise float _5106 = _5077 * _5082;
                    bool _5107 = _5082 == 0.0f;
                    precise float _5111 = (-0.0f) - ((_5095 || _5096) ? 0.0f : _5094);
                    precise float _5119 = _5077 * _5092;
                    bool _5120 = _5092 == 0.0f;
                    precise float _5124 = _3898 * _5069;
                    bool _5125 = march_k[212] != 0u;
                    uint _5129 = march_k[213];
                    precise float _5135 = _3898 * _5082;
                    precise float _5139 = _3898 * _5092;
                    precise float _5148 = (-0.0f) - ((_5125 || _5096) ? 0.0f : _5124);
                    precise float _5151 = (-0.0f) - ((_5095 || _5107) ? 0.0f : _5106);
                    uint _5154 = march_k[214];
                    precise float _5160 = (-0.0f) - ((_5125 || _5107) ? 0.0f : _5135);
                    precise float _5163 = (-0.0f) - ((_5095 || _5120) ? 0.0f : _5119);
                    precise float _5171 = (-0.0f) - ((_5125 || _5120) ? 0.0f : _5139);
                    uint _5176 = march_k[215];
                    uint _5196 = march_k[216];
                    uint _5216 = march_k[217];
                    float4 _5221 = heap_tex3d(_5216).SampleLevel(samp4, float3(mad(asfloat(_78[(_5071 > 74u) ? 74u : _5071]), _4986, mad(_5046, 4.0f, _5148)), mad(asfloat(_78[(_5100 > 74u) ? 74u : _5100]), _4986, mad(_5050, 4.0f, _5160)), mad(asfloat(_78[(_5129 > 74u) ? 74u : _5129]), _4986, mad(_5056, 4.0f, _5171))), 0.0f);
                    float _5223 = _5221.x;
                    precise float _5227 = _5223 - _4992;
                    precise float _5228 = heap_tex3d(_5216).SampleLevel(samp4, float3(mad(asfloat(_78[(_5154 > 74u) ? 74u : _5154]), _4986, mad(_5046, 4.0f, _5111)), mad(asfloat(_78[(_5176 > 74u) ? 74u : _5176]), _4986, mad(_5050, 4.0f, _5151)), mad(asfloat(_78[(_5196 > 74u) ? 74u : _5196]), _4986, mad(_5056, 4.0f, _5163))), 0.0f).x - _5223;
                    float _5229 = mad(_3898, _5228, _5227);
                    precise float _5230 = _5229 * _5028;
                    float _5235 = clamp(((_5229 == 0.0f) || (_5028 == 0.0f)) ? 0.0f : _5230, 0.0f, 1.0f);
                    precise float _5236 = _5235 * _5235;
                    precise float _5237 = (-2.0f) * _5235;
                    precise float _5238 = _5237 + 3.0f;
                    precise float _5240 = _5236 * _5238;
                    precise float _5245 = (-0.0f) - _5236;
                    float _5247 = mad(mad(_5245, _5238, 1.0f), _5018, ((_5236 == 0.0f) || (_5238 == 0.0f)) ? 0.0f : _5240);
                    float _5248 = asfloat(_4952);
                    precise float _5249 = _5247 * _5248;
                    bool _5250 = _5247 == 0.0f;
                    float _5255 = asfloat(_4951);
                    precise float _5256 = _5247 * _5255;
                    float _5261 = asfloat(_4950);
                    precise float _5262 = _5247 * _5261;
                    float _5267 = asfloat(_4942);
                    precise float _5268 = _5247 * _5267;
                    float _5273 = asfloat(_4941);
                    precise float _5274 = _5247 * _5273;
                    float _5279 = asfloat(_4943);
                    precise float _5280 = _5247 * _5279;
                    _11782 = asuint((_5250 || (_5273 == 0.0f)) ? 0.0f : _5274);
                    _11783 = asuint((_5250 || (_5267 == 0.0f)) ? 0.0f : _5268);
                    _11784 = asuint((_5250 || (_5279 == 0.0f)) ? 0.0f : _5280);
                    _11785 = asuint((_5250 || (_5261 == 0.0f)) ? 0.0f : _5262);
                    _11786 = asuint((_5250 || (_5255 == 0.0f)) ? 0.0f : _5256);
                    _11787 = asuint((_5250 || (_5248 == 0.0f)) ? 0.0f : _5249);
                }
                _5285 = _11782;
                _5286 = _11783;
                _5287 = _11784;
                _5288 = _11785;
                _5289 = _11786;
                _1718 = _11787;
            }
            else
            {
                _5285 = _4941;
                _5286 = _4942;
                _5287 = _4943;
                _5288 = _4950;
                _5289 = _4951;
                _1718 = _4952;
            }
            float4 _5323 = float4(asfloat(march_k[218]), asfloat(march_k[219]), asfloat(march_k[220]), asfloat(march_k[221]));
            float _5324 = asfloat(march_k[222]);
            float4 _5343 = float4(asfloat(march_k[223]), asfloat(march_k[224]), asfloat(march_k[225]), asfloat(march_k[226]));
            float _5344 = asfloat(march_k[227]);
            float4 _5364 = float4(asfloat(march_k[228]), asfloat(march_k[229]), asfloat(march_k[230]), asfloat(march_k[231]));
            float _5365 = asfloat(march_k[232]);
            precise float _5369 = _5324 * _3867;
            bool _5371 = _3867 == 0.0f;
            precise float _5374 = _5344 * _3867;
            precise float _5378 = _5365 * _3867;
            precise float _5388 = _5323.w + mad(_5323.z, _3874, mad(_5323.y, _3866, ((_5324 == 0.0f) || _5371) ? 0.0f : _5369));
            precise float _5389 = _5343.w + mad(_5343.z, _3874, mad(_5343.y, _3866, ((_5344 == 0.0f) || _5371) ? 0.0f : _5374));
            precise float _5390 = _5364.w + mad(_5364.z, _3874, mad(_5364.y, _3866, ((_5365 == 0.0f) || _5371) ? 0.0f : _5378));
            float _5391 = mad(_5388, 2.0f, -1.0f);
            float _5393 = mad(_5389, 2.0f, -1.0f);
            uint _5399 = 2147483647u & asuint(_5391);
            uint _5400 = 2147483647u & asuint(_5393);
            uint _5440;
            uint _5441;
            uint _5442;
            uint _5443;
            if ((abs(_5393) > 1.0f) || (abs(_5391) > 1.0f))
            {
                _5440 = 1065353216u;
                _5441 = 0u;
                _5442 = 0u;
                _5443 = 0u;
            }
            else
            {
                float4 _5415 = heap_tex2d(march_k[516]).SampleLevel(samp0, float2(_5388, _5389), 1.0f);
                precise float _5432 = (-0.89999997615814208984375f) + ((((_5399 | _5400) & 2147483647u) == 0u) ? asfloat(_5399 & _5400) : max(asfloat(_5399), asfloat(_5400)));
                precise float _5434 = 10.0f * _5432;
                _5440 = asuint(clamp((_5432 == 0.0f) ? 0.0f : _5434, 0.0f, 1.0f));
                _5441 = asuint(_5415.x);
                _5442 = asuint(_5415.y);
                _5443 = asuint(_5415.z);
            }
            precise float _5446 = (-0.0f) - asfloat(_5441);
            float _5447 = mad(asfloat(_5442), _5390, _5446);
            float _5452 = ((asuint(_5447) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5447);
            uint _5456 = _5443 | asuint(_5452);
            float _5460 = ((_5456 & 2147483647u) == 0u) ? asfloat(_5456) : min(asfloat(_5443), _5452);
            precise float _5461 = (-1.44269502162933349609375f) * _5460;
            float3 _5475 = float3(asfloat(march_k[233]), asfloat(march_k[234]), asfloat(march_k[235]));
            float4 _5489 = float4(asfloat(march_k[236]), asfloat(march_k[237]), asfloat(march_k[238]), asfloat(march_k[239]));
            precise float _5503 = _5475.y + exp2((_5460 == 0.0f) ? 0.0f : _5461);
            float _5506 = clamp(mad(_1719, _5489.z, _5489.w), 0.0f, 1.0f);
            bool _5507 = march_k[240] != 0u;
            float _5512 = clamp(((asuint(_5503) & 2147483647u) == 0u) ? _5503 : max(_5503, _5503), 0.0f, 1.0f);
            precise float _5513 = 1.0f - _5503;
            float _5514 = clamp(_5513, 0.0f, 1.0f);
            precise float _5515 = _5506 * _4979;
            bool _5517 = _4979 == 0.0f;
            float _5519 = ((_5506 == 0.0f) || _5517) ? 0.0f : _5515;
            uint _5520 = asuint(_5519);
            precise float _5521 = _5475.z - _5512;
            float _5522 = asfloat(_5440);
            precise float _5523 = _5514 * _5522;
            float _5528 = mad(_5521, _5522, _5512);
            uint _7046;
            uint _7047;
            uint _7048;
            uint _7049;
            uint _7050;
            uint _7051;
            if (_5507)
            {
                _7046 = 1065353216u;
                _7047 = 1065353216u;
                _7048 = 1065353216u;
                _7049 = _5520;
                _7050 = _5520;
                _7051 = _5520;
            }
            else
            {
                uint _11751;
                uint _11754;
                uint _11757;
                uint _11760;
                uint _11763;
                uint _11766;
                if (_1318 > _1742)
                {
                    precise float _5530 = (-16.0f) + _1719;
                    precise float _5532 = 0.071428574621677398681640625f * _5530;
                    uint _5598 = march_k[241];
                    precise float _5609 = asfloat(march_k[242]);
                    precise float _5610 = _1235 * _5609;
                    bool _5614 = march_k[243] != 0u;
                    precise float _5616 = asfloat(march_k[244]);
                    precise float _5619 = asfloat(march_k[245]);
                    precise float _5620 = asfloat(march_k[246]);
                    float _5621 = mad(_1243, _5620, mad(_1239, _5616, (_1377 || (_5609 == 0.0f)) ? 0.0f : _5610));
                    float _5634 = asfloat(march_k[247]);
                    float _5635 = asfloat(march_k[248]);
                    float _5636 = asfloat(march_k[249]);
                    float _5650 = asfloat(march_k[250]);
                    float _5651 = asfloat(march_k[251]);
                    float _5652 = asfloat(march_k[252]);
                    float _5666 = asfloat(march_k[253]);
                    float _5667 = asfloat(march_k[254]);
                    float _5668 = asfloat(march_k[255]);
                    precise float _5669 = _5621 * _5621;
                    precise float _5675 = asfloat(march_k[256]);
                    precise float _5676 = (-0.0f) - mad(mad(_5669, -0.698131024837493896484375f, -0.872663974761962890625f), _5621, 1.57079637050628662109375f);
                    precise float _5677 = 0.3183098733425140380859375f * _5676;
                    precise float _5681 = ((_5676 == 0.0f) ? 0.0f : _5677) + 1.0f;
                    float _5682 = clamp(_5681, 0.0f, 1.0f);
                    precise float _5683 = _5634 * _3867;
                    bool _5684 = march_k[257] != 0u;
                    precise float _5687 = _5635 * _3867;
                    bool _5688 = march_k[258] != 0u;
                    precise float _5691 = _5636 * _3867;
                    bool _5692 = march_k[259] != 0u;
#ifndef LARP_GATHER_CASCADES
                    float _5713 = asfloat(march_k[260]);
                    float _5714 = asfloat(march_k[261]);
                    float _5715 = asfloat(march_k[262]);
                    float _5729 = asfloat(march_k[263]);
                    float _5730 = asfloat(march_k[264]);
                    float _5731 = asfloat(march_k[265]);
                    float _5745 = asfloat(march_k[266]);
                    float _5746 = asfloat(march_k[267]);
                    float _5747 = asfloat(march_k[268]);
                    float _5761 = asfloat(march_k[269]);
                    float _5762 = asfloat(march_k[270]);
                    float _5763 = asfloat(march_k[271]);
                    float _5778 = asfloat(march_k[272]);
                    uint _5779 = march_k[273];
                    float _5780 = asfloat(march_k[274]);
                    uint _5781 = march_k[275];
                    float _5782 = asfloat(march_k[276]);
                    uint _5783 = march_k[277];
                    float _5797 = asfloat(march_k[278]);
                    float _5798 = asfloat(march_k[279]);
                    float _5799 = asfloat(march_k[280]);
                    float _5814 = asfloat(march_k[281]);
                    float _5815 = asfloat(march_k[282]);
                    float _5816 = asfloat(march_k[283]);
                    float _5830 = asfloat(march_k[284]);
                    float _5831 = asfloat(march_k[285]);
                    float _5832 = asfloat(march_k[286]);
#endif
                    precise float _5833 = (-0.0f) - _5682;
                    float _5835 = mad(_5666, _3874, mad(_5650, _3866, (_5684 || _5371) ? 0.0f : _5683));
                    float _5836 = mad(_5667, _3874, mad(_5651, _3866, (_5688 || _5371) ? 0.0f : _5687));
                    float _5837 = mad(_5668, _3874, mad(_5652, _3866, (_5692 || _5371) ? 0.0f : _5691));
                    float _5839 = round(mad(mad(_5833, _5675, -1.0f), clamp((_5530 == 0.0f) ? 0.0f : _5532, 0.0f, 1.0f), mad(_5682, _5675, 2.0f)));
                    uint _5840 = asuint(_5839);
                    float _5847 = (((1065353216u | _5840) & 2147483647u) == 0u) ? asfloat(1065353216u & _5840) : max(1.0f, _5839);
#ifdef LARP_GATHER_CASCADES
                    uint shadowR, shadowG, shadowB;
                    if (!gather_shadow_terms(
                        _1189, _1719, _1740, _5847, _4980,
                        _608, _609, _610, _733, _734, _735,
                        _837, _839, _884,
                        _5634, _5635, _5636, _5650, _5651, _5652,
                        _5666, _5667, _5668, _5684, _5688, _5692,
                        _5835, _5836, _5837,
                        shadowR, shadowG, shadowB))
                    {
                        _11611 = false;
                        _11631 = _801;
                        _11633 = _801;
                        _11635 = _801;
                        _11637 = _801;
                        _11639 = _801;
                        _11641 = _801;
                        _11643 = _801;
                        _11645 = _801;
                        _11647 = _801;
                        _11649 = _801;
                        _11651 = _801;
                        _11653 = _801;
                        _11655 = _801;
                        _11657 = _801;
                        _11659 = _801;
                        _11661 = _801;
                        _11663 = _801;
                        _11665 = _801;
                        _11667 = _801;
                        _11669 = _801;
                        _11671 = _801;
                        _11673 = _801;
                        _11675 = _801;
                        break;
                    }
                    _11751 = shadowR;
                    _11754 = shadowG;
                    _11757 = shadowB;
                    _11760 = shadowG;
                    _11763 = shadowR;
                    _11766 = shadowB;
#else
                    float _5849 = mad(_5713, _5835, _5778);
                    float _5851 = mad(_5714, _5836, _5780);
                    float _5853 = mad(_5715, _5837, _5782);
                    float _5855 = abs(_5849);
                    float _5856 = abs(_5851);
                    uint _5858 = asuint(_5855);
                    uint _5859 = asuint(_5856);
                    float _5865 = (((_5858 | _5859) & 2147483647u) == 0u) ? asfloat(_5858 & _5859) : max(_5855, _5856);
                    uint _5866 = asuint(_5865);
                    uint _5889;
                    if (_5598 == 0u)
                    {
                        _5889 = _5866;
                    }
                    else
                    {
                        precise float _5867 = (-0.5f) + _5853;
                        precise float _5869 = (-0.4000000059604644775390625f) + abs(_5867);
                        float _5875 = ((asuint(_5869) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5869);
                        precise float _5876 = 5.000000476837158203125f * _5875;
                        float _5879 = (_5875 == 0.0f) ? 0.0f : _5876;
                        uint _5880 = asuint(_5879);
                        _5889 = asuint((((_5880 | _5866) & 2147483647u) == 0u) ? asfloat(_5880 & _5866) : max(_5879, _5865));
                    }
                    uint _5904;
                    if (_5619 > asfloat(_5889))
                    {
                        uint _5892 = march_k[287];
                        _5904 = (asuint(asfloat(heap_bab(_281).Load((min(((_5892 < _292) ? 1324u : _5892), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                    }
                    else
                    {
                        _5904 = 8u;
                    }
                    float _5905 = mad(_5729, _5835, _5797);
                    float _5907 = mad(_5730, _5836, _5798);
                    float _5909 = mad(_5731, _5837, _5799);
                    float _5911 = abs(_5905);
                    float _5912 = abs(_5907);
                    uint _5914 = asuint(_5911);
                    uint _5915 = asuint(_5912);
                    float _5921 = (((_5914 | _5915) & 2147483647u) == 0u) ? asfloat(_5914 & _5915) : max(_5911, _5912);
                    uint _5922 = asuint(_5921);
                    uint _5943;
                    if (_5614)
                    {
                        precise float _5923 = (-0.5f) + _5909;
                        precise float _5925 = (-0.4000000059604644775390625f) + abs(_5923);
                        float _5930 = ((asuint(_5925) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5925);
                        precise float _5931 = 5.000000476837158203125f * _5930;
                        float _5933 = (_5930 == 0.0f) ? 0.0f : _5931;
                        uint _5934 = asuint(_5933);
                        _5943 = asuint((((_5934 | _5922) & 2147483647u) == 0u) ? asfloat(_5934 & _5922) : max(_5933, _5921));
                    }
                    else
                    {
                        _5943 = _5922;
                    }
                    uint _5947 = (_5619 > asfloat(_5943)) ? (2u | _5904) : _5904;
                    float _5948 = mad(_5745, _5835, _5814);
                    float _5950 = mad(_5746, _5836, _5815);
                    float _5952 = mad(_5747, _5837, _5816);
                    float _5954 = abs(_5948);
                    float _5955 = abs(_5950);
                    uint _5957 = asuint(_5954);
                    uint _5958 = asuint(_5955);
                    float _5964 = (((_5957 | _5958) & 2147483647u) == 0u) ? asfloat(_5957 & _5958) : max(_5954, _5955);
                    uint _5965 = asuint(_5964);
                    uint _5986;
                    if (_5614)
                    {
                        precise float _5966 = (-0.5f) + _5952;
                        precise float _5968 = (-0.4000000059604644775390625f) + abs(_5966);
                        float _5973 = ((asuint(_5968) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _5968);
                        precise float _5974 = 5.000000476837158203125f * _5973;
                        float _5976 = (_5973 == 0.0f) ? 0.0f : _5974;
                        uint _5977 = asuint(_5976);
                        _5986 = asuint((((_5977 | _5965) & 2147483647u) == 0u) ? asfloat(_5977 & _5965) : max(_5976, _5964));
                    }
                    else
                    {
                        _5986 = _5965;
                    }
                    float _5991 = mad(_5762, _5836, _5831);
                    float _5993 = mad(_5761, _5835, _5830);
                    float _5995 = mad(_5763, _5837, _5832);
                    float _5997 = abs(_5993);
                    float _5998 = abs(_5991);
                    uint _6000 = asuint(_5997);
                    uint _6001 = asuint(_5998);
                    float _6007 = (((_6000 | _6001) & 2147483647u) == 0u) ? asfloat(_6000 & _6001) : max(_5997, _5998);
                    uint _6008 = asuint(_6007);
                    uint _6029;
                    if (_5614)
                    {
                        precise float _6009 = (-0.5f) + _5995;
                        precise float _6011 = (-0.4000000059604644775390625f) + abs(_6009);
                        float _6016 = ((asuint(_6011) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6011);
                        precise float _6017 = 5.000000476837158203125f * _6016;
                        float _6019 = (_6016 == 0.0f) ? 0.0f : _6017;
                        uint _6020 = asuint(_6019);
                        _6029 = asuint((((_6020 | _6008) & 2147483647u) == 0u) ? asfloat(_6020 & _6008) : max(_6019, _6007));
                    }
                    else
                    {
                        _6029 = _6008;
                    }
                    uint _6030 = firstbitlow((_5619 > asfloat(_5986)) ? (4u | _5947) : _5947);
                    bool _6031 = 1u == _6030;
                    bool _6032 = 2u == _6030;
                    bool _6033 = 3u == _6030;
                    precise float _6038 = 0.5f + float(int(_6030));
                    uint _6041 = _6032 ? asuint(_5952) : (_6031 ? asuint(_5909) : asuint(_5853));
                    uint _6043 = _6033 ? asuint(_5993) : (_6032 ? asuint(_5948) : (_6031 ? asuint(_5905) : asuint(_5849)));
                    uint _6044 = _6033 ? asuint(_5995) : _6041;
                    precise float _6046 = _6038 + asfloat(_6033 ? asuint(_5991) : (_6032 ? asuint(_5950) : (_6031 ? asuint(_5907) : asuint(_5851))));
                    precise float _6048 = 0.5f + asfloat(_6043);
                    uint _6049 = asuint(_6048);
                    precise float _6050 = 0.25f * _6046;
                    float _6052 = (_6046 == 0.0f) ? 0.0f : _6050;
                    uint _6053 = asuint(_6052);
                    bool _6054 = 1.0f < _5847;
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
                    uint _6912;
                    if (_6054)
                    {
                        precise float _6055 = _1740 + _1719;
                        precise float _6059 = 1.0f / _5847;
                        precise float _6062 = _733 + mad(_1719, _608, _884);
                        precise float _6064 = _734 + mad(_1719, _609, _837);
                        precise float _6065 = _733 + mad(_6055, _608, _884);
                        precise float _6066 = _734 + mad(_6055, _609, _837);
                        precise float _6067 = _735 + mad(_6055, _610, _839);
                        precise float _6068 = _735 + mad(_1719, _610, _839);
                        precise float _6069 = _1189 * _6059;
                        bool _6071 = _6059 == 0.0f;
                        float _6073 = ((_1189 == 0.0f) || _6071) ? 0.0f : _6069;
                        precise float _6074 = _5634 * _6062;
                        bool _6075 = _6062 == 0.0f;
                        precise float _6078 = _5635 * _6062;
                        precise float _6081 = _5636 * _6062;
                        precise float _6084 = _5634 * _6065;
                        bool _6085 = _6065 == 0.0f;
                        precise float _6088 = _5635 * _6065;
                        precise float _6091 = _5636 * _6065;
                        float _6100 = mad(_5666, _6068, mad(_5650, _6064, (_5684 || _6075) ? 0.0f : _6074));
                        float _6102 = mad(_5667, _6068, mad(_5651, _6064, (_5688 || _6075) ? 0.0f : _6078));
                        precise float _6104 = (-1.0f) + _1189;
                        float _6106 = mad(_5668, _6068, mad(_5652, _6064, (_5692 || _6075) ? 0.0f : _6081));
                        precise float _6107 = mad(_5666, _6067, mad(_5650, _6066, (_5684 || _6085) ? 0.0f : _6084)) - _6100;
                        uint _6108 = asuint(_6107);
                        precise float _6109 = mad(_5667, _6067, mad(_5651, _6066, (_5688 || _6085) ? 0.0f : _6088)) - _6102;
                        precise float _6110 = _6104 + _5847;
                        uint _6111 = asuint(_6110);
                        precise float _6112 = mad(_5668, _6067, mad(_5652, _6066, (_5692 || _6085) ? 0.0f : _6091)) - _6106;
                        float _6113 = mad(_6073, _6107, _6100);
                        uint _6114 = asuint(_6113);
                        float _6115 = mad(_6073, _6109, _6102);
                        precise float _6116 = _6110 * _6059;
                        float _6119 = ((_6110 == 0.0f) || _6071) ? 0.0f : _6116;
                        float _6120 = mad(_6073, _6112, _6106);
                        uint _6121 = asuint(_6120);
                        float _6122 = mad(_5713, _6113, _5778);
                        float _6124 = mad(_5714, _6115, _5780);
                        float _6126 = mad(_6119, _6107, _6100);
                        float _6127 = mad(_6119, _6109, _6102);
                        float _6128 = mad(_6119, _6112, _6106);
                        float _6129 = mad(_5715, _6120, _5782);
                        float _6131 = abs(_6122);
                        float _6132 = abs(_6124);
                        uint _6134 = asuint(_6131);
                        uint _6135 = asuint(_6132);
                        float _6141 = (((_6134 | _6135) & 2147483647u) == 0u) ? asfloat(_6134 & _6135) : max(_6131, _6132);
                        uint _6142 = asuint(_6141);
                        uint _6163;
                        if (_5614)
                        {
                            precise float _6143 = (-0.5f) + _6129;
                            precise float _6145 = (-0.4000000059604644775390625f) + abs(_6143);
                            float _6150 = ((asuint(_6145) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6145);
                            precise float _6151 = 5.000000476837158203125f * _6150;
                            float _6153 = (_6150 == 0.0f) ? 0.0f : _6151;
                            uint _6154 = asuint(_6153);
                            _6163 = asuint((((_6154 | _6142) & 2147483647u) == 0u) ? asfloat(_6154 & _6142) : max(_6153, _6141));
                        }
                        else
                        {
                            _6163 = _6142;
                        }
                        uint _6177;
                        if (_5619 > asfloat(_6163))
                        {
                            uint _6166 = march_k[288];
                            _6177 = (asuint(asfloat(heap_bab(_281).Load((min(((_6166 < _292) ? 1324u : _6166), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                        }
                        else
                        {
                            _6177 = 8u;
                        }
                        float _6178 = mad(_5729, _6113, _5797);
                        float _6180 = mad(_5730, _6115, _5798);
                        float _6182 = mad(_5731, _6120, _5799);
                        float _6184 = abs(_6178);
                        float _6185 = abs(_6180);
                        uint _6187 = asuint(_6184);
                        uint _6188 = asuint(_6185);
                        float _6194 = (((_6187 | _6188) & 2147483647u) == 0u) ? asfloat(_6187 & _6188) : max(_6184, _6185);
                        uint _6195 = asuint(_6194);
                        uint _6216;
                        if (_5614)
                        {
                            precise float _6196 = (-0.5f) + _6182;
                            precise float _6198 = (-0.4000000059604644775390625f) + abs(_6196);
                            float _6203 = ((asuint(_6198) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6198);
                            precise float _6204 = 5.000000476837158203125f * _6203;
                            float _6206 = (_6203 == 0.0f) ? 0.0f : _6204;
                            uint _6207 = asuint(_6206);
                            _6216 = asuint((((_6207 | _6195) & 2147483647u) == 0u) ? asfloat(_6207 & _6195) : max(_6206, _6194));
                        }
                        else
                        {
                            _6216 = _6195;
                        }
                        uint _6220 = (_5619 > asfloat(_6216)) ? (2u | _6177) : _6177;
                        float _6221 = mad(_5745, _6113, _5814);
                        float _6223 = mad(_5746, _6115, _5815);
                        float _6225 = mad(_5747, _6120, _5816);
                        float _6227 = abs(_6221);
                        float _6228 = abs(_6223);
                        uint _6230 = asuint(_6227);
                        uint _6231 = asuint(_6228);
                        float _6237 = (((_6230 | _6231) & 2147483647u) == 0u) ? asfloat(_6230 & _6231) : max(_6227, _6228);
                        uint _6238 = asuint(_6237);
                        uint _6259;
                        if (_5614)
                        {
                            precise float _6239 = (-0.5f) + _6225;
                            precise float _6241 = (-0.4000000059604644775390625f) + abs(_6239);
                            float _6246 = ((asuint(_6241) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6241);
                            precise float _6247 = 5.000000476837158203125f * _6246;
                            float _6249 = (_6246 == 0.0f) ? 0.0f : _6247;
                            uint _6250 = asuint(_6249);
                            _6259 = asuint((((_6250 | _6238) & 2147483647u) == 0u) ? asfloat(_6250 & _6238) : max(_6249, _6237));
                        }
                        else
                        {
                            _6259 = _6238;
                        }
                        float _6264 = mad(_5761, _6113, _5830);
                        float _6266 = mad(_5762, _6115, _5831);
                        float _6268 = mad(_5763, _6120, _5832);
                        float _6270 = abs(_6264);
                        float _6271 = abs(_6266);
                        uint _6273 = asuint(_6270);
                        uint _6274 = asuint(_6271);
                        float _6280 = (((_6273 | _6274) & 2147483647u) == 0u) ? asfloat(_6273 & _6274) : max(_6270, _6271);
                        uint _6281 = asuint(_6280);
                        uint _6302;
                        if (_5614)
                        {
                            precise float _6282 = (-0.5f) + _6268;
                            precise float _6284 = (-0.4000000059604644775390625f) + abs(_6282);
                            float _6289 = ((asuint(_6284) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6284);
                            precise float _6290 = 5.000000476837158203125f * _6289;
                            float _6292 = (_6289 == 0.0f) ? 0.0f : _6290;
                            uint _6293 = asuint(_6292);
                            _6302 = asuint((((_6293 | _6281) & 2147483647u) == 0u) ? asfloat(_6293 & _6281) : max(_6292, _6280));
                        }
                        else
                        {
                            _6302 = _6281;
                        }
                        uint _6303 = firstbitlow((_5619 > asfloat(_6259)) ? (4u | _6220) : _6220);
                        bool _6304 = 1u == _6303;
                        bool _6305 = 2u == _6303;
                        bool _6306 = 3u == _6303;
                        precise float _6313 = 0.5f + float(int(_6303));
                        float _6317 = mad(_5713, _6126, _5778);
                        float _6319 = mad(_5714, _6127, _5780);
                        precise float _6322 = _6313 + asfloat(_6306 ? asuint(_6266) : (_6305 ? asuint(_6223) : (_6304 ? asuint(_6180) : asuint(_6124))));
                        float _6324 = mad(_5715, _6128, _5782);
                        precise float _6327 = 0.5f + asfloat(_6306 ? asuint(_6264) : (_6305 ? asuint(_6221) : (_6304 ? asuint(_6178) : asuint(_6122))));
                        float _6328 = abs(_6317);
                        float _6329 = abs(_6319);
                        uint _6331 = asuint(_6328);
                        uint _6332 = asuint(_6329);
                        float _6338 = (((_6331 | _6332) & 2147483647u) == 0u) ? asfloat(_6331 & _6332) : max(_6328, _6329);
                        uint _6339 = asuint(_6338);
                        precise float _6340 = 0.25f * _6322;
                        float _6342 = (_6322 == 0.0f) ? 0.0f : _6340;
                        uint _6363;
                        if (_5614)
                        {
                            precise float _6343 = (-0.5f) + _6324;
                            precise float _6345 = (-0.4000000059604644775390625f) + abs(_6343);
                            float _6350 = ((asuint(_6345) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6345);
                            precise float _6351 = 5.000000476837158203125f * _6350;
                            float _6353 = (_6350 == 0.0f) ? 0.0f : _6351;
                            uint _6354 = asuint(_6353);
                            _6363 = asuint((((_6354 | _6339) & 2147483647u) == 0u) ? asfloat(_6354 & _6339) : max(_6353, _6338));
                        }
                        else
                        {
                            _6363 = _6339;
                        }
                        uint _6377;
                        if (_5619 > asfloat(_6363))
                        {
                            uint _6366 = march_k[289];
                            _6377 = (asuint(asfloat(heap_bab(_281).Load((min(((_6366 < _292) ? 1324u : _6366), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                        }
                        else
                        {
                            _6377 = 8u;
                        }
                        float _6378 = mad(_5729, _6126, _5797);
                        float _6380 = mad(_5730, _6127, _5798);
                        float _6382 = mad(_5731, _6128, _5799);
                        float _6384 = abs(_6378);
                        float _6385 = abs(_6380);
                        uint _6387 = asuint(_6384);
                        uint _6388 = asuint(_6385);
                        float _6394 = (((_6387 | _6388) & 2147483647u) == 0u) ? asfloat(_6387 & _6388) : max(_6384, _6385);
                        uint _6395 = asuint(_6394);
                        uint _6416;
                        if (_5614)
                        {
                            precise float _6396 = (-0.5f) + _6382;
                            precise float _6398 = (-0.4000000059604644775390625f) + abs(_6396);
                            float _6403 = ((asuint(_6398) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6398);
                            precise float _6404 = 5.000000476837158203125f * _6403;
                            float _6406 = (_6403 == 0.0f) ? 0.0f : _6404;
                            uint _6407 = asuint(_6406);
                            _6416 = asuint((((_6407 | _6395) & 2147483647u) == 0u) ? asfloat(_6407 & _6395) : max(_6406, _6394));
                        }
                        else
                        {
                            _6416 = _6395;
                        }
                        uint _6420 = (_5619 > asfloat(_6416)) ? (2u | _6377) : _6377;
                        float _6421 = mad(_5745, _6126, _5814);
                        float _6423 = mad(_5746, _6127, _5815);
                        float _6425 = mad(_5747, _6128, _5816);
                        float _6427 = abs(_6421);
                        float _6428 = abs(_6423);
                        uint _6430 = asuint(_6427);
                        uint _6431 = asuint(_6428);
                        float _6437 = (((_6430 | _6431) & 2147483647u) == 0u) ? asfloat(_6430 & _6431) : max(_6427, _6428);
                        uint _6438 = asuint(_6437);
                        uint _6459;
                        if (_5614)
                        {
                            precise float _6439 = (-0.5f) + _6425;
                            precise float _6441 = (-0.4000000059604644775390625f) + abs(_6439);
                            float _6446 = ((asuint(_6441) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6441);
                            precise float _6447 = 5.000000476837158203125f * _6446;
                            float _6449 = (_6446 == 0.0f) ? 0.0f : _6447;
                            uint _6450 = asuint(_6449);
                            _6459 = asuint((((_6450 | _6438) & 2147483647u) == 0u) ? asfloat(_6450 & _6438) : max(_6449, _6437));
                        }
                        else
                        {
                            _6459 = _6438;
                        }
                        float _6463 = asfloat(_6306 ? asuint(_6268) : (_6305 ? asuint(_6225) : (_6304 ? asuint(_6182) : asuint(_6129))));
                        bool _6464 = 1.0f < _6463;
                        bool _6466 = 0.0f > _6463;
                        uint _6467 = firstbitlow((_5619 > asfloat(_6459)) ? (4u | _6420) : _6420);
                        bool _6468 = 1u == _6467;
                        bool _6469 = 2u == _6467;
                        bool _6470 = 3u == _6467;
                        precise float _6481 = 0.5f + float(int(_6467));
                        uint _6486 = _6470 ? asuint(mad(_5761, _6126, _5830)) : (_6469 ? asuint(_6421) : (_6468 ? asuint(_6378) : asuint(_6317)));
                        precise float _6488 = _6481 + asfloat(_6470 ? asuint(mad(_5762, _6127, _5831)) : (_6469 ? asuint(_6423) : (_6468 ? asuint(_6380) : asuint(_6319))));
                        uint _6489 = _6470 ? asuint(mad(_5763, _6128, _5832)) : (_6469 ? asuint(_6425) : (_6468 ? asuint(_6382) : asuint(_6324)));
                        precise float _6491 = 0.5f + asfloat(_6486);
                        precise float _6492 = 0.25f * _6488;
                        float _6494 = (_6488 == 0.0f) ? 0.0f : _6492;
                        bool _6496 = _6466 ? false : (!_6464);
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
                        uint _11781;
                        if (4294967295u == (_6496 ? (((abs(asfloat(_6496 ? (_6306 ? _6302 : (_6496 ? (_6305 ? _6259 : (_6496 ? (_6304 ? _6216 : _6163) : _6486)) : _6486)) : _6486)) <= 0.5f) && (_6466 ? false : (_6464 ? false : true))) ? 4294967295u : 0u) : 0u))
                        {
                            uint _6554;
                            uint _6555;
                            uint _6556;
                            if (heap_tex2d(march_k[517]).SampleLevel(samp6, float2(_6048, _6052), 0.0f).x < asfloat(_6044))
                            {
                                float4 _6546 = heap_tex2d(march_k[518]).SampleLevel(samp0, float2(_6048, _6052), 0.0f);
                                _6554 = asuint(_6546.x);
                                _6555 = asuint(_6546.y);
                                _6556 = asuint(_6546.z);
                            }
                            else
                            {
                                _6554 = 1065353216u;
                                _6555 = 1065353216u;
                                _6556 = 1065353216u;
                            }
                            precise float _6557 = (-1.0f) + _5847;
                            bool _6559 = 1.0f < _6557;
                            uint _6569 = march_k[290];
                            uint _6580 = asuint(heap_tex2d(_6569).SampleCmpLevelZero(samp7, float2(_6327, _6342), _6463).xxxx.x);
                            bool _6581 = _6303 == _6467;
                            uint _6632;
                            uint _6633;
                            uint _6634;
                            uint _6635;
                            uint _6636;
                            uint _6637;
                            if (_6581)
                            {
                                uint _6618;
                                uint _6619;
                                uint _6620;
                                uint _6621;
                                uint _6622;
                                if (_6559)
                                {
                                    bool _11617;
                                    uint _6582 = 0u;
                                    uint _6584 = 1065353216u;
                                    uint _6586 = _6580;
                                    uint _6585;
                                    uint _6587;
                                    uint _6593;
                                    uint _6605;
                                    uint _6607;
                                    bool _6616;
                                    for (;;)
                                    {
                                        precise float _6588 = 1.0f / _6557;
                                        precise float _6589 = _6488 - _6322;
                                        precise float _6590 = _6491 - _6327;
                                        precise float _6592 = asfloat(_6489) - _6463;
                                        _6593 = asuint(_6592);
                                        precise float _6594 = 0.25f * _6589;
                                        float _6597 = asfloat(_6584);
                                        precise float _6598 = _6597 * _6588;
                                        float _6602 = ((_6597 == 0.0f) || (_6588 == 0.0f)) ? 0.0f : _6598;
                                        precise float _6603 = 1.0f + _6597;
                                        _6585 = asuint(_6603);
                                        float _6604 = mad(_6602, _6590, _6327);
                                        _6605 = asuint(_6604);
                                        float _6606 = mad((_6589 == 0.0f) ? 0.0f : _6594, _6602, _6342);
                                        _6607 = asuint(_6606);
                                        precise float _6615 = heap_tex2d(_6569).SampleCmpLevelZero(samp7, float2(_6604, _6606), mad(_6602, _6592, _6463)).xxxx.x + asfloat(_6586);
                                        _6587 = asuint(_6615);
                                        _6616 = _6603 >= _6557;
                                        if (_6616)
                                        {
                                            _11617 = false;
                                            break;
                                        }
                                        else
                                        {
                                            uint _6583 = _6582 + 1u;
                                            if (_6583 < 4096u)
                                            {
                                                _6582 = _6583;
                                                _6584 = _6585;
                                                _6586 = _6587;
                                                continue;
                                            }
                                            else
                                            {
                                                _11617 = true;
                                                break;
                                            }
                                        }
                                    }
                                    if (_11617)
                                    {
                                        _11611 = false;
                                        _11631 = _801;
                                        _11633 = _801;
                                        _11635 = _801;
                                        _11637 = _801;
                                        _11639 = _801;
                                        _11641 = _801;
                                        _11643 = _801;
                                        _11645 = _801;
                                        _11647 = _801;
                                        _11649 = _801;
                                        _11651 = _801;
                                        _11653 = _801;
                                        _11655 = _801;
                                        _11657 = _801;
                                        _11659 = _801;
                                        _11661 = _801;
                                        _11663 = _801;
                                        _11665 = _801;
                                        _11667 = _801;
                                        _11669 = _801;
                                        _11671 = _801;
                                        _11673 = _801;
                                        _11675 = _801;
                                        break;
                                    }
                                    _6618 = _6607;
                                    _6619 = _6605;
                                    _6620 = _6593;
                                    _6621 = _6585;
                                    _6622 = _6587;
                                }
                                else
                                {
                                    _6618 = _5781;
                                    _6619 = _5783;
                                    _6620 = _6114;
                                    _6621 = _6111;
                                    _6622 = _6580;
                                }
                                precise float _6630 = heap_tex2d(_6569).SampleCmpLevelZero(samp7, float2(_6491, _6494), asfloat(_6489)).xxxx.x + asfloat(_6622);
                                _6632 = asuint(_6630);
                                _6633 = _6618;
                                _6634 = _6619;
                                _6635 = _6620;
                                _6636 = _6621;
                                _6637 = _6622;
                            }
                            else
                            {
                                _6632 = _5779;
                                _6633 = _5781;
                                _6634 = _5783;
                                _6635 = _6114;
                                _6636 = _6111;
                                _6637 = _6580;
                            }
                            uint _6867;
                            uint _6868;
                            uint _6869;
                            if (_6581)
                            {
                                _6867 = _6632;
                                _6868 = _6637;
                                _6869 = _6044;
                            }
                            else
                            {
                                uint _6856;
                                uint _6857;
                                if (_6559)
                                {
                                    uint _6641;
                                    uint _6643;
                                    uint _6851;
                                    bool _11619;
                                    uint _6638 = 0u;
                                    uint _6640 = _6637;
                                    uint _6642 = 1065353216u;
                                    float _6651;
                                    float _6671;
                                    float _6672;
                                    float _6673;
                                    uint _6676;
                                    uint _6679;
                                    float _6681;
                                    uint _6682;
                                    float _6693;
                                    uint _6694;
                                    for (;;)
                                    {
                                        precise float _6645 = asfloat(_6636) - _1189;
                                        precise float _6646 = 1.0f / _6557;
                                        precise float _6647 = _6645 * _6059;
                                        float _6650 = ((_6645 == 0.0f) || _6071) ? 0.0f : _6647;
                                        _6651 = asfloat(_6642);
                                        precise float _6652 = _6651 * _6646;
                                        float _6656 = ((_6651 == 0.0f) || (_6646 == 0.0f)) ? 0.0f : _6652;
                                        precise float _6657 = _6107 * _6650;
                                        bool _6659 = _6650 == 0.0f;
                                        precise float _6662 = _6109 * _6650;
                                        precise float _6666 = _6112 * _6650;
                                        _6671 = mad(_6656, ((_6107 == 0.0f) || _6659) ? 0.0f : _6657, asfloat(_6635));
                                        _6672 = mad(_6656, ((_6109 == 0.0f) || _6659) ? 0.0f : _6662, _6115);
                                        _6673 = mad(_6656, ((_6112 == 0.0f) || _6659) ? 0.0f : _6666, _6120);
                                        float _6675 = mad(_5713, _6671, asfloat(_6632));
                                        _6676 = asuint(_6675);
                                        float _6678 = mad(_5714, _6672, asfloat(_6633));
                                        _6679 = asuint(_6678);
                                        _6681 = mad(_5715, _6673, asfloat(_6634));
                                        _6682 = asuint(_6681);
                                        float _6683 = abs(_6675);
                                        float _6684 = abs(_6678);
                                        uint _6686 = asuint(_6683);
                                        uint _6687 = asuint(_6684);
                                        _6693 = (((_6686 | _6687) & 2147483647u) == 0u) ? asfloat(_6686 & _6687) : max(_6683, _6684);
                                        _6694 = asuint(_6693);
                                        uint _6715;
                                        if (_5614)
                                        {
                                            precise float _6695 = (-0.5f) + _6681;
                                            precise float _6697 = (-0.4000000059604644775390625f) + abs(_6695);
                                            float _6702 = ((asuint(_6697) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6697);
                                            precise float _6703 = 5.000000476837158203125f * _6702;
                                            float _6705 = (_6702 == 0.0f) ? 0.0f : _6703;
                                            uint _6706 = asuint(_6705);
                                            _6715 = asuint((((_6706 | _6694) & 2147483647u) == 0u) ? asfloat(_6706 & _6694) : max(_6705, _6693));
                                        }
                                        else
                                        {
                                            _6715 = _6694;
                                        }
                                        uint _6729;
                                        if (_5619 > asfloat(_6715))
                                        {
                                            uint _6718 = march_k[291];
                                            _6729 = (asuint(asfloat(heap_bab(_281).Load((min(((_6718 < _292) ? 1324u : _6718), 2147483584u) >> 2u) << 2u))) == 1065353216u) ? 9u : 8u;
                                        }
                                        else
                                        {
                                            _6729 = 8u;
                                        }
                                        float _6730 = mad(_5729, _6671, _5797);
                                        float _6732 = mad(_5730, _6672, _5798);
                                        float _6734 = mad(_5731, _6673, _5799);
                                        float _6736 = abs(_6730);
                                        float _6737 = abs(_6732);
                                        uint _6739 = asuint(_6736);
                                        uint _6740 = asuint(_6737);
                                        float _6746 = (((_6739 | _6740) & 2147483647u) == 0u) ? asfloat(_6739 & _6740) : max(_6736, _6737);
                                        uint _6747 = asuint(_6746);
                                        uint _6768;
                                        if (_5614)
                                        {
                                            precise float _6748 = (-0.5f) + _6734;
                                            precise float _6750 = (-0.4000000059604644775390625f) + abs(_6748);
                                            float _6755 = ((asuint(_6750) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6750);
                                            precise float _6756 = 5.000000476837158203125f * _6755;
                                            float _6758 = (_6755 == 0.0f) ? 0.0f : _6756;
                                            uint _6759 = asuint(_6758);
                                            _6768 = asuint((((_6759 | _6747) & 2147483647u) == 0u) ? asfloat(_6759 & _6747) : max(_6758, _6746));
                                        }
                                        else
                                        {
                                            _6768 = _6747;
                                        }
                                        uint _6772 = (_5619 > asfloat(_6768)) ? (2u | _6729) : _6729;
                                        float _6773 = mad(_5745, _6671, _5814);
                                        float _6775 = mad(_5746, _6672, _5815);
                                        float _6777 = mad(_5747, _6673, _5816);
                                        float _6779 = abs(_6773);
                                        float _6780 = abs(_6775);
                                        uint _6782 = asuint(_6779);
                                        uint _6783 = asuint(_6780);
                                        float _6789 = (((_6782 | _6783) & 2147483647u) == 0u) ? asfloat(_6782 & _6783) : max(_6779, _6780);
                                        uint _6790 = asuint(_6789);
                                        uint _6811;
                                        if (_5614)
                                        {
                                            precise float _6791 = (-0.5f) + _6777;
                                            precise float _6793 = (-0.4000000059604644775390625f) + abs(_6791);
                                            float _6798 = ((asuint(_6793) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _6793);
                                            precise float _6799 = 5.000000476837158203125f * _6798;
                                            float _6801 = (_6798 == 0.0f) ? 0.0f : _6799;
                                            uint _6802 = asuint(_6801);
                                            _6811 = asuint((((_6802 | _6790) & 2147483647u) == 0u) ? asfloat(_6802 & _6790) : max(_6801, _6789));
                                        }
                                        else
                                        {
                                            _6811 = _6790;
                                        }
                                        precise float _6816 = 1.0f + _6651;
                                        _6643 = asuint(_6816);
                                        uint _6817 = firstbitlow((_5619 > asfloat(_6811)) ? (4u | _6772) : _6772);
                                        bool _6818 = 1u == _6817;
                                        bool _6819 = 2u == _6817;
                                        bool _6820 = 3u == _6817;
                                        precise float _6831 = 0.5f + float(int(_6817));
                                        precise float _6838 = _6831 + asfloat(_6820 ? asuint(mad(_5762, _6672, _5831)) : (_6819 ? asuint(_6775) : (_6818 ? asuint(_6732) : _6679)));
                                        precise float _6841 = 0.5f + asfloat(_6820 ? asuint(mad(_5761, _6671, _5830)) : (_6819 ? asuint(_6773) : (_6818 ? asuint(_6730) : _6676)));
                                        precise float _6842 = 0.25f * _6838;
                                        float4 _6849 = heap_tex2d(_6569).SampleCmpLevelZero(samp7, float2(_6841, (_6838 == 0.0f) ? 0.0f : _6842), asfloat(_6820 ? asuint(mad(_5763, _6673, _5832)) : (_6819 ? asuint(_6777) : (_6818 ? asuint(_6734) : _6682)))).xxxx;
                                        float _6850 = _6849.x;
                                        _6851 = asuint(_6850);
                                        precise float _6853 = _6850 + asfloat(_6640);
                                        _6641 = asuint(_6853);
                                        if (_6816 >= _6557)
                                        {
                                            _11619 = false;
                                            break;
                                        }
                                        else
                                        {
                                            uint _6639 = _6638 + 1u;
                                            if (_6639 < 4096u)
                                            {
                                                _6638 = _6639;
                                                _6640 = _6641;
                                                _6642 = _6643;
                                                continue;
                                            }
                                            else
                                            {
                                                _11619 = true;
                                                break;
                                            }
                                        }
                                    }
                                    if (_11619)
                                    {
                                        _11611 = false;
                                        _11631 = _801;
                                        _11633 = _801;
                                        _11635 = _801;
                                        _11637 = _801;
                                        _11639 = _801;
                                        _11641 = _801;
                                        _11643 = _801;
                                        _11645 = _801;
                                        _11647 = _801;
                                        _11649 = _801;
                                        _11651 = _801;
                                        _11653 = _801;
                                        _11655 = _801;
                                        _11657 = _801;
                                        _11659 = _801;
                                        _11661 = _801;
                                        _11663 = _801;
                                        _11665 = _801;
                                        _11667 = _801;
                                        _11669 = _801;
                                        _11671 = _801;
                                        _11673 = _801;
                                        _11675 = _801;
                                        break;
                                    }
                                    _6856 = _6641;
                                    _6857 = _6851;
                                }
                                else
                                {
                                    _6856 = _6637;
                                    _6857 = _6044;
                                }
                                precise float _6865 = heap_tex2d(_6569).SampleCmpLevelZero(samp7, float2(_6491, _6494), asfloat(_6489)).xxxx.x + asfloat(_6856);
                                _6867 = asuint(_6865);
                                _6868 = _6856;
                                _6869 = _6857;
                            }
                            float _6870 = asfloat(_6867);
                            precise float _6871 = _6870 * _6059;
                            float _6874 = ((_6870 == 0.0f) || _6071) ? 0.0f : _6871;
                            float _6875 = asfloat(_6554);
                            precise float _6876 = _6874 * _6875;
                            bool _6877 = _6874 == 0.0f;
                            uint _6881 = asuint((_6877 || (_6875 == 0.0f)) ? 0.0f : _6876);
                            float _6882 = asfloat(_6555);
                            precise float _6883 = _6874 * _6882;
                            uint _6887 = asuint((_6877 || (_6882 == 0.0f)) ? 0.0f : _6883);
                            float _6888 = asfloat(_6556);
                            precise float _6889 = _6874 * _6888;
                            uint _6893 = asuint((_6877 || (_6888 == 0.0f)) ? 0.0f : _6889);
                            _11770 = _6881;
                            _11771 = _6887;
                            _11772 = _6893;
                            _11773 = _6887;
                            _11774 = _6881;
                            _11775 = _6893;
                            _11776 = _6636;
                            _11777 = _6108;
                            _11778 = _6121;
                            _11779 = _6868;
                            _11780 = asuint(_6557);
                            _11781 = _6869;
                        }
                        else
                        {
                            _11770 = _4980;
                            _11771 = _4980;
                            _11772 = _4980;
                            _11773 = _4980;
                            _11774 = _4980;
                            _11775 = _4980;
                            _11776 = _6111;
                            _11777 = _6108;
                            _11778 = _6121;
                            _11779 = _6049;
                            _11780 = _6053;
                            _11781 = _6044;
                        }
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
                        _6912 = _11781;
                    }
                    else
                    {
                        _6901 = _5889;
                        _6902 = _6041;
                        _6903 = _6043;
                        _6904 = asuint(_5847);
                        _6905 = _5779;
                        _6906 = _5781;
                        _6907 = _5943;
                        _6908 = _6029;
                        _6909 = _5986;
                        _6910 = _6049;
                        _6911 = _6053;
                        _6912 = _6044;
                    }
                    uint _11750;
                    uint _11753;
                    uint _11756;
                    uint _11759;
                    uint _11762;
                    uint _11765;
                    if (_6054)
                    {
                        _11750 = _6901;
                        _11753 = _6902;
                        _11756 = _6903;
                        _11759 = _6904;
                        _11762 = _6905;
                        _11765 = _6906;
                    }
                    else
                    {
                        float _6913 = asfloat(_6912);
                        bool _6914 = 0.0f > _6913;
                        bool _6915 = 1.0f < _6913;
                        bool _6917 = _6915 ? false : (!_6914);
                        uint _11749;
                        uint _11752;
                        uint _11755;
                        uint _11758;
                        uint _11761;
                        uint _11764;
                        if (4294967295u == (_6917 ? (((abs(asfloat(_6917 ? (_6033 ? _6908 : (_6917 ? (_6032 ? _6909 : (_6917 ? (_6031 ? _6907 : _6901) : _6901)) : _6901)) : _6901)) <= 0.5f) && (_6915 ? false : (_6914 ? false : true))) ? 4294967295u : 0u) : 0u))
                        {
                            float _6947 = asfloat(_6910);
                            float _6948 = asfloat(_6911);
                            float4 _6950 = heap_tex2d(march_k[519]).SampleLevel(samp6, float2(_6947, _6948), 0.0f);
                            uint _7037;
                            uint _7038;
                            uint _7039;
                            if (_6913 <= _6950.y)
                            {
                                uint _6993;
                                uint _6994;
                                uint _6995;
                                if (heap_tex2d(march_k[517]).SampleLevel(samp6, float2(_6947, _6948), 0.0f).x < _6913)
                                {
                                    float4 _6985 = heap_tex2d(march_k[518]).SampleLevel(samp0, float2(_6947, _6948), 0.0f);
                                    _6993 = asuint(_6985.x);
                                    _6994 = asuint(_6985.y);
                                    _6995 = asuint(_6985.z);
                                }
                                else
                                {
                                    _6993 = 1065353216u;
                                    _6994 = 1065353216u;
                                    _6995 = 1065353216u;
                                }
                                uint _11767;
                                uint _11768;
                                uint _11769;
                                if (_6913 >= _6950.x)
                                {
                                    float4 _7013 = heap_tex2d(march_k[520]).SampleCmpLevelZero(samp7, float2(_6947, _6948), _6913).xxxx;
                                    float _7014 = _7013.x;
                                    float _7015 = asfloat(_6993);
                                    precise float _7016 = _7014 * _7015;
                                    bool _7017 = _7014 == 0.0f;
                                    float _7022 = asfloat(_6994);
                                    precise float _7023 = _7014 * _7022;
                                    float _7028 = asfloat(_6995);
                                    precise float _7029 = _7014 * _7028;
                                    _11767 = asuint((_7017 || (_7015 == 0.0f)) ? 0.0f : _7016);
                                    _11768 = asuint((_7017 || (_7022 == 0.0f)) ? 0.0f : _7023);
                                    _11769 = asuint((_7017 || (_7028 == 0.0f)) ? 0.0f : _7029);
                                }
                                else
                                {
                                    _11767 = _6993;
                                    _11768 = _6994;
                                    _11769 = _6995;
                                }
                                _7037 = _11767;
                                _7038 = _11768;
                                _7039 = _11769;
                            }
                            else
                            {
                                _7037 = 0u;
                                _7038 = 0u;
                                _7039 = 0u;
                            }
                            _11749 = _7037;
                            _11752 = _7038;
                            _11755 = _7039;
                            _11758 = _7038;
                            _11761 = _7037;
                            _11764 = _7039;
                        }
                        else
                        {
                            _11749 = _4980;
                            _11752 = _4980;
                            _11755 = _4980;
                            _11758 = _4980;
                            _11761 = _4980;
                            _11764 = _4980;
                        }
                        _11750 = _11749;
                        _11753 = _11752;
                        _11756 = _11755;
                        _11759 = _11758;
                        _11762 = _11761;
                        _11765 = _11764;
                    }
                    _11751 = _11750;
                    _11754 = _11753;
                    _11757 = _11756;
                    _11760 = _11759;
                    _11763 = _11762;
                    _11766 = _11765;
#endif
                }
                else
                {
                    _11751 = 1065353216u;
                    _11754 = 1065353216u;
                    _11757 = 1065353216u;
                    _11760 = _4980;
                    _11763 = _4980;
                    _11766 = _4980;
                }
                _7046 = _11751;
                _7047 = _11754;
                _7048 = _11757;
                _7049 = _11760;
                _7050 = _11763;
                _7051 = _11766;
            }
            precise float _7052 = 0.00012500000593718141317367553710938f * _1752;
            bool _7054 = _1752 == 0.0f;
            precise float _7057 = asfloat(_7049) - _5519;
            precise float _7059 = asfloat(_7050) - _5519;
            precise float _7061 = asfloat(_7051) - _5519;
            float _7062 = log2(_7054 ? 0.0f : _7052);
            float _7063 = mad(_1319, _7057, _5519);
            float _7072 = asfloat(march_k[292]);
            uint _7073 = march_k[293];
            float _7114 = asfloat(march_k[294]);
            uint _7115 = march_k[295];
            uint _7124 = march_k[296];
            float _7140 = asfloat(march_k[297]);
            precise float _7141 = 0.25f * _7062;
            float _7145 = mad(_7140, _3867, asfloat(heap_bab(_750).Load((min(((_7115 < _761) ? 1996u : _7115), 2147483584u) >> 2u) << 2u)));
            float _7146 = mad(_7140, _3866, asfloat(heap_bab(_750).Load((min(((_7124 < _761) ? 2000u : _7124), 2147483584u) >> 2u) << 2u)));
            float4 _7161 = heap_tex2darr(march_k[521]).SampleLevel(samp0, float3(_7145, _7146, 0.0f), 0.0f);
            float4 _7179 = heap_tex2darr(march_k[522]).SampleLevel(samp0, float3(_7145, _7146, 0.0f), 0.0f);
            float _7181 = _7179.x;
            float _7182 = _7179.y;
            float _7183 = _7179.z;
            float _7217 = asfloat(march_k[298]);
            float _7226 = asfloat(march_k[299]);
            float _7235 = asfloat(march_k[300]);
            float _7244 = asfloat(march_k[301]);
            float4 _7260 = heap_tex1d(march_k[523]).SampleLevel(samp0, exp2((_7062 == 0.0f) ? 0.0f : _7141), 0.0f);
            float _7261 = _7260.x;
            float _7262 = _7260.y;
            float _7263 = _7260.z;
            float _7281 = asfloat(march_k[302]);
            float _7282 = asfloat(march_k[303]);
            float _7283 = asfloat(march_k[304]);
            float _7293 = asfloat(march_k[305]);
            precise float _7345 = asfloat(march_k[306]);
            precise float _7346 = asfloat(march_k[307]);
            float _7347 = asfloat(_4960);
            float _7348 = mad(_7345, _7347, 1.0f);
            float _7349 = mad(_7346, _7347, 1.0f);
            precise float _7350 = _7161.y - _7182;
            precise float _7351 = _7161.x - _7181;
            precise float _7352 = 0.886227548122406005859375f * _7182;
            float _7355 = (_7182 == 0.0f) ? 0.0f : _7352;
            precise float _7356 = _7161.z - _7183;
            precise float _7357 = _7293 * _1752;
            float _7361 = clamp(((_7293 == 0.0f) || _7054) ? 0.0f : _7357, 0.0f, 1.0f);
            precise float _7362 = 0.886227548122406005859375f * _7350;
            float _7364 = (_7350 == 0.0f) ? 0.0f : _7362;
            precise float _7365 = 0.886227548122406005859375f * _7181;
            float _7367 = (_7181 == 0.0f) ? 0.0f : _7365;
            precise float _7368 = _7114 * _7355;
            bool _7369 = march_k[308] != 0u;
            precise float _7373 = 0.886227548122406005859375f * _7351;
            float _7375 = (_7351 == 0.0f) ? 0.0f : _7373;
            precise float _7376 = 0.886227548122406005859375f * _7356;
            float _7378 = (_7356 == 0.0f) ? 0.0f : _7376;
            precise float _7379 = _7114 * _7364;
            precise float _7383 = _7114 * _7367;
            precise float _7387 = 0.886227548122406005859375f * _7183;
            float _7389 = (_7183 == 0.0f) ? 0.0f : _7387;
            precise float _7390 = _7114 * _7375;
            precise float _7394 = asfloat(march_k[309]);
            float _7395 = mad((_7369 || (_7364 == 0.0f)) ? 0.0f : _7379, _7361, (_7369 || (_7355 == 0.0f)) ? 0.0f : _7368);
            precise float _7396 = _7114 * _7378;
            precise float _7400 = _7114 * _7389;
            float _7404 = mad((_7369 || (_7375 == 0.0f)) ? 0.0f : _7390, _7361, (_7369 || (_7367 == 0.0f)) ? 0.0f : _7383);
            float _7405 = mad(_7394, _7347, 1.0f);
            precise float _7406 = _7395 * _4979;
            float _7409 = ((_7395 == 0.0f) || _5517) ? 0.0f : _7406;
            float _7412 = mad((_7369 || (_7378 == 0.0f)) ? 0.0f : _7396, _7361, (_7369 || (_7389 == 0.0f)) ? 0.0f : _7400);
            precise float _7413 = _7404 * _4979;
            float _7416 = ((_7404 == 0.0f) || _5517) ? 0.0f : _7413;
            float _7425 = asfloat(march_k[310]);
            precise float _7426 = _7409 * _7409;
            float _7427 = log2(mad(asfloat(heap_bab(_750).Load((min(((_7073 < _761) ? 1028u : _7073), 2147483584u) >> 2u) << 2u)), _1742, 1.0f));
            precise float _7428 = _7412 * _4979;
            float _7431 = ((_7412 == 0.0f) || _5517) ? 0.0f : _7428;
            precise float _7433 = _7281 * _7405;
            bool _7435 = _7405 == 0.0f;
            float _7437 = ((_7281 == 0.0f) || _7435) ? 0.0f : _7433;
            precise float _7438 = _7283 * _7349;
            bool _7440 = _7349 == 0.0f;
            float _7442 = ((_7283 == 0.0f) || _7440) ? 0.0f : _7438;
            precise float _7444 = _7282 * _7348;
            bool _7446 = _7348 == 0.0f;
            float _7448 = ((_7282 == 0.0f) || _7446) ? 0.0f : _7444;
            precise float _7449 = _7437 * _7261;
            float _7453 = ((_7437 == 0.0f) || (_7261 == 0.0f)) ? 0.0f : _7449;
            precise float _7454 = _7442 * _7263;
            float _7458 = ((_7442 == 0.0f) || (_7263 == 0.0f)) ? 0.0f : _7454;
            precise float _7460 = _7448 * _7262;
            float _7464 = ((_7448 == 0.0f) || (_7262 == 0.0f)) ? 0.0f : _7460;
            precise float _7465 = _7072 * _7427;
            float _7469 = ((_7072 == 0.0f) || (_7427 == 0.0f)) ? 0.0f : _7465;
            float _7470 = mad(_1319, _7061, _5519);
            float _7471 = mad(_1319, _7059, _5519);
            float _7472 = sqrt(mad(_7431, _7431, mad(_7416, _7416, _7426)));
            precise float _7473 = _7244 * _7458;
            bool _7474 = march_k[311] != 0u;
            bool _7475 = _7458 == 0.0f;
            float _7477 = (_7474 || _7475) ? 0.0f : _7473;
            precise float _7478 = _7244 * _7464;
            bool _7479 = _7464 == 0.0f;
            float _7481 = (_7474 || _7479) ? 0.0f : _7478;
            precise float _7482 = _7244 * _7453;
            bool _7483 = _7453 == 0.0f;
            float _7485 = (_7474 || _7483) ? 0.0f : _7482;
            uint _7595;
            uint _7596;
            uint _7597;
            if (1.0f > _7469)
            {
                float _7491 = asfloat(march_k[312]);
                precise float _7503 = asfloat(march_k[313]);
                precise float _7504 = _7469 - _7503;
                precise float _7506 = (-0.949999988079071044921875f) + _7469;
                precise float _7512 = 19.999996185302734375f * _7506;
                float _7516 = clamp((_7506 == 0.0f) ? 0.0f : _7512, 0.0f, 1.0f);
                float4 _7531 = heap_tex3d(march_k[524]).SampleLevel(samp0, float3(_536, _519, ((asuint(_7504) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7504)), 0.0f);
                float _7533 = _7531.x;
                float _7534 = _7531.y;
                float _7535 = _7531.z;
                precise float _7536 = 0.886227548122406005859375f * _7535;
                float _7538 = (_7535 == 0.0f) ? 0.0f : _7536;
                precise float _7540 = 0.886227548122406005859375f * _7534;
                float _7542 = (_7534 == 0.0f) ? 0.0f : _7540;
                precise float _7544 = 0.886227548122406005859375f * _7533;
                float _7546 = (_7533 == 0.0f) ? 0.0f : _7544;
                float _7551 = ((asuint(_7538) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7538);
                float _7555 = ((asuint(_7542) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7542);
                float _7559 = ((asuint(_7546) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _7546);
                precise float _7560 = asfloat(march_k[314]);
                precise float _7562 = _7491 * _7551;
                bool _7563 = march_k[315] != 0u;
                precise float _7568 = _7491 * _7555;
                precise float _7573 = _7491 * _7559;
                float _7577 = mad(mad(_7560, _7551, _7412), _7516, (_7563 || (_7551 == 0.0f)) ? 0.0f : _7562);
                float _7578 = mad(mad(_7560, _7555, _7395), _7516, (_7563 || (_7555 == 0.0f)) ? 0.0f : _7568);
                float _7579 = mad(mad(_7560, _7559, _7404), _7516, (_7563 || (_7559 == 0.0f)) ? 0.0f : _7573);
                precise float _7580 = _7577 * _4979;
                precise float _7585 = _7578 * _4979;
                precise float _7590 = _7579 * _4979;
                _7595 = asuint(((_7578 == 0.0f) || _5517) ? 0.0f : _7585);
                _7596 = asuint(((_7579 == 0.0f) || _5517) ? 0.0f : _7590);
                _7597 = asuint(((_7577 == 0.0f) || _5517) ? 0.0f : _7580);
            }
            else
            {
                _7595 = asuint(_7409);
                _7596 = asuint(_7416);
                _7597 = asuint(_7431);
            }
            bool _7599 = 0.0f < asfloat(_3515);
            float _7609 = asfloat(march_k[316]);
            float _7610 = asfloat(_3852);
            precise float _7611 = _7609 * _7610;
            bool _7613 = _7610 == 0.0f;
            float _7615 = ((_7609 == 0.0f) || _7613) ? 0.0f : _7611;
            float _7616 = asfloat(_7595);
            precise float _7617 = _7615 * _7616;
            bool _7618 = _7615 == 0.0f;
            float _7621 = (_7618 || (_7616 == 0.0f)) ? 0.0f : _7617;
            float _7622 = asfloat(_7596);
            precise float _7623 = _7615 * _7622;
            float _7626 = (_7618 || (_7622 == 0.0f)) ? 0.0f : _7623;
            float _7627 = asfloat(_7597);
            precise float _7628 = _7615 * _7627;
            float _7631 = (_7618 || (_7627 == 0.0f)) ? 0.0f : _7628;
            precise float _7632 = _2137 * _7621;
            bool _7633 = march_k[317] != 0u;
            precise float _7637 = _2137 * _7626;
            precise float _7641 = _2137 * _7631;
            uint _7687;
            uint _7688;
            uint _7689;
            if (_7599)
            {
                float _7650 = asfloat(march_k[318]);
                float4 _7667 = heap_tex3d(march_k[525]).SampleLevel(samp2, float3(mad(_7650, _1751, 0.5f), mad(_7650, _1750, 0.5f), _1781), 0.0f);
                float _7669 = _7667.x;
                float _7670 = _7667.y;
                float _7671 = _7667.z;
                precise float _7672 = _7114 * _7669;
                precise float _7677 = _7114 * _7670;
                precise float _7682 = _7114 * _7671;
                _7687 = asuint((_7369 || (_7671 == 0.0f)) ? 0.0f : _7682);
                _7688 = asuint((_7369 || (_7670 == 0.0f)) ? 0.0f : _7677);
                _7689 = asuint((_7369 || (_7669 == 0.0f)) ? 0.0f : _7672);
            }
            else
            {
                _7687 = 0u;
                _7688 = 0u;
                _7689 = 0u;
            }
            float _7690 = asfloat(_1718);
            float _7691 = asfloat(_5289);
            float _7692 = asfloat(_5288);
            float _7699 = (((_1718 | _5289) & 2147483647u) == 0u) ? asfloat(_1718 & _5289) : max(_7690, _7691);
            uint _7701 = asuint(_7699);
            float4 _7719 = float4(asfloat(march_k[319]), asfloat(march_k[320]), asfloat(march_k[321]), asfloat(march_k[322]));
            float _7722 = mad(_7719.z, (((_7701 | _5288) & 2147483647u) == 0u) ? asfloat(_7701 & _5288) : max(_7699, _7692), -1.0f);
            precise float _7723 = _7722 * (-2.0f);
            float _7726 = clamp((_7722 == 0.0f) ? 0.0f : _7723, 0.0f, 1.0f);
            precise float _7727 = _7726 * _4973;
            float _7731 = ((_7726 == 0.0f) || (_4973 == 0.0f)) ? 0.0f : _7727;
            precise float _7734 = (-0.0f) - _7731;
            float _7735 = mad(_7734, _7731, 1.0f);
            float _7736 = log2(mad(_1456, _7731, mad(_7731, _7731, 1.0f)));
            precise float _7737 = 1.5f * _7736;
            precise float _7741 = 1.0f / exp2((_7736 == 0.0f) ? 0.0f : _7737);
            precise float _7742 = _7735 * _7741;
            float _7746 = ((_7735 == 0.0f) || (_7741 == 0.0f)) ? 0.0f : _7742;
            precise float _7747 = 0.079577468335628509521484375f * _7746;
            float _7749 = (_7746 == 0.0f) ? 0.0f : _7747;
            uint _7777;
            uint _7778;
            uint _7779;
            if (0.0f < _5004)
            {
                precise float _7751 = 0.3125f * _5010;
                float4 _7756 = heap_tex2d(_1497).SampleLevel(samp0, float2((_5010 == 0.0f) ? 0.0f : _7751, _1621), 0.0f);
                float _7758 = _7756.x;
                float _7759 = _7756.y;
                float _7760 = _7756.z;
                precise float _7761 = _7758 * _5004;
                bool _7763 = _5004 == 0.0f;
                precise float _7767 = _7759 * _5004;
                precise float _7772 = _7760 * _5004;
                _7777 = asuint(((_7760 == 0.0f) || _7763) ? 0.0f : _7772);
                _7778 = asuint(((_7759 == 0.0f) || _7763) ? 0.0f : _7767);
                _7779 = asuint(((_7758 == 0.0f) || _7763) ? 0.0f : _7761);
            }
            else
            {
                _7777 = 0u;
                _7778 = 0u;
                _7779 = 0u;
            }
            bool _7780 = 0.0f < _5016;
            precise float _7781 = 1.25f * _1781;
            float _7786 = _7780 ? clamp((_1781 == 0.0f) ? 0.0f : _7781, 0.0f, 1.0f) : _1781;
            precise float _7787 = _1649 * _5016;
            bool _7789 = _5016 == 0.0f;
            precise float _7793 = _1653 * _5016;
            precise float _7798 = _1657 * _5016;
            float _7803 = asfloat(_7779);
            float _7805 = _7780 ? mad(_7780 ? (((_1649 == 0.0f) || _7789) ? 0.0f : _7787) : _5004, _7786, _7803) : _7803;
            float _7806 = asfloat(_7778);
            float _7808 = _7780 ? mad(_7780 ? (((_1653 == 0.0f) || _7789) ? 0.0f : _7793) : _5010, _7786, _7806) : _7806;
            float _7809 = asfloat(_7777);
            float _7811 = _7780 ? mad(_7780 ? (((_1657 == 0.0f) || _7789) ? 0.0f : _7798) : _5016, _7786, _7809) : _7809;
            precise float _7812 = _7471 * _5528;
            bool _7813 = _7471 == 0.0f;
            bool _7814 = _5528 == 0.0f;
            float _7816 = (_7813 || _7814) ? 0.0f : _7812;
            precise float _7817 = _5528 + (-0.5f);
            precise float _7818 = _7817 * 2.0f;
            float _7819 = clamp(_7818, 0.0f, 1.0f);
            precise float _7820 = _7063 * _5528;
            bool _7821 = _7063 == 0.0f;
            float _7823 = (_7821 || _7814) ? 0.0f : _7820;
            precise float _7824 = _7610 * _1616;
            float _7827 = (_7613 || (_1616 == 0.0f)) ? 0.0f : _7824;
            precise float _7828 = _7816 * _7453;
            float _7831 = ((_7816 == 0.0f) || _7483) ? 0.0f : _7828;
            precise float _7832 = _7819 * _7805;
            bool _7833 = _7819 == 0.0f;
            precise float _7837 = _7823 * _7464;
            float _7840 = ((_7823 == 0.0f) || _7479) ? 0.0f : _7837;
            float _7841 = mad(_7819, _7805, _7749);
            float _7842 = mad(_7819, _7808, _7749);
            precise float _7843 = _7425 * _7831;
            bool _7844 = march_k[323] != 0u;
            float _7847 = (_7844 || (_7831 == 0.0f)) ? 0.0f : _7843;
            precise float _7848 = _7819 * _7808;
            precise float _7852 = _7819 * _7811;
            float _7856 = mad(_7819, _7811, _7749);
            precise float _7857 = _7827 * _7471;
            bool _7858 = _7827 == 0.0f;
            float _7860 = (_7858 || _7813) ? 0.0f : _7857;
            precise float _7861 = _7847 * _7841;
            precise float _7866 = _7827 * _7063;
            float _7868 = (_7858 || _7821) ? 0.0f : _7866;
            precise float _7869 = _7425 * _7840;
            float _7872 = (_7844 || (_7840 == 0.0f)) ? 0.0f : _7869;
            precise float _7873 = _7827 * _7470;
            bool _7874 = _7470 == 0.0f;
            float _7876 = (_7858 || _7874) ? 0.0f : _7873;
            precise float _7877 = _7860 * _7405;
            float _7880 = ((_7860 == 0.0f) || _7435) ? 0.0f : _7877;
            precise float _7881 = _7470 * _5528;
            float _7883 = (_7874 || _7814) ? 0.0f : _7881;
            precise float _7884 = _7868 * _7348;
            float _7887 = ((_7868 == 0.0f) || _7446) ? 0.0f : _7884;
            precise float _7888 = _7872 * _7842;
            precise float _7893 = _7876 * _7349;
            float _7896 = ((_7876 == 0.0f) || _7440) ? 0.0f : _7893;
            precise float _7897 = _7880 * _7472;
            bool _7899 = _7472 == 0.0f;
            float _7901 = ((_7880 == 0.0f) || _7899) ? 0.0f : _7897;
            precise float _7902 = _7883 * _7458;
            float _7905 = ((_7883 == 0.0f) || _7475) ? 0.0f : _7902;
            precise float _7906 = 1.0f - _5528;
            precise float _7907 = _7887 * _7472;
            float _7910 = ((_7887 == 0.0f) || _7899) ? 0.0f : _7907;
            precise float _7911 = _7896 * _7472;
            float _7914 = ((_7896 == 0.0f) || _7899) ? 0.0f : _7911;
            precise float _7915 = _7217 * _7901;
            float _7919 = ((_7217 == 0.0f) || (_7901 == 0.0f)) ? 0.0f : _7915;
            float _7920 = mad(0.5f, _7906, _5528);
            precise float _7921 = _7425 * _7905;
            float _7924 = (_7844 || (_7905 == 0.0f)) ? 0.0f : _7921;
            precise float _7925 = _7226 * _7910;
            float _7929 = ((_7226 == 0.0f) || (_7910 == 0.0f)) ? 0.0f : _7925;
            precise float _7930 = _7235 * _7914;
            float _7934 = ((_7235 == 0.0f) || (_7914 == 0.0f)) ? 0.0f : _7930;
            precise float _7935 = _7919 * _7920;
            bool _7936 = _7919 == 0.0f;
            bool _7937 = _7920 == 0.0f;
            precise float _7940 = _7924 * _7856;
            precise float _7945 = _7929 * _7920;
            bool _7946 = _7929 == 0.0f;
            precise float _7949 = _7934 * _7920;
            bool _7950 = _7934 == 0.0f;
            uint _9288;
            uint _9289;
            uint _9290;
            if (_7599)
            {
                float _7962 = (((_1696 | _1699) & 2147483647u) == 0u) ? asfloat(_1696 & _1699) : max(asfloat(_1696), asfloat(_1699));
                uint _7964 = asuint(_7962);
                precise float _7971 = (-0.0f) - _1742;
                precise float _7972 = 0.00019999999494757503271102905273438f * _7971;
                precise float _7976 = ((_7971 == 0.0f) ? 0.0f : _7972) + 1.0f;
                float _7977 = clamp(_7976, 0.0f, 1.0f);
                float _7978 = sqrt((((_7964 | _1701) & 2147483647u) == 0u) ? asfloat(_7964 & _1701) : max(_7962, asfloat(_1701)));
                precise float _7979 = 8.0f * _7977;
                float _7982 = (_7977 == 0.0f) ? 0.0f : _7979;
                precise float _7983 = _7982 * _7978;
                float _7987 = ((_7982 == 0.0f) || (_7978 == 0.0f)) ? 0.0f : _7983;
                uint _7988 = asuint(_7987);
                uint _7997 = uint(int((((1082130432u | _7988) & 2147483647u) == 0u) ? asfloat(1082130432u & _7988) : max(4.0f, _7987)));
                uint _9057;
                uint _9058;
                uint _9059;
                if (int(0u) < int(_7997))
                {
                    float _8013 = asfloat(march_k[324]);
                    float _8014 = asfloat(march_k[325]);
                    float _8015 = asfloat(march_k[326]);
                    float _8022 = asfloat(march_k[327]);
                    float _8029 = asfloat(march_k[328]);
                    float _8036 = asfloat(march_k[329]);
                    float _8043 = asfloat(march_k[330]);
                    uint _8047;
                    uint _8049;
                    uint _8051;
                    uint _8053;
                    bool _11621;
                    bool _11623;
                    uint _8044 = 0u;
                    uint _8046 = 0u;
                    uint _8048 = 1065353216u;
                    uint _8050 = 1065353216u;
                    uint _8052 = 1065353216u;
                    uint _8054 = 0u;
                    uint _8055;
                    float _8069;
                    float _8070;
                    float _8071;
                    float _8075;
                    float _8086;
                    bool _8090;
                    for (;;)
                    {
                        precise float _8057 = 0.5f + float(int(_8046));
                        precise float _8059 = 1.0f / float(int(_7997));
                        precise float _8060 = _8057 * _8059;
                        float _8064 = ((_8057 == 0.0f) || (_8059 == 0.0f)) ? 0.0f : _8060;
                        precise float _8065 = _8064 * _8064;
                        precise float _8066 = 500.0f * _8065;
                        _8069 = (_8065 == 0.0f) ? 0.0f : _8066;
                        _8055 = asuint(_8069);
                        _8070 = mad(_8014, _8069, _1750);
                        _8071 = mad(_8013, _8069, _1751);
                        precise float _8072 = _8070 - _779;
                        precise float _8073 = _8071 - _770;
                        precise float _8074 = _8072 * _8072;
                        _8075 = mad(_8015, _8069, _1752);
                        precise float _8077 = _815 + _8075;
                        precise float _8080 = sqrt(mad(_8077, _8077, mad(_8073, _8073, _8074))) - _815;
                        precise float _8081 = _8080 - _794;
                        precise float _8082 = _8081 * _796;
                        _8086 = clamp(((_8081 == 0.0f) || _1778) ? 0.0f : _8082, 0.0f, 1.0f);
                        _8090 = (1.0f > _8086) ? (!(0.0f < _8086)) : true;
                        uint _9005;
                        uint _9006;
                        uint _9007;
                        if (_8090)
                        {
                            _9005 = 0u;
                            _9006 = 0u;
                            _9007 = 0u;
                        }
                        else
                        {
                            float _8096 = asfloat(march_k[331]);
                            float4 _8113 = heap_tex3d(march_k[512]).SampleLevel(samp2, float3(mad(_8096, _8071, 0.5f), mad(_8096, _8070, 0.5f), _8086), 0.0f);
                            float _8115 = _8113.x;
                            float _8116 = _8113.y;
                            float _8117 = _8113.z;
                            float _8118 = _8113.w;
                            uint _8966;
                            if ((0.0f < _8118) ? false : ((0.0f < _8117) ? false : ((0.0f < _8115) ? false : (!(0.0f < _8116)))))
                            {
                                _8966 = 0u;
                            }
                            else
                            {
                                float3 _8139 = float3(asfloat(march_k[332]), asfloat(march_k[333]), asfloat(march_k[334]));
                                float _8143 = asfloat(march_k[335]);
                                float _8144 = asfloat(march_k[336]);
                                float3 _8157 = float3(asfloat(march_k[337]), asfloat(march_k[338]), asfloat(march_k[339]));
                                uint _8176 = march_k[340];
                                float4 _8181 = heap_tex3d(_8176).SampleLevel(samp4, float3(mad(_8143, _8071, _8139.x), mad(_8143, _8070, _8139.y), mad(_8143, _8075, _8139.z)), 2.0f);
                                float4 _8185 = heap_tex3d(_8176).SampleLevel(samp4, float3(mad(_8144, _8071, _8157.x), mad(_8144, _8070, _8157.y), mad(_8144, _8075, _8157.z)), 2.0f);
                                precise float _8189 = 32.0f * _8086;
                                float _8192 = clamp((_8086 == 0.0f) ? 0.0f : _8189, 0.0f, 1.0f);
                                precise float _8193 = _8192 * _8115;
                                bool _8194 = _8192 == 0.0f;
                                float _8197 = (_8194 || (_8115 == 0.0f)) ? 0.0f : _8193;
                                precise float _8198 = _8192 * _8116;
                                float _8201 = (_8194 || (_8116 == 0.0f)) ? 0.0f : _8198;
                                precise float _8202 = _8192 * _8117;
                                float _8205 = (_8194 || (_8117 == 0.0f)) ? 0.0f : _8202;
                                precise float _8206 = _8192 * _8118;
                                float _8209 = (_8194 || (_8118 == 0.0f)) ? 0.0f : _8206;
                                float _8210 = mad(_8181.x, 2.0f, -1.0f);
                                float _8211 = mad(_8181.y, 2.0f, -1.0f);
                                float _8212 = mad(_8185.y, 2.0f, -1.0f);
                                float _8213 = mad(_8185.x, 2.0f, -1.0f);
                                uint _8399;
                                if ((0.0f < _8197) ? false : true)
                                {
                                    _8399 = 0u;
                                }
                                else
                                {
                                    float4 _8231 = float4(asfloat(march_k[341]), asfloat(march_k[342]), asfloat(march_k[343]), asfloat(march_k[344]));
                                    float _8234 = asfloat(march_k[345]);
                                    float _8249 = asfloat(march_k[346]);
                                    float _8250 = asfloat(march_k[347]);
                                    float _8251 = asfloat(march_k[348]);
                                    float4 _8280 = float4(asfloat(march_k[349]), asfloat(march_k[350]), asfloat(march_k[351]), asfloat(march_k[352]));
                                    float _8281 = asfloat(march_k[353]);
                                    float _8297 = asfloat(march_k[354]);
                                    float _8298 = asfloat(march_k[355]);
                                    float _8299 = asfloat(march_k[356]);
                                    float4 _8312 = float4(asfloat(march_k[357]), asfloat(march_k[358]), asfloat(march_k[359]), asfloat(march_k[360]));
                                    precise float _8316 = asfloat(march_k[361]);
                                    precise float _8318 = asfloat(march_k[362]);
                                    precise float _8320 = asfloat(march_k[363]);
                                    precise float _8322 = asfloat(march_k[364]);
                                    precise float _8324 = _8298 * _8213;
                                    float _8330 = clamp(mad(_8086, _8280.w, _8280.z), 0.0f, 1.0f);
                                    precise float _8335 = _8297 * _8210;
                                    float _8346 = mad(GATHER_DELTA(_8322), _8330, _8251);
                                    precise float _8347 = _8281 * _8197;
                                    float _8352 = clamp(((_8281 == 0.0f) || (_8197 == 0.0f)) ? 0.0f : _8347, 0.0f, 1.0f);
                                    precise float _8357 = _8346 * _8352;
                                    float _8361 = ((_8346 == 0.0f) || (_8352 == 0.0f)) ? 0.0f : _8357;
                                    float _8362 = mad(mad(_8312.x, _8211, ((_8297 == 0.0f) || (_8210 == 0.0f)) ? 0.0f : _8335), mad(GATHER_DELTA(_8320), _8330, _8249), mad(mad(_8312.y, _8212, ((_8298 == 0.0f) || (_8213 == 0.0f)) ? 0.0f : _8324), mad(GATHER_DELTA(_8316), _8330, _8250), mad(GATHER_DELTA(_8318), _8197, _8299)));
                                    precise float _8363 = asfloat(march_k[365]);
                                    precise float _8365 = _8361 * _8362;
                                    float _8369 = ((_8361 == 0.0f) || (_8362 == 0.0f)) ? 0.0f : _8365;
                                    float _8375 = ((asuint(_8369) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8369);
                                    precise float _8376 = (-0.0f) - _8375;
                                    precise float _8378 = _8022 * _8375;
                                    float _8382 = ((_8022 == 0.0f) || (_8375 == 0.0f)) ? 0.0f : _8378;
                                    float _8387 = mad(GATHER_DELTA(_8363), clamp(mad(abs(mad(_8376, _8022, _8197)), _8231.y, _8231.x), 0.0f, 1.0f), _8234);
                                    precise float _8388 = _8387 * _8382;
                                    float _8392 = ((_8387 == 0.0f) || (_8382 == 0.0f)) ? 0.0f : _8388;
                                    _8399 = asuint(((asuint(_8392) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8392));
                                }
                                uint _8589;
                                if ((0.0f < _8201) ? false : true)
                                {
                                    _8589 = _8399;
                                }
                                else
                                {
                                    float4 _8417 = float4(asfloat(march_k[366]), asfloat(march_k[367]), asfloat(march_k[368]), asfloat(march_k[369]));
                                    float _8420 = asfloat(march_k[370]);
                                    float _8435 = asfloat(march_k[371]);
                                    float _8436 = asfloat(march_k[372]);
                                    float _8437 = asfloat(march_k[373]);
                                    float4 _8466 = float4(asfloat(march_k[374]), asfloat(march_k[375]), asfloat(march_k[376]), asfloat(march_k[377]));
                                    float _8467 = asfloat(march_k[378]);
                                    float _8483 = asfloat(march_k[379]);
                                    float _8484 = asfloat(march_k[380]);
                                    float _8485 = asfloat(march_k[381]);
                                    float4 _8498 = float4(asfloat(march_k[382]), asfloat(march_k[383]), asfloat(march_k[384]), asfloat(march_k[385]));
                                    precise float _8502 = asfloat(march_k[386]);
                                    precise float _8504 = asfloat(march_k[387]);
                                    precise float _8506 = asfloat(march_k[388]);
                                    precise float _8508 = asfloat(march_k[389]);
                                    precise float _8510 = _8484 * _8213;
                                    float _8516 = clamp(mad(_8086, _8466.w, _8466.z), 0.0f, 1.0f);
                                    precise float _8521 = _8483 * _8210;
                                    float _8532 = mad(GATHER_DELTA(_8508), _8516, _8437);
                                    precise float _8533 = _8467 * _8201;
                                    float _8538 = clamp(((_8467 == 0.0f) || (_8201 == 0.0f)) ? 0.0f : _8533, 0.0f, 1.0f);
                                    precise float _8543 = _8532 * _8538;
                                    float _8547 = ((_8532 == 0.0f) || (_8538 == 0.0f)) ? 0.0f : _8543;
                                    float _8548 = mad(mad(_8498.x, _8211, ((_8483 == 0.0f) || (_8210 == 0.0f)) ? 0.0f : _8521), mad(GATHER_DELTA(_8506), _8516, _8435), mad(mad(_8498.y, _8212, ((_8484 == 0.0f) || (_8213 == 0.0f)) ? 0.0f : _8510), mad(GATHER_DELTA(_8502), _8516, _8436), mad(GATHER_DELTA(_8504), _8201, _8485)));
                                    precise float _8549 = asfloat(march_k[390]);
                                    precise float _8551 = _8547 * _8548;
                                    float _8555 = ((_8547 == 0.0f) || (_8548 == 0.0f)) ? 0.0f : _8551;
                                    float _8561 = ((asuint(_8555) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8555);
                                    precise float _8562 = (-0.0f) - _8561;
                                    precise float _8564 = _8029 * _8561;
                                    float _8568 = ((_8029 == 0.0f) || (_8561 == 0.0f)) ? 0.0f : _8564;
                                    float _8573 = mad(GATHER_DELTA(_8549), clamp(mad(abs(mad(_8562, _8029, _8201)), _8417.y, _8417.x), 0.0f, 1.0f), _8420);
                                    precise float _8574 = _8573 * _8568;
                                    float _8578 = ((_8573 == 0.0f) || (_8568 == 0.0f)) ? 0.0f : _8574;
                                    uint _8579 = asuint(_8578);
                                    _8589 = asuint((((_8399 | _8579) & 2147483647u) == 0u) ? asfloat(_8399 & _8579) : max(asfloat(_8399), _8578));
                                }
                                uint _8779;
                                if ((0.0f < _8205) ? false : true)
                                {
                                    _8779 = _8589;
                                }
                                else
                                {
                                    float4 _8607 = float4(asfloat(march_k[391]), asfloat(march_k[392]), asfloat(march_k[393]), asfloat(march_k[394]));
                                    float _8610 = asfloat(march_k[395]);
                                    float _8625 = asfloat(march_k[396]);
                                    float _8626 = asfloat(march_k[397]);
                                    float _8627 = asfloat(march_k[398]);
                                    float4 _8656 = float4(asfloat(march_k[399]), asfloat(march_k[400]), asfloat(march_k[401]), asfloat(march_k[402]));
                                    float _8657 = asfloat(march_k[403]);
                                    float _8673 = asfloat(march_k[404]);
                                    float _8674 = asfloat(march_k[405]);
                                    float _8675 = asfloat(march_k[406]);
                                    float4 _8688 = float4(asfloat(march_k[407]), asfloat(march_k[408]), asfloat(march_k[409]), asfloat(march_k[410]));
                                    precise float _8692 = asfloat(march_k[411]);
                                    precise float _8694 = asfloat(march_k[412]);
                                    precise float _8696 = asfloat(march_k[413]);
                                    precise float _8698 = asfloat(march_k[414]);
                                    precise float _8700 = _8674 * _8213;
                                    float _8706 = clamp(mad(_8086, _8656.w, _8656.z), 0.0f, 1.0f);
                                    precise float _8711 = _8673 * _8210;
                                    float _8722 = mad(GATHER_DELTA(_8698), _8706, _8627);
                                    precise float _8723 = _8657 * _8205;
                                    float _8728 = clamp(((_8657 == 0.0f) || (_8205 == 0.0f)) ? 0.0f : _8723, 0.0f, 1.0f);
                                    precise float _8733 = _8722 * _8728;
                                    float _8737 = ((_8722 == 0.0f) || (_8728 == 0.0f)) ? 0.0f : _8733;
                                    float _8738 = mad(mad(_8688.x, _8211, ((_8673 == 0.0f) || (_8210 == 0.0f)) ? 0.0f : _8711), mad(GATHER_DELTA(_8696), _8706, _8625), mad(mad(_8688.y, _8212, ((_8674 == 0.0f) || (_8213 == 0.0f)) ? 0.0f : _8700), mad(GATHER_DELTA(_8692), _8706, _8626), mad(GATHER_DELTA(_8694), _8205, _8675)));
                                    precise float _8739 = asfloat(march_k[415]);
                                    precise float _8741 = _8737 * _8738;
                                    float _8745 = ((_8737 == 0.0f) || (_8738 == 0.0f)) ? 0.0f : _8741;
                                    float _8751 = ((asuint(_8745) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8745);
                                    precise float _8752 = (-0.0f) - _8751;
                                    precise float _8754 = _8036 * _8751;
                                    float _8758 = ((_8036 == 0.0f) || (_8751 == 0.0f)) ? 0.0f : _8754;
                                    float _8763 = mad(GATHER_DELTA(_8739), clamp(mad(abs(mad(_8752, _8036, _8205)), _8607.y, _8607.x), 0.0f, 1.0f), _8610);
                                    precise float _8764 = _8763 * _8758;
                                    float _8768 = ((_8763 == 0.0f) || (_8758 == 0.0f)) ? 0.0f : _8764;
                                    uint _8769 = asuint(_8768);
                                    _8779 = asuint((((_8589 | _8769) & 2147483647u) == 0u) ? asfloat(_8589 & _8769) : max(asfloat(_8589), _8768));
                                }
                                uint _11748;
                                if ((0.0f < _8209) ? false : true)
                                {
                                    _11748 = _8779;
                                }
                                else
                                {
                                    float4 _8797 = float4(asfloat(march_k[416]), asfloat(march_k[417]), asfloat(march_k[418]), asfloat(march_k[419]));
                                    float _8800 = asfloat(march_k[420]);
                                    float _8815 = asfloat(march_k[421]);
                                    float _8816 = asfloat(march_k[422]);
                                    float _8817 = asfloat(march_k[423]);
                                    float4 _8846 = float4(asfloat(march_k[424]), asfloat(march_k[425]), asfloat(march_k[426]), asfloat(march_k[427]));
                                    float _8847 = asfloat(march_k[428]);
                                    float _8863 = asfloat(march_k[429]);
                                    float _8864 = asfloat(march_k[430]);
                                    float _8865 = asfloat(march_k[431]);
                                    float4 _8878 = float4(asfloat(march_k[432]), asfloat(march_k[433]), asfloat(march_k[434]), asfloat(march_k[435]));
                                    precise float _8882 = asfloat(march_k[436]);
                                    precise float _8883 = asfloat(march_k[437]);
                                    precise float _8885 = asfloat(march_k[438]);
                                    precise float _8887 = asfloat(march_k[439]);
                                    precise float _8889 = asfloat(march_k[440]);
                                    precise float _8891 = _8864 * _8213;
                                    float _8897 = clamp(mad(_8086, _8846.w, _8846.z), 0.0f, 1.0f);
                                    precise float _8902 = _8863 * _8210;
                                    float _8914 = mad(GATHER_DELTA(_8889), _8897, _8817);
                                    precise float _8915 = _8847 * _8209;
                                    float _8920 = clamp(((_8847 == 0.0f) || (_8209 == 0.0f)) ? 0.0f : _8915, 0.0f, 1.0f);
                                    precise float _8924 = _8914 * _8920;
                                    float _8928 = ((_8914 == 0.0f) || (_8920 == 0.0f)) ? 0.0f : _8924;
                                    float _8929 = mad(mad(_8878.x, _8211, ((_8863 == 0.0f) || (_8210 == 0.0f)) ? 0.0f : _8902), mad(GATHER_DELTA(_8887), _8897, _8815), mad(mad(_8878.y, _8212, ((_8864 == 0.0f) || (_8213 == 0.0f)) ? 0.0f : _8891), mad(GATHER_DELTA(_8883), _8897, _8816), mad(GATHER_DELTA(_8885), _8209, _8865)));
                                    precise float _8930 = _8928 * _8929;
                                    float _8934 = ((_8928 == 0.0f) || (_8929 == 0.0f)) ? 0.0f : _8930;
                                    float _8939 = ((asuint(_8934) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _8934);
                                    precise float _8940 = (-0.0f) - _8939;
                                    precise float _8942 = _8043 * _8939;
                                    float _8946 = ((_8043 == 0.0f) || (_8939 == 0.0f)) ? 0.0f : _8942;
                                    float _8950 = mad(_8882, clamp(mad(abs(mad(_8940, _8043, _8209)), _8797.y, _8797.x), 0.0f, 1.0f), _8800);
                                    precise float _8951 = _8950 * _8946;
                                    float _8955 = ((_8950 == 0.0f) || (_8946 == 0.0f)) ? 0.0f : _8951;
                                    uint _8956 = asuint(_8955);
                                    _11748 = asuint((((_8779 | _8956) & 2147483647u) == 0u) ? asfloat(_8779 & _8956) : max(asfloat(_8779), _8955));
                                }
                                _8966 = _11748;
                            }
                            float _8967 = asfloat(_8966);
                            float _8972 = clamp(((_8966 & 2147483647u) == 0u) ? _8967 : max(_8967, _8967), 0.0f, 1.0f);
                            float _8986 = asfloat(march_k[441]);
                            float _8987 = asfloat(march_k[442]);
                            float _8988 = asfloat(march_k[443]);
                            precise float _8989 = _8986 * _8972;
                            bool _8991 = _8972 == 0.0f;
                            precise float _8995 = _8987 * _8972;
                            precise float _9000 = _8988 * _8972;
                            _9005 = asuint(((_8988 == 0.0f) || _8991) ? 0.0f : _9000);
                            _9006 = asuint(((_8987 == 0.0f) || _8991) ? 0.0f : _8995);
                            _9007 = asuint(((_8986 == 0.0f) || _8991) ? 0.0f : _8989);
                        }
                        precise float _9009 = _8069 - asfloat(_8054);
                        precise float _9010 = (-1.44269502162933349609375f) * _9009;
                        float _9012 = (_9009 == 0.0f) ? 0.0f : _9010;
                        float _9013 = asfloat(_9007);
                        precise float _9014 = _9012 * _9013;
                        bool _9015 = _9012 == 0.0f;
                        float _9019 = asfloat(_9006);
                        precise float _9020 = _9012 * _9019;
                        float _9024 = asfloat(_9005);
                        precise float _9025 = _9012 * _9024;
                        float _9029 = exp2((_9015 || (_9013 == 0.0f)) ? 0.0f : _9014);
                        float _9030 = exp2((_9015 || (_9019 == 0.0f)) ? 0.0f : _9020);
                        float _9031 = exp2((_9015 || (_9024 == 0.0f)) ? 0.0f : _9025);
                        float _9032 = asfloat(_8052);
                        precise float _9033 = _9029 * _9032;
                        float _9037 = ((_9029 == 0.0f) || (_9032 == 0.0f)) ? 0.0f : _9033;
                        _8053 = asuint(_9037);
                        float _9038 = asfloat(_8050);
                        precise float _9039 = _9030 * _9038;
                        float _9043 = ((_9030 == 0.0f) || (_9038 == 0.0f)) ? 0.0f : _9039;
                        _8051 = asuint(_9043);
                        float _9045 = asfloat(_8048);
                        precise float _9046 = _9031 * _9045;
                        float _9050 = ((_9031 == 0.0f) || (_9045 == 0.0f)) ? 0.0f : _9046;
                        _8049 = asuint(_9050);
                        if ((0.0f == _9050) || ((0.0f == _9043) || (0.0f == _9037)))
                        {
                            _11621 = false;
                            _11623 = false;
                            break;
                        }
                        _8047 = _8046 + 1u;
                        if (int(_8047) >= int(_7997))
                        {
                            _11621 = true;
                            _11623 = false;
                            break;
                        }
                        else
                        {
                            uint _8045 = _8044 + 1u;
                            if (_8045 < 4096u)
                            {
                                _8044 = _8045;
                                _8046 = _8047;
                                _8048 = _8049;
                                _8050 = _8051;
                                _8052 = _8053;
                                _8054 = _8055;
                                continue;
                            }
                            else
                            {
                                _11621 = _11850;
                                _11623 = true;
                                break;
                            }
                        }
                    }
                    if (_11623)
                    {
                        _11611 = false;
                        _11631 = _801;
                        _11633 = _801;
                        _11635 = _801;
                        _11637 = _801;
                        _11639 = _801;
                        _11641 = _801;
                        _11643 = _801;
                        _11645 = _801;
                        _11647 = _801;
                        _11649 = _801;
                        _11651 = _801;
                        _11653 = _801;
                        _11655 = _801;
                        _11657 = _801;
                        _11659 = _801;
                        _11661 = _801;
                        _11663 = _801;
                        _11665 = _801;
                        _11667 = _801;
                        _11669 = _801;
                        _11671 = _801;
                        _11673 = _801;
                        _11675 = _801;
                        break;
                    }
                    uint _11745;
                    uint _11746;
                    uint _11747;
                    if (_11621)
                    {
                        _11745 = _8049;
                        _11746 = _8051;
                        _11747 = _8053;
                    }
                    else
                    {
                        _11745 = _8049;
                        _11746 = _8051;
                        _11747 = _8053;
                    }
                    _9057 = _11745;
                    _9058 = _11746;
                    _9059 = _11747;
                }
                else
                {
                    _9057 = 1065353216u;
                    _9058 = 1065353216u;
                    _9059 = 1065353216u;
                }
                precise float _9060 = (-0.100000001490116119384765625f) + _5512;
                precise float _9063 = (-0.00999999977648258209228515625f) + asfloat(_9059);
                precise float _9066 = (-0.00999999977648258209228515625f) + asfloat(_9058);
                precise float _9068 = (-0.00999999977648258209228515625f) + asfloat(_9057);
                precise float _9069 = _9060 + (((_5514 == 0.0f) || (_5522 == 0.0f)) ? 0.0f : _5523);
                precise float _9070 = 1.01010096073150634765625f * _9063;
                float _9074 = clamp((_9063 == 0.0f) ? 0.0f : _9070, 0.0f, 1.0f);
                precise float _9075 = (-0.0f) - _9063;
                precise float _9076 = _9075 * 1.01010096073150634765625f;
                precise float _9079 = ((_9075 == 0.0f) ? 0.0f : _9076) + 1.0f;
                precise float _9081 = 1.01010096073150634765625f * _9068;
                float _9084 = clamp((_9068 == 0.0f) ? 0.0f : _9081, 0.0f, 1.0f);
                precise float _9085 = (-0.0f) - _9068;
                precise float _9086 = _9085 * 1.01010096073150634765625f;
                precise float _9089 = ((_9085 == 0.0f) ? 0.0f : _9086) + 1.0f;
                precise float _9091 = 1.01010096073150634765625f * _9066;
                float _9094 = clamp((_9066 == 0.0f) ? 0.0f : _9091, 0.0f, 1.0f);
                precise float _9095 = (-0.0f) - _9066;
                precise float _9096 = _9095 * 1.01010096073150634765625f;
                precise float _9099 = ((_9095 == 0.0f) ? 0.0f : _9096) + 1.0f;
                precise float _9101 = 1.111111164093017578125f * _9069;
                float _9105 = clamp((_9069 == 0.0f) ? 0.0f : _9101, 0.0f, 1.0f);
                float _9115 = (((_4949 | _4948) & 2147483647u) == 0u) ? asfloat(_4949 & _4948) : max(asfloat(_4949), asfloat(_4948));
                uint _9117 = asuint(_9115);
                float _9123 = (((_9117 | _4947) & 2147483647u) == 0u) ? asfloat(_9117 & _4947) : max(_9115, asfloat(_4947));
                float _9124 = mad(0.5f, clamp(_9089, 0.0f, 1.0f), _9084);
                float _9125 = mad(0.5f, clamp(_9079, 0.0f, 1.0f), _9074);
                float _9126 = mad(0.5f, clamp(_9099, 0.0f, 1.0f), _9094);
                float _9127 = asfloat(_7046);
                precise float _9128 = _9105 * _9127;
                bool _9129 = _9105 == 0.0f;
                float3 _9147 = float3(asfloat(march_k[444]), asfloat(march_k[445]), asfloat(march_k[446]));
                float3 _9164 = float3(asfloat(march_k[447]), asfloat(march_k[448]), asfloat(march_k[449]));
                precise float _9168 = _9125 * _7919;
                precise float _9172 = _9126 * _7929;
                precise float _9176 = _9124 * _7934;
                float _9180 = asfloat(_7047);
                precise float _9182 = _9105 * _9180;
                float _9186 = asfloat(_7048);
                precise float _9187 = _9105 * _9186;
                float _9192 = asfloat(march_k[450]);
                float _9193 = mad(_9192, mad(_9105, _9127, -1.0f), 1.0f);
                float _9194 = mad(_9192, mad(_9105, _9180, -1.0f), 1.0f);
                precise float _9195 = _7485 * _9074;
                bool _9197 = _9074 == 0.0f;
                float _9199 = ((_7485 == 0.0f) || _9197) ? 0.0f : _9195;
                precise float _9200 = _7481 * _9094;
                bool _9202 = _9094 == 0.0f;
                float _9204 = ((_7481 == 0.0f) || _9202) ? 0.0f : _9200;
                float _9205 = mad(_9192, mad(_9105, _9186, -1.0f), 1.0f);
                precise float _9206 = _9193 * _9074;
                precise float _9210 = (-0.0f) - _9193;
                precise float _9212 = _9194 * _9094;
                precise float _9216 = (-0.0f) - _9194;
                precise float _9218 = _7477 * _9084;
                bool _9220 = _9084 == 0.0f;
                float _9222 = ((_7477 == 0.0f) || _9220) ? 0.0f : _9218;
                precise float _9223 = _9205 * _9084;
                float _9230 = clamp(mad(_9123, _9147.x, _9164.x), 0.0f, 1.0f);
                precise float _9233 = (-0.0f) - _9205;
                float _9237 = clamp(mad(_9123, _9147.z, _9164.z), 0.0f, 1.0f);
                precise float _9238 = _9230 * _1622;
                float _9244 = asfloat(_7689);
                precise float _9245 = _9237 * _9244;
                bool _9246 = _9237 == 0.0f;
                float _9250 = mad(0.3183098733425140380859375f, clamp(mad(_9123, _9147.y, _9164.y), 0.0f, 1.0f), ((_9230 == 0.0f) || (_1622 == 0.0f)) ? 0.0f : _9238);
                precise float _9251 = _9250 + ((_7833 || (_7805 == 0.0f)) ? 0.0f : _7832);
                precise float _9252 = _9250 + ((_7833 || (_7808 == 0.0f)) ? 0.0f : _7848);
                precise float _9253 = _9250 + ((_7833 || (_7811 == 0.0f)) ? 0.0f : _7852);
                precise float _9254 = _9199 * _9251;
                precise float _9259 = _9204 * _9252;
                precise float _9264 = _9222 * _9253;
                float _9269 = asfloat(_7688);
                precise float _9270 = _9237 * _9269;
                float _9274 = asfloat(_7687);
                precise float _9275 = _9237 * _9274;
                _9288 = asuint(mad((_9246 || (_9274 == 0.0f)) ? 0.0f : _9275, mad(0.75f, mad(_9233, _9084, 1.0f), ((_9205 == 0.0f) || _9220) ? 0.0f : _9223), mad(((_9222 == 0.0f) || (_9253 == 0.0f)) ? 0.0f : _9264, (_9129 || (_9186 == 0.0f)) ? 0.0f : _9187, ((_9124 == 0.0f) || _7950) ? 0.0f : _9176)));
                _9289 = asuint(mad((_9246 || (_9269 == 0.0f)) ? 0.0f : _9270, mad(0.75f, mad(_9216, _9094, 1.0f), ((_9194 == 0.0f) || _9202) ? 0.0f : _9212), mad(((_9204 == 0.0f) || (_9252 == 0.0f)) ? 0.0f : _9259, (_9129 || (_9180 == 0.0f)) ? 0.0f : _9182, ((_9126 == 0.0f) || _7946) ? 0.0f : _9172)));
                _9290 = asuint(mad((_9246 || (_9244 == 0.0f)) ? 0.0f : _9245, mad(0.75f, mad(_9210, _9074, 1.0f), ((_9193 == 0.0f) || _9197) ? 0.0f : _9206), mad(((_9199 == 0.0f) || (_9251 == 0.0f)) ? 0.0f : _9254, (_9129 || (_9127 == 0.0f)) ? 0.0f : _9128, ((_9125 == 0.0f) || _7936) ? 0.0f : _9168)));
            }
            else
            {
                _9288 = 0u;
                _9289 = 0u;
                _9290 = 0u;
            }
            float3 _9304 = float3(asfloat(march_k[451]), asfloat(march_k[452]), asfloat(march_k[453]));
            float4 _9334 = float4(asfloat(march_k[454]), asfloat(march_k[455]), asfloat(march_k[456]), asfloat(march_k[457]));
            float4 _9355 = float4(asfloat(march_k[458]), asfloat(march_k[459]), asfloat(march_k[460]), asfloat(march_k[461]));
            float _9358 = asfloat(march_k[462]);
            precise float _9360 = asfloat(march_k[463]);
            float4 _9379 = float4(asfloat(march_k[464]), asfloat(march_k[465]), asfloat(march_k[466]), asfloat(march_k[467]));
            float _9382 = asfloat(march_k[468]);
            precise float _9384 = _1752 * _9360;
            precise float _9390 = 1.0f + log2((_7054 || (_9360 == 0.0f)) ? 0.0f : _9384);
            precise float _9391 = _7719.w + _9390;
            float4 _9412 = heap_tex2d(march_k[526]).SampleLevel(samp5, float2(mad(_9334.z, _1751, _9334.x), mad(_9334.w, _1750, _9334.y)), ((asuint(_9391) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _9391));
            float4 _9431 = float4(asfloat(march_k[469]), asfloat(march_k[470]), asfloat(march_k[471]), asfloat(march_k[472]));
            float _9434 = asfloat(march_k[473]);
            precise float _9435 = _3866 * _3866;
            float4 _9450 = float4(asfloat(march_k[474]), asfloat(march_k[475]), asfloat(march_k[476]), asfloat(march_k[477]));
            precise float _9456 = asfloat(march_k[478]);
            precise float _9459 = 1.0f - mad(_9431.z, _1752, _9431.y);
            float _9463 = log2(clamp(_9459, 0.0f, 1.0f));
            float _9464 = mad(_9456, clamp(mad(sqrt(mad(_3874, _3874, mad(_3867, _3867, _9435))), _9355.x, _9355.y), 0.0f, 1.0f), _9358);
            precise float _9465 = _9434 * _9463;
            float _9470 = exp2(((_9434 == 0.0f) || (_9463 == 0.0f)) ? 0.0f : _9465);
            float _9471 = mad(_9304.x, _9412.x, _9450.y);
            float _9472 = mad(_9304.y, _9412.y, _9450.z);
            float _9473 = mad(_9304.z, _9412.z, _9450.w);
            precise float _9474 = _9470 * _9471;
            bool _9475 = _9470 == 0.0f;
            float _9478 = (_9475 || (_9471 == 0.0f)) ? 0.0f : _9474;
            precise float _9479 = _9470 * _9472;
            float _9482 = (_9475 || (_9472 == 0.0f)) ? 0.0f : _9479;
            precise float _9483 = _9470 * _9473;
            float _9486 = (_9475 || (_9473 == 0.0f)) ? 0.0f : _9483;
            precise float _9487 = _9478 * _9464;
            bool _9489 = _9464 == 0.0f;
            float _9491 = ((_9478 == 0.0f) || _9489) ? 0.0f : _9487;
            precise float _9492 = _9482 * _9464;
            float _9495 = ((_9482 == 0.0f) || _9489) ? 0.0f : _9492;
            precise float _9496 = _9486 * _9464;
            float _9499 = ((_9486 == 0.0f) || _9489) ? 0.0f : _9496;
            uint _9520;
            if (_9382 == (-1.0f))
            {
                _9520 = 1065353216u;
            }
            else
            {
                precise float _9500 = _1750 - _9379.y;
                precise float _9501 = _1751 - _9379.x;
                precise float _9503 = _9500 * _9500;
                precise float _9506 = asfloat(march_k[479]);
                precise float _9507 = asfloat(march_k[480]);
                float _9508 = mad(_9382, sqrt(mad(_9501, _9501, _9503)), _9507);
                precise float _9509 = _9508 * _9506;
                float _9514 = clamp(((_9508 == 0.0f) || (_9506 == 0.0f)) ? 0.0f : _9509, 0.0f, 1.0f);
                precise float _9515 = (-2.0f) * _9514;
                precise float _9516 = _9515 + 3.0f;
                precise float _9517 = _9514 * _9514;
                _9520 = asuint(mad(_9517, _9516, 9.9999997473787516355514526367188e-05f));
            }
            float _9521 = asfloat(_9520);
            precise float _9522 = _9495 * _9521;
            bool _9524 = _9521 == 0.0f;
            float _9526 = ((_9495 == 0.0f) || _9524) ? 0.0f : _9522;
            precise float _9528 = _7631 + ((_7950 || _7937) ? 0.0f : _7949);
            precise float _9529 = (-0.25f) + _5528;
            precise float _9531 = _9491 * _9521;
            float _9534 = ((_9491 == 0.0f) || _9524) ? 0.0f : _9531;
            precise float _9535 = _9499 * _9521;
            float _9538 = ((_9499 == 0.0f) || _9524) ? 0.0f : _9535;
            precise float _9539 = _7626 + ((_7936 || _7937) ? 0.0f : _7935);
            precise float _9540 = _2231 * _7063;
            float _9543 = ((_2231 == 0.0f) || _7821) ? 0.0f : _9540;
            float _9544 = asfloat(_5507 ? _4980 : 1065353216u);
            precise float _9546 = _9526 * _7610;
            precise float _9550 = 1.33333337306976318359375f * _9529;
            float _9554 = clamp((_9529 == 0.0f) ? 0.0f : _9550, 0.0f, 1.0f);
            precise float _9555 = _7621 + ((_7946 || _7937) ? 0.0f : _7945);
            precise float _9558 = _2227 * _7471;
            float _9561 = ((_2227 == 0.0f) || _7813) ? 0.0f : _9558;
            precise float _9562 = _2207 * _7470;
            float _9565 = ((_2207 == 0.0f) || _7874) ? 0.0f : _9562;
            precise float _9566 = _9534 * _7610;
            precise float _9570 = _9538 * _7610;
            float _9583 = asfloat(march_k[481]);
            precise float _9585 = _9543 * _9554;
            bool _9587 = _9554 == 0.0f;
            float _9589 = ((_9543 == 0.0f) || _9587) ? 0.0f : _9585;
            float _9591 = asfloat(_9289);
            float _9592 = asfloat(_4948);
            precise float _9593 = _9591 * _9592;
            float _9598 = asfloat(_9290);
            float _9599 = asfloat(_4949);
            precise float _9600 = _9598 * _9599;
            precise float _9606 = _9561 * _9554;
            float _9609 = ((_9561 == 0.0f) || _9587) ? 0.0f : _9606;
            float _9611 = asfloat(_9288);
            float _9612 = asfloat(_4947);
            precise float _9613 = _9611 * _9612;
            precise float _9619 = _9565 * _9554;
            float _9622 = ((_9565 == 0.0f) || _9587) ? 0.0f : _9619;
            float _9624 = asfloat(_4946);
            precise float _9625 = _9599 + _9624;
            float _9626 = asfloat(_4945);
            precise float _9627 = _9592 + _9626;
            float _9628 = asfloat(_4944);
            precise float _9629 = _9612 + _9628;
            precise float _9636 = _9625 + _7690;
            uint _9637 = asuint(_9636);
            precise float _9638 = _9627 + _7691;
            uint _9639 = asuint(_9638);
            float _9640 = min(_9589, 0.0f);
            bool _9648 = march_k[482] != 0u;
            float _9650 = (((asuint(_9589) & 2147483647u) > 2139095040u) || _9648) ? min(_9640, _9583) : max(_9640, min(max(_9589, 0.0f), _9583));
            float _9651 = min(_9609, 0.0f);
            float _9659 = (((asuint(_9609) & 2147483647u) > 2139095040u) || _9648) ? min(_9651, _9583) : max(_9651, min(max(_9609, 0.0f), _9583));
            float _9660 = min(_9622, 0.0f);
            float _9668 = (((asuint(_9622) & 2147483647u) > 2139095040u) || _9648) ? min(_9660, _9583) : max(_9660, min(max(_9622, 0.0f), _9583));
            precise float _9671 = _9650 * _7610;
            precise float _9675 = _1740 + _1719;
            _1673 = asuint(_9675);
            precise float _9676 = _9659 * _7610;
            precise float _9681 = _9668 * _7610;
            precise float _9685 = _9629 + _7692;
            uint _9686 = asuint(_9685);
            float _9687 = asfloat(_1210);
            float _9690 = mad(((_9659 == 0.0f) || _7613) ? 0.0f : _9676, _9544, mad(mad(mad(_9544, _9534, ((_7847 == 0.0f) || (_7841 == 0.0f)) ? 0.0f : _7861), _7610, _9539), _7690, mad(mad(((_9534 == 0.0f) || _7613) ? 0.0f : _9566, _9544, (_7633 || (_7626 == 0.0f)) ? 0.0f : _7637), _9624, ((_9598 == 0.0f) || (_9599 == 0.0f)) ? 0.0f : _9600)));
            float _9691 = mad(((_9650 == 0.0f) || _7613) ? 0.0f : _9671, _9544, mad(mad(mad(_9544, _9526, ((_7872 == 0.0f) || (_7842 == 0.0f)) ? 0.0f : _7888), _7610, _9555), _7691, mad(mad(((_9526 == 0.0f) || _7613) ? 0.0f : _9546, _9544, (_7633 || (_7621 == 0.0f)) ? 0.0f : _7632), _9626, ((_9591 == 0.0f) || (_9592 == 0.0f)) ? 0.0f : _9593)));
            float _9692 = mad(((_9668 == 0.0f) || _7613) ? 0.0f : _9681, _9544, mad(mad(mad(_9544, _9538, ((_7924 == 0.0f) || (_7856 == 0.0f)) ? 0.0f : _7940), _7610, _9528), _7692, mad(mad(((_9538 == 0.0f) || _7613) ? 0.0f : _9570, _9544, (_7633 || (_7631 == 0.0f)) ? 0.0f : _7641), _9628, ((_9611 == 0.0f) || (_9612 == 0.0f)) ? 0.0f : _9613)));
            float _9699 = (((_9637 | _9639) & 2147483647u) == 0u) ? asfloat(_9637 & _9639) : max(_9636, _9638);
            uint _9701 = asuint(_9699);
            float _9707 = (((_9701 | _9686) & 2147483647u) == 0u) ? asfloat(_9701 & _9686) : max(_9699, _9685);
            uint _9708 = asuint(_9707);
            float _9709 = asfloat(_5286);
            float _9718 = (((897988541u | _5286) & 2147483647u) == 0u) ? asfloat(897988541u & _5286) : max(9.9999999747524270787835121154785e-07f, _9709);
            float _9719 = asfloat(_5285);
            float _9726 = (((897988541u | _5285) & 2147483647u) == 0u) ? asfloat(897988541u & _5285) : max(9.9999999747524270787835121154785e-07f, _9719);
            float _9727 = asfloat(_5287);
            float _9734 = (((897988541u | _5287) & 2147483647u) == 0u) ? asfloat(897988541u & _5287) : max(9.9999999747524270787835121154785e-07f, _9727);
            if ((_9687 < _9675) ? (!(_1719 < _9687)) : true)
            {
                _1689 = _1688;
                _1691 = _1690;
                _1693 = _1692;
                _1695 = _1694;
                _1707 = _1706;
                _1709 = _1708;
                _1711 = _1710;
            }
            else
            {
                precise float _9737 = _9687 - _1719;
                precise float _9738 = 1.0f / _9718;
                precise float _9739 = (-1.44269502162933349609375f) * _9737;
                float _9741 = (_9737 == 0.0f) ? 0.0f : _9739;
                precise float _9742 = 1.0f / _9734;
                precise float _9743 = _9741 * _9709;
                bool _9744 = _9741 == 0.0f;
                precise float _9748 = _9741 * _9719;
                precise float _9752 = _9741 * _9727;
                precise float _9756 = 1.0f / _9726;
                float _9757 = exp2((_9744 || (_9709 == 0.0f)) ? 0.0f : _9743);
                float _9758 = exp2((_9744 || (_9719 == 0.0f)) ? 0.0f : _9748);
                float _9759 = exp2((_9744 || (_9727 == 0.0f)) ? 0.0f : _9752);
                precise float _9760 = 1.0f - _9757;
                precise float _9761 = 1.0f - _9758;
                precise float _9762 = _9760 * _9690;
                float _9766 = ((_9760 == 0.0f) || (_9690 == 0.0f)) ? 0.0f : _9762;
                float _9767 = asfloat(_1696);
                precise float _9768 = _9757 * _9767;
                precise float _9774 = 1.0f - _9759;
                precise float _9775 = _9761 * _9691;
                float _9779 = ((_9761 == 0.0f) || (_9691 == 0.0f)) ? 0.0f : _9775;
                precise float _9780 = _9766 * _9738;
                precise float _9785 = _9774 * _9692;
                float _9789 = ((_9774 == 0.0f) || (_9692 == 0.0f)) ? 0.0f : _9785;
                precise float _9790 = _9779 * _9756;
                float _9795 = asfloat(_1701);
                precise float _9796 = _9759 * _9795;
                precise float _9805 = _9789 * _9742;
                float _9810 = asfloat(_1699);
                precise float _9811 = _9758 * _9810;
                _1689 = 1u;
                _1691 = asuint(mad(((_9789 == 0.0f) || (_9742 == 0.0f)) ? 0.0f : _9805, _9795, asfloat(_1670)));
                _1693 = asuint(mad(((_9779 == 0.0f) || (_9756 == 0.0f)) ? 0.0f : _9790, _9810, asfloat(_1668)));
                _1695 = asuint(mad(((_9766 == 0.0f) || (_9738 == 0.0f)) ? 0.0f : _9780, _9767, asfloat(_1666)));
                _1707 = asuint(((_9759 == 0.0f) || (_9795 == 0.0f)) ? 0.0f : _9796);
                _1709 = asuint(((_9757 == 0.0f) || (_9767 == 0.0f)) ? 0.0f : _9768);
                _1711 = asuint(((_9758 == 0.0f) || (_9810 == 0.0f)) ? 0.0f : _9811);
            }
            precise float _9823 = (-1.44269502162933349609375f) * _1740;
            float _9825 = (_1740 == 0.0f) ? 0.0f : _9823;
            float _9826 = asfloat(_3505);
            precise float _9827 = 1.0f / _9826;
            bool _9828 = 0.0f < _9826;
            float _9829 = asfloat(_1686);
            precise float _9830 = _1719 - _9829;
            precise float _9831 = _9825 * _9709;
            bool _9832 = _9825 == 0.0f;
            precise float _9836 = _9825 * _9727;
            precise float _9840 = _9825 * _9719;
            precise float _9844 = 1.0f / _9718;
            float _9845 = asfloat(_3507);
            precise float _9846 = _9845 * _9827;
            bool _9848 = _9827 == 0.0f;
            float _9852 = asfloat(_3504);
            precise float _9853 = _9852 * _9827;
            float _9858 = exp2((_9832 || (_9709 == 0.0f)) ? 0.0f : _9831);
            float _9859 = exp2((_9832 || (_9719 == 0.0f)) ? 0.0f : _9840);
            precise float _9861 = asfloat(_1660) + 1.0f;
            float _9863 = exp2((_9832 || (_9727 == 0.0f)) ? 0.0f : _9836);
            precise float _9864 = 1.0f - _9858;
            _1661 = WaveReadLaneFirst(asuint(_9861));
            precise float _9865 = 1.0f / _9734;
            precise float _9866 = _9864 * _9690;
            float _9870 = ((_9864 == 0.0f) || (_9690 == 0.0f)) ? 0.0f : _9866;
            precise float _9871 = 1.0f - _9859;
            float _9872 = asfloat(_3506);
            precise float _9873 = _9872 * _9827;
            precise float _9878 = 1.0f - _9863;
            precise float _9879 = 1.0f / _9726;
            precise float _9880 = _9871 * _9691;
            float _9884 = ((_9871 == 0.0f) || (_9691 == 0.0f)) ? 0.0f : _9880;
            precise float _9885 = _9870 * _9844;
            float _9889 = ((_9870 == 0.0f) || (_9844 == 0.0f)) ? 0.0f : _9885;
            uint _9890 = asuint(_9889);
            precise float _9891 = _9878 * _9692;
            float _9895 = ((_9878 == 0.0f) || (_9692 == 0.0f)) ? 0.0f : _9891;
            precise float _9896 = asfloat(march_k[483]);
            float _9897 = asfloat(_1696);
            float _9899 = mad(_9889, _9897, asfloat(_1666));
            _1667 = asuint(_9899);
            precise float _9900 = _9858 * _9897;
            float _9904 = ((_9858 == 0.0f) || (_9897 == 0.0f)) ? 0.0f : _9900;
            _1698 = asuint(_9904);
            precise float _9905 = _9895 * _9865;
            float _9909 = ((_9895 == 0.0f) || (_9865 == 0.0f)) ? 0.0f : _9905;
            uint _9910 = asuint(_9909);
            precise float _9911 = _9884 * _9879;
            float _9915 = ((_9884 == 0.0f) || (_9879 == 0.0f)) ? 0.0f : _9911;
            uint _9916 = asuint(_9915);
            float _9919 = asfloat(_1701);
            float _9921 = mad(_9909, _9919, asfloat(_1670));
            _1671 = asuint(_9921);
            float _9928 = (((_9890 | _9916) & 2147483647u) == 0u) ? asfloat(_9890 & _9916) : max(_9889, _9915);
            uint _9930 = asuint(_9928);
            float _9936 = (((_9930 | _9910) & 2147483647u) == 0u) ? asfloat(_9930 & _9910) : max(_9928, _9909);
            uint _9937 = asuint(_9936);
            float _9938 = asfloat(_1699);
            float _9940 = mad(_9915, _9938, asfloat(_1668));
            _1669 = asuint(_9940);
            precise float _9941 = _9904 * _9904;
            precise float _9942 = _9863 * _9919;
            float _9946 = ((_9863 == 0.0f) || (_9919 == 0.0f)) ? 0.0f : _9942;
            _1702 = asuint(_9946);
            float _9956 = (((730643660u | _9937) & 2147483647u) == 0u) ? asfloat(730643660u & _9937) : max(9.9999999600419720025001879548654e-13f, _9936);
            precise float _9957 = _9675 * _9896;
            bool _9958 = _9675 == 0.0f;
            float _9962 = clamp((_9958 || (_9896 == 0.0f)) ? 0.0f : _9957, 0.0f, 1.0f);
            precise float _9963 = _9941 * _9941;
            precise float _9964 = _9859 * _9938;
            float _9968 = ((_9859 == 0.0f) || (_9938 == 0.0f)) ? 0.0f : _9964;
            _1700 = asuint(_9968);
            _1681 = asuint(mad(_9956, _1719, asfloat(_1680)));
            precise float _9972 = _9956 + asfloat(_1674);
            _1675 = asuint(_9972);
            _1683 = asuint(mad(asfloat(_9828 ? asuint(((_9845 == 0.0f) || _9848) ? 0.0f : _9846) : 0u), _9956, asfloat(_1682)));
            _1679 = asuint(mad(asfloat(_9828 ? asuint(((_9872 == 0.0f) || _9848) ? 0.0f : _9873) : 0u), _9956, asfloat(_1678)));
            _1677 = asuint(mad(asfloat(_9828 ? asuint(((_9852 == 0.0f) || _9848) ? 0.0f : _9853) : 0u), _9956, asfloat(_1676)));
            _1687 = asuint(mad(_9963, _9830, _9829));
            precise float _9984 = _9956 + asfloat(_1684);
            _1685 = asuint(_9984);
            uint _10226;
            if (1.0f > _9962)
            {
                precise float _9986 = asfloat(march_k[484]);
                float4 _10003 = float4(asfloat(march_k[485]), asfloat(march_k[486]), asfloat(march_k[487]), asfloat(march_k[488]));
                float _10004 = asfloat(march_k[489]);
                float _10005 = asfloat(march_k[490]);
                float _10007 = asfloat(march_k[491]);
                float _10031 = asfloat(march_k[492]);
                float _10041 = asfloat(march_k[493]);
                float _10050 = asfloat(march_k[494]);
                float _10051 = asfloat(march_k[495]);
                float _10052 = asfloat(march_k[496]);
                float _10053 = log2(mad(_10003.z, _9675, 1.0f));
                precise float _10054 = asfloat(march_k[497]);
                precise float _10056 = _10050 * _519;
                precise float _10060 = asfloat(march_k[498]);
                precise float _10062 = _10051 * _536;
                precise float _10066 = asfloat(march_k[499]);
                float _10068 = floor(((_10050 == 0.0f) || _1127) ? 0.0f : _10056);
                float _10070 = floor(((_10051 == 0.0f) || _1122) ? 0.0f : _10062);
                precise float _10072 = _10007 * _10053;
                float _10076 = ((_10007 == 0.0f) || (_10053 == 0.0f)) ? 0.0f : _10072;
                uint _10078 = asuint(_10054) | asuint(_10068);
                precise float _10083 = asfloat(march_k[500]);
                uint _10085 = asuint(_10060) | asuint(_10070);
                precise float _10090 = _10052 * _10076;
                float _10115 = floor(((_10052 == 0.0f) || (_10076 == 0.0f)) ? 0.0f : _10090);
                float _10117 = asfloat(_1712);
                precise float _10118 = 1.0f - _10117;
                uint _10122 = asuint(_10066) | asuint(_10115);
                float _10133 = (((_1698 | _1700) & 2147483647u) == 0u) ? asfloat(_1698 & _1700) : max(_9904, _9968);
                uint _10135 = asuint(_10133);
                uint _10142 = uint(int(((_10122 & 2147483647u) == 0u) ? asfloat(_10122) : min(_10066, _10115)));
                precise float _10143 = 1.0f - ((((_10135 | _1702) & 2147483647u) == 0u) ? asfloat(_10135 & _1702) : max(_10133, _9946));
                float _10160 = float(int(_10142));
                precise float _10161 = _10004 * _9675;
                precise float _10165 = _10041 * _10160;
                float _10169 = ((_10041 == 0.0f) || (_10160 == 0.0f)) ? 0.0f : _10165;
                precise float _10171 = _10031 * _10169;
                precise float _10177 = (-1.0f) + exp2(((_10004 == 0.0f) || _9958) ? 0.0f : _10161);
                precise float _10178 = _10005 * _10177;
                precise float _10184 = (-1.0f) + exp2(((_10031 == 0.0f) || (_10169 == 0.0f)) ? 0.0f : _10171);
                float _10185 = mad(clamp(((_10005 == 0.0f) || (_10177 == 0.0f)) ? 0.0f : _10178, 0.0f, 1.0f), mad(mad(_9962, _10083, 1.0f), _1362, -0.100000001490116119384765625f), 0.100000001490116119384765625f);
                precise float _10187 = asfloat(march_k[501]);
                float _10188 = mad(_10184, _10187, _9675);
                precise float _10194 = (-0.0f) - clamp(_10118, 0.0f, 1.0f);
                float _10196 = clamp(mad(_10194, _9962, heap_tex3d(march_k[527]).SampleLevel(samp0, float3(_536, _519, _10076), 0.0f).x), 0.0f, 1.0f);
                float _10197 = mad(0.100000001490116119384765625f, _10143, 1.0f);
                float _10198 = mad(_9986, _10196, 1.0f);
                precise float _10199 = _10117 - _10196;
                precise float _10206 = heap_tex3d(march_k[528]).Load(int4(uint3(uint(int(((_10085 & 2147483647u) == 0u) ? asfloat(_10085) : min(_10060, _10070))), uint(int(((_10078 & 2147483647u) == 0u) ? asfloat(_10078) : min(_10054, _10068))), _10142), 0u)).x - (((asuint(_10188) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _10188));
                precise float _10207 = _10198 * _10185;
                float _10211 = ((_10198 == 0.0f) || (_10185 == 0.0f)) ? 0.0f : _10207;
                precise float _10213 = _10197 * _10206;
                float _10217 = ((_10197 == 0.0f) || (_10206 == 0.0f)) ? 0.0f : _10213;
                uint _10220 = asuint(_10211) | asuint(_10217);
                _1713 = asuint(((asuint(_10199) & 2147483647u) == 0u) ? 0.0f : max(0.0f, _10199));
                _10226 = asuint(((_10220 & 2147483647u) == 0u) ? asfloat(_10220) : min(_10211, _10217));
            }
            else
            {
                _1713 = _1712;
                _10226 = _1741;
            }
            _1716 = asuint((((1036831949u | _10226) & 2147483647u) == 0u) ? asfloat(1036831949u & _10226) : max(0.100000001490116119384765625f, asfloat(_10226)));
            if (_607)
            {
                float _10261 = asfloat(march_k[502]);
                precise float _10262 = asfloat(march_k[503]);
                float _10266 = asfloat(march_k[504]);
                float _10267 = asfloat(_1703);
                precise float _10268 = _10267 * _10262;
                bool _10270 = march_k[505] != 0u;
                precise float _10274 = _9675 * _10262;
                float _10280 = log2(mad(clamp(((_10267 == 0.0f) || _10270) ? 0.0f : _10268, 0.0f, 1.0f), _10261, 1.0f));
                float _10281 = log2(mad(clamp((_9958 || _10270) ? 0.0f : _10274, 0.0f, 1.0f), _10261, 1.0f));
                precise float _10282 = _10266 * _10280;
                bool _10283 = march_k[506] != 0u;
                precise float _10287 = _10266 * _10281;
                uint _10291 = uint(int((_10283 || (_10280 == 0.0f)) ? 0.0f : _10282));
                uint _10292 = uint(int((_10283 || (_10281 == 0.0f)) ? 0.0f : _10287));
                if (int(_10291) < int(_10292))
                {
                    bool _11625;
                    uint _10294 = 0u;
                    uint _10296 = _10291;
                    uint _10297;
                    bool _10328;
                    for (;;)
                    {
                        heap_rwtex3d(march_k[529])[uint3(_436, _437, _10296)] = float4(_9899, _9940, _9921, 0.0f);
                        heap_rwtex3d(march_k[530])[uint3(_436, _437, _10296)] = float4(_9904, _9968, _9946, 1.0f);
                        _10297 = 1u + _10296;
                        _10328 = _10297 == _10292;
                        if (_10328)
                        {
                            _11625 = false;
                            break;
                        }
                        else
                        {
                            uint _10295 = _10294 + 1u;
                            if (_10295 < 4096u)
                            {
                                _10294 = _10295;
                                _10296 = _10297;
                                continue;
                            }
                            else
                            {
                                _11625 = true;
                                break;
                            }
                        }
                    }
                    if (_11625)
                    {
                        _11611 = false;
                        _11631 = _1661;
                        _11633 = _801;
                        _11635 = _1667;
                        _11637 = _1669;
                        _11639 = _1671;
                        _11641 = _1673;
                        _11643 = _1675;
                        _11645 = _1677;
                        _11647 = _1679;
                        _11649 = _1681;
                        _11651 = _1683;
                        _11653 = _1685;
                        _11655 = _1687;
                        _11657 = _1689;
                        _11659 = _1691;
                        _11661 = _1693;
                        _11663 = _1695;
                        _11665 = _1698;
                        _11667 = _1700;
                        _11669 = _1702;
                        _11671 = _1707;
                        _11673 = _1709;
                        _11675 = _1711;
                        break;
                    }
                }
            }
            _1663 = _1662 + 1u;
            float _10343 = asfloat(_1705);
            _1665 = (_9675 > _1155) ? _1664 : asuint((((_1664 | _9708) & 2147483647u) == 0u) ? asfloat(_1664 & _9708) : max(asfloat(_1664), _9707));
            if ((int(_1663) > int(9999u)) ? false : (((0.0f < _10343) || (0.0f > _10343)) ? false : ((_9675 > _1136) ? false : ((_1226 >= _9946) ? ((_1226 >= _9968) ? (!(_1226 >= _9904)) : true) : true))))
            {
                uint _1659 = _1658 + 1u;
                if (_1659 < 4096u)
                {
                    _1658 = _1659;
                    _1660 = _1661;
                    _1662 = _1663;
                    _1664 = _1665;
                    _1666 = _1667;
                    _1668 = _1669;
                    _1670 = _1671;
                    _1672 = _1673;
                    _1674 = _1675;
                    _1676 = _1677;
                    _1678 = _1679;
                    _1680 = _1681;
                    _1682 = _1683;
                    _1684 = _1685;
                    _1686 = _1687;
                    _1688 = _1689;
                    _1690 = _1691;
                    _1692 = _1693;
                    _1694 = _1695;
                    _1696 = _1698;
                    _1699 = _1700;
                    _1701 = _1702;
                    _1703 = _1673;
                    _1704 = _1705;
                    _1706 = _1707;
                    _1708 = _1709;
                    _1710 = _1711;
                    _1712 = _1713;
                    _1714 = _1716;
                    _1717 = _1718;
                    continue;
                }
                else
                {
                    _11611 = false;
                    _11631 = _1661;
                    _11633 = _1665;
                    _11635 = _1667;
                    _11637 = _1669;
                    _11639 = _1671;
                    _11641 = _1673;
                    _11643 = _1675;
                    _11645 = _1677;
                    _11647 = _1679;
                    _11649 = _1681;
                    _11651 = _1683;
                    _11653 = _1685;
                    _11655 = _1687;
                    _11657 = _1689;
                    _11659 = _1691;
                    _11661 = _1693;
                    _11663 = _1695;
                    _11665 = _1698;
                    _11667 = _1700;
                    _11669 = _1702;
                    _11671 = _1707;
                    _11673 = _1709;
                    _11675 = _1711;
                    break;
                }
            }
            else
            {
                _11611 = true;
                _11631 = _1661;
                _11633 = _1665;
                _11635 = _1667;
                _11637 = _1669;
                _11639 = _1671;
                _11641 = _1673;
                _11643 = _1675;
                _11645 = _1677;
                _11647 = _1679;
                _11649 = _1681;
                _11651 = _1683;
                _11653 = _1685;
                _11655 = _1687;
                _11657 = _1689;
                _11659 = _1691;
                _11661 = _1693;
                _11663 = _1695;
                _11665 = _1698;
                _11667 = _1700;
                _11669 = _1702;
                _11671 = _1707;
                _11673 = _1709;
                _11675 = _1711;
                break;
            }
        }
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
        uint _11744;
        bool _11848;
        if (_11611)
        {
            _11720 = _11633;
            _11721 = _11635;
            _11722 = _11637;
            _11723 = _11639;
            _11724 = _11643;
            _11725 = _11645;
            _11726 = _11647;
            _11727 = _11649;
            _11728 = _11651;
            _11729 = _11653;
            _11730 = _11655;
            _11731 = _11657;
            _11732 = _11659;
            _11733 = _11661;
            _11734 = _11663;
            _11735 = _11665;
            _11736 = _11667;
            _11737 = _11669;
            _11738 = _1705;
            _11739 = _11671;
            _11740 = _11673;
            _11741 = _11675;
            _11742 = _11641;
            _11743 = _11631;
            _11744 = _11641;
            _11848 = true;
        }
        else
        {
            _11720 = _801;
            _11721 = _801;
            _11722 = _801;
            _11723 = _801;
            _11724 = _801;
            _11725 = _801;
            _11726 = _801;
            _11727 = _801;
            _11728 = _801;
            _11729 = _801;
            _11730 = _801;
            _11731 = _801;
            _11732 = _801;
            _11733 = _801;
            _11734 = _801;
            _11735 = _801;
            _11736 = _801;
            _11737 = _801;
            _11738 = _801;
            _11739 = _801;
            _11740 = _801;
            _11741 = _801;
            _11742 = _801;
            _11743 = _801;
            _11744 = _801;
            _11848 = false;
        }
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
        _10381 = _11744;
        _11609 = _11848;
    }
    if (_11609)
    {
        bool _11627;
        if (_607)
        {
            uint _10382 = 576u + _761;
            uint _10390 = 592u + _761;
            float _10397 = asfloat(heap_bab(_750).Load((min(((_10390 < _761) ? 592u : _10390), 2147483584u) >> 2u) << 2u));
            uint _10398 = 596u + _761;
            float _10405 = asfloat(heap_bab(_750).Load((min(((_10398 < _761) ? 596u : _10398), 2147483584u) >> 2u) << 2u));
            precise float _10406 = 1.0f / asfloat(heap_bab(_750).Load((min(((_10382 < _761) ? 576u : _10382), 2147483584u) >> 2u) << 2u));
            float _10407 = asfloat(_10381);
            precise float _10408 = _10407 * _10406;
            bool _10410 = _10406 == 0.0f;
            precise float _10415 = 68.0f * _10397;
            float _10417 = (_10397 == 0.0f) ? 0.0f : _10415;
            float _10418 = log2(mad(clamp(((_10407 == 0.0f) || _10410) ? 0.0f : _10408, 0.0f, 1.0f), _10405, 1.0f));
            precise float _10419 = _10417 * _10418;
            bool _10420 = _10417 == 0.0f;
            uint _10424 = uint(int((_10420 || (_10418 == 0.0f)) ? 0.0f : _10419));
            bool _11852;
            if (int(68u) > int(_10424))
            {
                precise float _10426 = _1136 * _10406;
                float _10432 = log2(mad(clamp(((_1136 == 0.0f) || _10410) ? 0.0f : _10426, 0.0f, 1.0f), _10405, 1.0f));
                precise float _10433 = _10417 * _10432;
                uint _10437 = uint(int((_10420 || (_10432 == 0.0f)) ? 0.0f : _10433));
                bool _11629;
                uint _10438 = 0u;
                uint _10440 = _10424;
                uint _10441;
                bool _10479;
                for (;;)
                {
                    heap_rwtex3d(min(asuint(asfloat(table_lists.Load((min((((_107 + 384u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint3(_436, _437, _10440)] = float4(asfloat(_10358), asfloat(_10359), asfloat(_10360), 0.0f);
                    heap_rwtex3d(min(asuint(asfloat(table_lists.Load((min((((_107 + 352u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint3(_436, _437, _10440)] = float4(asfloat(_10372), asfloat(_10373), asfloat(_10374), asfloat((int(_10440) > int(_10437)) ? 0u : 1065353216u));
                    _10441 = 1u + _10440;
                    _10479 = 68u == _10441;
                    if (_10479)
                    {
                        _11629 = true;
                        break;
                    }
                    else
                    {
                        uint _10439 = _10438 + 1u;
                        if (_10439 < 4096u)
                        {
                            _10438 = _10439;
                            _10440 = _10441;
                            continue;
                        }
                        else
                        {
                            _11629 = false;
                            break;
                        }
                    }
                }
                bool _11851;
                if (_11629)
                {
                    _11851 = true;
                }
                else
                {
                    _11851 = false;
                }
                _11852 = _11851;
            }
            else
            {
                _11852 = true;
            }
            _11627 = _11852;
        }
        else
        {
            _11627 = true;
        }
        if (_11627)
        {
            precise float _10481 = 1.0f - _1226;
            precise float _10483 = asfloat(_10373) - _1226;
            precise float _10485 = asfloat(_10374) - _1226;
            precise float _10487 = asfloat(_10377) - _1226;
            precise float _10489 = asfloat(_10378) - _1226;
            precise float _10490 = 1.0f / _10481;
            uint _10492 = WaveReadLaneFirst(asuint(_10490));
            uint _10493 = 56u + _211;
            uint _10503 = (_10492 >> 23u) & 255u;
            bool _10507 = _10503 == 255u;
            bool _10508 = (_10492 & 8388607u) == 0u;
            uint _10513 = _10507 ? 9u : ((_10503 == 0u) ? (_10508 ? 6u : 7u) : 8u);
            precise float _10526 = asfloat(_10372) - _1226;
            precise float _10528 = asfloat(_10376) - _1226;
            float _10531 = asfloat((((516u >> (((!_10508) && _10507) ? uint((_10492 & 4194304u) != 0u) : (((_10492 >> 31u) != 0u) ? (11u - _10513) : _10513))) & 1u) != 0u) ? (_10492 & 2147483647u) : _10492);
            precise float _10532 = _10531 * _10489;
            bool _10533 = _10531 == 0.0f;
            precise float _10539 = _10531 * _10526;
            float _10543 = clamp((_10533 || (_10526 == 0.0f)) ? 0.0f : _10539, 0.0f, 1.0f);
            precise float _10545 = _10531 * _10485;
            float _10549 = clamp((_10533 || (_10485 == 0.0f)) ? 0.0f : _10545, 0.0f, 1.0f);
            precise float _10551 = _10531 * _10483;
            float _10555 = clamp((_10533 || (_10483 == 0.0f)) ? 0.0f : _10551, 0.0f, 1.0f);
            precise float _10557 = _10531 * _10487;
            precise float _10563 = _10531 * _10528;
            float _10569 = asfloat(_10379);
            uint _10749;
            uint _10750;
            uint _10751;
            uint _10752;
            uint _10753;
            uint _10754;
            uint _10755;
            uint _10756;
            uint _10757;
            if ((asfloat(heap_bab(_198).Load((min(((_10493 < _211) ? 56u : _10493), 2147483584u) >> 2u) << 2u)) < _10569) ? (!(0.0f < asfloat(_10375))) : true)
            {
                _10749 = asuint(_10549);
                _10750 = asuint(_10555);
                _10751 = _10358;
                _10752 = _10359;
                _10753 = _10360;
                _10754 = _10361;
                _10755 = _10364;
                _10756 = _10367;
                _10757 = asuint(_10543);
            }
            else
            {
                uint _10575 = 1772u + _292;
                uint _10584 = 1776u + _292;
                uint _10593 = 1760u + _292;
                uint _10602 = 1764u + _292;
                float4 _10627 = heap_tex2d(min(asuint(asfloat(table_lists.Load((min((((_108 + 608u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT)).SampleLevel(samp0, float2(mad(asfloat(heap_bab(_281).Load((min(((_10593 < _292) ? 1760u : _10593), 2147483584u) >> 2u) << 2u)), mad(_10569, _608, _884), asfloat(heap_bab(_281).Load((min(((_10575 < _292) ? 1772u : _10575), 2147483584u) >> 2u) << 2u))), mad(asfloat(heap_bab(_281).Load((min(((_10602 < _292) ? 1764u : _10602), 2147483584u) >> 2u) << 2u)), mad(_10569, _609, _837), asfloat(heap_bab(_281).Load((min(((_10584 < _292) ? 1776u : _10584), 2147483584u) >> 2u) << 2u)))), 0.0f);
                float _10629 = _10627.x;
                float _10630 = _10627.y;
                float _10631 = _10627.z;
                uint _10634 = min((_130 + 2576u), 2147483584u) >> 2u;
                float2 _10641 = asfloat(larp_raw_load2(_131, _10634));
                uint _10652 = asuint(asfloat(table_lists.Load((min((((_108 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
                bool _10654 = (_10652 >> 31u) != 0u;
                uint _10668 = _10654 ? (_10652 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_10652, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
                uint _10669 = 8u + _10668;
                float _10676 = asfloat(heap_bab(min((_10654 ? HEAP_VIEW_SLOT : _10652), NULL_SLOT)).Load((min(((_10669 < _10668) ? 8u : _10669), 2147483584u) >> 2u) << 2u));
                float _10678 = clamp(mad(_10569, _10641.x, _10641.y), 0.0f, 1.0f);
                uint _10679 = asuint(_10678);
                float _10687 = (((1028443341u | _10679) & 2147483647u) == 0u) ? asfloat(1028443341u & _10679) : max(0.0500000007450580596923828125f, _10678);
                precise float _10688 = _10676 * _10629;
                bool _10689 = _10676 == 0.0f;
                float _10692 = (_10689 || (_10629 == 0.0f)) ? 0.0f : _10688;
                uint _10693 = asuint(_10692);
                precise float _10694 = _10676 * _10630;
                float _10697 = (_10689 || (_10630 == 0.0f)) ? 0.0f : _10694;
                uint _10698 = asuint(_10697);
                precise float _10699 = _10676 * _10631;
                float _10702 = (_10689 || (_10631 == 0.0f)) ? 0.0f : _10699;
                uint _10703 = asuint(_10702);
                precise float _10704 = _10692 * _10543;
                precise float _10709 = _10697 * _10555;
                precise float _10714 = _10702 * _10549;
                float _10725 = (((_10693 | _10698) & 2147483647u) == 0u) ? asfloat(_10693 & _10698) : max(_10692, _10697);
                uint _10727 = asuint(_10725);
                float _10733 = (((_10727 | _10703) & 2147483647u) == 0u) ? asfloat(_10727 & _10703) : max(_10725, _10702);
                precise float _10747 = _10733 + asfloat(_10361);
                _10749 = 0u;
                _10750 = 0u;
                _10751 = asuint(mad(((_10692 == 0.0f) || (_10543 == 0.0f)) ? 0.0f : _10704, _10687, asfloat(_10358)));
                _10752 = asuint(mad(((_10697 == 0.0f) || (_10555 == 0.0f)) ? 0.0f : _10709, _10687, asfloat(_10359)));
                _10753 = asuint(mad(((_10702 == 0.0f) || (_10549 == 0.0f)) ? 0.0f : _10714, _10687, asfloat(_10360)));
                _10754 = asuint(_10747);
                _10755 = asuint(mad(_10733, _10569, asfloat(_10364)));
                _10756 = _10379;
                _10757 = 0u;
            }
            precise float _10760 = _816 + _816;
            bool _10761 = (0u != _10368) || (0u == _1211);
            float _10766 = asfloat(_10756);
            uint _10768 = _10756 | _421;
            uint _10820;
            uint _10821;
            uint _10822;
            if (_10760 > _420)
            {
                uint _10781 = min((_130 + 2576u), 2147483584u) >> 2u;
                float2 _10788 = asfloat(larp_raw_load2(_131, _10781));
                float _10792 = clamp(mad(_420, _10788.x, _10788.y), 0.0f, 1.0f);
                uint _10793 = asuint(_10792);
                float _10800 = (((1028443341u | _10793) & 2147483647u) == 0u) ? asfloat(1028443341u & _10793) : max(0.0500000007450580596923828125f, _10792);
                float _10801 = asfloat(_10757);
                precise float _10802 = _10800 * _10801;
                bool _10803 = _10800 == 0.0f;
                float _10808 = asfloat(_10750);
                precise float _10809 = _10800 * _10808;
                float _10814 = asfloat(_10749);
                precise float _10815 = _10800 * _10814;
                _10820 = asuint((_10803 || (_10814 == 0.0f)) ? 0.0f : _10815);
                _10821 = asuint((_10803 || (_10808 == 0.0f)) ? 0.0f : _10809);
                _10822 = asuint((_10803 || (_10801 == 0.0f)) ? 0.0f : _10802);
            }
            else
            {
                _10820 = _10749;
                _10821 = _10750;
                _10822 = _10757;
            }
            float _10823 = asfloat(_10754);
            precise float _10824 = 1.0f / _10823;
            bool _10825 = 0.0f < _10823;
            float _10826 = asfloat(_10366);
            precise float _10827 = 1.0f / _10826;
            bool _10828 = 0.0f < _10826;
            float _10837 = asfloat(_10755);
            precise float _10838 = _10837 * _10824;
            float _10844 = asfloat(_10365);
            precise float _10845 = _10844 * _10827;
            bool _10847 = _10827 == 0.0f;
            uint _10851 = _10825 ? asuint(((_10837 == 0.0f) || (_10824 == 0.0f)) ? 0.0f : _10838) : _10755;
            float _10854 = asfloat(_10363);
            precise float _10855 = _10854 * _10827;
            float _10860 = asfloat(_10362);
            precise float _10861 = _10860 * _10827;
            precise float _10867 = 0.5f - _536;
            uint _10871 = min((_130 + 2576u), 2147483584u) >> 2u;
            float2 _10878 = asfloat(larp_raw_load2(_131, _10871));
            uint _10884 = min((_714 + 416u), 2147483584u) >> 2u;
            float4 _10894 = asfloat(uint4(heap_bab(_715).Load((_10884) << 2u), heap_bab(_715).Load((_10884 + 1u) << 2u), _801, heap_bab(_715).Load((_10884 + 3u) << 2u)));
            float _10895 = _10894.x;
            float _10896 = _10894.y;
            float _10897 = _10894.w;
            uint _10900 = min((_714 + 432u), 2147483584u) >> 2u;
            float4 _10910 = asfloat(uint4(heap_bab(_715).Load((_10900) << 2u), heap_bab(_715).Load((_10900 + 1u) << 2u), _801, heap_bab(_715).Load((_10900 + 3u) << 2u)));
            uint _10916 = min((_714 + 448u), 2147483584u) >> 2u;
            float4 _10926 = asfloat(uint4(heap_bab(_715).Load((_10916) << 2u), heap_bab(_715).Load((_10916 + 1u) << 2u), _801, heap_bab(_715).Load((_10916 + 3u) << 2u)));
            uint _10933 = min((_714 + 464u), 2147483584u) >> 2u;
            float4 _10943 = asfloat(uint4(heap_bab(_715).Load((_10933) << 2u), heap_bab(_715).Load((_10933 + 1u) << 2u), _801, heap_bab(_715).Load((_10933 + 3u) << 2u)));
            float _10949 = asfloat((_10825 || (0.0f > _10823)) ? _10851 : ((_10766 > _1212) ? asuint(((_10768 & 2147483647u) == 0u) ? asfloat(_10768) : min(_10766, _420)) : _421));
            uint _10961 = asuint(asfloat(table_lists.Load((min((((_108 + 192u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u)));
            bool _10963 = (_10961 >> 31u) != 0u;
            uint _10977 = _10963 ? (_10961 << 4u) : asuint(asfloat(view_shifts.Load((min((min(_10961, 2097151u) << 2u), 2147483584u) >> 2u) << 2u)));
            uint _10978 = 4u + _10977;
            float _10985 = asfloat(heap_bab(min((_10963 ? HEAP_VIEW_SLOT : _10961), NULL_SLOT)).Load((min(((_10978 < _10977) ? 4u : _10978), 2147483584u) >> 2u) << 2u));
            precise float _10986 = 0.5f - _519;
            precise float _10988 = mad(_10949, _608, _884) + asfloat(_10828 ? asuint(((_10844 == 0.0f) || _10847) ? 0.0f : _10845) : 0u);
            precise float _10990 = mad(_10949, _609, _837) + asfloat(_10828 ? asuint(((_10854 == 0.0f) || _10847) ? 0.0f : _10855) : 0u);
            precise float _10991 = 1.0f / ((((1065353216u | _10380) & 2147483647u) == 0u) ? asfloat(1065353216u & _10380) : max(1.0f, asfloat(_10380)));
            precise float _10993 = mad(_10949, _610, _839) + asfloat(_10828 ? asuint(((_10860 == 0.0f) || _10847) ? 0.0f : _10861) : 0u);
            precise float _10994 = _733 + _10988;
            precise float _10995 = _734 + _10990;
            precise float _10996 = _735 + _10993;
            float _10999 = clamp(mad(asfloat(_1210), _10878.x, _10878.y), 0.0f, 1.0f);
            uint _11000 = asuint(_10999);
            precise float _11001 = _10823 * _10991;
            precise float _11006 = _10897 * _10994;
            bool _11008 = _10994 == 0.0f;
            precise float _11011 = _10895 * _10994;
            precise float _11015 = _10896 * _10994;
            float _11025 = (((1028443341u | _11000) & 2147483647u) == 0u) ? asfloat(1028443341u & _11000) : max(0.0500000007450580596923828125f, _10999);
            float _11029 = asfloat(_10751);
            precise float _11030 = _10985 * _11029;
            bool _11031 = _10985 == 0.0f;
            float _11034 = (_11031 || (_11029 == 0.0f)) ? 0.0f : _11030;
            float _11035 = asfloat(_10761 ? asuint(clamp((_10533 || (_10487 == 0.0f)) ? 0.0f : _10557, 0.0f, 1.0f)) : _10757);
            precise float _11036 = _11025 * _11035;
            bool _11037 = _11025 == 0.0f;
            float _11044 = asfloat(_10761 ? asuint(clamp((_10533 || (_10528 == 0.0f)) ? 0.0f : _10563, 0.0f, 1.0f)) : _10749);
            precise float _11045 = _11025 * _11044;
            float _11049 = asfloat(_10761 ? asuint(clamp((_10533 || (_10489 == 0.0f)) ? 0.0f : _10532, 0.0f, 1.0f)) : _10750);
            precise float _11050 = _11025 * _11049;
            precise float _11054 = _10943.w + mad(_10926.w, _10996, mad(_10910.w, _10995, ((_10897 == 0.0f) || _11008) ? 0.0f : _11006));
            precise float _11055 = _10943.x + mad(_10926.x, _10996, mad(_10910.x, _10995, ((_10895 == 0.0f) || _11008) ? 0.0f : _11011));
            precise float _11056 = _10943.y + mad(_10926.y, _10996, mad(_10910.y, _10995, ((_10896 == 0.0f) || _11008) ? 0.0f : _11015));
            float _11057 = asfloat(_10752);
            precise float _11058 = _10985 * _11057;
            float _11061 = (_11031 || (_11057 == 0.0f)) ? 0.0f : _11058;
            float _11062 = asfloat(_10753);
            precise float _11063 = _10985 * _11062;
            float _11066 = (_11031 || (_11062 == 0.0f)) ? 0.0f : _11063;
            precise float _11067 = 1.0f / _11054;
            float _11068 = asfloat(_10761 ? _10371 : _10751);
            precise float _11069 = _10985 * _11068;
            float _11073 = asfloat(_10761 ? _10370 : _10752);
            precise float _11074 = _10985 * _11073;
            float _11078 = asfloat(_10761 ? _10369 : _10753);
            precise float _11079 = _10985 * _11078;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 512u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_401, _400)] = float4(_11034, _11061, _11066, 0.0f);
            precise float _11098 = 0.7153999805450439453125f * _11061;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 448u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_401, _400)] = float4((_11031 || (_11068 == 0.0f)) ? 0.0f : _11069, (_11031 || (_11073 == 0.0f)) ? 0.0f : _11074, (_11031 || (_11078 == 0.0f)) ? 0.0f : _11079, 0.0f);
            float _11116 = asfloat(_10822);
            float _11117 = asfloat(_10821);
            float _11118 = asfloat(_10820);
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 320u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_401, _400)] = float4(_11116, _11117, _11118, 0.0f);
            precise float _11134 = _11055 * _11067;
            bool _11136 = _11067 == 0.0f;
            precise float _11139 = _11056 * _11067;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 288u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_401, _400)] = float4((_11037 || (_11035 == 0.0f)) ? 0.0f : _11036, (_11037 || (_11049 == 0.0f)) ? 0.0f : _11050, (_11037 || (_11044 == 0.0f)) ? 0.0f : _11045, 0.0f);
            float _11177 = (((_10822 | _10821) & 2147483647u) == 0u) ? asfloat(_10822 & _10821) : max(_11116, _11117);
            uint _11179 = asuint(_11177);
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 480u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_401, _400)] = float4(mad(0.5f, ((_11055 == 0.0f) || _11136) ? 0.0f : _11134, _10867), mad(-0.5f, ((_11056 == 0.0f) || _11136) ? 0.0f : _11139, _10986), asfloat(_10851), ((_10823 == 0.0f) || (_10991 == 0.0f)) ? 0.0f : _11001);
            uint _11210 = min(asuint(asfloat(table_lists.Load((min((((_107 + 576u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
            heap_rwtex2df(_11210)[uint2(_401, _400)] = float4((((897988541u | _10357) & 2147483647u) == 0u) ? asfloat(897988541u & _10357) : max(9.9999999747524270787835121154785e-07f, asfloat(_10357)), heap_rwtex2df(_11210)[uint2(_401, _400)].xxxx.yzw).x;
            uint _11230 = min(asuint(asfloat(table_lists.Load((min((((_107 + 416u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT);
            float4 _11233 = heap_rwtex2df(_11230)[uint2(_401, _400)].xxxx;
            heap_rwtex2df(_11230)[uint2(_401, _400)] = float4(mad(_11233.x, (((_11179 | _10820) & 2147483647u) == 0u) ? asfloat(_11179 & _10820) : max(_11177, _11118), mad(0.07209999859333038330078125f, _11066, mad(0.2125000059604644775390625f, _11034, (_11061 == 0.0f) ? 0.0f : _11098))), _11233.yzw).x;
            heap_rwtex2d(min(asuint(asfloat(table_lists.Load((min((((_107 + 544u) >> 5u) << 2u), 2147483584u) >> 2u) << 2u))), NULL_SLOT))[uint2(_401, _400)] = 0.0f.xxxx;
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
