//! Account-level operations: buckets and bucket policies.

use aws_sdk_s3::error::ProvideErrorMetadata;
use aws_sdk_s3::types::{BucketLocationConstraint, CreateBucketConfiguration};
use serde::Serialize;

use crate::error::{s3, AppError, AppResult};
use crate::s3::Spaces;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BucketInfo {
    pub name: String,
    /// Unix seconds
    pub created: Option<i64>,
}

/// AWS needs the region spelled out for anything but `us-east-1`; S3-compatible
/// services derive it from the endpoint and often reject the constraint.
fn location_constraint(endpoint: &str, region: &str) -> Option<BucketLocationConstraint> {
    let aws = endpoint.contains(".amazonaws.com");
    (aws && region != "us-east-1").then(|| BucketLocationConstraint::from(region))
}

impl Spaces {
    pub async fn list_buckets(&self) -> AppResult<Vec<BucketInfo>> {
        let mut out = Vec::new();
        let mut token = None;
        loop {
            let r = self
                .client
                .list_buckets()
                .set_continuation_token(token.take())
                .send()
                .await
                .map_err(s3("Bucket listeleme hatası"))?;
            out.extend(r.buckets().iter().filter_map(|b| {
                Some(BucketInfo { name: b.name()?.to_string(), created: b.creation_date().map(|d| d.secs()) })
            }));
            token = r.continuation_token().filter(|t| !t.is_empty()).map(String::from);
            if token.is_none() {
                break;
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub async fn create_bucket(&self, name: &str) -> AppResult<()> {
        let config = location_constraint(&self.endpoint, &self.region)
            .map(|c| CreateBucketConfiguration::builder().location_constraint(c).build());
        self.client
            .create_bucket()
            .bucket(name)
            .set_create_bucket_configuration(config)
            .send()
            .await
            .map_err(s3("Bucket oluşturulamadı"))?;
        Ok(())
    }

    /// The service only deletes empty buckets.
    pub async fn delete_bucket(&self, name: &str) -> AppResult<()> {
        if name == self.bucket {
            return Err(AppError::msg("Bağlı olduğunuz bucket silinemez"));
        }
        self.client.delete_bucket().bucket(name).send().await.map_err(s3("Bucket silinemedi"))?;
        Ok(())
    }

    /// The policy document, or an empty string when the bucket has none.
    pub async fn get_bucket_policy(&self, name: &str) -> AppResult<String> {
        match self.client.get_bucket_policy().bucket(name).send().await {
            Ok(r) => Ok(r.policy().unwrap_or_default().to_string()),
            Err(e) if e.as_service_error().and_then(|s| s.code()) == Some("NoSuchBucketPolicy") => Ok(String::new()),
            Err(e) => Err(s3("Politika okunamadı")(e)),
        }
    }

    /// An empty document removes the policy.
    pub async fn put_bucket_policy(&self, name: &str, policy: &str) -> AppResult<()> {
        let policy = policy.trim();
        if policy.is_empty() {
            self.client.delete_bucket_policy().bucket(name).send().await.map_err(s3("Politika silinemedi"))?;
            return Ok(());
        }
        if !serde_json::from_str::<serde_json::Value>(policy).is_ok_and(|v| v.is_object()) {
            return Err(AppError::msg("Politika geçerli bir JSON nesnesi değil"));
        }
        self.client
            .put_bucket_policy()
            .bucket(name)
            .policy(policy)
            .send()
            .await
            .map_err(s3("Politika kaydedilemedi"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_constraint_only_for_aws_outside_us_east_1() {
        let aws = "https://s3.eu-central-1.amazonaws.com";
        assert_eq!(location_constraint(aws, "eu-central-1"), Some(BucketLocationConstraint::EuCentral1));
        assert_eq!(location_constraint(aws, "us-east-1"), None);
        assert_eq!(location_constraint("https://nyc3.digitaloceanspaces.com", "nyc3"), None);
    }
}

#[cfg(test)]
mod live {
    use aws_sdk_s3::primitives::ByteStream;

    use crate::config::{AuthMode, Credentials};
    use crate::s3::live::{credentials, spaces};
    use crate::s3::Spaces;

    /// Unsigned requests read a public bucket and are refused on a private one.
    #[tokio::test]
    #[ignore = "needs S3M_IT_* env vars and a live endpoint"]
    async fn live_anonymous() {
        let mut owner = spaces().await.expect("S3M_IT_* not set");
        owner.bucket = format!("it-{}", uuid::Uuid::new_v4());
        let name = owner.bucket.clone();
        owner.create_bucket(&name).await.unwrap();
        owner
            .client
            .put_object()
            .bucket(&name)
            .key("a.txt")
            .body(ByteStream::from_static(b"public"))
            .send()
            .await
            .unwrap();
        let anonymous = Spaces::new(Credentials {
            auth: AuthMode::Anonymous,
            key: String::new(),
            secret: String::new(),
            bucket: name.clone(),
            ..credentials().unwrap()
        })
        .await
        .unwrap();
        assert!(anonymous.test_connection().await.is_err(), "bucket is still private");

        let policy = format!(
            r#"{{"Version":"2012-10-17","Statement":[{{"Effect":"Allow","Principal":"*","Action":["s3:ListBucket","s3:GetObject"],"Resource":["arn:aws:s3:::{name}","arn:aws:s3:::{name}/*"]}}]}}"#
        );
        owner.put_bucket_policy(&name, &policy).await.unwrap();
        anonymous.test_connection().await.unwrap();
        assert_eq!(anonymous.list_page("", "", None, 10).await.unwrap().items.len(), 1);
        assert_eq!(anonymous.read_head_bytes("a.txt", 100).await.unwrap().0, b"public");
        assert!(anonymous.create_folder("nope").await.is_err());

        owner.delete_keys(vec!["a.txt".into()]).await.unwrap();
        owner.client.delete_bucket().bucket(&name).send().await.unwrap();
    }

    /// The default credential chain picks up the environment. Needs the
    /// `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` of the test endpoint.
    #[tokio::test]
    #[ignore = "needs S3M_IT_* env vars and a live endpoint"]
    async fn live_credential_chain() {
        let creds = credentials().expect("S3M_IT_* not set");
        if std::env::var("AWS_ACCESS_KEY_ID").is_err() {
            eprintln!("AWS_ACCESS_KEY_ID not set, skipping");
            return;
        }
        let iam = Spaces::new(Credentials { auth: AuthMode::Iam, key: String::new(), secret: String::new(), ..creds }).await.unwrap();
        iam.test_connection().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs S3M_IT_* env vars and a live endpoint"]
    async fn live_buckets() {
        let Some(s) = spaces().await else { panic!("S3M_IT_* not set") };
        let name = format!("it-{}", uuid::Uuid::new_v4());

        s.create_bucket(&name).await.unwrap();
        assert!(s.list_buckets().await.unwrap().iter().any(|b| b.name == name));

        assert_eq!(s.get_bucket_policy(&name).await.unwrap(), "");
        let policy = format!(
            r#"{{"Version":"2012-10-17","Statement":[{{"Effect":"Allow","Principal":"*","Action":["s3:GetObject"],"Resource":["arn:aws:s3:::{name}/*"]}}]}}"#
        );
        s.put_bucket_policy(&name, &policy).await.unwrap();
        assert!(s.get_bucket_policy(&name).await.unwrap().contains("s3:GetObject"));
        assert!(s.put_bucket_policy(&name, "not json").await.is_err());
        s.put_bucket_policy(&name, "  ").await.unwrap();
        assert_eq!(s.get_bucket_policy(&name).await.unwrap(), "");

        assert!(s.delete_bucket(&s.bucket.clone()).await.is_err());
        s.delete_bucket(&name).await.unwrap();
        assert!(!s.list_buckets().await.unwrap().iter().any(|b| b.name == name));
    }
}
