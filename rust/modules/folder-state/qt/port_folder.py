#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Adapt the exact pinned FolderState.cpp without editing its checkout."""
from hashlib import sha256
import pathlib
import sys

source, destination = map(pathlib.Path, sys.argv[1:])
if source.resolve() == destination.resolve() or (destination.exists() and source.samefile(destination)):
    raise SystemExit("Refusing to overwrite original FolderState.cpp")
text = source.read_bytes().replace(b'\r\n', b'\n')
if sha256(text).hexdigest() != "c5ebd79bdc79c3a5517e08fdc973a73592ffc46bba669cb6e036634fa8ffc7d3":
    raise SystemExit("FolderState.cpp does not match the pinned reference")
header = b'#include "FolderState.hpp"\n'
guard = b'            if (!library.folder().isEmpty() || library.count())\n'
decision = b'''            auto recent = load(historyPath);
            if (recent.directory == playing.directory && !playing.selected.isEmpty())
                recent.selected = playing.selected;
            for (const auto& state : {recent, playing, load(playlistPath)}) {
                if (state.directory.isEmpty())
                    continue;
                QFileInfo dir(state.directory);
                if (dir.isAbsolute() && dir.isDir() && dir.isReadable()) {
                    library.openFolder(QUrl::fromLocalFile(state.directory), state.selected);
                    return;
                }
            }
'''
replacement = b'''            const auto recent = load(historyPath);
            const auto saved = load(playlistPath);
            if (const auto state = gfChooseFolderRestore(recent, playing, saved))
                library.openFolder(QUrl::fromLocalFile(state->directory), state->selected);
'''
for old, new in (
    (header, header + b'#include "FolderRestoreRust.hpp"\n'),
    # Preserve lazy row count evaluation when the user already set a folder.
    (guard, b'''            const bool hasFolder = !library.folder().isEmpty();
            if (!gf_folder_restore_can_start(1, hasFolder, hasFolder ? 0 : library.count()))
'''),
    (decision, replacement),
):
    if text.count(old) != 1:
        raise SystemExit("Pinned FolderState.cpp anchor missing or ambiguous")
    text = text.replace(old, new, 1)
destination.write_bytes(text)
