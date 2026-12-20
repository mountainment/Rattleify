#!/usr/bin/env bash
# A temporary probe: asks Rattle itself what it does with real Rust Anything ports.
# Each experiment reports as a note on the run's page, and none fails the job.
set -u
ports="$1"            # a checkout of rust-anything at the pinned commit
work="$RUNNER_TEMP/probe"
mkdir -p "$work" && cd "$work"

cat > MODULE.bazel <<MODULE
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "$RATTLE_HOME/rattle")
bazel_dep(name = "rules_cc", version = "0.2.18")
MODULE
cp "$RATTLE_HOME/rattle/.bazelversion" .bazelversion 2>/dev/null || echo "9.3.1" > .bazelversion
echo "try-import $RATTLE_HOME/rattle/user.bazelrc" > .bazelrc
touch BUILD.bazel

LOAD='load("@rattle//bazel:rules.bzl", "rattle_exports", "rattle_join", "rattle_library", "rattle_test")'
STD='"@rattle//library/std"'

# report NAME STATUS LOG
report() {
    local level=notice
    [ "$2" = ok ] || level=warning
    local text
    text=$(grep -v -E '^(INFO: (Analyzed|Found|Elapsed|Build option|Invocation|Options)|Loading:|Analyzing:|Computing main repo|\[[0-9,]+ / [0-9,]+\]|WARNING: .*MODULE\.bazel\.lock)' "$3" | tail -n "${4:-40}" | cut -c1-280 | sed 's/%/%25/g' | sed ':a;N;$!ba;s/\n/%0A/g')
    echo "::$level title=$1: $2::$text"
}

# try NAME SECONDS COMMAND...
try() {
    local name="$1" seconds="$2"
    shift 2
    local log="$work/$name.log" start=$SECONDS
    if timeout "$seconds" "$@" > "$log" 2>&1; then
        echo "took $((SECONDS - start))s" >> "$log"
        report "$name" ok "$log" 12
    else
        echo "exit $? after $((SECONDS - start))s" >> "$log"
        report "$name" FAILED "$log" 45
    fi
}

copy() { mkdir -p "$2" && cp -r "$ports/$1/." "$2/"; rm -rf "$2/target"; }

checksum=demo/fixtures/c-checksum-rs
replay='
#[cfg(test)]
mod rattle_replay {
    use crate::port;

    fn same(got: f64, want: f64) -> bool {
        (got.is_nan() && want.is_nan()) || got.to_bits() == want.to_bits()
    }

    #[test]
    fn adler32_matches() {
        assert!(port::adler32(Some(&[72u8, 69u8, 76u8, 76u8, 79u8][..])) == 72089973u32);
        assert!(port::adler32(None) == 0u32);
    }

    #[test]
    fn clamp_matches() {
        assert!(port::clamp(100i64 as std::ffi::c_int, 255i64 as std::ffi::c_int, 9223372036854775807i64 as std::ffi::c_int) == 255i64 as std::ffi::c_int);
    }

    #[test]
    fn mean3_matches() {
        assert!(same(port::mean3(f64::NAN, 42.0f64, 1.0f64), f64::NAN));
        assert!(same(port::mean3(1.0f64, 2.0f64, 3.0f64), 2.0f64));
    }
}
'

# p1: the logic alone, from a root that rattleify would write, with a few replayed cases.
copy $checksum p1
printf 'pub mod port;\n%s' "$replay" > p1/src/rattle_port.rs
cat > p1/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", proved = False, deps = [$STD])
rattle_test(name = "port_test", crate = ":port", proved = False)
BUILD
try p1-logic-build 900 bazel build //p1/...
try p1-logic-test 900 bazel test //p1/... --test_output=all

# p2: the whole C port, bindings included, from its own lib.rs.
copy $checksum p2
cat > p2/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "checksum_rs", proved = False, deps = [$STD])
BUILD
try p2-whole-crate 900 bazel build //p2/...

copy $checksum p2b
cat > p2b/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "checksum_rs", proved = False, cc_deps = [], deps = [$STD])
BUILD
try p2b-whole-crate-cc-deps 1200 bazel build //p2b/...

# p3: C calls the Rattle build of the port, through an image and a join.
copy $checksum p3
cat > p3/main.c <<'C'
#include <stdint.h>
#include <stdio.h>

uint32_t adler32(const char *data);
long gcd(long a, long b);

int main(void) {
    uint32_t sum = adler32("HELLO");
    printf("adler32(HELLO) = %u, gcd(12, 18) = %ld\n", sum, gcd(12, 18));
    return sum == 72089973u && gcd(12, 18) == 6 ? 0 : 1;
}
C
cat > p3/BUILD.bazel <<BUILD
$LOAD
load("@rules_cc//cc:cc_binary.bzl", "cc_binary")
rattle_library(name = "checksum_rs", proved = False, cc_deps = [], deps = [$STD])
rattle_exports(name = "exports", crate = ":checksum_rs")
cc_binary(name = "image", srcs = ["main.c"], deps = [":exports"])
rattle_join(name = "app", crate = ":checksum_rs", image = ":image")
BUILD
try p3-join-build 1500 bazel build //p3/...
try p3-join-run 300 bazel run //p3:app

# p5 to p7: logic from other languages, without proofs.
copy demo/fuzzy-rs p5
printf 'pub mod port;\nmod utf16;\n' > p5/src/rattle_port.rs
cat > p5/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", proved = False, deps = [$STD])
BUILD
try p5-typescript-logic 900 bazel build //p5/...

copy demo/real-world/python-colorsys-rs p6
printf 'pub mod port;\nmod pynum;\n' > p6/src/rattle_port.rs
cat > p6/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", proved = False, deps = [$STD])
BUILD
try p6-python-logic 900 bazel build //p6/...

copy demo/real-world/java-jdk-rs p7
printf 'pub mod port;\n' > p7/src/rattle_port.rs
cat > p7/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", proved = False, deps = [$STD])
BUILD
try p7-java-logic 900 bazel build //p7/...

copy demo/real-world/csharp-protobuf-rs p8
printf 'pub mod port;\n' > p8/src/rattle_port.rs
cat > p8/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", proved = False, deps = [$STD])
BUILD
try p8-csharp-logic 900 bazel build //p8/...

# p4: the C port's logic with proofs, alone and then with unproved replay tests.
copy $checksum p4
printf 'pub mod port;\n' > p4/src/rattle_port.rs
cat > p4/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", deps = [$STD])
BUILD
try p4-logic-proved 2400 bazel build //p4/...

copy $checksum p4b
printf 'pub mod port;\n%s' "$replay" > p4b/src/rattle_port.rs
cat > p4b/BUILD.bazel <<BUILD
$LOAD
rattle_library(name = "port", root = "src/rattle_port.rs", unproved_tests = ["rattle_replay"], deps = [$STD])
rattle_test(name = "port_test", crate = ":port", proved = False)
BUILD
try p4b-proved-logic-unproved-tests 2400 bazel test //p4b/... --test_output=errors
exit 0
