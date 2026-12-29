//! Requests to the server of the team

use serde_json::{Value, json};
use std::net::IpAddr;
use std::time::Duration;

/// Why a request gave no result
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// No connection; it can work later
    Offline,
    /// The server refused: its short code and a text for the person
    Refused(String, String),
}

impl Trouble {
    pub fn is(&self, code: &str) -> bool {
        matches!(self, Trouble::Refused(c, _) if c == code)
    }
}

impl From<Trouble> for String {
    fn from(t: Trouble) -> String {
        match t {
            Trouble::Offline => "the server of the team cannot be reached".into(),
            Trouble::Refused(_, text) => text,
        }
    }
}

/// `https://` for other places, `http://` only for this computer and this network. The second value is true for an
/// address in the network without encryption.
pub fn address(text: &str) -> Result<(String, bool), String> {
    const WRONG: &str = "this is not an address of a server";
    let text = text.trim().trim_end_matches('/').to_lowercase();
    let (scheme, rest) = match text.split_once("://") {
        Some((s @ ("http" | "https"), rest)) => (Some(s), rest),
        Some(_) => return Err(WRONG.into()),
        None => (None, &*text),
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if !p.contains(']') => (h, Some(p)),
        _ => (rest, None),
    };
    let ip = host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>();
    let name = |c: char| c.is_ascii_alphanumeric() || "-.".contains(c);
    if host.is_empty() || (ip.is_err() && !host.chars().all(name)) || port.is_some_and(|p| p.parse::<u16>().is_err()) {
        return Err(WRONG.into());
    }
    let this = host == "localhost" || ip.as_ref().is_ok_and(|i| i.is_loopback());
    let near = this || host.ends_with(".local") || match ip {
        Ok(IpAddr::V4(i)) => i.is_private() || i.is_link_local(),
        Ok(IpAddr::V6(i)) => i.is_unique_local() || i.is_unicast_link_local(),
        Err(_) => false,
    };
    let scheme = scheme.unwrap_or(if near { "http" } else { "https" });
    if scheme == "http" && !near {
        return Err("this address needs https, because others on the way could read the password".into());
    }
    Ok((format!("{scheme}://{rest}"), scheme == "http" && !this))
}

/// `slow` is for a complete project
pub fn call(server: &str, token: Option<&str>, name: &str, args: &Value, slow: bool) -> Result<Value, Trouble> {
    let limit = Duration::from_secs(if slow { 180 } else { 12 });
    // Without redirects, so the token goes to no other place
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(limit)).timeout_connect(Some(Duration::from_secs(6))).http_status_as_error(false).max_redirects(0).max_redirects_will_error(false).build().into();
    let mut request = agent.post(format!("{server}/api/1/{name}")).header("content-type", "application/json");
    if let Some(t) = token {
        request = request.header("authorization", format!("Bearer {t}"));
    }
    let mut answer = request.send(args.to_string()).map_err(|_| Trouble::Offline)?;
    let status = answer.status().as_u16();
    let text = answer.body_mut().with_config().limit(60 << 20).read_to_string().map_err(|_| Trouble::Offline)?;
    let strange = || Trouble::Refused("strange".into(), "there is no server of FRCDesign at this address".into());
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if status == 200 => Ok(v),
        Ok(v) if v["error"].is_string() => Err(Trouble::Refused(v["error"].as_str().unwrap_or_default().into(), v["text"].as_str().unwrap_or_default().into())),
        // A proxy that is on while the server is off
        _ if matches!(status, 502..=504) => Err(Trouble::Offline),
        _ => Err(strange()),
    }
}

/// Says if there is a server with the same kind of requests
pub fn hello(server: &str) -> Result<Value, Trouble> {
    let v = call(server, None, "hello", &json!({}), false)?;
    if v["server"] != "frcdesign" {
        return Err(Trouble::Refused("strange".into(), "there is no server of FRCDesign at this address".into()));
    }
    if v["api"] != 1 {
        return Err(Trouble::Refused("newer".into(), "the server is newer than this application; update the application".into()));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let good = |t: &str| address(t).unwrap();
        assert_eq!(good(" frc.example.org/ "), ("https://frc.example.org".into(), false));
        assert_eq!(good("127.0.0.1:8320"), ("http://127.0.0.1:8320".into(), false));
        assert_eq!(good("http://192.168.1.9:8320"), ("http://192.168.1.9:8320".into(), true));
        assert_eq!(good("[::1]:8320"), ("http://[::1]:8320".into(), false));
        assert_eq!(good("https://10.0.0.5"), ("https://10.0.0.5".into(), false));
        for bad in ["http://example.org", "http://8.8.8.8", "ftp://a", "", "https://user@example.org", "example.org/path", "a b", "x:99999", "http://127.0.0.1.example.org"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
