//! Tool definitions for LLM function calling, and a dispatcher (feature `tools`).
//!
//! The names and schemas come from airport-data-js (`scripts/update_tools.mjs`), limited
//! to the functions this library has.

use crate::{
    index, invalid, matches_filter, tz_key, Airport, AirportData, AirportError, AirportFilter,
    Result, SearchOptions, AIRPORTS,
};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// A function an LLM can call: its name, description and JSON Schema parameters.
///
/// `parameters` is what OpenAI calls `parameters` and Anthropic calls `input_schema`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    /// JSON Schema of the arguments object.
    pub parameters: Value,
}

static TOOLS: Lazy<Vec<ToolDefinition>> = Lazy::new(|| {
    let mut tools: Vec<ToolDefinition> =
        serde_json::from_str(include_str!("../data/tools.json")).expect("Failed to parse tools");
    if !cfg!(feature = "time") {
        tools.retain(|t| !TIME_TOOLS.contains(&t.name.as_str()));
    }
    tools
});

/// Tools that need the `time` feature.
const TIME_TOOLS: [&str; 3] = ["getUtcOffset", "getLocalTime", "formatAirportTime"];

/// Longest string accepted for any argument, whatever its schema says.
const MAX_STRING_CHARS: usize = 1000;

/// The tool definitions to pass to an LLM. Run the calls it makes with [`execute_tool`].
pub fn airport_tools() -> &'static [ToolDefinition] {
    &TOOLS
}

/// Runs a tool from [`airport_tools`] with arguments shaped like its JSON Schema.
///
/// The arguments are checked against the schema first, so calls written by an LLM can be
/// passed in directly. Unlike airport-data-js, arguments that the schema does not declare
/// are rejected: ignoring a misspelled filter would return wrong results.
///
/// Result fields are named as in this crate's structs (`with_scheduled_service`, `utc_offset`).
///
/// # Errors
/// [`crate::AirportError::InvalidInput`] for an unknown tool or invalid arguments, and
/// whatever the underlying function returns.
///
/// # Example
/// ```
/// use airport_data::execute_tool;
/// use serde_json::json;
/// let airport = execute_tool("getAirportByIata", &json!({ "iataCode": "LHR" })).unwrap();
/// assert_eq!(airport["icao"], "EGLL");
/// assert!(execute_tool("getAirportByIata", &json!({ "iataCode": "LHRX" })).is_err());
/// ```
pub fn execute_tool(name: &str, args: &Value) -> Result<Value> {
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| {
        let shown: String = name.chars().take(64).collect();
        let names: Vec<&str> = TOOLS.iter().map(|t| t.name.as_str()).collect();
        invalid(format!(
            "Unknown tool: {}. Available tools: {}",
            shown,
            names.join(", ")
        ))
    })?;
    let problems = problems(&tool.parameters, args);
    if !problems.is_empty() {
        return Err(invalid(format!(
            "Invalid arguments for {}: {}",
            name,
            problems.join("; ")
        )));
    }
    dispatch(name, &Args(args))
}

// ---------------------------------------------------------------------------
// Argument validation: the JSON Schema keywords used in data/tools.json
// ---------------------------------------------------------------------------

fn problems(schema: &Value, args: &Value) -> Vec<String> {
    let Some(args) = args.as_object() else {
        return vec![format!(
            "arguments must be an object, got {}",
            describe(args)
        )];
    };
    let mut problems = Vec::new();
    for key in strings(&schema["required"]) {
        if !args.contains_key(key) {
            problems.push(format!("{} is required", key));
        }
    }
    for (key, value) in args {
        let problem = match schema["properties"].get(key) {
            Some(property) => check(key, key, value, property).err(),
            None => Some(format!(
                "{} is not a known argument",
                key.chars().take(64).collect::<String>()
            )),
        };
        problems.extend(problem);
    }
    problems
}

