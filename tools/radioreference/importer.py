"""Stage missing P25 talkgroups for explicitly mapped OpenRadio systems."""
import argparse
import datetime as dt
import http.client
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
REGISTRY = ROOT / "data/seed/sources/registry.json"
SOURCE = "radioreference-api"
HOST = "api.radioreference.com"
NS = f"http://{HOST}/soap2"
SOAP = "http://schemas.xmlsoap.org/soap/envelope/"
LIMIT = 16 * 1024 * 1024


class ImportErrorDetail(Exception):
    """Operator-facing error without raw service responses or credentials."""


def credentials():
    names = {"appKey": "RR_APP_KEY", "username": "RR_USERNAME", "password": "RR_PASSWORD"}
    missing = [v for v in names.values() if not os.environ.get(v)]
    if missing:
        raise ImportErrorDetail("Missing sandbox secrets: " + ", ".join(missing))
    return {k: os.environ[v] for k, v in names.items()}


def soap(method, params, auth):
    envelope = ET.Element(f"{{{SOAP}}}Envelope")
    call = ET.SubElement(ET.SubElement(envelope, f"{{{SOAP}}}Body"), f"{{{NS}}}{method}")
    call.set(f"{{{SOAP}}}encodingStyle", "http://schemas.xmlsoap.org/soap/encoding/")
    for key, value in params.items():
        ET.SubElement(call, key).text = str(value)
    info = ET.SubElement(call, "authInfo")
    for key, value in {**auth, "version": "1.0"}.items():
        ET.SubElement(info, key).text = value
    conn = http.client.HTTPSConnection(HOST, timeout=30)
    try:
        conn.request("POST", "/soap2/index.php", ET.tostring(envelope, encoding="utf-8"),
                     {"Content-Type": "text/xml; charset=utf-8", "SOAPAction": f'"{NS}#{method}"'})
        response = conn.getresponse()
        if response.status != 200:
            raise ImportErrorDetail(f"{method}: HTTP {response.status}; no batch committed")
        raw = response.read(LIMIT + 1)
    finally:
        conn.close()
    if len(raw) > LIMIT:
        raise ImportErrorDetail("SOAP response exceeds size limit")
    body = ET.fromstring(raw).find(f"{{{SOAP}}}Body")
    value = None if body is None else body.find(f"{{{NS}}}{method}Response/return")
    if value is None or value.get("href") or value.get("{http://www.w3.org/2001/XMLSchema-instance}nil") in ("1", "true"):
        raise ImportErrorDetail(f"{method}: SOAP fault or unsupported response")
    return value


def validate_policy(policy):
    fields = set(policy["permitted_fields"])
    grant = policy["authorization"]
    if not (grant.get("status") == "granted" and grant.get("evidence") and grant.get("scope")
            and policy["storage_permitted"] is True and not policy.get("revoked")
            and policy["class"] == "licensed" and policy["acquisition"] == "api"
            and policy.get("license") and policy.get("retention_days") is None
            and ("*" in fields or {"system_id", "talkgroup", "alpha_tag"} <= fields)
            and isinstance(policy["rate_limit_per_minute"], int) and policy["rate_limit_per_minute"] > 0):
        raise ImportErrorDetail("RadioReference registry does not authorize this staging operation")


def gate():
    policy = next(p for p in json.loads(REGISTRY.read_text()) if p["id"] == SOURCE)
    validate_policy(policy)
    today = dt.datetime.now(dt.UTC).date().isoformat()
    check = subprocess.run(["cargo", "run", "--quiet", "--locked", "-p", "openradio-policy",
                            "--", str(REGISTRY), today], cwd=ROOT, capture_output=True, text=True)
    if check.returncode or not any(line.split()[:1] == [SOURCE] and line.endswith(" ADMITTED")
                                   for line in check.stdout.splitlines()):
        raise ImportErrorDetail("OpenRadio source policy check did not admit RadioReference")
    return policy


def load_system(system_id):
    for path in (ROOT / "data/seed/systems").rglob("*.json"):
        system = json.loads(path.read_text())
        if system["id"] == system_id and system["protocol"] == "p25":
            return system
    raise ImportErrorDetail("Unknown OpenRadio P25 system ID")


