use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, Duration, Month, OffsetDateTime, PrimitiveDateTime, Time, Weekday};

use crate::error::{Error, Result};

const DATE_ONLY: &[time::format_description::FormatItem<'static>] =
    format_description!("[year]-[month]-[day]");
const TASKWARRIOR_TIMESTAMP: &[time::format_description::FormatItem<'static>] =
    format_description!("[year][month][day]T[hour][minute][second]Z");

pub fn now_utc() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

pub fn parse_input(input: &str, now: OffsetDateTime) -> Result<OffsetDateTime> {
    let lower = input.trim().to_ascii_lowercase();
    match lower.as_str() {
        "today" => return start_of_day(now.date()),
        "tomorrow" => return start_of_day(now.date() + Duration::days(1)),
        "yesterday" => return start_of_day(now.date() - Duration::days(1)),
        "eod" => return end_of_day(now.date()),
        "eow" => return end_of_week(now.date()),
        "eom" => return end_of_month(now.date()),
        _ => {}
    }

    if let Ok(parsed) = OffsetDateTime::parse(input, &Rfc3339) {
        return Ok(parsed.to_offset(time::UtcOffset::UTC));
    }

    if let Ok(parsed) = PrimitiveDateTime::parse(input, TASKWARRIOR_TIMESTAMP) {
        return Ok(parsed.assume_utc());
    }

    if let Ok(parsed) = Date::parse(input, DATE_ONLY) {
        return start_of_day(parsed);
    }

    Err(Error::ParseDate(input.to_string()))
}

pub fn parse_storage(input: &str) -> Result<OffsetDateTime> {
    OffsetDateTime::parse(input, &Rfc3339)
        .map(|datetime| datetime.to_offset(time::UtcOffset::UTC))
        .map_err(|_| Error::Storage(format!("invalid RFC3339 timestamp: {input}")))
}

pub fn format_storage(datetime: OffsetDateTime) -> Result<String> {
    datetime
        .to_offset(time::UtcOffset::UTC)
        .format(&Rfc3339)
        .map_err(|error| Error::Validation(format!("could not format timestamp: {error}")))
}

pub fn format_short_date(datetime: Option<OffsetDateTime>) -> String {
    datetime
        .map(|value| value.to_offset(time::UtcOffset::UTC).date().to_string())
        .unwrap_or_default()
}

fn start_of_day(date: Date) -> Result<OffsetDateTime> {
    date.with_time(Time::MIDNIGHT)
        .assume_utc()
        .try_into()
        .map_err(|_| Error::Validation("could not create start-of-day timestamp".to_string()))
}

fn end_of_day(date: Date) -> Result<OffsetDateTime> {
    date.with_hms(23, 59, 59)
        .map(|value| value.assume_utc())
        .map_err(|_| Error::Validation("could not create end-of-day timestamp".to_string()))
}

fn end_of_week(date: Date) -> Result<OffsetDateTime> {
    let days_until_sunday = match date.weekday() {
        Weekday::Monday => 6,
        Weekday::Tuesday => 5,
        Weekday::Wednesday => 4,
        Weekday::Thursday => 3,
        Weekday::Friday => 2,
        Weekday::Saturday => 1,
        Weekday::Sunday => 0,
    };
    end_of_day(date + Duration::days(days_until_sunday))
}

fn end_of_month(date: Date) -> Result<OffsetDateTime> {
    let month = date.month();
    let year = date.year();
    let (next_year, next_month) = if month == Month::December {
        (year + 1, Month::January)
    } else {
        (year, month.next())
    };
    let first_of_next = Date::from_calendar_date(next_year, next_month, 1)
        .map_err(|_| Error::Validation("could not create end-of-month timestamp".to_string()))?;
    end_of_day(first_of_next - Duration::days(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_now() -> OffsetDateTime {
        OffsetDateTime::parse("2026-03-13T09:15:30Z", &Rfc3339).unwrap()
    }

    #[test]
    fn parses_relative_keywords() {
        assert_eq!(
            parse_input("today", fixed_now())
                .unwrap()
                .format(&Rfc3339)
                .unwrap(),
            "2026-03-13T00:00:00Z"
        );
        assert_eq!(
            parse_input("eod", fixed_now())
                .unwrap()
                .format(&Rfc3339)
                .unwrap(),
            "2026-03-13T23:59:59Z"
        );
    }

    #[test]
    fn parses_iso_and_taskwarrior_timestamps() {
        assert_eq!(
            parse_input("2026-03-20", fixed_now())
                .unwrap()
                .format(&Rfc3339)
                .unwrap(),
            "2026-03-20T00:00:00Z"
        );
        assert_eq!(
            parse_input("20260320T184500Z", fixed_now())
                .unwrap()
                .format(&Rfc3339)
                .unwrap(),
            "2026-03-20T18:45:00Z"
        );
    }
}
