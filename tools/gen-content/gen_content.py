#!/usr/bin/env python3
"""Generate content/ (modules.toml, samples.toml, lessons/*.toml) from the
captured tutorials catalog JSON.

Safe to re-run: a lesson file is only (re)written when it does not exist yet
or still has `status = "stub"`, so lessons that have been written up by hand
(`draft` or `verified`) are never overwritten. modules.toml and samples.toml
are rewritten in full, but existing sha256/size_bytes values are kept.

Usage:
    python3 tools/gen-content/gen_content.py [catalog.json] [--content DIR]
"""

import argparse
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
DEFAULT_JSON = HERE / "tutorials-2026-12-15.json"

MODULE_DESCRIPTIONS = {
    "quickstart": "Five short lessons that take you from installing QUICKSURFACE to your first finished CAD model, using the examples built into the program.",
    "basics": "The core workflow: importing scans, navigating, selecting mesh regions and fitting your first primitives and surfaces.",
    "alignment": "Put a scan into a sensible coordinate system with interactive, primitive-based and N-point alignment.",
    "mesh-editing": "Clean up, repair, decimate and edit scan meshes before you model on them.",
    "sketch-2d": "Cross sections, constraints and 2D sketch tools that drive extrudes and revolves.",
    "cad-features": "Extrude, revolve, fillet, pattern, mirror and the other features that build a solid CAD model.",
    "surfacing": "Primitive and analytic surfaces, trimming and stitching surfaces into a closed model.",
    "freeform": "Free form surfaces with control cages, snapping and thickening for organic shapes.",
    "tools-analysis-export": "Organise and inspect your model, check deviation against the scan and export to other CAD packages.",
    "ai-troubleshooting": "Set up QUICKSURFACE AI and fix the most common problems with the solver, brush selection and autosurfacing.",
    "tips": "Short tips and tricks that save time on everyday modelling tasks.",
    "workshops": "Recorded live workshops that work through real parts from start to end.",
    "academy": "Full scan-to-CAD projects, from 10 minutes to almost two hours, that combine everything from the earlier modules.",
}

PATHS = [
    {
        "id": "beginner",
        "title": "Beginner path",
        "description": "Start here: the quickstart, the basics and alignment, then your first complete project.",
        "modules": ["quickstart", "basics", "alignment"],
        "lessons": ["project-mechanical-part"],
    },
    {
        "id": "full",
        "title": "Full course",
        "description": "Every module in order, from the quickstart to the Academy projects.",
        "modules": None,  # filled with every module
        "lessons": [],
    },
    {
        "id": "workshops",
        "title": "Workshop track",
        "description": "Project-based lessons only: the recorded workshops and the Academy projects.",
        "modules": ["workshops", "academy"],
        "lessons": [],
    },
]

DIFFICULTY = {
    "quickstart": "beginner",
    "basics": "beginner",
    "alignment": "beginner",
    "tips": "intermediate",
    "workshops": "advanced",
    "academy": "advanced",
}


def q(value):
    """A TOML basic string. JSON string escapes are a subset of TOML's."""
    return json.dumps(value, ensure_ascii=False)


def qlist(values):
    return "[" + ", ".join(q(v) for v in values) + "]"


def read_existing_samples(path):
    """Keep sha256/size_bytes that a downloader may have filled in."""
    kept = {}
    if not path.exists():
        return kept
    current = None
    for line in path.read_text(encoding="utf-8").splitlines():
        m = re.match(r'\s*id\s*=\s*"(.*)"', line)
        if m:
            current = kept.setdefault(m.group(1), {})
            continue
        m = re.match(r'\s*(sha256|size_bytes)\s*=\s*(.*)$', line)
        if m and current is not None:
            current[m.group(1)] = m.group(2).strip()
    return kept


