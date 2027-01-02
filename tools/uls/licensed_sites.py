#!/usr/bin/env python3
"""Refresh the FCC-licensed sites of the systems listed in licensed_sites.json.

Reads the county licence files `openradio-uls --out <dir>` wrote, and for each listed system turns
the trunked licences of its `license_holders` into sites: fixed base stations with digital
emissions, one site per tower. A licence shows where an operator may transmit, not what is on the
air, so control channels are never inferred.

Only sites whose every source is `fcc-uls` are replaced. Sites from other sources are kept, and an
unchanged site keeps its dates, so a week without licence changes leaves the files untouched. A
system whose site count moves too far in one week is left as it was and reported.
"""
from __future__ import annotations

import argparse
import collections
import datetime
import json
import re
import sys
from pathlib import Path

CONFIG = Path(__file__).with_name("licensed_sites.json")
SOURCE_REF = "https://wireless2.fcc.gov/UlsApp/UlsSearch/searchLicense.jsp"
# Emission designators of P25-type digital signals.
P25 = re.compile(r"^(8K10(F1|G1)|8K30F1|8K70[DF]|9K80|8K00F1)")
# Any digital voice or data emission, for operators that license P25 under wider designators.
DIGITAL = re.compile(r"F1[DEW]$|D[17]W$")
SAME_LAT, SAME_LON = 0.003, 0.004  # about 300 m: one tower
MIN_RATIO, MAX_RATIO, SLACK = 0.8, 1.25, 5
BOUNDS_MARGIN = 1.0  # degrees


def title(city: str) -> str:
    words = re.split(r"\s+", city.strip().lower())
    text = " ".join(w if re.search(r"\d", w) else w.capitalize() for w in words)
    return re.sub(
        r"(['\-/.(])([a-z])(?=[a-z])",
        lambda m: m[1] + (m[2] if m[1] == "'" else m[2].upper()),
        text,
    )


def load_licenses(licenses_dir: Path, holders: set[str]):
    """Trunked licences of these holders, each merged across every county file it appears in."""
    merged, as_of = {}, ""
    for path in sorted(licenses_dir.glob("us-*/*.json")):
        doc = json.loads(path.read_text(encoding="utf-8"))
        region = path.parent.name.upper()
        as_of = max(as_of, doc.get("as_of", ""))
        for lic in doc["licenses"]:
            if not lic.get("trunked") or lic["licensee"] not in holders:
                continue
            m = merged.setdefault(
                lic["callsign"],
                {
                    "licensee": lic["licensee"],
                    "expires": lic.get("expires"),
                    "regions": set(),
                    "locations": {},
                    "frequencies": [],
                },
            )
            m["regions"].add(region)
            for loc in lic["locations"]:
                m["locations"].setdefault(loc["number"], (loc, region, doc["county"]))
            m["frequencies"] += lic["frequencies"]
    return merged, as_of


def base_channels(lic, any_digital: bool) -> dict[int, set[int]]:
    """Downlink channels in Hz by location number."""
    out = collections.defaultdict(set)
    for f in lic["frequencies"]:
        cls, mhz = f.get("class", ""), float(f["mhz"])
        if not cls.startswith("FB") or cls.endswith("T"):  # mobile, fixed link or temporary
            continue
        if not any(P25.match(e) or (any_digital and DIGITAL.search(e)) for e in f.get("emission", [])):
            continue
        if 776 <= mhz < 851:  # mobile side of the 700/800 MHz bands
            continue
        out[f["location"]].add(round(mhz * 1e6))
    return out


def bounds(sites):
    lat = [s["lat"] for s in sites if s.get("lat") is not None]
    lon = [s["lon"] for s in sites if s.get("lon") is not None]
    if not lat:
        return None
    m = BOUNDS_MARGIN
    return min(lat) - m, max(lat) + m, min(lon) - m, max(lon) + m


