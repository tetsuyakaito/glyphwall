// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "FolderState.hpp"

#include <QFileInfo>

#include <cstdint>
#include <exception>
#include <optional>

extern "C" {
using GfFolderAvailability = std::uint8_t (*)(void*, std::uint8_t);
std::uint8_t gf_folder_restore_can_start(std::uint8_t restore, std::uint8_t hasFolder,
                                        std::int32_t count);
std::uint8_t gf_folder_restore_choose(std::uint8_t sameFolder, std::uint8_t hasPlayingSelection,
                                     GfFolderAvailability available, void* context);
}

// QStrings never cross the ABI. Qt retains QString comparison, QJsonDocument,
// QSaveFile, QFileInfo, and QUrl handling, including non-Unicode UTF-16 units.
inline std::optional<FolderState> gfChooseFolderRestore(const FolderState& recent,
                                                      const FolderState& playing,
                                                      const FolderState& saved) {
    struct Context {
        const FolderState* candidates[3];
        std::exception_ptr failure;
    };
    Context context{{&recent, &playing, &saved}, {}};
    auto available = +[](void* opaque, std::uint8_t candidate) noexcept -> std::uint8_t {
        auto& state = *static_cast<Context*>(opaque);
        if (state.failure || candidate < 1 || candidate > 3)
            return 0;
        try {
            const auto& directory = state.candidates[candidate - 1]->directory;
            if (directory.isEmpty())
                return 0;
            const QFileInfo dir(directory);
            return dir.isAbsolute() && dir.isDir() && dir.isReadable();
        } catch (...) {
            // A C++ exception must not unwind through the Rust stack.
            state.failure = std::current_exception();
            return 0;
        }
    };
    const auto decision = gf_folder_restore_choose(recent.directory == playing.directory,
                                                   !playing.selected.isEmpty(), available, &context);
    if (context.failure)
        std::rethrow_exception(context.failure);
    switch (decision) {
    case 1: return recent;
    case 2: return playing;
    case 3: return saved;
    case 4: return FolderState{recent.directory, playing.selected};
    default: return std::nullopt;
    }
}
