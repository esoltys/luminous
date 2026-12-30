//! Which output device to use and what to call it.

use crate::sink::{AudioBackendKind, AudioOutputConfig};

/// Both modes on the WASAPI endpoints follow the system default when no
/// device is chosen; an ASIO driver is never "the default".
pub(super) fn is_tracking_default(cfg: &AudioOutputConfig) -> bool {
    matches!(
        cfg.backend,
        AudioBackendKind::Cpal | AudioBackendKind::WasapiExclusive
    ) && cfg.device_id.is_none()
}

pub(super) fn get_default_device_name() -> Option<String> {
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    let dev = host
        .default_output_device()
        .map(|device| resolve_device_display_name(&device));
    #[cfg(target_os = "linux")]
    {
        dev.or_else(query_linux_default_sink_name)
    }
    #[cfg(not(target_os = "linux"))]
    {
        dev
    }
}

#[cfg(target_os = "linux")]
pub(super) fn is_virtual_sound_server_alias(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "default"
            | "default audio device"
            | "pipewire"
            | "pipewire sound server"
            | "pulse"
            | "pulseaudio"
            | "pulseaudio sound server"
            | "alsa:default"
            | "alsa:pipewire"
            | "alsa:pulse"
    ) || lower.starts_with("default:")
        || lower.starts_with("pipewire:")
        || lower.starts_with("pulse:")
        || lower.starts_with("default alsa output")
}

#[cfg(target_os = "linux")]
pub(super) fn looks_like_raw_sink_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.starts_with("bluez_output.")
        || trimmed.starts_with("alsa_output.")
        || trimmed.starts_with("raop_sink.")
}

#[cfg(target_os = "linux")]
pub(super) fn is_virtual_default_device(device: &cpal::Device) -> bool {
    use cpal::traits::DeviceTrait;
    let id_is_virtual = device
        .id()
        .ok()
        .is_some_and(|id| is_virtual_sound_server_alias(&id.to_string()));
    id_is_virtual || is_virtual_sound_server_alias(&device_display_name(device))
}

/// On Linux, CPAL's default device is usually the virtual ALSA `"default"` /
/// `"Default Audio Device"` or `"pipewire"`/`"pulse"` PCM, whose name never
/// changes when PipeWire/PulseAudio switches between speakers and Bluetooth
/// headphones, or a raw sink identifier (`bluez_output.*` / `alsa_output.*`).
/// Resolve to the active sink's human-readable name so UI display and
/// per-device EQ keying stay friendly and accurate.
#[cfg(target_os = "linux")]
pub(super) fn resolve_device_display_name(device: &cpal::Device) -> String {
    let cpal_name = device_display_name(device);
    if is_virtual_default_device(device) {
        return query_linux_default_sink_name().unwrap_or(cpal_name);
    }
    if looks_like_raw_sink_name(&cpal_name) {
        return query_pactl_sink_description(&cpal_name).unwrap_or(cpal_name);
    }
    cpal_name
}

#[cfg(not(target_os = "linux"))]
pub(super) fn resolve_device_display_name(device: &cpal::Device) -> String {
    device_display_name(device)
}

#[cfg(target_os = "linux")]
pub(super) fn run_stdout(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(target_os = "linux")]
pub(super) fn query_linux_default_sink_name() -> Option<String> {
    match query_wpctl_default_sink() {
        Some(name) if !looks_like_raw_sink_name(&name) => Some(name),
        Some(raw_name) => query_pactl_sink_description(&raw_name)
            .or_else(query_pactl_default_sink)
            .or(Some(raw_name)),
        None => query_pactl_default_sink(),
    }
}

#[cfg(target_os = "linux")]
pub(super) fn parse_wpctl_default_sink(text: &str) -> Option<String> {
    let mut node_description = None;
    let mut device_description = None;
    let mut media_name = None;
    let mut node_nick = None;
    let mut node_name = None;

    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('*').trim();
        let Some((key, raw_val)) = trimmed.split_once(" = ") else {
            continue;
        };
        let val = raw_val.trim().trim_matches('"').trim();
        if val.is_empty() {
            continue;
        }
        match key.trim() {
            "node.description" => node_description = Some(val.to_string()),
            "device.description" => device_description = Some(val.to_string()),
            "media.name" => media_name = Some(val.to_string()),
            "node.nick" => node_nick = Some(val.to_string()),
            "node.name" => node_name = Some(val.to_string()),
            _ => {}
        }
    }

    node_description
        .or(device_description)
        .or(media_name)
        .or(node_nick)
        .or(node_name)
}

#[cfg(target_os = "linux")]
pub(super) fn query_wpctl_default_sink() -> Option<String> {
    let stdout = run_stdout("wpctl", &["inspect", "@DEFAULT_AUDIO_SINK@"])?;
    parse_wpctl_default_sink(&stdout)
}

