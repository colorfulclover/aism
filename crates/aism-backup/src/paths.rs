use std::path::PathBuf;

/// Where aism keeps its own data (backups, import records).
///
/// Order: `AISM_DATA_DIR`, then `XDG_DATA_HOME/aism`, then `~/.local/share/aism`
/// (on Windows `%LOCALAPPDATA%\aism`). `get` reads environment variables, so
/// tests can pass a table instead of the process environment.
pub fn data_dir(get: &dyn Fn(&str) -> Option<String>, windows: bool) -> Option<PathBuf> {
    let nonempty = |k: &str| get(k).filter(|v| !v.is_empty());
    if let Some(d) = nonempty("AISM_DATA_DIR") {
        return Some(PathBuf::from(d));
    }
    if windows {
        return nonempty("LOCALAPPDATA").map(|d| PathBuf::from(d).join("aism"));
    }
    if let Some(d) = nonempty("XDG_DATA_HOME") {
        return Some(PathBuf::from(d).join("aism"));
    }
    nonempty("HOME").map(|h| PathBuf::from(h).join(".local").join("share").join("aism"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        let v: Vec<_> = pairs.to_vec();
        move |k| v.iter().find(|(a, _)| *a == k).map(|(_, b)| b.to_string())
    }

    #[test]
    fn explicit_dir_wins() {
        let e = env(&[
            ("AISM_DATA_DIR", "/a"),
            ("XDG_DATA_HOME", "/x"),
            ("HOME", "/h"),
        ]);
        assert_eq!(data_dir(&e, false), Some(PathBuf::from("/a")));
    }

    #[test]
    fn xdg_then_home() {
        let e = env(&[("XDG_DATA_HOME", "/x"), ("HOME", "/h")]);
        assert_eq!(data_dir(&e, false), Some(PathBuf::from("/x/aism")));
        let e = env(&[("HOME", "/h")]);
        assert_eq!(
            data_dir(&e, false),
            Some(PathBuf::from("/h/.local/share/aism"))
        );
    }

    #[test]
    fn windows_uses_local_app_data_and_ignores_xdg() {
        let e = env(&[("LOCALAPPDATA", "C:\\L"), ("XDG_DATA_HOME", "/x")]);
        assert_eq!(
            data_dir(&e, true),
            Some(PathBuf::from("C:\\L").join("aism"))
        );
    }

    #[test]
    fn empty_values_are_ignored_and_nothing_found_is_none() {
        let e = env(&[("AISM_DATA_DIR", ""), ("HOME", "")]);
        assert_eq!(data_dir(&e, false), None);
    }
}
