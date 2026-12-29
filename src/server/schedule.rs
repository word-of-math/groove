//! What happens when, from the schedule in `home.profile`.

use super::sun;
use crate::home::Ask;
use crate::lang::profile::{self, Clock, Event, Profile};
use jiff::civil::Date;
use jiff::{ToSpan, Zoned};
use serde_json::{Value, json};

/// Where the sun is watched from. Without a place in the profile, the time zone gives a rough idea.
pub fn place(profile: &Profile, now: &Zoned) -> (f64, f64) {
    profile.place.unwrap_or_else(|| (35.0, f64::from(now.offset().seconds()) / 240.0))
}

/// The moment something is due on a day, if there is one.
fn moment(clock: Clock, date: Date, place: (f64, f64), now: &Zoned) -> Option<Zoned> {
    let zone = now.time_zone().clone();
    let from_sun = |universal: f64, after: i32| {
        let midnight = date.at(0, 0, 0, 0).in_tz("UTC").ok()?;
        midnight.checked_add((((universal + f64::from(after)) * 60.0).round() as i64).seconds()).ok().map(|time| time.with_time_zone(zone.clone()))
    };
    match clock {
        Clock::Time(minutes) => date.at((minutes / 60) as i8, (minutes % 60) as i8, 0, 0).to_zoned(zone.clone()).ok(),
        Clock::Sunrise(after) => from_sun(sun::rise(date, place)?, after),
        Clock::Sunset(after) => from_sun(sun::set(date, place)?, after),
    }
}

/// Everything that became due after one moment, up to and including another.
pub fn due<'a>(profile: &'a Profile, after: &Zoned, until: &Zoned) -> Vec<&'a Event> {
    let place = place(profile, until);
    let days = if after.date() == until.date() { vec![until.date()] } else { vec![after.date(), until.date()] };
    profile.events.iter().filter(|event| event.on).filter(|event| {
        days.iter().filter(|day| event.days[day.weekday().to_monday_zero_offset() as usize]).any(|day| {
            moment(event.clock, *day, place, until).is_some_and(|time| *after < time && time <= *until)
        })
    }).collect()
}

/// An event as something to ask the home for.
pub fn ask(event: &Event) -> Ask {
    let mut ask = Ask { place: Some(event.place.clone()), lasts: event.lasts.map(Value::from), then_off: event.then_off, ..Ask::default() };
    match event.what.to_lowercase().as_str() {
        "off" => ask.on = Some(false),
        "on" => ask.on = Some(true),
        _ if profile::is_color(&event.what) => ask.color = Some(event.what.clone()),
        _ => ask.play = Some(event.what.clone()),
    }
    // Lights that go off by themselves in the evening do it gently.
    ask.fade = Some(Value::from(if ask.on == Some(false) { 5.0 } else { 2.0 }));
    ask
}

pub fn clock_words(time: &Zoned) -> String {
    time.strftime("%-I:%M %P").to_string()
}

fn when_words(clock: Clock) -> String {
    let around = |name: &str, minutes: i32| match minutes {
        0 => name.to_string(),
        _ => {
            let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
            let long = match (hours, rest) { (0, m) => format!("{m} min"), (h, 0) => format!("{h} h"), (h, m) => format!("{h} h {m} min") };
            format!("{long} {} {}", if minutes < 0 { "before" } else { "after" }, name.to_lowercase())
        }
    };
    match clock {
        Clock::Time(minutes) => format!("{}:{:02} {}", (minutes / 60 + 11) % 12 + 1, minutes % 60, if minutes < 720 { "am" } else { "pm" }),
        Clock::Sunrise(minutes) => around("Sunrise", minutes),
        Clock::Sunset(minutes) => around("Sunset", minutes),
    }
}

fn day_words(days: [bool; 7]) -> String {
    match days {
        [true, true, true, true, true, true, true] => "every day".into(),
        [true, true, true, true, true, false, false] => "weekdays".into(),
        [false, false, false, false, false, true, true] => "weekends".into(),
        _ => {
            let names: Vec<&str> = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].into_iter().zip(days).filter(|(_, on)| *on).map(|(name, _)| name).collect();
            names.join(", ")
        }
    }
}

