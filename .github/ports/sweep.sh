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
row "port | from | logic | build | replay"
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
        row "$name | ? | scan failed: $(head -c 150 "$logs/scan.err") | - | -"
        continue
    fi
    one=$(echo "$report" | jq '.crates[0]')
    if [ "$(echo "$one" | jq '.port != null')" != true ]; then
        row "$name | ? | not seen as a port | - | -"
        continue
    fi
    language=$(echo "$one" | jq -r '.port.language // "?"')
    verdict=$(echo "$one" | jq -r '.verdict')
    outside=$(echo "$one" | jq -r '[.port.outside_crates[].name] | join(", ")')
    cases=$(echo "$one" | jq -r '.port.recording.cases // 0')
    replayed=$(echo "$one" | jq -r '.port.recording.replayed // 0')
    if [ "$verdict" = blocked ]; then
        rules=$(echo "$one" | jq -r '[.findings[] | select(.part != "bindings" and .severity == "blocker") | .rule] | unique | join(" ")')
        row "$name | $language | blocked: $rules | - | -"
        continue
    fi
    if [ -n "$outside" ]; then
        row "$name | $language | names $outside | - | -"
        continue
    fi

    flags=(--force)
    [ "$mode" = unproved ] && flags+=(--unproved)
    if ! "$rattleify" init "$dir" "${flags[@]}" > "$logs/init.log" 2>&1; then
        row "$name | $language | init failed | - | -"
        continue
    fi
    log="$logs/$(echo "$name" | tr '/' '_')"
    start=$SECONDS
    if timeout 1500 bazel build "//$dir/..." > "$log.build" 2>&1; then
        build="ok in $((SECONDS - start))s"
        built=$((built + 1))
    else
        build="FAILED ($?) in $((SECONDS - start))s"
        details+="$name: build"$'\n'"$(why "$log.build")"$'\n'
        row "$name | $language | $verdict | $build | -"
        continue
    fi
    if [ "$replayed" = 0 ]; then
        row "$name | $language | $verdict | $build | no cases ($cases recorded)"
        continue
    fi
    if timeout 900 bazel test "//$dir/..." --test_output=all > "$log.test" 2>&1; then
        replay="ok: $(grep -o -E '[0-9]+ passed, [0-9]+ failed' "$log.test" | tail -n 1), $replayed of $cases cases"
        passed=$((passed + 1))
    else
        replay="FAILED: $(grep -o -E '[0-9]+ passed, [0-9]+ failed' "$log.test" | tail -n 1), $replayed of $cases cases"
        details+="$name: replay"$'\n'"$(grep -E '^(failed|FAILED|error|ERROR)|differs|panicked|line [0-9]+' "$log.test" | head -n 6 | cut -c1-230)"$'\n'
    fi
    row "$name | $language | $verdict | $build | $replay"
done

echo "$table"
echo "$details"
encode() { sed 's/%/%25/g' | sed ':a;N;$!ba;s/\n/%0A/g'; }
echo "::notice title=Real ports, $mode ($((shard + 1)) of $of): $built built, $passed replayed::$(echo "$table" | encode)"
if [ -n "$details" ]; then
    echo "::warning title=Real ports, $mode ($((shard + 1)) of $of): what failed::$(echo "$details" | head -c 12000 | encode)"
fi
