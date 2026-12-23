//! `cargo bench` measures lookups; "first load" runs once per process, so it is timed
//! by hand before Criterion starts.

use airport_data::{AirportData, SearchOptions};
use criterion::{criterion_group, Criterion};
use std::hint::black_box;
use std::time::{Duration, Instant};

fn lookups(c: &mut Criterion) {
    let db = AirportData::new();
    c.bench_function("get_airport_by_iata", |b| {
        b.iter(|| db.get_airport_by_iata(black_box("SIN")).unwrap())
    });
    c.bench_function("get_airport_by_icao", |b| {
        b.iter(|| db.get_airport_by_icao(black_box("WSSS")).unwrap())
    });
    c.bench_function("calculate_distance", |b| {
        b.iter(|| db.calculate_distance(black_box("SIN"), black_box("WMKK")))
    });
    c.bench_function("get_airports_by_country_code", |b| {
        b.iter(|| db.get_airports_by_country_code(black_box("SG")))
    });
    c.bench_function("get_airports_by_type", |b| {
        b.iter(|| db.get_airports_by_type(black_box("seaplane_base")))
    });
    c.bench_function("find_nearby_airports 100 km", |b| {
        b.iter(|| db.find_nearby_airports(black_box(51.47), black_box(-0.45), 100.0))
    });
    c.bench_function("find_nearest_airport", |b| {
        b.iter(|| db.find_nearest_airport(black_box(51.47), black_box(-0.45), None))
    });
    let options = SearchOptions::default();
    c.bench_function("search", |b| {
        b.iter(|| db.search(black_box("new york"), &options))
    });
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(2));
    targets = lookups
}

fn main() {
    let start = Instant::now();
    black_box(AirportData::new().all_airports().len());
    println!("first load: {:?}", start.elapsed());
    benches();
    Criterion::default().configure_from_args().final_summary();
}
