# Copyright 2026 Victor Stewart
# SPDX-License-Identifier: Apache-2.0

cmake_minimum_required(VERSION 3.21)
project(depos LANGUAGES NONE)

include(CTest)
include("${CMAKE_CURRENT_SOURCE_DIR}/cmake/DepoConfig.cmake")

find_program(CARGO_EXECUTABLE cargo REQUIRED)

set(DEPOS_CLI_SOURCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/cli")
set(DEPOS_CLI_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/cargo")
set(DEPOS_CLI_OUTPUT_DIR "${CMAKE_CURRENT_BINARY_DIR}/bin")
set(DEPOS_CLI_OUTPUT_BINARY "${DEPOS_CLI_OUTPUT_DIR}/depos${CMAKE_EXECUTABLE_SUFFIX}")
set(DEPOS_CLI_BUILT_BINARY "${DEPOS_CLI_TARGET_DIR}/debug/depos${CMAKE_EXECUTABLE_SUFFIX}")

file(GLOB_RECURSE DEPOS_CLI_SOURCES
  "${DEPOS_CLI_SOURCE_DIR}/src/*.rs"
  "${DEPOS_CLI_SOURCE_DIR}/Cargo.toml"
  "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.lock"
)

add_custom_command(
  OUTPUT "${DEPOS_CLI_OUTPUT_BINARY}"
  COMMAND "${CMAKE_COMMAND}" -E make_directory "${DEPOS_CLI_OUTPUT_DIR}"
  COMMAND "${CMAKE_COMMAND}" -E env
          "CARGO_TARGET_DIR=${DEPOS_CLI_TARGET_DIR}"
          "${CARGO_EXECUTABLE}" build --locked --manifest-path "${DEPOS_CLI_SOURCE_DIR}/Cargo.toml" --bin depos
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different
          "${DEPOS_CLI_BUILT_BINARY}"
          "${DEPOS_CLI_OUTPUT_BINARY}"
  DEPENDS ${DEPOS_CLI_SOURCES}
  WORKING_DIRECTORY "${DEPOS_CLI_SOURCE_DIR}"
  VERBATIM
)

add_custom_target(depos ALL DEPENDS "${DEPOS_CLI_OUTPUT_BINARY}")

if (BUILD_TESTING)
  # The bootstrap smoke tests install this checkout's CLI through a fake
  # `cargo install`, so they pin the version that CLI reports: project-local
  # bootstrap runtimes must match DEPOS_BOOTSTRAP_VERSION exactly.
  file(
    STRINGS "${DEPOS_CLI_SOURCE_DIR}/Cargo.toml" DEPOS_TEST_CLI_VERSION_LINE
    REGEX "^version = \"[^\"]+\"$"
    LIMIT_COUNT 1
  )
  string(REGEX REPLACE "^version = \"([^\"]+)\"$" "\\1" DEPOS_TEST_CLI_VERSION "${DEPOS_TEST_CLI_VERSION_LINE}")
  if (DEPOS_TEST_CLI_VERSION STREQUAL "")
    message(FATAL_ERROR "Unable to read the depos CLI version from ${DEPOS_CLI_SOURCE_DIR}/Cargo.toml")
  endif()
  set(DEPOS_TEST_TOOLS_DIR "${CMAKE_CURRENT_BINARY_DIR}/test-tools")
  set(DEPOS_TEST_FAKE_CARGO_DIR "${DEPOS_TEST_TOOLS_DIR}/fake-cargo")
  file(MAKE_DIRECTORY "${DEPOS_TEST_FAKE_CARGO_DIR}")
  if (WIN32)
    file(TO_NATIVE_PATH "${DEPOS_CLI_OUTPUT_BINARY}" DEPOS_TEST_FAKE_CARGO_SOURCE_BINARY)
    set(DEPOS_TEST_FAKE_CARGO "${DEPOS_TEST_FAKE_CARGO_DIR}/cargo.cmd")
    file(WRITE "${DEPOS_TEST_FAKE_CARGO}" [=[
@echo off
setlocal EnableExtensions EnableDelayedExpansion

set "root="
set "version="
set "crate="

:loop
if "%~1"=="" goto after
if "%~1"=="install" shift & goto loop
if "%~1"=="--locked" shift & goto loop
if "%~1"=="--force" shift & goto loop
if "%~1"=="--root" (
  set "root=%~2"
  shift
  shift
  goto loop
)
if "%~1"=="--version" (
  set "version=%~2"
  shift
  shift
  goto loop
)
if "%~1"=="-j" (
  shift
  shift
  goto loop
)
if "%~1"=="depos" (
  set "crate=%~1"
  shift
  goto loop
)
echo unexpected cargo argument: %~1 1>&2
exit /b 1

:after
if "%root%"=="" exit /b 1
if not "%version%"=="]=] "${DEPOS_TEST_CLI_VERSION}" [=[" exit /b 1
if not "%crate%"=="depos" exit /b 1
if not exist "%root%\\bin" mkdir "%root%\\bin"
copy /Y "]=] "${DEPOS_TEST_FAKE_CARGO_SOURCE_BINARY}" [=[" "%root%\\bin\\depos.exe" >NUL
]=])
  else()
    set(DEPOS_TEST_FAKE_CARGO "${DEPOS_TEST_FAKE_CARGO_DIR}/cargo")
    file(WRITE "${DEPOS_TEST_FAKE_CARGO}" [=[
#!/usr/bin/env bash
set -euo pipefail

if [[ "${1:-}" != "install" ]]; then
  echo "unexpected cargo invocation: $*" >&2
  exit 1
fi

root=""
version=""
crate=""
while (($#)); do
  case "$1" in
    install|--locked|--force)
      shift
      ;;
    --root)
      root="$2"
      shift 2
      ;;
    --version)
      version="$2"
      shift 2
      ;;
    -j)
      shift 2
      ;;
    depos)
      crate="$1"
      shift
      ;;
    *)
      echo "unexpected cargo argument: $1" >&2
      exit 1
      ;;
  esac
done

test -n "$root"
test "$version" = "]=] "${DEPOS_TEST_CLI_VERSION}" [=["
test "$crate" = "depos"
mkdir -p "$root/bin"
source_binary="${DEPOS_TEST_FAKE_CARGO_SOURCE_BINARY:-]=] "${DEPOS_CLI_OUTPUT_BINARY}" [=[}"
cp "$source_binary" "$root/bin/depos"
]=])
    file(CHMOD "${DEPOS_TEST_FAKE_CARGO}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE)

    set(DEPOS_TEST_HOST_ONLY_BINARY "${DEPOS_TEST_TOOLS_DIR}/depos-host-only")
    file(WRITE "${DEPOS_TEST_HOST_ONLY_BINARY}" [=[
#!/usr/bin/env bash
set -euo pipefail

if [[ "${1:-}" == "sync" && "${2:-}" == "--help" ]]; then
  echo "Usage: depos sync --depos-root <DEPOS_ROOT> --manifest <MANIFEST>"
  exit 0
fi
for argument in "$@"; do
  if [[ "$argument" == "--target-platform" ]]; then
    echo "unexpected argument '--target-platform'" >&2
    exit 2
  fi
done
exec "]=] "${DEPOS_CLI_OUTPUT_BINARY}" [=[" "$@"
]=])
    file(CHMOD "${DEPOS_TEST_HOST_ONLY_BINARY}" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE)
  endif()

  set(DEPOS_SMOKE_SOURCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/tests/smoke")
  set(DEPOS_SMOKE_BUILD_CONFIG_ARGS)
  set(DEPOS_SMOKE_CTEST_CONFIG_ARGS)
  if (CMAKE_CONFIGURATION_TYPES)
    list(APPEND DEPOS_SMOKE_BUILD_CONFIG_ARGS --config $<CONFIG>)
    list(APPEND DEPOS_SMOKE_CTEST_CONFIG_ARGS -C $<CONFIG>)
  endif()

  set(DEPOS_SMOKE_EXPLICIT_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-explicit")
  add_test(
    NAME depos-cmake-explicit-configure
    COMMAND
      "${CMAKE_COMMAND}"
      --fresh
      -S "${DEPOS_SMOKE_SOURCE_DIR}"
      -B "${DEPOS_SMOKE_EXPLICIT_BINARY_DIR}"
      -DDEPOS_EXECUTABLE=${DEPOS_CLI_OUTPUT_BINARY}
      -DDEPOS_ROOT=${DEPOS_SMOKE_EXPLICIT_BINARY_DIR}/depos-root
      -DDEPOS_SMOKE_STYLE=explicit
  )
  add_test(
    NAME depos-cmake-explicit-build
    COMMAND
      "${CMAKE_COMMAND}"
      --build "${DEPOS_SMOKE_EXPLICIT_BINARY_DIR}"
      ${DEPOS_SMOKE_BUILD_CONFIG_ARGS}
      --parallel
  )
  set_tests_properties(depos-cmake-explicit-build PROPERTIES DEPENDS depos-cmake-explicit-configure)
  add_test(
    NAME depos-cmake-explicit-run
    COMMAND
      "${CMAKE_CTEST_COMMAND}"
      --test-dir "${DEPOS_SMOKE_EXPLICIT_BINARY_DIR}"
      ${DEPOS_SMOKE_CTEST_CONFIG_ARGS}
      --output-on-failure
      --no-tests=error
  )
  set_tests_properties(depos-cmake-explicit-run PROPERTIES DEPENDS depos-cmake-explicit-build)

  set(DEPOS_SMOKE_BOOTSTRAP_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-bootstrap")
  add_test(
    NAME depos-cmake-bootstrap-configure
    COMMAND
      "${CMAKE_COMMAND}"
      --fresh
      -S "${DEPOS_SMOKE_SOURCE_DIR}"
      -B "${DEPOS_SMOKE_BOOTSTRAP_BINARY_DIR}"
      -DDEPOS_SMOKE_STYLE=all
      -DDEPOS_BOOTSTRAP_DIR=${DEPOS_SMOKE_BOOTSTRAP_BINARY_DIR}/.depos
      -DDEPOS_ALLOW_SYSTEM_EXECUTABLE=OFF
      -DDEPOS_CARGO_EXECUTABLE=${DEPOS_TEST_FAKE_CARGO}
      -DDEPOS_BOOTSTRAP_VERSION=${DEPOS_TEST_CLI_VERSION}
  )
  if (NOT WIN32)
    set_tests_properties(
      depos-cmake-bootstrap-configure
      PROPERTIES ENVIRONMENT "DEPOS_TEST_FAKE_CARGO_SOURCE_BINARY=${DEPOS_TEST_HOST_ONLY_BINARY}"
    )
  endif()
  add_test(
    NAME depos-cmake-bootstrap-build
    COMMAND
      "${CMAKE_COMMAND}"
      --build "${DEPOS_SMOKE_BOOTSTRAP_BINARY_DIR}"
      ${DEPOS_SMOKE_BUILD_CONFIG_ARGS}
      --parallel
  )
  set_tests_properties(depos-cmake-bootstrap-build PROPERTIES DEPENDS depos-cmake-bootstrap-configure)
  add_test(
    NAME depos-cmake-bootstrap-run
    COMMAND
      "${CMAKE_CTEST_COMMAND}"
      --test-dir "${DEPOS_SMOKE_BOOTSTRAP_BINARY_DIR}"
      ${DEPOS_SMOKE_CTEST_CONFIG_ARGS}
      --output-on-failure
      --no-tests=error
  )
  set_tests_properties(depos-cmake-bootstrap-run PROPERTIES DEPENDS depos-cmake-bootstrap-build)

  string(TOLOWER "${CMAKE_HOST_SYSTEM_NAME}" DEPOS_TEST_HOST_SYSTEM)
  string(TOLOWER "${CMAKE_HOST_SYSTEM_PROCESSOR}" DEPOS_TEST_HOST_PROCESSOR)
  if (DEPOS_TEST_HOST_PROCESSOR STREQUAL "arm64")
    set(DEPOS_TEST_HOST_PROCESSOR "aarch64")
  elseif (DEPOS_TEST_HOST_PROCESSOR STREQUAL "amd64" OR DEPOS_TEST_HOST_PROCESSOR STREQUAL "x64")
    set(DEPOS_TEST_HOST_PROCESSOR "x86_64")
  endif()
  set(DEPOS_TEST_HOST_RUNTIME "${DEPOS_TEST_HOST_SYSTEM}-${DEPOS_TEST_HOST_PROCESSOR}")
  set(DEPOS_SMOKE_STALE_RUNTIME_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-stale-runtime")
  set(DEPOS_SMOKE_STALE_RUNTIME_BOOTSTRAP_DIR "${DEPOS_SMOKE_STALE_RUNTIME_BINARY_DIR}/.depos")
  set(DEPOS_SMOKE_STALE_RUNTIME_BINARY "${DEPOS_SMOKE_STALE_RUNTIME_BOOTSTRAP_DIR}/.tool/${DEPOS_TEST_HOST_RUNTIME}/bin/depos${CMAKE_EXECUTABLE_SUFFIX}")
  get_filename_component(DEPOS_SMOKE_STALE_RUNTIME_BINARY_PARENT "${DEPOS_SMOKE_STALE_RUNTIME_BINARY}" DIRECTORY)
  file(MAKE_DIRECTORY "${DEPOS_SMOKE_STALE_RUNTIME_BINARY_PARENT}")
  # A runnable non-Depos executable is the dangerous case: checking only the
  # path or exit status would accept it as the dependency authority.
  file(COPY_FILE "${CMAKE_COMMAND}" "${DEPOS_SMOKE_STALE_RUNTIME_BINARY}")
  add_test(
    NAME depos-cmake-stale-local-runtime-is-rebuilt
    COMMAND
      "${CMAKE_COMMAND}"
      --fresh
      -S "${DEPOS_SMOKE_SOURCE_DIR}"
      -B "${DEPOS_SMOKE_STALE_RUNTIME_BINARY_DIR}"
      -DDEPOS_SMOKE_STYLE=all
      -DDEPOS_BOOTSTRAP_DIR=${DEPOS_SMOKE_STALE_RUNTIME_BOOTSTRAP_DIR}
      -DDEPOS_ALLOW_SYSTEM_EXECUTABLE=OFF
      -DDEPOS_CARGO_EXECUTABLE=${DEPOS_TEST_FAKE_CARGO}
      -DDEPOS_BOOTSTRAP_VERSION=${DEPOS_TEST_CLI_VERSION}
  )
  set_tests_properties(
    depos-cmake-stale-local-runtime-is-rebuilt
    PROPERTIES
      ENVIRONMENT "DEPOS_TEST_FAKE_CARGO_SOURCE_BINARY=${DEPOS_CLI_OUTPUT_BINARY}"
      PASS_REGULAR_EXPRESSION "ignoring unusable project-local runtime"
  )

  set(DEPOS_SMOKE_STALE_EXPLICIT_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-stale-explicit")
  set(DEPOS_SMOKE_STALE_EXPLICIT_BINARY "${DEPOS_SMOKE_STALE_EXPLICIT_BINARY_DIR}/depos${CMAKE_EXECUTABLE_SUFFIX}")
  file(MAKE_DIRECTORY "${DEPOS_SMOKE_STALE_EXPLICIT_BINARY_DIR}")
  file(COPY_FILE "${CMAKE_COMMAND}" "${DEPOS_SMOKE_STALE_EXPLICIT_BINARY}")
  add_test(
    NAME depos-cmake-stale-explicit-runtime-is-rejected
    COMMAND
      "${CMAKE_COMMAND}"
      --fresh
      -S "${DEPOS_SMOKE_SOURCE_DIR}"
      -B "${DEPOS_SMOKE_STALE_EXPLICIT_BINARY_DIR}/build"
      -DDEPOS_SMOKE_STYLE=explicit
      -DDEPOS_EXECUTABLE=${DEPOS_SMOKE_STALE_EXPLICIT_BINARY}
      -DDEPOS_ROOT=${DEPOS_SMOKE_STALE_EXPLICIT_BINARY_DIR}/depos-root
  )
  set_tests_properties(
    depos-cmake-stale-explicit-runtime-is-rejected
    PROPERTIES
      WILL_FAIL TRUE
  )

  set(DEPOS_SMOKE_BOOTSTRAP_ROOT_OVERRIDE_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-bootstrap-root-override")
  add_test(
    NAME depos-cmake-bootstrap-root-override-configure
    COMMAND
      "${CMAKE_COMMAND}"
      --fresh
      -S "${DEPOS_SMOKE_SOURCE_DIR}"
      -B "${DEPOS_SMOKE_BOOTSTRAP_ROOT_OVERRIDE_BINARY_DIR}"
      -DDEPOS_SMOKE_STYLE=all
      -DDEPOS_BOOTSTRAP_DIR=${DEPOS_SMOKE_BOOTSTRAP_BINARY_DIR}/.depos
      -DDEPOS_ROOT=${DEPOS_SMOKE_BOOTSTRAP_ROOT_OVERRIDE_BINARY_DIR}/depos-root
      -DDEPOS_ALLOW_SYSTEM_EXECUTABLE=OFF
      -DDEPOS_CARGO_EXECUTABLE=${DEPOS_TEST_FAKE_CARGO}
      -DDEPOS_BOOTSTRAP_VERSION=${DEPOS_TEST_CLI_VERSION}
  )
  set_tests_properties(
    depos-cmake-bootstrap-root-override-configure
    PROPERTIES DEPENDS depos-cmake-bootstrap-run
  )

  if (NOT WIN32)
    set(DEPOS_SMOKE_TARGET_PLATFORM_OLD_CLI_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-target-platform-old-cli")
    add_test(
      NAME depos-cmake-target-platform-requires-compatible-cli
      COMMAND
        "${CMAKE_COMMAND}"
        --fresh
        -S "${DEPOS_SMOKE_SOURCE_DIR}"
        -B "${DEPOS_SMOKE_TARGET_PLATFORM_OLD_CLI_BINARY_DIR}"
        -DDEPOS_SMOKE_STYLE=all
        -DDEPOS_EXECUTABLE=${DEPOS_TEST_HOST_ONLY_BINARY}
        -DDEPOS_ROOT=${DEPOS_SMOKE_TARGET_PLATFORM_OLD_CLI_BINARY_DIR}/depos-root
        -DDEPOS_TARGET_PLATFORM=ios
    )
    set_tests_properties(
      depos-cmake-target-platform-requires-compatible-cli
      PROPERTIES
        WILL_FAIL TRUE
        PASS_REGULAR_EXPRESSION "requires a depos executable with --target-platform support"
    )
  endif()

  set(DEPOS_SMOKE_INVALID_ALL_FILE_BINARY_DIR "${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-invalid-all-file")
  set(DEPOS_SMOKE_INVALID_ALL_FILE "${DEPOS_SMOKE_SOURCE_DIR}/fixtures/local/zlib/release/1.3.2/main.DepoFile")
  add_test(
    NAME depos-cmake-depend-all-file-rejected
    COMMAND
      "${CMAKE_COMMAND}"
      --fresh
      -S "${DEPOS_SMOKE_SOURCE_DIR}"
      -B "${DEPOS_SMOKE_INVALID_ALL_FILE_BINARY_DIR}"
      -DDEPOS_EXECUTABLE=${DEPOS_CLI_OUTPUT_BINARY}
      -DDEPOS_ROOT=${DEPOS_SMOKE_INVALID_ALL_FILE_BINARY_DIR}/depos-root
      -DDEPOS_SMOKE_STYLE=all
      -DDEPOS_DEPOFILES_DIR=${DEPOS_SMOKE_INVALID_ALL_FILE}
      -DDEPOS_ALLOW_SYSTEM_EXECUTABLE=OFF
      -DDEPOS_ALLOW_CARGO_BOOTSTRAP=OFF
  )
  set_tests_properties(
    depos-cmake-depend-all-file-rejected
    PROPERTIES
      WILL_FAIL TRUE
      PASS_REGULAR_EXPRESSION "depos_depend_all expects a depofiles directory path"
  )

  if (NOT CMAKE_CONFIGURATION_TYPES)
    add_test(
      NAME depos-cmake-depofile-edit-reconfigures
      COMMAND
        "${CMAKE_COMMAND}"
        -DSMOKE_SOURCE_DIR=${DEPOS_SMOKE_SOURCE_DIR}
        -DWORK_DIR=${CMAKE_CURRENT_BINARY_DIR}/tests/smoke-depofile-edit
        -DDEPOS_EXECUTABLE=${DEPOS_CLI_OUTPUT_BINARY}
        -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/depofile_edit_reconfigures.cmake"
    )
  endif()
endif()
