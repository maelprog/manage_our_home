use std::time::Duration;

use aws_credential_types::Credentials;
use aws_sdk_s3::config::timeout::TimeoutConfig;
use aws_sdk_s3::config::{BehaviorVersion, Config, Region};
use aws_sdk_s3::presigning::PresigningConfig;
use aws_sdk_s3::primitives::ByteStream;
use aws_sdk_s3::types::{Delete, ObjectIdentifier};
use aws_sdk_s3::Client;
use chrono::{DateTime, Utc};

/// Thin wrapper around the S3 client pointed at MinIO (architecture.md:
/// object storage for event file attachments). MinIO speaks the S3 API, so
/// the AWS SDK works unmodified against it via `endpoint_url` +
/// `force_path_style` (MinIO doesn't support virtual-hosted-style bucket
/// URLs by default).
#[derive(Clone)]
pub struct Storage {
    client: Client,
    bucket: String,
}

/// Short-lived presigned URLs only (architecture.md's "Uploads (MinIO)"
/// section) — no public bucket, no long-lived links.
const PRESIGNED_URL_TTL: Duration = Duration::from_secs(300);

/// Upper bound on one S3 operation, retries included (#216).
///
/// Handlers call S3 with a transaction open — the upload's `put_object`
/// (row first, object second, see `agenda::attachments`) and the batched
/// deletes that precede a row delete — so each call holds a pool connection
/// for as long as it lasts. The SDK sets no operation timeout of its own: a
/// MinIO that accepts the connection and then stalls would hold that
/// connection with no bound. Thirty seconds is far above a 20 MiB
/// `put_object` on the same network, and short enough that a stalled
/// storage cannot pin the pool for long.
pub const S3_OPERATION_TIMEOUT: Duration = Duration::from_secs(30);

/// Client configuration for [`Storage::from_env`].
fn client_config(endpoint: String, credentials: Credentials, region: String) -> Config {
    aws_sdk_s3::config::Builder::new()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new(region))
        .endpoint_url(endpoint)
        .credentials_provider(credentials)
        .force_path_style(true)
        .timeout_config(
            TimeoutConfig::builder()
                .operation_timeout(S3_OPERATION_TIMEOUT)
                .build(),
        )
        .build()
}

impl Storage {
    pub fn new(client: Client, bucket: String) -> Self {
        Self { client, bucket }
    }

    pub async fn from_env() -> anyhow::Result<Self> {
        let endpoint = std::env::var("MINIO_ENDPOINT")?;
        let access_key = std::env::var("MINIO_ACCESS_KEY")?;
        let secret_key = std::env::var("MINIO_SECRET_KEY")?;
        let bucket = std::env::var("MINIO_BUCKET")?;
        let region = std::env::var("MINIO_REGION").unwrap_or_else(|_| "us-east-1".into());

        let credentials = Credentials::new(access_key, secret_key, None, None, "minio-static");
        let config = client_config(endpoint, credentials, region);

        Ok(Self::new(Client::from_conf(config), bucket))
    }

    /// Uploads bytes at `key`, validated by the caller beforehand (MIME
    /// sniffed from content, not extension; size checked before this call).
    ///
    /// `Bytes` rather than `Vec<u8>`: the SDK takes it over as is, and the
    /// caller hands over the buffer it read the upload into instead of a
    /// copy of it (#249).
    pub async fn put_object(
        &self,
        key: &str,
        body: bytes::Bytes,
        content_type: &str,
    ) -> anyhow::Result<()> {
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(ByteStream::from(body))
            .content_type(content_type)
            .send()
            .await?;
        Ok(())
    }

    /// Short-lived presigned GET URL — never a public bucket link.
    pub async fn presigned_get_url(&self, key: &str) -> anyhow::Result<String> {
        let presigned = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .presigned(PresigningConfig::expires_in(PRESIGNED_URL_TTL)?)
            .await?;
        Ok(presigned.uri().to_string())
    }

    /// The bytes stored at `key`, read whole. For the small objects the API
    /// serves itself rather than through a presigned link: the profile photo
    /// (`avatar`, #467), a JPEG of a few tens of kilobytes, which the pages'
    /// CSP would refuse from the storage's origin.
    pub async fn get_object(&self, key: &str) -> anyhow::Result<bytes::Bytes> {
        let object = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await?;
        Ok(object.body.collect().await?.into_bytes())
    }