/// The schedule as the app shows it, with today's times.
pub fn show(profile: &Profile, now: &Zoned) -> Value {
    let place = place(profile, now);
    let today = |clock: Clock| moment(clock, now.date(), place, now).map(|time| i32::from(time.hour()) * 60 + i32::from(time.minute()));
    let events: Vec<Value> = profile.events.iter().map(|event| {
        json!({
            "text": event.text, "on": event.on, "when": when_words(event.clock), "days": day_words(event.days), "at": today(event.clock),
            "what": event.what, "place": event.place, "lasts": event.lasts, "thenOff": event.then_off,
        })
    }).collect();
    json!({ "events": events, "sunrise": today(Clock::Sunrise(0)), "sunset": today(Clock::Sunset(0)), "guessed": profile.place.is_none(), "zone": now.time_zone().iana_name() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Zoned {
        text.parse().unwrap()
    }

    #[test]
    fn rings_once_at_the_right_time() {
        let home = Profile::read("place = 41.88, -87.63\nsunset --> Campfire --> bedroom\n6:45 weekdays --> Sunrise --> bedroom\n# noon --> off\nmidnight --> off\n30 min before sunset sat --> warm white 40% --> hall -- 1 hour --> off");
        let due = |from: &str, to: &str| due(&home, &at(from), &at(to)).iter().map(|event| event.what.clone()).collect::<Vec<_>>();
        // Monday, December 28. The sun sets at 4:28 pm in Chicago.
        assert_eq!(due("2026-12-28T16:20:00[America/Chicago]", "2026-12-28T16:35:00[America/Chicago]"), ["Campfire"]);
        assert_eq!(due("2026-12-28T16:35:00[America/Chicago]", "2026-12-28T23:59:59[America/Chicago]"), Vec::<String>::new());
        assert_eq!(due("2026-12-28T06:44:59[America/Chicago]", "2026-12-28T06:45:00[America/Chicago]"), ["Sunrise"]);
        assert_eq!(due("2026-12-28T06:45:00[America/Chicago]", "2026-12-28T06:45:01[America/Chicago]"), Vec::<String>::new());
        assert_eq!(due("2026-12-27T06:44:59[America/Chicago]", "2026-12-27T06:45:01[America/Chicago]"), Vec::<String>::new(), "not on a Sunday");
        assert_eq!(due("2026-12-28T23:59:59[America/Chicago]", "2026-12-29T00:00:00[America/Chicago]"), ["off"]);
        assert_eq!(due("2026-12-26T15:50:00[America/Chicago]", "2026-12-26T16:05:00[America/Chicago]"), ["warm white 40%"]);
        // The clocks jump from 2 to 3 on this night, and nothing is lost.
        let early = Profile::read("2:30 --> off");
        assert_eq!(super::due(&early, &at("2026-03-08T01:59:00[America/Chicago]"), &at("2026-03-08T04:00:00[America/Chicago]")).len(), 1);
    }

    #[test]
    fn asks_and_words() {
        let home = Profile::read("sunset + 20 min fri --> aurora --> bedroom -- 1 hour --> off\n22:05 --> teal 30%\nsunrise --> on --> hall");
        let asks: Vec<Ask> = home.events.iter().map(ask).collect();
        assert_eq!((asks[0].play.as_deref(), asks[0].then_off, asks[0].lasts.clone()), (Some("aurora"), true, Some(Value::from(3600.0))));
        assert_eq!((asks[1].color.as_deref(), asks[1].place.as_deref()), (Some("teal 30%"), Some("everything")));
        assert_eq!(asks[2].on, Some(true));
        let shown = show(&home, &at("2026-12-28T12:00:00[America/Chicago]"));
        assert_eq!((shown["events"][0]["when"].as_str(), shown["events"][0]["days"].as_str()), (Some("20 min after sunset"), Some("Fri")));
        assert_eq!((shown["events"][1]["when"].as_str(), shown["events"][1]["at"].as_i64()), (Some("10:05 pm"), Some(1325)));
        assert_eq!(shown["guessed"], true);
        assert_eq!(clock_words(&at("2026-12-28T00:05:00[America/Chicago]")), "12:05 am");
    }
}
