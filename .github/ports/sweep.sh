#!/usr/bin/env bash
# Sets up the logic of each of Rust Anything's example ports with `rattleify init`, and has
# Rattle build it and run the replay of its recording.
#
#   sweep.sh CHECKOUT RATTLEIFY MODE [SHARD OF]
#
# CHECKOUT is a clone of erkamyaman/rust-anything, which this script writes into. MODE is
# `unproved` or `proved`. With SHARD and OF, only every OF-th port is taken, from SHARD on.
# A port that fails doesn't fail the script: each gets a row in the table that is printed.
set -u
checkout="$1"
rattleify="$2"
mode="$3"
shard="${4:-0}"
of="${5:-1}"
logs="${RUNNER_TEMP:-/tmp}/sweep-logs"
mkdir -p "$logs"
cd "$checkout"

cat > MODULE.bazel <<MODULE
bazel_dep(name = "rattle")
local_path_override(module_name = "rattle", path = "$RATTLE_HOME/rattle")
MODULE

# The lines of a log that say what went wrong.
why() {
    grep -E '^(error|ERROR)|^ +--> |FAILED|failed|panicked|Killed|timed out' "$1" \
        | grep -v -E 'Build did NOT complete|^ERROR: Build failed|not all targets' \
        | head -n 6 | cut -c1-230
}

