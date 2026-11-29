//! S3-compatible storage client.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use aws_sdk_s3::config::retry::RetryConfig;
use aws_sdk_s3::config::timeout::TimeoutConfig;
use aws_sdk_s3::config::{
    BehaviorVersion, Credentials as AwsCredentials, Region, RequestChecksumCalculation,
    ResponseChecksumValidation,
};
use aws_config::default_provider::credentials::DefaultCredentialsChain;
use aws_sdk_s3::presigning::PresigningConfig;
use aws_sdk_s3::primitives::{ByteStream, DateTime};
use aws_sdk_s3::types::{
    Delete, MetadataDirective, ObjectCannedAcl, ObjectIdentifier, Permission, ServerSideEncryption, Type,
};
use aws_sdk_s3::Client;
use serde::{Deserialize, Serialize};

use crate::config::{AuthMode, Credentials};
use crate::encryption::{CustomerKey, Encryption};
use crate::error::{build_err, s3, AppError, AppResult};

const ALL_USERS_URI: &str = "http://acs.amazonaws.com/groups/global/AllUsers";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Folder,
    File,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub name: String,
    pub path: String,
    pub kind: ItemKind,
    #[serde(default)]
    pub size: u64,
    /// Unix seconds
    #[serde(default)]
    pub modified: Option<i64>,
    #[serde(default)]
    pub etag: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListPage {
    pub prefix: String,
    pub items: Vec<Item>,
    pub next_token: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteObject {
    pub key: String,
    pub size: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInfo {
    pub key: String,
    pub content_type: String,
    pub cache_control: String,
    pub content_disposition: String,
    pub content_length: u64,
    pub last_modified: Option<i64>,
    pub etag: String,
    pub metadata: HashMap<String, String>,
    pub acl: Acl,
    /// `SSE-S3`, `SSE-KMS`, `SSE-C`, or empty when unencrypted
    pub encryption: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataUpdate {
    pub content_type: String,
    pub cache_control: String,
    pub content_disposition: String,
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Acl {
    Private,
    PublicRead,
}

impl Acl {
    pub fn canned(self) -> ObjectCannedAcl {
        match self {
            Acl::Private => ObjectCannedAcl::Private,
            Acl::PublicRead => ObjectCannedAcl::PublicRead,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MultipartInfo {
    pub key: String,
    pub upload_id: String,
    pub initiated: Option<i64>,
}

pub struct Spaces {
    pub client: Client,
    pub bucket: String,
    pub endpoint: String,
    pub region: String,
    pub path_style: bool,
    pub auth: AuthMode,
    pub encryption: Encryption,
    pub public_url_template: String,
}

pub fn norm(key: &str) -> &str {
    key.trim_start_matches('/')
}

pub fn as_prefix(p: &str) -> String {
    let p = norm(p);
    if p.is_empty() || p.ends_with('/') { p.to_string() } else { format!("{p}/") }
}

fn secs(dt: Option<&DateTime>) -> Option<i64> {
    dt.map(|d| d.secs())
}

fn base_name(path: &str) -> String {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_string()
}

/// Keys may legally contain line breaks, which are escaped to keep one file per line.
fn list_text<'a>(prefix: &str, keys: impl Iterator<Item = &'a str>) -> String {
    keys.map(|k| k.strip_prefix(prefix).unwrap_or(k).replace('\r', "\\r").replace('\n', "\\n") + "\n").collect()
}

/// Percent-encodes a key for the `x-amz-copy-source` header (keeps `/`).
fn encode_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for b in key.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl Spaces {
    pub async fn new(creds: Credentials) -> AppResult<Self> {
        let encryption = Encryption::new(creds.sse, &creds.sse_key)?;
        if encryption.customer().is_some() && !creds.endpoint.starts_with("https://") {
            return Err(AppError::msg("SSE-C anahtarı yalnızca https endpoint’e gönderilir"));
        }
        let builder = aws_sdk_s3::config::Builder::new()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new(creds.region.clone()))
            .endpoint_url(creds.endpoint.trim_end_matches('/'))
            .force_path_style(creds.path_style)
            // Many S3-compatible services (Spaces, MinIO, R2…) reject the newer default
            // CRC checksums; only send them when an operation requires it.
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .response_checksum_validation(ResponseChecksumValidation::WhenRequired)
            .retry_config(RetryConfig::standard().with_max_attempts(3))
            .timeout_config(
                TimeoutConfig::builder()
                    .connect_timeout(Duration::from_secs(60))
                    .read_timeout(Duration::from_secs(300))
                    .build(),
            );
        let builder = match creds.auth {
            AuthMode::Keys => {
                builder.credentials_provider(AwsCredentials::new(&creds.key, &creds.secret, None, None, "s3manager"))
            }
            AuthMode::Anonymous => builder.allow_no_auth(),
            AuthMode::Iam => builder.credentials_provider(DefaultCredentialsChain::builder().build().await),
        };
        let template = creds.public_url.trim();
        if !template.is_empty() {
            let web = template.starts_with("https://") || template.starts_with("http://");
            if !web || !template.contains("{key}") {
                return Err(AppError::msg("Public link şablonu http(s):// ile başlamalı ve {key} içermeli"));
            }
        }
        Ok(Spaces {
            client: Client::from_conf(builder.build()),
            bucket: creds.bucket,
            endpoint: creds.endpoint,
            region: creds.region,
            path_style: creds.path_style,
            auth: creds.auth,
            encryption,
            public_url_template: template.to_string(),
        })
    }

    /// The SSE-C key to read `key` with. A bucket can mix encrypted and plain
    /// objects, and the service refuses a key on the plain ones.
    pub async fn read_key(&self, key: &str, version_id: Option<&str>) -> Option<&CustomerKey> {
        let customer = self.encryption.customer()?;
        let plain = self
            .client
            .head_object()
            .bucket(&self.bucket)
            .key(norm(key))
            .set_version_id(version_id.map(String::from))
            .send()
            .await;
        plain.is_err().then_some(customer)
    }

    /// Unsigned address of an object; it only works if the object is publicly readable.
    pub fn public_url(&self, key: &str) -> String {
        let endpoint = self.endpoint.trim_end_matches('/');
        let key = encode_key(norm(key));
        if !self.public_url_template.is_empty() {
            // `{key}` goes last so braces in an object name are never expanded.
            return self.public_url_template.replace("{bucket}", &self.bucket).replace("{key}", &key);
        }
        match endpoint.split_once("://") {
            Some((scheme, host)) if !self.path_style => format!("{scheme}://{}.{host}/{key}", self.bucket),
            _ => format!("{endpoint}/{}/{key}", self.bucket),
        }
    }

    fn copy_source(&self, key: &str) -> String {
        format!("{}/{}", self.bucket, encode_key(norm(key)))
    }

    pub async fn test_connection(&self) -> AppResult<()> {
        // Public buckets commonly allow anonymous listing but not HeadBucket.
        if self.auth == AuthMode::Anonymous {
            self.client
                .list_objects_v2()
                .bucket(&self.bucket)
                .max_keys(1)
                .send()
                .await
                .map_err(s3("Bağlantı hatası"))?;
            return Ok(());
        }
        self.client
            .head_bucket()
            .bucket(&self.bucket)
            .send()
            .await
            .map_err(s3("Bağlantı hatası"))?;
        Ok(())
    }

    /// One page of a folder. `search` narrows the listing server-side to names
    /// starting with it (S3 prefix semantics).
    pub async fn list_page(&self, prefix: &str, search: &str, token: Option<String>, max_keys: i32) -> AppResult<ListPage> {
        let prefix = as_prefix(prefix);
        let out = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(format!("{prefix}{search}"))
            .delimiter("/")
            .max_keys(max_keys)
            .set_continuation_token(token)
            .send()
            .await
            .map_err(s3("Dosyalar listelenirken hata"))?;

        let mut items = Vec::new();
        for cp in out.common_prefixes() {
            let Some(p) = cp.prefix() else { continue };
            let p = norm(p);
            if p == prefix || p.is_empty() {
                continue;
            }
            let name = base_name(p);
            items.push(Item {
                name: if name.trim().is_empty() { p.trim_end_matches('/').to_string() } else { name },
                path: p.to_string(),
                kind: ItemKind::Folder,
                size: 0,
                modified: None,
                etag: None,
            });
        }
        for o in out.contents() {
            let Some(key) = o.key().map(norm) else { continue };
            if key.is_empty() || key.ends_with('/') {
                continue;
            }
            items.push(Item {
                name: base_name(key),
                path: key.to_string(),
                kind: ItemKind::File,
                size: o.size().unwrap_or(0).max(0) as u64,
                modified: secs(o.last_modified()),
                etag: o.e_tag().map(|e| e.trim_matches('"').to_string()),
            });
        }
        let next_token = if out.is_truncated().unwrap_or(false) {
            out.next_continuation_token().map(String::from)
        } else {
            None
        };
        Ok(ListPage { prefix, items, next_token })
    }

    /// Every object under `prefix` (recursive). Includes folder markers when `markers`.
    pub async fn list_all(&self, prefix: &str, markers: bool) -> AppResult<Vec<RemoteObject>> {
        let prefix = as_prefix(prefix);
        let mut pages = self
            .client
            .list_objects_v2()
            .bucket(&self.bucket)
            .prefix(&prefix)
            .into_paginator()
            .send();
        let mut out = Vec::new();
        while let Some(page) = pages.next().await {
            let page = page.map_err(s3("Liste hatası"))?;
            for o in page.contents() {
                let Some(key) = o.key() else { continue };
                if !markers && key.ends_with('/') {
                    continue;
                }
                out.push(RemoteObject { key: key.to_string(), size: o.size().unwrap_or(0).max(0) as u64 });
            }
        }
        Ok(out)
    }

    /// Writes the paths of every file under `prefix` (subfolders included) to a
    /// text file, one per line and relative to the folder. Returns the file count;
    /// nothing is written for an empty folder.
    pub async fn export_list(&self, prefix: &str, dest: &Path) -> AppResult<usize> {
        let prefix = as_prefix(prefix);
        let objects = self.list_all(&prefix, false).await?;
        if !objects.is_empty() {
            let text = list_text(&prefix, objects.iter().map(|o| o.key.as_str()));
            tokio::fs::write(dest, text).await?;
        }
        Ok(objects.len())
    }

    pub async fn get_acl(&self, key: &str) -> Acl {
        let Ok(resp) = self.client.get_object_acl().bucket(&self.bucket).key(norm(key)).send().await else {
            return Acl::Private;
        };
        let public = resp.grants().iter().any(|g| {
            g.permission() == Some(&Permission::Read)
                && g.grantee().is_some_and(|ge| ge.r#type() == &Type::Group && ge.uri() == Some(ALL_USERS_URI))
        });
        if public { Acl::PublicRead } else { Acl::Private }
    }

    pub async fn put_acl(&self, key: &str, acl: Acl) -> AppResult<()> {
        self.client
            .put_object_acl()
            .bucket(&self.bucket)
            .key(norm(key))
            .acl(acl.canned())
            .send()
            .await
            .map_err(s3("ACL güncelleme hatası"))?;
        Ok(())
    }

    pub async fn head(&self, key: &str) -> AppResult<ObjectInfo> {
        let key = norm(key);
        let request = self.client.head_object().bucket(&self.bucket).key(key);
        let r = with_customer_key!(request, self.read_key(key, None).await)
            .send()
            .await
            .map_err(s3("Metadata okuma hatası"))?;
        let encryption = match (r.sse_customer_algorithm(), r.server_side_encryption()) {
            (Some(_), _) => "SSE-C",
            (None, Some(ServerSideEncryption::Aes256)) => "SSE-S3",
            (None, Some(ServerSideEncryption::AwsKms | ServerSideEncryption::AwsKmsDsse)) => "SSE-KMS",
            (None, Some(other)) => other.as_str(),
            (None, None) => "",
        }
        .to_string();
        Ok(ObjectInfo {
            key: key.to_string(),
            content_type: r.content_type().unwrap_or_default().to_string(),
            cache_control: r.cache_control().unwrap_or_default().to_string(),
            content_disposition: r.content_disposition().unwrap_or_default().to_string(),
            content_length: r.content_length().unwrap_or(0).max(0) as u64,
            last_modified: secs(r.last_modified()),
            etag: r.e_tag().unwrap_or_default().trim_matches('"').to_string(),
            metadata: r.metadata().cloned().unwrap_or_default(),
            acl: self.get_acl(key).await,
            encryption,
        })
    }

    /// Replaces metadata via copy-in-place. Keeps the object's current ACL,
    /// which a plain REPLACE copy would otherwise reset to private.
    pub async fn update_metadata(&self, key: &str, m: MetadataUpdate) -> AppResult<()> {
        let key = norm(key);
        let acl = self.get_acl(key).await;
        let opt = |s: String| Some(s.trim().to_string()).filter(|v| !v.is_empty());
        let request = self.client.copy_object().bucket(&self.bucket).key(key).copy_source(self.copy_source(key));
        let request = with_copy_source_key!(request, self.read_key(key, None).await);
        with_encryption!(request, &self.encryption)
            .metadata_directive(MetadataDirective::Replace)
            .set_content_type(opt(m.content_type))
            .set_cache_control(opt(m.cache_control))
            .set_content_disposition(opt(m.content_disposition))
            .set_metadata(Some(m.metadata))
            .acl(acl.canned())
            .send()
            .await
            .map_err(s3("Metadata güncelleme hatası"))?;
        Ok(())
    }

    /// First `max_bytes` of an object plus its Content-Type.
    pub async fn read_head_bytes(&self, key: &str, max_bytes: u64) -> AppResult<(Vec<u8>, Option<String>, u64)> {
        let request = self.client.get_object().bucket(&self.bucket).key(norm(key));
        let r = with_customer_key!(request, self.read_key(key, None).await)
            .range(format!("bytes=0-{}", max_bytes.saturating_sub(1)))
            .send()
            .await
            .map_err(s3("Dosya okuma hatası"))?;
        let ct = r.content_type().map(String::from);
        let total = r
            .content_range()
            .and_then(|cr| cr.rsplit('/').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| r.content_length().unwrap_or(0).max(0) as u64);
        let bytes = r
            .body
            .collect()
            .await
            .map_err(|e| AppError::msg(format!("Dosya okuma hatası: {e}")))?
            .into_bytes()
            .to_vec();
        Ok((bytes, ct, total))
    }

    pub async fn create_folder(&self, path: &str) -> AppResult<()> {
        let request = self.client.put_object().bucket(&self.bucket).key(as_prefix(path));
        with_encryption!(request, &self.encryption)
            .body(ByteStream::from_static(b""))
            .acl(ObjectCannedAcl::Private)
            .send()
            .await
            .map_err(s3("Klasör oluşturulurken hata"))?;
        Ok(())
    }

    /// Deletes keys in chunks of 1000. Falls back to one-by-one deletes when the
    /// service rejects the batch call (some S3-compatibles lack DeleteObjects).
    pub async fn delete_keys(&self, keys: Vec<String>) -> AppResult<usize> {
        let mut deleted = 0;
        for chunk in keys.chunks(1000) {
            let ids = chunk
                .iter()
                .map(|k| ObjectIdentifier::builder().key(norm(k)).build().map_err(build_err))
                .collect::<AppResult<Vec<_>>>()?;
            let delete = Delete::builder().set_objects(Some(ids)).quiet(true).build().map_err(build_err)?;
            let batch = self.client.delete_objects().bucket(&self.bucket).delete(delete).send().await;
            match batch {
                Ok(out) => {
                    if let Some(e) = out.errors().first() {
                        return Err(AppError::msg(format!(
                            "Silme hatası: {} ({})",
                            e.key().unwrap_or_default(),
                            e.code().unwrap_or_default()
                        )));
                    }
                }
                Err(e) => {
                    log::warn!("delete_objects başarısız, tek tek siliniyor: {e}");
                    for k in chunk {
                        self.client
                            .delete_object()
                            .bucket(&self.bucket)
                            .key(norm(k))
                            .send()
                            .await
                            .map_err(s3("Silme hatası"))?;
                    }
                }
            }
            deleted += chunk.len();
        }
        Ok(deleted)
    }

    pub async fn delete_items(&self, items: &[Item]) -> AppResult<usize> {
        let mut keys = Vec::new();
        for it in items {
            match it.kind {
                ItemKind::File => keys.push(norm(&it.path).to_string()),
                ItemKind::Folder => {
                    let prefix = as_prefix(&it.path);
                    keys.extend(self.list_all(&prefix, true).await?.into_iter().map(|o| o.key));
                    // The marker may not show up in listings on every service.
                    if !keys.contains(&prefix) {
                        keys.push(prefix);
                    }
                }
            }
        }
        self.delete_keys(keys).await
    }

    pub async fn copy_object(&self, src: &str, dest: &str) -> AppResult<()> {
        let acl = self.get_acl(src).await;
        let request = self.client.copy_object().bucket(&self.bucket).key(norm(dest)).copy_source(self.copy_source(src));
        let request = with_copy_source_key!(request, self.read_key(src, None).await);
        with_encryption!(request, &self.encryption)
            .acl(acl.canned())
            .send()
            .await
            .map_err(s3("Kopyalama hatası"))?;
        Ok(())
    }

    pub async fn copy_folder(&self, src: &str, dest: &str) -> AppResult<()> {
        let (src, dest) = (as_prefix(src), as_prefix(dest));
        if src == dest {
            return Err(AppError::msg("Kaynak ve hedef aynı olamaz"));
        }
        if dest.starts_with(&src) {
            return Err(AppError::msg("Klasör kendi alt klasörüne kopyalanamaz"));
        }
        let objects = self.list_all(&src, true).await?;
        let has_marker = objects.iter().any(|o| o.key == src);
        for o in objects {
            let rel = &o.key[src.len()..];
            self.copy_object(&o.key, &format!("{dest}{rel}")).await?;
        }
        if !has_marker {
            self.create_folder(&dest).await?;
        }
        Ok(())
    }

    pub async fn move_object(&self, src: &str, dest: &str) -> AppResult<()> {
        if norm(src) == norm(dest) {
            return Ok(());
        }
        self.copy_object(src, dest).await?;
        self.delete_keys(vec![src.to_string()]).await?;
        Ok(())
    }

    pub async fn move_folder(&self, src: &str, dest: &str) -> AppResult<()> {
        if as_prefix(src) == as_prefix(dest) {
            return Ok(());
        }
        self.copy_folder(src, dest).await?;
        self.delete_items(&[Item {
            name: String::new(),
            path: src.to_string(),
            kind: ItemKind::Folder,
            size: 0,
            modified: None,
            etag: None,
        }])
        .await?;
        Ok(())
    }

    pub async fn rename(&self, item: &Item, new_name: &str) -> AppResult<String> {
        let path = norm(&item.path).trim_end_matches('/');
        let parent = path.rsplit_once('/').map(|(p, _)| format!("{p}/")).unwrap_or_default();
        match item.kind {
            ItemKind::File => {
                let dest = format!("{parent}{new_name}");
                self.move_object(path, &dest).await?;
                Ok(dest)
            }
            ItemKind::Folder => {
                let dest = format!("{parent}{new_name}/");
                self.move_folder(path, &dest).await?;
                Ok(dest)
            }
        }
    }

    pub async fn presign(&self, key: &str, seconds: u64) -> AppResult<String> {
        if self.read_key(key, None).await.is_some() {
            return Err(AppError::msg("SSE-C ile şifreli dosya için paylaşım linki üretilemez: link anahtarı taşıyamaz"));
        }
        let cfg = PresigningConfig::expires_in(Duration::from_secs(seconds))
            .map_err(|e| AppError::msg(format!("Presigned URL hatası: {e}")))?;
        let req = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(norm(key))
            .presigned(cfg)
            .await
            .map_err(s3("Presigned URL oluşturulurken hata"))?;
        Ok(req.uri().to_string())
    }

    pub async fn list_multipart(&self, prefix: &str) -> AppResult<Vec<MultipartInfo>> {
        let mut out = Vec::new();
        let (mut key_marker, mut id_marker) = (None, None);
        loop {
            let r = self
                .client
                .list_multipart_uploads()
                .bucket(&self.bucket)
                .prefix(norm(prefix))
                .set_key_marker(key_marker.take())
                .set_upload_id_marker(id_marker.take())
                .send()
                .await
                .map_err(s3("Multipart listeleme hatası"))?;
            for u in r.uploads() {
                out.push(MultipartInfo {
                    key: u.key().unwrap_or_default().to_string(),
                    upload_id: u.upload_id().unwrap_or_default().to_string(),
                    initiated: secs(u.initiated()),
                });
            }
            if !r.is_truncated().unwrap_or(false) {
                break;
            }
            key_marker = r.next_key_marker().map(String::from);
            id_marker = r.next_upload_id_marker().map(String::from);
            if key_marker.is_none() && id_marker.is_none() {
                break;
            }
        }
        Ok(out)
    }

    pub async fn abort_multipart(&self, key: &str, upload_id: &str) -> AppResult<()> {
        self.client
            .abort_multipart_upload()
            .bucket(&self.bucket)
            .key(norm(key))
            .upload_id(upload_id)
            .send()
            .await
            .map_err(s3("Multipart iptal hatası"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_normalization() {
        assert_eq!(as_prefix(""), "");
        assert_eq!(as_prefix("/a/b"), "a/b/");
        assert_eq!(as_prefix("a/"), "a/");
    }

    #[test]
    fn copy_source_encoding() {
        assert_eq!(encode_key("a b/ş+1.txt"), "a%20b/%C5%9F%2B1.txt");
    }

    #[tokio::test]
    async fn public_urls() {
        let creds = |path_style| Credentials {
            auth: AuthMode::Anonymous,
            key: String::new(),
            secret: String::new(),
            region: "us-east-1".into(),
            endpoint: "https://s3.example.com/".into(),
            bucket: "b".into(),
            path_style,
            sse: Default::default(),
            sse_key: String::new(),
            public_url: String::new(),
        };
        let templated = |public_url: &str| Spaces::new(Credentials { public_url: public_url.into(), ..creds(true) });
        let cdn = templated("https://cdn.example.com/{bucket}/f/{key}").await.unwrap();
        assert_eq!(cdn.public_url("a/{bucket} ş.txt"), "https://cdn.example.com/b/f/a/%7Bbucket%7D%20%C5%9F.txt");
        assert!(templated("https://cdn.example.com/").await.is_err());
        assert!(templated("cdn.example.com/{key}").await.is_err());
        assert_eq!(Spaces::new(creds(true)).await.unwrap().public_url("a b/c.txt"), "https://s3.example.com/b/a%20b/c.txt");
        assert_eq!(Spaces::new(creds(false)).await.unwrap().public_url("/c.txt"), "https://b.s3.example.com/c.txt");
    }

    #[test]
    fn list_lines_are_relative_and_single() {
        let keys = ["a/b.txt", "a/alt/ş c.txt", "a/x\ny"];
        assert_eq!(list_text("a/", keys.into_iter()), "b.txt\nalt/ş c.txt\nx\\ny\n");
    }

    #[test]
    fn names() {
        assert_eq!(base_name("a/b/"), "b");
        assert_eq!(base_name("a/b/c.txt"), "c.txt");
    }
}

/// Live round-trip against a real S3-compatible endpoint. Run with e.g. MinIO:
/// `S3M_IT_ENDPOINT=http://localhost:9000 S3M_IT_KEY=minioadmin S3M_IT_SECRET=minioadmin \
///  S3M_IT_BUCKET=s3m-test S3M_IT_PATH_STYLE=1 cargo test -- --ignored live_round_trip`
#[cfg(test)]
pub(crate) mod live {
    use super::*;

    pub(crate) fn credentials() -> Option<Credentials> {
        let env = |k: &str| std::env::var(k).ok();
        Some(Credentials {
            auth: AuthMode::Keys,
            endpoint: env("S3M_IT_ENDPOINT")?,
            key: env("S3M_IT_KEY")?,
            secret: env("S3M_IT_SECRET")?,
            bucket: env("S3M_IT_BUCKET")?,
            region: env("S3M_IT_REGION").unwrap_or_else(|| "us-east-1".into()),
            path_style: env("S3M_IT_PATH_STYLE").is_some(),
            sse: Default::default(),
            sse_key: String::new(),
            public_url: String::new(),
        })
    }

    pub(crate) async fn spaces() -> Option<Spaces> {
        Some(Spaces::new(credentials()?).await.unwrap())
    }

    async fn put(s: &Spaces, key: &str, body: &'static [u8]) {
        s.client.put_object().bucket(&s.bucket).key(key).body(ByteStream::from_static(body)).send().await.unwrap();
    }

    fn names(page: &ListPage) -> Vec<String> {
        let mut v: Vec<_> = page.items.iter().map(|i| i.name.clone()).collect();
        v.sort();
        v
    }

    #[tokio::test]
    #[ignore = "needs S3M_IT_* env vars and a live endpoint"]
    async fn live_round_trip() {
        let Some(s) = spaces().await else { panic!("S3M_IT_* not set") };
        let root = format!("it-{}/", uuid::Uuid::new_v4());
        s.test_connection().await.unwrap();

        s.create_folder(&format!("{root}docs")).await.unwrap();
        put(&s, &format!("{root}docs/a b.txt"), b"hello").await;
        put(&s, &format!("{root}docs/sub/ş.txt"), b"world").await;
        put(&s, &format!("{root}top.txt"), b"top").await;

        let page = s.list_page(&root, "", None, 100).await.unwrap();
        assert_eq!(names(&page), vec!["docs", "top.txt"]);
        let filtered = s.list_page(&root, "to", None, 100).await.unwrap();
        assert_eq!(names(&filtered), vec!["top.txt"]);

        // Paging with a tiny page size must still reach every entry. (MinIO wrongly
        // reports IsTruncated=false for max-keys=1 when a folder marker exists, so use 2.)
        put(&s, &format!("{root}docs/c.txt"), b"c").await;
        let (mut seen, mut pages, mut token) = (0, 0, None);
        loop {
            let p = s.list_page(&format!("{root}docs/"), "", token, 2).await.unwrap();
            seen += p.items.len();
            pages += 1;
            token = p.next_token;
            if token.is_none() {
                break;
            }
        }
        assert!(pages > 1, "expected several pages");
        assert_eq!(seen, 3); // "a b.txt", "c.txt", "sub/"

        s.copy_folder(&format!("{root}docs/"), &format!("{root}copy/")).await.unwrap();
        let all = s.list_all(&format!("{root}copy/"), false).await.unwrap();
        assert_eq!(all.len(), 3);

        let folder = Item {
            name: "copy".into(),
            path: format!("{root}copy/"),
            kind: ItemKind::Folder,
            size: 0,
            modified: None,
            etag: None,
        };
        let renamed = s.rename(&folder, "moved").await.unwrap();
        assert_eq!(renamed, format!("{root}moved/"));
        assert!(s.list_all(&format!("{root}copy/"), true).await.unwrap().is_empty());

        let list = std::env::temp_dir().join(format!("s3m-list-{}.txt", uuid::Uuid::new_v4()));
        assert_eq!(s.export_list(&format!("{root}moved"), &list).await.unwrap(), 3);
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "a b.txt\nc.txt\nsub/ş.txt\n");
        std::fs::remove_file(&list).unwrap();
        assert_eq!(s.export_list(&format!("{root}nothing"), &list).await.unwrap(), 0);
        assert!(!list.exists());

        let (bytes, _, total) = s.read_head_bytes(&format!("{root}moved/a b.txt"), 3).await.unwrap();
        assert_eq!((bytes.as_slice(), total), (&b"hel"[..], 5));

        s.update_metadata(
            &format!("{root}top.txt"),
            MetadataUpdate {
                content_type: "text/plain; charset=utf-8".into(),
                cache_control: "max-age=60".into(),
                content_disposition: String::new(),
                metadata: HashMap::from([("owner".into(), "it".into())]),
            },
        )
        .await
        .unwrap();
        let info = s.head(&format!("{root}top.txt")).await.unwrap();
        assert_eq!(info.cache_control, "max-age=60");
        assert_eq!(info.metadata.get("owner").map(String::as_str), Some("it"));

        let url = s.presign(&format!("{root}top.txt"), 3600).await.unwrap();
        assert!(url.contains("X-Amz-Signature"));

        let n = s
            .delete_items(&[Item { name: String::new(), path: root.clone(), kind: ItemKind::Folder, size: 0, modified: None, etag: None }])
            .await
            .unwrap();
        assert!(n >= 7);
        assert!(s.list_all(&root, true).await.unwrap().is_empty());
    }
}
