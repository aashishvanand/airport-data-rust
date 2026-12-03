//! DST-aware local time helpers (feature `time`, on by default).

use crate::{AirportData, AirportError, Result};
use chrono::{DateTime, Datelike, FixedOffset, Offset, TimeZone, Utc};
use chrono_tz::Tz;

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

/// Retired IANA zone names and their current names. The bundled chrono-tz data still
/// knows the old names, but mapping them keeps the reported zone current.
pub(crate) const LEGACY_TIMEZONES: &[(&str, &str)] = &[
    ("America/Godthab", "America/Nuuk"),
    ("America/Pangnirtung", "America/Iqaluit"),
    ("America/Rainy_River", "America/Winnipeg"),
    ("America/Thunder_Bay", "America/Toronto"),
    ("America/Nipigon", "America/Toronto"),
    ("America/Yellowknife", "America/Edmonton"),
    ("America/Montreal", "America/Toronto"),
    ("America/Santa_Isabel", "America/Tijuana"),
    ("America/Buenos_Aires", "America/Argentina/Buenos_Aires"),
    ("America/Indianapolis", "America/Indiana/Indianapolis"),
    ("Europe/Kiev", "Europe/Kyiv"),
    ("Europe/Uzhgorod", "Europe/Kyiv"),
    ("Europe/Zaporozhye", "Europe/Kyiv"),
    ("Asia/Calcutta", "Asia/Kolkata"),
    ("Asia/Katmandu", "Asia/Kathmandu"),
    ("Asia/Rangoon", "Asia/Yangon"),
    ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
    ("Asia/Dacca", "Asia/Dhaka"),
    ("Asia/Thimbu", "Asia/Thimphu"),
    ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
    ("Asia/Choibalsan", "Asia/Ulaanbaatar"),
    ("Asia/Chongqing", "Asia/Shanghai"),
    ("Asia/Harbin", "Asia/Shanghai"),
    ("Asia/Kashgar", "Asia/Urumqi"),
    ("Atlantic/Faeroe", "Atlantic/Faroe"),
    ("Australia/Currie", "Australia/Hobart"),
    ("Pacific/Enderbury", "Pacific/Kanton"),
    ("Pacific/Johnston", "Pacific/Honolulu"),
    ("Pacific/Ponape", "Pacific/Pohnpei"),
    ("Pacific/Truk", "Pacific/Chuuk"),
    ("Africa/Asmera", "Africa/Asmara"),
];

fn current_time_zone_name(name: &str) -> &str {
    LEGACY_TIMEZONES
        .iter()
        .find(|(old, _)| *old == name)
        .map_or(name, |(_, current)| current)
}

fn offset_seconds(tz: Tz, at: DateTime<Utc>) -> i32 {
    at.with_timezone(&tz).offset().fix().local_minus_utc()
}

fn format_offset(seconds: i32) -> String {
    let minutes = seconds / 60;
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    format!("{}{:02}:{:02}", sign, minutes / 60, minutes % 60)
}

impl AirportData {
    /// Resolves an airport (IATA or ICAO code) to its time zone.
    fn airport_time_zone(&self, code: &str) -> Result<Tz> {
        let airport = self.resolve_airport(code)?;
        let name = current_time_zone_name(&airport.timezone);
        name.parse::<Tz>().map_err(|_| {
            AirportError::InvalidInput(format!(
                "Unknown time zone '{}' for airport {}",
                airport.timezone, code
            ))
        })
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

    /// Returns the local date and time at an airport for instant `at`, accounting for
    /// daylight saving time.
    pub fn get_local_time(&self, code: &str, at: DateTime<Utc>) -> Result<AirportLocalTime> {
        let tz = self.airport_time_zone(code)?;
        let local = at.with_timezone(&tz);
        let offset = local.offset().fix().local_minus_utc();

        // The standard offset is the lower of the January/July offsets (works in both
        // hemispheres). When they agree, any other offset is a temporary shift such as
        // Morocco's Ramadan change, which is a negative DST.
        let year = local.year();
        let jan = offset_seconds(tz, Utc.with_ymd_and_hms(year, 1, 1, 0, 0, 0).unwrap());
        let jul = offset_seconds(tz, Utc.with_ymd_and_hms(year, 7, 1, 0, 0, 0).unwrap());
        let standard = jan.min(jul);

        let date = local.format("%Y-%m-%d").to_string();
        let time = local.format("%H:%M:%S").to_string();
        let offset_string = format_offset(offset);
        Ok(AirportLocalTime {
            time_zone: tz.name().to_string(),
            iso: format!("{}T{}{}", date, time, offset_string),
            date,
            time,
            utc_offset: offset as f64 / 3600.0,
            utc_offset_string: offset_string,
            is_dst: offset != standard,
            local: local.fixed_offset(),
        })
    }

    /// Formats instant `at` in an airport's local time with a `chrono` format string
    /// (`strftime`-style). An empty format means [`DEFAULT_TIME_FORMAT`]
    /// ("Nov 10, 2026, 9:00 AM").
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
        Ok(at
            .with_timezone(&tz)
            .format_with_items(items.into_iter())
            .to_string())
    }
}
