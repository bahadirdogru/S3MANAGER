//! Every read and write path against a service that has encryption enabled.
//! SSE-S3/KMS need a key service (`S3M_IT_KMS_KEY`); SSE-C needs HTTPS.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::Credentials;
use crate::encryption::SseMode;
use crate::metadata::UploadMetadataSettings;
use crate::s3::live::credentials;
use crate::s3::{Acl, Item, ItemKind, MetadataUpdate, Spaces};
use crate::transfers::{expand_local, Sink, Status, TransferEvent, TransferManager};

type Seen = Arc<Mutex<HashMap<String, TransferEvent>>>;

async fn finish(seen: &Seen, id: &str) {
    for _ in 0..600 {
        let ev = seen.lock().unwrap().get(id).cloned();
        match ev {
            Some(e) if e.status == Status::Done => return,
            Some(e) if matches!(e.status, Status::Error | Status::Cancelled) => panic!("{:?}", e.error),
            _ => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    panic!("transfer did not finish");
}

fn file(path: &str, size: u64) -> Item {
    let name = path.rsplit('/').next().unwrap().to_string();
    Item { name, path: path.into(), kind: ItemKind::File, size, modified: None, etag: None }
}

/// Upload (single and multipart), read, copy, edit, download and zip.
async fn exercise(s: Arc<Spaces>, expected: &str) {
    let root = format!("it-sse-{}/", uuid::Uuid::new_v4());
    let local = std::env::temp_dir().join(format!("s3m-sse-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&local).unwrap();
    let big: Vec<u8> = (0..20 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    std::fs::write(local.join("small.txt"), b"secret").unwrap();
    std::fs::write(local.join("big.bin"), &big).unwrap();

    let seen: Seen = Arc::default();
    let sink: Sink = {
        let seen = seen.clone();
        Arc::new(move |e| {
            seen.lock().unwrap().insert(e.id.clone(), e.clone());
        })
    };
    let mgr = Arc::new(TransferManager::default());
    let paths = ["small.txt", "big.bin"].map(|n| local.join(n).to_string_lossy().into_owned());
    let reqs = expand_local(&paths, &root).unwrap();
    for e in mgr.start_uploads(sink.clone(), s.clone(), reqs, Acl::Private, UploadMetadataSettings::default()) {
        finish(&seen, &e.id).await;
    }
    s.create_folder(&format!("{root}empty")).await.unwrap();

    let small = format!("{root}small.txt");
    assert_eq!(s.head(&small).await.unwrap().encryption, expected);
    assert_eq!(s.head(&format!("{root}big.bin")).await.unwrap().encryption, expected);
    assert_eq!(s.read_head_bytes(&small, 100).await.unwrap().0, b"secret");

    let copy = format!("{root}copy/small.txt");
    s.copy_object(&small, &copy).await.unwrap();
    s.update_metadata(
        &copy,
        MetadataUpdate {
            content_type: "text/plain".into(),
            cache_control: "no-store".into(),
            content_disposition: String::new(),
            metadata: HashMap::new(),
        },
    )
    .await
    .unwrap();
    let info = s.head(&copy).await.unwrap();
    assert_eq!((info.encryption.as_str(), info.cache_control.as_str()), (expected, "no-store"));
    s.copy_folder(&format!("{root}copy/"), &format!("{root}copy2/")).await.unwrap();

    let dl = local.join("dl");
    let items = vec![file(&small, 6), file(&format!("{root}big.bin"), big.len() as u64)];
    for e in mgr.start_downloads(sink.clone(), s.clone(), items.clone(), dl.clone()).await.unwrap() {
        finish(&seen, &e.id).await;
    }
    assert!(std::fs::read(dl.join("big.bin")).unwrap() == big);
    let zip = local.join("a.zip");
    let e = mgr.start_zip(sink, s.clone(), items, zip.clone()).await.unwrap();
    finish(&seen, &e.id).await;

    let all = Item { name: String::new(), path: root.clone(), kind: ItemKind::Folder, size: 0, modified: None, etag: None };
    s.delete_items(&[all]).await.unwrap();
    std::fs::remove_dir_all(local).unwrap();
}

async fn connect(sse: SseMode, sse_key: &str) -> Arc<Spaces> {
    let creds = Credentials { sse, sse_key: sse_key.into(), ..credentials().expect("S3M_IT_* not set") };
    Arc::new(Spaces::new(creds).await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs S3M_IT_* env vars and a live endpoint"]
async fn live_server_managed_encryption() {
    let Ok(kms_key) = std::env::var("S3M_IT_KMS_KEY") else {
        eprintln!("S3M_IT_KMS_KEY not set, skipping");
        return;
    };
    exercise(connect(SseMode::S3, "").await, "SSE-S3").await;
    exercise(connect(SseMode::Kms, &kms_key).await, "SSE-KMS").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs S3M_IT_* env vars and a live endpoint"]
async fn live_customer_key_encryption() {
    if !credentials().expect("S3M_IT_* not set").endpoint.starts_with("https://") {
        eprintln!("SSE-C needs an https endpoint, skipping");
        return;
    }
    let s = connect(SseMode::Customer, "0123456789abcdef0123456789abcdef").await;
    exercise(s.clone(), "SSE-C").await;

    // Objects written without a key stay readable; encrypted ones need the right key.
    let plain = connect(SseMode::None, "").await;
    let key = format!("it-sse-mixed-{}", uuid::Uuid::new_v4());
    plain.create_folder(&format!("{key}/plain")).await.unwrap();
    s.create_folder(&format!("{key}/locked")).await.unwrap();
    s.head(&format!("{key}/plain/")).await.unwrap();
    assert!(plain.head(&format!("{key}/locked/")).await.is_err());
    let other = connect(SseMode::Customer, "ffffffffffffffffffffffffffffffff").await;
    assert!(other.head(&format!("{key}/locked/")).await.is_err());
    assert!(s.presign(&format!("{key}/locked/"), 60).await.is_err());
    s.presign(&format!("{key}/plain/"), 60).await.unwrap();
    s.delete_keys(vec![format!("{key}/plain/"), format!("{key}/locked/")]).await.unwrap();
}
