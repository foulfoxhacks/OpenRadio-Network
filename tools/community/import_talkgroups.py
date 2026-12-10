"""Import a reviewed talkgroup-observation issue into the seed data.

Usage (from the repository root, after a maintainer adds the `accepted` label):
    python tools/community/import_talkgroups.py --issue 123 [--dry-run]
For offline use or tests:
    python tools/community/import_talkgroups.py --body-file body.md --author LOGIN --url URL

Each talkgroup is credited to the contributor through `openradio-community` provenance. New
talkgroups start `unverified`; a matching report (same ID and alpha tag) from a different
contributor adds provenance and raises the talkgroup to `community_confirmed`. A report whose
alpha tag differs from the stored one is never applied: it is listed as a conflict for review.
"""
import argparse
import datetime as dt
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = "openradio-community"
RESTRICTED = re.compile(r"radio\s*reference|broadcastify", re.I)
RIGHTS = 3


class Rejected(Exception):
    pass


def sections(body):
    """Issue-form markdown: '### Label' headings followed by the answer."""
    out, label = {}, None
    for line in body.replace("\r\n", "\n").split("\n"):
        m = re.match(r"^###\s+(.+?)\s*$", line)
        if m:
            label = m.group(1)
            out[label] = []
        elif label is not None:
            out[label].append(line)
    return {k: "\n".join(v).strip() for k, v in out.items()}


def answer(s, label):
    v = s.get(label, "")
    v = re.sub(r"^```[a-z]*\n|\n?```$", "", v).strip()
    return "" if v == "_No response_" else v


def load_systems(seed):
    systems = {}
    for p in sorted((seed / "systems").glob("*/*.json")):
        d = json.loads(p.read_text(encoding="utf-8"))
        systems[d["slug"]] = (p, d)
        systems[d["id"]] = (p, d)
    return systems


def counties(seed, region):
    p = seed / "regions" / region.lower() / "counties.json"
    return {c["slug"] for c in json.loads(p.read_text(encoding="utf-8"))["counties"]}


def parse(body, seed):
    s = sections(body)
    if RESTRICTED.search(body):
        raise Rejected("submission mentions a restricted directory; review it by hand")
    ticked = len(re.findall(r"^- \[[xX]\] ", s.get("Rights", ""), re.M))
    if ticked < RIGHTS:
        raise Rejected("all rights confirmations must be ticked")
    ref = answer(s, "System").rstrip("/")
    key = ref.rsplit("/", 1)[-1]
    systems = load_systems(seed)
    if key not in systems:
        raise Rejected(f"unknown system {ref!r}")
    path, system = systems[key]
    observed = answer(s, "Date observed (YYYY-MM-DD)")
    try:
        day = dt.date.fromisoformat(observed)
    except ValueError:
        raise Rejected(f"bad observation date {observed!r}") from None
    if day > dt.date.today():
        raise Rejected("observation date is in the future")
    method = answer(s, "How you know")
    doc = answer(s, "Official document URL")
    official = method.startswith("Listed in an official")
    if official and not doc.startswith("https://"):
        raise Rejected("an official-document submission needs an https document URL")
    known = counties(seed, system["region"])
    rows, errors = [], []
    for n, line in enumerate(answer(s, "Talkgroups").splitlines(), 1):
        if not line.strip():
            continue
        f = [x.strip() for x in line.split("|")] + [""] * 6
        tg, tag, desc, cat, county, enc = f[:6]
        if not tg.isdigit() or not 1 <= int(tg) <= 65535:
            errors.append(f"line {n}: talkgroup {tg!r} is not 1-65535")
            continue
        if not tag or len(tag) > 32:
            errors.append(f"line {n}: alpha tag must be 1-32 characters")
            continue
        if county and county not in known:
            errors.append(f"line {n}: unknown county {county!r} for {system['region']}")
            continue
        if enc.lower() not in ("", "yes", "no"):
            errors.append(f"line {n}: encrypted must be yes or no")
            continue
        rows.append({"id": int(tg), "alpha_tag": tag, "description": desc or None,
                     "category": cat or None, "county": county or None,
                     "encrypted": enc.lower() == "yes"})
    if errors:
        raise Rejected("; ".join(errors))
    if not rows:
        raise Rejected("no talkgroups listed")
    return path, system, rows, observed, (doc if official else None)


def apply(system, rows, observed, doc, author, url, today):
    note = "Listed in an official agency document." if doc else "Monitored by the contributor."
    prov = {"source_id": SOURCE, "source_ref": url, "contributor": author, "observed_at": observed,
            "verified_at": None, "confidence": 60 if doc else 50,
            "notes": f"{note} Reviewed and imported {today}." + (f" Document: {doc}" if doc else "")}
    by_id = {t["id"]: t for t in system["talkgroups"]}
    added, confirmed, conflicts = [], [], []
    for r in rows:
        t = by_id.get(r["id"])
        if t is None:
            t = {k: v for k, v in r.items() if v not in (None, False)}
            t["verification"] = "unverified"
            t["provenance"] = [prov]
            system["talkgroups"].append(t)
            by_id[r["id"]] = t
            added.append(r["id"])
        elif t["alpha_tag"].casefold() != r["alpha_tag"].casefold():
            conflicts.append(f"{r['id']}: stored {t['alpha_tag']!r}, submitted {r['alpha_tag']!r}")
        elif any(p.get("contributor") == author for p in t["provenance"]):
            conflicts.append(f"{r['id']}: already reported by {author}")
        else:
            t["provenance"].append(prov)
            if t.get("verification", "unverified") == "unverified":
                t["verification"] = "community_confirmed"
            confirmed.append(r["id"])
    system["talkgroups"].sort(key=lambda t: t["id"])
    return added, confirmed, conflicts


def main(argv=None):
    a = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    a.add_argument("--issue", type=int)
    a.add_argument("--body-file")
    a.add_argument("--author")
    a.add_argument("--url")
    a.add_argument("--seed", default=str(ROOT / "data/seed"))
    a.add_argument("--dry-run", action="store_true")
    o = a.parse_args(argv)
    if o.issue:
        j = json.loads(subprocess.run(
            ["gh", "issue", "view", str(o.issue), "--json", "body,author,url,labels,state"],
            capture_output=True, text=True, check=True).stdout)
        if "accepted" not in {l["name"] for l in j["labels"]}:
            sys.exit("issue is not labelled `accepted`; review it first")
        body, author, url = j["body"], j["author"]["login"], j["url"]
    elif o.body_file and o.author and o.url:
        body, author, url = Path(o.body_file).read_text(encoding="utf-8"), o.author, o.url
    else:
        a.error("give --issue, or --body-file with --author and --url")
    try:
        path, system, rows, observed, doc = parse(body, Path(o.seed))
    except Rejected as e:
        sys.exit(f"rejected: {e}")
    added, confirmed, conflicts = apply(system, rows, observed, doc, author, url,
                                        dt.date.today().isoformat())
    print(f"{system['id']}: {len(added)} added, {len(confirmed)} confirmed, {len(conflicts)} conflicts")
    for c in conflicts:
        print("  conflict", c)
    if not o.dry_run and (added or confirmed):
        path.write_text(json.dumps(system, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {path.relative_to(ROOT) if path.is_relative_to(ROOT) else path}")


if __name__ == "__main__":
    main()
