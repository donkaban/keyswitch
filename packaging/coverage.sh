#!/usr/bin/env bash
# Measures test coverage on Linux: every test, the live tests in a private desktop, and the replays CI runs. The report is
# written to the file named by the first argument, and `ks-train coverage-gate` reads it. The second argument names one
# part of the run: CI measures the eight parts on eight runners at once, each with its own report, and the gate joins
# those reports as it joins the reports of the three systems. Without it every step runs here, one after another.
# KS_COVERAGE_DRY_RUN=1 prints the steps of a part without running them.
set -euo pipefail

project_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
usage='usage: coverage.sh <report.json> [all|trainer-1|trainer-2|trainer-3|trainer-4|trainer-rest|models|engine|rest]'
report="$(realpath -m -- "${1:?$usage}")"
part="${2:-all}"
case "$part" in
    all | trainer-1 | trainer-2 | trainer-3 | trainer-4 | trainer-rest | models | engine | rest) ;;
    *)
        printf '%s\n' "$usage" >&2
        exit 2
        ;;
esac
dry_run="${KS_COVERAGE_DRY_RUN:-}"
cd "$project_dir"

# Branch coverage needs a nightly compiler; the program itself is built with stable.
# https://github.com/taiki-e/cargo-llvm-cov#get-coverage-of-external-tests
export RUSTUP_TOOLCHAIN="${KS_COVERAGE_TOOLCHAIN:-nightly-2026-11-05}"
# A small function of a library is otherwise compiled into whatever calls it, and a program that does not call it keeps an
# empty record that llvm-cov may read first: tested code would read as never run.
export RUSTFLAGS="${RUSTFLAGS:-} -Zcross-crate-inline-threshold=never"

# The tests of ks-train in the groups every runner of CI takes one of: `long_1` to `long_4`, and `rest_tests`.
source "$project_dir/packaging/test-parts.sh"

if [[ -z "$dry_run" ]]; then
    source <(cargo llvm-cov show-env --sh --branch)
    cargo llvm-cov clean --workspace
fi

status=0
# A failing step does not stop the others: the report then says what each of them did reach, and the run still fails.
step() {
    printf '\n== %s\n' "$*"
    if [[ -n "$dry_run" ]]; then
        return
    fi
    if ! "$@"; then
        printf 'FAILED: %s\n' "$*"
        status=1
    fi
}

jobs="${KS_COVERAGE_JOBS:-4}"

