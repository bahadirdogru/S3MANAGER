//! `~/.s3manager/config.ini` — file and section names are kept stable
//! so installs from earlier releases keep their settings.

use std::path::PathBuf;

use ini::{Ini, ParseOption, Properties};
use serde::{Deserialize, Serialize};

use crate::encryption::SseMode;
use crate::error::{AppError, AppResult};
use crate::metadata::{UploadMetadataSettings, DEFAULT_ATTACHMENT_EXTENSIONS, DEFAULT_INLINE_EXTENSIONS};

const SEC_CREDS: &str = "digitalocean";
const SEC_META: &str = "upload_metadata";
const SEC_APPEARANCE: &str = "appearance";
const SEC_UPDATES: &str = "updates";
/// Saved connection profiles live in `[profile:<name>]` sections.
const PROFILE_PREFIX: &str = "profile:";
const PROFILE_NAME_MAX: usize = 40;

/// How requests are authenticated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    /// Access key + secret key
    #[default]
    Keys,
    /// Unsigned requests, for public buckets
    Anonymous,
    /// AWS default credential chain: environment, `~/.aws`, SSO, instance or container role
    Iam,
}

impl AuthMode {
    fn as_str(self) -> &'static str {
        match self {
            AuthMode::Keys => "keys",
            AuthMode::Anonymous => "anonymous",
            AuthMode::Iam => "iam",
        }
    }

    fn parse(v: Option<&str>) -> Self {
        match v.map(|v| v.trim().to_lowercase()).as_deref() {
            Some("anonymous") => AuthMode::Anonymous,
            Some("iam") => AuthMode::Iam,
            _ => AuthMode::Keys,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
    #[serde(default)]
    pub auth: AuthMode,
    pub key: String,
    pub secret: String,
    pub region: String,
    pub endpoint: String,
    pub bucket: String,
    #[serde(default)]
    pub path_style: bool,
    #[serde(default)]
    pub sse: SseMode,
    /// KMS key id or SSE-C key, depending on `sse`
    #[serde(default)]
    pub sse_key: String,
    /// Template for public links, e.g. `https://cdn.example.com/{key}`; empty
    /// links to the object on the endpoint.
    #[serde(default)]
    pub public_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    pub credentials: Credentials,
}

pub struct Settings {
    pub dir: PathBuf,
    pub file: PathBuf,
}

impl Settings {
    pub fn new() -> Self {
        let dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".s3manager");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("config.ini");
        Settings { dir, file }
    }

    pub fn log_file(&self) -> PathBuf {
        self.dir.join("app.log")
    }

    fn read(&self) -> Ini {
        // Quotes are part of the value (a secret may start with one), which is
        // also how the earlier Python releases read this file.
        let options = ParseOption { enabled_quote: false, ..ParseOption::default() };
        Ini::load_from_file_opt(&self.file, options).unwrap_or_default()
    }

    fn write(&self, ini: &Ini) -> AppResult<()> {
        ini.write_to_file(&self.file)
            .map_err(|e| AppError::msg(format!("Ayarlar kaydedilemedi: {e}")))
    }

    /// The last used connection, which the app reconnects to on launch.
    pub fn load_credentials(&self) -> Option<Credentials> {
        read_credentials(self.read().section(Some(SEC_CREDS))?)
    }

    /// Name of the profile behind [`Self::load_credentials`], if any.
    pub fn active_profile(&self) -> Option<String> {
        let ini = self.read();
        let active = read_credentials(ini.section(Some(SEC_CREDS))?)?;
        let stored = ini.get_from(Some(SEC_CREDS), "profile");
        let profiles = profiles_in(&ini);
        profiles
            .iter()
            .find(|p| Some(p.name.as_str()) == stored)
            .or_else(|| profiles.iter().find(|p| p.credentials == active))
            .map(|p| p.name.clone())
    }

    /// Saved profiles sorted by name. An install from an earlier release has
    /// only `[digitalocean]`, which shows up as a profile named after its bucket.
    pub fn load_profiles(&self) -> Vec<Profile> {
        profiles_in(&self.read())
    }

    /// Saves `c` as the connection to open on launch and as a profile.
    /// An explicit `name` overwrites a profile of that name; without one a free
    /// name derived from the bucket is chosen. Returns the name used.
    pub fn save_connection(&self, name: Option<&str>, c: &Credentials) -> AppResult<String> {
        let mut ini = self.read();
        // Turn a pre-profile connection into a real section before it is replaced.
        let existing = profiles_in(&ini);
        for p in &existing {
            write_credentials(&mut ini, &profile_section(&p.name), &p.credentials);
        }
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) => validate_profile_name(n)?.to_string(),
            None => free_name(&existing, c),
        };
        write_credentials(&mut ini, &profile_section(&name), c);
        write_credentials(&mut ini, SEC_CREDS, c);
        ini.with_section(Some(SEC_CREDS)).set("profile", &name);
        self.write(&ini)?;
        Ok(name)
    }

    /// Removes a profile. Deleting the one in use also forgets the launch connection.
    pub fn delete_profile(&self, name: &str) -> AppResult<()> {
        let active = self.active_profile();
        let mut ini = self.read();
        for p in profiles_in(&ini) {
            write_credentials(&mut ini, &profile_section(&p.name), &p.credentials);
        }
        ini.delete(Some(profile_section(name)));
        if active.as_deref() == Some(name) {
            ini.delete(Some(SEC_CREDS));
        }
        self.write(&ini)
    }

    pub fn load_upload_metadata(&self) -> UploadMetadataSettings {
        let mut out = UploadMetadataSettings::default();
        let ini = self.read();
        let Some(s) = ini.section(Some(SEC_META)) else {
            return out;
        };
        if let Some(v) = s.get("enabled") {
            out.enabled = parse_bool(v);
        }
        if let Some(v) = s.get("cache_control") {
            out.cache_control = v.trim().to_string();
        }
        if let Some(v) = s.get("text_charset").map(str::trim).filter(|v| !v.is_empty()) {
            out.text_charset = v.to_string();
        }
        out.inline_extensions = match s.get("inline_extensions").map(str::trim) {
            Some(v) if !v.is_empty() => parse_extension_list(v),
            _ => DEFAULT_INLINE_EXTENSIONS.iter().map(|s| s.to_string()).collect(),
        };
        out.attachment_extensions = match s.get("attachment_extensions").map(str::trim) {
            Some(v) if !v.is_empty() => parse_extension_list(v),
            _ => DEFAULT_ATTACHMENT_EXTENSIONS.iter().map(|s| s.to_string()).collect(),
        };
        out
    }

    pub fn save_upload_metadata(&self, m: &UploadMetadataSettings) -> AppResult<()> {
        let mut ini = self.read();
        ini.with_section(Some(SEC_META))
            .set("enabled", if m.enabled { "true" } else { "false" })
            .set("cache_control", m.cache_control.trim())
            .set("text_charset", m.text_charset.trim())
            .set("inline_extensions", m.inline_extensions.iter().cloned().collect::<Vec<_>>().join(","))
            .set(
                "attachment_extensions",
                m.attachment_extensions.iter().cloned().collect::<Vec<_>>().join(","),
            );
        self.write(&ini)
    }

    pub fn load_theme(&self) -> String {
        let ini = self.read();
        match ini.get_from(Some(SEC_APPEARANCE), "theme").map(|v| v.trim().to_lowercase()) {
            Some(v) if v == "light" => "light".into(),
            _ => "dark".into(),
        }
    }

    pub fn save_theme(&self, mode: &str) -> AppResult<()> {
        let mut ini = self.read();
        let mode = if mode.eq_ignore_ascii_case("light") { "light" } else { "dark" };
        ini.with_section(Some(SEC_APPEARANCE)).set("theme", mode);
        self.write(&ini)
    }

    pub fn dismissed_update(&self) -> Option<String> {
        self.read()
            .get_from(Some(SEC_UPDATES), "dismissed_version")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    }

    pub fn set_dismissed_update(&self, version: &str) -> AppResult<()> {
        let mut ini = self.read();
        ini.with_section(Some(SEC_UPDATES)).set("dismissed_version", version);
        self.write(&ini)
    }
}

