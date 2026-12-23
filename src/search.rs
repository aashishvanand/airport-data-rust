//! Ranked search, city lookups and text normalization (ported from airport-data-js).

use crate::{Airport, AirportData, AirportError, Result, AIRPORTS};
use once_cell::sync::Lazy;
use std::collections::{HashMap, HashSet};

/// Which field produced a [`SearchResult`] match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MatchType {
    Iata,
    Icao,
    CityCode,
    City,
    Name,
    Fuzzy,
}

impl MatchType {
    /// The name used by the other airport-data libraries ("iata", "city_code", ...).
    pub fn as_str(&self) -> &'static str {
        match self {
            MatchType::Iata => "iata",
            MatchType::Icao => "icao",
            MatchType::CityCode => "city_code",
            MatchType::City => "city",
            MatchType::Name => "name",
            MatchType::Fuzzy => "fuzzy",
        }
    }
}

impl std::fmt::Display for MatchType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Options for [`AirportData::search`].
#[derive(Debug, Clone)]
pub struct SearchOptions {
    /// Maximum number of results (1-100, default 10).
    pub limit: usize,
    /// Only return airports with scheduled commercial service.
    pub scheduled_only: bool,
    /// Restrict to these airport types (e.g. `"large_airport"`). Empty means all.
    pub types: Vec<String>,
    /// Restrict to a 2-letter country code (case-insensitive).
    pub country_code: Option<String>,
    /// Allow typo-tolerant matching (default `true`).
    pub fuzzy: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        SearchOptions {
            limit: 10,
            scheduled_only: false,
            types: Vec::new(),
            country_code: None,
            fuzzy: true,
        }
    }
}

/// An airport returned by [`AirportData::search`], with ranking details.
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub airport: &'static Airport,
    /// Relevance score (higher is better). Only meaningful for ordering.
    pub score: f64,
    /// The field that produced the match.
    pub match_type: MatchType,
}

// ---------------------------------------------------------------------------
// Text normalization
// ---------------------------------------------------------------------------

/// Lowercase letters whose canonical decomposition (NFD) is an ASCII letter plus
/// combining marks, generated from the Unicode database: FOLD_FROM[i] -> FOLD_TO[i].
const FOLD_FROM: &str = "àáâãäåçèéêëìíîïñòóôõöùúûüýÿāăąćĉċčďēĕėęěĝğġģĥĩīĭįĵķĺļľńņňōŏőŕŗřśŝşšţťũūŭůűųŵŷźżžơưǎǐǒǔǖǘǚǜǟǡǧǩǫǭǰǵǹǻȁȃȅȇȉȋȍȏȑȓȕȗșțȟȧȩȫȭȯȱȳḁḃḅḇḉḋḍḏḑḓḕḗḙḛḝḟḡḣḥḧḩḫḭḯḱḳḵḷḹḻḽḿṁṃṅṇṉṋṍṏṑṓṕṗṙṛṝṟṡṣṥṧṩṫṭṯṱṳṵṷṹṻṽṿẁẃẅẇẉẋẍẏẑẓẕẖẗẘẙạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";
const FOLD_TO: &str = "aaaaaaceeeeiiiinooooouuuuyyaaaccccdeeeeegggghiiiijklllnnnooorrrssssttuuuuuuwyzzzouaiouuuuuaagkoojgnaaaeeiioorruusthaeooooyabbbcdddddeeeeefghhhhhiikkkllllmmmnnnnoooopprrrrsssssttttuuuuuvvwwwwwxxyzzzhtwyaaaaaaaaaaaaeeeeeeeeiioooooooooooouuuuuuuyyyy";

static FOLD: Lazy<HashMap<char, char>> =
    Lazy::new(|| FOLD_FROM.chars().zip(FOLD_TO.chars()).collect());

/// Latin letters that canonical decomposition does not split.
fn transliterate(c: char) -> Option<&'static str> {
    Some(match c {
        'ø' => "o",
        'ł' => "l",
        'ß' => "ss",
        'đ' => "d",
        'æ' => "ae",
        'œ' => "oe",
        'ð' => "d",
        'þ' => "th",
        'ı' => "i",
        _ => return None,
    })
}

