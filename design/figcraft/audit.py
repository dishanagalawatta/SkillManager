#!/usr/bin/env python3
"""Geometry, alignment, contrast and interaction audit for the SkillManager prototype.

Usage:
    figcraft-cli convert design/figcraft/skill-manager-ui.figcraft /tmp/opencode/doc.json
    python3 design/figcraft/audit.py /tmp/opencode/doc.json

Every check reports a count and the offending nodes, so a regression is visible
without re-deriving the measurement. Semantics are those documented in
DESIGN-AUDIT.md ("Method"): child boxes are measured against their frame, labels
against the box they sit in, contrast against the nearest painted fill below the
text, interactions against the live page frames.
"""

import itertools
import json
import sys
from collections import defaultdict

# --- contrast (WCAG 2.x relative luminance) ---------------------------------


def _srgb(c):
    c = c / 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def luminance(hex_color):
    h = hex_color.lstrip("#")
    r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
    return 0.2126 * _srgb(r) + 0.7152 * _srgb(g) + 0.0722 * _srgb(b)


def ratio(fg, bg):
    a, b = luminance(fg), luminance(bg)
    hi, lo = max(a, b), min(a, b)
    return (hi + 0.05) / (lo + 0.05)


def solid(node):
    """First visible solid fill colour of a node, or None."""
    for f in node.get("fills") or []:
        if f.get("type") == "solid" and f.get("visible", True):
            if f.get("opacity", 1) == 0:
                continue  # transparent hit area, not paint
            c = f.get("color")
            if isinstance(c, str):
                if len(c) == 9 and c.endswith("00"):
                    continue
                return c[:7]
            if isinstance(c, dict):
                if c.get("a", 1) == 0:
                    continue
                return "#%02X%02X%02X" % tuple(
                    round(c[k] * 255) for k in ("r", "g", "b")
                )
    return None


# --- document model ---------------------------------------------------------

DEST = {"navigate", "openOverlay", "swapOverlay", "scrollTo", "changeTo"}
FULL_PAGE = 500  # anything shorter than this is an overlay frame


class Doc:
    def __init__(self, path):
        raw = json.load(open(path))
        self.nodes = {int(k): v for k, v in raw["nodes"].items()}
        self.pages = [n for n in self.nodes.values() if n["type"] == "page"]
        self.page1 = next(p for p in self.pages if p["id"] == 1)
        self.parent = {}
        for n in self.nodes.values():
            for c in n.get("children") or []:
                self.parent[int(c)] = n["id"]
        self.frames = [
            self.nodes[int(c)]
            for c in self.page1.get("children") or []
            if self.nodes[int(c)]["type"] == "frame"
        ]
        self.labels = [
            self.nodes[int(c)]
            for c in self.page1.get("children") or []
            if self.nodes[int(c)]["type"] == "text"
        ]
        self.frame_ids = {f["id"] for f in self.frames}

    def abs_box(self, n, upto=None):
        """Box in frame coordinates, summing ancestor translations."""
        t = n.get("transform") or [1, 0, 0, 1, 0, 0]
        x, y, w, h = t[4], t[5], n["width"], n["height"]
        cur = n["id"]
        while cur in self.parent:
            par = self.parent[cur]
            if par == upto:
                break
            pt = self.nodes[par].get("transform") or [1, 0, 0, 1, 0, 0]
            x += pt[4]
            y += pt[5]
            cur = par
        return x, y, w, h

    def box(self, n):
        t = n.get("transform") or [1, 0, 0, 1, 0, 0]
        return t[4], t[5], n["width"], n["height"]

    def kids(self, n):
        return [self.nodes[int(c)] for c in n.get("children") or []]

    def actions(self, n):
        return [
            (a.get("type"), a.get("dest"))
            for it in (n.get("interactions") or [])
            for a in (it.get("actions") or [])
        ]

    def frame_of(self, nid):
        cur = nid
        while cur in self.parent:
            cur = self.parent[cur]
            if cur in self.frame_ids:
                return cur
        return None

    def descendants(self, n):
        out = []
        for c in self.kids(n):
            out.append(c)
            out.extend(self.descendants(c))
        return out