#[cfg(target_os = "linux")]
pub(super) fn parse_pactl_sink_description(text: &str, sink_name: &str) -> Option<String> {
    let target = sink_name.trim();
    let mut in_target_sink = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sink #") {
            in_target_sink = false;
        } else if let Some(name) = trimmed.strip_prefix("Name:") {
            in_target_sink = name.trim() == target;
        } else if in_target_sink {
            if let Some(desc) = trimmed.strip_prefix("Description:") {
                let desc = desc.trim();
                if !desc.is_empty() {
                    return Some(desc.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub(super) fn query_pactl_sink_description(sink_name: &str) -> Option<String> {
    let stdout = run_stdout("pactl", &["list", "sinks"])?;
    parse_pactl_sink_description(&stdout, sink_name)
}

#[cfg(target_os = "linux")]
pub(super) fn query_pactl_default_sink() -> Option<String> {
    let stdout = run_stdout("pactl", &["get-default-sink"])?;
    let name = stdout.trim().to_string();
    if name.is_empty() {
        return None;
    }
    Some(query_pactl_sink_description(&name).unwrap_or(name))
}

/// The device to open for the system default output.
///
/// On Windows, cpal's `default_output_device()` is a virtual handle that
/// activates through `ActivateAudioInterfaceAsync` (cpal 0.18 reroute support).
/// For some Bluetooth endpoints that activation fails every time with
/// `RPC_E_CHANGED_MODE` ("Cannot change thread mode after it is set"),
/// whatever the calling thread's COM mode and however often it is retried
/// (#1617). So
/// resolve the current default to the concrete endpoint with the same id and
/// open that, which activates through `IMMDevice::Activate`. Rerouting is not
/// lost: `check_and_rebuild_output` already polls the default and rebuilds.
/// Falls back to the virtual default handle if the endpoint can't be matched.
pub(super) fn select_output_device(host: &cpal::Host) -> Result<cpal::Device, String> {
    use cpal::traits::HostTrait;

    let default = host
        .default_output_device()
        .ok_or_else(|| "No audio output device".to_string())?;

    #[cfg(windows)]
    {
        use cpal::traits::DeviceTrait;

        let specific = default.id().ok().and_then(|default_id| {
            host.output_devices()
                .ok()?
                .find(|d| d.id().is_ok_and(|id| id == default_id))
        });
        match specific {
            Some(d) => {
                log::debug!("Opening default output as a specific endpoint");
                return Ok(d);
            }
            None => {
                log::warn!("Default output endpoint not found by id; using the virtual default")
            }
        }
    }

    Ok(default)
}

pub(super) fn device_display_name(d: &cpal::Device) -> String {
    use cpal::traits::DeviceTrait;
    d.description()
        .map(|desc| desc.name().to_string())
        .unwrap_or_else(|_| d.to_string())
}

/// The connected output device whose id is `id`, with its display name.
pub(super) fn find_output_device(host: &cpal::Host, id: &str) -> Option<(cpal::Device, String)> {
    use cpal::traits::{DeviceTrait, HostTrait};
    host.output_devices().ok()?.find_map(|d| {
        let dev_id = d
            .id()
            .ok()
            .map(|i| i.to_string())
            .unwrap_or_else(|| device_display_name(&d));
        (dev_id == id).then(|| {
            let name = resolve_device_display_name(&d);
            (d, name)
        })
    })
}

/// Whether the device chosen in `config` isn't connected, so an output opened
/// for it stands in until it returns. False when no device is chosen, and for
/// ASIO, whose drivers aren't watched.
pub(super) fn chosen_device_missing(config: &AudioOutputConfig) -> bool {
    device_missing(config, |backend, id| match backend {
        #[cfg(target_os = "linux")]
        AudioBackendKind::Alsa => crate::alsa_direct::list_hw_devices()
            .iter()
            .any(|d| d.id == id),
        // No ALSA on this platform, so nothing stands in for it.
        #[cfg(not(target_os = "linux"))]
        AudioBackendKind::Alsa => true,
        _ => find_output_device(&cpal::default_host(), id).is_some(),
    })
}

/// [`chosen_device_missing`], asking `is_connected` whether the chosen id is in
/// its backend's device list.
pub(super) fn device_missing(
    config: &AudioOutputConfig,
    is_connected: impl FnOnce(AudioBackendKind, &str) -> bool,
) -> bool {
    match config.device_id.as_deref().filter(|id| !id.is_empty()) {
        Some(_) if config.backend == AudioBackendKind::Asio => false,
        Some(id) => !is_connected(config.backend, id),
        None => false,
    }
}

/// The device to open for `requested_id`.
pub(super) struct ResolvedDevice {
    pub(super) device: cpal::Device,
    pub(super) name: Option<String>,
    /// The requested device isn't connected; this is the system default.
    pub(super) stands_in: bool,
}

pub(super) fn resolve_cpal_device(
    host: &cpal::Host,
    requested_id: Option<&str>,
) -> Result<ResolvedDevice, String> {
    let requested_id = requested_id.filter(|id| !id.is_empty());
    if let Some(found) = requested_id.and_then(|id| find_output_device(host, id)) {
        let (device, name) = found;
        return Ok(ResolvedDevice {
            device,
            name: Some(name),
            stands_in: false,
        });
    }
    if let Some(id) = requested_id {
        log::warn!("Chosen output device {id} isn't connected; using the system default");
    }
    let device = select_output_device(host)?;
    Ok(ResolvedDevice {
        name: Some(resolve_device_display_name(&device)),
        device,
        stands_in: requested_id.is_some(),
    })
}
