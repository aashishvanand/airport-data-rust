//! DST-aware local time helpers (feature `time`, on by default).

use crate::{AirportData, AirportError, Result};
use chrono::{DateTime, Datelike, FixedOffset, Offset, TimeZone, Utc};
use chrono_tz::{OffsetComponents, Tz};
use std::fmt::Write as _;

use crate::tz_data::{TZ_BACKWARD_LINKS, TZ_RENAMES};

/// The format [`AirportData::format_airport_time`] uses when given an empty format,
/// e.g. "Nov 10, 2026, 9:00 AM".
pub const DEFAULT_TIME_FORMAT: &str = "%b %-d, %Y, %-I:%M %p";

/// The local time at an airport for a given instant.
#[derive(Debug, Clone, PartialEq)]
pub struct AirportLocalTime {
    /// IANA time zone of the airport (e.g. "America/New_York").
    pub time_zone: String,
    /// Local date-time with offset in ISO 8601 form, e.g. "2026-11-10T07:00:00-05:00".
    pub iso: String,
    /// Local calendar date, "YYYY-MM-DD".
    pub date: String,
    /// Local wall-clock time, "HH:MM:SS" (24-hour).
    pub time: String,
    /// UTC offset in hours at that instant (e.g. -5.0, 5.5).
    pub utc_offset: f64,
    /// UTC offset as "+HH:MM" / "-HH:MM".
    pub utc_offset_string: String,
    /// Whether daylight saving time is in effect at that instant.
    pub is_dst: bool,
    /// The instant as a local date-time with its fixed UTC offset.
    pub local: DateTime<FixedOffset>,
}

/// Names to try for a stored zone, best first: the current name, its retired spellings,
/// the stored name, then the zone each of those links to in 'backward'. The bundled
/// chrono-tz data knows every name, so the first candidate normally wins; the rest keep
/// the lookup the same as in airport-data-python and the other ports.
pub(crate) fn zone_candidates(name: &str) -> Vec<&str> {
    let current = crate::tz_key(name);
    let mut names = vec![current];
    names.extend(
        TZ_RENAMES
            .iter()
            .filter(|(_, now)| *now == current)
            .map(|(old, _)| *old),
    );
    names.push(name);
    for i in 0..names.len() {
        if let Ok(k) = TZ_BACKWARD_LINKS.binary_search_by(|(link, _)| (*link).cmp(names[i])) {
            names.push(TZ_BACKWARD_LINKS[k].1);
        }
    }
    let mut seen = Vec::with_capacity(names.len());
    names.retain(|n| {
        if seen.contains(n) {
            false
        } else {
            seen.push(*n);
            true
        }
    });
    names
}

fn offset_seconds(tz: Tz, at: DateTime<Utc>) -> i32 {
    at.with_timezone(&tz).offset().fix().local_minus_utc()
}

/// UTC offsets (seconds) on 1 January and 1 July of a year.
fn year_offsets(tz: Tz, year: i32) -> Option<(i32, i32)> {
    let at = |month| Utc.with_ymd_and_hms(year, month, 1, 0, 0, 0).single();
    Some((offset_seconds(tz, at(1)?), offset_seconds(tz, at(7)?)))
}

/// Whether a zone keeps `offset` from `local` to 1 January of the next year, checked on
/// the 1st and 15th of each remaining month. A temporary shift such as Morocco's Ramadan
/// change (about a month) ends before then; a permanent change does not.
fn holds_until_next_year(tz: Tz, local: &DateTime<Tz>, offset: i32) -> bool {
    (1..=12).all(|month| {
        [1, 15].iter().all(|&day| {
            match Utc
                .with_ymd_and_hms(local.year(), month, day, 0, 0, 0)
                .single()
            {
                Some(d) if d > local.with_timezone(&Utc) => offset_seconds(tz, d) == offset,
                _ => true,
            }
        })
    })
}

/// Whether `local` is shifted from its zone's standard offset.
///
/// The standard offset is the lower of the January/July offsets, which works in both
/// hemispheres and counts a temporary backward shift (Morocco's Ramadan change, a
/// negative DST) as DST.
///
/// A permanent change of the standard offset is not DST. When the new offset holds from
/// `local` through all of the next year: a backward change is the new standard (Moscow, October 2014;
/// Morocco, October 2026); a forward one asks the zone's DST offset, which tells a DST
/// period later made permanent (Turkey, summer 2016) from a new standard (Turkey after
/// September 2016). It is only read for forward shifts because zones with negative DST
/// record it differently depending on how the tz database was compiled.
/// Same rule as airport-data-js and airport-data-python.
fn is_dst(tz: Tz, local: &DateTime<Tz>, offset: i32) -> bool {
    let year = local.year();
    let Some((jan, jul)) = year_offsets(tz, year) else {
        return false;
    };
    let standard = jan.min(jul);
    if offset == standard {
        return false;
    }
    if year_offsets(tz, year + 1) == Some((offset, offset))
        && holds_until_next_year(tz, local, offset)
    {
        return offset > standard && !local.offset().dst_offset().is_zero();
    }
    true
}

