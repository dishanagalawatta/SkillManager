#!/usr/bin/env bash
# Inner smoke script: runs INSIDE the sway container (see wayland-smoke.sh).
set -u

export XDG_RUNTIME_DIR=/tmp/xdg-runtime
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
export HOME=/tmp/smhome
mkdir -p "$HOME" /tmp/proj1/alpha-skill /tmp/proj1/beta-skill

cargo build -q -p skill-manager --features gui || { echo "BUILD-FAILED"; exit 1; }

printf -- "---\nname: alpha-skill\ndescription: Alpha demo skill (Wayland smoke)\nversion: 1.0.0\ntags: [demo]\n---\n# Alpha\n" > /tmp/proj1/alpha-skill/SKILL.md
printf -- "---\nname: beta-skill\ndescription: Beta demo skill (Wayland smoke)\n---\n# Beta\n" > /tmp/proj1/beta-skill/SKILL.md

# Session bus first (app + portals expect DBUS_SESSION_BUS_ADDRESS).
read -r BUS_ADDR BUS_PID <<EOF
$(dbus-daemon --session --fork --print-address=1 --print-pid=1)
EOF
export DBUS_SESSION_BUS_ADDRESS="$BUS_ADDR"
echo "session bus: $BUS_ADDR (pid $BUS_PID)"

# Start sway headless (empty config), then discover its socket name.
WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 sway --unsupported-gpu -c /dev/null >/tmp/sway.log 2>&1 &
SWAY=$!
for _ in $(seq 1 30); do
  SOCK=$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'wayland-*' -type s | head -n1)
  [ -n "$SOCK" ] && break
  sleep 0.5
done
export WAYLAND_DISPLAY="$(basename "$SOCK")"
export SWAYSOCK="$(find "$XDG_RUNTIME_DIR" -maxdepth 1 -name 'sway-ipc.*.sock' | head -n1)"
export GDK_BACKEND=wayland
echo "sway socket: $WAYLAND_DISPLAY"

# Clipboard protocol check against sway's data-control (container-local).
printf 'wayland-smoke-clipboard' | wl-copy
GOT=$(wl-paste)
if [ "$GOT" = "wayland-smoke-clipboard" ]; then
  echo "CLIPBOARD: wl-copy/wl-paste roundtrip OK"
else
  echo "CLIPBOARD: MISMATCH got='$GOT'"
fi

# Seed store: first launch creates schema, then insert project + skills.
timeout 5 ./target/debug/skill-manager >/tmp/app0.log 2>&1 || true
python3 - <<'PY'
import sqlite3, uuid
p = "/tmp/smhome/.local/share/skill-manager/skill-manager.db"
c = sqlite3.connect(p)
pid = str(uuid.uuid4())
c.execute("insert into projects (id,name,path) values (?,?,?)", (pid, "proj1", "/tmp/proj1"))
c.execute("insert into skills (id,canonical_path,name,description,project_id,version,tags) values (?,?,?,?,?,?,?)",
          (str(uuid.uuid4()), "/tmp/proj1/alpha-skill/SKILL.md", "alpha-skill", "Alpha demo skill (Wayland smoke)", pid, "1.0.0", '["demo"]'))
c.execute("insert into skills (id,canonical_path,name,description,project_id) values (?,?,?,?,?)",
          (str(uuid.uuid4()), "/tmp/proj1/beta-skill/SKILL.md", "beta-skill", "Beta demo skill (Wayland smoke)", pid))
c.commit()
print("seeded:", c.execute("select name from skills order by name").fetchall())
PY

./target/debug/skill-manager >/tmp/app.log 2>&1 &
APP=$!
sleep 6
grim /work/testing/smoke-wayland-1-library.png 2>/tmp/grim.log || cat /tmp/grim.log

# Keyboard-only navigation attempts (virtual-keyboard via wtype). swaymsg
# tree dumps record which node has focus after each batch.
focus_dump() {
  swaymsg -t get_tree 2>/dev/null | python3 -c "
import json,sys
def walk(n):
    if n.get('focused'): print('FOCUSED:', n.get('name'), n.get('app_id'))
    for c in n.get('nodes',[])+n.get('floating_nodes',[]): walk(c)
walk(json.load(sys.stdin))
"
}
echo "focus after launch:"; focus_dump
wtype -k F6; sleep 0.6
echo "focus after F6:"; focus_dump
grim /work/testing/smoke-wayland-2-f6.png 2>/dev/null || true
wtype -k Down; sleep 0.4; wtype -k space; sleep 1
echo "focus after Down+Space:"; focus_dump
grim /work/testing/smoke-wayland-3-down-space.png 2>/dev/null || true
wtype -k Down; sleep 0.4; wtype -k space; sleep 1
echo "focus after Down+Space #2:"; focus_dump
grim /work/testing/smoke-wayland-4-down2.png 2>/dev/null || true

kill $APP 2>/dev/null; wait $APP 2>/dev/null
kill $SWAY 2>/dev/null; wait $SWAY 2>/dev/null

echo "=== app log (warnings only) ==="
grep -i "warning\|error" /tmp/app.log | grep -v "accessibility bus" || echo none
echo "=== sway log (tail) ==="
tail -n 5 /tmp/sway.log || true
ls -la /work/testing/smoke-wayland-*.png
