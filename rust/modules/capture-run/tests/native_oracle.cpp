// SPDX-License-Identifier: GPL-3.0-or-later
#include <glyphfall/app.hpp>
#include <stdexcept>
namespace gf {
int daemon(const Options&, const Path&) { throw std::runtime_error("outside capture probe"); }
int client(const Options&) { throw std::runtime_error("outside capture probe"); }
}
