# SPDX-License-Identifier: GPL-3.0-or-later
add_library(gf_picker STATIC BridgeWindows.cpp return_only.cpp)
target_include_directories(gf_picker PUBLIC "${REFERENCE}/gui" "${REFERENCE}/include" "${QT_DEV}"
  "${QT_DEV}/QtCore" "${QT_DEV}/QtConcurrent" "${NLOHMANN_INCLUDE}")
target_include_directories(gf_picker PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/../mock-win")
target_link_libraries(gf_picker PUBLIC "${QT_CORE}" "${QT_CONCURRENT}")
