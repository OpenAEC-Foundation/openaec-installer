//! Versies vergelijken, zoals apps ze opgeven: `0.8.7`, `2026.52.0`, of zonder eeuw.

use std::cmp::Ordering;

fn numbers(version: &str) -> Vec<u64> {
    version.trim().trim_start_matches(['v', 'V']).split(['.', '+', '-']).map_while(|part| part.parse().ok()).collect()
}

pub fn compare(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (numbers(a), numbers(b));
    // Een MSI kan niet hoger dan 255, dus staat 2026.43 daar als 26.43.
    let short = |v: &[u64]| v.first().is_some_and(|n| *n < 100);
    let long = |v: &[u64]| v.first().is_some_and(|n| *n >= 2000);
    if short(&a) && long(&b) {
        a[0] += 2000;
    } else if short(&b) && long(&a) {
        b[0] += 2000;
    }
    let length = a.len().max(b.len());
    a.resize(length, 0);
    b.resize(length, 0);
    a.cmp(&b)
}

pub fn older(a: &str, b: &str) -> bool {
    compare(a, b) == Ordering::Less
}

/// De versie in een bestandsnaam: `Open.Frame.Studio_0.5.2_x64-setup.exe` geeft `0.5.2`.
pub fn in_name(name: &str) -> Option<&str> {
    name.split(['_', '-'])
        .map(|part| part.trim_start_matches(['v', 'V']))
        .find(|part| part.contains('.') && part.split('.').all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_per_number() {
        assert!(older("0.9.0", "0.10.0") && older("2026.7.9", "2026.7.10") && older("1.0", "1.0.1"));
        assert_eq!(compare("v2026.52.0", "2026.52"), Ordering::Equal);
        assert!(older("2026.52.0-beta", "2026.52.1"));
    }

    #[test]
    fn a_year_without_the_century_is_the_same_year() {
        assert_eq!(compare("26.43.0", "2026.43"), Ordering::Equal);
        assert!(older("26.42.0", "2026.43.0") && older("2026.42.0", "26.43.0"));
        // Van 0.x naar het jaartal is wel nieuwer.
        assert!(older("0.13.0", "2026.43.0"));
    }

    #[test]
    fn reads_the_version_from_a_file_name() {
        assert_eq!(in_name("Open.Planner.Studio_2026.7.10_x64-setup.exe"), Some("2026.7.10"));
        assert_eq!(in_name("OpenCADStudio-v0.8.0-windows-x86_64-installer.msi"), Some("0.8.0"));
        assert_eq!(in_name("Open 3D Studio_0.8.0_amd64.AppImage"), Some("0.8.0"));
        assert_eq!(in_name("latest.json"), None);
    }
}
