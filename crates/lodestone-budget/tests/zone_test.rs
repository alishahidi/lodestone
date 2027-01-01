//! The days of a place where the clock changes at midnight. Alone in its file: the zone counts for the whole process.

use chrono::{DateTime, Local, TimeZone};
use lodestone_budget::{moment, Period};

/// As in Havana: on 8 March there is no midnight, and on 1 November there are two.
const ZONE: &str = "CST5CDT,M3.2.0/0,M11.1.0/1";

fn at(millis: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(millis).unwrap()
}

#[test]
fn a_day_begins_with_its_first_moment_when_the_clock_changes() {
    std::env::set_var("TZ", ZONE);
    const MARCH_1: i64 = 1_772_341_200_000;
    // The second midnight: what was used in the hour before it is not counted.
    const NOVEMBER_1: i64 = 1_793_509_200_000;
    for (now, day, month) in [
        // Midnight is left out: the day begins at 1:00.
        (1_772_985_600_000, 1_772_946_000_000, MARCH_1),
        // The day after, in summer time.
        (1_773_072_000_000, 1_773_028_800_000, MARCH_1),
        // Midnight comes twice: the day begins with the second one.
        (1_793_552_400_000, NOVEMBER_1, NOVEMBER_1),
        (1_793_638_800_000, 1_793_595_600_000, NOVEMBER_1),
    ] {
        assert_eq!(Period::at(&at(now)), Period { day, month }, "{now}");
    }
    let days = [
        1_793_419_200_000,
        NOVEMBER_1,
        1_793_595_600_000,
        1_793_682_000_000,
    ];
    assert_eq!(Period::days(&at(1_793_725_200_000), 4), days);

    assert_eq!(moment(1_777_835_100_000), "on 3 May at 15:05");
    assert_eq!(moment(1_793_552_400_000), "on 1 November at 12:00");
    let now = Local::now().timestamp_millis();
    assert!(moment(now).starts_with("today at "), "{}", moment(now));
    assert_eq!(moment(i64::MAX), "at a time that is not known");
}
