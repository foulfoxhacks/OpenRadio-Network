import json
import tempfile
import unittest
from pathlib import Path

from openpyxl import Workbook

from import_xlsx import parse_workbook


class ImportXlsxTests(unittest.TestCase):
    def test_reads_only_site_columns_and_deduplicates_equipment_rows(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            counties = root / "counties.json"
            counties.write_text(json.dumps({"counties": [
                {"name": "Adams", "slug": "adams-county", "kind": "county"}
            ]}), encoding="utf-8")
            source = root / "source.xlsx"
            wb = Workbook()
            ws = wb.active
            ws.title = "Sheet1"
            ws.append(["Instructions"])
            ws.append([
                "Site", "County", "Site #", "Latitude Decimal Degrees (DD)",
                "Longitude Decimal Degrees (DD)", "ODOT Dist #",
                "Manufacturer", "Model #", "Serial #", "Total Cost"
            ])
            ws.append(["Blue Creek", "Adams", "01-01", 38.724194, -83.362139, 9,
                       "Bard", "W36A2", "SENSITIVE-SERIAL", 999])
            ws.append(["Blue Creek - Unit 2", "Adams", "01-01", None, None, 9,
                       "Bard", "W36A2", "OTHER-SERIAL", 999])
            wb.save(source)

            result = parse_workbook(source, counties)
            self.assertEqual(result["summary"]["unique_site_numbers"], 1)
            self.assertEqual(result["summary"]["candidate_records"], 1)
            record = result["records"][0]
            self.assertEqual(record["site_number"], "01-01")
            self.assertEqual(record["county"], "adams-county")
            self.assertEqual(record["lat"], 38.724194)
            self.assertEqual(record["lon"], -83.362139)
            self.assertEqual(record["odot_districts"], ["9"])
            self.assertEqual(record["aliases"], ["Blue Creek"])
            serialized = json.dumps(result)
            self.assertNotIn("SENSITIVE-SERIAL", serialized)
            self.assertNotIn("Bard", serialized)
            self.assertNotIn("999", serialized)


if __name__ == "__main__":
    unittest.main()