def build_sites(licenses, region: str, as_of: str, today: str, any_digital=False, box=None):
    towers, outside = [], []
    for callsign in sorted(licenses):
        lic = licenses[callsign]
        if lic["expires"] and lic["expires"] < today:
            continue
        channels = base_channels(lic, any_digital)
        for number in sorted(lic["locations"]):
            loc, loc_region, county = lic["locations"][number]
            lat, lon = loc.get("lat"), loc.get("lon")
            if number not in channels or lat is None or lon is None:
                continue
            if box and not (box[0] <= lat <= box[1] and box[2] <= lon <= box[3]):
                outside.append(f"{callsign} location {number}")
                continue
            for t in towers:
                if abs(t["lat"] - lat) < SAME_LAT and abs(t["lon"] - lon) < SAME_LON:
                    break
            else:
                t = {"lat": lat, "lon": lon, "city": None, "county": None, "hz": set(), "calls": []}
                towers.append(t)
            t["hz"] |= channels[number]
            t["city"] = t["city"] or loc.get("city")
            if loc_region == region:  # a tower across the state line has no county in this region
                t["county"] = t["county"] or county
            if callsign not in t["calls"]:
                t["calls"].append(callsign)

    sites, seen = [], collections.Counter()
    for t in sorted(towers, key=lambda t: (title(t["city"] or "zz"), t["lat"], t["lon"])):
        name = f"{title(t['city'] or 'Unnamed location')} ({t['calls'][0]})"
        seen[name] += 1
        if seen[name] > 1:
            name = f"{name[:-1]}, location {seen[name]})"
        plural = "s" if len(t["calls"]) > 1 else ""
        sites.append(
            {
                "id": re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-"),
                "name": name,
                "lat": round(t["lat"], 6),
                "lon": round(t["lon"], 6),
                **({"county": t["county"]} if t["county"] else {}),
                "control_channels": [],
                "frequencies": sorted(t["hz"]),
                "verification": "official_source",
                "provenance": [
                    {
                        "source_id": "fcc-uls",
                        "source_ref": SOURCE_REF,
                        "contributor": "openradio-maintainers",
                        "observed_at": as_of,
                        "verified_at": today,
                        "confidence": 60,
                        "notes": f"Licensed base station, FCC callsign{plural} {', '.join(t['calls'])}. "
                        "A licence does not prove the site or every channel is in use.",
                    }
                ],
            }
        )
    return sites, outside


def is_licensed(site) -> bool:
    return bool(site["provenance"]) and all(p["source_id"] == "fcc-uls" for p in site["provenance"])


def undated(site):
    drop = ("observed_at", "verified_at")
    return {
        **site,
        "provenance": [{k: v for k, v in p.items() if k not in drop} for p in site["provenance"]],
    }


def refresh(system, licenses, as_of: str, today: str, options):
    """Updates `system` in place. Returns (status, message)."""
    kept = [s for s in system["sites"] if not is_licensed(s)]
    old = [s for s in system["sites"] if is_licensed(s)]
    region, holders = system["region"], system["license_holders"]
    own = {c: m for c, m in licenses.items() if m["licensee"] in holders and region in m["regions"]}
    any_digital = options.get("any_digital", False)
    new, outside = build_sites(own, region, as_of, today, any_digital, bounds(old))
    counts = f"{len(old)} -> {len(new)} sites"
    if old and abs(len(new) - len(old)) > SLACK and not MIN_RATIO <= len(new) / len(old) <= MAX_RATIO:
        return "held", f"{counts}; kept the previous sites, check the licence data"
    if old and not new:
        return "held", f"{counts}; kept the previous sites, no licences found"
    before = {s["id"]: s for s in old}
    new = [before[s["id"]] if s["id"] in before and undated(before[s["id"]]) == undated(s) else s for s in new]
    note = f"; ignored outside the system's area: {', '.join(outside)}" if outside else ""
    if kept + new == system["sites"]:
        return "same", counts + note
    system["sites"] = kept + new
    return "changed", counts + note


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("licenses_dir", type=Path, help="county licence files, one directory per region")
    ap.add_argument("--systems", type=Path, default=Path("data/seed/systems"))
    ap.add_argument("--config", type=Path, default=CONFIG)
    ap.add_argument("--today", default=datetime.datetime.now(datetime.timezone.utc).date().isoformat())
    ap.add_argument("--only", nargs="*", help="system slugs to refresh (default: all listed)")
    a = ap.parse_args(argv)
    config = json.loads(a.config.read_text(encoding="utf-8"))
    systems = {}
    for key in sorted(config):
        if not a.only or key.split("/")[1] in a.only:
            systems[key] = json.loads((a.systems / f"{key}.json").read_text(encoding="utf-8"))
    holders = {h for system in systems.values() for h in system["license_holders"]}
    licenses, as_of = load_licenses(a.licenses_dir, holders)
    tally = collections.Counter()
    for key, system in systems.items():
        status, message = refresh(system, licenses, as_of, a.today, config[key])
        tally[status] += 1
        if status == "changed":
            text = json.dumps(system, ensure_ascii=False, indent=2) + "\n"
            (a.systems / f"{key}.json").write_text(text, encoding="utf-8", newline="")
        prefix = "::warning::" if status == "held" or "ignored" in message else ""
        print(f"{prefix}{key}: {status}, {message}")
    print(", ".join(f"{n} {s}" for s, n in sorted(tally.items())))
    if tally["held"] * 2 > sum(tally.values()):
        print("::error::Most systems were held back; the licence data looks incomplete.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
