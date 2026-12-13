# Downtown explosions

An offline, 36-second test with 32 falling vehicles, including eight aircraft, continuous camera turns and scripted firing.

## Run on Windows

1. Launch [Dagorhir](https://github.com/dagorhir-larpiest/dagorhir/releases) once. Use game build **1794606036** (1.0.2.1) with a save that opens in free roam. Let shaders finish, then close the game.
2. Install [Visual Studio 2022 Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022) with **Desktop development with C++** and a Windows SDK.
3. Put [ViceHook 0.6.1](https://github.com/0x000NULL/vicehook/releases/download/v0.6.1/ViceHook-0.6.1-windows-x64.zip) and [PresentMon 2.6.1 x64](https://github.com/GameTechDev/PresentMon/releases/download/v2.6.1/PresentMon-2.6.1-x64.exe) beside **Run.cmd**. Keep the original filenames and leave the ZIP packed.
4. Double-click **Run.cmd**, select **larp.exe**, then the game executable. Keep the game focused and leave controls alone for about five minutes. If PresentMon needs capture permission, run **Run.cmd** as administrator.

Use a short path like `C:\Downtown`. The runner builds the plugin, copies your local profile into a new `runs` folder and reuses existing caches. Your original saves stay in place. Close the test window if it stays open. Each run contains a private save copy and logs, so share only **score.csv**.

## Comparing results

Use a 4K desktop, default settings, ray tracing on, frame generation off and no other mods. The runner requests Series X, 3840×2160, DLSS Quality (K) and a 60 FPS cap. Check the logs for the actual mode. Different saves, traffic, physics and cache state affect results.

Action starts 265 seconds after launch. If the scene misses its deadline, check your save and retry after warming the caches. **AverageFPS**, **Low1** and **Low01** use complete PresentMon intervals inside the action. Lows convert the mean frame time of the slowest 1% and 0.1% to FPS, rounding the frame count up.

[ViceHook SDK](https://github.com/0x000NULL/vicehook/tree/v0.6.1) by 0x000NULL (MIT). Generated native bindings use [ScriptHook VI NativeDB](https://github.com/modpapi/scripthook-vi/tree/505c54a/nativedb) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). [PresentMon](https://github.com/GameTechDev/PresentMon/tree/v2.6.1) by Intel.
