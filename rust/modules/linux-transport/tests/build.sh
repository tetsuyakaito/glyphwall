#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
ref=$(realpath "${1:?pinned reference}")
hdr=$(realpath "${2:?nlohmann include parent}")
test "$(git -C "$ref" rev-parse HEAD)" = 0f116dcf5f874911bbeea8f7b94891472deda453
git -C "$ref" diff --quiet HEAD -- control/socket.cpp control/options.cpp include/glyphfall
mkdir -p target
cargo build --lib
flags=(-Wl,--wrap=socket,--wrap=connect,--wrap=recv,--wrap=send,--wrap=poll)
c++ -std=c++20 -O0 -I"$ref" -I"$ref/include" -I"$hdr" tests/oracle.cpp "$ref/control/options.cpp" "${flags[@]}" -o target/oracle
cc -c tests/mock.c -o target/mock.o
rustc --edition 2021 tests/probe.rs --extern glyphfall_linux_transport=target/debug/libglyphfall_linux_transport.rlib -C link-arg=target/mock.o -C link-arg="${flags[0]}" -o target/probe
server_flags=-Wl,--wrap=open,--wrap=flock,--wrap=socket,--wrap=lstat,--wrap=unlink,--wrap=bind,--wrap=chmod,--wrap=listen,--wrap=accept4,--wrap=poll,--wrap=recv,--wrap=send
cc -c tests/listener_mock.c -o target/listener_mock.o
c++ -std=c++20 -O0 -I"$ref" -I"$ref/include" -I"$hdr" tests/listener_oracle.cpp "$ref/control/options.cpp" target/listener_mock.o "$server_flags" -o target/listener_oracle
rustc --edition 2021 tests/listener_probe.rs --extern glyphfall_linux_transport=target/debug/libglyphfall_linux_transport.rlib -C link-arg=target/listener_mock.o -C link-arg="$server_flags" -o target/listener_probe
