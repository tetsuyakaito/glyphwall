#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Measure PE metadata from a local file. No staging, network, or execution."""
import argparse
import json
from pathlib import Path
from verify_stage import digest, inspect_imports, pe_header

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("path", type=Path)
if __name__ == "__main__":
    file = p.parse_args().path
    kind = pe_header(file)
    static, delay = inspect_imports(file)
    print(json.dumps({
        "sha256": digest(file), "bytes": file.stat().st_size,
        "pe": {"kind": kind, "imports": sorted(static), "delay_imports": sorted(delay)},
    }, sort_keys=True, indent=2))
