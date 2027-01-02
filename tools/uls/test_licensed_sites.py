import contextlib
import copy
import io
import json
import tempfile
import unittest
from pathlib import Path

import licensed_sites as ls

TODAY = "2027-01-04"


def freq(mhz, location=1, cls="FB2", emission=("8K10F1E",)):
    return {"mhz": mhz, "location": location, "class": cls, "emission": list(emission)}


def licence(call, locations, frequencies, **extra):
    return {
        "callsign": call, "licensee": "EXAMPLE, STATE OF", "trunked": True, "expires": "2030-01-01",
        "locations": locations, "frequencies": frequencies, **extra,
    }


def loc(number, lat, lon=-80.0, city="ST. MARY'S"):
    return {"number": number, "lat": lat, "lon": lon, "city": city}


class LicensedSites(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        self.system = {"region": "US-OH", "license_holders": ["EXAMPLE, STATE OF"], "sites": []}

    def write(self, county, licences, as_of="2027-01-03", region="us-oh"):
        d = self.dir / region
        d.mkdir(exist_ok=True)
        (d / f"{county}.json").write_text(
            json.dumps({"county": county, "as_of": as_of, "licenses": licences}), encoding="utf-8"
        )

    def run_refresh(self, **options):
        licences, as_of = ls.load_licenses(self.dir, set(self.system["license_holders"]))
        return ls.refresh(self.system, licences, as_of, TODAY, options)

    def test_keeps_only_digital_fixed_downlinks(self):
        self.write("a-county", [licence("WQAA1", [loc(1, 40.0)], [
            freq("851.0125"), freq("806.0125", cls="FX1"), freq("852.0", cls="MO"), freq("853.0", cls="FB2T"),
            freq("854.0", emission=["20K0F3E"]), freq("801.5"), freq("155.25", cls="FB8"),
        ])])
        self.assertEqual(self.run_refresh()[0], "changed")
        (site,) = self.system["sites"]
        self.assertEqual(site["frequencies"], [155_250_000, 851_012_500])
        self.assertEqual(site["control_channels"], [])
        self.assertEqual((site["id"], site["name"]), ("st-mary-s-wqaa1", "St. Mary's (WQAA1)"))

    def test_wider_digital_emissions_need_the_option(self):
        self.write("a-county", [licence("WQAA1", [loc(1, 40.0)], [freq("851.0125", emission=["20K0F1E"])])])
        self.assertEqual(self.run_refresh(), ("same", "0 -> 0 sites"))
        self.assertEqual(self.run_refresh(any_digital=True)[0], "changed")

    def test_other_holders_untrunked_and_expired_licences_are_ignored(self):
        f = [freq("851.0125")]
        self.write("a-county", [
            licence("WQAA1", [loc(1, 40.0)], f, licensee="EXAMPLE UNIVERSITY"),
            licence("WQAA2", [loc(1, 40.0)], f, trunked=False),
            licence("WQAA3", [loc(1, 40.0)], f, expires="2027-01-03"),
        ])
        self.assertEqual(self.run_refresh(), ("same", "0 -> 0 sites"))

    def test_merges_one_tower_and_records_each_county(self):
        self.write("a-county", [
            licence("WQAA1", [loc(1, 40.0)], [freq("851.0125")]),
            licence("WQAA2", [loc(1, 40.001)], [freq("852.0125")]),
        ])
        self.write("b-county", [licence("WQAA1", [loc(2, 41.0)], [freq("851.0125", 2)])])
        self.run_refresh()
        a, b = self.system["sites"]
        self.assertEqual((a["county"], b["county"]), ("a-county", "b-county"))
        self.assertEqual(a["frequencies"], [851_012_500, 852_012_500])
        self.assertIn("callsigns WQAA1, WQAA2.", a["provenance"][0]["notes"])
        self.assertEqual(b["name"], "St. Mary's (WQAA1, location 2)")

    def test_towers_across_the_state_line_are_kept_without_a_county(self):
        self.write("a-county", [licence("WQAA1", [loc(1, 40.0)], [freq("851.0125")])])
        self.write("z-county", [
            licence("WQAA1", [loc(2, 41.0)], [freq("851.0125", 2)]),
            licence("WQZZ9", [loc(1, 42.0)], [freq("851.0125")]),
        ], region="us-pa")
        self.run_refresh()
        self.assertEqual([s.get("county") for s in self.system["sites"]], ["a-county", None])

    def test_unchanged_sites_keep_their_dates_and_other_sources_are_kept(self):
        other = {"id": "hq", "name": "HQ", "provenance": [{"source_id": "us-state-gov"}]}
        self.system["sites"] = [other]
        rows = [licence("WQAA1", [loc(1, 40.0)], [freq("851.0125")])]
        self.write("a-county", rows)
        self.run_refresh()
        first = copy.deepcopy(self.system["sites"])
        self.assertEqual(first[0], other)
        self.write("a-county", rows, as_of="2027-01-10")
        self.assertEqual(self.run_refresh()[0], "same")
        self.assertEqual(self.system["sites"], first)
        rows[0]["frequencies"].append(freq("852.0125"))
        self.write("a-county", rows, as_of="2027-01-10")
        self.assertEqual(self.run_refresh()[0], "changed")
        self.assertEqual(self.system["sites"][1]["provenance"][0]["observed_at"], "2027-01-10")

    def test_large_swings_are_held_back(self):
        def rows(n):
            return [licence(f"WQ{i:03}", [loc(1, 38 + i / 50)], [freq("851.0125")]) for i in range(n)]

        self.write("a-county", rows(40))
        self.run_refresh()
        before = copy.deepcopy(self.system["sites"])
        for n in (0, 20, 60):
            self.write("a-county", rows(n))
            self.assertEqual(self.run_refresh()[0], "held", n)
            self.assertEqual(self.system["sites"], before)
        self.write("a-county", rows(38))
        self.assertEqual(self.run_refresh(), ("changed", "40 -> 38 sites"))

    def test_misplaced_coordinates_are_ignored(self):
        self.write("a-county", [licence("WQAA1", [loc(1, 40.0)], [freq("851.0125")])])
        self.run_refresh()
        self.write("a-county", [licence("WQAA1", [loc(1, 40.0), loc(2, 10.0)], [freq("851.0125"), freq("851.0125", 2)])])
        status, message = self.run_refresh()
        self.assertEqual(status, "same")
        self.assertIn("WQAA1 location 2", message)

    def test_fails_when_most_systems_are_held(self):
        site = {"id": "x", "name": "X", "lat": 40.0, "lon": -80.0, "provenance": [{"source_id": "fcc-uls"}]}
        systems = self.dir / "systems" / "us-oh"
        systems.mkdir(parents=True)
        (systems / "x.json").write_text(json.dumps({**self.system, "sites": [site]}), encoding="utf-8")
        config = self.dir / "config.json"
        config.write_text('{"us-oh/x": {}}', encoding="utf-8")
        with contextlib.redirect_stdout(io.StringIO()):
            code = ls.main([str(self.dir), "--systems", str(systems.parent), "--config", str(config)])
        self.assertEqual(code, 1)

    def test_listed_systems_exist_and_name_their_licence_holders(self):
        root = Path(__file__).resolve().parents[2] / "data/seed/systems"
        for key in json.loads(ls.CONFIG.read_text(encoding="utf-8")):
            system = json.loads((root / f"{key}.json").read_text(encoding="utf-8"))
            self.assertTrue(system["license_holders"], key)


if __name__ == "__main__":
    unittest.main()