fn read_credentials(s: &Properties) -> Option<Credentials> {
    let get = |k: &str| s.get(k).map(str::trim).filter(|v| !v.is_empty()).map(String::from);
    let auth = AuthMode::parse(s.get("auth"));
    let (key, secret) = match auth {
        AuthMode::Keys => (get("spaces_key")?, get("spaces_secret")?),
        AuthMode::Anonymous | AuthMode::Iam => Default::default(),
    };
    Some(Credentials {
        auth,
        key,
        secret,
        region: get("region").unwrap_or_else(|| "nyc3".into()),
        endpoint: get("endpoint")?,
        bucket: get("bucket")?,
        path_style: get("path_style").is_some_and(|v| parse_bool(&v)),
        sse: SseMode::parse(s.get("sse")),
        sse_key: get("sse_key").unwrap_or_default(),
        public_url: get("public_url").unwrap_or_default(),
    })
}

fn write_credentials(ini: &mut Ini, section: &str, c: &Credentials) {
    ini.with_section(Some(section))
        .set("auth", c.auth.as_str())
        .set("spaces_key", &c.key)
        .set("spaces_secret", &c.secret)
        .set("region", &c.region)
        .set("endpoint", &c.endpoint)
        .set("bucket", &c.bucket)
        .set("path_style", if c.path_style { "true" } else { "false" })
        .set("sse", c.sse.as_str())
        .set("sse_key", &c.sse_key)
        .set("public_url", &c.public_url);
}