fn check(name: &str, path: &str, value: &Value, schema: &Value) -> std::result::Result<(), String> {
    let limit = |key: &str| schema.get(key).and_then(Value::as_u64).map(|n| n as usize);
    match schema["type"].as_str() {
        Some("string") => {
            let Some(text) = value.as_str() else {
                return Err(format!(
                    "{} must be a string, got {}",
                    path,
                    describe(value)
                ));
            };
            let len = text.chars().count();
            let max = limit("maxLength").unwrap_or(MAX_STRING_CHARS);
            if len > max {
                return Err(format!("{} must have at most {} characters", path, max));
            }
            if let Some(min) = limit("minLength").filter(|&min| len < min) {
                return Err(format!("{} must have at least {} characters", path, min));
            }
            let text = canonical(name, text);
            if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
                if !matches_pattern(pattern, &text) {
                    return Err(format!("{} does not match {}", path, pattern));
                }
            }
            let allowed = strings(&schema["enum"]);
            if !allowed.is_empty() && !allowed.contains(&text.as_str()) {
                return Err(format!("{} must be one of {}", path, allowed.join(", ")));
            }
        }
        Some(kind @ ("number" | "integer")) => {
            let Some(n) = value.as_f64() else {
                return Err(format!(
                    "{} must be a number, got {}",
                    path,
                    describe(value)
                ));
            };
            if kind == "integer" && n.fract() != 0.0 {
                return Err(format!("{} must be an integer", path));
            }
            if let Some(min) = schema["minimum"].as_f64().filter(|&min| n < min) {
                return Err(format!("{} must be >= {}", path, min));
            }
            if let Some(max) = schema["maximum"].as_f64().filter(|&max| n > max) {
                return Err(format!("{} must be <= {}", path, max));
            }
        }
        Some("boolean") => {
            if !value.is_boolean() {
                return Err(format!(
                    "{} must be a boolean, got {}",
                    path,
                    describe(value)
                ));
            }
        }
        Some("array") => {
            let Some(items) = value.as_array() else {
                return Err(format!(
                    "{} must be an array, got {}",
                    path,
                    describe(value)
                ));
            };
            if let Some(min) = limit("minItems").filter(|&min| items.len() < min) {
                return Err(format!("{} must have at least {} item(s)", path, min));
            }
            if let Some(max) = limit("maxItems").filter(|&max| items.len() > max) {
                return Err(format!("{} must have at most {} item(s)", path, max));
            }
            for (i, item) in items.iter().enumerate() {
                check(name, &format!("{}[{}]", path, i), item, &schema["items"])?;
            }
        }
        _ => return Err(format!("{} has an unsupported schema type", path)),
    }
    Ok(())
}

/// The value as the library compares it: trimmed, continents in upper case and airport
/// types in lower case.
fn canonical(name: &str, text: &str) -> String {
    let text = text.trim();
    match name {
        "continent" | "continentCode" => text.to_uppercase(),
        "type" | "types" => text.to_lowercase(),
        _ => text.to_string(),
    }
}

/// Matches the patterns used in the schemas, which are all `^[A-Za-z]{n}$` or
/// `^[A-Za-z0-9]{n,m}$`. Any other pattern matches nothing (a test covers all of them).
fn matches_pattern(pattern: &str, text: &str) -> bool {
    let Some((digits, min, max)) = parse_pattern(pattern) else {
        return false;
    };
    (min..=max).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || (digits && b.is_ascii_digit()))
}

