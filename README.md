<p align="center">
  <img src="assets/foam-sword.svg" width="104" alt="Dagorhir foam sword">
</p>

# Dagorhir

A Windows build focused on smooth gameplay and high 0.1% lows.

**No game files or assets included.** Use only with games you own. Not affiliated with any third party.

## Downtown Benchmarks

**Series X · 4K DLSS Quality · Ray tracing on · Frame generation off**

Ryzen 7 9800X3D + RTX 5090 · 60 FPS cap · One pass per test

| Test | Build | Average FPS | 0.1% low |
| --- | --- | ---: | ---: |
| Regular downtown | Dagorhir v0.3 Zen5 | 49.52 | **30.46** |
| Regular downtown | VODKA v0.7.0 | 51.24 | **17.51** |
| Downtown explosions | Dagorhir v0.3 Zen5 | 31.52 | **21.23** |
| Downtown explosions | VODKA v0.7.0 | 27.45 | **16.06** |

The explosion test drops 32 vehicles, including eight aircraft, while firing and spinning the camera. Both builds used the same replay.

## Which Build to Pick

**Zen5** works only on AMD Zen 5 and Zen 5c CPUs.

- **Desktop** · Ryzen 9000, including 9500F, 9600X, 9700X, 9800X3D, 9850X3D, 9900X, 9900X3D, 9950X, 9950X3D and 9950X3D2.
- **Laptop** · Ryzen 9000HX, including 9850HX, 9955HX and 9955HX3D.
- **Ryzen AI** · 300, 400, Max 300 and Max PRO 400 series.
- **Workstation and server** · Threadripper 9000, Threadripper PRO 9000 WX and EPYC 9005.
- **Handheld** · Ryzen Z2 Extreme and Ryzen AI Z2 Extreme.

**Universal** · Intel Core (4th gen or newer), Core Ultra and Ryzen 1000 through 8000, including the 7800X3D.

## How to Install and Run

Extract the ZIP and double-click **`larp.exe`**. If prompted, select your game’s **`.exe`** once. Dagorhir remembers it. Press **F10** for settings.

