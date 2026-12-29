//! The badges everyone with Jisr sees on the profiles of the people who made it and of those who
//! support it. Discord sends a profile's badges with the profile, so one more goes in there, and
//! Phoenix shows it like its own.
use serde_json::{json, Value};

pub struct Badge {
    id: &'static str,
    arabic: &'static str,
    english: &'static str,
    /// On a host Jisr answers for already. Discord never hears of it.
    path: &'static str,
    png: &'static [u8],
    /// Who has it. The user gave these ids for this.
    people: &'static [&'static str],
}

const BADGES: [Badge; 2] = [
    Badge {
        id: "jisr_makers",
        arabic: "صانعي جسر",
        english: "Jisr Makers",
        path: "/jisr/makers.png",
        png: include_bytes!("../assets/makers.png"),
        // LNTR612 and 9at00, and who the user calls a maker too
        people: &["815634782419025920", "1439321434433388817", "780385670183125034", "574019606948085770"],
    },
    Badge {
        id: "jisr_supporter",
        arabic: "داعم جسر",
        english: "Jisr Supporter",
        path: "/jisr/supporter.png",
        png: include_bytes!("../assets/supporter.png"),
        // Nobody for now: the one who had it is a maker
        people: &[],
    },
];

pub fn badge_of(user: &str) -> Option<&'static Badge> {
    BADGES.iter().find(|badge| badge.people.contains(&user))
}

/// Where the pictures plugins may show are, by their names in `api/assets.json`.
pub const ASSETS: &str = "/jisr/assets/";

/// The picture at `path`, if it is one of Jisr's.
pub fn picture(path: &str) -> Option<&'static [u8]> {
    match path.strip_prefix(ASSETS) {
        Some("logo.png") => return Some(include_bytes!("../assets/icon.png")),
        Some("makers.png") => return Some(BADGES[0].png),
        _ => {}
    }
    BADGES.iter().find(|badge| badge.path == path).map(|badge| badge.png)
}

/// The profile with the badge first, or None if it is no profile.
pub fn with_badge(profile: &[u8], badge: &Badge, arabic: bool) -> Option<Vec<u8>> {
    let mut profile: Value = serde_json::from_slice(profile).ok()?;
    profile.get("user")?;
    let badges = profile.as_object_mut()?.entry("badges").or_insert(json!([]));
    if badges.is_null() {
        *badges = json!([]);
    }
    badges.as_array_mut()?.insert(0, json!({
        "id": badge.id,
        "description": if arabic { badge.arabic } else { badge.english },
        // Phoenix wants an icon, and takes the address in icon_src over it
        "icon": badge.id,
        "icon_src": format!("https://discord.com{}", badge.path),
    }));
    serde_json::to_vec(&profile).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_badge_goes_first_and_the_rest_stays() {
        let [makers, supporter] = &BADGES;
        let own = json!({ "user": { "id": makers.people[0] }, "badges": [{ "id": "premium" }], "bio": "x" });
        let new: Value = serde_json::from_slice(&with_badge(own.to_string().as_bytes(), makers, true).unwrap()).unwrap();
        assert_eq!(new["badges"][0]["description"], "صانعي جسر");
        assert_eq!((&new["badges"][1]["id"], &new["bio"]), (&json!("premium"), &json!("x")));
        let none = with_badge(br#"{"user":{},"badges":null}"#, supporter, false).unwrap();
        assert!(String::from_utf8(none).unwrap().contains("Jisr Supporter"));
        assert!(with_badge(br#"{"message":"Unknown User","code":10013}"#, makers, false).is_none());
    }

    #[test]
    fn everyone_has_their_own_and_every_picture_is_there() {
        for badge in &BADGES {
            assert!(picture(badge.path).unwrap().starts_with(b"\x89PNG"));
            for person in badge.people {
                assert_eq!(badge_of(person).unwrap().id, badge.id, "in one list only");
            }
        }
        assert!(badge_of("1").is_none() && picture("/jisr/other.png").is_none());
    }
}
