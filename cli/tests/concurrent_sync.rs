#![cfg(any(target_os = "linux", target_os = "macos"))]
// Copyright 2026 Victor Stewart
// SPDX-License-Identifier: Apache-2.0

//! Several independent `depos sync` processes sharing one depos root, as
//! concurrent CMake configures of different build trees do. Every process must
//! succeed and the root must end with one valid store per package.

use depos::default_variant;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tar::Builder;
use tempfile::TempDir;

const SYNC_PROCESSES: usize = 6;
const SLOW_SOURCE_FILES: usize = 3_000;
const SLOW_SOURCE_BLOB_BYTES: usize = 4 * 1024 * 1024;

/// The depos binary under test. `DEPOS_CONCURRENT_SYNC_TEST_EXECUTABLE` points
/// the test at another build (for example a published release) to reproduce
/// the race it guards against.
fn depos_executable() -> PathBuf {
    std::env::var_os("DEPOS_CONCURRENT_SYNC_TEST_EXECUTABLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_depos")))
}

fn write(path: &Path, contents: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directory");
    }
    fs::write(path, contents).expect("write file");
}

fn run(current_dir: &Path, program: &str, args: &[&str]) {
    let status = Command::new(program)
        .args(args)
        .current_dir(current_dir)
        .status()
        .unwrap_or_else(|error| panic!("spawn {program}: {error}"));
    assert!(status.success(), "{program} {args:?} failed: {status}");
}

/// A source archive that takes a while to extract and to delete: thousands of
/// small files plus one large blob, all under one top-level directory.
fn create_slow_source_archive(scratch: &Path) -> PathBuf {
    let tree = scratch.join("race_slow-1.0.0");
    for index in 0..SLOW_SOURCE_FILES {
        write(
            &tree.join(format!("payload/{:02}/file-{index:05}.txt", index % 64)),
            format!("payload file {index}\n"),
        );
    }
    write(
        &tree.join("payload/blob.bin"),
        (0..SLOW_SOURCE_BLOB_BYTES)
            .map(|index| (index % 251) as u8)
            .collect::<Vec<_>>(),
    );
    let archive = scratch.join("race_slow-1.0.0.tar");
    let mut builder = Builder::new(fs::File::create(&archive).expect("create archive"));
    builder
        .append_dir_all("race_slow-1.0.0", &tree)
        .expect("append source tree");
    builder.finish().expect("finish archive");
    archive
}

fn create_git_source(scratch: &Path) -> PathBuf {
    let repo = scratch.join("race_git_upstream");
    write(&repo.join("payload/race_git.txt"), "race git payload\n");
    run(&repo, "git", &["init", "-q"]);
    run(&repo, "git", &["add", "."]);
    run(
        &repo,
        "git",
        &[
            "-c",
            "user.name=depos",
            "-c",
            "user.email=depos@example.invalid",
            "commit",
            "-q",
            "-m",
            "seed",
        ],
    );
    repo
}

struct Root {
    _temp: TempDir,
    root: PathBuf,
    manifest: PathBuf,
}