/// Lowercases, strips diacritics ("Zürich" -> "zurich"), folds letters that do not
/// decompose ("Tromsø" -> "tromso"), and collapses everything that is not a-z or 0-9
/// into single spaces. Matches airport-data-js.
pub fn normalize_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut pending_space = false;
    let push = |out: &mut String, s: &str, pending: &mut bool| {
        if *pending && !out.is_empty() {
            out.push(' ');
        }
        *pending = false;
        out.push_str(s);
    };
    for c in value.to_lowercase().chars() {
        if ('\u{300}'..='\u{36f}').contains(&c) {
            continue; // combining mark
        }
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            let mut buf = [0u8; 4];
            push(&mut out, c.encode_utf8(&mut buf), &mut pending_space);
        } else if let Some(t) = transliterate(c) {
            push(&mut out, t, &mut pending_space);
        } else if let Some(f) = FOLD.get(&c) {
            let mut buf = [0u8; 4];
            push(&mut out, f.encode_utf8(&mut buf), &mut pending_space);
        } else {
            pending_space = true;
        }
    }
    out
}

/// Strips qualifiers from a municipality: "Paris (Orly, Val-de-Marne)" -> "Paris".
fn city_base(city: &str) -> &str {
    city.split(['(', ',']).next().unwrap_or("").trim()
}

// ---------------------------------------------------------------------------
// Indexes
// ---------------------------------------------------------------------------

struct SearchKey {
    name: String,
    name_tokens: Vec<String>,
    city: String,
    city_base: String,
}

struct SearchIndex {
    keys: Vec<SearchKey>,
    importance: Vec<f64>,
    by_city: HashMap<String, Vec<usize>>,
    by_city_code: HashMap<String, Vec<usize>>,
}

/// Importance bonus used to break ties: large scheduled airports first, then airports
/// with an IATA code, then longer runways.
fn importance_score(a: &Airport) -> f64 {
    let mut score = if a.iata.is_empty() { 0.0 } else { 15.0 };
    if let Some(runway) = a.runway_length {
        if runway > 0 {
            score += (runway.min(16000) as f64) / 1000.0;
        }
    }
    score += match a.airport_type.as_str() {
        "large_airport" => 60.0,
        "medium_airport" => 30.0,
        "small_airport" => 10.0,
        "closed" => -100.0,
        _ => -10.0,
    };
    if a.scheduled_service {
        score += 40.0;
    }
    score
}

static INDEX: Lazy<SearchIndex> = Lazy::new(|| {
    let mut keys = Vec::with_capacity(AIRPORTS.len());
    let mut importance = Vec::with_capacity(AIRPORTS.len());
    let mut by_city: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_city_code: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, a) in AIRPORTS.iter().enumerate() {
        let name = normalize_text(&a.airport);
        let key = SearchKey {
            name_tokens: name.split_whitespace().map(str::to_string).collect(),
            name,
            city: normalize_text(&a.city),
            city_base: normalize_text(city_base(&a.city)),
        };
        if !a.city.is_empty() {
            if !key.city.is_empty() {
                by_city.entry(key.city.clone()).or_default().push(i);
            }
            if !key.city_base.is_empty() && key.city_base != key.city {
                by_city.entry(key.city_base.clone()).or_default().push(i);
            }
        }
        if !a.city_code.is_empty() {
            by_city_code.entry(a.city_code.clone()).or_default().push(i);
        }
        keys.push(key);
        importance.push(importance_score(a));
    }
    SearchIndex {
        keys,
        importance,
        by_city,
        by_city_code,
    }
});

