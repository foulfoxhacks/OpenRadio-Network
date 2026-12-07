import unittest

from shapely.geometry import box

from resolve_unmatched import CountySpatialIndex, split_license_by_county


class UnmatchedResolverTests(unittest.TestCase):
    def test_unique_county_match_and_boundary_ambiguity(self):
        index = CountySpatialIndex(
            [box(0, 0, 10, 10), box(10, 0, 20, 10)],
            ["39001", "39003"],
        )
        self.assertEqual(index.find(5, 5), ("39001", None))
        self.assertEqual(index.find(30, 30)[0], None)
        self.assertIn("outside", index.find(30, 30)[1])
        self.assertIsNone(index.find(5, 10)[0])
        self.assertIn("multiple", index.find(5, 10)[1])

    def test_splits_multicounty_license_and_keeps_unmatched_locations(self):
        index = CountySpatialIndex(
            [box(0, 0, 10, 10), box(10, 0, 20, 10)],
            ["39001", "39003"],
        )
        license_record = {
            "callsign": "WXYZ123",
            "licensee": "Example County",
            "service": "IG",
            "locations": [
                {"number": 1, "lat": 5, "lon": 5},
                {"number": 2, "lat": 5, "lon": 15},
                {"number": 3, "lat": None, "lon": None},
            ],
            "frequencies": [
                {"location": 1, "mhz": "451.0"},
                {"location": 2, "mhz": "452.0"},
                {"location": 3, "mhz": "453.0"},
            ],
        }
        assignments, remaining, reasons = split_license_by_county(
            license_record,
            index,
            {"39001": {"region": "us-oh", "slug": "adams-county", "fips": "39001"},
             "39003": {"region": "us-oh", "slug": "ashland-county", "fips": "39003"}},
        )
        self.assertEqual(set(assignments), {"39001", "39003"})
        self.assertEqual(assignments["39001"]["frequencies"][0]["mhz"], "451.0")
        self.assertEqual(assignments["39003"]["frequencies"][0]["mhz"], "452.0")
        self.assertEqual(remaining["locations"][0]["number"], 3)
        self.assertIn("no coordinates", reasons[0])


if __name__ == "__main__":
    unittest.main()
