#!/usr/bin/env bash
# TLC runner for the SkillManager TLA+ backport (sub-plan 02).
# Pinned toolchain: tla2tools.jar v1.7.4 (SHA256 verified) on JRE >= 17.
# Execution: host java if present, else docker eclipse-temurin:21-jre.
# Never installs anything on the host.
#
# Usage:
#   bash design/tla/run-tlc.sh invariants   # MCInvariants.cfg (safety)
#   bash design/tla/run-tlc.sh live         # MCLive.cfg (fairness liveness)
#   bash design/tla/run-tlc.sh reach        # per-frame reachability probes
#   bash design/tla/run-tlc.sh all          # invariants + live + reach
# Env: TLA_JAR (path, default design/tla/tools/tla2tools.jar),
#      TLC_WORKERS (default 4), TLC_IMAGE (default eclipse-temurin:21-jre)
set -uo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
JAR="${TLA_JAR:-$DIR/tools/tla2tools.jar}"
PIN_SHA256="936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88"
PIN_URL="https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar"
IMAGE="${TLC_IMAGE:-eclipse-temurin:21-jre}"
WORKERS="${TLC_WORKERS:-8}"
mkdir -p "$DIR/tools" "$DIR/evidence"

die() { echo "run-tlc: $*" >&2; exit 2; }

ensure_jar() {
    if [ ! -f "$JAR" ]; then
        echo "run-tlc: fetching pinned tla2tools.jar v1.7.4 ..."
        curl -fsSL --max-time 180 -o "$JAR.tmp" "$PIN_URL" \
            || die "download failed (set TLA_JAR to an existing jar)"
        mv "$JAR.tmp" "$JAR"
    fi
    if command -v sha256sum >/dev/null 2>&1; then
        local got
        got="$(sha256sum "$JAR" | awk '{print $1}')"
        [ "$got" = "$PIN_SHA256" ] \
            || die "jar SHA256 mismatch: got $got (expected $PIN_SHA256)"
    fi
}

# Echo the command prefix that runs `java -jar <jar> ...` in DIR.
# Docker mode: DIR is mounted at /work, so pass cfg paths as /work/<rel>.
java_prefix() {
    if command -v java >/dev/null 2>&1; then
        echo "java -jar $JAR"
    elif command -v docker >/dev/null 2>&1; then
        echo "docker run --rm -v $DIR:/work -v $JAR:/tla2tools.jar:ro -w /work $IMAGE java -jar /tla2tools.jar"
    else
        die "no java and no docker found"
    fi
}

cfg_path() { # $1 = path relative to DIR -> path valid for the chosen runner
    if command -v java >/dev/null 2>&1; then
        echo "$DIR/$1"
    elif command -v docker >/dev/null 2>&1; then
        echo "/work/$1"
    else
        die "no java and no docker found"
    fi
}

run_cfg() { # $1=cfg-file $2=log-name $3=expect(ok|violated) $4=module
    local cfg="$1" name="$2" expect="${3:-ok}" module="${4:-SkillManagerUI}"
    local log="$DIR/evidence/$name.log"
    echo "run-tlc: $name (cfg=$cfg) ..."
    # shellcheck disable=SC2046
    $(java_prefix) -config "$(cfg_path "$cfg")" -workers "$WORKERS" "$module" \
        >"$log" 2>&1
    local code=$?
    local summary
    summary="$(grep -E '^(Model checking completed|Error|Invariant .* is violated|Deadlock reached)' "$log" | head -3 | tr '\n' ' ')"
    local states
    states="$(grep -E 'state graph|states generated|distinct states' "$log" | tail -2 | tr '\n' ' ')"
    if [ "$expect" = violated ]; then
        if grep -q "is violated" "$log"; then
            echo "run-tlc: $name REACHED (witness trace in $log)"
            return 0
        fi
        echo "run-tlc: $name UNREACHED/no-violation (see $log)" >&2
        tail -5 "$log" >&2
        return 1
    fi
    if [ $code -eq 0 ] && grep -q "Model checking completed" "$log"; then
        echo "run-tlc: $name OK ($summary $states)"
        return 0
    fi
    echo "run-tlc: $name FAILED exit=$code ($summary)" >&2
    tail -30 "$log" >&2
    return 1
}

reach_probes() {
    local fail=0
    local work="$DIR/.reach-work"
    mkdir -p "$work"
    # Frame list mirrors ModelledFrames in SkillManagerUI.tla.
    local frames=(
        "Library - Main Window" "Library - Empty" "Library - No match"
        "Library - Search" "Library - Starred only" "Library - Compact rows"
        "Library - Detail - No preview"
        "QuickCopy" "QuickCopy - Symlink mode" "QuickCopy - Clipboard history"
        "Settings" "Settings - Watching off" "Settings - Portal unavailable"
        "Settings - Skill source added"
        "Skill Packages - Updates" "Updates - Update available"
        "Updates - Check failed" "Updates - Pull failed"
        "Updates - Download failed" "Updates - Catalog (all)"
        "Snap to Project" "Snap - No capture yet" "Snap - copy failed"
        "Dialog - Bring to project" "Dialog - Edit Command"
        "Dialog - Edit Package" "Dialog - Remove project confirmation"
        "File Chooser - Choose project folder"
        "File Chooser - Choose skill source folder"
        "File Chooser - Export diagnostics report" "File Chooser - Search"
    )
    local i=0
    for frame in "${frames[@]}"; do
        i=$((i+1))
        printf -- '---- MODULE ReachProbe%s ----\nEXTENDS SkillManagerUI\nNotYet == CurrentFrame /= "%s"\n====\n' \
            "$i" "$frame" > "$DIR/ReachProbe$i.tla"
        printf 'SPECIFICATION Spec\nINVARIANT NotYet\n' > "$work/reach$i.cfg"
        local log="$DIR/evidence/reach-$(printf '%02d' "$i").log"
        echo "run-tlc: reach $i/31 $frame ..."
        # shellcheck disable=SC2046
        $(java_prefix) -config "$(cfg_path ".reach-work/reach$i.cfg")" -workers "$WORKERS" "ReachProbe$i" \
            >"$log" 2>&1
        if grep -q "Invariant NotYet is violated" "$log"; then
            echo "run-tlc:   REACHED"
        else
            echo "run-tlc:   UNREACHED (see $log)" >&2
            fail=1
        fi
        rm -f "$DIR/ReachProbe$i.tla"
    done
    rm -f "$DIR/MC.out"
    return $fail
}

ensure_jar
cmd="${1:-all}"
rc=0
case "$cmd" in
    invariants)
        run_cfg MCInvariants.cfg MCInvariants ok || rc=1
        run_cfg MCBoundLib.cfg MCBoundLib ok || rc=1
        run_cfg MCBoundQc.cfg MCBoundQc ok || rc=1
        run_cfg MCBoundSet.cfg MCBoundSet ok || rc=1
        run_cfg MCBoundUpd.cfg MCBoundUpd ok || rc=1
        ;;
    live)       run_cfg MCLive.cfg MCLive ok ToastLifecycle || rc=1 ;;
    reach)      reach_probes || rc=1 ;;
    all)
        run_cfg MCInvariants.cfg MCInvariants ok || rc=1
        run_cfg MCLive.cfg MCLive ok || rc=1
        reach_probes || rc=1
        ;;
    *) echo "usage: run-tlc.sh [invariants|live|reach|all]" >&2; exit 2 ;;
esac
rm -f "$DIR/MC.out"
exit $rc
