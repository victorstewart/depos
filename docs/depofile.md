# DepoFile Reference

`DepoFile`s are line-oriented dependency recipes. They describe identity, source, build behavior, exported targets, and optional isolation requirements.

## Smallest Useful Shape

```text
NAME itoa
VERSION main
SOURCE GIT https://github.com/jeaiii/itoa.git main
TARGET itoa::itoa INTERFACE include
```

That is enough for a header-only dependency: name, version, source, and exported include path.

## Core Fields

- `NAME <name>`: package name
- `VERSION <version>`: package version label
- `SOURCE GIT <url> <ref>`: Git source with branch, tag, or commit reference
- `SOURCE URL <url>`: tar or ZIP archive source; tar extraction strips one component, while ZIP extraction strips one shared wrapper directory and otherwise preserves relative paths
- `SOURCE_VARIANT <os> <build_arch> URL <url> SHA256 <sha256>`: select one pinned URL source for the effective build OS/architecture (`linux`, `macos`, or `windows`); variants cannot be mixed with `SOURCE`
- `SOURCE_SUBDIR <path>`: build from a subdirectory inside the fetched source tree
- `DEPENDS <name> VERSION <version>`: consume another package
- `ARTIFACT <path>`: publish a confined file, symlink, or directory tree; directory leaves are tracked as exports and escaping symlinks are rejected

`NAME`, `VERSION`, `SOURCE`, `SHA256`, `BUILD_ROOT`, `TOOLCHAIN`, `PRIMARY_TARGET`, and
`TARGET_PLATFORMS` may each appear only once; a repeated declaration is rejected instead of
silently replacing the earlier one.

## Publishing A Library

The recommended library-export shape is one detached top-level published `DepoFile` that
consumers download directly:

```text
NAME cascade_lib
VERSION 1.0.0
SOURCE URL https://example.com/cascade_lib-1.0.0.tar.gz
SHA256 <archive-digest>
BUILD_SYSTEM CMAKE
DEPENDS base_math VERSION 1.0.0
DEPENDS adder VERSION 1.0.0
TARGET cascade_lib::cascade_lib STATIC lib/libcascade_lib.a INTERFACE include
```

Keep that published `DepoFile` outside `depofiles/` and outside the source archive itself.
Inside the source archive, keep only the library's dependency recipes under `depofiles/`.

ZIP sources are validated before extraction. Absolute and traversal paths, Windows path
variants, links and special entries, and duplicate or colliding output paths are rejected.

When a consumer requests the published `DepoFile`, `depos` fetches the source, discovers the
embedded dependency `DepoFile`s from that fetched source tree, cascades them automatically,
and resolves the transparent `DEPENDS` entries in the same flow. This detached published
`DepoFile` is the intended way to present your library for `depos` consumption.

## Build Systems

`depos` supports these recipe families today:

- `BUILD_SYSTEM CMAKE`
- `BUILD_SYSTEM MESON`
- `BUILD_SYSTEM AUTOCONF`
- `BUILD_SYSTEM CARGO`
- `BUILD_SYSTEM MANUAL`

Each family has matching directives for configure, build, and install behavior. A few common examples:

- `CMAKE_DEFINE BUILD_SHARED_LIBS=OFF`
- `AUTOCONF_CONFIGURE ...`
- `CARGO_BUILD cargo build --release ...`
- `MANUAL_INSTALL ...`

## Exported Targets

`TARGET` lines define what downstream builds can import.

Header-only export:

```text
TARGET itoa::itoa INTERFACE include
```

Static library export:

```text
TARGET zlib::zlib STATIC lib/libz.a INTERFACE include
```

Multi-target export:

```text
TARGET openssl INTERFACE include
TARGET openssl::crypto STATIC lib/libcrypto.a
TARGET openssl::ssl STATIC lib/libssl.a
LINK openssl openssl::crypto openssl::ssl
```

## Isolation And Platform Controls

- `BUILD_ROOT SYSTEM`: build against the host environment
- `BUILD_ROOT SCRATCH`: minimal hermetic Linux root
- `BUILD_ROOT OCI <image>`: pinned Linux rootfs
- `TOOLCHAIN ROOTFS`: Linux-only rootfs toolchain mode
- `BUILD_ARCH` and `TARGET_ARCH`: build/target split for advanced Linux flows
- `TARGET_PLATFORMS <platform...>`: explicit recipe support; defaults to `host`

Every build recipe receives `DEPO_TARGET_PLATFORM` with one of `host`, `ios`,
or `ios-simulator`. The CLI/CMake caller selects it, but every selected
`DepoFile` must explicitly include a non-host value in `TARGET_PLATFORMS` before
Depos will materialize it. Apple targets also require a native macOS
`BUILD_ROOT SYSTEM` pipeline. Recipes use the value to choose the matching SDK
while keeping the same package identity.

On Linux, `DEPOS_LINUX_ISOLATION=auto` tries rootless user namespaces first. If that is unavailable, `BUILD_ROOT SYSTEM` may fall back to host-staged execution, but `BUILD_ROOT SCRATCH` and `BUILD_ROOT OCI <image>` fail rather than weakening their root contract.

On macOS and Windows, `depos` keeps native `BUILD_ROOT SYSTEM` on the portable host backend. [EXPERIMENTAL] `BUILD_ROOT OCI <image>` now routes through a local Linux provider instead of being rejected outright. `depos` still explicitly rejects:

- `BUILD_ROOT SCRATCH`
- `TOOLCHAIN ROOTFS` without `BUILD_ROOT OCI`
- `BUILD_ARCH != TARGET_ARCH` without `BUILD_ROOT OCI`

Provider selection stays in runtime configuration rather than the recipe:

- `DEPOS_LINUX_PROVIDER=auto`
- `DEPOS_LINUX_PROVIDER=wsl2`
- `DEPOS_LINUX_PROVIDER=mac-local`
- `DEPOS_LINUX_PROVIDER_ROOT=/absolute/linux/path`

On Windows, `DEPOS_LINUX_PROVIDER=auto` prefers a local `Ubuntu-24.04` WSL provider and installs it lazily when no provider distro exists. Set `DEPOS_WSL_DISTRO=<name>` to force a different WSL distro.

`DepoFile`s are trusted inputs. `depos` is not a hostile-code sandbox.

## Real Examples In This Repo

- [itoa](../depofiles/local/itoa/nametag/main/main.DepoFile)
- [bitsery](../depofiles/local/bitsery/nametag/5.2.3/main.DepoFile)
- [zlib](../depofiles/local/zlib/nametag/1.3.2/main.DepoFile)
- [openssl](../depofiles/local/openssl/nametag/3.4.1/main.DepoFile)

For build-root behavior and the ambient-host-leakage motivation, see [build-roots.md](build-roots.md).