fn parse_pattern(pattern: &str) -> Option<(bool, usize, usize)> {
    let (class, count) = pattern
        .strip_prefix("^[")?
        .strip_suffix("}$")?
        .split_once("]{")?;
    let digits = match class {
        "A-Za-z" => false,
        "A-Za-z0-9" => true,
        _ => return None,
    };
    let (min, max) = count.split_once(',').unwrap_or((count, count));
    Some((digits, min.parse().ok()?, max.parse().ok()?))
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn describe(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

/// Arguments that passed `problems`, so a missing value means it was not given.
struct Args<'a>(&'a Value);

impl Args<'_> {
    fn str(&self, key: &str) -> &str {
        self.0[key].as_str().unwrap_or_default()
    }
    fn text(&self, key: &str) -> Option<String> {
        self.0.get(key)?.as_str().map(|s| canonical(key, s))
    }
    fn number(&self, key: &str) -> Option<f64> {
        self.0.get(key)?.as_f64()
    }
    fn count(&self, key: &str) -> Option<usize> {
        self.number(key).map(|n| n as usize)
    }
    fn flag(&self, key: &str) -> Option<bool> {
        self.0.get(key)?.as_bool()
    }
    fn list(&self, key: &str) -> Vec<&str> {
        strings(&self.0[key])
    }
    /// The filters shared by several tools. `time` is not part of [`AirportFilter`].
    fn filter(&self) -> impl Fn(&Airport) -> bool {
        let timezone = self.text("time");
        let filter = AirportFilter {
            country_code: self.text("country_code"),
            continent: self.text("continent"),
            airport_type: self.text("type"),
            has_scheduled_service: self.flag("has_scheduled_service"),
            min_runway_ft: self.number("min_runway_ft").map(|n| n.ceil() as i64),
            city_code: self.text("city_code"),
            ..Default::default()
        };
        move |a| {
            matches_filter(a, &filter)
                && timezone
                    .as_deref()
                    .is_none_or(|tz| tz_key(&a.timezone) == tz_key(tz))
        }
    }
    #[cfg(feature = "time")]
    fn date(&self) -> Result<chrono::DateTime<chrono::Utc>> {
        use chrono::{DateTime, Utc};
        let Some(text) = self.text("date") else {
            return Ok(Utc::now());
        };
        DateTime::parse_from_rfc3339(&text)
            .or_else(|_| DateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M%#z"))
            .map(|d| d.with_timezone(&Utc))
            .map_err(|_| {
                invalid(
                    "Invalid date. Provide an ISO 8601 date-time with \"Z\" or a UTC offset, \
                     e.g. \"2026-07-01T09:00:00-04:00\"",
                )
            })
    }
}

fn to_json<T: Serialize + ?Sized>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| invalid(format!("Cannot serialize result: {}", e)))
}

/// An airport's fields plus some extra ones, in a single object.
fn airport_with(airport: &Airport, extra: Value) -> Result<Value> {
    let mut fields = to_json(airport)?;
    if let (Value::Object(fields), Value::Object(extra)) = (&mut fields, extra) {
        fields.extend::<Map<String, Value>>(extra);
    }
    Ok(fields)
}

fn with_distance(airport: &Airport, distance: f64) -> Result<Value> {
    airport_with(airport, json!({ "distance": distance }))
}

