//! Input validation, size caps and the indexed lookups.

use airport_data::{AirportData, AirportError, AirportFilter, SortBy};

fn invalid<T: std::fmt::Debug>(result: Result<T, AirportError>) {
    assert!(
        matches!(result, Err(AirportError::InvalidInput(_))),
        "{result:?}"
    );
}

#[test]
fn malformed_codes_are_invalid_not_a_match() {
    let db = AirportData::new();
    for code in ["", "   ", "LH", "LHRX", "L1R", "é1"] {
        invalid(db.get_airport_by_iata(code));
        assert!(db.get_airports_by_iata(code).is_empty(), "{code:?}");
    }
    for code in ["", "   ", "EGL", "EGLLX", "EG-L"] {
        invalid(db.get_airport_by_icao(code));
        assert!(db.get_airports_by_icao(code).is_empty(), "{code:?}");
    }
    assert!(matches!(
        db.get_airport_by_iata("ZZZ"),
        Err(AirportError::NotFound(_))
    ));
    assert!(matches!(
        db.get_airport_by_icao("0000"),
        Err(AirportError::NotFound(_))
    ));
    assert_eq!(db.get_airport_by_iata(" lhr ").unwrap().icao, "EGLL");
    assert_eq!(db.get_airports_by_icao(" egll ")[0].iata, "LHR");
    assert_eq!(db.get_multiple_airports(&["", " "]).unwrap(), [None, None]);
    // Functions taking either code still find the one IATA code with a digit.
    assert!(db.get_airport_links("yr6").is_ok());
}

#[test]
fn blank_names_and_groups() {
    let db = AirportData::new();
    for blank in ["", "  "] {
        invalid(db.get_airports_by_timezone(blank));
        invalid(db.get_airports_by_type(blank));
        assert!(db.get_airports_by_country_code(blank).is_empty());
        assert!(db.get_airports_by_continent(blank).is_empty());
    }
    assert!(db.get_airports_by_timezone("Mars/Base").unwrap().is_empty());
    invalid(db.get_airports_by_type_with_limit("heliport", 0));
    let mixed_case = db.get_airports_by_type(" Heliport ").unwrap();
    assert_eq!(mixed_case, db.get_airports_by_type("heliport").unwrap());
    assert!(!mixed_case.is_empty());
}

#[test]
fn coordinates_are_checked() {
    let db = AirportData::new();
    for (lat, lon) in [
        (f64::NAN, 0.0),
        (0.0, f64::NAN),
        (f64::INFINITY, 0.0),
        (90.1, 0.0),
        (0.0, -180.1),
    ] {
        invalid(db.find_nearest_airport(lat, lon, None));
        invalid(db.find_nearby_airports(lat, lon, 20_000.0));
    }
    for radius in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        invalid(db.find_nearby_airports(51.5, -0.1, radius));
    }
    invalid(db.find_nearby_airports_with_limit(51.5, -0.1, 50.0, 0));
    let nearest = db.find_nearest_airport(51.0, -1.0, None).unwrap();
    assert_eq!(nearest.distance, (nearest.distance * 100.0).round() / 100.0);
}

#[test]
fn size_caps() {
    let db = AirportData::new();
    invalid(db.search_by_name(&"a".repeat(101)));
    assert!(db.search_by_name(&"a".repeat(100)).unwrap().is_empty());
    invalid(db.get_airports_by_city(&"a".repeat(101)));
    assert!(db
        .get_airports_by_city(&"a".repeat(100))
        .unwrap()
        .is_empty());
    invalid(db.calculate_distance_matrix(&["SIN"; 101]));
    assert!(db.calculate_distance_matrix(&["SIN"; 100]).is_ok());
    invalid(db.get_multiple_airports(&["SIN"; 501]));
    assert_eq!(db.get_multiple_airports(&["SIN"; 500]).unwrap().len(), 500);
}

#[test]
fn largest_airports() {
    let db = AirportData::new();
    invalid(db.get_largest_airports_by_continent("AS", 0, SortBy::Runway));
    invalid(db.get_largest_airports_by_continent("AS", 1001, SortBy::Runway));
    invalid("width".parse::<SortBy>());
    for (name, sort_by) in [("runway", SortBy::Runway), ("elevation", SortBy::Elevation)] {
        assert_eq!(name.parse(), Ok(sort_by));
        let top = db
            .get_largest_airports_by_continent("as", 20, sort_by)
            .unwrap();
        assert_eq!(top.len(), 20);
        let size = |a: &airport_data::Airport| match sort_by {
            SortBy::Runway => a.runway_length,
            SortBy::Elevation => a.elevation_ft,
        };
        assert!(top.windows(2).all(|w| size(w[0]) >= size(w[1])));
        let largest = db
            .get_airports_by_continent("AS")
            .into_iter()
            .map(size)
            .max();
        assert_eq!(Some(size(top[0])), largest);
    }
}

