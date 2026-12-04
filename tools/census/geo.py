"""Builds data/geo/ (ZIP and place lookup, state and county map outlines) from four US Census
Bureau files (public domain). Standard library only; run from the repository root:

    python tools/census/geo.py [cache dir] [out dir]

Defaults: cache = .cache/census (git-ignored), out = data/geo. Missing files are downloaded into
the cache first; existing ones are reused. Output:
  zip/<first 3 digits>.json   {"43215": [["39049", 99.8], ...]}  ZCTA -> counties, % of land area
  places/<2 letters>.json     [["Columbus city", "OH", "39049"], ...]  county holding the
                              place's internal point; keyed by the normalized name's first letters
  map/us.json                 national state outlines (Alaska, Hawaii, Puerto Rico inset)
  map/us-<st>.json            county outlines for one state or territory
County outlines are the 2020 file so their codes match the 2020 ZCTA file and the directory
(Connecticut replaced its counties with planning regions in 2022).
"""
import io, json, math, os, re, struct, sys, time, unicodedata, urllib.request, zipfile

FILES = {
    "zcta": "https://www2.census.gov/geo/docs/maps-data/data/rel2020/zcta520/tab20_zcta520_county20_natl.txt",
    "places": "https://www2.census.gov/geo/docs/maps-data/data/gazetteer/2024_Gazetteer/2024_Gaz_place_national.zip",
    "counties": "https://www2.census.gov/geo/tiger/GENZ2020/shp/cb_2020_us_county_20m.zip",
    "states": "https://www2.census.gov/geo/tiger/GENZ2023/shp/cb_2023_us_state_20m.zip",
}
FIPS_ST = {"01":"AL","02":"AK","04":"AZ","05":"AR","06":"CA","08":"CO","09":"CT","10":"DE","11":"DC","12":"FL","13":"GA","15":"HI","16":"ID","17":"IL","18":"IN","19":"IA","20":"KS","21":"KY","22":"LA","23":"ME","24":"MD","25":"MA","26":"MI","27":"MN","28":"MS","29":"MO","30":"MT","31":"NE","32":"NV","33":"NH","34":"NJ","35":"NM","36":"NY","37":"NC","38":"ND","39":"OH","40":"OK","41":"OR","42":"PA","44":"RI","45":"SC","46":"SD","47":"TN","48":"TX","49":"UT","50":"VT","51":"VA","53":"WA","54":"WV","55":"WI","56":"WY","60":"AS","66":"GU","69":"MP","72":"PR","78":"VI"}

def fetch(cache, key):
    url = FILES[key]; path = os.path.join(cache, url.rsplit("/", 1)[1])
    if os.path.exists(path) and os.path.getsize(path) > 0:
        return path
    os.makedirs(cache, exist_ok=True)
    for attempt in range(5):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (geo build script)"})
            with urllib.request.urlopen(req, timeout=300) as r, open(path + ".part", "wb") as f:
                f.write(r.read())
            os.replace(path + ".part", path)
            print(f"downloaded {os.path.basename(path)} ({os.path.getsize(path):,} bytes)")
            return path
        except OSError as e:
            print(f"retry {attempt + 1} for {os.path.basename(path)}: {e}"); time.sleep(3 * (attempt + 1))
    sys.exit(f"could not download {url}")

def norm(s):
    s = unicodedata.normalize("NFKD", s).encode("ascii", "ignore").decode().lower()
    return re.sub(r"[^a-z0-9]+", " ", s).strip()

def write(path, obj):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        json.dump(obj, f, separators=(",", ":"), ensure_ascii=False); f.write("\n")

# ---- shapefile (polygons) and dBASE reader ----
def read_shp(zpath):
    z = zipfile.ZipFile(zpath)
    name = [n for n in z.namelist() if n.endswith(".shp")][0][:-4]
    shp, dbf = z.read(name + ".shp"), z.read(name + ".dbf")
    n, hlen, rlen = struct.unpack("<IHH", dbf[4:12])
    fields, off = [], 32
    while dbf[off] != 0x0D:
        fields.append((dbf[off:off + 11].split(b"\0")[0].decode(), dbf[off + 16])); off += 32
    recs = []
    for i in range(n):
        r, pos, row = dbf[hlen + i * rlen: hlen + (i + 1) * rlen], 1, {}
        for fname, flen in fields:
            row[fname] = r[pos:pos + flen].decode("utf-8", "replace").strip(); pos += flen
        recs.append(row)
    shapes, off = [], 100
    while off < len(shp):
        _, clen = struct.unpack(">II", shp[off:off + 8]); body = shp[off + 8: off + 8 + clen * 2]; off += 8 + clen * 2
        if struct.unpack("<i", body[:4])[0] != 5:
            shapes.append([]); continue
        nparts, npts = struct.unpack("<ii", body[36:44])
        parts = list(struct.unpack(f"<{nparts}i", body[44:44 + 4 * nparts])) + [npts]
        pts = struct.unpack(f"<{2 * npts}d", body[44 + 4 * nparts: 44 + 4 * nparts + 16 * npts])
        shapes.append([[(pts[2 * k], pts[2 * k + 1]) for k in range(parts[j], parts[j + 1])] for j in range(nparts)])
    return list(zip(recs, shapes))