fn format_offset(seconds: i32) -> String {
    let minutes = seconds / 60;
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    format!("{}{:02}:{:02}", sign, minutes / 60, minutes % 60)
}

impl AirportData {
    /// Resolves an airport (IATA or ICAO code) to its stored time zone name and a zone.
    fn airport_zone(&self, code: &str) -> Result<(&str, Tz)> {
        let airport = self.resolve_airport(code)?;
        zone_candidates(&airport.timezone)
            .into_iter()
            .find_map(|name| name.parse::<Tz>().ok())
            .map(|tz| (airport.timezone.as_str(), tz))
            .ok_or_else(|| {
                AirportError::InvalidInput(format!(
                    "Unknown time zone '{}' for airport {}",
                    airport.timezone, code
                ))
            })
    }

    /// Resolves an airport (IATA or ICAO code) to its time zone.
    fn airport_time_zone(&self, code: &str) -> Result<Tz> {
        self.airport_zone(code).map(|(_, tz)| tz)
    }

    /// Returns an airport's real UTC offset in hours at instant `at`, accounting for
    /// daylight saving time. Prefer this over [`crate::Airport::utc`], which is a July
    /// snapshot.
    ///
    /// # Example
    /// ```
    /// use airport_data::AirportData;
    /// use chrono::{TimeZone, Utc};
    /// let db = AirportData::new();
    /// let july = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap();
    /// assert_eq!(db.get_utc_offset("JFK", july).unwrap(), -4.0);
    /// ```
    pub fn get_utc_offset(&self, code: &str, at: DateTime<Utc>) -> Result<f64> {
        let tz = self.airport_time_zone(code)?;
        Ok(offset_seconds(tz, at) as f64 / 3600.0)
    }

    /// [`AirportData::get_utc_offset`] for the current moment.
    pub fn get_utc_offset_now(&self, code: &str) -> Result<f64> {
        self.get_utc_offset(code, Utc::now())
    }

    /// Returns the local date and time at an airport for instant `at`, accounting for
    /// daylight saving time.
    pub fn get_local_time(&self, code: &str, at: DateTime<Utc>) -> Result<AirportLocalTime> {
        let (zone, tz) = self.airport_zone(code)?;
        let local = at.with_timezone(&tz);
        let offset = local.offset().fix().local_minus_utc();
        let is_dst = is_dst(tz, &local, offset);

        let date = local.format("%Y-%m-%d").to_string();
        let time = local.format("%H:%M:%S").to_string();
        let offset_string = format_offset(offset);
        Ok(AirportLocalTime {
            time_zone: zone.to_string(),
            iso: format!("{}T{}{}", date, time, offset_string),
            date,
            time,
            utc_offset: offset as f64 / 3600.0,
            utc_offset_string: offset_string,
            is_dst,
            local: local.fixed_offset(),
        })
    }

    /// [`AirportData::get_local_time`] for the current moment.
    pub fn get_local_time_now(&self, code: &str) -> Result<AirportLocalTime> {
        self.get_local_time(code, Utc::now())
    }

    /// Formats instant `at` in an airport's local time with a `chrono` format string
    /// (`strftime`-style). An empty format means [`DEFAULT_TIME_FORMAT`]
    /// ("Nov 10, 2026, 9:00 AM"). Month and day names are always English.
    ///
    /// # Example
    /// ```
    /// use airport_data::AirportData;
    /// use chrono::{TimeZone, Utc};
    /// let db = AirportData::new();
    /// let at = Utc.with_ymd_and_hms(2026, 11, 10, 0, 0, 0).unwrap();
    /// assert_eq!(db.format_airport_time("NRT", at, "").unwrap(), "Nov 10, 2026, 9:00 AM");
    /// assert_eq!(db.format_airport_time("NRT", at, "%H:%M %Z").unwrap(), "09:00 JST");
    /// ```
    pub fn format_airport_time(
        &self,
        code: &str,
        at: DateTime<Utc>,
        format: &str,
    ) -> Result<String> {
        let tz = self.airport_time_zone(code)?;
        let format = if format.is_empty() {
            DEFAULT_TIME_FORMAT
        } else {
            format
        };
        let items: Vec<_> = chrono::format::StrftimeItems::new(format).collect();
        if items
            .iter()
            .any(|i| matches!(i, chrono::format::Item::Error))
        {
            return Err(AirportError::InvalidInput(format!(
                "Invalid time format: {}",
                format
            )));
        }
        // `to_string` panics if formatting fails; report it as an error instead.
        let mut out = String::new();
        write!(
            out,
            "{}",
            at.with_timezone(&tz).format_with_items(items.into_iter())
        )
        .map_err(|_| AirportError::InvalidInput(format!("Invalid time format: {}", format)))?;
        Ok(out)
    }

    /// [`AirportData::format_airport_time`] for the current moment.
    pub fn format_airport_time_now(&self, code: &str, format: &str) -> Result<String> {
        self.format_airport_time(code, Utc::now(), format)
    }
}
