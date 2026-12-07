import tempfile
import unittest
import zipfile
from pathlib import Path

from import_asr import CO_FIELDS, RA_FIELDS, parse_archive


class AsrImportTests(unittest.TestCase):
    def test_imports_registration_and_dms_coordinates_without_owner_or_contact_data(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            seed = root / "seed"
            counties = seed / "regions" / "us-oh" / "counties.json"
            counties.parent.mkdir(parents=True)
            counties.write_text(
                '{"counties":[{"fips":"39001","name":"Adams","slug":"adams-county","region":"US-OH"}]}',
                encoding="utf-8",
            )

            ra = [""] * len(RA_FIELDS)
            ra[0] = "RA"
            values = {
                "content_indicator": "REG",
                "file_number": "A1234567",
                "registration_number": "1234567",
                "unique_system_identifier": "999999",
                "status_code": "C",
                "date_constructed": "01/02/2020",
                "structure_city": "Sample City",
                "structure_state_code": "OH",
                "county_code": "39001",
                "height_of_structure": "45.0",
                "ground_elevation": "200.0",
                "overall_height_above_ground": "45.0",
                "overall_height_amsl": "245.0",
                "structure_type": "TOWER",
                "faa_study_number": "2020-AGL-1234",
                "signature_first_name": "Private",
                "signature_last_name": "Person",
                "structure_street_address": "Do not export this address",
            }
            for name, value in values.items():
                ra[RA_FIELDS.index(name)] = value

            co = [""] * len(CO_FIELDS)
            co[0] = "CO"
            coord_values = {
                "content_indicator": "REG",
                "file_number": "A1234567",
                "registration_number": "1234567",
                "unique_system_identifier": "999999",
                "coordinate_type": "T",
                "latitude_degrees": "39",
                "latitude_minutes": "57",
                "latitude_seconds": "0",
                "latitude_direction": "N",
                "longitude_degrees": "84",
                "longitude_minutes": "11",
                "longitude_seconds": "0",
                "longitude_direction": "W",
                "array_tower_position": "1",
                "array_total_tower": "1",
            }
            for name, value in coord_values.items():
                co[CO_FIELDS.index(name)] = value

            archive_path = root / "r_tower.zip"
            with zipfile.ZipFile(archive_path, "w") as z:
                z.writestr("RA.dat", "|".join(ra) + "\n")
                z.writestr("CO.dat", "|".join(co) + "\n")

            result = parse_archive(archive_path, seed, "2026-12-06")
            self.assertEqual(result["summary"]["registrations"], 1)
            self.assertEqual(result["summary"]["with_coordinates"], 1)
            record = result["records_by_state"]["us-oh"][0]
            self.assertEqual(record["registration_number"], "1234567")
            self.assertEqual(record["county"], "adams-county")
            self.assertEqual(record["city"], "Sample City")
            self.assertEqual(record["height_m"], 45.0)
            self.assertEqual(record["structure_type"], "TOWER")
            self.assertAlmostEqual(record["coordinates"][0]["lat"], 39.95)
            self.assertAlmostEqual(record["coordinates"][0]["lon"], -84.1833333)
            self.assertNotIn("signature_first_name", record)
            self.assertNotIn("structure_street_address", record)
            self.assertNotIn("Private", str(record))
            self.assertNotIn("Do not export", str(record))


if __name__ == "__main__":
    unittest.main()
