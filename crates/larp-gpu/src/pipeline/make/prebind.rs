//! Force the driver's first DIRECT bind of resident PSOs while the title
//! still waits for pipeline warmup. Never submit or touch a title list.
use super::{HostPipeline, Pending, SHARED};
use crate::pipeline::host::MeshBindClock;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

fn target(p: &HostPipeline) -> bool {
    p.mesh && matches!(p.stages.last().map(|s| s.shader.hash.as_str()),
        Some("4fb658bc796985d3" | "1af4a50c7fb40c97" | "4cde906781d9b043"))
}

pub(super) fn run() {
    if cfg!(feature = "diagnostics") {
        return;
    }
    if MeshBindClock::late_probe() {
        launch_late_probe();
    }
    let mode = match std::env::var("LARP_PREBIND_PIPELINES").as_deref() {
        _ if super::precompile() => 3,
        Ok("1") => 1, // selected mesh pixel programs
        Ok("2") => 2, // all resident mesh pipelines
        Ok("3") => 3, // all resident graphics and compute pipelines
        _ => return,
    };
    let start = Instant::now();
    // Snapshot only completed, retained pipelines. Drop the shared map
    // lock before any driver call. Do not request or remake a pipeline.
    let snapshot: Vec<_> = {
        let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(map) = shared.as_ref() else { return };
        map.values().filter(|p| matches!(p.made.get(), Some(Some(_)))).cloned().collect()
    };
    let mut selected: Vec<_> = snapshot.iter().filter_map(|pending| {
        let p = pending.made.get()?.as_ref()?;
        let priority = target(p);
        (priority || (mode == 2 && p.mesh) || mode == 3)
            .then_some((!priority, pending.key.as_str(), p))
    }).collect();
    if selected.is_empty() {
        return;
    }
    selected.sort_unstable_by_key(|&(later, key, _)| (later, key));
    let Some(host) = crate::host::host() else { return };
    if let Err(error) = record(&host.device, &selected) {
        tracing::warn!(%error, mode, "pipeline prebind stopped, normal draws unchanged");
        return;
    }
    tracing::info!(
        mode, count = selected.len(), elapsed_ms = start.elapsed().as_secs_f64() * 1000.0,
        "resident pipeline prebind complete"
    );
}

fn private_list(device: &ID3D12Device) -> windows::core::Result<(
    [Option<ID3D12DescriptorHeap>; 2], ID3D12CommandAllocator, ID3D12GraphicsCommandList,
)> {
    // SAFETY: the private DIRECT list has a private allocator and no GPU
    // work. The two shader-visible heaps precede the directly indexed root
    // signatures. No command reads their contents. Keep all objects alive
    // through Close. Reset only after Close on a never-submitted list.
    unsafe {
        let heap = |ty| -> windows::core::Result<ID3D12DescriptorHeap> {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: ty,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        };
        let heaps = [
            Some(heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)?),
            Some(heap(D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER)?),
        ];
        let ty = D3D12_COMMAND_LIST_TYPE_DIRECT;
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(ty)?;
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, ty, &allocator, None::<&ID3D12PipelineState>)?;
        Ok((heaps, allocator, list))
    }
}

fn record(device: &ID3D12Device, selected: &[(bool, &str, &HostPipeline)]) -> windows::core::Result<()> {
    let (heaps, allocator, list) = private_list(device)?;
    // SAFETY: private list and allocator, closed before each reset, never submitted.
    unsafe {
        for (i, chunk) in selected.chunks(128).enumerate() {
            if i != 0 {
                allocator.Reset()?;
                list.Reset(&allocator, None::<&ID3D12PipelineState>)?;
            }
            list.SetDescriptorHeaps(&heaps);
            for &(later, _, p) in chunk {
                if p.compute {
                    list.SetComputeRootSignature(&p.root);
                } else {
                    list.SetGraphicsRootSignature(&p.root);
                }
                let before = Instant::now();
                list.SetPipelineState(&p.pso);
                let us = before.elapsed().as_micros() as u64;
                if !later || us >= 1000 {
                    let shader = p.stages.last().map_or("none", |stage| stage.shader.hash.as_str());
                    tracing::info!(shader, pso = ?p.pso.as_raw(), us, "resident PSO prebound");
                }
            }
            list.Close()?;
        }
    }
    Ok(())
}

