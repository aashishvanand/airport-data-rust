//! The lite dataset (default feature `full` turned off). Expected values come from
//! airport-data-js on the same rows.
#![cfg(not(feature = "full"))]

use airport_data::{Airport, AirportData, AirportLinks, SearchOptions};

fn codes<'a>(airports: impl IntoIterator<Item = &'a Airport>) -> Vec<&'a str> {
    airports.into_iter().map(|a| a.iata.as_str()).collect()
}

#[test]
fn only_airports_with_an_iata_code_and_no_urls() {
    let db = AirportData::new();
    assert_eq!(db.get_airport_count(None), 10239);
    for a in db.all_airports() {
        assert!(!a.iata.is_empty(), "{a:?}");
        let urls = [
            &a.wikipedia,
            &a.website,
            &a.flightradar24_url,
            &a.radarbox_url,
            &a.flightaware_url,
        ];
        assert!(urls.iter().all(|url| url.is_empty()), "{a:?}");
    }
    let AirportLinks {
        website,
        wikipedia,
        flightradar24,
        radarbox,
        flightaware,
    } = db.get_airport_links("LHR").unwrap();
    let links = [website, wikipedia, flightradar24, radarbox, flightaware];
    assert!(links.iter().all(Option::is_none), "{links:?}");
    // EGLW (London Heliport) has no IATA code.
    assert!(!db.validate_icao_code("EGLW"));
}

#[test]
fn coordinates_have_4_decimals_and_other_fields_are_kept() {
    let db = AirportData::new();
    let lhr = db.get_airport_by_icao("EGLL").unwrap();
    assert_eq!((lhr.latitude, lhr.longitude), (51.4696, -0.4536));
    assert_eq!(
        (lhr.iata.as_str(), lhr.city.as_str(), lhr.city_code.as_str()),
        ("LHR", "London", "LON")
    );
    assert_eq!(lhr.timezone, "Europe/London");
    assert!(lhr.scheduled_service && lhr.elevation_ft.is_some() && lhr.runway_length.is_some());
    let km = db.calculate_distance("SIN", "LHR").unwrap();
    assert!((km - 10881.519608620063).abs() < 1e-6, "{km}");
}

#[test]
fn results_match_js() {
    let db = AirportData::new();
    let options = SearchOptions {
        limit: 6,
        ..Default::default()
    };
    let cases: &[(&str, &[&str])] = &[
        ("New York", &["JFK", "EWR", "LGA", "JRE", "NBP", "NES"]),
        ("frankfrut", &["FRA", "HHN", "FFT", "QEF"]),
        ("zurich", &["ZRH"]),
        ("EGL", &["EGL", "KEG", "LHR", "LCY", "FAB", "BBS"]),
        ("san fran", &["SFO", "PEG", "SJU", "UAQ", "SIG", "UGI"]),
        ("munchen", &["MUC", "AGB"]),
    ];
    for (query, want) in cases {
        let found = db.search(query, &options).unwrap();
        assert_eq!(codes(found.iter().map(|r| r.airport)), *want, "{query}");
    }
    assert_eq!(
        codes(db.get_autocomplete_suggestions("zur")),
        ["ZRH", "NCE", "ERZ", "SZY", "RKZ"]
    );
    assert_eq!(
        codes(db.get_airports_by_city("London").unwrap()),
        ["LHR", "LGW", "STN", "LCY", "YXU", "BQH", "LOZ"]
    );
    assert_eq!(
        db.find_nearby_airports(51.5074, -0.1278, 50.0)
            .unwrap()
            .len(),
        21
    );
    let nearest = db.find_nearest_airport(51.47, -0.4543, None).unwrap();
    assert_eq!(
        (nearest.airport.iata.as_str(), nearest.distance),
        ("LHR", 0.07)
    );
    let gb = db.get_airport_stats_by_country("GB").unwrap();
    assert_eq!((gb.total, gb.with_scheduled_service), (178, 63));
    assert_eq!(
        (gb.average_runway_length, gb.average_elevation),
        (5626.0, 771.0)
    );
}