# ---- projection: Albers equal-area conic, then a linear fit into a box ----
def albers(lon0, lat0, p1, p2):
    r = math.radians; n = (math.sin(r(p1)) + math.sin(r(p2))) / 2; c = math.cos(r(p1)) ** 2 + 2 * n * math.sin(r(p1))
    rho0 = math.sqrt(c - 2 * n * math.sin(r(lat0))) / n
    def f(lon, lat):
        if lon > 0: lon -= 360  # Aleutians across the antimeridian
        rho = math.sqrt(max(c - 2 * n * math.sin(r(lat)), 0)) / n; t = n * r(lon - lon0)
        return rho * math.sin(t), -(rho0 - rho * math.cos(t))
    return f
CONUS = albers(-96, 37.5, 29.5, 45.5)
PROJ = {"AK": albers(-154, 50, 55, 65), "HI": albers(-157, 3, 8, 18), "PR": albers(-66.4, 18.2, 17.5, 18.8)}

def fit(rings_by_key, box, pad=0.0):
    xs = [x for rs in rings_by_key.values() for r in rs for x, _ in r]; ys = [y for rs in rings_by_key.values() for r in rs for _, y in r]
    x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys); bx, by, bw, bh = box
    s = min((bw - 2 * pad) / (x1 - x0), (bh - 2 * pad) / (y1 - y0))
    ox, oy = bx + (bw - s * (x1 - x0)) / 2, by + (bh - s * (y1 - y0)) / 2
    return {k: [[(ox + (x - x0) * s, oy + (y - y0) * s) for x, y in r] for r in rs] for k, rs in rings_by_key.items()}

def dp(pts, tol):
    if len(pts) < 3: return pts
    keep = [False] * len(pts); keep[0] = keep[-1] = True; stack = [(0, len(pts) - 1)]
    while stack:
        a, b = stack.pop(); (ax, ay), (bx, by) = pts[a], pts[b]; dx, dy = bx - ax, by - ay; L = math.hypot(dx, dy) or 1e-9
        best, idx = 0, -1
        for i in range(a + 1, b):
            d = abs(dy * (pts[i][0] - ax) - dx * (pts[i][1] - ay)) / L
            if d > best: best, idx = d, i
        if best > tol: keep[idx] = True; stack += [(a, idx), (idx, b)]
    return [p for p, k in zip(pts, keep) if k]

def dp_ring(r, tol):
    """Closed rings start and end on one point; simplify the two halves split at the farthest vertex."""
    if len(r) < 4: return r
    k = max(range(len(r)), key=lambda i: (r[i][0] - r[0][0]) ** 2 + (r[i][1] - r[0][1]) ** 2)
    return dp(r[:k + 1], tol) + dp(r[k:], tol)[1:]

def path(rings, tol=0.35, min_area=0.6):
    out = []
    for r in rings:
        r = dp_ring(r, tol); q = []
        for x, y in r:
            p = (round(x, 1), round(y, 1))
            if not q or p != q[-1]: q.append(p)
        if len(q) < 3: continue
        area = abs(sum(q[i][0] * q[i - 1][1] - q[i - 1][0] * q[i][1] for i in range(len(q)))) / 2
        if area < min_area: continue
        seg = [f"M{q[0][0]:g} {q[0][1]:g}"] + [f"l{round(q[i][0] - q[i - 1][0], 1):g} {round(q[i][1] - q[i - 1][1], 1):g}" for i in range(1, len(q))]
        out.append("".join(seg) + "z")
    return "".join(out)

def label_point(rings):
    big = max(rings, key=lambda r: abs(sum(r[i][0] * r[i - 1][1] - r[i - 1][0] * r[i][1] for i in range(len(r)))))
    xs, ys = [x for x, _ in big], [y for _, y in big]
    area = abs(sum(big[i][0] * big[i - 1][1] - big[i - 1][0] * big[i][1] for i in range(len(big)))) / 2
    return round((min(xs) + max(xs)) / 2, 1), round((min(ys) + max(ys)) / 2, 1), area

def project(st, rings):
    f = PROJ.get(st, CONUS); return [[f(x, y) for x, y in r] for r in rings]

def inside(pt, rings):
    x, y, c = pt[0], pt[1], False
    for r in rings:
        j = len(r) - 1
        for i in range(len(r)):
            (xi, yi), (xj, yj) = r[i], r[j]
            if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi: c = not c
            j = i
    return c

