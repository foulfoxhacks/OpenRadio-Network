#!/usr/bin/env python3
"""Import FCC ASR registration locations without owner/contact or signature data.

ASR structures are a separate infrastructure layer. A registration is not proof that
the structure belongs to a particular radio system, and ASR is not a complete tower census.
"""
from __future__ import annotations

import argparse
import json
import re
import zipfile
from collections import defaultdict
from datetime import date
from pathlib import Path

SOURCE_ID = "fcc-asr"
SOURCE_REF = "https://data.fcc.gov/download/pub/uls/complete/r_tower.zip"

RA_FIELDS = [
    "record_type", "content_indicator", "file_number", "registration_number",
    "unique_system_identifier", "application_purpose", "previous_purpose",
    "input_source_code", "status_code", "date_entered", "date_received",
    "date_issued", "date_constructed", "date_dismantled", "date_action",
    "archive_flag_code", "version", "signature_first_name", "signature_mi",
    "signature_last_name", "signature_suffix", "signature_title",
    "invalid_signature", "structure_street_address", "structure_city",
    "structure_state_code", "county_code", "zip_code", "height_of_structure",
    "ground_elevation", "overall_height_above_ground", "overall_height_amsl",
    "structure_type", "date_faa_determination_issued", "faa_study_number",
    "faa_circular_number", "specification_option", "painting_and_lighting",
    "proposed_marking_and_lighting", "marking_and_lighting_other",
    "faa_emi_flag", "nepa_flag", "date_signed", "reserved_1", "reserved_2",
    "reserved_3", "reserved_4", "reserved_5", "reserved_6",
]

CO_FIELDS = [
    "record_type", "content_indicator", "file_number", "registration_number",
    "unique_system_identifier", "coordinate_type", "latitude_degrees",
    "latitude_minutes", "latitude_seconds", "latitude_direction",
    "latitude_total_seconds", "longitude_degrees", "longitude_minutes",
    "longitude_seconds", "longitude_direction", "longitude_total_seconds",
    "array_tower_position", "array_total_tower",
]


def clean(value: object) -> str:
    return str(value or "").strip()


def number(value: object) -> float | None:
    value = clean(value)
    if not value:
        return None
    try:
        return float(value)
    except ValueError:
        return None


def integer(value: object) -> int | None:
    value = clean(value)
    if not value:
        return None
    try:
        return int(value)
    except ValueError:
        return None


def county_index(seed_dir: Path) -> dict[str, dict[str, str]]:
    result = {}
    for path in (seed_dir / "regions").glob("us-*/counties.json"):
        region = path.parent.name
        doc = json.loads(path.read_text(encoding="utf-8"))
        for county in doc.get("counties", []):
            fips = clean(county.get("fips"))
            if fips:
                result[fips.zfill(5)] = {"region": region, "slug": county["slug"], "name": county["name"]}
    return result


def find_member(archive: zipfile.ZipFile, basename: str) -> str:
    matches = [name for name in archive.namelist() if Path(name).name.upper() == basename.upper()]
    if not matches:
        raise ValueError(f"{basename} not found in FCC ASR archive")
    return matches[0]


def logical_lines(archive: zipfile.ZipFile, member: str, record_type: str):
    prefix = record_type + "|"
    buffer = None
    with archive.open(member) as source:
        for raw in source:
            line = raw.decode("latin-1").rstrip("\r\n")
            if line.startswith(prefix):
                if buffer is not None:
                    yield buffer
                buffer = line
            elif buffer is not None:
                buffer += "\n" + line
            elif line.strip():
                yield line
    if buffer is not None:
        yield buffer


def rows(archive: zipfile.ZipFile, member: str, record_type: str, schema: list[str]):
    malformed = []
    for line_number, line in enumerate(logical_lines(archive, member, record_type), 1):
        fields = line.split("|")
        if len(fields) != len(schema):
            malformed.append({
                "file": Path(member).name,
                "line": line_number,
                "expected_fields": len(schema),
                "actual_fields": len(fields),
            })
            continue
        yield dict(zip(schema, fields)), malformed


def dms(degrees, minutes, seconds, direction):
    deg, mins, secs = number(degrees), number(minutes), number(seconds)
    direction = clean(direction).upper()
    if deg is None or mins is None or secs is None or direction not in {"N", "S", "E", "W"}:
        return None
    if mins < 0 or mins >= 60 or secs < 0 or secs >= 60:
        return None
    value = abs(deg) + mins / 60 + secs / 3600
    if direction in {"S", "W"}:
        value = -value
    if direction in {"N", "S"} and not -90 <= value <= 90:
        return None
    if direction in {"E", "W"} and not -180 <= value <= 180:
        return None
    return value