#[test]
#[cfg_attr(not(feature = "full"), ignore = "needs the full dataset")]
fn every_filter_field() {
    let db = AirportData::new();
    let lhr = db.get_airport_by_iata("LHR").unwrap();
    let base = AirportFilter::default;
    let text = |s: &str| Some(s.to_string());
    // Each of these finds Heathrow; the ones marked true must find nothing else.
    for (filter, only) in [
        (
            AirportFilter {
                iata: text(" lhr "),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                icao: text("egll"),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                airport: text(&lhr.airport),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                wikipedia: text(&lhr.wikipedia),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                website: text(&lhr.website),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                flightradar24_url: text(&lhr.flightradar24_url),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                radarbox_url: text(&lhr.radarbox_url),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                flightaware_url: text(&lhr.flightaware_url),
                ..base()
            },
            true,
        ),
        (
            AirportFilter {
                timezone: text("Europe/London"),
                ..base()
            },
            false,
        ),
        (
            AirportFilter {
                elevation_ft: lhr.elevation_ft,
                ..base()
            },
            false,
        ),
        (
            AirportFilter {
                runway_length: lhr.runway_length,
                ..base()
            },
            false,
        ),
    ] {
        let found = db.find_airports(&filter);
        assert!(found.contains(&lhr), "{filter:?}");
        assert!(!only || found.len() == 1, "{filter:?}");
        assert!(found.len() < 2000, "{filter:?}");
        assert_eq!(db.get_airport_count(Some(&filter)), found.len());
        // Heathrow matches, so it is the nearest match to itself.
        let nearest = db
            .find_nearest_airport(lhr.latitude, lhr.longitude, Some(&filter))
            .unwrap();
        assert_eq!(nearest.airport, lhr);
    }
    for blank in ["", " "] {
        for filter in [
            AirportFilter {
                iata: text(blank),
                ..base()
            },
            AirportFilter {
                icao: text(blank),
                ..base()
            },
            AirportFilter {
                timezone: text(blank),
                ..base()
            },
        ] {
            assert!(db.find_airports(&filter).is_empty(), "{filter:?}");
        }
    }
    // A retired spelling finds the airports under the current name.
    let kyiv = |tz| AirportFilter {
        timezone: text(tz),
        ..base()
    };
    let found = db.find_airports(&kyiv("Europe/Kiev"));
    assert!(!found.is_empty());
    assert_eq!(found, db.find_airports(&kyiv("Europe/Kyiv")));
    assert_eq!(found, db.get_airports_by_timezone("Europe/Kyiv").unwrap());
}

#[test]
fn results_outlive_the_handle() {
    fn nearest() -> &'static airport_data::Airport {
        let db = AirportData::new();
        db.find_nearest_airport(51.47, -0.45, None).unwrap().airport
    }
    fn by_code() -> &'static airport_data::Airport {
        AirportData::new().get_airport_by_iata("LHR").unwrap()
    }
    assert_eq!(nearest(), by_code());
}

/// Independent great-circle distance, to compare the latitude index with a full scan.
fn distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = ((lat2 - lat1).to_radians(), (lon2 - lon1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * 6371.0 * a.sqrt().asin()
}

#[test]
fn geo_queries_match_a_full_scan() {
    let db = AirportData::new();
    let filter = AirportFilter {
        airport_type: Some("large_airport".into()),
        ..Default::default()
    };
    // Poles, the antimeridian, the equator and a grid in between.
    let mut points = vec![
        (90.0, 0.0),
        (-90.0, 0.0),
        (0.0, 180.0),
        (-17.0, -180.0),
        (65.0, 179.9),
    ];
    for i in 0..60 {
        let i = f64::from(i);
        points.push(((i * 37.7) % 180.0 - 90.0, (i * 73.3) % 360.0 - 180.0));
    }
    for (lat, lon) in points {
        let far = |a: &airport_data::Airport| distance(lat, lon, a.latitude, a.longitude);
        for filter in [None, Some(&filter)] {
            let best = db
                .all_airports()
                .iter()
                .filter(|a| filter.is_none() || a.airport_type == "large_airport")
                .map(far)
                .fold(f64::INFINITY, f64::min);
            let found = db.find_nearest_airport(lat, lon, filter).unwrap();
            assert!(
                (found.distance - best).abs() < 0.006,
                "{lat},{lon}: {} {best}",
                found.distance
            );
        }
        for radius in [50.0, 700.0] {
            let expected = db
                .all_airports()
                .iter()
                .filter(|a| far(a) <= radius)
                .count();
            let nearby = db.find_nearby_airports(lat, lon, radius).unwrap();
            assert_eq!(nearby.len(), expected, "{lat},{lon} within {radius}");
            assert!(nearby.windows(2).all(|w| w[0].distance <= w[1].distance));
        }
    }
}

#[test]
fn izmir_search() {
    let db = AirportData::new();
    let found = db.search("izmir", &Default::default()).unwrap();
    assert!(found.iter().any(|r| r.airport.iata == "ADB"));
}

#[cfg(feature = "time")]
#[test]
fn time_helpers_for_now() {
    let db = AirportData::new();
    assert_eq!(db.get_utc_offset_now("SIN").unwrap(), 8.0);
    assert_eq!(db.get_local_time_now("SIN").unwrap().utc_offset, 8.0);
    assert_eq!(db.format_airport_time_now("SIN", "%z").unwrap(), "+0800");
}
