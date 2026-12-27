# SPDX-License-Identifier: GPL-3.0-or-later
cmake_minimum_required(VERSION 3.20)
project(GlyphwallPrivateWindowsPicker LANGUAGES C CXX)

if(NOT WIN32 OR NOT MINGW OR NOT CMAKE_SIZEOF_VOID_P EQUAL 8)
  message(FATAL_ERROR "This private hybrid picker requires a Windows 64-bit MinGW target")
endif()

set(GLYPHFALL_REFERENCE "" CACHE PATH "Clean checkout of pinned original Glyphwall")
set(GLYPHFALL_RUST_WIRE_DLL "" CACHE FILEPATH "Private glyphfall_wire.dll from the same recovery checkpoint")
set(GLYPHFALL_RUST_WIRE_IMPLIB "" CACHE FILEPATH "Matching MinGW import archive for that Rust DLL")

if(NOT IS_ABSOLUTE "${GLYPHFALL_REFERENCE}" OR NOT IS_DIRECTORY "${GLYPHFALL_REFERENCE}")
  message(FATAL_ERROR "Select an absolute path to the pinned reference checkout")
endif()
file(REAL_PATH "${GLYPHFALL_REFERENCE}" ref)
file(REAL_PATH "${CMAKE_BINARY_DIR}" build_root)
cmake_path(IS_PREFIX ref "${build_root}" NORMALIZE within_ref)
if(within_ref)
  message(FATAL_ERROR "Build outside the pinned reference checkout")
endif()

find_package(Git REQUIRED)
set(pin 0f116dcf5f874911bbeea8f7b94891472deda453)
execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${ref}" rev-parse HEAD
  OUTPUT_VARIABLE commit OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
execute_process(COMMAND "${GIT_EXECUTABLE}" -C "${ref}" status --porcelain --untracked-files=all
  OUTPUT_VARIABLE changes OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
if(NOT commit STREQUAL pin OR NOT changes STREQUAL "")
  message(FATAL_ERROR "Use the exact clean C++ comparison checkout ${pin}")
endif()
cmake_path(GET GLYPHFALL_RUST_WIRE_DLL FILENAME wire_name)
if(NOT wire_name STREQUAL "glyphfall_wire.dll")
  message(FATAL_ERROR "Expected the actual glyphfall_wire.dll recovery output, not a renamed file")
endif()

include(cmake/WireTarget.cmake)
# The untouched GUI and native lifecycle still use pinned C++/Qt; only pipe
# calls from the Qt Bridge use the explicitly selected Rust wire DLL.
set(GLYPHFALL_BUILD_GUI ON)
set(BUILD_TESTING OFF)
add_subdirectory("${ref}" reference)
gf_replace_windows_pipe_transport(gf_picker
  "${CMAKE_CURRENT_SOURCE_DIR}/../control-wire/cpp/BridgeWindows.cpp"
  "${GLYPHFALL_RUST_WIRE_DLL}" "${GLYPHFALL_RUST_WIRE_IMPLIB}")
add_custom_target(glyphfall-hybrid-picker DEPENDS glyphfall-gui)
message(STATUS "Hybrid picker build only. The original C++ sibling remains a build dependency; do not stage or run this build directory.")
option(GF_NATIVE_PICKER_SMOKE "Build the private native Qt smoke" OFF)
if(GF_NATIVE_PICKER_SMOKE)
  find_package(Qt6 6.5 REQUIRED COMPONENTS Quick QuickControls2 Concurrent Svg)
  add_executable(glyphfall-gui-live-smoke "${CMAKE_BINARY_DIR}/../GuiLiveSmoke.cpp")
  target_compile_features(glyphfall-gui-live-smoke PRIVATE cxx_std_20)
  target_link_libraries(glyphfall-gui-live-smoke PRIVATE gf_picker Qt6::QuickControls2)
  file(GLOB smoke_qml "${ref}/gui/*.qml" "${ref}/gui/icons/*.svg")
  qt_add_resources(glyphfall-gui-live-smoke smoke_ui PREFIX "/" BASE "${ref}/gui" FILES ${smoke_qml})
endif()
