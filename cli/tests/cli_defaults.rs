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

#[cfg(unix)]
struct BootstrapPinProject {
    _temp: TempDir,
    root: std::path::PathBuf,
}

#[cfg(unix)]
impl BootstrapPinProject {
    fn new() -> Self {
        let temp = TempDir::new().expect("failed to create bootstrap project root");
        let root = temp.path().join("project");
        std::fs::create_dir_all(&root).expect("create bootstrap project");
        let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root");
        std::fs::copy(repo_root.join(".depos.cmake"), root.join(".depos.cmake"))
            .expect("copy .depos.cmake into project");
        std::fs::write(root.join("empty.cmake"), "# no dependencies\n").expect("write manifest");
        std::fs::write(
            root.join("CMakeLists.txt"),
            "cmake_minimum_required(VERSION 3.21)\nproject(depos_bootstrap_pin_probe LANGUAGES NONE)\ninclude(\"${CMAKE_CURRENT_LIST_DIR}/.depos.cmake\")\ndepos_use(MANIFEST \"${CMAKE_CURRENT_SOURCE_DIR}/empty.cmake\")\n",
        )
        .expect("write project CMakeLists");
        Self { _temp: temp, root }
    }

    fn pin(&self, version: &str) {
        std::fs::write(
            self.root.join("depos.project.cmake"),
            format!(
                "set(DEPOS_BOOTSTRAP_VERSION \"{version}\" CACHE STRING \"Pinned depos version\" FORCE)\n"
            ),
        )
        .expect("write project defaults");
    }

    /// A fake `cargo install` that installs a depos wrapper reporting
    /// `reported_version`, or the version cargo was asked for when `None`.
    fn fake_cargo(&self, name: &str, reported_version: Option<&str>) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let cargo = self.root.join(format!("{name}-cargo"));
        let reported = match reported_version {
            Some(version) => version.to_string(),
            None => "$version".to_string(),
        };
        std::fs::write(
            &cargo,
            format!(
                r#"#!/usr/bin/env bash
set -euo pipefail
echo "$*" >> '{log}'
root=""
version=""
while (($#)); do
  case "$1" in
    --root) root="$2"; shift 2 ;;
    --version) version="$2"; shift 2 ;;
    -j) shift 2 ;;
    *) shift ;;
  esac
done
mkdir -p "$root/bin"
cat > "$root/bin/depos" <<WRAPPER
#!/usr/bin/env bash
if [[ "\${{1:-}}" == "--version" ]]; then
  echo "depos {reported}"
  exit 0
fi
exec '{real}' "\$@"
WRAPPER
chmod +x "$root/bin/depos"
"#,
                log = self.cargo_log().display(),
                reported = reported,
                real = env!("CARGO_BIN_EXE_depos"),
            ),
        )
        .expect("write fake cargo");
        let mut permissions = std::fs::metadata(&cargo)
            .expect("stat fake cargo")
            .permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&cargo, permissions).expect("chmod fake cargo");
        cargo
    }

    fn cargo_log(&self) -> std::path::PathBuf {
        self.root.join("cargo-invocations.log")
    }

    fn cargo_invocations(&self) -> usize {
        std::fs::read_to_string(self.cargo_log())
            .map(|log| log.lines().count())
            .unwrap_or(0)
    }

    fn configure(&self, cargo: &std::path::Path) -> (bool, String) {
        let output = Command::new("cmake")
            .arg("--fresh")
            .arg("-S")
            .arg(&self.root)
            .arg("-B")
            .arg(self.root.join("build"))
            .arg("-DDEPOS_ALLOW_SYSTEM_EXECUTABLE=OFF")
            .arg(format!("-DDEPOS_CARGO_EXECUTABLE={}", cargo.display()))
            .output()
            .expect("failed to run cmake");
        (
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    }

    fn bootstrapped_tool_version(&self) -> String {
        let tools = self.root.join(".depos/.tool");
        let host = std::fs::read_dir(&tools)
            .expect("read bootstrapped tool root")
            .next()
            .expect("one bootstrapped host runtime")
            .expect("tool entry")
            .path();
        let output = Command::new(host.join("bin/depos"))
            .arg("--version")
            .output()
            .expect("run bootstrapped depos");
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }
}

#[cfg(unix)]
#[test]
fn cmake_bootstrap_rebootstraps_a_project_local_tool_that_does_not_match_the_pin() {
    let project = BootstrapPinProject::new();
    let cargo = project.fake_cargo("honest", None);

    project.pin("1.1.1");
    let (ok, output) = project.configure(&cargo);
    assert!(ok, "initial bootstrap failed: {output}");
    assert_eq!(project.bootstrapped_tool_version(), "depos 1.1.1");
    assert_eq!(project.cargo_invocations(), 1);

    project.pin("9.9.9");
    let (ok, output) = project.configure(&cargo);
    assert!(ok, "re-bootstrap for the new pin failed: {output}");
    assert!(
        output.contains("depos: bootstrapping depos 9.9.9 locally with cargo install"),
        "a pin change must re-bootstrap the project-local tool: {output}"
    );
    assert_eq!(project.cargo_invocations(), 2);
    assert_eq!(project.bootstrapped_tool_version(), "depos 9.9.9");
}

#[cfg(unix)]
#[test]
fn cmake_bootstrap_fails_closed_when_the_installed_tool_reports_another_version() {
    let project = BootstrapPinProject::new();
    project.pin("9.9.9");
    let cargo = project.fake_cargo("mismatched", Some("0.5.7"));

    let (ok, output) = project.configure(&cargo);
    assert!(
        !ok,
        "a bootstrapped depos that does not report the pinned version must be rejected: {output}"
    );
    assert!(
        output
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("does not match the pinned DEPOS_BOOTSTRAP_VERSION 9.9.9"),
        "{output}"
    );
}