def main():
    cache = sys.argv[1] if len(sys.argv) > 1 else os.path.join(".cache", "census")
    out = sys.argv[2] if len(sys.argv) > 2 else os.path.join("data", "geo")
    paths = {k: fetch(cache, k) for k in FILES}

    # ZIP (ZCTA) -> counties by share of the ZCTA's land area
    zips = {}
    with open(paths["zcta"], encoding="utf-8-sig") as f:
        head = f.readline().rstrip("\n").split("|"); ix = {h: i for i, h in enumerate(head)}
        for line in f:
            c = line.rstrip("\n").split("|"); z = c[ix["GEOID_ZCTA5_20"]]
            if not z: continue
            zips.setdefault(z, {}).setdefault(c[ix["GEOID_COUNTY_20"]], [0, 0])
            zips[z][c[ix["GEOID_COUNTY_20"]]][0] += int(c[ix["AREALAND_PART"]] or 0)
            zips[z][c[ix["GEOID_COUNTY_20"]]][1] += int(c[ix["AREAWATER_PART"]] or 0)
    shards = {}
    for z, cs in zips.items():
        tot = sum(a for a, _ in cs.values()) or sum(w for _, w in cs.values()) or 1
        rows = sorted(([k, round(100 * (a or w) / tot, 1)] for k, (a, w) in cs.items()), key=lambda r: -r[1])
        shards.setdefault(z[:3], {})[z] = [r for r in rows if r[1] >= 0.1] or rows[:1]
    for p, d in shards.items(): write(os.path.join(out, "zip", f"{p}.json"), dict(sorted(d.items())))
    print(f"zip: {len(zips):,} ZCTAs in {len(shards)} files")

    # Counties (geometry in lon/lat) for point-in-county and maps
    counties = [(r["GEOID"], r.get("STUSPS") or FIPS_ST[r["STATEFP"]], s) for r, s in read_shp(paths["counties"]) if s]
    bbox = {g: (min(x for r in s for x, _ in r), min(y for r in s for _, y in r), max(x for r in s for x, _ in r), max(y for r in s for _, y in r)) for g, _, s in counties}
    by_state = {}
    for g, st, s in counties: by_state.setdefault(st, []).append((g, s))

    # Places -> county holding the internal point
    z = zipfile.ZipFile(paths["places"]); txt = z.read(z.namelist()[0]).decode("utf-8")
    lines = txt.splitlines(); head = [h.strip() for h in lines[0].split("\t")]; ix = {h: i for i, h in enumerate(head)}
    pl, miss = {}, 0
    for line in lines[1:]:
        c = [v.strip() for v in line.split("\t")]
        if len(c) < len(head): continue
        st, name, lat, lon = c[ix["USPS"]], c[ix["NAME"]], float(c[ix["INTPTLAT"]]), float(c[ix["INTPTLONG"]])
        fips = next((g for g, s in by_state.get(st, []) if bbox[g][0] <= lon <= bbox[g][2] and bbox[g][1] <= lat <= bbox[g][3] and inside((lon, lat), s)), None)
        if not fips:  # coastal points just outside the generalized outline: nearest box centre in the state
            fips = min(by_state.get(st, [("", [])]), key=lambda gs: (bbox[gs[0]][0] + bbox[gs[0]][2] - 2 * lon) ** 2 + (bbox[gs[0]][1] + bbox[gs[0]][3] - 2 * lat) ** 2 if gs[0] else 0)[0]; miss += 1
        if not fips: continue
        key = norm(name)[:2].ljust(2, "_").replace(" ", "_")
        pl.setdefault(key, []).append([name, st, fips])
    for k, rows in pl.items(): write(os.path.join(out, "places", f"{k}.json"), sorted(rows))
    print(f"places: {sum(map(len, pl.values())):,} in {len(pl)} files ({miss} matched to the nearest county)")

    # National state map, with insets
    states = {r["STUSPS"]: s for r, s in read_shp(paths["states"]) if s}
    conus = fit({k: project(k, s) for k, s in states.items() if k not in ("AK", "HI", "PR")}, (0, 0, 960, 600), 6)
    ak = fit({"AK": project("AK", states["AK"])}, (8, 430, 230, 165))
    hi = fit({"HI": project("HI", states["HI"])}, (245, 520, 120, 75))
    pr = fit({"PR": project("PR", states["PR"])}, (850, 560, 70, 32))
    allp = {**conus, **ak, **hi, **pr}
    m = {"viewBox": "0 0 960 600", "states": {}}
    for k, rings in sorted(allp.items()):
        x, y, a = label_point(rings)
        m["states"][k] = {"d": path(rings, 0.3, 0.3), "label": [x, y] if a > 900 else None}
    write(os.path.join(out, "map", "us.json"), m)

    # County map per state
    for st, items in by_state.items():
        proj = fit({g: project(st, s) for g, s in items}, (0, 0, 800, 560), 4)
        tol = 0.25 if len(items) < 120 else 0.35
        write(os.path.join(out, "map", f"us-{st.lower()}.json"), {"viewBox": "0 0 800 560", "counties": {g: path(rings, tol, 0.15) for g, rings in sorted(proj.items())}})
    print(f"maps: national + {len(by_state)} state county maps")

if __name__ == "__main__":
    main()
