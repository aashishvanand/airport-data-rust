//! Expected values come from airport-data-js 4.1.1 on the same dataset.

use airport_data::{normalize_text, AirportData, AirportFilter, MatchType, SearchOptions};

fn code(a: &airport_data::Airport) -> String {
    if a.iata.is_empty() {
        a.icao.clone()
    } else {
        a.iata.clone()
    }
}

fn codes<'a>(airports: impl IntoIterator<Item = &'a airport_data::Airport>) -> Vec<String> {
    airports.into_iter().map(code).collect()
}

fn search(query: &str, opts: &SearchOptions) -> Vec<String> {
    let db = AirportData::new();
    db.search(query, opts)
        .unwrap()
        .iter()
        .map(|r| code(r.airport))
        .collect()
}

fn six() -> SearchOptions {
    SearchOptions {
        limit: 6,
        ..Default::default()
    }
}

#[test]
fn normalizes_like_js() {
    for (input, want) in [
        ("Zürich", "zurich"),
        ("Tromsø", "tromso"),
        ("Łódź", "lodz"),
        ("Straße", "strasse"),
        ("São Paulo", "sao paulo"),
        ("  New-York!", "new york"),
        ("e\u{301}te", "ete"),
        ("Hồ Chí Minh", "ho chi minh"),
    ] {
        assert_eq!(normalize_text(input), want, "{input}");
    }
}

#[test]
#[cfg_attr(not(feature = "full"), ignore = "needs the full dataset")]
fn search_ranking_matches_js() {
    let cases: &[(&str, &[&str])] = &[
        ("New York", &["JFK", "EWR", "LGA", "JRE", "NBP", "NES"]),
        ("LON", &["LHR", "LGW", "STN", "LTN", "LCY", "SEN"]),
        ("heathrow", &["LHR"]),
        ("frankfrut", &["FRA", "HHN", "KFKR", "FFT", "QEF", "K6B4"]),
        ("paris", &["ORY", "CDG", "BVA", "XCR", "JDP", "JPU"]),
        ("zurich", &["ZRH", "LSMD"]),
        ("Bombay", &["BOM", "HLBU"]),
        ("lhr", &["LHR"]),
        ("EGL", &["EGL", "LFDE", "KZ01", "EGLB", "KEG", "YABG"]),
        ("Tromsø", &["TOS"]),
        ("san fran", &["SFO", "SPTE", "SPSF", "SEFM", "PEG", "SI79"]),
        ("munchen", &["MUC", "AGB", "EDNS"]),
        ("sao paulo", &["GRU", "VCP", "CGH", "JHF", "RTE", "OLC"]),
        ("KJFK", &["JFK"]),
        ("tokyo", &["NRT", "HND", "OKO", "TYQ", "RJTI"]),
        ("kiev", &["KBP", "IEV", "GML", "KEL"]),
    ];
    for (query, want) in cases {
        assert_eq!(search(query, &six()), *want, "search({query})");
    }

    let db = AirportData::new();
    let ny = db.search("New York", &SearchOptions::default()).unwrap();
    assert_eq!(ny[0].score, 8129.57);
    assert_eq!(ny[0].match_type, MatchType::City);
    assert_eq!(ny[1].match_type, MatchType::CityCode);
    assert_eq!(
        db.search("KJFK", &six()).unwrap()[0].match_type,
        MatchType::Icao
    );
    assert_eq!(
        db.search("frankfrut", &six()).unwrap()[0].match_type,
        MatchType::Fuzzy
    );
    assert_eq!(MatchType::CityCode.as_str(), "city_code");
}

