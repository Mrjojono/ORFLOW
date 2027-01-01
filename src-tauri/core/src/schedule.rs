//! When a pipeline starts by itself. Pure functions: the clock is given.

use chrono::{DateTime, Datelike, Days, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};

#[derive(Debug, Clone, PartialEq)]
pub enum Times {
    /// At this time of the day, in the time zone of the computer. No day: all of them.
    At { time: NaiveTime, days: Vec<Weekday> },
    Every(Duration),
}

/// What starts a pipeline.
#[derive(Debug, Clone, PartialEq)]
pub enum Start {
    Times {
        times: Times,
        /// A time that was missed, the app being closed or the computer asleep, counts later.
        late: bool,
    },
    /// A change in the files that match.
    Files(Vec<String>),
}

impl Times {
    /// The first time after this one.
    pub fn next<Tz: TimeZone>(&self, after: &DateTime<Utc>, zone: &Tz) -> Option<DateTime<Utc>> {
        match self {
            Times::Every(time) => after.checked_add_signed(*time),
            Times::At { time, days } => {
                let today = after.with_timezone(zone).date_naive();
                (0..=8)
                    .filter_map(|n| today.checked_add_days(Days::new(n)))
                    .filter(|day| days.is_empty() || days.contains(&day.weekday()))
                    .filter_map(|day| moment(day, *time, zone))
                    .find(|moment| moment > after)
            }
        }
    }
}

/// The first moment when clocks show this time that day, or the one just after when they jump over it.
fn moment<Tz: TimeZone>(day: NaiveDate, time: NaiveTime, zone: &Tz) -> Option<DateTime<Utc>> {
    (0..=24).find_map(|quarters| {
        let local = day.and_time(time) + Duration::minutes(15 * quarters);
        zone.from_local_datetime(&local).earliest().map(|m| m.with_timezone(&Utc))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Europe::Paris;

    fn at(time: &str, days: &[Weekday]) -> Times {
        Times::At { time: NaiveTime::parse_from_str(time, "%H:%M").unwrap(), days: days.to_vec() }
    }
    fn next(times: &Times, after: &str) -> String {
        let after = DateTime::parse_from_rfc3339(after).unwrap().with_timezone(&Utc);
        times.next(&after, &Paris).unwrap().with_timezone(&Paris).to_rfc3339()
    }

    #[test]
    fn the_next_time_is_after_now_in_the_local_time() {
        assert_eq!(next(&at("09:00", &[]), "2026-07-01T08:59:59+02:00"), "2026-07-01T09:00:00+02:00");
        assert_eq!(next(&at("09:00", &[]), "2026-07-01T09:00:00+02:00"), "2026-07-02T09:00:00+02:00");
        assert_eq!(next(&at("00:30", &[]), "2026-12-31T23:59:00+01:00"), "2027-01-01T00:30:00+01:00");
        assert_eq!(next(&Times::Every(Duration::minutes(90)), "2026-07-01T09:00:00+02:00"), "2026-07-01T10:30:00+02:00");
    }

    #[test]
    fn only_the_chosen_days_count() {
        // The 1st of July 2026 is a Wednesday
        assert_eq!(next(&at("09:00", &[Weekday::Mon, Weekday::Fri]), "2026-07-01T10:00:00+02:00"), "2026-07-03T09:00:00+02:00");
        assert_eq!(next(&at("09:00", &[Weekday::Wed]), "2026-07-01T10:00:00+02:00"), "2026-07-08T09:00:00+02:00");
    }

    #[test]
    fn a_time_that_clocks_skip_or_repeat_counts_once() {
        // Clocks jump from 2:00 to 3:00
        assert_eq!(next(&at("02:30", &[]), "2026-03-29T00:00:00+01:00"), "2026-03-29T03:00:00+02:00");
        assert_eq!(next(&at("02:30", &[]), "2026-03-29T03:00:00+02:00"), "2026-03-30T02:30:00+02:00");
        // From 3:00 back to 2:00
        assert_eq!(next(&at("02:30", &[]), "2026-10-25T00:00:00+02:00"), "2026-10-25T02:30:00+02:00");
        assert_eq!(next(&at("02:30", &[]), "2026-10-25T02:30:00+02:00"), "2026-10-26T02:30:00+01:00");
    }
}
