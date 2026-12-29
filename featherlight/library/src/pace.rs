//! When the next frame is due, apart from any system so it can be tested alone.

use std::time::Duration;

/// How Discord's windows are seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    /// Discord is the app in use.
    Front,
    /// Another app is, and Discord may still show beside it.
    Behind,
    /// Minimized, or closed to the tray.
    Hidden,
}

/// Frames a second while hidden, which only keeps Discord's own timers going.
const HIDDEN: u32 = 2;

/// The shortest time between two frames, none for no limit.
pub fn interval(seen: Seen, front: u32, behind: u32) -> Option<Duration> {
    let rate = match seen {
        Seen::Front => front,
        Seen::Behind => behind,
        Seen::Hidden => HIDDEN,
    };
    (rate > 0).then(|| Duration::from_secs(1) / rate)
}

/// How long after a frame a refresh of the display draws the next. It is
/// short of the interval, so a limit of 60 leaves a 75 Hz display at 75 rather
/// than every second refresh of it.
fn enough(interval: Duration) -> Duration {
    interval * 39 / 50
}

/// Whether a refresh `since` the last frame draws.
pub fn due(since: Duration, interval: Duration) -> bool {
    since >= enough(interval)
}

/// How long to sleep before watching the display again. Long waits come in
/// short naps, so Discord wakes at once when it is opened.
pub fn nap(since: Duration, interval: Duration) -> Option<Duration> {
    let left = enough(interval).saturating_sub(since);
    (left > Duration::from_millis(25))
        .then(|| (left - Duration::from_millis(20)).min(Duration::from_millis(30)))
}

/// How long another app is in use before memory is given back.
pub const AWAY: Duration = Duration::from_secs(10);

/// Whether to give memory back, `last` since the last time. `away` is how long
/// another app is in use, and whether that began after the last time.
pub fn trims(last: Duration, away: Option<(Duration, bool)>) -> bool {
    match away {
        Some((since, true)) => since >= AWAY,
        _ => last >= Duration::from_secs(300),
    }
}

/// The range of a line of Linux's `/proc/self/maps`, if it is memory of the
/// program's own rather than a file, a device or something shared.
pub fn own_memory(line: &str) -> Option<(usize, usize)> {
    let mut fields = line.split_ascii_whitespace();
    let (range, access) = (fields.next()?, fields.next()?);
    let name = fields.nth(3).unwrap_or("[heap]");
    if access != "rw-p" || !(name == "[heap]" || name.starts_with("[anon")) {
        return None;
    }
    let (start, end) = range.split_once('-')?;
    let address = |text| usize::from_str_radix(text, 16).ok();
    Some((address(start)?, address(end)?))
}