#[test]
fn search_options() {
    let sched = SearchOptions {
        scheduled_only: true,
        limit: 3,
        ..Default::default()
    };
    assert_eq!(search("paris", &sched), ["ORY", "CDG", "BVA"]);
    let gb = SearchOptions {
        country_code: Some("gb".into()),
        types: vec!["large_airport".into()],
        ..Default::default()
    };
    assert_eq!(search("london", &gb), ["LHR", "LGW", "STN", "LTN", "LCY"]);
    // Validation accepts padded types, so the filter must too.
    let padded = SearchOptions {
        types: vec![" LARGE_AIRPORT ".into()],
        ..gb.clone()
    };
    assert_eq!(
        search("london", &padded),
        ["LHR", "LGW", "STN", "LTN", "LCY"]
    );
    let strict = SearchOptions {
        fuzzy: false,
        ..Default::default()
    };
    assert!(search("frankfrut", &strict).is_empty());

    let db = AirportData::new();
    let long = "a".repeat(101);
    assert!(db.search("!!", &SearchOptions::default()).is_err());
    assert!(db.search(&long, &SearchOptions::default()).is_err());
    assert!(db
        .search(
            "paris",
            &SearchOptions {
                limit: 0,
                ..Default::default()
            }
        )
        .is_err());
    assert!(db
        .search(
            "paris",
            &SearchOptions {
                limit: 101,
                ..Default::default()
            }
        )
        .is_err());
    assert!(db
        .search(
            "paris",
            &SearchOptions {
                country_code: Some("GBR".into()),
                ..Default::default()
            }
        )
        .is_err());
    assert!(db
        .search(
            "paris",
            &SearchOptions {
                types: vec![" ".into()],
                ..Default::default()
            }
        )
        .is_err());
}

#[test]
#[cfg_attr(not(feature = "full"), ignore = "needs the full dataset")]
fn autocomplete_uses_ranking() {
    let db = AirportData::new();
    assert_eq!(
        codes(db.get_autocomplete_suggestions("Lon")),
        ["LHR", "LGW", "STN", "LTN", "LCY", "SEN", "QQW", "BQH", "QQS", "QQK"]
    );
    assert_eq!(
        codes(db.get_autocomplete_suggestions("EGL")),
        ["EGL", "LFDE", "KZ01", "EGLB", "KEG", "YABG", "WIHI", "LHR", "LCY", "EGLJ"]
    );
    assert_eq!(
        codes(db.get_autocomplete_suggestions("zur")),
        ["ZRH", "LSMD", "NCE", "ERZ", "SZY", "SLSU", "EPRD", "RKZ"]
    );
    assert!(db.get_autocomplete_suggestions("L").is_empty());
}

#[test]
#[cfg_attr(not(feature = "full"), ignore = "needs the full dataset")]
fn airports_by_city() {
    let db = AirportData::new();
    let top6 = |city: &str| -> Vec<String> {
        codes(db.get_airports_by_city(city).unwrap().into_iter().take(6))
    };
    assert_eq!(top6("London"), ["LHR", "LGW", "STN", "LCY", "YXU", "KUYF"]);
    assert_eq!(top6("sao paulo"), ["GRU", "CGH", "RTE"]);
    assert_eq!(top6("Bombay"), ["BOM"]);
    assert_eq!(top6("New York"), ["JFK", "LGA", "TSS", "JRA", "NYS", "JRB"]);
    assert_eq!(top6("Paris"), ["ORY", "CDG", "KPRG", "LBG", "PRX", "PHT"]);
    assert!(top6("Nowhere").is_empty());
    assert_eq!(db.get_airports_by_city("London").unwrap().len(), 10);
    assert!(db.get_airports_by_city(" - ").is_err());
}

#[test]
fn airports_by_city_code() {
    let db = AirportData::new();
    assert_eq!(
        codes(db.get_airports_by_city_code("NYC").unwrap()),
        ["JFK", "EWR", "LGA", "JRE", "NBP", "NES", "NWS", "TSS", "JRA", "NYS", "JRB"]
    );
    assert_eq!(
        codes(db.get_airports_by_city_code("lon").unwrap()),
        ["LHR", "LGW", "STN", "LTN", "LCY", "SEN", "QQW", "BQH", "QQS", "QQK", "QQP", "QQU"]
    );
    assert_eq!(
        codes(db.get_airports_by_city_code("TYO").unwrap()),
        ["NRT", "HND", "OKO", "TYQ"]
    );
    assert!(db.get_airports_by_city_code("ZZZ").unwrap().is_empty());
    assert!(db.get_airports_by_city_code("NY").is_err());
}