fn profile_section(name: &str) -> String {
    format!("{PROFILE_PREFIX}{name}")
}

fn profiles_in(ini: &Ini) -> Vec<Profile> {
    let mut out: Vec<Profile> = ini
        .iter()
        .filter_map(|(section, props)| {
            let name = section?.strip_prefix(PROFILE_PREFIX)?;
            Some(Profile { name: name.to_string(), credentials: read_credentials(props)? })
        })
        .collect();
    if out.is_empty() {
        let legacy = ini.section(Some(SEC_CREDS)).and_then(read_credentials);
        out.extend(legacy.map(|c| Profile { name: c.bucket.clone(), credentials: c }));
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

/// Characters that would corrupt an INI section header are rejected.
fn validate_profile_name(name: &str) -> AppResult<&str> {
    if name.chars().count() > PROFILE_NAME_MAX {
        return Err(AppError::msg(format!("Profil adı en çok {PROFILE_NAME_MAX} karakter olabilir")));
    }
    if name.chars().any(|c| c.is_control() || matches!(c, '[' | ']' | '\\' | ';' | '#' | '=')) {
        return Err(AppError::msg("Profil adı [ ] \\ ; # = karakterlerini içeremez"));
    }
    Ok(name)
}

/// Reuses the profile already holding the same connection, otherwise picks the
/// bucket name (numbered if taken).
fn free_name(existing: &[Profile], c: &Credentials) -> String {
    let same = |p: &&Profile| {
        let o = &p.credentials;
        (o.auth, &o.endpoint, &o.bucket, &o.key) == (c.auth, &c.endpoint, &c.bucket, &c.key)
    };
    if let Some(p) = existing.iter().find(same) {
        return p.name.clone();
    }
    let base: String = c.bucket.chars().take(PROFILE_NAME_MAX - 6).collect();
    std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base} ({n})")))
        .find(|name| !existing.iter().any(|p| &p.name == name))
        .unwrap_or(base)
}

pub fn default_endpoint(region: &str) -> String {
    format!("https://{}.digitaloceanspaces.com", region.trim())
}

fn parse_bool(v: &str) -> bool {
    matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

pub fn parse_extension_list(v: &str) -> std::collections::BTreeSet<String> {
    v.split(',')
        .map(|p| p.trim().trim_start_matches('.').to_lowercase())
        .filter(|p| !p.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(initial: &str) -> Settings {
        let dir = std::env::temp_dir().join(format!("s3m-cfg-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.ini");
        std::fs::write(&file, initial).unwrap();
        Settings { dir, file }
    }

    fn creds(bucket: &str, secret: &str) -> Credentials {
        Credentials {
            auth: AuthMode::Keys,
            key: "KEY".into(),
            secret: secret.into(),
            region: "us-east-1".into(),
            endpoint: "https://s3.example.com".into(),
            bucket: bucket.into(),
            path_style: true,
            sse: SseMode::Customer,
            sse_key: "MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=".into(),
            public_url: "https://cdn.example.com/{bucket}/{key}".into(),
        }
    }

    const LEGACY: &str = "[digitalocean]\nspaces_key = OLD\nspaces_secret = s\nregion = nyc3\n\
        endpoint = https://nyc3.digitaloceanspaces.com\nbucket = legacy\n\n[appearance]\ntheme = light\n";

    fn names(s: &Settings) -> Vec<String> {
        s.load_profiles().into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn legacy_connection_appears_as_profile() {
        let s = settings(LEGACY);
        assert_eq!(names(&s), ["legacy"]);
        assert_eq!(s.active_profile().as_deref(), Some("legacy"));
    }

    #[test]
    fn adding_a_profile_keeps_the_legacy_one_and_other_sections() {
        let s = settings(LEGACY);
        assert_eq!(s.save_connection(Some("Yedek şğı"), &creds("backup", "a/b+c=")).unwrap(), "Yedek şğı");
        assert_eq!(names(&s), ["legacy", "Yedek şğı"]);
        assert_eq!(s.active_profile().as_deref(), Some("Yedek şğı"));
        assert_eq!(s.load_credentials().unwrap(), creds("backup", "a/b+c="));
        assert_eq!(s.load_profiles()[1].credentials, creds("backup", "a/b+c="));
        assert_eq!(s.load_theme(), "light");
    }

    #[test]
    fn unnamed_connections_do_not_overwrite_each_other() {
        let s = settings("");
        assert_eq!(s.save_connection(None, &creds("data", "1")).unwrap(), "data");
        // Same connection with a rotated secret updates the same profile.
        assert_eq!(s.save_connection(None, &creds("data", "2")).unwrap(), "data");
        let other = Credentials { endpoint: "https://other".into(), ..creds("data", "3") };
        assert_eq!(s.save_connection(Some("  "), &other).unwrap(), "data (2)");
        assert_eq!(names(&s), ["data", "data (2)"]);
        assert_eq!(s.load_profiles()[0].credentials.secret, "2");
    }

    #[test]
    fn delete_forgets_the_launch_connection_only_when_active() {
        let s = settings(LEGACY);
        s.save_connection(Some("b"), &creds("b", "1")).unwrap();
        s.delete_profile("legacy").unwrap();
        assert_eq!(names(&s), ["b"]);
        assert!(s.load_credentials().is_some());
        s.delete_profile("b").unwrap();
        assert!(names(&s).is_empty());
        assert!(s.load_credentials().is_none());
    }

    #[test]
    fn keyless_connections_round_trip_without_secrets() {
        let s = settings("");
        for auth in [AuthMode::Anonymous, AuthMode::Iam] {
            let c = Credentials { auth, key: String::new(), secret: String::new(), ..creds("public", "") };
            let name = s.save_connection(Some(auth.as_str()), &c).unwrap();
            assert_eq!(s.load_credentials().unwrap(), c);
            assert_eq!(s.active_profile(), Some(name));
        }
        assert_eq!(names(&s), ["anonymous", "iam"]);
    }

    #[test]
    fn arbitrary_secrets_survive_the_file() {
        let s = settings("");
        for (i, odd) in [r#""quoted" start"#, "'single'", r"back\slash\n\t", "semi;colon #hash = eq", "şifre{key}[x]", "\"", "a\\"]
            .iter()
            .enumerate()
        {
            let c = Credentials { sse_key: odd.to_string(), secret: odd.to_string(), ..creds("b", "") };
            let name = format!("p{i}");
            s.save_connection(Some(&name), &c).unwrap();
            assert_eq!(s.load_credentials().as_ref(), Some(&c), "{odd}");
            assert_eq!(s.load_profiles().iter().find(|p| p.name == name).unwrap().credentials, c, "{odd}");
        }
    }

    #[test]
    fn rejects_names_that_break_the_file() {
        let s = settings("");
        for bad in ["a]b", "a[b", "a\nb", "a;b", &"x".repeat(41)] {
            assert!(s.save_connection(Some(bad), &creds("b", "1")).is_err(), "{bad}");
        }
    }
}
