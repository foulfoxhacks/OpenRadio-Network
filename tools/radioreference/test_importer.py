import json
import sqlite3
import unittest
import xml.etree.ElementTree as ET
from unittest.mock import patch
import importer as rr


def groups(*rows):
    result = ET.Element("return")
    for dec, tag in rows:
        item = ET.SubElement(result, "item")
        ET.SubElement(item, "tgDec").text = str(dec)
        ET.SubElement(item, "tgAlpha").text = tag
    return result


class BatchTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.system = {"id": "fixture", "talkgroups": [{"id": 3, "alpha_tag": "Local"}]}

    def run_batch(self, rows):
        return rr.stage(self.db, self.system, 123, lambda _: rows, "2026-12-06")

    def test_preserves_local_edits_and_resumes(self):
        self.assertIn("1 conflicting", self.run_batch(groups((3, "Provider"), (4, "New"), (4, "New"))))
        self.assertEqual([("fixture", 4, "New")], list(self.db.execute("SELECT * FROM candidates")))
        self.assertEqual("Already staged", rr.stage(self.db, self.system, 123, self.fail, "later"))
        with self.assertRaises(rr.ImportErrorDetail):
            rr.stage(self.db, self.system, 456, self.fail, "later")

    def test_malformed_batch_can_be_retried(self):
        with self.assertRaises(rr.ImportErrorDetail):
            self.run_batch(groups((4, "OK"), (70000, "Bad")))
        self.assertFalse(list(self.db.execute("SELECT * FROM batches")))
        self.assertIn("Staged 1", self.run_batch(groups((4, "OK"))))

    def test_transaction_rolls_back_if_write_fails(self):
        self.run_batch(groups())
        self.db.execute("DELETE FROM batches")
        self.db.execute("CREATE TRIGGER fail BEFORE INSERT ON candidates BEGIN SELECT RAISE(ABORT,'failed'); END")
        self.db.commit()
        with self.assertRaises(sqlite3.IntegrityError):
            self.run_batch(groups((4, "Example")))
        self.assertFalse(list(self.db.execute("SELECT * FROM batches")))

    def test_conflicting_duplicate_is_not_committed(self):
        with self.assertRaises(rr.ImportErrorDetail):
            self.run_batch(groups((3, "One"), (3, "Two")))
        self.assertFalse(list(self.db.execute("SELECT * FROM candidates")))


class GateTests(unittest.TestCase):
    def test_no_request_or_db_when_registry_blocks(self):
        with patch("sys.argv", ["importer", "stage", "--dry-run", "--map", "1", "fixture"]), \
                patch.object(rr, "credentials") as credentials, patch.object(rr.sqlite3, "connect") as db:
            with self.assertRaisesRegex(rr.ImportErrorDetail, "registry"):
                rr.main()
            credentials.assert_not_called()
            db.assert_not_called()

    def test_field_and_retention_controls(self):
        policy = next(p for p in json.loads(rr.REGISTRY.read_text()) if p["id"] == rr.SOURCE)
        allowed = dict(policy, storage_permitted=True, retention_days=None, license="test",
                       authorization={"status": "granted", "scope": "fixture", "evidence": "fixture"})
        rr.validate_policy(allowed)
        for change in ({"permitted_fields": ["system_id"]}, {"revoked": True}, {"retention_days": 1},
                       {"rate_limit_per_minute": 0}, {"storage_permitted": False}):
            with self.subTest(change=change), self.assertRaises(rr.ImportErrorDetail):
                rr.validate_policy({**allowed, **change})


class TransportTests(unittest.TestCase):
    @patch("importer.http.client.HTTPSConnection")
    def test_auth_check_uses_tls_and_escapes_xml(self, connect):
        response = connect.return_value.getresponse.return_value
        response.status = 200
        response.read.return_value = f'<s:Envelope xmlns:s="{rr.SOAP}"><s:Body><r:getUserDataResponse xmlns:r="{rr.NS}"><return><username>sample</username></return></r:getUserDataResponse></s:Body></s:Envelope>'.encode()
        fake = {"RR_APP_KEY": "a&b", "RR_USERNAME": "sample", "RR_PASSWORD": "<fixture>"}
        with patch.dict("os.environ", fake, clear=True), patch("sys.argv", ["importer", "check-auth"]), patch("builtins.print") as log:
            rr.main()
        log.assert_called_once_with("RadioReference authentication succeeded")
        connect.assert_called_once_with("api.radioreference.com", timeout=30)
        method, path, raw, headers = connect.return_value.request.call_args.args
        self.assertEqual((method, path), ("POST", "/soap2/index.php"))
        self.assertEqual(headers["SOAPAction"], f'"{rr.NS}#getUserData"')
        info = ET.fromstring(raw).find(f"{{{rr.SOAP}}}Body/{{{rr.NS}}}getUserData/authInfo")
        self.assertEqual(info.findtext("password"), "<fixture>")
        self.assertEqual(info.findtext("appKey"), "a&b")

    @patch("importer.http.client.HTTPSConnection")
    def test_rejection_does_not_echo_response(self, connect):
        response = connect.return_value.getresponse.return_value
        response.status = 403
        with self.assertRaisesRegex(rr.ImportErrorDetail, "HTTP 403"):
            rr.soap("getUserData", {}, {})
        response.read.assert_not_called()

    @patch("importer.http.client.HTTPSConnection")
    def test_success_status_with_fault_is_failure(self, connect):
        response = connect.return_value.getresponse.return_value
        response.status = 200
        response.read.return_value = f'<s:Envelope xmlns:s="{rr.SOAP}"><s:Body><s:Fault/></s:Body></s:Envelope>'.encode()
        with self.assertRaisesRegex(rr.ImportErrorDetail, "SOAP fault"):
            rr.soap("getUserData", {}, {})


class LiveTests(unittest.TestCase):
    @unittest.skipUnless(rr.os.getenv("RR_RUN_LIVE") == "1", "set RR_RUN_LIVE=1 for the credential check")
    def test_authenticated_user(self):
        with patch("sys.argv", ["importer", "check-auth"]):
            rr.main()
