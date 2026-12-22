use super::app_logging::{append_bounded_log, MAX_LOG_LINES};
use super::*;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn configuration(macro_keys: &str, action: &str, target: &str) -> HotkeyConfiguration {
    HotkeyConfiguration {
        id: "test".to_string(),
        macro_keys: macro_keys.to_string(),
        action: action.to_string(),
        target: target.to_string(),
    }
}

#[test]
fn parses_the_shortcut_format_shown_in_the_ui() {
    let captured = parse_hotkey("Ctrl + Alt + K").unwrap();
    let expected = Shortcut::from_str("control+alt+KeyK").unwrap();
    assert_eq!(captured.id(), expected.id());
}

#[test]
fn rejects_duplicate_shortcuts() {
    let configurations = [
        configuration("Ctrl + K", "cycle", ""),
        configuration("Ctrl+K", "change_to", "Speakers"),
    ];

    assert!(prepare_hotkeys(&configurations).is_err());
}

#[test]
fn rejects_change_to_hotkeys_without_a_target() {
    let configurations = [configuration("Ctrl + K", "change_to", "  ")];

    assert!(prepare_hotkeys(&configurations).is_err());
}

#[test]
fn update_check_only_accepts_newer_semantic_versions() {
    assert!(release_is_newer("v0.2.0", "0.1.0").unwrap());
    assert!(!release_is_newer("v0.1.0", "0.1.0").unwrap());
    assert!(!release_is_newer("v0.0.9", "0.1.0").unwrap());
    assert!(release_is_newer("v0.2.0-rc.1", "0.1.0").unwrap());
    assert!(!release_is_newer("v0.2.0-rc.1", "0.2.0").unwrap());
}

#[test]
fn selects_a_windows_installer_asset() {
    let release = GitHubRelease {
        tag_name: "v0.2.0".to_string(),
        assets: vec![
            GitHubReleaseAsset {
                name: "Tahono-Tray.exe".to_string(),
                browser_download_url: "https://github.com/example/Tahono-Tray.exe".to_string(),
            },
            GitHubReleaseAsset {
                name: "Tahono-Tray.msi".to_string(),
                browser_download_url: "https://github.com/example/Tahono-Tray.msi".to_string(),
            },
        ],
    };

    assert_eq!(
        windows_installer_asset(&release, InstalledPackageKind::MsiPerMachine)
            .unwrap()
            .name,
        "Tahono-Tray.msi"
    );
}

#[test]
fn update_check_rejects_releases_without_a_windows_installer() {
    let release = GitHubRelease {
        tag_name: "v0.2.0".to_string(),
        assets: vec![GitHubReleaseAsset {
            name: "source.zip".to_string(),
            browser_download_url: "https://github.com/example/source.zip".to_string(),
        }],
    };

    assert!(windows_installer_asset(&release, InstalledPackageKind::MsiPerMachine).is_err());
}


#[test]
fn automatic_tray_icon_color_contrasts_with_the_system_theme() {
    assert_eq!(
        tray_icon_color_for_system(TrayIconColor::Auto, true),
        TrayIconColor::Black
    );
    assert_eq!(
        tray_icon_color_for_system(TrayIconColor::Auto, false),
        TrayIconColor::White
    );
}

#[test]
fn explicit_tray_icon_color_overrides_the_system_theme() {
    assert_eq!(
        tray_icon_color_for_system(TrayIconColor::Black, false),
        TrayIconColor::Black
    );
    assert_eq!(
        tray_icon_color_for_system(TrayIconColor::White, true),
        TrayIconColor::White
    );
}

#[test]
fn tray_icon_color_preference_parses_only_supported_options() {
    assert_eq!(TrayIconColor::parse("auto"), Some(TrayIconColor::Auto));
    assert_eq!(TrayIconColor::parse("black"), Some(TrayIconColor::Black));
    assert_eq!(TrayIconColor::parse("white"), Some(TrayIconColor::White));
    assert_eq!(TrayIconColor::parse("blue"), None);
}

#[test]
fn device_types_default_to_speakers_and_support_headphones() {
    assert_eq!(DeviceType::default(), DeviceType::Speakers);
    assert_eq!(
        serde_json::from_str::<DeviceType>("\"headphones\"").unwrap(),
        DeviceType::Headphones
    );
    assert_eq!(
        serde_json::to_string(&DeviceType::Speakers).unwrap(),
        "\"speakers\""
    );
}

#[test]
fn app_log_files_retain_only_the_most_recent_1000_lines() {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "tahono-tray-log-{}-{timestamp}.log",
        std::process::id()
    ));

    for line in 0..=MAX_LOG_LINES {
        append_bounded_log(&path, &format!("line {line}")).unwrap();
    }

    let contents = fs::read_to_string(&path).unwrap();
    let lines = contents.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), MAX_LOG_LINES);
    assert_eq!(lines.first(), Some(&"line 1"));
    assert_eq!(lines.last(), Some(&"line 1000"));
    fs::remove_file(path).unwrap();
}
