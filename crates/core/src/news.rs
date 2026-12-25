//! Whether there is a newer zrStream.

/// Asked for once a day, unless that is switched off. All it tells about this device is that
/// someone somewhere has zrStream.
pub const ASK: &str = "https://api.github.com/repos/yusairiyap/zrStream/releases/latest";
/// Where the person gets it.
pub const GET: &str = "https://github.com/yusairiyap/zrStream/releases/latest";

/// The version in GitHub's answer, if it is newer than this one.
pub fn newer(answer: &str, mine: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(answer).ok()?;
    let theirs = v["tag_name"].as_str()?.trim_start_matches('v');
    (parts(theirs)? > parts(mine)?).then(|| theirs.to_owned())
}

/// Numbers only, as this ends up on the screen.
fn parts(v: &str) -> Option<[u32; 3]> {
    let all: Vec<u32> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    all.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn only_a_higher_version_is_news() {
        let r = |tag: &str| newer(&format!(r#"{{"tag_name":"{tag}","name":"x"}}"#), "0.9.2");
        assert_eq!(r("v0.10.0").as_deref(), Some("0.10.0"));
        assert_eq!(r("1.0.0").as_deref(), Some("1.0.0"));
        for old in ["v0.9.2", "v0.9.1", "v0.9", "nightly", "v1.0.0 <b>"] {
            assert_eq!(r(old), None, "{old}");
        }
        // What GitHub says when there is none yet.
        assert_eq!(newer(r#"{"message":"Not Found"}"#, "0.1.0"), None);
    }
}