// Probe the exact two retained objects from the sampled run. Extra or
// missing variants are a different experiment. No driver work under SHARED.
fn late_pair() -> Option<[Arc<Pending>; 2]> {
    let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let mut found = shared.as_ref()?.values().filter(|p| {
        p.made.get().and_then(Option::as_ref)
            .and_then(|p| p.mesh_clock.as_ref()).is_some_and(|c| c.late_target())
    });
    let pair = [found.next()?.clone(), found.next()?.clone()];
    if found.next().is_some() {
        return None;
    }
    Some(pair)
}

fn launch_late_probe() {
    let Some(pair) = late_pair() else {
        tracing::info!("late mesh probe skipped, expected exactly two resident PSOs");
        return;
    };
    let started = std::thread::Builder::new().name("larp-mesh-probe".into()).spawn(move || {
        larp_tracy::thread_name("larp-mesh-probe");
        let Some(host) = crate::host::host() else { return };
        // Pending::made is write-once. Keep both owners until the private
        // list and allocator are dropped, also on driver failure.
        let pipes = pair.each_ref().map(|p| p.made.get().unwrap().as_ref().unwrap());
        if pipes[0].pso.as_raw() == pipes[1].pso.as_raw() {
            return;
        }
        if let Err(error) = probe(&host.device, pipes) {
            tracing::warn!(%error, "late mesh probe stopped, normal draws unchanged");
        }
    });
    if let Err(error) = started {
        tracing::warn!(%error, "late mesh probe worker unavailable");
    }
}

fn idle(pipes: [&HostPipeline; 2]) -> Option<[u64; 2]> {
    let count = |p: &HostPipeline| p.mesh_clock.as_ref()?.late_ordinal().filter(|n| *n != 0);
    Some([count(pipes[0])?, count(pipes[1])?])
}

fn probe(device: &ID3D12Device, pipes: [&HostPipeline; 2]) -> windows::core::Result<()> {
    use std::time::Duration;
    let (heaps, allocator, list) = private_list(device)?;
    let started = Instant::now();
    let mut last = None;
    let (mut rounds, mut overlaps, mut slow, mut quiet) = (0, 0, 0, 0u32);
    // Poll at 50 ms for the first two seconds of each idle stretch, then
    // at 500 ms until the next real bind. Never submit or wait on title work.
    tracing::info!(a = ?pipes[0].pso.as_raw(), b = ?pipes[1].pso.as_raw(), "late mesh probe ready");
    while rounds < 256 && overlaps < 3 && started.elapsed() < Duration::from_secs(90) {
        std::thread::sleep(Duration::from_millis(50));
        let Some(frame) = crate::queue::live_3d_frame() else { continue };
        if frame > 3600 { break; }
        let now = idle(pipes);
        if now.is_none() || last != now {
            last = now;
            quiet = 0;
            continue;
        }
        quiet += 1;
        if quiet > 40 && !quiet.is_multiple_of(10) {
            continue;
        }
        // SAFETY: the list is private, never submitted, and only reset
        // after Close. No draw, dispatch or descriptor access is recorded.
        unsafe {
            let _round = larp_tracy::zone!("mesh: private probe round");
            if rounds != 0 {
                allocator.Reset()?;
                list.Reset(&allocator, None::<&ID3D12PipelineState>)?;
            }
            rounds += 1;
            list.SetDescriptorHeaps(&heaps);
            for p in pipes {
                if idle(pipes) != now { break; }
                list.SetGraphicsRootSignature(&p.root);
                let before = MeshBindClock::cycles();
                let at = Instant::now();
                {
                    let _bind = larp_tracy::zone!("mesh: private SetPipelineState");
                    list.SetPipelineState(&p.pso);
                }
                let ns = at.elapsed().as_nanos() as u64;
                let cycles = before.and_then(|a| MeshBindClock::cycles()?.checked_sub(a));
                let raced = idle(pipes) != now;
                if ns >= 60_000 || raced {
                    slow += u32::from(ns >= 60_000);
                    tracing::info!(pso = ?p.pso.as_raw(), ns, ?cycles, ?now, raced, rounds,
                        frame = crate::frame::current(), "late mesh probe bind");
                }
            }
            list.Close()?;
            if idle(pipes) != now {
                overlaps += 1;
                tracing::info!(rounds, ?now, frame = crate::frame::current(), "late mesh probe overlapped title");
            }
        }
    }
    tracing::info!(rounds, overlaps, slow, "late mesh probe complete");
    Ok(())
}
