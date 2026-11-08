// SPDX-License-Identifier: GPL-3.0-or-later
//! RAM (`sysinfo`), GPU et VRAM dédiée (DXGI sous Windows, section 2 point 5),
//! règle de préréglage recommandé.

use crate::ipc::types::{GpuInfo, HardwareInfo, PerformancePreset};

const GIB: u64 = 1024 * 1024 * 1024;

/// Bureau si VRAM dédiée maximale >= 8 Gio et RAM >= 32 Gio, sinon Portable.
pub fn recommend(ram_bytes: u64, gpus: &[GpuInfo]) -> PerformancePreset {
    let vram = gpus
        .iter()
        .map(|g| g.dedicated_vram_bytes)
        .max()
        .unwrap_or(0);
    if vram >= 8 * GIB && ram_bytes >= 32 * GIB {
        PerformancePreset::Desktop
    } else {
        PerformancePreset::Portable
    }
}

#[cfg(windows)]
pub fn gpus() -> Vec<GpuInfo> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    let mut out = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return out;
        };
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }
            let len = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]);
            let vram = desc.DedicatedVideoMemory as u64;
            // Heuristique : moins de 1 Gio dédié = GPU intégré (mémoire partagée).
            out.push(GpuInfo {
                name,
                dedicated_vram_bytes: vram,
                integrated: vram < GIB,
            });
        }
    }
    out
}

#[cfg(not(windows))]
pub fn gpus() -> Vec<GpuInfo> {
    // Pas de détection GPU hors Windows au MVP.
    Vec::new()
}

pub fn detect() -> HardwareInfo {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let ram = sys.total_memory();
    let cpu = std::thread::available_parallelism()
        .map(|n| n.get() as u32)
        .unwrap_or(1);
    let gpus = gpus();
    let p = super::power::status();
    HardwareInfo {
        ram_bytes: ram,
        cpu_logical: cpu,
        recommended_preset: recommend(ram, &gpus),
        gpus,
        on_battery: p.on_battery,
        power_saver: p.power_saver,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_rule() {
        let big = vec![GpuInfo {
            name: "RTX".into(),
            dedicated_vram_bytes: 24 * GIB,
            integrated: false,
        }];
        assert_eq!(recommend(32 * GIB, &big), PerformancePreset::Desktop);
        assert_eq!(recommend(16 * GIB, &big), PerformancePreset::Portable);
        let small = vec![GpuInfo {
            name: "Iris".into(),
            dedicated_vram_bytes: 128 * 1024 * 1024,
            integrated: true,
        }];
        assert_eq!(recommend(64 * GIB, &small), PerformancePreset::Portable);
        assert_eq!(recommend(64 * GIB, &[]), PerformancePreset::Portable);
    }

    #[test]
    fn detect_runs() {
        let h = detect();
        assert!(h.ram_bytes > 0);
        assert!(h.cpu_logical >= 1);
    }
}
