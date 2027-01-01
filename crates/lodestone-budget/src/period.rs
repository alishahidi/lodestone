//! When the day and the month of the budgets began.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};

/// The day and the month of the user's own calendar and clock, as Unix milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    /// When the day began.
    pub day: i64,
    /// When the month began.
    pub month: i64,
}

impl Period {
    /// The one that it is now.
    pub fn now() -> Self {
        Self::at(&ZonedDateTime::now())
    }

    /// The one that `now` is in.
    pub fn at(now: &ZonedDateTime) -> Self {
        let today = now.date();
        Self {
            day: start_of(today, now.time_zone()),
            month: start_of(today.first_of_month(), now.time_zone()),
        }
    }

    /// When each of the last `count` days began, oldest first. The last one is the day of `now`.
    pub fn days(now: &ZonedDateTime, count: u32) -> Vec<i64> {
        let today = now.date();
        let back = (0..count).rev();
        back.filter_map(|n| today.checked_sub(i64::from(n).days()).ok())
            .map(|day| start_of(day, now.time_zone()))
            .collect()
    }
}

/// The first moment of a day. In some places midnight does not exist when summer time begins: then it
/// is the first moment that does.
fn start_of(day: Date, zone: &TimeZone) -> i64 {
    let first = day.to_zoned_datetime(zone.clone());
    first.map_or(0, |at| at.timestamp().as_millisecond())
}

/// A time for people, in milliseconds since 1970: `today at 15:00`, or `on 3 May at 15:00`.
pub fn moment(at: i64) -> String {
    let Ok(at) = Timestamp::from_millisecond(at) else {
        return "at a time that is not known".to_owned();
    };
    let at = at.to_zoned_datetime(TimeZone::system());
    if at.date() == ZonedDateTime::now().date() {
        return at.strftime("today at %H:%M").to_string();
    }
    at.strftime("on %-d %B at %H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use jiff::tz::Offset;

    use super::*;

    fn utc(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> ZonedDateTime {
        let at = date(year, month, day).at(hour, minute, 0, 0);
        at.to_zoned_datetime(TimeZone::UTC).unwrap()
    }

    fn millis(at: &ZonedDateTime) -> i64 {
        at.timestamp().as_millisecond()
    }

    #[test]
    fn the_day_is_the_one_on_the_users_clock() {
        // 22:30 on 30 November in London is 2:00 on 1 December in Tehran.
        let now = utc(2026, 11, 30, 22, 30);
        let tehran = TimeZone::fixed(Offset::from_seconds(3 * 3600 + 1800).unwrap());
        let there = Period::at(&now.with_time_zone(tehran));
        let midnight = millis(&utc(2026, 11, 30, 20, 30));
        assert_eq!((there.day, there.month), (midnight, midnight));

        let here = Period::at(&now);
        assert_eq!(here.day, millis(&utc(2026, 11, 30, 0, 0)));
        assert_eq!(here.month, millis(&utc(2026, 11, 1, 0, 0)));
    }

    #[test]
    fn the_last_days_end_with_today() {
        let now = utc(2027, 1, 2, 9, 0);
        let days = Period::days(&now, 14);
        assert_eq!(days.len(), 14);
        assert_eq!(days[13], Period::at(&now).day);
        assert_eq!(days[0], millis(&utc(2026, 12, 20, 0, 0)));
    }
}
