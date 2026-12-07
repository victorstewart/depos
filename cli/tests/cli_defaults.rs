// Copyright 2026 Victor Stewart
// SPDX-License-Identifier: Apache-2.0

use std::process::Command;
use tempfile::TempDir;

#[test]
fn version_reports_the_exact_package_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_depos"))
        .arg("--version")
        .output()
        .expect("failed to run depos --version");

    assert!(
        output.status.success(),
        "version failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("depos {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn status_defaults_depos_root_to_home_dot_depos_and_creates_it() {
    let temp_home = TempDir::new().expect("failed to create temp home");
    let default_root = temp_home.path().join(".depos");

    let output = Command::new(env!("CARGO_BIN_EXE_depos"))
        .arg("status")
        .env("HOME", temp_home.path())
        .output()
        .expect("failed to run depos status");

    assert!(
        output.status.success(),
        "status failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        default_root.is_dir(),
        "expected {} to exist",
        default_root.display()
    );
    assert!(
        output.stdout.is_empty(),
        "unexpected stdout: {:?}",
        output.stdout
    );
}

#[test]
fn status_uses_explicit_depos_root_instead_of_default() {
    let temp_home = TempDir::new().expect("failed to create temp home");
    let explicit_root = temp_home.path().join("custom-depos");
    let default_root = temp_home.path().join(".depos");

    let output = Command::new(env!("CARGO_BIN_EXE_depos"))
        .arg("status")
        .arg("--depos-root")
        .arg(&explicit_root)
        .env("HOME", temp_home.path())
        .output()
        .expect("failed to run depos status");

    assert!(
        output.status.success(),
        "status failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        explicit_root.is_dir(),
        "expected {} to exist",
        explicit_root.display()
    );
    assert!(
        !default_root.exists(),
        "did not expect default root {} to exist",
        default_root.display()
    );
}

#[cfg(target_os = "windows")]
#[test]
fn status_defaults_depos_root_to_userprofile_when_home_is_unset() {
    let temp_home = TempDir::new().expect("failed to create temp home");
    let default_root = temp_home.path().join(".depos");

    let output = Command::new(env!("CARGO_BIN_EXE_depos"))
        .arg("status")
        .env_remove("HOME")
        .env("USERPROFILE", temp_home.path())
        .output()
        .expect("failed to run depos status");

    assert!(
        output.status.success(),
        "status failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        default_root.is_dir(),
        "expected {} to exist",
        default_root.display()
    );
}

#[test]
fn cmake_default_variant_matches_cli_variant_and_names_the_host_os() {
    let temp = TempDir::new().expect("failed to create temp root");
    let depos_root = temp.path().join("depos-root");
    let manifest = temp.path().join("empty.cmake");
    std::fs::write(&manifest, "# no dependencies\n").expect("write empty manifest");

    let output = Command::new(env!("CARGO_BIN_EXE_depos"))
        .arg("registry-dir")
        .arg("--depos-root")
        .arg(&depos_root)
        .arg("--manifest")
        .arg(&manifest)
        .output()
        .expect("failed to run depos registry-dir");
    assert!(
        output.status.success(),
        "registry-dir failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let registry_dir = std::path::PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let cli_variant = registry_dir
        .parent()
        .and_then(|path| path.file_name())
        .expect("registry variant")
        .to_string_lossy()
        .into_owned();

    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root");
    let helper = repo_root.join(".depos.cmake");
    let project = temp.path().join("variant-probe");
    std::fs::create_dir_all(&project).expect("create probe project");
    std::fs::write(
        project.join("CMakeLists.txt"),
        format!(
            "cmake_minimum_required(VERSION 3.21)\nproject(depos_variant_probe LANGUAGES NONE)\ninclude([==[{}]==])\ndepos_default_variant(probe_variant)\nmessage(STATUS \"DEPOS_PROBE_VARIANT=${{probe_variant}}\")\n",
            helper.to_string_lossy().replace('\\', "/")
        ),
    )
    .expect("write probe project");
    let cmake = Command::new("cmake")
        .arg("-S")
        .arg(&project)
        .arg("-B")
        .arg(temp.path().join("variant-probe-build"))
        .output()
        .expect("failed to run cmake");
    let cmake_output = format!(
        "{}{}",
        String::from_utf8_lossy(&cmake.stdout),
        String::from_utf8_lossy(&cmake.stderr)
    );
    assert!(cmake.status.success(), "cmake probe failed: {cmake_output}");
    let cmake_variant = cmake_output
        .lines()
        .find_map(|line| line.split("DEPOS_PROBE_VARIANT=").nth(1))
        .expect("probe printed the CMake variant")
        .trim()
        .to_string();

    assert_eq!(
        cmake_variant, cli_variant,
        "CMake and the CLI must agree on the store/registry variant"
    );
    assert!(
        cli_variant.starts_with(&format!("{}-", std::env::consts::OS)),
        "variant {cli_variant} must name the host OS so different hosts sharing a root do not share a store"
    );
}
