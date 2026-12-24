// SPDX-License-Identifier: GPL-3.0-or-later
/// Linux JSON control requests, as in the original nlohmann serializer's
/// error_handler_t::replace mode. Do not use this to open local media paths.
pub(crate) fn wire_text(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).into_owned()
}
