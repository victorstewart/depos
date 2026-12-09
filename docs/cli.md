# CLI Reference

`depos` is a tool binary. Use it directly when you want to register recipes, sync manifests, or inspect state outside of the CMake helper flow.

## Install

```bash
cargo install depos --version 0.5.8
```

If you are using `.depos.cmake`, you can also let it bootstrap `depos 0.5.8` locally on first use instead of preinstalling it.

## Core Commands

Register a recipe:

```bash
depos register --file /path/to/main.DepoFile --namespace release
```

Sync a manifest:

```bash
depos sync --manifest /path/to/deps.cmake
```

On macOS, materialize a distinct iPhoneOS or simulator variant:

```bash
depos sync --manifest /path/to/deps.cmake --target-platform ios
depos sync --manifest /path/to/deps.cmake --target-platform ios-simulator
```

`--target-platform` accepts `host` (the default), `ios`, or `ios-simulator`.
The two iOS values fail closed on non-macOS hosts.

Use a project-local root:

```bash
depos register --depos-root "$PWD/.deps/depos" --file /path/to/main.DepoFile --namespace release
depos sync --depos-root "$PWD/.deps/depos" --manifest /path/to/deps.cmake
```

Inspect state:

```bash
depos status
depos status --refresh
depos status --target-platform ios
depos registry-dir --manifest /path/to/deps.cmake
```

Status and materialization logs are stored separately for each target platform.

## Root Layout

`depos` uses one root. It defaults to `~/.depos` on Unix and `%USERPROFILE%\\.depos` on Windows.

```text
depos_root/
  depofiles/local/<name>/<namespace>/<version>/main.DepoFile
  depofiles/.embedded/<name>/<namespace>/<version>/main.DepoFile
  store/<variant>/<name>/<namespace>/<version>/...
  registry/<variant>/<manifest-profile>/...
```

`<variant>` names the host OS, the target architecture, and any non-host target
platform, for example `linux-aarch64-aarch64_v2`, `macos-aarch64-aarch64_v2`, or
`macos-aarch64-aarch64-ios-simulator_v2`, so a macOS host and a Linux guest that
share one root never share store outputs or package metadata. Stores written
under the earlier `<arch>-<arch>_v1` names are not reused; packages are rebuilt
into the new variant on the next sync.

That root holds:

- registered `DepoFile`s
- generated embedded dependency `DepoFile`s discovered from fetched source trees
- materialized package outputs
- generated CMake registries

Several depos processes may share one root, for example concurrent CMake
configures of different build trees. They coordinate through advisory file
locks under `.run/locks/` rather than one root-wide lock, so unrelated packages
still materialize in parallel:

- `sources/<name>/<namespace>/<version>.lock` guards a package's download tree.
  Fetching, extracting, and building from it hold this lock; sources are
  cloned or extracted into a private sibling directory and renamed into place.
- `packages/<variant>/<name>/<namespace>/<version>.lock` guards a package's
  store in one variant. Rebuilding the store holds it exclusively; building a
  dependent holds it shared, so a store is never rebuilt under a build that
  reads it. A process that waited for another's build finds the store current
  and reuses it.
- `root.lock` guards the embedded `DepoFile` catalog. `sync` stages its catalog
  privately and holds this lock only to publish it and resolve requests;
  `registry-dir`, `register`, `unregister`, and `status --refresh` hold it for
  the whole command.

Generated registry files are replaced atomically.

## Linux Provider Runtime Knobs

On macOS and Windows, `BUILD_ROOT OCI <image>` enters the local Linux-provider path. Runtime selection stays outside the `DepoFile` surface:

- `DEPOS_LINUX_PROVIDER=auto` selects the host-appropriate provider
- `DEPOS_LINUX_PROVIDER=wsl2` forces the Windows WSL2 provider
- `DEPOS_LINUX_PROVIDER=mac-local` forces the macOS direct-helper path
- `DEPOS_LINUX_PROVIDER_ROOT=/absolute/linux/path` overrides the provider-side runtime root
- `DEPOS_WSL_DISTRO=<name>` selects the WSL distro when `wsl2` is active; otherwise Windows auto mode prefers `Ubuntu-24.04` and installs it lazily if needed
- `DEPOS_APPLE_VIRTUALIZATION_HELPER=/absolute/path/to/helper` points macOS at the direct helper executable
- `DEPOS_APPLE_VIRTUALIZATION_VM=<name>` overrides the default macOS VM name

The provider runtime root keeps `provider-metadata.env` plus versioned bootstrap state and caches so the Linux-side runtime can be inspected directly.

On macOS and Windows, `depos` still rejects Linux-only advanced requests without `BUILD_ROOT OCI <image>`.

## Linux Native Isolation Knobs

On Linux, package command builds use `DEPOS_LINUX_ISOLATION`:

- `auto`: default; try rootless user namespaces first
- `rootless`: require rootless user namespaces
- `host`: force host-staged execution, valid only for `BUILD_ROOT SYSTEM`
- `privileged`: use privileged namespaces, requiring `CAP_SYS_ADMIN`

When auto mode cannot create rootless namespaces, `BUILD_ROOT SYSTEM` falls back to host-staged execution. `BUILD_ROOT SCRATCH` and `BUILD_ROOT OCI <image>` fail instead of weakening their root contract.

## Resolution Order In CMake

When `.depos.cmake` resolves the tool, the order is:

1. project-local bootstrap into `.depos/`
2. explicit override such as `DEPOS_EXECUTABLE`
3. optional system `depos` on `PATH` if the project opts into it

For the landing-page flow, start with [README.md](../README.md). For CMake behavior, see [cmake.md](cmake.md).
