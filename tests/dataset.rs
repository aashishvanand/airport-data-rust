//! Checks on data/airports.json, like `check:duplicates` in airport-data-js.

use airport_data::{Airport, AirportData};
use std::collections::HashMap;

fn label(a: &Airport) -> String {
    format!("{}/{} {}", a.iata, a.icao, a.airport)
}

/// Fails with the first few airports for which `ok` is false.
fn check(what: &str, ok: impl Fn(&Airport) -> bool) {
    let db = AirportData::new();
    let bad: Vec<_> = db.all_airports().iter().filter(|a| !ok(a)).collect();
    let shown: Vec<_> = bad.iter().take(10).map(|a| label(a)).collect();
    assert!(bad.is_empty(), "{} invalid {what}: {shown:#?}", bad.len());
}

fn is_code(s: &str, len: usize, digits: bool) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || (digits && b.is_ascii_digit()))
}

#[test]
#[cfg_attr(
    not(feature = "full"),
    ignore = "rounded coordinates of close airports can be equal"
)]
fn codes_and_positions_are_unique() {
    let db = AirportData::new();
    let mut seen: HashMap<(&str, String), &Airport> = HashMap::new();
    let mut duplicates = Vec::new();
    for a in db.all_airports() {
        let position = format!("{},{}", a.latitude, a.longitude);
        for (kind, key) in [
            ("iata", a.iata.clone()),
            ("icao", a.icao.clone()),
            ("faa_code", a.faa_code.clone()),
            ("position", position),
        ] {
            if key.is_empty() {
                continue;
            }
            if let Some(other) = seen.insert((kind, key.clone()), a) {
                duplicates.push(format!("{kind} {key}: {} and {}", label(other), label(a)));
            }
        }
    }
    assert!(duplicates.is_empty(), "{duplicates:#?}");
}

#[test]
fn fields_are_well_formed() {
    // YR6 is a known bad record in airport-data-js, the source of the dataset.
    check("iata", |a| {
        a.iata.is_empty() || a.iata == "YR6" || is_code(&a.iata, 3, false)
    });
    check("icao", |a| a.icao.is_empty() || is_code(&a.icao, 4, true));
    check("faa_code", |a| {
        a.faa_code.is_empty() || is_code(&a.faa_code, 3, true)
    });
    check("city_code", |a| {
        a.city_code.is_empty() || is_code(&a.city_code, 3, false)
    });
    check("country_code", |a| is_code(&a.country_code, 2, false));
    check("continent", |a| {
        ["AF", "AN", "AS", "EU", "NA", "OC", "SA"].contains(&a.continent.as_str())
    });
    check("type", |a| {
        [
            "large_airport",
            "medium_airport",
            "small_airport",
            "heliport",
            "seaplane_base",
            "closed",
        ]
        .contains(&a.airport_type.as_str())
    });
    check("latitude", |a| (-90.0..=90.0).contains(&a.latitude));
    check("longitude", |a| (-180.0..=180.0).contains(&a.longitude));
    check("elevation_ft", |a| {
        a.elevation_ft.is_none_or(|e| (-1500..=15000).contains(&e))
    });
    check("website or wikipedia", |a| {
        [&a.website, &a.wikipedia]
            .iter()
            .all(|url| url.is_empty() || url.starts_with("http://") || url.starts_with("https://"))
    });
}

#[cfg(feature = "time")]
#[test]
fn time_zones_exist() {
    check("time", |a| a.timezone.parse::<chrono_tz::Tz>().is_ok());
}
