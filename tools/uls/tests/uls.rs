//! Synthetic rows in the FCC column layout (not real licences).
use openradio_uls::{TRUNKED, Tables, by_county, mhz};
use std::collections::HashMap;

struct Mem(HashMap<&'static str, String>);
impl Tables for Mem {
    fn open(&self, t: &str) -> std::io::Result<Box<dyn std::io::BufRead + '_>> {
        Ok(Box::new(self.0.get(t).map_or(&b""[..], |s| s.as_bytes())))
    }
}

fn row(kind: &str, cols: &[(usize, &str)], width: usize) -> String {
    let mut v = vec![""; width];
    v[0] = kind;
    for (i, s) in cols {
        v[*i] = s;
    }
    v.join("|")
}

#[test]
fn keeps_active_entity_land_mobile_services_and_drops_individuals() {
    let hd = [
        row(
            "HD",
            &[
                (1, "1"),
                (4, "TEST1"),
                (5, "A"),
                (6, "PW"),
                (7, "01/02/2020"),
                (8, "01/02/2030"),
            ],
            59,
        ),
        row("HD", &[(1, "2"), (4, "TEST2"), (5, "A"), (6, "YW")], 59),
        row("HD", &[(1, "3"), (4, "TEST3"), (5, "E"), (6, "PW")], 59), // expired
        row("HD", &[(1, "4"), (4, "TEST4"), (5, "A"), (6, "IG")], 59), // industrial/business conventional
        row("HD", &[(1, "5"), (4, "TEST5"), (5, "A"), (6, "PW")], 59), // individual
    ]
    .join("\r\n");
    let en = [
        row(
            "EN",
            &[(1, "1"), (5, "L"), (7, "EXAMPLE COUNTY SHERIFF")],
            30,
        ),
        row("EN", &[(1, "2"), (5, "L"), (7, "EXAMPLE CITY")], 30),
        row(
            "EN",
            &[(1, "4"), (5, "L"), (7, "EXAMPLE INDUSTRIAL COMPANY")],
            30,
        ),
        row("EN", &[(1, "5"), (5, "L"), (7, "A PERSON"), (23, "I")], 30),
    ]
    .join("\r\n");
    let lo = [
        row(
            "LO",
            &[
                (1, "1"),
                (8, "1"),
                (12, "SOMEWHERE"),
                (13, "LOGAN"),
                (14, "OH"),
                (19, "40"),
                (20, "30"),
                (21, "0.0"),
                (22, "N"),
                (23, "83"),
                (24, "45"),
                (25, "0.0"),
                (26, "W"),
            ],
            51,
        ),
        row("LO", &[(1, "2"), (8, "1"), (13, "UNION"), (14, "OH")], 51),
        row("LO", &[(1, "4"), (8, "1"), (13, "LOGAN"), (14, "OH")], 51),
        row(
            "LO",
            &[(1, "2"), (8, "2"), (13, "ELSEWHERE"), (14, "IN")],
            51,
        ),
        row("LO", &[(1, "5"), (8, "1"), (13, "LOGAN"), (14, "OH")], 51),
    ]
    .join("\n");
    let fr = [
        row(
            "FR",
            &[(1, "1"), (6, "1"), (8, "FB2"), (10, "155.73000000")],
            30,
        ),
        row(
            "FR",
            &[(1, "1"), (6, "1"), (8, "FB2"), (10, "155.73000000")],
            30,
        ), // duplicate
        row(
            "FR",
            &[(1, "2"), (6, "1"), (8, "FB8"), (10, "851.0125")],
            30,
        ),
        row("FR", &[(1, "2"), (6, "2"), (8, "FB8"), (10, "852.0")], 30),
        row("FR", &[(1, "4"), (6, "1"), (8, "FB"), (10, "451.0")], 30),
        row("FR", &[(1, "5"), (6, "1"), (8, "FB"), (10, "154.0")], 30),
    ]
    .join("\n");
    let em = format!(
        "{}\nwrapped remark",
        row(
            "EM",
            &[(1, "1"), (5, "1"), (7, "155.730"), (9, "11K2F3E")],
            16
        )
    );
    let t = Mem(HashMap::from([
        ("HD", hd),
        ("EN", en),
        ("LO", lo),
        ("FR", fr),
        ("EM", em),
    ]));
    let out = by_county(&t, "OH").unwrap();
    assert_eq!(out.keys().collect::<Vec<_>>(), ["LOGAN", "UNION"]);
    let logan = &out["LOGAN"];
    assert_eq!(
        logan.len(),
        2,
        "public safety and business entity licences retained"
    );
    let l = logan.iter().find(|l| l.callsign == "TEST1").unwrap();
    assert_eq!(
        (l.callsign.as_str(), l.licensee.as_str(), l.trunked),
        ("TEST1", "EXAMPLE COUNTY SHERIFF", false)
    );
    assert_eq!(l.granted.as_deref(), Some("2020-01-02"));
    assert_eq!(
        (l.locations[0].lat, l.locations[0].lon),
        (Some(40.5), Some(-83.75))
    );
    assert_eq!(l.frequencies.len(), 1, "duplicates merged");
    assert_eq!(
        (
            l.frequencies[0].mhz.as_str(),
            l.frequencies[0].emission.clone()
        ),
        ("155.73", vec!["11K2F3E".to_string()])
    );
    let business = logan.iter().find(|l| l.callsign == "TEST4").unwrap();
    assert_eq!(business.service, "IG");
    assert!(!business.trunked);
    assert_eq!(business.frequencies[0].mhz, "451");
    let u = &out["UNION"][0];
    assert!(
        u.trunked && u.frequencies.len() == 1,
        "out-of-state location excluded"
    );
    assert_eq!(mhz("852.0"), "852");
}

#[test]
fn fcc_trunked_service_codes_include_all_defined_classes() {
    for code in ["YE", "YJ", "YO"] {
        assert!(
            TRUNKED.contains(&code),
            "{code} is defined as trunked by FCC"
        );
    }
}
