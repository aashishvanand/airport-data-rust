//! Lazily built lookup indexes: exact-match maps, and a latitude index for geo queries.

use crate::{haversine_distance, tz_key, Airport, AIRPORTS};
use once_cell::sync::Lazy;
use std::collections::HashMap;

type Refs = Vec<&'static Airport>;

/// Airports grouped by one key, each group in dataset order. Codes are stored
/// uppercase and airport types lowercase, so callers convert what they look up.
pub(crate) struct Groups(HashMap<String, Refs>);

impl Groups {
    /// Airports without a value for the key are left out: "" never matches.
    fn new(key: impl Fn(&'static Airport) -> String) -> Self {
        let mut map: HashMap<String, Refs> = HashMap::new();
        for a in AIRPORTS.iter() {
            let k = key(a);
            if !k.is_empty() {
                map.entry(k).or_default().push(a);
            }
        }
        Groups(map)
    }

    pub(crate) fn get(&self, key: &str) -> &[&'static Airport] {
        self.0.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    pub(crate) fn first(&self, key: &str) -> Option<&'static Airport> {
        self.get(key).first().copied()
    }
}

pub(crate) static BY_IATA: Lazy<Groups> = Lazy::new(|| Groups::new(|a| a.iata.to_uppercase()));
pub(crate) static BY_ICAO: Lazy<Groups> = Lazy::new(|| Groups::new(|a| a.icao.to_uppercase()));
pub(crate) static BY_COUNTRY: Lazy<Groups> =
    Lazy::new(|| Groups::new(|a| a.country_code.to_uppercase()));
pub(crate) static BY_CONTINENT: Lazy<Groups> =
    Lazy::new(|| Groups::new(|a| a.continent.to_uppercase()));
pub(crate) static BY_TYPE: Lazy<Groups> =
    Lazy::new(|| Groups::new(|a| a.airport_type.to_lowercase()));
pub(crate) static BY_TIMEZONE: Lazy<Groups> =
    Lazy::new(|| Groups::new(|a| tz_key(&a.timezone).to_string()));

// ---------------------------------------------------------------------------
// Latitude index
// ---------------------------------------------------------------------------

/// A lower bound on the kilometers in one degree of latitude (6371 * PI / 180 is
/// 111.1949...). Rounded down so that floating-point error never skips an airport.
const MIN_KM_PER_DEGREE: f64 = 111.19;

/// Dataset positions sorted by latitude. Two points are at least as far apart as their
/// latitudes, so a query only needs the airports in a band around its own latitude.
static BY_LATITUDE: Lazy<Vec<(f64, usize)>> = Lazy::new(|| {
    let mut rows: Vec<(f64, usize)> = AIRPORTS
        .iter()
        .enumerate()
        .map(|(i, a)| (a.latitude, i))
        .collect();
    rows.sort_by(|x, y| x.0.total_cmp(&y.0));
    rows
});

/// Airports within `radius_km`, nearest first; ties keep dataset order.
pub(crate) fn within(lat: f64, lon: f64, radius_km: f64) -> Vec<(f64, &'static Airport)> {
    let rows = &*BY_LATITUDE;
    let band = radius_km / MIN_KM_PER_DEGREE;
    let start = rows.partition_point(|r| r.0 < lat - band);
    let mut hits: Vec<(f64, usize)> = rows[start..]
        .iter()
        .take_while(|r| r.0 <= lat + band)
        .filter_map(|&(_, i)| {
            let a = &AIRPORTS[i];
            let distance = haversine_distance(lat, lon, a.latitude, a.longitude);
            (distance <= radius_km).then_some((distance, i))
        })
        .collect();
    hits.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    hits.into_iter().map(|(d, i)| (d, &AIRPORTS[i])).collect()
}

/// The nearest airport for which `matches` is true; the first in the dataset wins a tie.
pub(crate) fn nearest(
    lat: f64,
    lon: f64,
    matches: impl Fn(&Airport) -> bool,
) -> Option<(f64, &'static Airport)> {
    let rows = &*BY_LATITUDE;
    let mut above = rows.partition_point(|r| r.0 < lat);
    let mut below = above;
    let mut best: Option<(f64, usize)> = None;
    // Walk outwards from `lat`, always taking the row whose latitude is closer.
    loop {
        let gap_above = rows.get(above).map(|r| r.0 - lat);
        let gap_below = below.checked_sub(1).map(|b| lat - rows[b].0);
        let (gap, i) = match (gap_above, gap_below) {
            (Some(up), down) if down.is_none_or(|d| up <= d) => {
                above += 1;
                (up, rows[above - 1].1)
            }
            (_, Some(down)) => {
                below -= 1;
                (down, rows[below].1)
            }
            _ => break,
        };
        if best.is_some_and(|(d, _)| gap * MIN_KM_PER_DEGREE > d) {
            break; // every remaining airport is further away
        }
        let a = &AIRPORTS[i];
        if !matches(a) {
            continue;
        }
        let distance = haversine_distance(lat, lon, a.latitude, a.longitude);
        if best.is_none_or(|(d, b)| distance < d || (distance == d && i < b)) {
            best = Some((distance, i));
        }
    }
    best.map(|(d, i)| (d, &AIRPORTS[i]))
}