#[test]
fn search_by_name_is_accent_insensitive() {
    let db = AirportData::new();
    assert_eq!(codes(db.search_by_name("Zurich").unwrap()), ["ZRH"]);
    assert!(db.search_by_name("!!").is_err());
}

#[test]
#[cfg_attr(not(feature = "full"), ignore = "needs the full dataset")]
fn nearby_and_type_limits() {
    let db = AirportData::new();
    assert_eq!(
        db.find_nearby_airports(51.5074, -0.1278, 50.0)
            .unwrap()
            .len(),
        26
    );
    let limited = db
        .find_nearby_airports_with_limit(51.5074, -0.1278, 50.0, 3)
        .unwrap();
    assert_eq!(
        codes(limited.iter().map(|n| n.airport)),
        ["QQW", "QQU", "QQS"]
    );
    let across = db.find_nearby_airports(-16.8, -179.99, 100.0).unwrap();
    assert_eq!(across[0].airport.iata, "TVU");
    assert_eq!(
        codes(
            db.get_airports_by_type_with_limit("large_airport", 3)
                .unwrap()
        ),
        ["AAL", "ABE", "ABQ"]
    );
    assert_eq!(
        db.get_airports_by_type_with_limit("airport", 5)
            .unwrap()
            .len(),
        5
    );
}

#[test]
#[cfg_attr(not(feature = "full"), ignore = "needs the full dataset")]
fn new_fields_filters_and_codes() {
    let db = AirportData::new();
    assert_eq!(db.get_airport_count(None), 18765);
    let faa = db.find_airports(&AirportFilter {
        faa_code: Some("80f".into()),
        ..Default::default()
    });
    assert_eq!(faa.len(), 1);
    assert_eq!(
        (
            faa[0].iata.as_str(),
            faa[0].icao.as_str(),
            faa[0].faa_code.as_str()
        ),
        ("ATE", "", "80F")
    );
    let nyc = AirportFilter {
        city_code: Some("nyc".into()),
        ..Default::default()
    };
    assert_eq!(db.get_airport_count(Some(&nyc)), 11);
    let lhr = db.get_airport_by_iata(" lhr ").unwrap();
    assert_eq!(
        (lhr.icao.as_str(), lhr.city.as_str(), lhr.city_code.as_str()),
        ("EGLL", "London", "LON")
    );
    assert!(db.validate_iata_code("sin"));
    assert!(db.validate_icao_code("wsss"));
    assert!(!db.validate_iata_code("HBE"));
    let aly = db.get_airport_by_iata("ALY").unwrap();
    assert_eq!(
        (aly.icao.as_str(), aly.elevation_ft, aly.city_code.as_str()),
        ("HEAX", Some(171), "ALY")
    );
}