def lesson_status(path):
    if not path.exists():
        return None
    m = re.search(r'^status\s*=\s*"(\w+)"', path.read_text(encoding="utf-8"), re.M)
    return m.group(1) if m else None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("catalog", nargs="?", default=str(DEFAULT_JSON))
    ap.add_argument("--content", default=str(REPO / "content"))
    args = ap.parse_args()

    data = json.loads(Path(args.catalog).read_text(encoding="utf-8"))
    content = Path(args.content)
    (content / "lessons").mkdir(parents=True, exist_ok=True)

    modules = data["modules"]
    module_ids = [m["id"] for m in modules]
    lessons = sorted(data["lessons"], key=lambda l: l["order"])

    # modules.toml
    out = [
        "# Course modules and learning paths.",
        f"# Generated from the catalog captured on {data['captured']} by tools/gen-content/gen_content.py.",
        "",
    ]
    for i, m in enumerate(modules, start=1):
        out += [
            "[[module]]",
            f"id = {q(m['id'])}",
            f"title = {q(m['title'])}",
            f"order = {i}",
            f"description = {q(MODULE_DESCRIPTIONS.get(m['id'], ''))}",
            "",
        ]
    for p in PATHS:
        mods = p["modules"] if p["modules"] is not None else module_ids
        out += [
            "[[path]]",
            f"id = {q(p['id'])}",
            f"title = {q(p['title'])}",
            f"description = {q(p['description'])}",
            f"modules = {qlist(mods)}",
            f"lessons = {qlist(p['lessons'])}",
            "",
        ]
    (content / "modules.toml").write_text("\n".join(out), encoding="utf-8")

    # samples.toml
    samples_path = content / "samples.toml"
    kept = read_existing_samples(samples_path)
    out = [
        "# Sample files used by the lessons. URLs are tried in order.",
        "# sha256 and size_bytes are filled in by the first verified download.",
        "# Files are downloaded from the official hosts at run time and never bundled.",
        "",
    ]
    for s in data["samples"]:
        k = kept.get(s["id"], {})
        out += [
            "[[sample]]",
            f"id = {q(s['id'])}",
            f"urls = {qlist(s['urls'])}",
            f"sha256 = {k.get('sha256', q(''))}",
            f"size_bytes = {k.get('size_bytes', '0')}",
            "",
        ]
    samples_path.write_text("\n".join(out), encoding="utf-8")

    # lessons/<slug>.toml
    # Tutorials already merged into a combined lesson (listed in its
    # `replaces`) get no stub of their own.
    import tomllib

    merged = set()
    for f in (content / "lessons").glob("*.toml"):
        merged.update(tomllib.loads(f.read_text(encoding="utf-8")).get("replaces", []))
    previous_in_module = {}
    written = skipped = 0
    for l in lessons:
        slug = l["slug"]
        if slug in merged:
            skipped += 1
            continue
        prev = previous_in_module.get(l["module"])
        previous_in_module[l["module"]] = slug
        path = content / "lessons" / f"{slug}.toml"
        status = lesson_status(path)
        if status not in (None, "stub"):
            skipped += 1
            continue
        out = [
            "# Stub generated by tools/gen-content/gen_content.py.",
            "# Write the steps and quiz, then set status = \"draft\".",
            f"slug = {q(slug)}",
            f"title = {q(l['title'])}",
            f"module = {q(l['module'])}",
            f"site_group = {q(l['site_group'])}",
            f"order = {l['order']}",
            f"minutes = {l['minutes'] or 0}",
            f"difficulty = {q(DIFFICULTY.get(l['module'], 'intermediate'))}",
            f"summary = {q(l['summary'])}",
            f"official_url = {q(l['official_url'])}",
            f"video = {{ youtube_id = {q(l['youtube_id'] or '')} }}",
            "tools = []",
            f"samples = {qlist(l['samples'])}",
            f"builtin_example = {q(l['builtin_example'] or '')}",
            f"prereqs = {qlist([prev] if prev else [])}",
            'status = "stub"',
            "",
        ]
        path.write_text("\n".join(out), encoding="utf-8")
        written += 1

    print(
        f"{len(modules)} modules, {len(PATHS)} paths, {len(data['samples'])} samples, "
        f"{written} lesson stubs written, {skipped} hand-written lessons kept",
        file=sys.stderr,
    )


if __name__ == "__main__":
    main()