impl Root {
    fn new() -> Self {
        let temp = tempfile::tempdir().expect("create temp root");
        let base = fs::canonicalize(temp.path()).expect("canonical temp root");
        let root = base.join("depos-root");
        let scratch = base.join("upstreams");
        fs::create_dir_all(root.join("depofiles")).expect("create depofiles root");
        fs::create_dir_all(&scratch).expect("create upstream root");

        let archive = create_slow_source_archive(&scratch);
        let repo = create_git_source(&scratch);
        let expected_files = SLOW_SOURCE_FILES + 1;

        // The install checks the whole extracted tree before and after a pause,
        // so a concurrent process re-extracting or deleting the shared source
        // tree mid-build fails the build. The nonce identifies the one build
        // whose output must survive.
        write(
            &root.join("depofiles/local/race_slow/release/1.0.0/main.DepoFile"),
            format!(
                "NAME race_slow\nVERSION 1.0.0\nSYSTEM_LIBS NEVER\nSOURCE URL file://{archive}\nBUILD_SYSTEM MANUAL\nARTIFACT share/race_slow/summary.txt\nMANUAL_INSTALL_SH <<'EOF'\n\
count_files() {{ find \"$DEPO_SOURCE_DIR/payload\" -type f | wc -l | tr -d ' '; }}\n\
test \"$(count_files)\" = {expected_files}\n\
sleep 1\n\
test \"$(count_files)\" = {expected_files}\n\
test \"$(cat \"$DEPO_SOURCE_DIR/payload/07/file-00007.txt\")\" = 'payload file 7'\n\
mkdir -p \"$DEPO_PREFIX/share/race_slow\"\n\
printf 'files=%s nonce=%s-%s\\n' \"$(count_files)\" \"$$\" \"$(date +%s%N)\" > \"$DEPO_PREFIX/share/race_slow/summary.txt\"\n\
EOF\n",
                archive = archive.display()
            ),
        );
        // A GIT source package that builds against race_slow's store, so its
        // build overlaps other processes' work on its dependency.
        write(
            &root.join("depofiles/local/race_git/release/1.0.0/main.DepoFile"),
            format!(
                "NAME race_git\nVERSION 1.0.0\nSYSTEM_LIBS NEVER\nDEPENDS race_slow VERSION 1.0.0\nSOURCE GIT {repo} HEAD\nBUILD_SYSTEM MANUAL\nARTIFACT share/race_git/summary.txt\nMANUAL_INSTALL_SH <<'EOF'\n\
test -f \"$DEPO_DEP_RACE_SLOW_RELEASE_ROOT/share/race_slow/summary.txt\"\n\
test \"$(cat \"$DEPO_SOURCE_DIR/payload/race_git.txt\")\" = 'race git payload'\n\
sleep 1\n\
test -f \"$DEPO_DEP_RACE_SLOW_RELEASE_ROOT/share/race_slow/summary.txt\"\n\
mkdir -p \"$DEPO_PREFIX/share/race_git\"\n\
printf 'nonce=%s-%s\\n' \"$$\" \"$(date +%s%N)\" > \"$DEPO_PREFIX/share/race_git/summary.txt\"\n\
EOF\n",
                repo = repo.display()
            ),
        );
        let manifest = root.join("manifests/race.cmake");
        write(
            &manifest,
            "depos_require(race_slow VERSION 1.0.0)\ndepos_require(race_git VERSION 1.0.0)\n",
        );
        Self {
            _temp: temp,
            root,
            manifest,
        }
    }

    fn spawn_sync(&self) -> std::process::Child {
        Command::new(depos_executable())
            .arg("sync")
            .arg("--depos-root")
            .arg(&self.root)
            .arg("--manifest")
            .arg(&self.manifest)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn depos sync")
    }

    fn store_file(&self, package: &str, relative: &str) -> PathBuf {
        self.root
            .join("store")
            .join(default_variant())
            .join(package)
            .join("release/1.0.0")
            .join(relative)
    }

    fn summaries(&self) -> (String, String) {
        (
            fs::read_to_string(self.store_file("race_slow", "share/race_slow/summary.txt"))
                .expect("read race_slow store output"),
            fs::read_to_string(self.store_file("race_git", "share/race_git/summary.txt"))
                .expect("read race_git store output"),
        )
    }
}