#[cfg(feature = "time")]
#[test]
fn time_helpers() {
    use chrono::{DateTime, Utc};
    let db = AirportData::new();
    let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        db.get_utc_offset("JFK", at("2026-07-01T12:00:00Z"))
            .unwrap(),
        -4.0
    );
    assert_eq!(
        db.get_utc_offset("jfk", at("2026-12-01T12:00:00Z"))
            .unwrap(),
        -5.0
    );
    assert_eq!(
        db.get_utc_offset("DEL", at("2026-01-01T00:00:00Z"))
            .unwrap(),
        5.5
    );
    assert!(db.get_utc_offset("ZZZ", Utc::now()).is_err());

    for (code, instant, tz, iso, offset, dst) in [
        (
            "LHR",
            "2026-07-01T12:00:00Z",
            "Europe/London",
            "2026-07-01T13:00:00+01:00",
            1.0,
            true,
        ),
        (
            "KJFK",
            "2026-11-10T12:00:00Z",
            "America/New_York",
            "2026-11-10T07:00:00-05:00",
            -5.0,
            false,
        ),
        (
            "SYD",
            "2026-01-15T00:00:00Z",
            "Australia/Sydney",
            "2026-01-15T11:00:00+11:00",
            11.0,
            true,
        ),
        // Morocco's Ramadan shift is a negative DST. 2025, because tzdb 2026f makes UTC+0
        // permanent from October 2026, which turns the 2026 shift into the coming standard.
        (
            "CMN",
            "2025-03-15T12:00:00Z",
            "Africa/Casablanca",
            "2025-03-15T12:00:00+00:00",
            0.0,
            true,
        ),
    ] {
        let t = db.get_local_time(code, at(instant)).unwrap();
        assert_eq!(t.time_zone, tz);
        assert_eq!(t.iso, iso);
        assert_eq!(t.date, &iso[..10]);
        assert_eq!(t.time, &iso[11..19]);
        assert_eq!(t.utc_offset, offset);
        assert_eq!(t.utc_offset_string, &iso[19..]);
        assert_eq!(t.is_dst, dst, "{code}");
    }

    let nrt = at("2026-11-10T00:00:00Z");
    assert_eq!(
        db.format_airport_time("NRT", nrt, "").unwrap(),
        "Nov 10, 2026, 9:00 AM"
    );
    assert_eq!(
        db.format_airport_time("NRT", nrt, "%H:%M %Z").unwrap(),
        "09:00 JST"
    );
    assert!(db.format_airport_time("NRT", nrt, "%Q").is_err());
}

#[test]
fn search_matches_multi_word_typos() {
    let db = AirportData::new();
    for (query, want, score) in [
        ("John F Kenedy", "JFK", 929.57),
        ("Charles de Gaule", "CDG", 926.81),
        ("Kenedy Internatonal", "JFK", 729.57),
        ("heathrow airprt", "LHR", 927.8),
    ] {
        let results = db.search(query, &SearchOptions::default()).unwrap();
        assert_eq!(code(results[0].airport), want, "{query}");
        assert_eq!(results[0].score, score, "{query}");
        assert_eq!(results[0].match_type, MatchType::Fuzzy, "{query}");
    }
    assert!(!search("Kenedy zzzzzz", &SearchOptions::default()).contains(&"JFK".to_string()));
    let strict = SearchOptions {
        fuzzy: false,
        ..Default::default()
    };
    assert!(search("John F Kenedy", &strict).is_empty());
    // A name match closer than the city match decides the score: "sa josee" is
    // 2 edits from the city "San Jose" but 1 from the name words "San" + "Jose".
    assert_eq!(
        search("sa josee", &SearchOptions::default())
            .first()
            .map(String::as_str),
        Some("SJC")
    );
}

#[test]
fn search_needs_a_distinct_name_word_per_query_word() {
    // JFK's name has one "john": a second one must not reuse it, typo or not.
    let wide = SearchOptions {
        limit: 50,
        ..Default::default()
    };
    for q in ["john john kenedy", "john john kennedy"] {
        assert!(!search(q, &wide).contains(&"JFK".to_string()), "{q}");
    }
    let default = SearchOptions::default();
    assert_eq!(
        search("john kennedy", &default).first().map(String::as_str),
        Some("JFK")
    );
    assert_eq!(
        search("kenedy john", &default).first().map(String::as_str),
        Some("JFK")
    );
}

