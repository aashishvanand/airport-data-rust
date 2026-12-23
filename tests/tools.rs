#![cfg(feature = "tools")]
//! `airport_tools` and `execute_tool`.

use airport_data::{airport_tools, execute_tool, AirportError};
use serde_json::{json, Value};

fn run(name: &str, args: Value) -> Value {
    execute_tool(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn rejects(name: &str, args: Value) -> String {
    match execute_tool(name, &args) {
        Err(AirportError::InvalidInput(message)) => message,
        other => panic!("{name} {args} should be rejected, got {other:?}"),
    }
}

/// Valid arguments built from a tool's required properties.
fn sample_args(schema: &Value) -> Value {
    let mut args = serde_json::Map::new();
    for key in schema["required"].as_array().unwrap() {
        let key = key.as_str().unwrap();
        let value = match key {
            "iataCode" | "code1" => json!("SIN"),
            "icaoCode" => json!("WSSS"),
            "code2" => json!("KUL"),
            "codes" => json!(["SIN", "KUL"]),
            "countryCode" => json!("SG"),
            "continentCode" => json!("AN"),
            "type" => json!("heliport"),
            "timezone" => json!("Asia/Singapore"),
            "query" | "city" => json!("singapore"),
            "cityCode" => json!("SIN"),
            "code" => match schema["properties"]["code"]["pattern"].as_str() {
                Some("^[A-Za-z0-9]{4}$") => json!("WSSS"),
                _ => json!("SIN"),
            },
            "lat" => json!(1.35),
            "lon" => json!(103.99),
            other => panic!("no sample for {other}"),
        };
        args.insert(key.to_string(), value);
    }
    Value::Object(args)
}

#[test]
fn every_tool_resolves_and_has_a_closed_schema() {
    let expected = if cfg!(feature = "time") { 28 } else { 25 };
    assert_eq!(airport_tools().len(), expected);
    for tool in airport_tools() {
        assert_eq!(tool.parameters["additionalProperties"], false);
        assert!(!run(&tool.name, sample_args(&tool.parameters)).is_null());
    }
}

#[test]
fn unknown_tools_are_rejected() {
    for name in [
        "constructor",
        "__proto__",
        "toString",
        "",
        "getairportbyiata",
    ] {
        assert!(rejects(name, json!({})).starts_with("Unknown tool: "));
    }
}

#[test]
fn invalid_arguments_are_rejected() {
    for (name, args, problem) in [
        (
            "search",
            json!({"query": "a"}),
            "query must have at least 2 characters",
        ),
        (
            "search",
            json!({"query": "paris", "limit": 1.5}),
            "limit must be an integer",
        ),
        (
            "search",
            json!({"query": "paris", "limit": 101}),
            "limit must be <= 100",
        ),
        (
            "search",
            json!({"query": "paris", "types": ["spaceport"]}),
            "types[0] must be one of",
        ),
        (
            "search",
            json!({"query": null}),
            "query must be a string, got null",
        ),
        ("search", json!({}), "query is required"),
        (
            "findNearestAirport",
            json!({"lat": 91, "lon": 0}),
            "lat must be <= 90",
        ),
        (
            "findNearestAirport",
            json!({"lat": "1", "lon": 0}),
            "lat must be a number, got string",
        ),
        (
            "findNearbyAirports",
            json!({"lat": 0, "lon": 0, "radiusKm": 0}),
            "radiusKm must be >= 1",
        ),
        (
            "getAirportsByType",
            json!({"type": "spaceport"}),
            "type must be one of",
        ),
        (
            "getAirportByIata",
            json!({"iataCode": ""}),
            "iataCode does not match",
        ),
        (
            "getMultipleAirports",
            json!({"codes": vec!["SIN"; 501]}),
            "codes must have at most 500",
        ),
        (
            "calculateDistanceMatrix",
            json!({"codes": ["SIN"]}),
            "codes must have at least 2",
        ),
        (
            "findAirports",
            json!({"has_scheduled_service": "yes"}),
            "must be a boolean",
        ),
        (
            "findAirports",
            json!({"cuntry_code": "SG"}),
            "cuntry_code is not a known argument",
        ),
        (
            "getAirportCount",
            json!([]),
            "arguments must be an object, got array",
        ),
        (
            "searchByName",
            json!({"query": "x"}),
            "query must have at least 2 characters",
        ),
        (
            "getAutocompleteSuggestions",
            json!({"query": "x".repeat(101)}),
            "query must have at most 100 characters",
        ),
        (
            "getAirportLinks",
            json!({"code": "x".repeat(1001)}),
            "code must have at most 1000 characters",
        ),
    ] {
        let message = rejects(name, args);
        assert!(
            message.starts_with(&format!("Invalid arguments for {name}: "))
                && message.contains(problem),
            "{message}"
        );
    }
    rejects("getAirportsByTimezone", json!({"timezone": " "}));
}

#[test]
fn arguments_reach_the_library() {
    let results = run(
        "search",
        json!({"query": "paris", "limit": 2, "types": [" Large_Airport "], "country_code": "fr"}),
    );
    let codes: Vec<_> = results
        .as_array()
        .unwrap()
        .iter()
        .map(|a| &a["iata"])
        .collect();
    assert_eq!(codes, ["CDG", "ORY"]);
    assert!(results[0]["score"].is_number() && results[0]["match_type"].is_string());

    let nearest = run(
        "findNearestAirport",
        json!({"lat": 1.35, "lon": 103.99, "type": "large_airport", "country_code": "MY"}),
    );
    assert_eq!(nearest["country_code"], "MY");
    assert!(nearest["distance"].is_number());

    let filter = json!({"country_code": "GB", "continent": " eu ", "time": "Europe/London",
        "city_code": "LON", "has_scheduled_service": true, "min_runway_ft": 9000});
    let found = run("findAirports", filter.clone());
    assert_eq!(
        run("getAirportCount", filter),
        found.as_array().unwrap().len()
    );
    assert!(found.as_array().unwrap().iter().any(|a| a["iata"] == "LHR"));

    // The time zone filter accepts retired spellings and applies to every filter tool.
    let kyiv = json!({"time": "Europe/Kiev"});
    let count = run("getAirportCount", kyiv.clone());
    assert!(count.as_u64().unwrap() > 0);
    assert_eq!(count, run("findAirports", kyiv).as_array().unwrap().len());
    let nearest = run(
        "findNearestAirport",
        json!({"lat": 1.35, "lon": 103.99, "time": "Europe/London"}),
    );
    assert_eq!(nearest["time"], "Europe/London");

    let highest = run(
        "getLargestAirportsByContinent",
        json!({"continentCode": "AS", "limit": 1, "sortBy": " elevation "}),
    );
    assert!(highest[0]["elevation_ft"].as_i64().unwrap() > 14_000);
    assert_eq!(
        run("getMultipleAirports", json!({"codes": ["SIN", "ZZZ"]}))[1],
        Value::Null
    );
}

#[cfg(feature = "time")]
#[test]
fn time_tools() {
    let at = "2026-07-01T12:00:00Z";
    assert_eq!(
        run("getUtcOffset", json!({"code": "JFK", "date": at})),
        -4.0
    );
    let local = run(
        "getLocalTime",
        json!({"code": "LHR", "date": "2026-07-01T08:00-04:00"}),
    );
    assert_eq!(local["iso"], "2026-07-01T13:00:00+01:00");
    assert_eq!(local["is_dst"], true);
    assert_eq!(
        run(
            "formatAirportTime",
            json!({"code": "NRT", "date": at, "format": "%H:%M %Z"})
        ),
        "21:00 JST"
    );
    // Ambiguous without an offset.
    rejects(
        "getLocalTime",
        json!({"code": "LHR", "date": "2026-07-01T12:00:00"}),
    );
}