/// Former, English and local city names that differ from the stored municipality,
/// mapped to IATA city codes. Keys are normalized.
fn city_aliases(key: &str) -> &'static [&'static str] {
    match key {
        // Former names
        "bangalore" => &["BLR"],
        "bombay" => &["BOM"],
        "madras" => &["MAA"],
        "calcutta" => &["CCU"],
        "poona" => &["PNQ"],
        "trivandrum" => &["TRV"],
        "cochin" => &["COK"],
        "peking" => &["BJS"],
        "canton" => &["CAN"],
        "saigon" => &["SGN"],
        "rangoon" => &["RGN"],
        "kiev" => &["IEV"],
        "leningrad" => &["LED"],
        // English names where the data uses a local or district name
        "delhi" => &["DEL"],
        "goa" => &["GOI", "GOX"],
        "athens" => &["ATH"],
        "brussels" => &["BRU"],
        "taipei" => &["TPE"],
        "nagoya" => &["NGO"],
        "macau" | "macao" => &["MFM"],
        "florence" => &["FLR"],
        "venice" => &["VCE"],
        "naples" => &["NAP"],
        "cologne" => &["CGN"],
        "saint petersburg" | "st petersburg" => &["LED"],
        "rio" => &["RIO"],
        "izmir" => &["IZM"],
        // Local names where the data uses the English name
        "roma" => &["ROM"],
        "milano" => &["MIL"],
        "moskva" => &["MOW"],
        "wien" => &["VIE"],
        "praha" => &["PRG"],
        "lisboa" => &["LIS"],
        "geneve" => &["GVA"],
        "bruxelles" => &["BRU"],
        "munchen" => &["MUC"],
        "koln" => &["CGN"],
        _ => &[],
    }
}

/// Levenshtein distance of two ASCII strings, returning `max + 1` once it exceeds `max`.
/// Edit distance of a multi-word query against a name ("john f kenedy" -> John F.
/// Kennedy). Every query word must match some name word, as a prefix (0 edits) or
/// within the word's own typo budget; the summed edits must stay within `max_edits`.
/// Returns `max_edits + 1` when the name does not match.
fn multi_token_distance<'a>(
    q_tokens: &[&'a str],
    name_tokens: &'a [String],
    max_edits: usize,
    cache: &mut HashMap<(&'a str, &'a str), usize>,
) -> usize {
    // Every query word must match a different name word; the edits add up and the total
    // must stay within the query's budget ("john f kenedy" -> John F. Kennedy, but not
    // "john john kenedy", which has one "john" too many). The cheapest assignment wins.
    if q_tokens.len() > name_tokens.len() {
        return max_edits + 1;
    }
    let mut candidates: Vec<Vec<(usize, usize)>> = Vec::with_capacity(q_tokens.len());
    for &token in q_tokens {
        let mut options = Vec::new();
        for (j, name) in name_tokens.iter().enumerate() {
            let d = *cache.entry((token, name.as_str())).or_insert_with(|| {
                if name.starts_with(token) {
                    return 0;
                }
                let budget = match token.len() {
                    n if n >= 8 => 2,
                    n if n >= 4 => 1,
                    _ => 0,
                };
                let d = bounded_edit_distance(token.as_bytes(), name.as_bytes(), budget);
                if d > budget {
                    max_edits + 1
                } else {
                    d
                }
            });
            if d <= max_edits {
                options.push((d, j));
            }
        }
        if options.is_empty() {
            return max_edits + 1;
        }
        options.sort_unstable();
        candidates.push(options);
    }
    // Words with the fewest options first, so dead ends are found early.
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by_key(|&k| candidates[k].len());
    let mut best = max_edits + 1;
    let mut used = vec![false; name_tokens.len()];
    assign_words(&candidates, &order, 0, 0, &mut used, &mut best);
    best
}

/// Depth-first search for the cheapest assignment of query words to distinct name words.
fn assign_words(
    candidates: &[Vec<(usize, usize)>],
    order: &[usize],
    pos: usize,
    total: usize,
    used: &mut [bool],
    best: &mut usize,
) {
    if total >= *best {
        return;
    }
    if pos == order.len() {
        *best = total;
        return;
    }
    for &(d, j) in &candidates[order[pos]] {
        if total + d >= *best {
            break;
        }
        if used[j] {
            continue;
        }
        used[j] = true;
        assign_words(candidates, order, pos + 1, total + d, used, best);
        used[j] = false;
    }
}