#[test]
fn time_zone_names_and_lookup() {
    let db = AirportData::new();
    let all = db.find_airports(&AirportFilter::default());
    // Retired spellings of the same location are renamed in the data...
    assert!(all
        .iter()
        .all(|a| a.timezone != "America/Godthab" && a.timezone != "Europe/Kiev"));
    // ...but a zone IANA merged into another is still the airport's own zone.
    let yqt = db.get_airport_by_iata("YQT").unwrap();
    assert_eq!(yqt.timezone, "America/Thunder_Bay");
    assert!(
        codes(db.get_airports_by_timezone("America/Yellowknife").unwrap())
            .contains(&"YZF".to_string())
    );
    // A retired spelling finds the airports under the current name.
    for (retired, current, member) in [
        ("Europe/Kiev", "Europe/Kyiv", "KBP"),
        (" America/Godthab ", "America/Nuuk", "GOH"),
    ] {
        let want = codes(db.get_airports_by_timezone(current).unwrap());
        assert!(want.contains(&member.to_string()));
        assert_eq!(codes(db.get_airports_by_timezone(retired).unwrap()), want);
    }
}

#[cfg(feature = "time")]
#[test]
fn current_time_zone_names() {
    use chrono::{TimeZone, Utc};
    let db = AirportData::new();
    let at = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap();
    let goh = db.get_local_time("GOH", at).unwrap();
    assert_eq!(goh.time_zone, "America/Nuuk");
    assert_eq!(goh.iso, "2026-07-01T11:00:00-01:00");
    assert_eq!(
        db.get_local_time("KBP", at).unwrap().time_zone,
        "Europe/Kyiv"
    );
    let jan = Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
    let yzf = db.get_local_time("YZF", jan).unwrap();
    assert_eq!(yzf.time_zone, "America/Yellowknife");
    assert_eq!(yzf.utc_offset, -7.0);
}

#[cfg(feature = "time")]
#[test]
fn permanent_offset_change_is_not_dst() {
    let db = AirportData::new();
    for (code, instant, want) in [
        // Moscow: summer time until 2010, permanent UTC+4 from March 2011, UTC+3 from October 2014.
        ("SVO", "2010-07-01T12:00:00Z", true),
        ("SVO", "2011-06-01T12:00:00Z", false),
        ("SVO", "2014-12-01T12:00:00Z", false),
        // Turkey: summer time in July 2016, made permanent in September 2016.
        ("IST", "2016-07-01T12:00:00Z", true),
        ("IST", "2016-11-01T12:00:00Z", false),
        // Morocco: back to UTC+1 after Ramadan 2026, so its UTC+0 is DST even where tzdb 2026f
        // makes UTC+0 permanent from October; after October it is the standard.
        ("CMN", "2026-03-15T12:00:00Z", true),
        ("CMN", "2026-12-01T12:00:00Z", false),
        // Seasonal zones are unchanged, in both hemispheres.
        ("DUB", "2026-07-01T12:00:00Z", true),
        ("DUB", "2026-01-15T12:00:00Z", false),
        ("SYD", "2026-01-15T12:00:00Z", true),
        ("SYD", "2026-07-01T12:00:00Z", false),
    ] {
        let at = instant.parse::<chrono::DateTime<chrono::Utc>>().unwrap();
        assert_eq!(
            db.get_local_time(code, at).unwrap().is_dst,
            want,
            "{code} {instant}"
        );
    }
}

#[test]
fn review_data_fixes() {
    let db = AirportData::new();
    let mut izmir = codes(db.get_airports_by_city("Izmir").unwrap());
    izmir.sort();
    assert_eq!(izmir, ["ADB", "IGL"]);
    for (iata, elevation, city) in [
        ("CQW", 5730, "Wulong"), // OurAirports has metres: 1747
        ("HTT", 9662, "Mengnai"),
        ("PZI", 6483, "Panzhihua (Renhe)"),
        ("CXR", 40, "Nha Trang"),
        ("ENU", 466, "Enugu"),
    ] {
        let a = db.get_airport_by_iata(iata).unwrap();
        assert_eq!(
            (a.elevation_ft, a.city.as_str()),
            (Some(elevation), city),
            "{iata}"
        );
    }
}
