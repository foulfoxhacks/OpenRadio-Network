use openradio_sdrtrunk::*;
use openradio_types::TalkgroupId;

/// Fictional data only: tests/fixtures/example-playlist.json describes no real system.
fn spec() -> PlaylistSpec {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/example-playlist.json"
    ))
    .unwrap()
}

#[test]
fn renders_valid_sdrtrunk_v4() {
    let xml = render(&spec()).unwrap();
    assert!(xml.contains(r#"<playlist version="4">"#));
    assert!(xml.contains(r#"<id type="talkgroup" value="1001" protocol="APCO25"/>"#));
    assert!(
        xml.contains(r#"<decode_configuration type="decodeConfigP25Phase1" modulation="C4FM"/>"#)
    );
    assert!(xml.contains("<frequency>851012500</frequency>"));
    assert!(xml.contains("Fire &amp; EMS"), "names must be XML-escaped");
    let r = validate(&xml);
    assert!(r.ok(), "{:?}", r.errors);
    assert_eq!((r.aliases.len(), r.channels), (3, 1));
}

#[test]
fn matches_golden_file() {
    let golden =
        include_str!("../../../tests/fixtures/example-playlist.golden.xml").replace("\r\n", "\n");
    assert_eq!(render(&spec()).unwrap(), golden);
}

#[test]
fn rejects_duplicates_and_bad_priority() {
    let mut s = spec();
    s.aliases.push(s.aliases[0].clone());
    s.aliases[1].priority = Some(0);
    let e = render(&s).unwrap_err();
    assert!(e.contains(&Issue::DuplicateTalkgroup {
        list: s.alias_list.clone(),
        tg: 1001
    }));
    assert!(e.contains(&Issue::BadPriority(s.aliases[1].name.clone(), 0)));
}

#[test]
fn validates_sdrtrunk_written_style() {
    // Shape as SDRTrunk itself may write it: xsi-namespaced type, extra attributes, unknown elements.
    let xml = r#"<playlist version="4"><alias name="A" list="L" color="-16777216" iconName="No Icon">
      <id xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:type="talkgroup" value="70000" protocol="APCO25"/></alias>
      <channel name="C"><alias_list_name>Missing</alias_list_name><source_configuration type="sourceConfigTuner" source_type="TUNER" frequency="5"/></channel>
      <stream/></playlist>"#;
    let r = validate(xml);
    assert!(
        r.errors
            .contains(&Issue::BadTalkgroup("A".into(), "70000".into()))
    );
    assert!(
        r.errors
            .contains(&Issue::UnknownAliasList("C".into(), "Missing".into()))
    );
    assert!(
        r.errors
            .contains(&Issue::BadFrequency("C".into(), "5".into()))
    );
    assert!(
        r.errors
            .contains(&Issue::MissingConfig("C".into(), "decode_configuration"))
    );
    assert!(matches!(
        validate("<playlist version=\"3\"/>").errors[0],
        Issue::Version(_)
    ));
    assert!(matches!(validate("<nope").errors[0], Issue::Xml(_)));
}

#[test]
fn csv_import_and_diff() {
    let csv = "Decimal,Alpha Tag,Group,Priority,Record\n1001,Dispatch,Fire,1,yes\n1002,\"Ops, Tac\",Fire,,\n1001,Again,Fire,,\n";
    let tgs = talkgroups_from_csv(csv.as_bytes()).unwrap();
    assert_eq!(tgs[1].name, "Ops, Tac");
    assert!(tgs[0].record && tgs[0].priority == Some(1));
    assert_eq!(duplicates(&tgs), vec![1001]);
    assert!(talkgroups_from_csv("decimal,alpha_tag\n0,Zero\n".as_bytes()).is_err());

    let old = validate(&render(&spec()).unwrap()).aliases;
    let mut s = spec();
    s.aliases.remove(0);
    s.aliases[0].name = "Renamed".into();
    s.aliases.push(TalkgroupAlias {
        talkgroup: TalkgroupId::new(4242).unwrap(),
        name: "New".into(),
        group: None,
        priority: None,
        record: false,
        color: None,
    });
    let d = diff(&old, &validate(&render(&s).unwrap()).aliases);
    assert_eq!((d.added.len(), d.removed.len(), d.renamed.len()), (1, 1, 1));
}

/// Fictional channels: conventional analog FM rendering round-trips through the validator.
#[test]
fn conventional_fm_channels_render_and_validate() {
    let ch = |n: u32, hz: u64, bw| FmChannel {
        system: "Example County".into(),
        site: "FCC licences".into(),
        name: format!("Ch {n} & co"),
        frequency: openradio_types::Frequency::from_hz(hz).unwrap(),
        bandwidth: bw,
        talkgroup: n,
    };
    let xml = render_conventional(&[
        ch(1, 155_475_000, FmBandwidth::Bw12_5),
        ch(2, 460_025_000, FmBandwidth::Bw25_0),
    ])
    .unwrap();
    assert!(xml.contains(
        r#"<decode_configuration type="decodeConfigNBFM" bandwidth="BW_12_5" talkgroup="1"/>"#
    ));
    assert!(xml.contains("<frequency>460025000</frequency>"));
    assert!(xml.contains(r#"name="Ch 1 &amp; co" enabled="false""#));
    let r = validate(&xml);
    assert!(r.ok(), "{:?}", r.errors);
    assert_eq!(r.channels, 2);
    assert!(render_conventional(&[ch(0, 155_475_000, FmBandwidth::Bw12_5)]).is_err());
    assert_eq!(FmBandwidth::for_khz(11.2), FmBandwidth::Bw12_5);
    assert_eq!(FmBandwidth::for_khz(16.0), FmBandwidth::Bw25_0);
}
