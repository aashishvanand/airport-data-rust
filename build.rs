use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;

fn main() {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let dest_path = Path::new(&out_dir).join("airports.json.gz");

    let json_data = fs::read("data/airports.json").expect("Failed to read data/airports.json");

    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    let dataset = if std::env::var_os("CARGO_FEATURE_FULL").is_some() {
        minify(&json_data)
    } else {
        lite(&json_data)
    };
    encoder.write_all(&dataset).unwrap();
    let compressed = encoder.finish().unwrap();

    fs::write(&dest_path, &compressed).unwrap();

    println!("cargo:rerun-if-changed=data/airports.json");
    println!("cargo:rerun-if-changed=build.rs");
}

/// The dataset of airport-data-js/lite: only airports with an IATA code, without the URL
/// fields, and with coordinates rounded to 4 decimals (about 11 m).
fn lite(json: &[u8]) -> Vec<u8> {
    let mut airports: Vec<Value> =
        serde_json::from_slice(json).expect("Failed to parse data/airports.json");
    airports.retain(|a| a["iata"].as_str().is_some_and(|code| !code.is_empty()));
    for airport in &mut airports {
        let fields = airport.as_object_mut().expect("airports are objects");
        for url in [
            "wikipedia",
            "website",
            "flightradar24_url",
            "radarbox_url",
            "flightaware_url",
        ] {
            fields.remove(url);
        }
        for key in ["latitude", "longitude"] {
            let degrees = fields[key].as_f64().expect("coordinates are numbers");
            fields[key] = ((degrees * 1e4).round() / 1e4).into();
        }
    }
    serde_json::to_vec(&airports).unwrap()
}

/// Drops the whitespace between JSON tokens, so there is less to decompress and parse.
fn minify(json: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(json.len());
    let (mut in_string, mut escaped) = (false, false);
    for &b in json {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else if b.is_ascii_whitespace() {
            continue;
        } else if b == b'"' {
            in_string = true;
        }
        out.push(b);
    }
    out
}