# The counters of the measure are one table in the memory of a program, and every thread of it that runs a line adds to
# the same place: threads on different cores hand the same lines of cache back and forth. The machines of the image pay
# for that very differently, and only under the measure. Four threads of one program, each doing the work one thread
# does alone, took 6 times as long as it on an AMD EPYC 9V45, 12 times on an EPYC 7763 and 17 to 22 times on an Intel
# Xeon 6975P-C or 6973P-C; without the counters, 1.1 to 1.4 times on each of them. `typing` and `models_kept`, which took
# a runner of the Xeon three times as long as another, run the engine in threads of one program: the test program's own,
# or those of the trainer a test starts with `--jobs 2`. Two programs share no counters. The integration tests therefore
# run apart: one program for each core the run may use, held to that core (a trainer it starts stays there too) and
# running its tests one after another; the tests of all the programs a step names are dealt out to the cores together.
# Held, because the threads of a trainer a test starts would otherwise spread over the cores again: on a Xeon 6975P-C
# the tests of the part trainer-rest took 1744 s as before, 1245 s apart but free to move and 913 s apart and held.
# The tests are dealt out by the time each took the last time: the longest first, each to the core with the least time
# dealt so far. Dealt in turn by name, the three longest tests of `cycle` met on two cores, and the other two stood idle
# for the last quarter of an hour of the part.
cores=()
IFS=, read -ra ranges < <(sed -n 's/^Cpus_allowed_list:[[:space:]]*//p' /proc/self/status)
for range in "${ranges[@]}"; do
    for ((core = ${range%-*}; core <= ${range#*-}; core++)); do
        cores+=("$core")
    done
done
if ((${#cores[@]} == 0)); then
    printf 'packaging/coverage.sh: /proc/self/status names no core this run may use\n' >&2
    exit 1
fi

# The time each integration test took the last time it ran here, a line `<crate folder>\t<program>\t<test>\t<ms>` for each.
# `apart` deals the tests out by it and writes the times of its own run back. CI keeps it for each part in its cache.
times="${KS_COVERAGE_TIMES:-$project_dir/target/coverage-test-times.tsv}"

# `apart <cargo test options>`: the test programs the options select, built, and their tests run apart. Each core runs its
# share of a program as one run of it, so a value the tests of a program share is made once on each core. A test with no
# time yet counts as long as the average test that has one; with no times at all, each core gets as many tests.
apart() {
    local built="$scratch/built.json" listed="$scratch/listed" tests="$scratch/tests" known="$scratch/known"
    local dealt="$scratch/dealt" ran="$scratch/ran" programs=() folder target program name index slot runs=() failed=0
    local -A shares=()
    cargo test --profile coverage --no-run --message-format json-render-diagnostics -j "$jobs" "$@" > "$built" || return 1
    mapfile -t programs < <(jq -r 'select(.reason == "compiler-artifact" and .profile.test and .executable != null)
        | "\(.manifest_path | rtrimstr("Cargo.toml"))\t\(.target.name)\t\(.executable)"' "$built")
    : > "$tests"
    for index in "${!programs[@]}"; do
        IFS=$'\t' read -r folder target program <<< "${programs[index]}"
        if ! (cd "$folder" && "$program" --list --format terse) > "$listed"; then
            printf 'FAILED: the tests of %s could not be listed\n' "$target"
            failed=1
            continue
        fi
        awk -v program="${folder#"$project_dir"/}"$'\t'"$target" -v index_="$index" \
            'sub(/: test$/, "") { print program "\t" $0 "\t" index_ }' "$listed" >> "$tests"
    done
    if [[ -f "$times" ]]; then
        cp -- "$times" "$known"
    else
        : > "$known"
    fi
    # Each test with the time it is expected to take, the longest first, each to the core with the least time so far.
    awk -F'\t' -v OFS='\t' '
        FILENAME == ARGV[1] { if ($4 ~ /^[0-9]+$/) { took[$1 FS $2 FS $3] = $4; sum += $4; count++ } next }
        {
            key = $1 FS $2 FS $3
            expected = (key in took) ? took[key] : (count ? int(sum / count) : 1)
            print expected, $4, $3 }' \
        "$known" "$tests" \
        | sort -t $'\t' -k1,1nr -k2,2n -k3,3 \
        | awk -F'\t' -v OFS='\t' -v cores="${#cores[@]}" '{
            least = 0
            for (slot = 1; slot < cores; slot++) if (load[slot] < load[least]) least = slot
            load[least] += $1
            print least, $2, $3 }' > "$dealt"
    while IFS=$'\t' read -r slot index name; do
        shares[$slot,$index]+=$'\t'"$name"
    done < "$dealt"
    for slot in "${!cores[@]}"; do
        : > "$scratch/core-$slot.plan"
        : > "$scratch/core-$slot.times"
        for index in "${!programs[@]}"; do
            if [[ -n "${shares[$slot,$index]:-}" ]]; then
                printf '%s%s\n' "${programs[index]}" "${shares[$slot,$index]}" >> "$scratch/core-$slot.plan"
            fi
        done
        run_plan "${cores[slot]}" "$scratch/core-$slot.plan" "$scratch/core-$slot.times" &
        runs+=("$!")
    done
    for index in "${!runs[@]}"; do
        wait "${runs[index]}" || failed=1
    done
    # The times of this run replace those of the programs it ran; the times of the other programs stay.
    cat -- "$scratch"/core-*.times > "$ran"
    mkdir -p -- "$(dirname -- "$times")"
    awk -F'\t' 'FILENAME == ARGV[1] { ran[$1 FS $2] = 1; next } FILENAME == ARGV[2] { print; next } !(($1 FS $2) in ran)' \
        "$tests" "$ran" "$known" | sort -t $'\t' -k1,1 -k2,2 -k3,3 > "$times.new"
    mv -- "$times.new" "$times"
    return "$failed"
}

# One core's share, held to that core: each line of the plan is a test program and the tests of it this core runs. The
# time each test took is written to the file the third argument names.
run_plan() {
    local core="$1" plan="$2" took="$3" fields folder target program failed=0 start="${EPOCHREALTIME//[!0-9]/}"
    while IFS=$'\t' read -r -a fields; do
        folder="${fields[0]}"
        target="${fields[1]}"
        program="${fields[2]}"
        printf 'core %s: %s, %d tests\n' "$core" "$target" "$((${#fields[@]} - 3))"
        if ! (cd "$folder" && taskset -c "$core" "$program" --exact --test-threads=1 "${fields[@]:3}") 2>&1 \
            | timed "$core" "${folder#"$project_dir"/}"$'\t'"$target" "$took"; then
            printf 'core %s: FAILED: %s\n' "$core" "$target"
            failed=1
        fi
    done < "$plan"
    printf 'core %s: its tests took %d s\n' "$core" "$(((${EPOCHREALTIME//[!0-9]/} - start) / 1000000))"
    return "$failed"
}

# The lines of one run of a test program, each marked with its core, and the time each test took written to the file the
# third argument names: from the end of the test before it, or for the first test from the start of the run. The digits
# of EPOCHREALTIME are microseconds; the mark between seconds and the rest is the decimal point of the locale.
timed() {
    local core="$1" program="$2" took="$3" line now since="${EPOCHREALTIME//[!0-9]/}"
    local finished='^test ([^ ]+) \.\.\. (ok|FAILED)$'
    while IFS= read -r line; do
        if [[ -z "$line" ]]; then
            continue
        fi
        printf 'core %s: %s\n' "$core" "$line"
        if [[ "$line" =~ $finished ]]; then
            now="${EPOCHREALTIME//[!0-9]/}"
            printf '%s\t%s\t%d\n' "$program" "${BASH_REMATCH[1]}" "$(((now - since) / 1000))" >> "$took"
            since="$now"
        fi
    done
}

# `cargo test` of ks-train: the targets the leading options select (`--lib`, `--bins`, `--doc`) as cargo runs them, and
# the integration tests the names after them, apart. The unit tests keep their threads: `kernel::predict` divides its
# work between as many threads as the program has cores, and its test must have more than one.
test_trainer() {
    local selection=() name
    while [[ "${1:-}" == --* ]]; do
        selection+=("$1")
        shift
    done
    if ((${#selection[@]})); then
        step cargo test --profile coverage -p ks-train --no-fail-fast -j "$jobs" "${selection[@]}"
    fi
    selection=()
    for name in "$@"; do
        selection+=(--test "$name")
    done
    if ((${#selection[@]})); then
        step apart -p ks-train "${selection[@]}"
    fi
}

# Every test of ks-replay: the unit tests and the doc tests as cargo runs them, the integration tests apart.
test_replay() {
    step cargo test --profile coverage -p ks-replay --no-fail-fast -j "$jobs" --lib --bins
    step cargo test --profile coverage -p ks-replay --no-fail-fast -j "$jobs" --doc
    step apart -p ks-replay --test '*'
}

train() {
    "${CARGO_LLVM_COV_TARGET_DIR}/coverage/ks-train" "$@" --tree "$project_dir" > /dev/null
}
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
# The models the repository rebuilds, by the instrumented trainer.
replays() {
    step cargo build --profile coverage -p ks-train --bins -j "$jobs"
    step train boundary --verify
    step train ortho --verify
    step train ortho --inputs
    step train archive
    step train gates
    step train licenses --verify
    for family in boundary-v1 context-v2 ortho-v2 prefix-v1 context-corpus; do
        step train retired "$family" --replay
    done
    step train intent --verify
    step train intent --preseal --output "$scratch/preseal.json"
    step train intent --freeze --output "$scratch/development.json"
    step train intent --evaluate --strict --output "$scratch/strict.json"
}

# The parts take a runner about the same time each. The tests of ks-replay drive the engine through every recorded trace
# and every walk, and take as long as all the other crates together, so they are a part of their own; `rest` is every
# other crate but ks-train, and the live tests.
case "$part" in
    all)
        test_trainer --lib --bins "${trainer_tests[@]}"
        test_trainer --doc
        test_replay
        step cargo test --profile coverage --workspace --exclude ks-train --exclude ks-replay --no-fail-fast -j "$jobs"
        step env KS_E2E_PROFILE=coverage packaging/e2e.sh
        replays
        ;;
    trainer-1) test_trainer "${long_1[@]}" ;;
    trainer-2) test_trainer "${long_2[@]}" ;;
    trainer-3) test_trainer "${long_3[@]}" ;;
    trainer-4) test_trainer "${long_4[@]}" ;;
    trainer-rest)
        test_trainer --lib --bins "${rest_tests[@]}"
        test_trainer --doc
        ;;
    models) replays ;;
    engine) test_replay ;;
    rest)
        step cargo test --profile coverage --workspace --exclude ks-train --exclude ks-replay --no-fail-fast -j "$jobs"
        step env KS_E2E_PROFILE=coverage packaging/e2e.sh
        ;;
esac

if [[ -z "$dry_run" ]]; then
    cargo llvm-cov report --profile coverage --branch --json --output-path "$report"
fi
exit "$status"