def prepare(value, existing):
    rows = {}
    for item in value:
        number = int(item.findtext("tgDec") or 0)
        tag = (item.findtext("tgAlpha") or "").strip()
        if not 1 <= number <= 65535 or not tag:
            raise ImportErrorDetail("Invalid talkgroup record")
        if number in rows and rows[number] != tag:
            raise ImportErrorDetail("Conflicting tags for a single provider talkgroup")
        rows[number] = tag
    conflicts = sum(n in existing and existing[n] != tag for n, tag in rows.items())
    return [(n, tag) for n, tag in rows.items() if n not in existing], conflicts


def stage(db, system, sid, fetch, observed):
    """Commit candidates and checkpoint together; retries skip completed systems."""
    db.execute("""CREATE TABLE IF NOT EXISTS batches (
        openradio_id TEXT PRIMARY KEY, rr_sid INTEGER UNIQUE, observed TEXT, source TEXT)""")
    db.execute("""CREATE TABLE IF NOT EXISTS candidates (
        openradio_id TEXT, talkgroup INTEGER, alpha_tag TEXT,
        PRIMARY KEY(openradio_id,talkgroup))""")
    done = db.execute("SELECT openradio_id, rr_sid FROM batches WHERE openradio_id=? OR rr_sid=?",
                      (system["id"], sid)).fetchall()
    if done == [(system["id"], sid)]:
        return "Already staged"
    if done:
        raise ImportErrorDetail("Checkpoint conflicts with requested system mapping")
    rows, conflicts = prepare(fetch(sid), {t["id"]: t["alpha_tag"] for t in system["talkgroups"]})
    with db:
        db.execute("INSERT INTO batches VALUES (?,?,?,?)", (system["id"], sid, observed, SOURCE))
        db.executemany("INSERT INTO candidates VALUES (?,?,?)", [(system["id"], *r) for r in rows])
    return f"Staged {len(rows)} missing talkgroups; preserved {conflicts} conflicting local tags"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check-auth", help="Make one getUserData call; print no account data")
    cmd = commands.add_parser("stage", help="Stage candidates outside the checkout")
    output = cmd.add_mutually_exclusive_group(required=True)
    output.add_argument("--db", type=Path)
    output.add_argument("--dry-run", action="store_true", help="Compare in memory and discard")
    cmd.add_argument("--map", nargs=2, action="append", metavar=("RR_SID", "OPENRADIO_ID"), required=True)
    args = parser.parse_args()
    if args.command == "check-auth":
        if not (soap("getUserData", {}, credentials()).findtext("username") or "").strip():
            raise ImportErrorDetail("Missing username in getUserData response")
        print("RadioReference authentication succeeded")
        return
    policy = gate()
    auth = credentials()
    path = args.db.resolve() if args.db else None
    if path and (path.is_relative_to(ROOT) or not path.parent.is_dir() or path.parent.stat().st_mode & 0o077):
        raise ImportErrorDetail("Choose a database outside the checkout in a private directory (0700)")
    os.umask(0o077)
    mappings = [(int(sid), load_system(name)) for sid, name in args.map]
    if any(n <= 0 for n, _ in mappings):
        raise ImportErrorDetail("Expected a positive RadioReference system ID")
    db = sqlite3.connect(path or ":memory:")
    try:
        def fetch(sid):
            time.sleep(60 / policy["rate_limit_per_minute"])
            return soap("getTrsTalkgroups", {"sid": sid, "tgCid": 0, "tgTag": 0, "tgDec": 0}, auth)
        for sid, system in mappings:
            print(stage(db, system, sid, fetch, dt.datetime.now(dt.UTC).isoformat()))
    finally:
        db.close()


if __name__ == "__main__":
    try:
        main()
    except ImportErrorDetail as exc:
        sys.exit(str(exc))
    except (OSError, http.client.HTTPException, ET.ParseError, sqlite3.Error, ValueError, KeyError, StopIteration) as exc:
        sys.exit(f"Import stopped ({type(exc).__name__}); completed batches can be resumed")
