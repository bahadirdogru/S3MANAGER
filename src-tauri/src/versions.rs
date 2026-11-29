//! Object version history.

use aws_sdk_s3::types::BucketVersioningStatus;
use serde::Serialize;

use crate::error::{s3, AppResult};
use crate::s3::{norm, Spaces};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectVersion {
    /// `null` for objects written while versioning was off.
    pub id: String,
    pub size: u64,
    /// Unix seconds
    pub modified: Option<i64>,
    pub latest: bool,
    /// A deletion record; it has no content to download.
    pub delete_marker: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Versioning {
    Enabled,
    Suspended,
    Off,
    /// The service or the key does not allow asking.
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionList {
    pub versioning: Versioning,
    /// Newest first
    pub versions: Vec<ObjectVersion>,
}

impl Spaces {
    async fn versioning(&self) -> Versioning {
        match self.client.get_bucket_versioning().bucket(&self.bucket).send().await {
            Ok(r) => match r.status() {
                Some(BucketVersioningStatus::Enabled) => Versioning::Enabled,
                Some(BucketVersioningStatus::Suspended) => Versioning::Suspended,
                _ => Versioning::Off,
            },
            Err(_) => Versioning::Unknown,
        }
    }

    pub async fn list_versions(&self, key: &str) -> AppResult<VersionList> {
        let key = norm(key);
        let mut versions = Vec::new();
        let (mut key_marker, mut id_marker) = (None, None);
        loop {
            let r = self
                .client
                .list_object_versions()
                .bucket(&self.bucket)
                .prefix(key)
                .set_key_marker(key_marker.take())
                .set_version_id_marker(id_marker.take())
                .send()
                .await
                .map_err(s3("Sürümler listelenemedi"))?;
            // The prefix also matches longer keys (`a.txt.bak`); keys are sorted,
            // so the first of those means there is nothing left of ours.
            let mut past_key = false;
            for v in r.versions() {
                if v.key() != Some(key) {
                    past_key = true;
                    continue;
                }
                versions.push(ObjectVersion {
                    id: v.version_id().unwrap_or("null").to_string(),
                    size: v.size().unwrap_or(0).max(0) as u64,
                    modified: v.last_modified().map(|d| d.secs()),
                    latest: v.is_latest().unwrap_or(false),
                    delete_marker: false,
                });
            }
            for m in r.delete_markers() {
                if m.key() != Some(key) {
                    past_key = true;
                    continue;
                }
                versions.push(ObjectVersion {
                    id: m.version_id().unwrap_or("null").to_string(),
                    size: 0,
                    modified: m.last_modified().map(|d| d.secs()),
                    latest: m.is_latest().unwrap_or(false),
                    delete_marker: true,
                });
            }
            if past_key || !r.is_truncated().unwrap_or(false) {
                break;
            }
            key_marker = r.next_key_marker().map(String::from);
            id_marker = r.next_version_id_marker().map(String::from);
            if key_marker.is_none() {
                break;
            }
        }
        // Versions and delete markers arrive in separate lists.
        versions.sort_by_key(|v| (std::cmp::Reverse(v.latest), std::cmp::Reverse(v.modified)));
        Ok(VersionList { versioning: self.versioning().await, versions })
    }
}

#[cfg(test)]
mod live {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use aws_sdk_s3::primitives::ByteStream;
    use aws_sdk_s3::types::VersioningConfiguration;

    use super::*;
    use crate::s3::live::spaces;
    use crate::transfers::{Status, TransferEvent, TransferManager};

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs S3M_IT_* env vars and a live endpoint"]
    async fn live_versions() {
        let mut s = spaces().await.expect("S3M_IT_* not set");
        s.bucket = format!("it-{}", uuid::Uuid::new_v4());
        let name = s.bucket.clone();
        s.create_bucket(&name).await.unwrap();
        s.client
            .put_bucket_versioning()
            .bucket(&name)
            .versioning_configuration(VersioningConfiguration::builder().status(BucketVersioningStatus::Enabled).build())
            .send()
            .await
            .unwrap();
        for (key, body) in [("a.txt", "first"), ("a.txt", "second!"), ("a.txt.bak", "other")] {
            s.client.put_object().bucket(&name).key(key).body(ByteStream::from_static(body.as_bytes())).send().await.unwrap();
            // Version timestamps have one-second resolution.
            tokio::time::sleep(Duration::from_millis(1100)).await;
        }
        s.delete_keys(vec!["a.txt".into()]).await.unwrap();

        let list = s.list_versions("a.txt").await.unwrap();
        assert_eq!(list.versioning, Versioning::Enabled);
        let summary: Vec<_> = list.versions.iter().map(|v| (v.delete_marker, v.latest, v.size)).collect();
        assert_eq!(summary, vec![(true, true, 0), (false, false, 7), (false, false, 5)]);

        // The oldest version is still downloadable after the delete.
        let oldest = list.versions[2].id.clone();
        let dest = std::env::temp_dir().join(format!("s3m-ver-{}", uuid::Uuid::new_v4()));
        let seen: Arc<Mutex<HashMap<String, TransferEvent>>> = Arc::default();
        let sink = {
            let seen = seen.clone();
            Arc::new(move |e: &TransferEvent| {
                seen.lock().unwrap().insert(e.id.clone(), e.clone());
            })
        };
        let s = Arc::new(s);
        let mgr = Arc::new(TransferManager::default());
        let ev = mgr.start_version_download(sink, s.clone(), "a.txt".into(), oldest, 5, dest.clone());
        let status = loop {
            let status = seen.lock().unwrap().get(&ev.id).map(|e| e.status);
            match status {
                Some(st @ (Status::Done | Status::Error | Status::Cancelled)) => break st,
                _ => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        };
        assert_eq!(status, Status::Done);
        assert_eq!(std::fs::read(&dest).unwrap(), b"first");
        std::fs::remove_file(dest).unwrap();

        for key in ["a.txt", "a.txt.bak"] {
            for v in s.list_versions(key).await.unwrap().versions {
                s.client.delete_object().bucket(&name).key(key).version_id(v.id).send().await.unwrap();
            }
        }
        s.client.delete_bucket().bucket(&name).send().await.unwrap();
    }
}
