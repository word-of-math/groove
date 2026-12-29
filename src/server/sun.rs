//! When the sun comes up and goes down, after the method NOAA uses.

use jiff::civil::Date;

/// Minutes after midnight, universal time. Nothing where the sun doesn't rise or set that day.
fn event(date: Date, latitude: f64, longitude: f64, rising: bool) -> Option<f64> {
    let day = f64::from(date.day_of_year()) - 1.0 + if rising { 0.25 } else { 0.75 } - longitude / 360.0;
    let year = std::f64::consts::TAU * day / f64::from(date.days_in_year());
    let minutes_off = 229.18 * (0.000_075 + 0.001_868 * year.cos() - 0.032_077 * year.sin() - 0.014_615 * (2.0 * year).cos() - 0.040_849 * (2.0 * year).sin());
    let tilt = 0.006_918 - 0.399_912 * year.cos() + 0.070_257 * year.sin() - 0.006_758 * (2.0 * year).cos() + 0.000_907 * (2.0 * year).sin() - 0.002_697 * (3.0 * year).cos() + 0.001_48 * (3.0 * year).sin();
    // The sun counts as down once its upper edge is, seen through air that bends the light a little.
    let height = 90.833_f64.to_radians().cos();
    let north = latitude.to_radians();
    let angle = height / (north.cos() * tilt.cos()) - north.tan() * tilt.tan();
    if !(-1.0..=1.0).contains(&angle) {
        return None;
    }
    let half_day = angle.acos().to_degrees();
    Some(720.0 - 4.0 * (longitude + if rising { half_day } else { -half_day }) - minutes_off)
}

pub fn rise(date: Date, (latitude, longitude): (f64, f64)) -> Option<f64> {
    event(date, latitude, longitude, true)
}

pub fn set(date: Date, (latitude, longitude): (f64, f64)) -> Option<f64> {
    event(date, latitude, longitude, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// Times from the almanac, in universal time.
    #[test]
    fn close_to_the_almanac() {
        let near = |ours: Option<f64>, hour: i32, minute: i32| (ours.unwrap().rem_euclid(1440.0) - f64::from(hour * 60 + minute)).abs() < 3.0;
        let chicago = (41.88, -87.63);
        assert!(near(rise(date(2026, 12, 21), chicago), 13, 15), "{:?}", rise(date(2026, 12, 21), chicago));
        assert!(near(set(date(2026, 12, 21), chicago), 22, 23), "{:?}", set(date(2026, 12, 21), chicago));
        let london = (51.51, -0.13);
        assert!(near(rise(date(2026, 6, 21), london), 3, 43));
        assert!(near(set(date(2026, 6, 21), london), 20, 22));
        let sydney = (-33.87, 151.21);
        assert!(near(set(date(2026, 1, 1), sydney), 9, 10));
        assert_eq!(set(date(2026, 6, 21), (69.65, 18.96)), None, "midnight sun");
    }
}
