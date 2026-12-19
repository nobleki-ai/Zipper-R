//! "Check for updates": asks GitHub for the latest release and compares versions.
//! Nothing is downloaded or installed — the person is only pointed to the release page.

/// The GitHub project the app is released from.
pub const REPO: &str = "nobleki-ai/Zipper-R";
pub const REPO_URL: &str = "https://github.com/nobleki-ai/Zipper-R";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq)]
pub enum Outcome {
    UpToDate(String),
    Newer { version: String, url: String },
}

/// `v1.2.3-beta` -> [1, 2, 3]; anything that isn't a number counts as 0.
fn parts(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (a, b) = (parts(candidate), parts(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

/// The text of a `"key": "value"` pair in GitHub's JSON (first occurrence).
fn json_string(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(
                        u32::from_str_radix(&hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .unwrap_or('?'),
                    );
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// Reads GitHub's "latest release" reply.
pub fn parse_release(json: &str, current: &str) -> Result<Outcome, String> {
    if let Some(msg) =
        json_string(json, "message").filter(|_| json_string(json, "tag_name").is_none())
    {
        return Err(if msg == "Not Found" {
            "No release has been published yet".into()
        } else {
            msg
        });
    }
    let tag = json_string(json, "tag_name").ok_or("GitHub's answer had no version in it")?;
    let url =
        json_string(json, "html_url").unwrap_or_else(|| format!("{REPO_URL}/releases/latest"));
    Ok(if is_newer(&tag, current) {
        Outcome::Newer {
            version: tag.trim_start_matches(['v', 'V']).to_string(),
            url,
        }
    } else {
        Outcome::UpToDate(tag.trim_start_matches(['v', 'V']).to_string())
    })
}

/// Asks GitHub (through the `curl` program every current Windows, macOS and Linux has).
pub fn check() -> Result<Outcome, String> {
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-sS",
        "-L",
        "--max-time",
        "15",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: Zipper-R",
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run curl to reach GitHub: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "Could not reach GitHub: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    parse_release(&String::from_utf8_lossy(&out.stdout), VERSION)
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only https links are opened".into());
    }
    #[cfg(windows)]
    let mut c = {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let mut c = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_number_by_number() {
        assert!(
            is_newer("v0.3.0", "0.2.0")
                && is_newer("0.10.0", "0.9.9")
                && is_newer("1.0", "0.99.99")
                && is_newer("v0.2.1", "0.2.0")
        );
        assert!(
            !is_newer("v0.2.0", "0.2.0")
                && !is_newer("0.1.9", "0.2.0")
                && !is_newer("0.2", "0.2.0")
                && !is_newer("v0.2.0-beta", "0.2.0")
        );
        assert!(!is_newer("garbage", "0.2.0"));
    }

    const RELEASE: &str = r#"{"url":"https://api.github.com/repos/x/y/releases/1","html_url":"https://github.com/nobleki-ai/Zipper-R/releases/tag/v0.3.0","tag_name":"v0.3.0","name":"Zipper-R \u00e9 0.3.0","author":{"html_url":"https://github.com/someone"},"body":"notes \"quoted\""}"#;

    #[test]
    fn github_release_replies_are_understood() {
        assert_eq!(
            parse_release(RELEASE, "0.2.0").unwrap(),
            Outcome::Newer {
                version: "0.3.0".into(),
                url: "https://github.com/nobleki-ai/Zipper-R/releases/tag/v0.3.0".into()
            }
        );
        assert_eq!(
            parse_release(RELEASE, "0.3.0").unwrap(),
            Outcome::UpToDate("0.3.0".into())
        );
        assert_eq!(
            parse_release(RELEASE, "1.0.0").unwrap(),
            Outcome::UpToDate("0.3.0".into())
        );
        assert_eq!(json_string(RELEASE, "name").unwrap(), "Zipper-R é 0.3.0");
        assert_eq!(json_string(RELEASE, "body").unwrap(), "notes \"quoted\"");
        assert_eq!(
            parse_release(r#"{"message":"Not Found","status":"404"}"#, "0.2.0").unwrap_err(),
            "No release has been published yet"
        );
        assert_eq!(
            parse_release(r#"{"message":"API rate limit exceeded"}"#, "0.2.0").unwrap_err(),
            "API rate limit exceeded"
        );
        assert!(parse_release("not json", "0.2.0").is_err());
    }

    #[test]
    fn only_https_links_are_opened() {
        assert!(open_url("file:///C:/Windows/notepad.exe").is_err());
        assert!(open_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn the_version_matches_the_package() {
        assert_eq!(VERSION, "0.8.0");
        assert!(REPO_URL.ends_with(REPO));
    }
}