table=""
details=""
row() { table+="$1"$'\n'; }
row "port | from | logic | Rattle build | replay under Rattle | the same replay under rustc"
index=0
built=0
passed=0
for manifest in $(find demo -name Cargo.toml -not -path '*/target/*' | sort); do
    dir=$(dirname "$manifest")
    [ -f "$dir/src/port.rs" ] || [ -f "$dir/src/port/mod.rs" ] || continue
    index=$((index + 1))
    [ $(((index - 1) % of)) -eq "$shard" ] || continue
    name=${dir#demo/}

    report=$("$rattleify" scan "$dir" --json 2> "$logs/scan.err")
    if [ -z "$report" ]; then
        row "$name | ? | scan failed: $(head -c 150 "$logs/scan.err") | - | - | -"
        continue
    fi
    one=$(echo "$report" | jq '.crates[0]')
    if [ "$(echo "$one" | jq '.port != null')" != true ]; then
        row "$name | ? | not seen as a port | - | - | -"
        continue
    fi
    language=$(echo "$one" | jq -r '.port.language // "?"')
    verdict=$(echo "$one" | jq -r '.verdict')
    # The outside crates that the logic names and rattleify has no stand-in for.
    outside=$(echo "$one" | jq -r '[.port.outside_crates[] | select(.stand_in != true) | .name] | join(", ")')
    stood_in=$(echo "$one" | jq -r '[.port.outside_crates[] | select(.stand_in == true) | .name] | join(", ")')
    cases=$(echo "$one" | jq -r '.port.recording.cases // 0')
    replayed=$(echo "$one" | jq -r '.port.recording.replayed // 0')
    edition=$(echo "$one" | jq -r '.edition')
    flags=(--force)
    if [ "$verdict" = blocked ]; then
        rules=$(echo "$one" | jq -r '[.findings[] | select(.part != "bindings" and .severity == "blocker") | .rule] | unique | join(" ")')
        if [ "$rules" = R701 ] && [ "$language" = C ]; then
            # The logic uses a type that the C bindings define, so the crate goes as one.
            # Its bindings have unsafe code, so it is built without proofs in either mode.
            verdict="whole crate, without proofs (R701)"
            flags+=(--whole)
            [ "$mode" = unproved ] || flags+=(--unproved)
            replayed=0
        else
            what=$(echo "$one" | jq -r '[.findings[] | select(.part != "bindings" and .severity == "blocker") | .message] | unique | .[0:3] | join(", ")' | cut -c1-90)
            row "$name | $language | blocked: $rules ($what) | - | - | -"
            continue
        fi
    fi
    if [ -n "$outside" ]; then
        row "$name | $language | names $outside | - | - | -"
        continue
    fi
    [ "$mode" = unproved ] && flags+=(--unproved)
    [ -n "$stood_in" ] && verdict+=", with stand-ins for $stood_in"
    # Each port asks for its own features of a stand-in, so each gets a fresh copy.
    rm -rf rattle_stand_ins
    if ! "$rattleify" init "$dir" "${flags[@]}" > "$logs/init.log" 2>&1; then
        row "$name | $language | init failed | - | - | -"
        continue
    fi
    log="$logs/$(echo "$name" | tr '/' '_')"
    start=$SECONDS
    targets=("//$dir/...")
    [ -d rattle_stand_ins ] && targets+=("//rattle_stand_ins/...")
    if timeout 1500 bazel build "${targets[@]}" > "$log.build" 2>&1; then
        build="ok in $((SECONDS - start))s"
        built=$((built + 1))
    else
        build="FAILED ($?) in $((SECONDS - start))s"
        details+="$name: build"$'\n'"$(why "$log.build")"$'\n'
        row "$name | $language | $verdict | $build | - | -"
        continue
    fi
    if [ "$replayed" = 0 ]; then
        skipped=$(echo "$one" | jq -r '[.port.recording.skipped[]? | "\(.cases) \(.reason)"] | .[0:2] | join("; ")' | cut -c1-200)
        [ "$cases" != 0 ] && details+="$name: none of $cases cases replayed: $skipped"$'\n'
        row "$name | $language | $verdict | $build | none of $cases cases | -"
        continue
    fi
    # The same tests under rustc, to tell a difference of Rattle's from one of the replay's.
    # A stand-in is built by rustc first, with the features that its rule names.
    externs=()
    : > "$log.rustc.build"
    for crate in serde_json serde; do
        [ -d "rattle_stand_ins/$crate" ] || continue
        cfgs=()
        for feature in $(grep -o -E 'crate_features = \[[^]]*\]' "rattle_stand_ins/$crate/BUILD.bazel" | grep -o -E '"[a-z_]+"' | tr -d '"'); do
            cfgs+=(--cfg "feature=\"$feature\"")
        done
        rustc --edition 2024 --crate-type rlib --crate-name "$crate" "${cfgs[@]}" "${externs[@]}" -A warnings \
            "rattle_stand_ins/$crate/src/lib.rs" -o "$logs/lib$crate.rlib" >> "$log.rustc.build" 2>&1
        externs+=(--extern "$crate=$logs/lib$crate.rlib")
    done
    if rustc --edition "$edition" --test "$dir/src/rattle_port.rs" "${externs[@]}" -A warnings -o "$log.rustc" >> "$log.rustc.build" 2>&1; then
        "$log.rustc" > "$log.rustc.out" 2>&1
        under_rustc=$(grep -o -E '[0-9]+ passed; [0-9]+ failed' "$log.rustc.out" | tail -n 1)
    else
        under_rustc="didn't compile"
        details+="$name: rustc"$'\n'"$(grep -E '^error' -A 3 "$log.rustc.build" | head -n 6 | cut -c1-230)"$'\n'
    fi
    if timeout 900 bazel test "//$dir/..." --test_output=all > "$log.test" 2>&1; then
        replay="ok: $(grep -o -E '[0-9]+ passed, [0-9]+ failed' "$log.test" | tail -n 1), $replayed of $cases cases"
        passed=$((passed + 1))
    else
        replay="FAILED: $(grep -o -E '[0-9]+ passed, [0-9]+ failed' "$log.test" | tail -n 1), $replayed of $cases cases"
        details+="$name: replay under Rattle"$'\n'"$(grep -E 'differs|fails where|gives a result where|FAILED +[a-z_]' "$log.test" | sort -u | head -n 8 | cut -c1-200)"$'\n'
        details+="$name: the same under rustc: $(grep -E '^test .* FAILED' "$log.rustc.out" | head -n 8 | cut -c1-80 | tr '\n' ' ')"$'\n'
    fi
    row "$name | $language | $verdict | $build | $replay | $under_rustc"
done

echo "$table"
echo "$details"
encode() { sed 's/%/%25/g' | sed ':a;N;$!ba;s/\n/%0A/g'; }
# A note holds about 4,000 characters, and a step shows ten of each kind.
notes() {
    local level="$1" title="$2" text="$3" part=1 chunk="" line
    while IFS= read -r line; do
        if [ $((${#chunk} + ${#line})) -gt 3300 ]; then
            echo "::$level title=$title, part $part::$(printf '%s' "$chunk" | encode)"
            part=$((part + 1))
            chunk=""
        fi
        chunk+="$line"$'\n'
    done <<< "$text"
    [ -n "$chunk" ] && echo "::$level title=$title, part $part::$(printf '%s' "$chunk" | encode)"
}
notes notice "Real ports, $mode ($((shard + 1)) of $of): $built built, $passed replayed" "$table"
if [ -n "$details" ]; then
    notes warning "Real ports, $mode ($((shard + 1)) of $of): what differed" "$details"
fi