/// Whether Linux's `/proc/swaps` lists compressed memory and no disk.
pub fn swaps_to_memory(swaps: &str) -> bool {
    let mut devices = swaps.lines().skip(1).peekable();
    devices.peek().is_some() && devices.all(|device| device.starts_with("/dev/zram"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames in ten seconds on a display of `hz`.
    fn frames(hz: f64, rate: u32) -> f64 {
        let interval = interval(Seen::Front, rate, 0).unwrap();
        let (mut last, mut drawn) = (0.0, 0);
        for tick in 1..(hz * 10.0) as u32 {
            let now = f64::from(tick) / hz;
            if due(Duration::from_secs_f64(now - last), interval) {
                last = now;
                drawn += 1;
            }
        }
        f64::from(drawn) / 10.0
    }

    #[test]
    fn lands_near_the_limit_on_common_displays() {
        for hz in [60.0, 75.0, 120.0, 144.0, 165.0, 209.0, 240.0] {
            let got = frames(hz, 60);
            assert!((54.0..=76.0).contains(&got), "{hz} Hz: {got}");
            let got = frames(hz, 30);
            assert!((27.0..=38.0).contains(&got), "{hz} Hz: {got}");
        }
    }

    #[test]
    fn a_limit_above_the_display_drops_nothing() {
        assert!(frames(60.0, 240) > 59.0);
    }

    #[test]
    fn zero_is_no_limit_and_hidden_ignores_both() {
        assert_eq!(interval(Seen::Front, 0, 30), None);
        assert_eq!(interval(Seen::Behind, 0, 0), None);
        assert_eq!(
            interval(Seen::Hidden, 0, 0),
            Some(Duration::from_millis(500))
        );
    }

    #[test]
    fn naps_are_short_and_never_overshoot() {
        let ms = Duration::from_millis;
        assert_eq!(nap(ms(0), ms(500)), Some(ms(30)));
        assert_eq!(nap(ms(350), ms(500)), Some(ms(20)));
        assert_eq!(nap(ms(370), ms(500)), None);
        assert_eq!(nap(ms(900), ms(500)), None);
        assert_eq!(nap(ms(0), ms(16)), None);
    }

    #[test]
    fn trims_once_when_left_and_then_every_five_minutes() {
        let s = Duration::from_secs;
        assert!(!trims(s(60), None));
        assert!(trims(s(300), None));
        assert!(!trims(s(60), Some((s(9), true))));
        assert!(trims(s(60), Some((s(10), true))));
        assert!(!trims(s(60), Some((s(70), false))));
        assert!(trims(s(300), Some((s(310), false))));
    }

    /// Frames in ten seconds on Linux, where a refresh that comes too early is
    /// handed over once the whole interval has passed.
    fn frames_on_linux(hz: f64, rate: u32) -> f64 {
        let interval = interval(Seen::Front, rate, 0).unwrap();
        let (mut drawn, mut now) = (0, 0.0);
        while now < 10.0 {
            // The first refresh after the frame.
            let refresh = ((now * hz + 1e-6).floor() + 1.0) / hz;
            now = if due(Duration::from_secs_f64(refresh - now), interval) {
                refresh
            } else {
                now + interval.as_secs_f64()
            };
            drawn += 1;
        }
        f64::from(drawn) / 10.0
    }

    #[test]
    fn linux_lands_on_the_limit() {
        for hz in [60.0, 75.0, 120.0, 144.0, 165.0, 209.0, 240.0] {
            let got = frames_on_linux(hz, 60);
            assert!((59.0..=76.0).contains(&got), "{hz} Hz: {got}");
            let got = frames_on_linux(hz, 30);
            assert!((29.0..=38.0).contains(&got), "{hz} Hz: {got}");
            assert!(frames_on_linux(hz, 5) < 5.5, "{hz} Hz");
        }
        assert!(frames_on_linux(60.0, 240) > 59.0);
    }

    #[test]
    fn only_memory_of_its_own_is_swapped() {
        let heap = "55c0-66d0 rw-p 00000000 00:00 0      [heap]";
        assert_eq!(own_memory(heap), Some((0x55c0, 0x66d0)));
        assert_eq!(own_memory("10-20 rw-p 00000000 00:00 0"), Some((0x10, 0x20)));
        let named = "10-20 rw-p 00000000 00:00 0 [anon:arena]";
        assert_eq!(own_memory(named), Some((0x10, 0x20)));
        for line in [
            "10-20 rw-p 00000000 103:04 42 /home/me/bin/discord-phoenix",
            "10-20 r-xp 00000000 103:04 42 /home/me/bin/discord-phoenix",
            "10-20 rw-s 00000000 00:05 7 /dev/nvidiactl",
            "10-20 rw-p 00000000 00:00 0 [stack]",
            "10-20 rwxp 00000000 00:00 0",
            "10-20 ---p 00000000 00:00 0",
            "",
        ] {
            assert_eq!(own_memory(line), None, "{line}");
        }
    }

    #[test]
    fn a_disk_is_never_swapped_to() {
        let head = "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n";
        let zram = "/dev/zram0                              partition\t10485756\t0\t100\n";
        let disk = "/swapfile                               file\t\t2097148\t0\t-2\n";
        assert!(swaps_to_memory(&format!("{head}{zram}")));
        assert!(!swaps_to_memory(&format!("{head}{zram}{disk}")));
        assert!(!swaps_to_memory(&format!("{head}{disk}")));
        assert!(!swaps_to_memory(head));
        assert!(!swaps_to_memory(""));
    }
}
