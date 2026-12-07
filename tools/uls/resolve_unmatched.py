#!/usr/bin/env python3
"""Resolve unmatched FCC ULS county names by point-in-polygon against Census TIGER counties.

This is a geographic reconciliation pass for records the ULS importer deliberately preserved.
It never guesses from a county name. A location is assigned only when its FCC coordinates fall
inside exactly one current Census county-equivalent polygon. Unmatched or boundary-ambiguous
locations remain in unmatched-licenses.json.
"""
from __future__ import annotations

import argparse
import copy
import json
from collections import defaultdict
from pathlib import Path

import shapefile
from shapely.geometry import Point, shape
from shapely.strtree import STRtree


class CountySpatialIndex:
    def __init__(self, geometries, fips_codes):
        self.geometries = geometries
        self.fips_codes = fips_codes
        self.tree = STRtree(geometries)

    @classmethod
    def from_shapefile(cls, shp_path: Path, seed_dir: Path):
        fips_allowed = set()
        for path in (seed_dir / "regions").glob("us-*/counties.json"):
            doc = json.loads(path.read_text(encoding="utf-8"))
            for county in doc.get("counties", []):
                fips = str(county.get("fips") or "").zfill(5)
                if fips.strip("0"):
                    fips_allowed.add(fips)

        reader = shapefile.Reader(str(shp_path))
        field_names = [field[0] for field in reader.fields[1:]]
        geoid_index = field_names.index("GEOID")
        geometries, fips_codes = [], []
        for item in reader.iterShapeRecords():
            fips = str(item.record[geoid_index]).zfill(5)
            if fips not in fips_allowed:
                continue
            geometries.append(shape(item.shape.__geo_interface__))
            fips_codes.append(fips)
        return cls(geometries, fips_codes)

    def find(self, lat: float, lon: float):
        point = Point(lon, lat)
        candidate_indices = self.tree.query(point)
        matches = [
            int(index)
            for index in candidate_indices
            if self.geometries[int(index)].covers(point)
        ]
        if len(matches) == 1:
            return self.fips_codes[matches[0]], None
        if len(matches) > 1:
            return None, "coordinate intersects multiple county boundaries"
        return None, "coordinate is outside Census county-equivalent polygons"


def license_key(license_record):
    return (
        license_record.get("callsign"),
        license_record.get("licensee"),
        license_record.get("service"),
        license_record.get("granted"),
        license_record.get("expires"),
    )


def split_license_by_county(license_record, spatial_index, fips_to_county):
    mapped = defaultdict(list)
    unresolved_locations = []
    unresolved_reasons = []
    for location in license_record.get("locations", []):
        lat, lon = location.get("lat"), location.get("lon")
        if lat is None or lon is None:
            unresolved_locations.append(location)
            unresolved_reasons.append("FCC location has no coordinates")
            continue
        fips, reason = spatial_index.find(float(lat), float(lon))
        if not fips or fips not in fips_to_county:
            unresolved_locations.append(location)
            unresolved_reasons.append(reason or "FIPS absent from county seed")
            continue
        mapped[fips].append(location)

    assignments = {}
    for fips, locations in mapped.items():
        clone = copy.deepcopy(license_record)
        location_numbers = {int(loc["number"]) for loc in locations if loc.get("number") is not None}
        clone["locations"] = locations
        clone["frequencies"] = [
            freq for freq in license_record.get("frequencies", [])
            if int(freq.get("location", -1)) in location_numbers
        ]
        assignments[fips] = clone

    remaining = None
    if unresolved_locations:
        remaining = copy.deepcopy(license_record)
        unresolved_numbers = {int(loc["number"]) for loc in unresolved_locations if loc.get("number") is not None}
        remaining["locations"] = unresolved_locations
        remaining["frequencies"] = [
            freq for freq in license_record.get("frequencies", [])
            if int(freq.get("location", -1)) in unresolved_numbers
        ]
    elif not license_record.get("locations"):
        remaining = copy.deepcopy(license_record)
        unresolved_reasons.append("license has no location records")

    return assignments, remaining, sorted(set(unresolved_reasons))


def merge_license(existing, incoming):
    key = license_key(incoming)
    current = next((row for row in existing if license_key(row) == key), None)
    if current is None:
        existing.append(incoming)
        return
    locations = {int(x["number"]): x for x in current.get("locations", [])}
    locations.update({int(x["number"]): x for x in incoming.get("locations", [])})
    current["locations"] = [locations[k] for k in sorted(locations)]
    frequencies = {}
    for freq in current.get("frequencies", []) + incoming.get("frequencies", []):
        fkey = (freq.get("location"), freq.get("mhz"), freq.get("class"), tuple(freq.get("emission", [])))
        frequencies[fkey] = freq
    current["frequencies"] = list(frequencies.values())