    /// The bytes stored at `key` — or only `start..=end` of them — as a
    /// stream, never held whole: an attachment may weigh 20 MiB, and a
    /// video player reads it in ranges (`agenda::attachments`, #775).
    /// The range is the caller's, checked against the size it stored.
    pub async fn get_object_stream(
        &self,
        key: &str,
        range: Option<(u64, u64)>,
    ) -> anyhow::Result<ByteStream> {
        let object = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .set_range(range.map(|(start, end)| format!("bytes={start}-{end}")))
            .send()
            .await?;
        Ok(object.body)
    }

    /// Every object in the bucket, or under `prefix` when given, walked
    /// through `ListObjectsV2`'s continuation tokens.
    ///
    /// Only the reconciliation pass (`attachment_reconcile`, #58) needs
    /// this: the API itself always reaches an object through a
    /// `storage_key` it already read from a row. Finding the objects *no*
    /// row names is exactly what nothing could do before.
    ///
    /// Paginated because the request is capped at 1000 keys server-side
    /// and silently truncated past that — a single page would quietly
    /// report a large bucket as a small one, and every key it failed to
    /// list would look like it simply wasn't there.
    pub async fn list_objects(&self, prefix: Option<&str>) -> anyhow::Result<Vec<StoredObject>> {
        let mut objects = Vec::new();
        let mut continuation_token: Option<String> = None;

        loop {
            let response = self
                .client
                .list_objects_v2()
                .bucket(&self.bucket)
                .set_prefix(prefix.map(str::to_string))
                .set_continuation_token(continuation_token)
                .send()
                .await?;

            for object in response.contents() {
                let Some(key) = object.key() else { continue };
                objects.push(StoredObject {
                    key: key.to_string(),
                    size_bytes: object.size().unwrap_or(0),
                    last_modified: object
                        .last_modified()
                        .and_then(|t| DateTime::from_timestamp(t.secs(), t.subsec_nanos())),
                });
            }

            // `is_truncated` and the token are both optional on the wire;
            // treating a missing token as "no more pages" is the only
            // terminating reading, and looping forever on the same page
            // is the alternative.
            match response.next_continuation_token() {
                Some(token) if response.is_truncated().unwrap_or(false) => {
                    continuation_token = Some(token.to_string());
                }
                _ => break,
            }
        }

        Ok(objects)
    }

    /// Deletes many keys in as few round trips as S3 allows. Callers run
    /// this inside an open transaction (see `agenda::attachments::
    /// delete_objects`), so a key-at-a-time loop would hold that
    /// transaction and its locks open for one network round trip per
    /// attachment — a group delete has no bound on how many that is.
    ///
    /// An empty list makes no request at all: S3 rejects a `Delete` with
    /// no objects in it, and "nothing to delete" is the common case.
    pub async fn delete_objects(&self, keys: &[String]) -> anyhow::Result<()> {
        for chunk in keys.chunks(DELETE_OBJECTS_MAX_KEYS) {
            let mut delete = Delete::builder();
            for key in chunk {
                delete = delete.objects(ObjectIdentifier::builder().key(key).build()?);
            }

            let response = self
                .client
                .delete_objects()
                .bucket(&self.bucket)
                .delete(delete.build()?)
                .send()
                .await?;

            // A 200 is not proof the keys are gone: `DeleteObjects`
            // reports per-key failures in the response body. Letting one
            // through would defeat the whole point of deleting the objects
            // before the rows.
            if let Some(report) = delete_errors_report(response.errors()) {
                anyhow::bail!("delete_objects: {report}");
            }
        }
        Ok(())
    }
}

/// Whether `err`, from [`Storage::get_object_stream`] or
/// [`Storage::get_object`], says no object is stored at the key — S3's
/// `NoSuchKey` — rather than a storage that failed to answer (#1069).
pub fn is_missing_object(err: &anyhow::Error) -> bool {
    use aws_sdk_s3::error::SdkError;
    use aws_sdk_s3::operation::get_object::GetObjectError;
    err.downcast_ref::<SdkError<GetObjectError>>()
        .and_then(SdkError::as_service_error)
        .is_some_and(GetObjectError::is_no_such_key)
}

/// One entry of a bucket listing (see [`Storage::list_objects`]).
///
/// `last_modified` is optional because the field is optional on the wire.
/// It is carried rather than defaulted: the reconciliation pass uses it to
/// tell an orphan from an upload still in flight, and a missing timestamp
/// has to mean "can't tell", not "arbitrarily old".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredObject {
    pub key: String,
    pub size_bytes: i64,
    pub last_modified: Option<DateTime<Utc>>,
}

/// S3 caps a single `DeleteObjects` request at 1000 keys.
const DELETE_OBJECTS_MAX_KEYS: usize = 1000;