def overlaps(a, b, pad=2):
    ax, ay, aw, ah = a
    bx, by, bw, bh = b
    return (min(ax + aw, bx + bw) - max(ax, bx) > pad
            and min(ay + ah, by + bh) - max(ay, by) > pad)


def contains(outer, inner, pad=1):
    ax, ay, aw, ah = outer
    bx, by, bw, bh = inner
    return (bx >= ax - pad and by >= ay - pad
            and bx + bw <= ax + aw + pad and by + bh <= ay + ah + pad)


# --- checks -----------------------------------------------------------------


def check_containment(doc):
    """Every direct child must sit inside the frame that owns it."""
    bad = []
    for f in doc.frames:
        fb = (0, 0, f["width"], f["height"])  # children are frame-relative
        for k in doc.kids(f):
            if not contains(fb, doc.box(k), pad=1):
                bad.append((f["id"], f["name"], k["id"], k.get("name")))
    return bad


def check_text_overlaps(doc):
    """Two text layers whose boxes overlap paint over each other."""
    bad = []
    for f in doc.frames:
        texts = [k for k in doc.descendants(f) if k["type"] == "text"]
        for a, b in itertools.combinations(texts, 2):
            # 4 px floor: a line box carries leading/descender space the glyphs
            # do not use (the status title/caption pair shares 3 px of boxes)
            if overlaps(doc.abs_box(a), doc.abs_box(b), pad=4):
                bad.append((f["id"], a["id"], b["id"]))
    return bad


def check_duplicates(doc):
    """Identical layers stacked on the same spot (a copy-paste slip)."""
    bad = []
    for f in doc.frames:
        seen = defaultdict(list)
        for k in doc.kids(f):
            key = (k["type"], k.get("characters") or "",
                   tuple(round(v, 1) for v in doc.abs_box(k, f["id"])))
            seen[key].append(k["id"])
        for key, ids in seen.items():
            if len(ids) > 1:
                bad.append((f["id"], ids))
    return bad


def check_alignment(doc):
    """A text label must sit on the vertical centre line of the box holding it.

    Horizontal position is padding-driven (labels are left-aligned inside their
    container by the design system), so only the vertical offset is a rule.
    """
    pairs, worst, beyond = 0, 0.0, []
    for f in doc.frames:
        nodes = doc.kids(f)
        controls = [
            k for k in nodes
            if k["type"] == "rectangle" and (k.get("interactions") or [])
            and k["height"] <= 48 and k["width"] <= 320
        ]
        for t in nodes:
            if t["type"] != "text" or not (t.get("characters") or "").strip():
                continue
            tb = doc.abs_box(t, f["id"])
            cy = tb[1] + tb[3] / 2
            hosts = [k for k in controls if contains(doc.abs_box(k, f["id"]), tb)]
            if len(hosts) != 1:
                continue
            hb = doc.abs_box(hosts[0], f["id"])
            dy = abs(cy - (hb[1] + hb[3] / 2))
            pairs += 1
            worst = max(worst, dy)
            if dy > 1:
                beyond.append((f["id"], t["id"], t.get("name"), round(dy, 1)))
    return pairs, worst, beyond


def check_painted_behind(doc):
    """Text painted before a filled sibling that covers it is invisible."""
    bad = []
    for f in doc.frames:
        nodes = doc.descendants(f)
        order = {n["id"]: i for i, n in enumerate(nodes)}
        for t in nodes:
            if t["type"] != "text" or not (t.get("characters") or "").strip():
                continue
            tb = doc.abs_box(t, f["id"])
            for k in nodes:
                if order[k["id"]] <= order[t["id"]]:
                    continue  # paint order = children-array order: later is on top
                if k["type"] not in ("rectangle", "ellipse", "frame"):
                    continue
                if solid(k) and contains(doc.abs_box(k, f["id"]), tb):
                    bad.append((f["id"], t["id"], k["id"]))
                    break
    return bad