fn describe(outputs: &[Output]) -> String {
    outputs
        .iter()
        .enumerate()
        .map(|(index, output)| {
            format!(
                "--- sync {index}: {}\nstdout:\n{}\nstderr:\n{}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn scratch_leftovers(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| {
                    ["-staging-", "-previous-", "-trash-", "-write-"]
                        .iter()
                        .any(|marker| name.contains(&format!(".depos{marker}")))
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn concurrent_sync_processes_share_one_root_and_one_store() {
    let root = Root::new();

    let children = (0..SYNC_PROCESSES)
        .map(|_| root.spawn_sync())
        .collect::<Vec<_>>();
    let outputs = children
        .into_iter()
        .map(|child| child.wait_with_output().expect("wait for depos sync"))
        .collect::<Vec<_>>();
    assert!(
        outputs.iter().all(|output| output.status.success()),
        "every concurrent sync must succeed\n{}",
        describe(&outputs)
    );

    let (slow_summary, git_summary) = root.summaries();
    assert!(
        slow_summary.starts_with(&format!("files={} nonce=", SLOW_SOURCE_FILES + 1)),
        "race_slow store holds a build from an incomplete source tree: {slow_summary}"
    );
    assert!(git_summary.starts_with("nonce="), "{git_summary}");

    for directory in [
        root.root.join("downloads/race_slow/release/1.0.0"),
        root.root.join("downloads/race_git/release/1.0.0"),
        root.root.join("depofiles"),
    ] {
        let leftovers = scratch_leftovers(&directory);
        assert!(
            leftovers.is_empty(),
            "{} still holds scratch trees: {leftovers:?}",
            directory.display()
        );
    }

    // The store the racing processes left behind is current: a further sync
    // reuses it instead of rebuilding.
    let rerun = root
        .spawn_sync()
        .wait_with_output()
        .expect("wait for follow-up sync");
    assert!(
        rerun.status.success(),
        "follow-up sync failed\n{}",
        describe(std::slice::from_ref(&rerun))
    );
    assert_eq!(
        root.summaries(),
        (slow_summary, git_summary),
        "a follow-up sync rebuilt a store the concurrent syncs had completed"
    );
}

/// Two syncs of unrelated packages against one root build at the same time:
/// the root is not serialized by one global lock. Each install records its own
/// start and end, and the windows must overlap.
#[cfg(target_os = "linux")]
#[test]
fn concurrent_syncs_of_unrelated_packages_build_in_parallel() {
    let temp = tempfile::tempdir().expect("create temp root");
    let base = fs::canonicalize(temp.path()).expect("canonical temp root");
    let root = base.join("depos-root");
    fs::create_dir_all(root.join("depofiles")).expect("create depofiles root");
    let names = ["overlap_alpha", "overlap_beta"];
    for name in names {
        let tree = base.join(format!("upstreams/{name}-1.0.0"));
        write(&tree.join("README"), format!("{name}\n"));
        let archive = base.join(format!("upstreams/{name}-1.0.0.tar"));
        let mut builder = Builder::new(fs::File::create(&archive).expect("create archive"));
        builder
            .append_dir_all(format!("{name}-1.0.0"), &tree)
            .expect("append source tree");
        builder.finish().expect("finish archive");
        write(
            &root.join(format!("depofiles/local/{name}/release/1.0.0/main.DepoFile")),
            format!(
                "NAME {name}\nVERSION 1.0.0\nSYSTEM_LIBS NEVER\nSOURCE URL file://{archive}\nBUILD_SYSTEM MANUAL\nARTIFACT share/{name}/window\nMANUAL_INSTALL_SH <<'EOF'\n\
start=$(date +%s%N)\n\
sleep 3\n\
mkdir -p \"$DEPO_PREFIX/share/{name}\"\n\
printf '%s %s\\n' \"$start\" \"$(date +%s%N)\" > \"$DEPO_PREFIX/share/{name}/window\"\n\
EOF\n",
                archive = archive.display()
            ),
        );
        write(
            &root.join(format!("manifests/{name}.cmake")),
            format!("depos_require({name} VERSION 1.0.0)\n"),
        );
    }

    let children = names
        .iter()
        .map(|name| {
            Command::new(depos_executable())
                .arg("sync")
                .arg("--depos-root")
                .arg(&root)
                .arg("--manifest")
                .arg(root.join(format!("manifests/{name}.cmake")))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("spawn depos sync")
        })
        .collect::<Vec<_>>();
    let outputs = children
        .into_iter()
        .map(|child| child.wait_with_output().expect("wait for depos sync"))
        .collect::<Vec<_>>();
    assert!(
        outputs.iter().all(|output| output.status.success()),
        "every concurrent sync must succeed\n{}",
        describe(&outputs)
    );

    let windows = names
        .iter()
        .map(|name| {
            let text = fs::read_to_string(
                root.join("store")
                    .join(default_variant())
                    .join(name)
                    .join(format!("release/1.0.0/share/{name}/window")),
            )
            .expect("read install window");
            let mut fields = text.split_whitespace().map(|field| {
                field
                    .parse::<u128>()
                    .expect("install window holds nanosecond timestamps")
            });
            (fields.next().unwrap(), fields.next().unwrap())
        })
        .collect::<Vec<_>>();
    let latest_start = windows.iter().map(|window| window.0).max().unwrap();
    let earliest_end = windows.iter().map(|window| window.1).min().unwrap();
    assert!(
        latest_start < earliest_end,
        "unrelated packages in separate syncs must build concurrently, windows {windows:?}\n{}",
        describe(&outputs)
    );
}

/// Each build tree bootstraps its own copy of the same depos release, so
/// byte-identical engines at different paths must share one store. A
/// different engine binary must still rebuild it.
#[test]
fn identical_engines_at_different_paths_share_one_store() {
    let temp = tempfile::tempdir().expect("create temp root");
    let base = fs::canonicalize(temp.path()).expect("canonical temp root");
    let root = base.join("depos-root");
    fs::create_dir_all(root.join("depofiles")).expect("create depofiles root");

    let engine_bytes = fs::read(depos_executable()).expect("read depos executable");
    let install_engine = |relative: &str, bytes: &[u8]| {
        let path = base.join(relative);
        write(&path, bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("make engine executable");
        }
        path
    };
    let first_engine = install_engine("build-one/depos-bootstrap/bin/depos", &engine_bytes);
    let second_engine = install_engine("build-two/depos-bootstrap/bin/depos", &engine_bytes);
    // Trailing bytes change the engine's identity without changing behavior.
    let mut different_bytes = engine_bytes.clone();
    different_bytes.extend_from_slice(b"\ndepos-different-engine\n");
    let different_engine =
        install_engine("build-three/depos-bootstrap/bin/depos", &different_bytes);

    let tree = base.join("upstreams/engine_reuse-1.0.0");
    write(&tree.join("README"), "engine reuse\n");
    let archive = base.join("upstreams/engine_reuse-1.0.0.tar");
    let mut builder = Builder::new(fs::File::create(&archive).expect("create archive"));
    builder
        .append_dir_all("engine_reuse-1.0.0", &tree)
        .expect("append source tree");
    builder.finish().expect("finish archive");
    write(
        &root.join("depofiles/local/engine_reuse/release/1.0.0/main.DepoFile"),
        format!(
            "NAME engine_reuse\nVERSION 1.0.0\nSYSTEM_LIBS NEVER\nSOURCE URL file://{archive}\nBUILD_SYSTEM MANUAL\nARTIFACT share/engine_reuse/build.txt\nMANUAL_INSTALL_SH <<'EOF'\n\
mkdir -p \"$DEPO_PREFIX/share/engine_reuse\"\n\
printf 'nonce=%s-%s\\n' \"$$\" \"$(date +%s)$(od -An -N4 -tu4 /dev/urandom | tr -d ' ')\" > \"$DEPO_PREFIX/share/engine_reuse/build.txt\"\n\
EOF\n",
            archive = archive.display()
        ),
    );
    let manifest = root.join("manifests/engine_reuse.cmake");
    write(&manifest, "depos_require(engine_reuse VERSION 1.0.0)\n");

    let sync_with = |engine: &Path| {
        let output = Command::new(engine)
            .arg("sync")
            .arg("--depos-root")
            .arg(&root)
            .arg("--manifest")
            .arg(&manifest)
            .stdin(Stdio::null())
            .output()
            .expect("run depos sync");
        assert!(
            output.status.success(),
            "sync with {} failed\n{}",
            engine.display(),
            describe(std::slice::from_ref(&output))
        );
        fs::read_to_string(
            root.join("store")
                .join(default_variant())
                .join("engine_reuse/release/1.0.0/share/engine_reuse/build.txt"),
        )
        .expect("read store output")
    };

    let first_build = sync_with(&first_engine);
    assert_eq!(
        sync_with(&second_engine),
        first_build,
        "an identical engine at another path rebuilt the store"
    );
    assert_ne!(
        sync_with(&different_engine),
        first_build,
        "a different engine binary reused a store built by another engine"
    );
}
