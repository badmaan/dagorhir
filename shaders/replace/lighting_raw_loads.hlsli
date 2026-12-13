#ifndef LARP_LIGHTING_RAW_LOADS_INCLUDED
#define LARP_LIGHTING_RAW_LOADS_INCLUDED

// Each vector lane names the same dword as the corresponding scalar load.
uint2 larp_raw_load2(uint slot, uint dword)
{
    ByteAddressBuffer raw = ResourceDescriptorHeap[slot];
#ifdef LARP_LIGHTING_GROUP_RAW_LOADS
    return raw.Load2(dword << 2u);
#else
    return uint2(raw.Load(dword << 2u), raw.Load((dword + 1u) << 2u));
#endif
}

uint3 larp_raw_load3(uint slot, uint dword)
{
    ByteAddressBuffer raw = ResourceDescriptorHeap[slot];
#ifdef LARP_LIGHTING_GROUP_RAW_LOADS
    return raw.Load3(dword << 2u);
#else
    return uint3(raw.Load(dword << 2u), raw.Load((dword + 1u) << 2u), raw.Load((dword + 2u) << 2u));
#endif
}

uint4 larp_raw_load4(uint slot, uint dword)
{
    ByteAddressBuffer raw = ResourceDescriptorHeap[slot];
#ifdef LARP_LIGHTING_GROUP_RAW_LOADS
    return raw.Load4(dword << 2u);
#else
    return uint4(raw.Load(dword << 2u), raw.Load((dword + 1u) << 2u), raw.Load((dword + 2u) << 2u), raw.Load((dword + 3u) << 2u));
#endif
}

#endif