def check_contrast(doc):
    """Text ink vs the nearest painted fill underneath it (WCAG AA 4.5:1)."""
    findings = []
    for f in doc.frames:
        nodes = doc.descendants(f)
        order = {n["id"]: i for i, n in enumerate(nodes)}
        for t in nodes:
            if t["type"] != "text" or not (t.get("characters") or "").strip():
                continue
            ink = solid(t)
            if not ink:
                continue
            # sample the background at the text's centre: the topmost filled
            # shape painted before it that covers that point
            tx, ty, tw, th = doc.box(t)
            px, py = tx + tw / 2, ty + th / 2
            bg = None
            for k in nodes:
                if order[k["id"]] >= order[t["id"]]:
                    continue
                if k["type"] not in ("rectangle", "ellipse", "frame"):
                    continue
                kx, ky, kw, kh = doc.box(k)
                if kx <= px <= kx + kw and ky <= py <= ky + kh:
                    c = solid(k)
                    if c:
                        bg = c
            if not bg:
                continue
            r = ratio(ink, bg)
            if r < 4.5:
                findings.append(
                    (f["id"], t["id"], (t.get("characters") or "").strip()[:22],
                     round(r, 2), t.get("fontSize"), ink, bg)
                )
    return findings


def check_targets(doc):
    """Interactive controls smaller than 24 x 24."""
    bad = []
    for n in doc.nodes.values():
        if not (n.get("interactions") or []):
            continue
        x, y, w, h = doc.box(n)
        if not (w < 24 and h < 24):
            continue
        # a glyph painted inside a larger interactive control is part of that
        # control's target, not a target of its own
        fid = doc.frame_of(n["id"])
        if fid is None:
            continue
        nb = doc.abs_box(n, fid)
        covered = False
        for other in doc.nodes.values():
            if other["id"] == n["id"] or not (other.get("interactions") or []):
                continue
            if doc.frame_of(other["id"]) != fid:
                continue
            ob = doc.abs_box(other, fid)
            if ob[2] * ob[3] > w * h and contains(ob, nb, pad=0):
                covered = True
                break
        if not covered:
            bad.append((n.get("name"), w, h))
    return bad


def check_controls(doc):
    dead, wrong, mismatch = [], [], []
    for n in doc.nodes.values():
        for it in n.get("interactions") or []:
            for a in it.get("actions") or []:
                t, dest = a.get("type"), a.get("dest")
                if t in DEST and (dest is None or int(dest) not in doc.frame_ids):
                    dead.append((n["id"], n.get("name"), t, dest))
                if t in ("navigate", "openOverlay") and dest is not None and int(dest) in doc.frame_ids:
                    target = doc.nodes[int(dest)]
                    if (t == "navigate" and target["height"] < FULL_PAGE) or (
                            t == "openOverlay" and target["height"] >= FULL_PAGE):
                        wrong.append((n["id"], n.get("name"), t, dest))
    # a centred label inside a control must perform the same action set
    for a in doc.nodes.values():
        if not (a.get("interactions") or []) or a["type"] not in ("rectangle", "frame"):
            continue
        ab = doc.box(a)
        fa = doc.frame_of(a["id"])
        for b in doc.nodes.values():
            if b["id"] == a["id"] or b["type"] != "text" or not (b.get("interactions") or []):
                continue
            if doc.frame_of(b["id"]) != fa:
                continue
            bb = doc.box(b)
            if abs((bb[0] + bb[2] / 2) - (ab[0] + ab[2] / 2)) > 24:
                continue  # inline sub-action (e.g. a toast's Undo), not the label
            if contains(ab, bb) and doc.actions(a) != doc.actions(b):
                mismatch.append((fa, a["id"], b["id"]))
    return dead, wrong, mismatch


def check_canvas(doc):
    bad = []
    for a, b in itertools.combinations(doc.frames, 2):
        if overlaps(doc.box(a), doc.box(b), pad=2):
            bad.append((a["id"], b["id"]))
    for l in doc.labels:
        for f in doc.frames:
            if overlaps(doc.box(l), doc.box(f), pad=2):
                bad.append((l["id"], f["id"]))
    for a, b in itertools.combinations(doc.labels, 2):
        if overlaps(doc.box(a), doc.box(b), pad=2):
            bad.append((a["id"], b["id"]))
    return bad