**Optional runtimes (the ZIP does not include them).** The Agility SDK runtime, `D3D12\D3D12Core.dll` (NuGet package `Microsoft.Direct3D.D3D12`, its `build/native/bin/x64`), goes in a `D3D12\` folder beside `larp.exe`; without it, Windows' own runtime is used and buffer views by byte offset (`ID3D12Device15`) are unavailable, which the log says with one `D3D12 runtime:` warning at startup. DLSS's models go in `dlss\`, FSR's loader in `fsr\`, DittoSR's in `dittosr\` (or point `LARP_DLSS_PATH`, `LARP_FSR_PATH`, `LARP_DITTOSR_PATH` at them); with none of them the title runs on its own upscaler, at the setting it chose.

## Upgrading

Close Dagorhir, extract the new ZIP into the same folder and replace matching files. **Keep your saves, settings and caches.** Dagorhir rebuilds what it needs automatically.

<details>
<summary>Licenses and credits</summary>

## License

- **Combined work and new modifications in this build:** Licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**, see [LICENSE-AGPL-3.0](LICENSE-AGPL-3.0).
- **Upstream files:** All unmodified upstream source files from `VIctory`, original `CNF larp`, `larpcity/larp`, `Darner`, `gimzzylarp`, `OceanDrive`, `larp-amd`, and other upstream projects remain under their original **GNU General Public License v3.0 or later (`GPL-3.0-or-later`)** license and copyright notices, see [LICENSE](LICENSE).
- **GPLv3 / AGPLv3 combination:** Combining `GPL-3.0-or-later` upstream code with `AGPL-3.0-or-later` modifications is explicitly permitted under Section 13 of the GNU GPLv3. Under Section 13, GPLv3 continues to apply to the GPLv3-covered portions, while the combined work as a whole is governed by AGPLv3.
- **Bundled permissive components:** Retain their own licenses (`crates/larp-gpu/d3d12ma/LICENSE.txt`, `crates/larp-gpu/d3d12ma/NOTICES.txt`, `crates/larp-gpu/src/nis/LICENSE.txt`, and crate licenses in `Cargo.lock`). External runtime DLLs (`D3D12Core.dll`, NVIDIA Streamline/DLSS/Reflex, AMD FidelityFX, `SDL3.dll`, MFG Unlocker) are separate third-party software under their own licenses.

## Acknowledgments

This project builds on the work of many upstream projects and contributors:

### Direct Upstream Lineage
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors (`GPL-3.0-or-later`) - foundational loader, runtime services, D3D12 backend, and shader recompiler.
- **Original CNF `larp` (`1c2a608`, `GPL-3.0-or-later`)** by CNF (Oryx89 and contributors) - the original `larp` base fork of VIctory.
- **[larpcity/larp](https://github.com/larpcity/larp)** (and `gamingwithhomie/larp`, `GPL-3.0-or-later`) and all its maintainers and PR contributors - upstream `v1.2.2` through `v1.2.6-rc.2` base, fixes, and documentation.
- **GIMZZY (`gimzzylarp` 3.0 / 4.0 / 4.04, `GPL-3.0-or-later`)** - audio, water, Streamline/MFG, KBM/UI, and SIMD/BCPack work.
- **[Ocean Drive](https://oceanport.site/SpaYco/OceanDrive)** by SpaYco (`GPL-3.0-or-later`).
- **[larp-amd](https://github.com/iceboerg00/larp-amd)** by iceboerg00 (`GPL-3.0-or-later`) and contributors (including Bov3rs, Dyll-Dot, and MrEikka/jaxe) - AMD RDNA 2/3/4 stability and shader fixes.
- **[Darner](https://github.com/tyr0nsur/Darner)** / **TrustNo1/Darner** (`GPL-3.0-or-later`) - mouse/keyboard bindings, 1:1 mouse camera, map/menu hooks, DualSense HID (with marquezini), button prompts, `nv-profile`, HDR10, theme, and Z-ROX controller hold (Zettrox).
- **[XCL](https://github.com/ivall/xcl)** by ivall and contributors (`GPL-2.0-only`) - used as a behavioral reference only.

### Upstream Forks, Projects, and Research Credited by Upstream
- **[Vodka](https://github.com/skuza-oss/vodka)** and LarpCity contributors for the pipeline cache manifest and GPU buffer fixes.
- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab and contributors.
- **VIctory community forks:** [fxceless/victory-fork](https://github.com/fxceless/victory-fork), [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX), [codec-d/cool_fox](https://github.com/codec-d/cool_fox), [DexNom/VIctory](https://github.com/DexNom/VIctory), [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD), [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA), [advantyx/VIctyx](https://github.com/advantyx/VIctyx), [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY), [myokex/victory-amd](https://github.com/myokex/victory-amd), and CuteBooty/victory-8gb.
- **Performance, streaming, and format research:** [lobomfz/VIctory-xmem](https://github.com/lobomfz/VIctory-xmem) (lobomfz, lucalocastro), [crbns/victory-tapin](https://github.com/crbns/victory-tapin), [holdmysocks/SixNG](https://github.com/holdmysocks/SixNG) (RDS5/ETPF texture-store research), and Mitto (`drawn-pipelines.txt` hot-PSO residency design).
- **Community forks and patches:** [sov87/larp-weather-fix](https://github.com/sov87/larp-weather-fix) (weather fix), `larp-dilih` (RicerBoy / DropItLikeItsHot, console instruction patching), DelusionFix (DelusionalWizard), SAS CNF launcher (SASKOMANDO), `VIda-LARP` (Zelbrad), and [MrStuffnStuff/larp-amd-linux](https://github.com/MrStuffnStuff/larp-amd-linux) / `larp-amd-linux` (StormicK).
- **Third-party source and runtime components:** FFmpeg (`wmaprodec.c` and `wmaprodata.h`, `LGPL-2.1-or-later` used under `GPL-3.0-or-later`), AMD D3D12 Memory Allocator (`MIT`), NVIDIA Image Scaling (`MIT`), Mesa / Valve Corporation and AMD `addrlib` (`MIT`), Xbox2Windows (`MIT`), `iced_x86` (`MIT`), SDL3 (`zlib`), Microsoft D3D12 Agility SDK, NVIDIA Streamline/DLSS/Reflex, AMD FidelityFX SDK, and MFG Unlocker by dashdogy (`MIT` / Intel XeSS terms).

</details>
