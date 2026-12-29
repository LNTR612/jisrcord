//! Names that start with an Arabic letter, or another that runs from the right.
//!
//! Phoenix lays a name out by its first letter. When that runs from the right, the space behind the
//! name lands at its left, so the end of the name is measured at 0 and the time is drawn over it.
//! An invisible left-to-right mark on both sides keeps the line running from the left, and the name
//! looks the same. Only Phoenix gets the marks: plugins and Discord see names as they are.
const MARK: &str = "\u{200e}";
const KEYS: [&str; 3] = ["\"global_name\"", "\"nick\"", "\"nickname\""];

/// Where the names in `json` are: each from behind its opening quote to its closing one.
fn names(json: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || loop {
        let colon = at + json[at..].iter().position(|b| *b == b':')?;
        at = colon + 1;
        if json.get(at) != Some(&b'"') || !KEYS.iter().any(|key| json[..colon].ends_with(key.as_bytes())) {
            continue;
        }
        let (start, mut end) = (at + 1, at + 1);
        while *json.get(end)? != b'"' {
            end += if json[end] == b'\\' { 2 } else { 1 };
        }
        at = end;
        return Some((start, end));
    })
}

/// Whether the first letter of a name runs from the right.
fn from_right(name: &str) -> bool {
    let first = name.chars().find(|c| c.is_alphabetic() || matches!(c, '\u{200e}' | '\u{200f}'));
    first.is_some_and(|c| matches!(c, '\u{200f}' | '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}'))
}

fn changed(json: &[u8], change: impl Fn(&str) -> Option<String>) -> Option<Vec<u8>> {
    let (mut out, mut done) = (Vec::new(), 0);
    for (start, end) in names(json) {
        // ASCII needs nothing, unless it is Arabic written as \u0644
        if json[start..end].iter().all(|b| b.is_ascii() && *b != b'\\') {
            continue;
        }
        let Some(new) = serde_json::from_slice::<String>(&json[start - 1..=end]).ok().and_then(|name| change(&name)) else { continue };
        out.extend_from_slice(&json[done..start - 1]);
        out.extend_from_slice(serde_json::to_string(&new).ok()?.as_bytes());
        done = end + 1;
    }
    (done > 0).then(|| {
        out.extend_from_slice(&json[done..]);
        out
    })
}

/// `json` with the marks, for Phoenix. None when no name in it needs them.
pub fn marked(json: &[u8]) -> Option<Vec<u8>> {
    changed(json, |name| from_right(name).then(|| format!("{MARK}{name}{MARK}")))
}

/// `json` without them, for Discord: a name may come back from the box it is edited in.
pub fn plain(json: &[u8]) -> Option<Vec<u8>> {
    changed(json, |name| {
        let bare = name.trim_matches('\u{200e}');
        (bare != name).then(|| bare.to_owned())
    })
}

#[test]
fn arabic_names() {
    let sent = r#"{"t":"X","d":{"author":{"username":"lolo","global_name":"لولو"},"member":{"nick":"\u0644\u0648 \"a\""},"content":"\"nick\":\"لولو\"","a":[{"nick":"Ahmed أحمد"},{"nick":null},{"global_name":"🌙 ليل"},{"nickname":"123 ١٢"}]}}"#;
    let out = marked(sent.as_bytes()).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let d = &v["d"];
    assert_eq!(d["author"]["global_name"], "\u{200e}لولو\u{200e}");
    assert_eq!(d["member"]["nick"], "\u{200e}لو \"a\"\u{200e}");
    assert_eq!(d["content"], "\"nick\":\"لولو\"", "what people write stays");
    assert_eq!((&d["a"][0]["nick"], &d["a"][2]["global_name"], &d["a"][3]["nickname"]), (&"Ahmed أحمد".into(), &"\u{200e}🌙 ليل\u{200e}".into(), &"123 ١٢".into()));
    assert!(marked(&out).is_none(), "once is enough");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&plain(&out).unwrap()).unwrap(), serde_json::from_str::<serde_json::Value>(sent).unwrap());
    assert!(marked(br#"{"nick":"cut"#).is_none() && marked(br#"{"nick":"x\"#).is_none() && marked(br#"{"nick":"#).is_none());
}