/// Turns the per-key failures `DeleteObjects` returns in its response body
/// into a message, or `None` when every key was deleted. Callers treat
/// `Some` as a failed delete.
fn delete_errors_report(errors: &[aws_sdk_s3::types::Error]) -> Option<String> {
    if errors.is_empty() {
        return None;
    }
    let detail = errors
        .iter()
        .map(|e| {
            format!(
                "{} ({}: {})",
                e.key().unwrap_or("<no key>"),
                e.code().unwrap_or("<no code>"),
                e.message().unwrap_or("<no message>"),
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("{} object(s) not deleted: {detail}", errors.len()))
}

/// Restricted set of file types accepted for event attachments
/// (architecture.md's "Uploads (MinIO)" section). Sniffed from the actual
/// bytes via `infer`, never trusted from the client-supplied filename/MIME.
/// The two videos (#774) are the containers browsers play natively; a
/// QuickTime or Matroska file stays out.
const ALLOWED_MIME_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/webp",
    "application/pdf",
    "video/mp4",
    "video/webm",
];

pub const MAX_ATTACHMENT_SIZE_BYTES: usize = 20 * 1024 * 1024;

/// Framing margin added on top of `MAX_ATTACHMENT_SIZE_BYTES` to size the
/// upload route's request body limit. A multipart body carries the boundary
/// delimiters, the part's `Content-Disposition`/`Content-Type` headers and
/// the filename around the file bytes, so a body limit set to the cap itself
/// would refuse a file of exactly the cap. 64 KiB is far more than a
/// single-field body needs, and small enough that it raises nothing: the
/// authority on attachment size stays the handler's own check.
pub const UPLOAD_FRAMING_MARGIN_BYTES: usize = 64 * 1024;

/// Request body limit for the attachment upload route. axum's
/// `DefaultBodyLimit` is 2 MiB unless a route says otherwise, and it bounds
/// the body the `Multipart` extractor hands over: reading a field past that
/// many bytes fails, so every attachment over 2 MiB died there while
/// `MAX_ATTACHMENT_SIZE_BYTES` announced 20 MiB — and, `upload_attachment`
/// mapping every `MultipartError` to one code, the answer was
/// `invalid_multipart` (400) rather than the cap's `file_too_large` (#190).
/// Set on the route in `lib.rs`.
///
/// Deliberately above the cap rather than equal to it, so an oversized upload
/// is answered by the handler — which knows it is a size problem — and the
/// limit only ever stops a body whose framing is itself absurd.
pub const MAX_UPLOAD_BODY_BYTES: usize = MAX_ATTACHMENT_SIZE_BYTES + UPLOAD_FRAMING_MARGIN_BYTES;

// apps/web's upload page relays to this route under the limit
// `manage_our_home_http_guard` holds for both (#243): a cap raised here
// without it would leave the page refusing what this route accepts.
const _: () = assert!(MAX_UPLOAD_BODY_BYTES == manage_our_home_http_guard::MAX_UPLOAD_BODY_BYTES);

/// Sniffs the real MIME type from file content and rejects anything outside
/// the allow-list, regardless of what the client claims.
pub fn sniff_and_validate_mime(bytes: &[u8]) -> Option<&'static str> {
    let kind = infer::get(bytes)?;
    let mime = kind.mime_type();
    ALLOWED_MIME_TYPES.iter().find(|&&m| m == mime).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_sdk_s3::types::Error as S3Error;

    fn get_object_error(
        err: aws_sdk_s3::operation::get_object::GetObjectError,
        status: u16,
    ) -> anyhow::Error {
        let raw = aws_sdk_s3::config::http::HttpResponse::new(
            status.try_into().unwrap(),
            aws_sdk_s3::primitives::SdkBody::empty(),
        );
        aws_sdk_s3::error::SdkError::service_error(err, raw).into()
    }

    #[test]
    fn no_such_key_is_a_missing_object() {
        use aws_sdk_s3::operation::get_object::GetObjectError;
        use aws_sdk_s3::types::error::NoSuchKey;
        let err = get_object_error(GetObjectError::NoSuchKey(NoSuchKey::builder().build()), 404);
        assert!(is_missing_object(&err));
    }

    #[test]
    fn a_storage_failing_is_no_missing_object() {
        use aws_sdk_s3::operation::get_object::GetObjectError;
        use aws_sdk_s3::types::error::InvalidObjectState;
        let refused = get_object_error(
            GetObjectError::InvalidObjectState(InvalidObjectState::builder().build()),
            403,
        );
        assert!(!is_missing_object(&refused));
        let timeout: anyhow::Error = aws_sdk_s3::error::SdkError::<
            GetObjectError,
            aws_sdk_s3::config::http::HttpResponse,
        >::timeout_error("operation timed out")
        .into();
        assert!(!is_missing_object(&timeout));
        assert!(!is_missing_object(&anyhow::anyhow!("NoSuchKey")));
    }

    #[test]
    fn a_response_with_no_errors_reports_nothing() {
        assert!(delete_errors_report(&[]).is_none());
    }

    #[test]
    fn the_report_names_every_key_that_was_not_deleted() {
        let errors = [
            S3Error::builder()
                .key("group/event/one")
                .code("AccessDenied")
                .message("Access Denied")
                .build(),
            S3Error::builder()
                .key("group/event/two")
                .code("InternalError")
                .message("we encountered an internal error")
                .build(),
        ];

        let report = delete_errors_report(&errors).expect("a non-empty error list must report");

        assert!(report.contains("group/event/one"), "{report}");
        assert!(report.contains("group/event/two"), "{report}");
        assert!(report.contains("AccessDenied"), "{report}");
        assert!(report.contains('2'), "{report}");
    }

    /// The three fields are all optional on the wire. A key that fails
    /// without naming itself is still a failure — reporting it as one
    /// matters more than the missing detail, since the alternative is
    /// treating the delete as a success and leaking the object.
    #[test]
    fn an_error_missing_its_fields_still_reports() {
        let report = delete_errors_report(&[S3Error::builder().build()])
            .expect("an error with no fields is still an error");
        assert!(report.contains('1'), "{report}");
    }

    /// See `S3_OPERATION_TIMEOUT`: without it a stalled MinIO holds a pool
    /// connection with no bound (#216).
    #[test]
    fn the_production_client_bounds_every_operation() {
        let config = client_config(
            "http://127.0.0.1:1".into(),
            Credentials::new("test", "test", None, None, "minio-static"),
            "us-east-1".into(),
        );

        assert_eq!(
            config.timeout_config().and_then(|t| t.operation_timeout()),
            Some(S3_OPERATION_TIMEOUT),
        );
    }

    /// The start of an MP4: an `ftyp` box, major brand `isom`.
    const MP4_HEAD: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2avc1mp41";

    /// The start of a WebM: an EBML header whose DocType is `webm`.
    const WEBM_HEAD: &[u8] = b"\x1a\x45\xdf\xa3\x9f\x42\x86\x81\x01\x42\xf7\x81\x01\x42\xf2\x81\x04\x42\xf3\x81\x08\x42\x82\x84webm\x42\x87\x81\x04\x42\x85\x81\x02";

    /// #774: the two video containers browsers play natively join the
    /// list, recognised by their bytes like the rest.
    #[test]
    fn an_mp4_or_a_webm_is_accepted_by_its_bytes() {
        assert_eq!(sniff_and_validate_mime(MP4_HEAD), Some("video/mp4"));
        assert_eq!(sniff_and_validate_mime(WEBM_HEAD), Some("video/webm"));
    }

    /// The name is never read: an executable called `film.mp4` is still an
    /// executable, and other video containers stay out.
    #[test]
    fn an_executable_named_like_a_video_is_refused() {
        let mut elf = b"\x7fELF\x02\x01\x01\x00".to_vec();
        elf.resize(64, 0);
        assert_eq!(sniff_and_validate_mime(&elf), None);
        let mut exe = b"MZ\x90\x00\x03\x00\x00\x00".to_vec();
        exe.resize(64, 0);
        assert_eq!(sniff_and_validate_mime(&exe), None);
        // QuickTime and Matroska: video, but not on the list.
        assert_eq!(
            sniff_and_validate_mime(b"\x00\x00\x00\x14ftypqt  \x00\x00\x02\x00qt  "),
            None
        );
        assert_eq!(
            sniff_and_validate_mime(b"\x1a\x45\xdf\xa3\x93\x42\x82\x88matroska\x42\x87\x81\x04"),
            None
        );
    }

    /// An empty key list must not reach S3 at all: `DeleteObjects` rejects
    /// an empty `Delete` element (`MalformedXML`), and "delete a group /
    /// event that has no attachments" is the common case. The storage here
    /// points at an unreachable endpoint, so any request at all would
    /// surface as an error.
    #[tokio::test]
    async fn deleting_an_empty_key_list_never_calls_storage() {
        let credentials = Credentials::new("test", "test", None, None, "minio-static");
        let config = aws_sdk_s3::config::Builder::new()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .endpoint_url("http://127.0.0.1:1")
            .credentials_provider(credentials)
            .force_path_style(true)
            .build();
        let storage = Storage::new(Client::from_conf(config), "test-bucket".into());

        storage
            .delete_objects(&[])
            .await
            .expect("no keys means no request, not a failed one");
    }
}
