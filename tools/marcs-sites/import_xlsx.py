#!/usr/bin/env python3
"""Extract only radio-site identity/location fields from the Ohio DAS FY26 HVAC workbook.

The workbook contains unrelated HVAC equipment, serial, cost, employee and contractor fields.
Those columns are deliberately never read or emitted. Output is a review artifact, not a
production seed file.
"""
from __future__ import annotations

import argparse
import json
import re
import unicodedata
from collections import defaultdict
from pathlib import Path

from openpyxl import load_workbook

SOURCE_ID = "oh-das-hvac-sites"
SOURCE_REF = "https://govtribe.com/file/government-file/fy26-hvac-site-list-dot-xlsx"
OBSERVED_AT = "2026-12-06"


def norm(value: object) -> str:
    text = unicodedata.normalize("NFKD", str(value or "")).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "", text.lower())


def clean(value: object) -> str:
    return re.sub(r"\s+", " ", str(value or "").strip())


def number(value: object) -> float | None:
    if value is None or str(value).strip() == "":
        return None
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def county_index(counties_path: Path) -> dict[str, str]:
    doc = json.loads(counties_path.read_text(encoding="utf-8"))
    result: dict[str, str] = {}
    for county in doc.get("counties", []):
        name = county.get("name", "")
        slug = county.get("slug", "")
        kind = county.get("kind") or "county"
        if name and slug:
            result[norm(name)] = slug
            result[norm(f"{name} {kind}")] = slug
            result[norm(slug)] = slug
    return result


def find_header(sheet):
    for row_num, row in enumerate(sheet.iter_rows(min_row=1, max_row=min(sheet.max_row, 30), values_only=True), 1):
        mapped = {}
        site_name_columns = []
        site_number_column = None
        for idx, value in enumerate(row):
            raw = clean(value).lower()
            key = norm(value)
            if raw == "site":
                site_name_columns.append(idx)
            elif raw in {"site #", "site no", "site no.", "site number", "site id"} or key in {"sitenumber", "siteno", "siteid"}:
                site_number_column = idx
            elif key == "county":
                mapped["county"] = idx
            elif key.startswith("latitudedecimaldegrees"):
                mapped["latitude"] = idx
            elif key.startswith("longitudedecimaldegrees"):
                mapped["longitude"] = idx
            elif key.startswith("odotdist"):
                mapped["odot_district"] = idx

        if site_name_columns:
            mapped["site"] = site_name_columns[0]
        # Some spreadsheets normalize both "Site" and "Site #" to the same token.
        # The exact raw header is therefore used to keep the name and number columns distinct.
        if site_number_column is not None:
            mapped["site_number"] = site_number_column
        if set(mapped) == {"site", "county", "site_number", "latitude", "longitude", "odot_district"}:
            return row_num, mapped
    raise ValueError("Could not find the six expected site/location columns in the first 30 rows")


def base_site_name(name: str) -> str:
    return re.sub(r"\s*[-–]?\s*unit\s*\d+.*$", "", name, flags=re.IGNORECASE).strip() or name