def parse_archive(input_path: Path, seed_dir: Path, observed_at: str | None = None) -> dict:
    observed_at = observed_at or date.today().isoformat()
    counties = county_index(seed_dir)
    ra_by_registration = {}
    malformed_ra = []
    malformed_co = []
    duplicate_registration_rows = 0
    coordinates_by_registration = defaultdict(list)

    with zipfile.ZipFile(input_path) as archive:
        ra_member = find_member(archive, "RA.dat")
        co_member = find_member(archive, "CO.dat")

        for row, errors in rows(archive, ra_member, "RA", RA_FIELDS):
            malformed_ra.extend(errors)
            registration = clean(row["registration_number"])
            if not registration:
                continue
            state = clean(row["structure_state_code"]).upper()
            county_fips = clean(row["county_code"])
            county_fips = county_fips.zfill(5) if county_fips.isdigit() else None
            county = counties.get(county_fips) if county_fips else None
            review_issues = []
            if not county:
                review_issues.append("county FIPS not resolved against Census seed")
            elif state and county["region"] != "us-" + state.lower():
                review_issues.append("FCC county FIPS and state code disagree")

            record = {
                "registration_number": registration,
                "file_number": clean(row["file_number"]) or None,
                "city": clean(row["structure_city"]) or None,
                "state": state or (county["region"].removeprefix("us-").upper() if county else ""),
                "region": "us-" + state.lower() if state else (county["region"] if county else "us-unknown"),
                "county_fips": county_fips,
                "county": county["slug"] if county and (not state or county["region"] == "us-" + state.lower()) else None,
                "status_code": clean(row["status_code"]) or None,
                "date_constructed": clean(row["date_constructed"]) or None,
                "date_dismantled": clean(row["date_dismantled"]) or None,
                "height_m": number(row["height_of_structure"]),
                "ground_elevation_m": number(row["ground_elevation"]),
                "overall_height_agl_m": number(row["overall_height_above_ground"]),
                "overall_height_amsl_m": number(row["overall_height_amsl"]),
                "structure_type": clean(row["structure_type"]) or None,
                "faa_study_number": clean(row["faa_study_number"]) or None,
                "coordinates": [],
                "review_issues": review_issues,
                "verification": "official_source",
                "provenance": [{
                    "source_id": SOURCE_ID,
                    "source_ref": SOURCE_REF,
                    "contributor": "openradio-maintainers",
                    "observed_at": observed_at,
                    "verified_at": observed_at,
                    "confidence": 100,
                    "notes": "FCC Antenna Structure Registration record. ASR covers structures subject to Part 17 registration requirements; it is not a complete tower census and does not establish association with any radio system."
                }]
            }
            previous = ra_by_registration.get(registration)
            if previous is not None:
                duplicate_registration_rows += 1
                previous_date = clean(previous.get("_date_action"))
                current_date = clean(row["date_action"])
                if current_date < previous_date:
                    continue
            record["_date_action"] = clean(row["date_action"])
            ra_by_registration[registration] = record

        for row, errors in rows(archive, co_member, "CO", CO_FIELDS):
            malformed_co.extend(errors)
            registration = clean(row["registration_number"])
            if not registration:
                continue
            lat = dms(row["latitude_degrees"], row["latitude_minutes"], row["latitude_seconds"], row["latitude_direction"])
            lon = dms(row["longitude_degrees"], row["longitude_minutes"], row["longitude_seconds"], row["longitude_direction"])
            if lat is None or lon is None:
                continue
            coordinate = {
                "lat": round(lat, 7),
                "lon": round(lon, 7),
                "coordinate_type": clean(row["coordinate_type"]) or None,
                "array_position": integer(row["array_tower_position"]),
                "array_total": integer(row["array_total_tower"]),
            }
            coordinates_by_registration[registration].append(coordinate)

    records = []
    by_state = defaultdict(list)
    for registration, record in sorted(ra_by_registration.items()):
        record.pop("_date_action", None)
        coords = coordinates_by_registration.get(registration, [])
        unique = []
        seen = set()
        for coord in coords:
            key = (coord["lat"], coord["lon"], coord["array_position"])
            if key not in seen:
                seen.add(key)
                unique.append(coord)
        record["coordinates"] = unique
        if not unique:
            record["review_issues"].append("no coordinate record in CO table")
        records.append(record)
        by_state[record["region"]].append(record)

    return {
        "summary": {
            "source": "FCC Antenna Structure Registration complete registration archive",
            "archive": input_path.name,
            "observed_at": observed_at,
            "registrations": len(records),
            "with_coordinates": sum(bool(r["coordinates"]) for r in records),
            "without_coordinates": sum(not r["coordinates"] for r in records),
            "county_resolved": sum(bool(r["county"]) for r in records),
            "county_unresolved": sum(not r["county"] for r in records),
            "duplicate_registration_rows": duplicate_registration_rows,
            "malformed_ra_rows": len(malformed_ra),
            "malformed_co_rows": len(malformed_co),
            "by_state": {k: len(v) for k, v in sorted(by_state.items())},
            "limitations": [
                "ASR is a regulatory registration dataset, not a complete inventory of all radio towers.",
                "An ASR registration does not prove the structure carries public-safety or any particular radio system.",
                "Owner names, contact names, phone numbers, email addresses, street addresses, signatures and ZIP codes are not extracted.",
                "Coordinate arrays are preserved separately; no radio-system association is inferred from proximity."
            ]
        },
        "records_by_state": by_state,
        "malformed_ra": malformed_ra,
        "malformed_co": malformed_co
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--seed", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--observed-at", default=None)
    args = parser.parse_args()
    result = parse_archive(args.input, args.seed, args.observed_at)
    root = args.output / "antenna-structures"
    for region, records in result["records_by_state"].items():
        root.mkdir(parents=True, exist_ok=True)
        (root / f"{region}.json").write_text(json.dumps({
            "region": region,
            "source_id": SOURCE_ID,
            "records": records
        }, indent=2) + "\n", encoding="utf-8")
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / "asr-summary.json").write_text(json.dumps(result["summary"], indent=2) + "\n", encoding="utf-8")
    (args.output / "asr-parse-errors.json").write_text(json.dumps({
        "ra": result["malformed_ra"],
        "co": result["malformed_co"]
    }, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result["summary"], sort_keys=True))


if __name__ == "__main__":
    main()
