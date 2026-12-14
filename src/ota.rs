//! Over-the-air firmware updates.
//!
//! App images sit in the firmware folder as `pulseboard-<version>.bin` (the
//! app image, not the full flash image). A device is told about the newest
//! one, with `X-Firmware-Url`, only when all of these hold: the rollout is
//! on for the device or its shop, the device reports an older version, and
//! the server's public address is `https://` (the firmware refuses anything
//! else).

use std::path::Path;

use crate::config::Config;

pub type Version = (u32, u32, u32);

/// `0.2.0` -> `(0, 2, 0)`.
pub fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.trim().split('.');
    let version = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(version)
}

/// `pulseboard-0.3.0.bin` -> `(0, 3, 0)`. Anything else is not firmware.
pub fn version_of_file(name: &str) -> Option<Version> {
    parse_version(name.strip_prefix("pulseboard-")?.strip_suffix(".bin")?)
}

/// The newest firmware image in the folder, if there is one.
pub fn newest(dir: &Path) -> Option<(Version, String)> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            Some((version_of_file(&name)?, name))
        })
        .max()
}

/// The address to send a device for its update, or `None` if it should stay
/// as it is.
pub fn firmware_url(
    config: &Config,
    device_version: Option<&str>,
    rollout: bool,
) -> Option<String> {
    if !rollout || !config.public_url.starts_with("https://") {
        return None;
    }
    // A device that does not say what it runs is left alone.
    let running = parse_version(device_version?)?;
    let (newest, file) = newest(&config.firmware_dir)?;
    (newest > running).then(|| format!("{}/firmware/{file}", config.public_url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_parse_and_compare() {
        assert_eq!(parse_version("0.2.0"), Some((0, 2, 0)));
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        assert_eq!(parse_version("0.2"), None);
        assert_eq!(parse_version("0.2.0.1"), None);
        assert_eq!(version_of_file("pulseboard-0.3.0.bin"), Some((0, 3, 0)));
        assert_eq!(version_of_file("pulseboard-0.3.0-full.bin"), None);
        assert_eq!(version_of_file("../secrets.bin"), None);
    }

    #[test]
    fn only_older_devices_in_a_rollout_get_an_address() {
        let dir = std::env::temp_dir().join(format!("pulseboard-ota-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pulseboard-0.2.0.bin"), b"old").unwrap();
        std::fs::write(dir.join("pulseboard-0.3.0.bin"), b"new").unwrap();
        std::fs::write(dir.join("notes.txt"), b"not firmware").unwrap();
        let mut config = Config::for_tests();
        config.firmware_dir = dir.clone();

        assert_eq!(
            firmware_url(&config, Some("0.2.0"), true).as_deref(),
            Some("https://pulseboard.test/firmware/pulseboard-0.3.0.bin")
        );
        assert_eq!(firmware_url(&config, Some("0.3.0"), true), None);
        assert_eq!(firmware_url(&config, Some("0.4.0"), true), None);
        assert_eq!(firmware_url(&config, Some("0.2.0"), false), None);
        assert_eq!(firmware_url(&config, None, true), None);
        config.public_url = "http://192.168.1.10:8080".into();
        assert_eq!(firmware_url(&config, Some("0.2.0"), true), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
