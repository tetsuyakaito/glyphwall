#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Generate a separate Qt PerformanceModel TU. Refuse drift from the pinned C++ source."""
import hashlib, pathlib, sys
original, dest = map(pathlib.Path,sys.argv[1:])
if original.resolve() == dest.resolve(): sys.exit("Write to a separate destination.")
data = original.read_bytes()
if hashlib.sha256(data).hexdigest() != "5aa47e1d84a246f87d9609595b0dda3551e31c59956faa5ecc0f5e0f0993a91c":
    sys.exit("PerformanceModel.cpp differs from the pinned source.")
s=data.decode().replace('#include <glyphfall/policy.hpp>', '#include "PerformanceRust.hpp"')
start=s.index('QVariantMap asMap(')
s=s[:start]+s[s.index('} // namespace',start):]
s=s.replace('settings(asMap(gf::policyDefaults()))','settings(gf_performance::fields())')
start=s.index('        auto config = gf::policyDefaults();')
s=s[:start]+'        settings = gf_performance::fields(bytes);\n'+s[s.index('        baseline = bytes;',start):]
s=s.replace('gf::parsePolicy(gf::Json::parse(bytes.toStdString()));','gf_performance::validate(bytes);')
dest.write_text(s)
