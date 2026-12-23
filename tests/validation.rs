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
    assert_eq!(db.get_multiple_airports(&["", " "]), [None, None]);
    // Functions taking either code still find the one IATA code with a digit.
    assert!(db.get_airport_links("yr6").is_ok());
}

#[test]
fn blank_groups_match_nothing() {
    let db = AirportData::new();
    for blank in ["", "  "] {
        assert!(db.get_airports_by_timezone(blank).is_empty());
        assert!(db.get_airports_by_country_code(blank).is_empty());
        assert!(db.get_airports_by_continent(blank).is_empty());
        assert!(db.get_airports_by_type(blank).is_empty());
    }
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
        assert!(db.find_nearby_airports(lat, lon, 20_000.0).is_empty());
    }
    assert!(db.find_nearby_airports(51.5, -0.1, f64::NAN).is_empty());
    assert!(db.find_nearby_airports(51.5, -0.1, -1.0).is_empty());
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
}

#[test]
fn largest_airports() {
    let db = AirportData::new();
    invalid(db.largest_airports_by_continent("AS", 0, SortBy::Runway));
    invalid(db.largest_airports_by_continent("AS", 1001, SortBy::Runway));
    invalid("width".parse::<SortBy>());
    for (name, sort_by) in [("runway", SortBy::Runway), ("elevation", SortBy::Elevation)] {
        assert_eq!(name.parse(), Ok(sort_by));
        let refs = db.largest_airports_by_continent("as", 20, sort_by).unwrap();
        let owned = db.get_largest_airports_by_continent("AS", 20, name);
        assert_eq!(refs.len(), 20);
        assert!(refs.into_iter().eq(owned.iter()));
    }
}

#[test]
fn new_filters() {
    let db = AirportData::new();
    let find = |filter: AirportFilter| db.find_airports(&filter);
    let kyiv = find(AirportFilter {
        timezone: Some(" Europe/Kiev ".into()),
        ..Default::default()
    });
    assert_eq!(kyiv, db.get_airports_by_timezone("Europe/Kyiv"));
    assert!(!kyiv.is_empty());
    for filter in [
        AirportFilter {
            iata: Some("sin".into()),
            ..Default::default()
        },
        AirportFilter {
            icao: Some("wsss".into()),
            ..Default::default()
        },
        AirportFilter {
            airport: Some("Singapore Changi Airport".into()),
            ..Default::default()
        },
    ] {
        let found = find(filter);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].iata, "SIN");
    }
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
            let nearby = db.find_nearby_airports(lat, lon, radius);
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
