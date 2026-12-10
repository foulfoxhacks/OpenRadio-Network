import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import import_talkgroups as it  # noqa: E402

RIGHTS = "\n".join(["- [X] a", "- [X] b", "- [X] c"])


def body(tgs, system="https://openradio.example/systems/test-sys/", method="Monitored on my own receiver",
         doc="_No response_", observed="2026-12-01", rights=RIGHTS):
    return (f"### System\n\n{system}\n\n### Talkgroups\n\n```text\n{tgs}\n```\n\n### How you know\n\n{method}\n\n"
            f"### Official document URL\n\n{doc}\n\n### Date observed (YYYY-MM-DD)\n\n{observed}\n\n"
            f"### Notes\n\n_No response_\n\n### Rights\n\n{rights}\n")


class Importer(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.seed = Path(self.tmp.name)
        (self.seed / "systems/us-oh").mkdir(parents=True)
        (self.seed / "regions/us-oh").mkdir(parents=True)
        (self.seed / "regions/us-oh/counties.json").write_text(
            json.dumps({"counties": [{"slug": "franklin-county"}]}), encoding="utf-8")
        self.sys = {"id": "us-oh-test-sys", "slug": "test-sys", "region": "US-OH", "talkgroups": []}
        (self.seed / "systems/us-oh/test-sys.json").write_text(json.dumps(self.sys), encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def run_one(self, b, author="alice", url="https://github.com/x/y/issues/1"):
        path, system, rows, observed, doc = it.parse(b, self.seed)
        res = it.apply(system, rows, observed, doc, author, url, "2026-12-10")
        path.write_text(json.dumps(system), encoding="utf-8")
        return system, res

    def test_new_talkgroups_are_unverified_and_credited(self):
        system, (added, confirmed, conflicts) = self.run_one(
            body("41005 | FCSO Dispatch | Sheriff dispatch | Law Dispatch | franklin-county | no\n2271 | LPS-1 | | | | yes"))
        self.assertEqual((added, confirmed, conflicts), ([41005, 2271], [], []))
        tg = {t["id"]: t for t in system["talkgroups"]}
        self.assertEqual(tg[41005]["verification"], "unverified")
        self.assertEqual(tg[41005]["county"], "franklin-county")
        self.assertTrue(tg[2271]["encrypted"])
        self.assertNotIn("description", tg[2271])
        p = tg[41005]["provenance"][0]
        self.assertEqual((p["source_id"], p["contributor"], p["observed_at"]), ("openradio-community", "alice", "2026-12-01"))
        self.assertEqual([t["id"] for t in system["talkgroups"]], [2271, 41005])

    def test_second_contributor_confirms_and_conflicts_are_not_applied(self):
        self.run_one(body("41005 | FCSO Dispatch"))
        system, (added, confirmed, conflicts) = self.run_one(body("41005 | fcso dispatch\n2271 | LPS-1"), author="bob")
        self.assertEqual((added, confirmed), ([2271], [41005]))
        tg = {t["id"]: t for t in system["talkgroups"]}
        self.assertEqual(tg[41005]["verification"], "community_confirmed")
        self.assertEqual(len(tg[41005]["provenance"]), 2)
        _, (_, _, conflicts) = self.run_one(body("41005 | Other Tag"), author="carol")
        self.assertEqual(len(conflicts), 1)
        _, (_, confirmed, conflicts) = self.run_one(body("2271 | LPS-1"), author="bob")
        self.assertEqual((confirmed, len(conflicts)), ([], 1))

    def test_rejections(self):
        bad = [
            body("1 | A", rights="- [X] a\n- [ ] b\n- [X] c"),
            body("1 | A", system="https://openradio.example/systems/nope/"),
            body("70000 | A"),
            body("5 | A | | | delaware-county"),
            body("5 | A | | | | maybe"),
            body("5 | A", observed="2999-01-01"),
            body("5 | A", observed="yesterday"),
            body("5 | A", method="Listed in an official agency document (link it below)"),
            body("5 | Copied from RadioReference"),
            body(""),
        ]
        for b in bad:
            with self.assertRaises(it.Rejected, msg=b):
                it.parse(b, self.seed)

    def test_official_document_needs_https_and_is_cited(self):
        b = body("5 | A", method="Listed in an official agency document (link it below)",
                 doc="https://agency.example.gov/plan.pdf")
        system, (added, _, _) = self.run_one(b)
        self.assertEqual(added, [5])
        self.assertIn("https://agency.example.gov/plan.pdf", system["talkgroups"][0]["provenance"][0]["notes"])


if __name__ == "__main__":
    unittest.main()
