// First eligible cascade wins. The fourth is the unconditional fallback.
// Keep the untiled y for interpolation when the samples share a cascade.
struct GatherShadow {
    float x, y, z, untiledY, extent;
    uint layer;
};

float gather_extent(float3 p, bool withDepth)
{
    // Only ordered threshold comparisons and abs() observe this result.
    // The original signed-zero fixups on max cannot affect either.
    precise float xy = max(abs(p.x), abs(p.y));
    if (!withDepth) return xy;
    precise float dz = -0.5f + p.z;
    precise float gap = -0.4000000059604644775390625f + abs(dz);
    precise float outer = max(0.0f, gap);
    precise float scaled = 5.000000476837158203125f * outer;
    precise float extent = max(outer == 0.0f ? 0.0f : scaled, xy);
    return extent;
}

GatherShadow gather_project(float3 p, uint layer, float extent)
{
    precise float row = 0.5f + float(int(layer));
    precise float y = row + p.y;
    precise float x = 0.5f + p.x;
    precise float v = 0.25f * y;
    GatherShadow r;
    r.layer = layer;
    r.extent = extent;
    r.x = x;
    r.y = (y == 0.0f) ? 0.0f : v;
    r.untiledY = y;
    r.z = p.z;
    return r;
}

GatherShadow gather_cascade(float3 p)
{
    bool depth = march_k[243] != 0u;
    precise float edge = asfloat(march_k[245]);
    float3 q;
    float extent;
    [branch] if (march_k[287] != 0u) {
        q = mad(asfloat(uint3(march_k[260], march_k[261], march_k[262])), p,
                asfloat(uint3(march_k[272], march_k[274], march_k[276])));
        extent = gather_extent(q, depth);
        [branch] if (edge > extent) return gather_project(q, 0u, extent);
    }
    q = mad(asfloat(uint3(march_k[263], march_k[264], march_k[265])), p,
            asfloat(uint3(march_k[278], march_k[279], march_k[280])));
    extent = gather_extent(q, depth);
    [branch] if (edge > extent) return gather_project(q, 1u, extent);
    q = mad(asfloat(uint3(march_k[266], march_k[267], march_k[268])), p,
            asfloat(uint3(march_k[281], march_k[282], march_k[283])));
    extent = gather_extent(q, depth);
    [branch] if (edge > extent) return gather_project(q, 2u, extent);
    q = mad(asfloat(uint3(march_k[269], march_k[270], march_k[271])), p,
            asfloat(uint3(march_k[284], march_k[285], march_k[286])));
    return gather_project(q, 3u, gather_extent(q, depth));
}

bool gather_covered(GatherShadow p)
{
    // Deliberate negated tests preserve unordered depth behavior.
    return !(0.0f > p.z) && !(1.0f < p.z) && abs(p.extent) <= 0.5f;
}

// Keep the decompiled register names of Gather_Classified_3. Class 19
// differs only by a register offset in this region. Return false only on
// the original 4096-iteration bailout, preserving the caller's loop exit.
bool gather_shadow_terms(
    float _1188, float _1718, float _1739, float _5846, uint _4979,
    float _607, float _608, float _609, float _732, float _733, float _734,
    float _836, float _838, float _883,
    float _5633, float _5634, float _5635, float _5649, float _5650, float _5651,
    float _5665, float _5666, float _5667, bool _5683, bool _5687, bool _5691,
    float _5834, float _5835, float _5836,
    out uint shadowR, out uint shadowG, out uint shadowB)
{
    GatherShadow centerTap = gather_cascade(float3(_5834, _5835, _5836));
    shadowR = shadowG = shadowB = _4979;
    if (1.0f < _5846)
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
        float _6125 = mad(_6118, _6106, _6099);
        float _6126 = mad(_6118, _6108, _6101);
        float _6127 = mad(_6118, _6111, _6105);
        GatherShadow nearTap = gather_cascade(float3(_6112, _6114, _6119));
        if (gather_covered(nearTap))
        {
            GatherShadow farTap = gather_cascade(float3(_6125, _6126, _6127));
            uint _6553;
            uint _6554;
            uint _6555;
            if (heap_tex2d(march_k[517]).SampleLevel(samp6, float2(centerTap.x, centerTap.y), 0.0f).x < centerTap.z)
            {
                float4 _6545 = heap_tex2d(march_k[518]).SampleLevel(samp0, float2(centerTap.x, centerTap.y), 0.0f);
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
            uint _6579 = asuint(heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(nearTap.x, nearTap.y), nearTap.z).xxxx.x);
            uint partialSum = _6579;
            if (_6558)
            {
                if (nearTap.layer == farTap.layer)
                {
                    bool _11616;
                    uint _6581 = 0u;
                    uint _6583 = 1065353216u;
                    uint _6585 = _6579;
                    uint _6584;
                    uint _6586;
                    bool _6615;
                    for (;;)
                    {
                        precise float _6587 = 1.0f / _6556;
                        precise float _6588 = farTap.untiledY - nearTap.untiledY;
                        precise float _6589 = farTap.x - nearTap.x;
                        precise float _6591 = farTap.z - nearTap.z;
                        precise float _6593 = 0.25f * _6588;
                        float _6596 = asfloat(_6583);
                        precise float _6597 = _6596 * _6587;
                        float _6601 = ((_6596 == 0.0f) || (_6587 == 0.0f)) ? 0.0f : _6597;
                        precise float _6602 = 1.0f + _6596;
                        _6584 = asuint(_6602);
                        float _6603 = mad(_6601, _6589, nearTap.x);
                        float _6605 = mad((_6588 == 0.0f) ? 0.0f : _6593, _6601, nearTap.y);
                        precise float _6614 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(_6603, _6605), mad(_6601, _6591, nearTap.z)).xxxx.x + asfloat(_6585);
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
                    if (_11616) return false;
                        partialSum = _6586;
                }
                else
                {
                    uint _6640;
                    uint _6642;
                    bool _11618;
                    uint _6637 = 0u;
                    uint _6639 = _6579;
                    uint _6641 = 1065353216u;
                    float _6650;
                    float _6670;
                    float _6671;
                    float _6672;
                    for (;;)
                    {
                        precise float _6644 = asfloat(_6110) - _1188;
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
                        _6670 = mad(_6655, ((_6106 == 0.0f) || _6658) ? 0.0f : _6656, asfloat(_6113));
                        _6671 = mad(_6655, ((_6108 == 0.0f) || _6658) ? 0.0f : _6661, _6114);
                        _6672 = mad(_6655, ((_6111 == 0.0f) || _6658) ? 0.0f : _6665, _6119);
                        precise float _6815 = 1.0f + _6650;
                        _6642 = asuint(_6815);
                        GatherShadow tap = gather_cascade(float3(_6670, _6671, _6672));
                        float _6849 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(tap.x, tap.y), tap.z).xxxx.x;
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
                    if (_11618) return false;
                        partialSum = _6640;
                }
            }
            precise float _6869 = heap_tex2d(_6568).SampleCmpLevelZero(samp7, float2(farTap.x, farTap.y), farTap.z).xxxx.x + asfloat(partialSum);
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
            shadowR = _6880;
            shadowG = _6886;
            shadowB = _6892;
        }
    }
    else if (gather_covered(centerTap))
    {
        float _6912 = centerTap.z;
        float _6946 = centerTap.x;
        float _6947 = centerTap.y;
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
        shadowR = _7036;
        shadowG = _7037;
        shadowB = _7038;
    }
    return true;
}