def resolve(unmatched_path: Path, licenses_dir: Path, seed_dir: Path, spatial_index: CountySpatialIndex):
    unmatched_doc = json.loads(unmatched_path.read_text(encoding="utf-8"))
    fips_to_county = {}
    for path in (seed_dir / "regions").glob("us-*/counties.json"):
        region = path.parent.name
        doc = json.loads(path.read_text(encoding="utf-8"))
        for county in doc.get("counties", []):
            fips = str(county.get("fips") or "").zfill(5)
            if fips.strip("0"):
                fips_to_county[fips] = {
                    "region": region,
                    "slug": county["slug"],
                    "fips": fips,
                }

    input_count = unmatched_doc.get("unmatched_license_count", 0)
    unresolved_entries = []
    assignments_report = []
    resolved_unique = 0
    resolved_assignments = 0
    resolved_by_county = defaultdict(int)
    unresolved_reason_counts = defaultdict(int)

    for entry in unmatched_doc.get("entries", []):
        for license_record in entry.get("licenses", []):
            assignments, remaining, reasons = split_license_by_county(
                license_record, spatial_index, fips_to_county
            )
            if assignments:
                resolved_unique += 1
            for fips, clone in assignments.items():
                county = fips_to_county[fips]
                out_dir = licenses_dir / county["region"]
                out_dir.mkdir(parents=True, exist_ok=True)
                out_file = out_dir / f"{county['slug']}.json"
                if out_file.exists():
                    doc = json.loads(out_file.read_text(encoding="utf-8"))
                else:
                    doc = {
                        "source_id": "fcc-uls",
                        "dataset": "l_LMpriv",
                        "as_of": unmatched_doc.get("as_of", ""),
                        "county": county["slug"],
                        "fips": county["fips"],
                        "licenses": [],
                    }
                merge_license(doc.setdefault("licenses", []), clone)
                out_file.write_text(json.dumps(doc, indent=2) + "\n", encoding="utf-8")
                resolved_assignments += 1
                resolved_by_county[f"{county['region']}/{county['slug']}"] += 1
                assignments_report.append({
                    "callsign": license_record.get("callsign"),
                    "source_state": entry.get("state"),
                    "source_county": entry.get("source_county"),
                    "resolved_region": county["region"],
                    "resolved_county": county["slug"],
                    "locations": [x.get("number") for x in clone.get("locations", [])],
                })
            if remaining is not None:
                unresolved_entries.append({
                    "state": entry.get("state"),
                    "source_county": entry.get("source_county"),
                    "license_count": 1,
                    "licenses": [remaining],
                    "unresolved_reasons": reasons,
                })
                for reason in reasons:
                    unresolved_reason_counts[reason] += 1

    remaining_count = sum(len(e.get("licenses", [])) for e in unresolved_entries)
    unmatched_doc["entries"] = unresolved_entries
    unmatched_doc["unmatched_license_count"] = remaining_count
    unmatched_path.write_text(json.dumps(unmatched_doc, indent=2) + "\n", encoding="utf-8")

    return {
        "source": "Census TIGER/Line 2025 US county-equivalent polygons",
        "method": "point-in-polygon using FCC ULS LO latitude/longitude; only a unique polygon match is assigned",
        "input_unmatched_license_records": input_count,
        "resolved_unique_license_records": resolved_unique,
        "resolved_county_assignments": resolved_assignments,
        "remaining_unmatched_license_records": remaining_count,
        "resolved_by_county": dict(sorted(resolved_by_county.items())),
        "unresolved_reasons": dict(sorted(unresolved_reason_counts.items())),
        "assignments": assignments_report,
        "limitations": [
            "Coordinates outside county polygons, including offshore Gulf locations and outlying islands, remain unassigned.",
            "Coordinates on multiple county boundaries remain unassigned.",
            "The source county text is not used to guess a current county after a failed spatial match.",
            "A geospatial county assignment does not establish actual radio operation or system affiliation."
        ]
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--unmatched", required=True, type=Path)
    parser.add_argument("--licenses-dir", required=True, type=Path)
    parser.add_argument("--seed", required=True, type=Path)
    parser.add_argument("--shapefile", required=True, type=Path)
    parser.add_argument("--report", required=True, type=Path)
    args = parser.parse_args()
    spatial_index = CountySpatialIndex.from_shapefile(args.shapefile, args.seed)
    report = resolve(args.unmatched, args.licenses_dir, args.seed, spatial_index)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in report.items() if k not in {"assignments", "resolved_by_county"}}, sort_keys=True))


if __name__ == "__main__":
    main()
