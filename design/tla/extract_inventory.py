#!/usr/bin/env python3
"""Extract the FigCraft transition inventory for the TLA+ backport (sub-plan 00).

Reads a figcraft-cli-converted JSON (see run-tlc.sh / audit.py flow) and emits:
  inventory/transitions.json  — every interaction action, resolved to
                                source frame → type → destination frame,
                                with originating control name and trigger.
  inventory/summary.md        — human-readable rollup grouped by source frame.

Usage: python3 design/tla/extract_inventory.py <converted.json> [outdir]
Deterministic: sorted output, no timestamps inside transitions.json.
"""
import json
import collections
import hashlib
import os
import sys


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    src_path = sys.argv[1]
    outdir = sys.argv[2] if len(sys.argv) > 2 else os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "inventory")
    os.makedirs(outdir, exist_ok=True)

    with open(src_path, "rb") as fh:
        raw = fh.read()
    sha = hashlib.sha256(raw).hexdigest()
    doc = json.loads(raw)
    nodes = {int(k): v for k, v in doc["nodes"].items()}

    def ancestors(nid):
        cur = nodes.get(nid)
        seen = set()
        while cur is not None and cur.get("id") not in seen:
            seen.add(cur.get("id"))
            yield cur
            parent = cur.get("parent")
            cur = nodes.get(parent) if parent else None

    def frame_of(nid):
        for anc in ancestors(nid):
            if anc.get("type") == "frame":
                return anc
        return None

    edges = []
    for nid, node in sorted(nodes.items()):
        for it in node.get("interactions") or []:
            actions = it.get("actions") or []
            sf = frame_of(nid)
            for a in actions:
                dest = a.get("dest")
                dst_name = None
                if dest is not None and int(dest) in nodes:
                    dst_name = nodes[int(dest)].get("name")
                edges.append({
                    "src_frame": sf.get("name") if sf else None,
                    "src_frame_id": sf.get("id") if sf else None,
                    "type": a.get("type"),
                    "dst_frame": dst_name,
                    "dst_id": int(dest) if dest is not None else None,
                    "control": node.get("name"),
                    "control_id": nid,
                    "trigger": (it.get("trigger") or {}).get("type"),
                })

    edges.sort(key=lambda e: (e["src_frame"] or "", e["type"] or "",
                               e["dst_frame"] or "", e["control"] or ""))
    with open(os.path.join(outdir, "transitions.json"), "w") as fh:
        json.dump({
            "converted_json_sha256": sha,
            "total_actions": len(edges),
            "transitions": edges,
        }, fh, indent=1, sort_keys=True)

    by_type = collections.Counter(e["type"] for e in edges)
    by_src = collections.Counter(e["src_frame"] for e in edges)
    distinct = {(e["src_frame"], e["type"], e["dst_frame"]) for e in edges}
    frames = sorted({e["src_frame"] for e in edges if e["src_frame"]})
    dsts = sorted({e["dst_frame"] for e in edges if e["dst_frame"]})

    lines = [
        "# FigCraft transition inventory (generated — do not hand-edit)",
        "",
        f"Source converted JSON SHA256: `{sha}`",
        f"Total actions: {len(edges)} | distinct frame transitions: {len(distinct)}",
        f"Action types: {dict(by_type)}",
        f"Source frames: {len(frames)} | destination frames: {len(dsts)}",
        "",
        "Regenerate: `figcraft-cli convert design/figcraft/skill-manager-ui.figcraft <out>.json` "
        "then `python3 design/tla/extract_inventory.py <out>.json`.",
        "",
        "## Actions per source frame",
        "",
    ]
    for name, count in sorted(by_src.items(), key=lambda kv: (-kv[1], kv[0] or "")):
        lines.append(f"- {count:3}  {name}")
    lines += ["", "## Distinct transitions (src —type→ dst ×count)", ""]
    trans_count = collections.Counter(
        (e["src_frame"], e["type"], e["dst_frame"]) for e in edges)
    for (s, t, d), c in sorted(trans_count.items(), key=lambda kv: (kv[0][0] or "", kv[0][1] or "", kv[0][2] or "")):
        lines.append(f"- {c:3}  {s} —{t}→ {d}")
    with open(os.path.join(outdir, "summary.md"), "w") as fh:
        fh.write("\n".join(lines) + "\n")

    print(f"transitions: {len(edges)} actions, {len(distinct)} distinct, "
          f"types={dict(by_type)}, sha256={sha[:16]}…")
    return 0


if __name__ == "__main__":
    sys.exit(main())
