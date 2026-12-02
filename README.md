# airport-data

[![Crates.io](https://img.shields.io/crates/v/airport-data.svg)](https://crates.io/crates/airport-data)
[![Documentation](https://docs.rs/airport-data/badge.svg)](https://docs.rs/airport-data)
[![License: CC BY 4.0](https://img.shields.io/badge/License-CC%20BY%204.0-lightgrey.svg)](https://creativecommons.org/licenses/by/4.0/)

A comprehensive Rust library for retrieving airport information by IATA codes, ICAO codes, and various other criteria. Provides access to a dataset of 18,000+ airports worldwide with detailed information including coordinates, timezone, type, and external links.

All airport data is embedded directly into the compiled binary — no network requests or external files needed at runtime.

**Website**: [airportdata.dev](https://airportdata.dev) | **GitHub**: [aashishvanand/airport-data-rust](https://github.com/aashishvanand/airport-data-rust) | **Docs**: [docs.rs/airport-data](https://docs.rs/airport-data)

## Installation

Add this to your `Cargo.toml`:

```toml
[dependencies]
airport-data = "1"
```

## Quick Start

```rust
use airport_data::AirportData;

let db = AirportData::new();

// Look up by IATA code
let airport = db.get_airport_by_iata("SIN").unwrap();
assert_eq!(airport.airport, "Singapore Changi Airport");

// Look up by ICAO code
let airport = db.get_airport_by_icao("WSSS").unwrap();
assert_eq!(airport.country_code, "SG");
```

## Features

### Core Search

```rust
use airport_data::AirportData;

let db = AirportData::new();

// Single airport lookup
let airport = db.get_airport_by_iata("JFK").unwrap();
println!("{} ({})", airport.airport, airport.country_code);

// Search by name (case- and accent-insensitive substring match)
let results = db.search_by_name("zurich").unwrap(); // matches "Zürich"
println!("Found {} result(s)", results.len());

// Autocomplete suggestions (up to 10, ranked like `search`)
let suggestions = db.get_autocomplete_suggestions("Lon");
```

### Ranked Search

`search` ranks matches across codes, cities and names: exact IATA > ICAO > IATA city/metro
code > exact city > city prefix > name prefix > substring > typo-tolerant match, with major
scheduled-service airports first. It is case- and accent-insensitive, an exact city match pulls
in the rest of the metro area, and common former names are recognized (Bombay, Peking, Saigon,
Kiev, Roma, München, ...).

```rust
use airport_data::{AirportData, SearchOptions};

let db = AirportData::new();

let results = db.search("New York", &SearchOptions::default()).unwrap(); // JFK, EWR, LGA, ...
let first = &results[0];
println!("{} {} {}", first.airport.iata, first.match_type, first.score);

db.search("LON", &SearchOptions::default()).unwrap();       // LHR, LGW, STN, LTN, LCY, SEN
db.search("frankfrut", &SearchOptions::default()).unwrap(); // typo-tolerant: FRA first

let options = SearchOptions {
    limit: 3,                                  // 1-100, default 10
    scheduled_only: true,
    types: vec!["large_airport".to_string()],
    country_code: Some("FR".to_string()),
    fuzzy: true,
};
db.search("paris", &options).unwrap();

// City and metro-area lookups, major airports first
db.get_airports_by_city("sao paulo").unwrap(); // GRU, CGH, ...
db.get_airports_by_city("Bombay").unwrap();    // BOM
db.get_airports_by_city_code("NYC").unwrap();  // JFK, EWR, LGA, ...
```

### Local Time (feature `time`, on by default)

DST-aware helpers built on `chrono-tz`. Disable with `default-features = false` if you don't need them.

```rust
use airport_data::AirportData;
use chrono::{TimeZone, Utc};

let db = AirportData::new();
let at = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap();

db.get_utc_offset("JFK", at).unwrap(); // -4.0 (EDT); -5.0 in December

let local = db.get_local_time("LHR", at).unwrap();
// local.iso == "2026-07-01T13:00:00+01:00", local.is_dst == true

db.format_airport_time("NRT", at, "").unwrap();         // "Jul 1, 2026, 9:00 PM"
db.format_airport_time("NRT", at, "%H:%M %Z").unwrap(); // "21:00 JST"
```

### Geographic Queries

```rust
use airport_data::AirportData;

let db = AirportData::new();

// Find airports within 50 km of a point (nearest first)
let nearby = db.find_nearby_airports(1.3644, 103.9915, 50.0);
let closest3 = db.find_nearby_airports_with_limit(1.3644, 103.9915, 50.0, 3);

// Calculate distance between two airports (in km)
let distance = db.calculate_distance("SIN", "KUL").unwrap();

// Find the nearest airport to coordinates
let nearest = db.find_nearest_airport(51.4700, -0.4543, None).unwrap();
```

### Filtering

```rust
use airport_data::{AirportData, AirportFilter};

let db = AirportData::new();

// By country, continent, type, or timezone
let sg_airports = db.get_airports_by_country_code("SG");
let asia_airports = db.get_airports_by_continent("AS");
let large = db.get_airports_by_type("large_airport");
let first5 = db.get_airports_by_type_with_limit("large_airport", 5);

// Advanced filtering
let filter = AirportFilter {
    country_code: Some("US".to_string()),
    airport_type: Some("large_airport".to_string()),
    has_scheduled_service: Some(true),
    min_runway_ft: Some(10000),
    ..Default::default()
};
let results = db.find_airports(&filter);

// City, metro code and FAA identifier filters
let nyc = db.find_airports(&AirportFilter {
    city_code: Some("NYC".to_string()),
    ..Default::default()
});
```

### Statistics

```rust
use airport_data::AirportData;

let db = AirportData::new();

let stats = db.get_airport_stats_by_country("US").unwrap();
println!("Total airports: {}", stats.total);
println!("With scheduled service: {}", stats.with_scheduled_service);

let continent_stats = db.get_airport_stats_by_continent("EU").unwrap();
```

### Distance Matrix

```rust
use airport_data::AirportData;

let db = AirportData::new();

let matrix = db.calculate_distance_matrix(&["SIN", "KUL", "BKK"]).unwrap();
```

### Validation

```rust
use airport_data::AirportData;

let db = AirportData::new();

assert!(db.validate_iata_code("SIN"));
assert!(db.validate_iata_code("sin")); // codes are case-insensitive
assert!(!db.validate_iata_code("ZZZ"));

assert!(db.validate_icao_code("WSSS"));
```

## Airport Data Fields

Each `Airport` struct contains:

| Field | Type | Description |
|-------|------|-------------|
| `iata` | `String` | 3-letter IATA code |
| `icao` | `String` | 4-letter ICAO code (empty when unknown) |
| `faa_code` | `String` | FAA identifier for US airports without a 4-letter ICAO code (e.g. "80F") |
| `airport` | `String` | Airport name |
| `city` | `String` | City or municipality served (empty when unknown) |
| `city_code` | `String` | IATA city/metro code, e.g. "NYC", "LON" (empty when unknown) |
| `latitude` | `f64` | Latitude |
| `longitude` | `f64` | Longitude |
| `timezone` | `String` | IANA timezone (e.g. "Asia/Singapore") |
| `utc` | `Option<f64>` | UTC offset (July snapshot, ignores DST: use `get_utc_offset`) |
| `country_code` | `String` | 2-letter country code |
| `continent` | `String` | 2-letter continent code |
| `elevation_ft` | `Option<i64>` | Elevation in feet |
| `airport_type` | `String` | Type (large_airport, medium_airport, small_airport, heliport, seaplane_base) |
| `scheduled_service` | `bool` | Has scheduled commercial service |
| `runway_length` | `Option<i64>` | Longest runway in feet |
| `wikipedia` | `String` | Wikipedia URL |
| `website` | `String` | Official website URL |
| `flightradar24_url` | `String` | FlightRadar24 URL |
| `radarbox_url` | `String` | RadarBox URL |
| `flightaware_url` | `String` | FlightAware URL |

## How It Works

The airport dataset (`airports.json`) is gzip-compressed at build time and embedded into the binary via `include_bytes!`. On first access, the data is decompressed and deserialized into memory, then cached for the lifetime of the process. The `AirportData` struct is zero-cost to construct.

## Contributing

Contributions are welcome! Please see [CONTRIBUTING.md](CONTRIBUTING.md) for:

- Development setup and workflow
- Commit message conventions
- How to update airport data
- How to publish a new version

## License

This project is licensed under the [Creative Commons Attribution 4.0 International License (CC-BY-4.0)](https://creativecommons.org/licenses/by/4.0/).
