//! When the day and the month of the budgets began.

use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime, TimeZone};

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
        Self::at(&Local::now())
    }

    /// The one that `now` is in.
    pub fn at<Tz: TimeZone>(now: &DateTime<Tz>) -> Self {
        let today = now.date_naive();
        let first = today.with_day(1).unwrap_or(today);
        Self {
            day: start_of(today, &now.timezone()),
            month: start_of(first, &now.timezone()),
        }
    }

    /// When each of the last `count` days began, oldest first. The last one is the day of `now`.
    pub fn days<Tz: TimeZone>(now: &DateTime<Tz>, count: u64) -> Vec<i64> {
        let today = now.date_naive();
        let back = (0..count).rev();
        back.filter_map(|n| today.checked_sub_days(Days::new(n)))
            .map(|day| start_of(day, &now.timezone()))
            .collect()
    }
}

/// The first moment of a day. In some places midnight does not exist when summer time begins: then it
/// is the first hour that does.
fn start_of<Tz: TimeZone>(day: NaiveDate, zone: &Tz) -> i64 {
    let hours = (0..24).filter_map(|h| NaiveTime::from_hms_opt(h, 0, 0));
    let first = hours
        .filter_map(|time| zone.from_local_datetime(&day.and_time(time)).earliest())
        .next();
    first.map_or(0, |at| at.timestamp_millis())
}

/// A time for people, in milliseconds since 1970: `today at 15:00`, or `on 3 May at 15:00`.
pub fn moment(at: i64) -> String {
    let Some(at) = DateTime::from_timestamp_millis(at).map(|t| t.with_timezone(&Local)) else {
        return "at a time that is not known".to_owned();
    };
    if at.date_naive() == Local::now().date_naive() {
        return at.format("today at %H:%M").to_string();
    }
    at.format("on %-d %B at %H:%M").to_string()
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, Utc};

    use super::*;

    #[test]
    fn the_day_is_the_one_on_the_users_clock() {
        // 22:30 on 30 November in London is 2:00 on 1 December in Tehran.
        let now = Utc.with_ymd_and_hms(2026, 11, 30, 22, 30, 0).unwrap();
        let tehran = FixedOffset::east_opt(3 * 3600 + 1800).unwrap();
        let there = Period::at(&now.with_timezone(&tehran));
        let midnight = Utc.with_ymd_and_hms(2026, 11, 30, 20, 30, 0).unwrap();
        let midnight = midnight.timestamp_millis();
        assert_eq!((there.day, there.month), (midnight, midnight));

        let here = Period::at(&now);
        let day = Utc.with_ymd_and_hms(2026, 11, 30, 0, 0, 0).unwrap();
        let month = Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap();
        assert_eq!(here.day, day.timestamp_millis());
        assert_eq!(here.month, month.timestamp_millis());
    }

    #[test]
    fn the_last_days_end_with_today() {
        let now = Utc.with_ymd_and_hms(2027, 1, 2, 9, 0, 0).unwrap();
        let days = Period::days(&now, 14);
        assert_eq!(days.len(), 14);
        assert_eq!(days[13], Period::at(&now).day);
        let first = Utc.with_ymd_and_hms(2026, 12, 20, 0, 0, 0).unwrap();
        assert_eq!(days[0], first.timestamp_millis());
    }
}
