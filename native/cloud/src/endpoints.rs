//! The cloud's hosts. Release builds pin them: there is no way to point a
//! release build at another server, so nobody can be talked into one.

/// The device API and relay. Fork: set `FORK_CLOUD_API` when building to
/// pin the build to a self-hosted relay (relay-server/); still a
/// compile-time pin, so a release build cannot be pointed elsewhere later.
pub const API: &str = match option_env!("FORK_CLOUD_API") {
    Some(v) => v,
    None => "https://api.openagentd.dev",
};
/// The account pages people open in a browser (`FORK_CLOUD_ACCOUNT`; the
/// self-hosted relay serves them itself, so it defaults to the API host).
pub const ACCOUNT: &str = match option_env!("FORK_CLOUD_ACCOUNT") {
    Some(v) => v,
    None => match option_env!("FORK_CLOUD_API") {
        Some(v) => v,
        None => "https://account.openagentd.dev",
    },
};

static OVERRIDE_FILE: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Fork: the host app names a small text file holding the relay address
/// (e.g. a Cloudflare tunnel URL). When it holds an `http(s)://` URL, every
/// cloud call uses it instead of the build's pinned host, so the address can
/// change without a rebuild. Call once at startup.
pub fn set_override_file(path: std::path::PathBuf) {
    let _ = OVERRIDE_FILE.set(path);
}

/// The relay address from the override file, if one is set and valid.
pub fn relay_override() -> Option<String> {
    let text = std::fs::read_to_string(OVERRIDE_FILE.get()?).ok()?;
    valid_relay_url(text.trim())
}

/// `Some(normalised)` when `url` is a plain http(s) origin.
pub fn valid_relay_url(url: &str) -> Option<String> {
    let u = url.trim().trim_end_matches('/');
    let rest = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"))?;
    let ok = !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'));
    ok.then(|| u.to_string())
}

/// Write (or with `None`, remove) the relay address. Returns the saved value.
pub fn save_relay_override(url: Option<&str>) -> std::io::Result<Option<String>> {
    let Some(path) = OVERRIDE_FILE.get() else { return Err(std::io::Error::other("no relay override file set")) };
    match url.map(str::trim).filter(|u| !u.is_empty()) {
        None => {
            let _ = std::fs::remove_file(path);
            Ok(None)
        }
        Some(u) => {
            let v = valid_relay_url(u).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "use http(s)://host[:port] with nothing after it"))?;
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(path, &v)?;
            Ok(Some(v))
        }
    }
}

/// Where this build talks to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub api: String,
    pub account: String,
}

impl Endpoints {
    /// The production hosts.
    pub fn production() -> Self {
        Endpoints { api: API.to_string(), account: ACCOUNT.to_string() }
    }

    /// The hosts this build uses. Debug builds may point at a development
    /// cloud through `OPENAGENTD_CLOUD_API` and `OPENAGENTD_CLOUD_ACCOUNT`;
    /// release builds compile that code out.
    pub fn current() -> Self {
        if let Some(url) = relay_override() {
            return Endpoints { api: url.clone(), account: url };
        }
        #[cfg(debug_assertions)]
        {
            let api = std::env::var("OPENAGENTD_CLOUD_API").ok().filter(|v| !v.is_empty());
            let account = std::env::var("OPENAGENTD_CLOUD_ACCOUNT").ok().filter(|v| !v.is_empty());
            if api.is_some() || account.is_some() {
                return Endpoints { api: api.unwrap_or_else(|| API.to_string()), account: account.unwrap_or_else(|| ACCOUNT.to_string()) };
            }
        }
        Self::production()
    }

    /// Any hosts, for tests against a local fake cloud. Debug builds only.
    #[cfg(debug_assertions)]
    pub fn custom(api: &str, account: &str) -> Self {
        Endpoints { api: api.trim_end_matches('/').to_string(), account: account.trim_end_matches('/').to_string() }
    }

    /// The page a person opens to approve a device code. Built from the
    /// pinned account host and a checked user code, never from a URL in a
    /// response.
    pub fn device_page(&self, user_code: &str) -> Option<String> {
        valid_user_code(user_code).then(|| format!("{}/device?code={}", self.account, user_code))
    }

    /// The account pages' home, for "Keep account" while an account is
    /// closing.
    pub fn account_home(&self) -> String {
        format!("{}/", self.account)
    }

    /// The relay's WebSocket base (`wss://` for `https://`).
    pub fn relay_base(&self) -> String {
        if let Some(rest) = self.api.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = self.api.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            self.api.clone()
        }
    }
}

/// RFC 8628 user codes as the cloud issues them: `XXXX-XXXX` from
/// `BCDFGHJKLMNPQRSTVWXZ`.
pub fn valid_user_code(code: &str) -> bool {
    const ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ";
    let b = code.as_bytes();
    b.len() == 9 && b[4] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || ALPHABET.contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_page_is_on_the_account_host_with_a_checked_code() {
        let e = Endpoints::production();
        assert_eq!(e.device_page("BCDF-GHJK").unwrap(), "https://account.openagentd.dev/device?code=BCDF-GHJK");
        assert_eq!(e.device_page("BCDF-GHJA"), None, "A is not in the alphabet");
        assert_eq!(e.device_page("BCDF-GHJK&next=https://evil.example"), None);
        assert_eq!(e.relay_base(), "wss://api.openagentd.dev");
    }
}