fn dispatch(name: &str, args: &Args) -> Result<Value> {
    let db = AirportData::new();
    match name {
        "getAirportByIata" => to_json(db.get_airport_by_iata(args.str("iataCode"))?),
        "getAirportByIcao" => to_json(db.get_airport_by_icao(args.str("icaoCode"))?),
        "getAirportByCountryCode" => {
            to_json(&db.get_airports_by_country_code(args.str("countryCode")))
        }
        "getAirportByContinent" => {
            to_json(&db.get_airports_by_continent(args.str("continentCode")))
        }
        "searchByName" => to_json(&db.search_by_name(args.str("query"))?),
        "findNearbyAirports" => db
            .find_nearby_airports_with_limit(
                args.number("lat").unwrap_or(f64::NAN),
                args.number("lon").unwrap_or(f64::NAN),
                args.number("radiusKm").unwrap_or(100.0),
                args.count("limit").unwrap_or(usize::MAX),
            )
            .iter()
            .map(|n| with_distance(&n.airport, n.distance))
            .collect(),
        "getAirportsByType" => to_json(&db.get_airports_by_type_with_limit(
            args.str("type"),
            args.count("limit").unwrap_or(usize::MAX),
        )),
        "getAutocompleteSuggestions" => {
            to_json(&db.get_autocomplete_suggestions(args.str("query")))
        }
        "calculateDistance" => {
            to_json(&db.calculate_distance(args.str("code1"), args.str("code2"))?)
        }
        "getAirportLinks" => to_json(&db.get_airport_links(args.str("code"))?),
        "getAirportsByTimezone" => {
            let timezone = args.str("timezone");
            if timezone.trim().is_empty() {
                return Err(invalid("Timezone cannot be empty"));
            }
            to_json(&db.get_airports_by_timezone(timezone))
        }
        "findAirports" => {
            let matches = args.filter();
            to_json(&AIRPORTS.iter().filter(|a| matches(a)).collect::<Vec<_>>())
        }
        "getAirportStatsByCountry" => {
            to_json(&db.get_airport_stats_by_country(args.str("countryCode"))?)
        }
        "getAirportStatsByContinent" => {
            to_json(&db.get_airport_stats_by_continent(args.str("continentCode"))?)
        }
        "getLargestAirportsByContinent" => to_json(
            &db.largest_airports_by_continent(
                args.str("continentCode"),
                args.count("limit").unwrap_or(10),
                args.text("sortBy")
                    .map_or(Ok(Default::default()), |s| s.parse())?,
            )?,
        ),
        "getMultipleAirports" => to_json(&db.get_multiple_airports(&args.list("codes"))),
        "calculateDistanceMatrix" => to_json(&db.calculate_distance_matrix(&args.list("codes"))?),
        "findNearestAirport" => {
            // The schema has already checked the coordinates.
            let (lat, lon) = (args.number("lat"), args.number("lon"));
            let (distance, airport) = lat
                .zip(lon)
                .and_then(|(lat, lon)| index::nearest(lat, lon, args.filter()))
                .ok_or_else(|| {
                    AirportError::NotFound("No airport found matching the criteria".to_string())
                })?;
            with_distance(airport, (distance * 100.0).round() / 100.0)
        }
        "validateIataCode" => Ok(db.validate_iata_code(args.str("code")).into()),
        "validateIcaoCode" => Ok(db.validate_icao_code(args.str("code")).into()),
        "getAirportCount" => {
            let matches = args.filter();
            Ok(AIRPORTS.iter().filter(|a| matches(a)).count().into())
        }
        "isAirportOperational" => Ok(db.is_airport_operational(args.str("code"))?.into()),
        "search" => {
            let options = SearchOptions {
                limit: args.count("limit").unwrap_or(10),
                scheduled_only: args.flag("scheduledOnly").unwrap_or(false),
                types: args.list("types").iter().map(|t| t.to_string()).collect(),
                country_code: args.text("country_code"),
                fuzzy: args.flag("fuzzy").unwrap_or(true),
            };
            db.search(args.str("query"), &options)?
                .iter()
                .map(|r| {
                    airport_with(
                        r.airport,
                        json!({ "score": r.score, "match_type": r.match_type.as_str() }),
                    )
                })
                .collect()
        }
        "getAirportsByCity" => to_json(&db.get_airports_by_city(args.str("city"))?),
        "getAirportsByCityCode" => to_json(&db.get_airports_by_city_code(args.str("cityCode"))?),
        #[cfg(feature = "time")]
        "getUtcOffset" => Ok(db.get_utc_offset(args.str("code"), args.date()?)?.into()),
        #[cfg(feature = "time")]
        "getLocalTime" => {
            let t = db.get_local_time(args.str("code"), args.date()?)?;
            Ok(json!({
                "time_zone": t.time_zone,
                "iso": t.iso,
                "date": t.date,
                "time": t.time,
                "utc_offset": t.utc_offset,
                "utc_offset_string": t.utc_offset_string,
                "is_dst": t.is_dst,
            }))
        }
        #[cfg(feature = "time")]
        "formatAirportTime" => Ok(db
            .format_airport_time(args.str("code"), args.date()?, args.str("format"))?
            .into()),
        _ => Err(invalid(format!("Tool not implemented: {}", name))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_is_supported() {
        fn visit(value: &Value) {
            match value {
                Value::Object(map) => {
                    if let Some(p) = map.get("pattern").and_then(Value::as_str) {
                        assert!(parse_pattern(p).is_some(), "{}", p);
                    }
                    map.values().for_each(visit);
                }
                Value::Array(items) => items.iter().for_each(visit),
                _ => {}
            }
        }
        TOOLS.iter().for_each(|t| visit(&t.parameters));
        assert!(matches_pattern("^[A-Za-z0-9]{3,4}$", "80F"));
        assert!(!matches_pattern("^[A-Za-z]{3}$", "80F"));
        assert!(!matches_pattern("^[A-Za-z0-9]{3,4}$", "ABCDE"));
    }
}