/// Whether each query word starts a different name word ("john john" needs two "john"s).
/// A small bipartite match: a word takes a free name word, or moves its owner elsewhere.
fn prefixes_distinct_words(q_tokens: &[&str], name_tokens: &[String]) -> bool {
    fn place(
        qi: usize,
        q_tokens: &[&str],
        name_tokens: &[String],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for (ni, name) in name_tokens.iter().enumerate() {
            if seen[ni] || !name.starts_with(q_tokens[qi]) {
                continue;
            }
            seen[ni] = true;
            let free = match owner[ni] {
                None => true,
                Some(other) => place(other, q_tokens, name_tokens, owner, seen),
            };
            if free {
                owner[ni] = Some(qi);
                return true;
            }
        }
        false
    }
    if q_tokens.len() > name_tokens.len() {
        return false;
    }
    let mut owner = vec![None; name_tokens.len()];
    (0..q_tokens.len()).all(|qi| {
        let mut seen = vec![false; name_tokens.len()];
        place(qi, q_tokens, name_tokens, &mut owner, &mut seen)
    })
}

fn bounded_edit_distance(a: &[u8], b: &[u8], max: usize) -> usize {
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        curr[0] = i;
        let mut row_min = curr[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(curr[j]);
        }
        if row_min > max {
            return max + 1;
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

/// Returns the airports at `indices`, major airports first, keeping order for ties.
fn sorted_by_importance(indices: &[usize]) -> Vec<&'static Airport> {
    let index = &*INDEX;
    let mut ordered = indices.to_vec();
    ordered.sort_by(|&x, &y| index.importance[y].total_cmp(&index.importance[x]));
    ordered.into_iter().map(|i| &AIRPORTS[i]).collect()
}

/// Shared ranking used by `search` and `get_autocomplete_suggestions`.
/// `country_code` must already be uppercase.
pub(crate) fn ranked_search(
    query: &str,
    opts: &SearchOptions,
    country_code: Option<&str>,
) -> Vec<(usize, f64, MatchType)> {
    let q = normalize_text(query);
    if q.len() < 2 {
        return Vec::new();
    }
    let upper = query.trim().to_uppercase();
    let q_tokens: Vec<&str> = q.split(' ').collect();
    let max_edits = if q.len() >= 8 {
        2
    } else if q.len() >= 4 {
        1
    } else {
        0
    };
    let type_filter: Option<HashSet<String>> = if opts.types.is_empty() {
        None
    } else {
        Some(opts.types.iter().map(|t| t.trim().to_lowercase()).collect())
    };
    let passes = |a: &Airport| -> bool {
        if opts.scheduled_only && !a.scheduled_service {
            return false;
        }
        if let Some(types) = &type_filter {
            if !types.contains(&a.airport_type.to_lowercase()) {
                return false;
            }
        }
        if let Some(cc) = country_code {
            if a.country_code != cc {
                return false;
            }
        }
        true
    };

    let index = &*INDEX;
    let mut matched_city_codes: Vec<String> =
        city_aliases(&q).iter().map(|c| c.to_string()).collect();
    let mut scored: Vec<(usize, f64, MatchType)> = Vec::new();
    let mut token_distances: HashMap<(&str, &str), usize> = HashMap::new();

    for (i, a) in AIRPORTS.iter().enumerate() {
        if !passes(a) {
            continue;
        }
        let key = &index.keys[i];
        let has_city = !key.city.is_empty();
        let hit: Option<(f64, MatchType)> = if !a.iata.is_empty() && a.iata == upper {
            Some((10000.0, MatchType::Iata))
        } else if !a.icao.is_empty() && a.icao == upper {
            Some((9500.0, MatchType::Icao))
        } else if !a.city_code.is_empty() && a.city_code == upper && upper.chars().count() == 3 {
            Some((9000.0, MatchType::CityCode))
        } else if has_city && (key.city == q || key.city_base == q) {
            if !a.city_code.is_empty()
                && a.airport_type != "closed"
                && !matched_city_codes.contains(&a.city_code)
            {
                matched_city_codes.push(a.city_code.clone());
            }
            Some((8000.0, MatchType::City))
        } else if has_city && key.city.starts_with(&q) {
            Some((7000.0, MatchType::City))
        } else if key.name.starts_with(&q) {
            Some((6500.0, MatchType::Name))
        } else if q_tokens
            .iter()
            .all(|t| key.name_tokens.iter().any(|n| n.starts_with(t)))
            && (q_tokens.len() == 1 || prefixes_distinct_words(&q_tokens, &key.name_tokens))
        {
            Some((5000.0, MatchType::Name))
        } else if key.name.contains(&q) {
            Some((4000.0, MatchType::Name))
        } else if has_city && key.city.contains(&q) {
            Some((4000.0, MatchType::City))
        } else if !a.iata.is_empty() && q.len() == 2 && a.iata.starts_with(&upper) {
            Some((3000.0, MatchType::Iata))
        } else if !a.icao.is_empty() && upper.len() >= 3 && a.icao.starts_with(&upper) {
            Some((3000.0, MatchType::Icao))
        } else if opts.fuzzy && max_edits > 0 {
            let mut best = max_edits + 1;
            if has_city {
                best = bounded_edit_distance(q.as_bytes(), key.city.as_bytes(), max_edits);
            }
            if best > 0 {
                if q_tokens.len() == 1 {
                    for token in &key.name_tokens {
                        best = best.min(bounded_edit_distance(
                            q.as_bytes(),
                            token.as_bytes(),
                            max_edits,
                        ));
                        if best <= 1 {
                            break;
                        }
                    }
                } else {
                    best = best.min(multi_token_distance(
                        &q_tokens,
                        &key.name_tokens,
                        max_edits,
                        &mut token_distances,
                    ));
                }
            }
            (best <= max_edits).then_some((1000.0 - best as f64 * 200.0, MatchType::Fuzzy))
        } else {
            None
        };
        if let Some((score, match_type)) = hit {
            scored.push((i, score + index.importance[i], match_type));
        }
    }

    // Metro expansion: an exact city match ("new york") also pulls in the other airports
    // of that city's IATA metro code (EWR is listed under "Newark" but belongs to NYC).
    if !matched_city_codes.is_empty() {
        let mut pos: HashMap<usize, usize> =
            scored.iter().enumerate().map(|(p, s)| (s.0, p)).collect();
        for code in &matched_city_codes {
            for &i in index
                .by_city_code
                .get(code)
                .map(Vec::as_slice)
                .unwrap_or(&[])
            {
                if !passes(&AIRPORTS[i]) {
                    continue;
                }
                let score = 8000.0 + index.importance[i];
                if let Some(&p) = pos.get(&i) {
                    if scored[p].1 < score {
                        scored[p].1 = score;
                        scored[p].2 = MatchType::CityCode;
                    }
                    continue;
                }
                pos.insert(i, scored.len());
                scored.push((i, score, MatchType::CityCode));
            }
        }
    }

    scored.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
    scored.truncate(opts.limit);
    scored
}

impl AirportData {
    /// Unified, ranked airport search across codes, cities and names.
    ///
    /// Ranking: exact IATA > exact ICAO > IATA city/metro code ("NYC", "LON") > exact
    /// city > city prefix > name prefix > name word prefix > substring > typo-tolerant
    /// match. Within each tier, large airports with scheduled service rank first.
    /// Matching is case- and accent-insensitive ("zurich" finds "Zürich"), an exact city
    /// match pulls in the rest of the metro area, and common former names are recognized
    /// ("Bombay", "Peking", "Kiev", "Roma").
    ///
    /// The query must be at most 100 characters with at least 2 Latin letters or digits.
    ///
    /// # Example
    /// ```
    /// use airport_data::{AirportData, SearchOptions};
    /// let db = AirportData::new();
    /// let results = db.search("New York", &SearchOptions::default()).unwrap();
    /// assert_eq!(results[0].airport.iata, "JFK");
    /// let typo = db.search("frankfrut", &SearchOptions::default()).unwrap();
    /// assert_eq!(typo[0].airport.iata, "FRA");
    /// ```
    pub fn search(&self, query: &str, options: &SearchOptions) -> Result<Vec<SearchResult>> {
        if query.chars().count() > 100 {
            return Err(AirportError::InvalidInput(
                "Search query must not exceed 100 characters".to_string(),
            ));
        }
        if normalize_text(query).len() < 2 {
            return Err(AirportError::InvalidInput(
                "Search query must contain at least 2 Latin letters or digits".to_string(),
            ));
        }
        if options.limit < 1 || options.limit > 100 {
            return Err(AirportError::InvalidInput(
                "Invalid limit. Must be between 1 and 100".to_string(),
            ));
        }
        if options.types.iter().any(|t| t.trim().is_empty()) {
            return Err(AirportError::InvalidInput(
                "Invalid types. Airport types must be non-empty strings".to_string(),
            ));
        }
        let country_code = match &options.country_code {
            Some(cc) => {
                let cc = cc.trim();
                if cc.len() != 2 || !cc.chars().all(|c| c.is_ascii_alphabetic()) {
                    return Err(AirportError::InvalidInput(
                        "Invalid country_code. Expected a 2-letter country code, e.g. 'GB'"
                            .to_string(),
                    ));
                }
                Some(cc.to_ascii_uppercase())
            }
            None => None,
        };
        Ok(ranked_search(query, options, country_code.as_deref())
            .into_iter()
            .map(|(i, score, match_type)| SearchResult {
                airport: &AIRPORTS[i],
                score: (score * 100.0).round() / 100.0,
                match_type,
            })
            .collect())
    }

    /// Finds airports serving a city: a case- and accent-insensitive exact match on the
    /// city name, major scheduled-service airports first. Common former and alternative
    /// names are recognized ("Bombay", "Peking", "Athens", "Roma"). Returns an empty
    /// `Vec` when nothing matches. The name must be at most 100 characters.
    ///
    /// Some airports list the municipality they are in rather than the metro area they
    /// serve (EWR is "Newark"); use [`AirportData::get_airports_by_city_code`] for metros.
    pub fn get_airports_by_city(&self, city: &str) -> Result<Vec<&'static Airport>> {
        if city.chars().count() > crate::MAX_QUERY_CHARS {
            return Err(AirportError::InvalidInput(
                "City must not exceed 100 characters".to_string(),
            ));
        }
        let key = normalize_text(city);
        if key.is_empty() {
            return Err(AirportError::InvalidInput(
                "City must be a non-empty string".to_string(),
            ));
        }
        let index = &*INDEX;
        let mut seen = HashSet::new();
        let mut indices = Vec::new();
        let from_city = index.by_city.get(&key).map(Vec::as_slice).unwrap_or(&[]);
        let from_alias = city_aliases(&key).iter().flat_map(|code| {
            index
                .by_city_code
                .get(*code)
                .map(Vec::as_slice)
                .unwrap_or(&[])
        });
        for &i in from_city.iter().chain(from_alias) {
            if seen.insert(i) {
                indices.push(i);
            }
        }
        Ok(sorted_by_importance(&indices))
    }

    /// Finds all airports sharing an IATA city/metro code ("NYC" -> JFK, EWR, LGA, ...;
    /// "LON" -> LHR, LGW, STN, ...), major airports first. Case-insensitive.
    /// Returns an empty `Vec` when nothing matches.
    pub fn get_airports_by_city_code(&self, city_code: &str) -> Result<Vec<&'static Airport>> {
        let code = city_code.trim().to_ascii_uppercase();
        if code.len() != 3 || !code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(AirportError::InvalidInput(
                "Invalid city code format. Please provide a 3-letter code, e.g. 'NYC'".to_string(),
            ));
        }
        Ok(INDEX
            .by_city_code
            .get(&code)
            .map(|indices| sorted_by_importance(indices))
            .unwrap_or_default())
    }

    /// Precomputed normalized airport name, for `search_by_name`.
    pub(crate) fn normalized_name(i: usize) -> &'static str {
        &INDEX.keys[i].name
    }
}
