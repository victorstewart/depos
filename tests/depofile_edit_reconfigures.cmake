# Copyright 2026 Victor Stewart
# SPDX-License-Identifier: Apache-2.0

# An edited DepoFile must reach Depos on the next ordinary build, without a
# manual reconfigure: the build reruns CMake, which registers the new recipe.
#   cmake -DSMOKE_SOURCE_DIR=... -DWORK_DIR=... -DDEPOS_EXECUTABLE=... -P depofile_edit_reconfigures.cmake

foreach(_required SMOKE_SOURCE_DIR WORK_DIR DEPOS_EXECUTABLE)
  if (NOT DEFINED ${_required} OR "${${_required}}" STREQUAL "")
    message(FATAL_ERROR "${_required} is required")
  endif()
endforeach()

set(_depofiles "${WORK_DIR}/depofiles")
set(_build "${WORK_DIR}/build")
set(_root "${WORK_DIR}/depos-root")
file(REMOVE_RECURSE "${WORK_DIR}")
file(MAKE_DIRECTORY "${WORK_DIR}")
file(COPY "${SMOKE_SOURCE_DIR}/fixtures/local/" DESTINATION "${_depofiles}")

execute_process(
  COMMAND "${CMAKE_COMMAND}" -S "${SMOKE_SOURCE_DIR}" -B "${_build}"
    -DDEPOS_EXECUTABLE=${DEPOS_EXECUTABLE}
    -DDEPOS_ROOT=${_root}
    -DDEPOS_SMOKE_STYLE=files
    -DDEPOS_DEPOFILES_DIR=${_depofiles}
  RESULT_VARIABLE _result
)
if (NOT _result EQUAL 0)
  message(FATAL_ERROR "initial configure failed")
endif()
execute_process(COMMAND "${CMAKE_COMMAND}" --build "${_build}" RESULT_VARIABLE _result)
if (NOT _result EQUAL 0)
  message(FATAL_ERROR "initial build failed")
endif()

# A comment changes the recipe's bytes, and so its build identity, without
# changing what it builds.
set(_edited "${_depofiles}/itoa/release/main/main.DepoFile")
file(APPEND "${_edited}" "# edited after configure\n")
file(SHA256 "${_edited}" _edited_hash)

execute_process(COMMAND "${CMAKE_COMMAND}" --build "${_build}" RESULT_VARIABLE _result)
if (NOT _result EQUAL 0)
  message(FATAL_ERROR "build after the edit failed")
endif()

file(GLOB _registered "${_root}/depofiles/local/itoa/*/main/main.DepoFile")
set(_found FALSE)
foreach(_candidate IN LISTS _registered)
  file(SHA256 "${_candidate}" _candidate_hash)
  if (_candidate_hash STREQUAL _edited_hash)
    set(_found TRUE)
  endif()
endforeach()
if (NOT _found)
  message(FATAL_ERROR "the build kept the old recipe: no registered itoa DepoFile matches the edited one (${_registered})")
endif()
message(STATUS "edited DepoFile registered by the next build")
