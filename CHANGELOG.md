# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Changes follow [airport-data-js](https://github.com/aashishvanand/airport-data-js/blob/main/CHANGELOG.md), which this library ports.

## [Unreleased]

### 🆕 New Features

- **LLM tools** (feature `tools`, off by default): `airport_tools()` returns the JSON Schema tool definitions of airport-data-js for the functions this library has, and `execute_tool(name, args)` checks the arguments against the schema and runs the call ([#15](https://github.com/aashishvanand/airport-data-rust/issues/15)).
- **`largest_airports_by_continent`** takes a `SortBy`, checks its limit (1-1000) and returns references instead of copies.
- `AirportFilter` has `timezone` (retired spellings included), `iata`, `icao` and `airport` fields.
- `get_utc_offset_now`, `get_local_time_now` and `format_airport_time_now`.
- `Airport` implements `PartialEq`; `AirportError` implements `PartialEq` and `Eq`.

### 🔄 Changes

- `find_nearest_airport` rounds the distance to 2 decimals, like airport-data-js.
- `search_by_name` and `get_airports_by_city` reject text over 100 characters, and `calculate_distance_matrix` more than 100 codes.
- `Airport::utc` is deprecated: it is a July snapshot. Use `get_utc_offset`.
- The minimum Rust version, 1.82, is declared.

### 🐛 Fixes

- **Empty and malformed codes no longer match**: `get_airport_by_iata("")` and `get_airport_by_icao("")` returned the first airport without a code, and `get_airports_by_iata("")` all 8,527 of them. The single lookups now return `AirportError::InvalidInput` and the others an empty `Vec` ([#13](https://github.com/aashishvanand/airport-data-rust/issues/13)).
- **`find_nearest_airport` rejects NaN and out-of-range coordinates** instead of returning an arbitrary airport. The nearby lookups return nothing for them.

### 🚀 Performance

- Code, country, continent and timezone lookups use hash indexes: an IATA lookup takes about 30 ns instead of 11 µs.
- Geographic queries use a latitude index: about 0.3 µs instead of 400 µs for the nearest airport, and 35 µs instead of 450 µs for airports within 100 km of London.
- The embedded dataset is minified, so the first load is about 15% faster and peaks about 10% lower in memory.

### 🔧 Tooling

- The published crate contains only the sources, tests, benchmarks, dataset and docs.
- Publishing skips versions already on crates.io and creates a git tag and GitHub Release.
- CI checks the dataset, the minimum Rust version, each feature set, dependencies (`cargo audit`), the package and coverage. CodeQL, OpenSSF Scorecard and a weekly comparison with the airport-data-js dataset run too. Actions are pinned to commits.
- `cargo bench` measures the lookups.

## [1.1.1] - 2026-12-04

### 🐛 Fixes

- **Camooweal (CML) elevation is 780 ft** (was 241: OurAirports stores it in metres), matching airport-data-js 4.1.2.
- `format_airport_time` returns `AirportError::InvalidInput` instead of panicking if formatting fails.

### 🔧 Tooling

- The update skill follows branch → pull request into `main` → pull request into `release`, and stages changed test files and `CHANGELOG.md`.

## [1.1.0] - 2026-12-04

Brings the library in line with airport-data-js 4.1.0, 4.1.1 and the fixes after them, on the same dataset (18,765 airports).

### 🆕 New Features

- **`search`**: ranked, accent-insensitive, typo-tolerant search across codes, cities and names, with metro-area expansion and former city names.
- **City lookups**: `get_airports_by_city` by city name and `get_airports_by_city_code` by IATA metro code (e.g. `NYC`).
- **Time helpers**: `get_utc_offset`, `get_local_time` and `format_airport_time` give an airport's DST-aware UTC offset and local time.
- **New fields**: `city`, `city_code` and `faa_code` on every airport, and matching `find_airports` filters.
- Optional limits for nearby and by-type lookups; nearby results come back nearest first with their distance.

### 🔄 Changes

- **Codes are trimmed and case-insensitive**: IATA, ICAO, country, continent and city codes, validation included (`'lhr'`, `' LHR '` and `'LHR'` are the same).
- `get_autocomplete_suggestions` uses the search ranking; `search_by_name` is accent-insensitive.
- Search queries need at least 2 letters or digits after normalization.

### 🐛 Fixes

- **Dataset synced with airport-data-js**: duplicate airports merged, HBE is now ALY (Alexandria), continent, coordinate and city corrections, HTTPS links.
- **Elevations corrected for about 9,600 airports**, from OurAirports where a record with the airport's code lies within 10 km (Key West EYW had 19,371 ft; it is 3). Six airports where OurAirports is wrong too are overridden: DYG 712 ft, MIG 1,703 ft, HXD 9,380 ft, CQW 5,730 ft, HTT 9,662 ft and PZI 6,483 ft. No airport is above 14,600 ft.
- **Fuzzy search matches typos in multi-word names**: `John F Kenedy` and `Charles de Gaule` now find JFK and CDG. Every query word must match a different word of the name, as a prefix or within its own typo budget (1 edit from 4 letters, 2 from 8), so `john john kenedy` does not match JFK.
- **A closer name match decides the fuzzy score**: `sa josee` ranks San Jose SJC first.
- **Time zones**: `America/Godthab` (56 airports) is now `America/Nuuk` and `Europe/Kiev` (3) `Europe/Kyiv`. Zones IANA merged into others, such as `America/Yellowknife`, keep their own name. `get_airports_by_timezone` also accepts the retired spellings, ignores surrounding whitespace and a blank name matches nothing. Zones load even where the system lacks the old names.
- **`is_dst` is false after a permanent offset change** (Moscow after October 2014, Turkey after September 2016, Morocco after October 2026). Real summer time is unchanged, including Morocco's Ramadan shift.
- **City names**: Cam Ranh CXR is in Nha Trang and Enugu ENU in Enugu; `Izmir` finds both ADB and IGL.
- The `types` search filter ignores surrounding whitespace.
- Time helpers are behind the default `time` feature (chrono-tz).

### 🔧 Tooling

- CodeRabbit reviews and CI run on pull requests into `release` as well as `main`.

## [1.0.3]

Earlier releases are listed on the [crates.io versions page](https://crates.io/crates/airport-data/versions).
