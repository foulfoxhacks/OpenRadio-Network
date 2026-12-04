"""Writes data/seed/countries/us.json and data/seed/regions/us-<st>/counties.json from the Census
Bureau 2020 reference files (public domain):
  https://www2.census.gov/geo/docs/reference/codes2020/national_state2020.txt
  https://www2.census.gov/geo/docs/reference/codes2020/national_county2020.txt
Usage: python tools/census/import.py <dir with both files> [data/seed]
Existing county records (assessments, seats) are kept; only missing counties are added."""
import json, os, re, sys

SUFFIXES = ["City and Borough", "Census Area", "Municipality", "Municipio", "Borough", "County", "Parish", "city", "District"]
SKIP = {"UM"}  # U.S. Minor Outlying Islands: no counties with residents
KIND = {"DC": "district", "PR": "territory", "GU": "territory", "VI": "territory", "AS": "territory", "MP": "territory"}

def slug(s): return re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")
def rows(path):
    with open(path, encoding="utf-8") as f:
        head = f.readline().rstrip("\n").split("|")
        return [dict(zip(head, l.rstrip("\n").split("|"))) for l in f if l.strip()]

src, seed = sys.argv[1], (sys.argv[2] if len(sys.argv) > 2 else "data/seed")
states = [s for s in rows(os.path.join(src, "national_state2020.txt")) if s["STATE"] not in SKIP]
counties = rows(os.path.join(src, "national_county2020.txt"))
country = {"code": "US", "name": "United States", "slug": "united-states", "regions": [
    {"code": f"US-{s['STATE']}", "name": s["STATE_NAME"], "slug": slug(s["STATE_NAME"]),
     "kind": KIND.get(s["STATE"], "state"), "fips": s["STATEFP"]} for s in states]}
with open(os.path.join(seed, "countries", "us.json"), "w", encoding="utf-8", newline="\n") as f:
    json.dump(country, f, indent=1, ensure_ascii=False); f.write("\n")
for s in states:
    d = os.path.join(seed, "regions", f"us-{s['STATE'].lower()}")
    p = os.path.join(d, "counties.json")
    old = json.load(open(p, encoding="utf-8")) if os.path.exists(p) else None
    have = {c["fips"]: c for c in (old or {}).get("counties", [])}
    out = []
    for c in (c for c in counties if c["STATE"] == s["STATE"]):
        fips = c["STATEFP"] + c["COUNTYFP"]
        if fips in have:
            out.append(have[fips]); continue
        full = c["COUNTYNAME"]
        kind = next((k for k in SUFFIXES if full.endswith(" " + k)), "")
        name = full[: -len(kind) - 1] if kind else full
        out.append({"fips": fips, "name": name, "slug": slug(full), "region": f"US-{s['STATE']}", "kind": kind.lower() if kind in ("County", "Parish", "Borough", "Municipality", "Municipio", "District", "city") else kind,
                    "assessment": {"status": "not_assessed", "statewide_system_presence": "unknown", "independent_systems": "unknown"}})
    os.makedirs(d, exist_ok=True)
    doc = old or {"_source": "census-tiger", "_note": "County-equivalent names and FIPS codes per US Census Bureau (2020 reference files). Radio assessments start as not_assessed / unknown; nothing is assumed."}
    doc["counties"] = out
    with open(p, "w", encoding="utf-8", newline="\n") as f:
        json.dump(doc, f, indent=1, ensure_ascii=False); f.write("\n")
print(len(states), "regions,", len(counties), "county equivalents")