def check_labels(doc):
    """Every label text sits above a frame with one 6x24 bar 16 px to its left.

    Convention: label at (frame.x + 16, frame.y - 36); bar at
    (label.x - 16, label.y + 2). Flags orphan labels, orphan/stray bars and
    labels standing over the wrong frame.
    """
    bars = [
        k for k in doc.kids(doc.page1)
        if k["type"] == "rectangle" and "label bar" in (k.get("name") or "")
        and k.get("visible", True)
    ]
    labels = [l for l in doc.labels if l.get("visible", True)]
    bad = []
    for l in labels:
        lx, ly, _, _ = doc.box(l)
        host = [
            f for f in doc.frames
            if abs(doc.box(f)[0] - (lx - 16)) < 1
            and abs(doc.box(f)[1] - (ly + 36)) < 1
        ]
        if len(host) != 1:
            bad.append(("label", l["id"], "frames below", [f["id"] for f in host]))
        matching = [
            b for b in bars
            if abs(doc.box(b)[0] - (lx - 16)) < 1
            and abs(doc.box(b)[1] - (ly + 2)) < 1
        ]
        if len(matching) != 1:
            bad.append(("label", l["id"], "bars", [b["id"] for b in matching]))
    for b in bars:
        bx, by, _, _ = doc.box(b)
        matching = [
            l for l in labels
            if abs(doc.box(l)[0] - (bx + 16)) < 1
            and abs(doc.box(l)[1] - (by - 2)) < 1
        ]
        if len(matching) != 1:
            bad.append(("bar", b["id"], "labels", [l["id"] for l in matching]))
    return len(labels), len(bars), bad


def check_reachability(doc):
    inbound = defaultdict(set)
    for n in doc.nodes.values():
        for it in n.get("interactions") or []:
            for a in it.get("actions") or []:
                if a.get("dest"):
                    inbound[int(a["dest"])].add(n["id"])
    return [f["name"] for f in doc.frames if f["id"] != 3 and f["id"] not in inbound]


def main():
    doc = Doc(sys.argv[1] if len(sys.argv) > 1 else "/tmp/opencode/doc.json")
    screens = sum(1 for f in doc.frames if f["height"] >= FULL_PAGE)
    print(f"pages {len(doc.pages)} | page1 frames {len(doc.frames)} "
          f"({screens} screens + {len(doc.frames) - screens} overlays) | labels {len(doc.labels)}")

    nlabels, bars, label_bad = check_labels(doc)
    print(f"labels {nlabels} | label bars {bars} | label/bar/frame mismatches {len(label_bad)}")
    for row in label_bad[:6]:
        print("   ", row)

    outside = check_containment(doc)
    print(f"outside frame {len(outside)}")
    texts = check_text_overlaps(doc)
    print(f"text overlaps {len(texts)}")
    dups = check_duplicates(doc)
    print(f"duplicates {len(dups)}")
    painted = check_painted_behind(doc)
    print(f"painted behind {len(painted)}")

    pairs, worst, beyond = check_alignment(doc)
    print(f"alignment pairs {pairs} | max|d| {worst:.1f} | beyond 1px {len(beyond)}")
    for row in beyond[:6]:
        print("   ", row)

    contrast = check_contrast(doc)
    print(f"low contrast {len(contrast)}")
    for row in contrast:
        print("   ", row)

    small = check_targets(doc)
    print(f"small targets {len(small)}")
    for row in small[:10]:
        print("   ", row)

    dead, wrong, mismatch = check_controls(doc)
    print(f"dead dests {len(dead)} | wrong affordance {len(wrong)} | label mismatches {len(mismatch)}")
    for row in (dead + wrong + mismatch)[:6]:
        print("   ", row)

    canvas = check_canvas(doc)
    print(f"canvas overlaps {len(canvas)}")

    unreachable = check_reachability(doc)
    print(f"unreachable {len(unreachable)} {unreachable}")

    interactions = sum(len(n.get("interactions") or []) for n in doc.nodes.values())
    actions = sum(len(it.get("actions") or [])
                  for n in doc.nodes.values() for it in n.get("interactions") or [])
    print(f"interactions {interactions} | actions {actions}")


if __name__ == "__main__":
    main()