def parse_workbook(input_path: Path, counties_path: Path) -> dict:
    county_slugs = county_index(counties_path)
    wb = load_workbook(input_path, read_only=True, data_only=True)
    sheet = wb["Sheet1"] if "Sheet1" in wb.sheetnames else wb.active
    header_row, cols = find_header(sheet)

    grouped: dict[str, list[dict]] = defaultdict(list)
    excluded = []
    rows_read = 0

    for row_num, row in enumerate(sheet.iter_rows(min_row=header_row + 1, values_only=True), header_row + 1):
        site = clean(row[cols["site"]] if cols["site"] < len(row) else "")
        county_raw = clean(row[cols["county"]] if cols["county"] < len(row) else "")
        site_number = clean(row[cols["site_number"]] if cols["site_number"] < len(row) else "")
        lat = number(row[cols["latitude"]] if cols["latitude"] < len(row) else None)
        lon = number(row[cols["longitude"]] if cols["longitude"] < len(row) else None)
        district = clean(row[cols["odot_district"]] if cols["odot_district"] < len(row) else "")
        if not any((site, county_raw, site_number, lat, lon, district)):
            continue
        rows_read += 1
        if not site_number:
            excluded.append({"row": row_num, "reason": "missing site number", "site": site, "county": county_raw})
            continue
        county_slug = county_slugs.get(norm(county_raw))
        grouped[site_number].append({
            "row": row_num,
            "site": site,
            "base_name": base_site_name(site),
            "county_raw": county_raw,
            "county_slug": county_slug,
            "lat": lat,
            "lon": lon,
            "odot_district": district,
        })

    records = []
    for site_number, rows in sorted(grouped.items()):
        names = sorted({r["base_name"] for r in rows if r["base_name"]})
        counties = sorted({r["county_slug"] for r in rows if r["county_slug"]})
        county_names = sorted({r["county_raw"] for r in rows if r["county_raw"]})
        coords = sorted({(r["lat"], r["lon"]) for r in rows if r["lat"] is not None and r["lon"] is not None})
        issues = []
        if len(counties) != 1:
            issues.append("county unresolved or conflicting")
        if len(coords) > 1:
            issues.append("conflicting coordinate pairs")
        coord = coords[0] if len(coords) == 1 else (None, None)
        lat, lon = coord
        if (lat is None) != (lon is None):
            issues.append("incomplete coordinate pair")
            lat, lon = None, None
        if lat is not None and not (38.0 <= lat <= 42.5 and -85.5 <= lon <= -80.0):
            issues.append("coordinates outside broad Ohio bounds")
            lat, lon = None, None
        if any((r["lat"] is None) != (r["lon"] is None) for r in rows):
            issues.append("one or more source rows have incomplete coordinates")
        if not names:
            issues.append("missing site name")

        canonical = names[0] if names else f"Unlabelled site {site_number}"
        site_id = "oh-marcs-" + re.sub(r"[^a-z0-9]+", "-", site_number.lower()).strip("-")
        records.append({
            "id": site_id,
            "name": canonical,
            "aliases": names,
            "site_number": site_number,
            "county": counties[0] if len(counties) == 1 else None,
            "source_county_names": county_names,
            "lat": lat,
            "lon": lon,
            "odot_districts": sorted({r["odot_district"] for r in rows if r["odot_district"]}),
            "source_rows": [r["row"] for r in rows],
            "review_status": "needs_review" if issues else "candidate",
            "review_issues": sorted(set(issues)),
            "verification": "unverified",
            "provenance": [{
                "source_id": SOURCE_ID,
                "source_ref": SOURCE_REF,
                "contributor": "openradio-maintainers",
                "observed_at": OBSERVED_AT,
                "verified_at": None,
                "confidence": 70 if not issues else 30,
                "notes": "Extracted from an Ohio DAS HVAC procurement site list. This establishes a listed maintenance location only, not current radio operation or exhaustive MARCS tower coverage."
            }]
        })

    wb.close()
    candidates = sum(1 for r in records if r["review_status"] == "candidate")
    return {
        "source_id": SOURCE_ID,
        "dataset": "FY26_HVAC_Site_list.xlsx",
        "source_ref": SOURCE_REF,
        "solicitation": "SRC0000030785",
        "agency": "Ohio Department of Administrative Services",
        "extraction_policy": "Only Site, County, Site #, Latitude Decimal Degrees, Longitude Decimal Degrees and ODOT District were read. HVAC equipment, manufacturer, model, serial, cost, employee and contractor fields were not extracted.",
        "publication_status": "review_only_not_published",
        "summary": {
            "source_rows_read": rows_read,
            "unique_site_numbers": len(records),
            "candidate_records": candidates,
            "records_needing_review": len(records) - candidates,
            "excluded_rows": len(excluded)
        },
        "records": records,
        "excluded_rows": excluded
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--counties", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    result = parse_workbook(args.input, args.counties)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result["summary"], sort_keys=True))


if __name__ == "__main__":
    main()
