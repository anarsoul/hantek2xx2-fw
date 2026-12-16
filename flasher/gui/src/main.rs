//! `hantek-flash-gui`: the flasher in a window. See "Flashing" in
//! README.md.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

const USAGE: &str = "Usage: hantek-flash-gui [--fallback-adapter]

  --fallback-adapter  draw without the GPU, with a software adapter
                      (done by itself when the GPU fails)
  --version           print the version
  --help              print this help";

/// A program of the Windows subsystem has no console: what it prints goes
/// nowhere unless it takes that of the command line it was started from.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_console() {}

use eframe::wgpu;

/// The adapters as an error tells them.
fn described(adapters: &[wgpu::Adapter]) -> String {
    let found: Vec<String> = adapters
        .iter()
        .map(|adapter| {
            let info = adapter.get_info();
            format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
        })
        .collect();
    if found.is_empty() {
        "none".to_owned()
    } else {
        found.join(", ")
    }
}

/// What `force_fallback_adapter` of wgpu does, which egui-wgpu always
/// asks for as false: the first adapter that is no GPU, as llvmpipe or
/// WARP.
fn fallback_adapter(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    adapters
        .iter()
        .find(|adapter| {
            adapter.get_info().device_type == wgpu::DeviceType::Cpu
                && surface.is_none_or(|surface| adapter.is_surface_supported(surface))
        })
        .cloned()
        .ok_or_else(|| {
            format!(
                "no software adapter that can draw to the window, of: {}",
                described(adapters)
            )
        })
}

/// Where an adapter stands among those of Windows: the least is taken. A
/// GPU before what is none, the one `WGPU_POWER_PREF` asks for first; and
/// of the same, Direct3D 12, OpenGL, Vulkan. wgpu would ask Vulkan first,
/// and the Vulkan drivers of some Intel GPUs crash in wgpu 30 right after
/// vkCreateDevice, with no error to fall back on (seen by rusty6022, whose
/// `rank` this is; gfx-rs/wgpu#9845). Direct3D 12 works wherever it was
/// tried.
fn rank(device: wgpu::DeviceType, backend: wgpu::Backend, low_power: bool) -> (u8, u8) {
    use wgpu::{Backend, DeviceType};
    let device = match (device, low_power) {
        (DeviceType::DiscreteGpu, false) | (DeviceType::IntegratedGpu, true) => 0,
        (DeviceType::IntegratedGpu, false) | (DeviceType::DiscreteGpu, true) => 1,
        (DeviceType::VirtualGpu | DeviceType::Other, _) => 2,
        (DeviceType::Cpu, _) => 3,
    };
    let backend = match backend {
        Backend::Dx12 => 0,
        Backend::Gl => 1,
        _ => 2,
    };
    (device, backend)
}

/// The adapter for Windows, by `rank`. `WGPU_BACKEND` is followed still:
/// wgpu finds the adapters of that backend alone.
fn windows_adapter(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    let low_power = wgpu::PowerPreference::from_env() == Some(wgpu::PowerPreference::LowPower);
    adapters
        .iter()
        .filter(|adapter| surface.is_none_or(|surface| adapter.is_surface_supported(surface)))
        .min_by_key(|adapter| {
            let info = adapter.get_info();
            rank(info.device_type, info.backend, low_power)
        })
        .cloned()
        .ok_or_else(|| {
            format!(
                "no adapter that can draw to the window, of: {}",
                described(adapters)
            )
        })
}

fn options(fallback: bool) -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(format!("Hantek 2xx2 flasher {}", env!("CARGO_PKG_VERSION")))
            .with_app_id("hantek-flash-gui")
            .with_inner_size([640.0, 480.0])
            .with_min_inner_size([480.0, 360.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        if fallback {
            setup.native_adapter_selector = Some(std::sync::Arc::new(fallback_adapter));
        } else if cfg!(windows) {
            setup.native_adapter_selector = Some(std::sync::Arc::new(windows_adapter));
        }
    }
    options
}

fn main() -> eframe::Result {
    let mut fallback = false;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--fallback-adapter" => fallback = true,
            "--help" | "-h" => {
                attach_console();
                println!("{USAGE}");
                return Ok(());
            }
            "--version" | "-V" => {
                attach_console();
                println!("hantek-flash-gui {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other => {
                attach_console();
                eprintln!("Unknown option: {other}\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    }
    let run = |fallback| {
        eframe::run_native(
            "hantek-flash-gui",
            options(fallback),
            Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
        )
    };
    let result = run(fallback);
    // wgpu failed with the adapter it took, before the window was made:
    // eframe keeps the event loop for a second try.
    if !fallback && let Err(eframe::Error::Wgpu(error)) = &result {
        attach_console();
        eprintln!("The window could not be made: {error}. Trying a software adapter.");
        return run(true);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::{Backend, DeviceType};

    #[test]
    fn direct3d_first() {
        let found = [
            (DeviceType::IntegratedGpu, Backend::Vulkan),
            (DeviceType::IntegratedGpu, Backend::Dx12),
            (DeviceType::Cpu, Backend::Dx12),
            (DeviceType::IntegratedGpu, Backend::Gl),
        ];
        let taken = |found: &[(DeviceType, Backend)], low_power| {
            *found
                .iter()
                .min_by_key(|(d, b)| rank(*d, *b, low_power))
                .unwrap()
        };
        assert_eq!(
            taken(&found, false),
            (DeviceType::IntegratedGpu, Backend::Dx12)
        );
        assert_eq!(
            taken(&[found[0], found[2], found[3]], false),
            (DeviceType::IntegratedGpu, Backend::Gl)
        );
        assert_eq!(
            taken(&[found[0], found[2]], false),
            (DeviceType::IntegratedGpu, Backend::Vulkan)
        );
        assert_eq!(taken(&[found[2]], false), (DeviceType::Cpu, Backend::Dx12));
    }
}
