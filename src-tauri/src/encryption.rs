//! Server-side encryption settings applied to what the app writes.

use aws_sdk_s3::types::ServerSideEncryption;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SseMode {
    /// Leave it to the bucket's default.
    #[default]
    None,
    /// Keys managed by the storage service
    S3,
    /// Keys managed by a key management service
    Kms,
    /// Key supplied by the user with every request
    Customer,
}

impl SseMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SseMode::None => "none",
            SseMode::S3 => "s3",
            SseMode::Kms => "kms",
            SseMode::Customer => "customer",
        }
    }

    pub fn parse(v: Option<&str>) -> Self {
        match v.map(|v| v.trim().to_lowercase()).as_deref() {
            Some("s3") => SseMode::S3,
            Some("kms") => SseMode::Kms,
            Some("customer") => SseMode::Customer,
            _ => SseMode::None,
        }
    }
}

/// An SSE-C key in the form the request headers want it. No `Debug`, so it
/// cannot end up in a log by accident.
#[derive(Clone)]
pub struct CustomerKey {
    pub key: String,
    pub md5: String,
}

impl CustomerKey {
    pub const ALGORITHM: &'static str = "AES256";

    /// Accepts 32 characters used as-is, or 32 bytes written in base64.
    fn parse(input: &str) -> AppResult<Self> {
        let bytes = match input.len() {
            32 => input.as_bytes().to_vec(),
            _ => BASE64.decode(input).ok().filter(|b| b.len() == 32).ok_or_else(|| {
                AppError::msg("SSE-C anahtarı 32 karakter ya da 32 baytın base64 hali olmalı")
            })?,
        };
        Ok(Self { key: BASE64.encode(&bytes), md5: BASE64.encode(Md5::digest(&bytes)) })
    }
}

#[derive(Clone)]
pub enum Encryption {
    None,
    S3,
    Kms(Option<String>),
    Customer(CustomerKey),
}

impl Encryption {
    pub fn new(mode: SseMode, key: &str) -> AppResult<Self> {
        let key = key.trim();
        Ok(match mode {
            SseMode::None => Encryption::None,
            SseMode::S3 => Encryption::S3,
            // Without a key id the service uses its default key.
            SseMode::Kms => Encryption::Kms(Some(key.to_string()).filter(|k| !k.is_empty())),
            SseMode::Customer => Encryption::Customer(CustomerKey::parse(key)?),
        })
    }

    pub fn server_side(&self) -> Option<ServerSideEncryption> {
        match self {
            Encryption::S3 => Some(ServerSideEncryption::Aes256),
            Encryption::Kms(_) => Some(ServerSideEncryption::AwsKms),
            Encryption::None | Encryption::Customer(_) => None,
        }
    }

    pub fn kms_key(&self) -> Option<String> {
        match self {
            Encryption::Kms(id) => id.clone(),
            _ => None,
        }
    }

    pub fn customer(&self) -> Option<&CustomerKey> {
        match self {
            Encryption::Customer(k) => Some(k),
            _ => None,
        }
    }
}

/// Adds the SSE-C headers for the object being read or written, if `$key` is set.
macro_rules! with_customer_key {
    ($request:expr, $key:expr) => {{
        let key: Option<&$crate::encryption::CustomerKey> = $key;
        $request
            .set_sse_customer_algorithm(key.map(|_| $crate::encryption::CustomerKey::ALGORITHM.to_string()))
            .set_sse_customer_key(key.map(|k| k.key.clone()))
            .set_sse_customer_key_md5(key.map(|k| k.md5.clone()))
    }};
}

/// Applies the configured encryption to a request that creates an object.
macro_rules! with_encryption {
    ($request:expr, $encryption:expr) => {{
        let e: &$crate::encryption::Encryption = $encryption;
        with_customer_key!(
            $request.set_server_side_encryption(e.server_side()).set_ssekms_key_id(e.kms_key()),
            e.customer()
        )
    }};
}

/// Adds the SSE-C headers needed to read the source of a copy.
macro_rules! with_copy_source_key {
    ($request:expr, $key:expr) => {{
        let key: Option<&$crate::encryption::CustomerKey> = $key;
        $request
            .set_copy_source_sse_customer_algorithm(
                key.map(|_| $crate::encryption::CustomerKey::ALGORITHM.to_string()),
            )
            .set_copy_source_sse_customer_key(key.map(|k| k.key.clone()))
            .set_copy_source_sse_customer_key_md5(key.map(|k| k.md5.clone()))
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customer_key_forms_agree() {
        let raw = "0123456789abcdef0123456789abcdef";
        let a = CustomerKey::parse(raw).unwrap();
        let b = CustomerKey::parse(&BASE64.encode(raw)).unwrap();
        assert_eq!((a.key.as_str(), a.md5.as_str()), (b.key.as_str(), b.md5.as_str()));
        assert_eq!(a.md5, "hRasmdxgYDKV3nvbahU1MA==");
        for bad in ["", "short", "0123456789abcdef0123456789abcdef0", &BASE64.encode("sixteen bytes!!!")] {
            assert!(Encryption::new(SseMode::Customer, bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn modes() {
        assert!(Encryption::new(SseMode::None, "x").unwrap().server_side().is_none());
        assert_eq!(Encryption::new(SseMode::Kms, " id ").unwrap().kms_key().as_deref(), Some("id"));
        assert_eq!(Encryption::new(SseMode::Kms, "").unwrap().kms_key(), None);
    }
}
