#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/config-test
printf '%s\n' '{"cols":250,"fps":120,"transition":"wipe","duration-ms":7000,"spaces":false}' > target/config-test/valid.json
printf '%s\n' '{"cols":"auto"}' > target/config-test/auto.json
printf '%s\n' '[]' > target/config-test/array.json
printf '%s\n' '{"odd":5}' > target/config-test/unknown.json
printf '%s\n' '{"fps":420}' > target/config-test/limit.json
