//! Local file uploads: a signed URL, a temporary directory, and the calls the browser makes.
//!
//! See `docs/uploads.md` for the contract this implements.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::StreamExt as _;
use laravel::http::{Request, Response, StatusCode, UploadedFile};
use laravel::storage::Disk;
use laravel_core::config::filesystems::{DiskConfig, Filesystems};
use laravel_core::context::{Context, Internals as _};
use serde::Deserialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::component::{Call, Component, ComponentContext, WireField};
use crate::config::LivewireConfig;
use crate::error::LivewireError;

/// The multipart body the upload endpoint reads: the client repeats `files[]`.
#[derive(Debug, Deserialize, laravel::validation::Validate)]
#[validate(anyone)]
struct UploadForm {
    #[validate(required)]
    files: Vec<UploadedFile>,
}

/// The signature an upload URL carries: the component, the expiry, and the application key.
fn sign(key: &[u8], id: &str, expires: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key);
    hasher.update(b"|");
    hasher.update(id.as_bytes());
    hasher.update(b"|");
    hasher.update(expires.to_string().as_bytes());

    let mut text = String::with_capacity(64);
    for byte in hasher.finalize() {
        use std::fmt::Write as _;
        let _ = write!(text, "{byte:02x}");
    }

    text
}

/// The upload URL for `id`, valid for the configured window.
///
/// # Errors
///
/// Fails when the application key or the clock is unavailable.
pub fn signed_url(config: &LivewireConfig, id: &str) -> Result<String, LivewireError> {
    let key = crate::render::app_key()?;
    let key_text = crate::engine::app_key().ok_or_else(|| LivewireError::Database {
        message: "the application key is unavailable".to_owned(),
    })?;
    let expires = now().ok_or_else(|| LivewireError::Database {
        message: "the clock is unavailable".to_owned(),
    })? + config.temporary_file_upload.max_upload_time * 60;

    Ok(format!(
        "{}?component={id}&expires={expires}&signature={}",
        crate::frontend::Endpoints::new(&key_text).upload(),
        sign(&key, id, expires)
    ))
}

/// Whether an upload URL was made for `id` and has not expired.
#[must_use]
pub fn signature_is_valid(id: &str, expires: u64, signature: &str) -> bool {
    if expires < now().unwrap_or(u64::MAX) {
        return false;
    }

    crate::render::app_key().is_ok_and(|key| sign(&key, id, expires) == signature)
}

/// How long a preview URL stays valid, matching upstream's half-hour window.
const PREVIEW_LIFETIME_SECONDS: u64 = 30 * 60;

/// The signed URL that serves a temporary file's preview.
///
/// The template helper `livewire_preview_url` calls this, and an application can call it directly
/// when it builds a preview URL outside a component template.
///
/// # Errors
///
/// Fails when the application key or the clock is unavailable.
pub fn preview_url(filename: &str) -> Result<String, LivewireError> {
    let key = crate::render::app_key()?;
    let key_text = crate::engine::app_key().ok_or_else(|| LivewireError::Database {
        message: "the application key is unavailable".to_owned(),
    })?;
    let expires = now().ok_or_else(|| LivewireError::Database {
        message: "the clock is unavailable".to_owned(),
    })? + PREVIEW_LIFETIME_SECONDS;

    Ok(format!(
        "{}/preview-file/{filename}?expires={expires}&signature={}",
        crate::frontend::Endpoints::new(&key_text).prefix(),
        sign(&key, filename, expires)
    ))
}

/// The current Unix time, or `None` when the clock is unreadable.
fn now() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

/// The disk temporary uploads live on, named by the configuration or the application default.
fn upload_disk(config: &LivewireConfig) -> Result<Disk, LivewireError> {
    let name = config.temporary_file_upload.disk.clone();
    let disk = match name {
        Some(name) => laravel::storage::disk(&name),
        None => laravel::storage::default_disk(),
    };

    disk.map_err(|error| LivewireError::Storage {
        message: error.to_string(),
    })
}

/// The key of a temporary file on the upload disk.
fn upload_key(config: &LivewireConfig, filename: &str) -> String {
    let directory = temporary_directory(config);

    if directory.is_empty() {
        filename.to_owned()
    } else {
        format!("{directory}/{filename}")
    }
}

/// Whether the configured disk is S3-backed, whose previews are temporary bucket URLs.
fn uses_s3(config: &LivewireConfig) -> bool {
    let fallback = config.temporary_file_upload.disk.as_deref() == Some("s3");
    let Some(context) = Context::current() else {
        return fallback;
    };
    let Some(filesystems) = context.config().get::<Filesystems>() else {
        return fallback;
    };
    let name = config
        .temporary_file_upload
        .disk
        .as_deref()
        .unwrap_or(&filesystems.default);

    matches!(filesystems.disks.get(name), Some(DiskConfig::S3(_)))
}

/// A temporary file name that cannot leave the directory.
#[must_use]
pub fn temporary_name(client: &str) -> String {
    let extension = Path::new(client)
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            extension.len() <= 8 && extension.chars().all(|character| character.is_ascii_alphanumeric())
        })
        .map(|extension| format!(".{extension}"))
        .unwrap_or_default();

    format!("{}{extension}", laravel::str::random(20))
}

/// The dispatch entry the client listens for, which the upload manager handles.
fn dispatch(name: &str, params: Value) -> Value {
    Value::Object(Map::from_iter([
        ("name".to_owned(), Value::from(name)),
        ("params".to_owned(), params),
        ("self".to_owned(), Value::Bool(true)),
    ]))
}

/// The file facts the browser sends before an upload, which S3 presigning needs.
#[derive(Debug, Deserialize)]
struct FileInfo {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "type")]
    content_type: String,
}

/// Handles `_startUpload`, which answers with the URL the browser posts or PUTs to.
///
/// An S3 disk answers with a presigned bucket URL, so the browser uploads the bytes directly. A
/// local disk answers with the application's own signed endpoint.
///
/// # Errors
///
/// Fails when the application key is unavailable, an S3 disk cannot sign the URL, or the S3 disk is
/// asked for more than one file.
pub async fn start_upload(
    context: &mut ComponentContext,
    config: &LivewireConfig,
    call: &Call,
) -> Result<Option<Value>, LivewireError> {
    let name: String = call.params.arg("name", 0)?;
    let files: Vec<FileInfo> = call.params.optional("files", 1)?.unwrap_or_default();
    let multiple: bool = call.params.optional("multiple", 2)?.unwrap_or(false);

    if uses_s3(config) {
        if multiple {
            return Err(LivewireError::S3MultipleFiles);
        }

        let file = files
            .first()
            .ok_or_else(|| LivewireError::MalformedPayload("the upload names no file".to_owned()))?;

        let filename = temporary_name(&file.name);
        let key = upload_key(config, &filename);
        let expiration =
            std::time::Duration::from_secs(config.temporary_file_upload.max_upload_time.saturating_mul(60));
        let request = upload_disk(config)?
            .temporary_upload_url(&key, expiration)
            .await
            .map_err(|error| LivewireError::Storage {
                message: error.to_string(),
            })?;

        let payload = s3_payload(sign_path(&filename)?, request.url, &request.headers, &file.content_type);

        context.push_effect(
            "dispatches",
            dispatch(
                "upload:generatedSignedUrlForS3",
                Value::Object(Map::from_iter([
                    ("name".to_owned(), Value::from(name)),
                    ("payload".to_owned(), payload),
                ])),
            ),
        );

        return Ok(None);
    }

    let url = signed_url(config, &context.id)?;

    context.push_effect(
        "dispatches",
        dispatch(
            "upload:generatedSignedUrl",
            Value::Object(Map::from_iter([
                ("name".to_owned(), Value::from(name)),
                ("url".to_owned(), Value::from(url)),
            ])),
        ),
    );

    Ok(None)
}

/// The payload the browser PUTs to S3: the signed temporary path, the URL, and the headers.
///
/// The browser owns the host header, and a presigned request's host is the bucket's, so it is
/// dropped. The content type is the file's own, which the signature does not cover.
fn s3_payload(signed_path: String, url: String, headers: &laravel::axum::http::HeaderMap, content_type: &str) -> Value {
    let mut signed = Map::new();
    for (name, value) in headers {
        if name.as_str().eq_ignore_ascii_case("host") {
            continue;
        }
        if let Ok(value) = value.to_str() {
            signed.insert(name.as_str().to_owned(), Value::from(value));
        }
    }

    let content_type = if content_type.is_empty() {
        "application/octet-stream"
    } else {
        content_type
    };
    let has_content_type = signed.keys().any(|name| name.eq_ignore_ascii_case("content-type"));
    if !has_content_type {
        signed.insert("Content-Type".to_owned(), Value::from(content_type));
    }

    Value::Object(Map::from_iter([
        ("path".to_owned(), Value::from(signed_path)),
        ("url".to_owned(), Value::from(url)),
        ("headers".to_owned(), Value::Object(signed)),
    ]))
}

/// The token upstream puts in front of a temporary path: the first eight hex characters of an
/// HMAC-SHA256 over the path under the application key.
fn sign_path(path: &str) -> Result<String, LivewireError> {
    let key = crate::render::app_key()?;
    let signature = laravel_core::crypt::hmac::sign(&key, [path]);
    let token = signature.get(..8).ok_or_else(|| LivewireError::Database {
        message: "the application key produced no signature".to_owned(),
    })?;

    Ok(format!("{token}:{path}"))
}

/// Reads the path out of a signed temporary reference, or `None` when the token does not match.
fn path_from_signed(signed: &str) -> Option<String> {
    let (token, path) = signed.split_once(':')?;
    let key = crate::render::app_key().ok()?;
    let expected = laravel_core::crypt::hmac::sign(&key, [path]);
    let expected = expected.get(..8)?;

    (expected == token && filename_is_safe(path)).then(|| path.to_owned())
}

/// Handles `_finishUpload`, which writes the temporary names into the component's field.
///
/// # Errors
///
/// Fails when a temporary reference is not signed by this application, the field is unknown, or the
/// value does not fit its type.
pub fn finish_upload(
    component: &mut dyn Component,
    fields: &[WireField],
    context: &mut ComponentContext,
    call: &Call,
) -> Result<Option<Value>, LivewireError> {
    let name: String = call.params.arg("name", 0)?;
    let signed_paths: Vec<String> = call.params.arg("tmpFilenames", 1)?;
    let multiple: bool = call.params.optional("multiple", 2)?.unwrap_or(false);
    let append: bool = call.params.optional("append", 3)?.unwrap_or(true);

    let mut paths = Vec::with_capacity(signed_paths.len());
    for signed in &signed_paths {
        paths.push(path_from_signed(signed).ok_or(LivewireError::InvalidSignedReference)?);
    }

    let bare: Vec<Value> = paths.iter().cloned().map(Value::from).collect();
    let file = if multiple {
        let mut file = Value::Array(bare.clone());
        if append && let Value::Array(mut existing) = field_at_path(component, &name) {
            existing.extend(bare.iter().cloned());
            file = Value::Array(existing);
        }
        file
    } else {
        let single = bare.first().cloned().unwrap_or(Value::Null);
        if let Value::Array(mut existing) = field_at_path(component, &name) {
            existing.push(single);
            Value::Array(existing)
        } else {
            single
        }
    };

    crate::render::apply_update(component, fields, None, &name, file)?;

    let finished = if multiple {
        bare
    } else {
        bare.first().cloned().into_iter().collect()
    };
    context.push_effect(
        "dispatches",
        dispatch(
            "upload:finished",
            Value::Object(Map::from_iter([
                ("name".to_owned(), Value::from(name)),
                ("tmpFilenames".to_owned(), Value::Array(finished)),
            ])),
        ),
    );

    Ok(None)
}

/// Reads the field at a dotted path out of the component's dehydrated wire fields.
fn field_at_path(component: &dyn Component, path: &str) -> Value {
    let mut segments = path.split('.');
    let root = segments.next().unwrap_or(path);

    let mut data = Map::new();
    component.dehydrate_fields(&mut data);
    let mut current = data.get(root).cloned().unwrap_or(Value::Null);

    for segment in segments {
        let (value, _) = crate::synthesizers::split_tuple(&current);
        current = match value {
            Value::Object(map) => map.get(segment).cloned().unwrap_or(Value::Null),
            Value::Array(items) => segment
                .parse::<usize>()
                .ok()
                .and_then(|index| items.get(index).cloned())
                .unwrap_or(Value::Null),
            _ => Value::Null,
        };
    }

    crate::synthesizers::split_tuple(&current).0
}

/// Handles `_uploadErrored`, which tells the browser the upload failed.
///
/// # Errors
///
/// Fails when the call carries no field name.
pub fn upload_errored(context: &mut ComponentContext, call: &Call) -> Result<Option<Value>, LivewireError> {
    let name: String = call.params.arg("name", 0)?;
    let errors: Option<Value> = call.params.optional("errors", 1)?;

    context.push_effect(
        "dispatches",
        dispatch(
            "upload:errored",
            Value::Object(Map::from_iter([("name".to_owned(), Value::from(name.clone()))])),
        ),
    );

    let mut messages = Vec::new();
    if let Some(value) = errors {
        let parsed = match value {
            Value::String(json) => serde_json::from_str::<Value>(&json).ok(),
            value => Some(value),
        };

        if let Some(object) = parsed {
            let errors = object.get("errors").unwrap_or(&object);
            if let Some(errors) = errors.as_object() {
                for messages_for_field in errors.values() {
                    if let Some(messages_for_field) = messages_for_field.as_array() {
                        messages.extend(messages_for_field.iter().filter_map(Value::as_str).map(str::to_owned));
                    } else if let Some(message) = messages_for_field.as_str() {
                        messages.push(message.to_owned());
                    }
                }
            }
        }
    }

    if messages.is_empty() {
        messages.push(format!("The {name} failed to upload."));
    }

    let first = messages.first().cloned().unwrap_or_default();
    context.add_error(name, first);

    Ok(None)
}

/// Handles `_removeUpload`, which deletes a temporary file and removes it from the field.
///
/// # Errors
///
/// Fails when the call carries no field name or file name.
pub async fn remove_upload(
    component: &mut dyn Component,
    fields: &[WireField],
    context: &mut ComponentContext,
    config: &LivewireConfig,
    call: &Call,
) -> Result<Option<Value>, LivewireError> {
    let name: String = call.params.arg("name", 0)?;
    let filename: String = call.params.arg("tmpFilename", 1)?;

    match field_at_path(component, &name) {
        Value::Array(items) if items.first().is_some_and(Value::is_string) => {
            context.push_effect(
                "dispatches",
                dispatch(
                    "upload:removed",
                    Value::Object(Map::from_iter([
                        ("name".to_owned(), Value::from(name.clone())),
                        ("tmpFilename".to_owned(), Value::from(filename.clone())),
                    ])),
                ),
            );

            let mut deleted = false;
            let mut kept = Vec::with_capacity(items.len());
            for item in items {
                if item.as_str() == Some(filename.as_str()) {
                    if !deleted
                        && filename_is_safe(&filename)
                        && let Ok(disk) = upload_disk(config)
                    {
                        let _ = disk.delete(&upload_key(config, &filename)).await;
                        deleted = true;
                    }
                } else {
                    kept.push(item);
                }
            }

            crate::render::apply_update(component, fields, None, &name, Value::Array(kept))?;
        }
        Value::String(current) if current == filename => {
            if filename_is_safe(&filename)
                && let Ok(disk) = upload_disk(config)
            {
                let _ = disk.delete(&upload_key(config, &filename)).await;
            }

            context.push_effect(
                "dispatches",
                dispatch(
                    "upload:removed",
                    Value::Object(Map::from_iter([
                        ("name".to_owned(), Value::from(name.clone())),
                        ("tmpFilename".to_owned(), Value::from(filename.clone())),
                    ])),
                ),
            );

            let root = name.split('.').next().unwrap_or(&name);
            let cleared = fields
                .iter()
                .find(|field| field.name == root)
                .filter(|field| field.type_name.starts_with("Option<"))
                .map_or_else(|| Value::String(String::new()), |_| Value::Null);
            crate::render::apply_update(component, fields, None, &name, cleared)?;
        }
        _ => {}
    }

    Ok(None)
}

/// Whether a name the browser sent can name a file in the temporary directory.
#[must_use]
pub fn filename_is_safe(filename: &str) -> bool {
    !filename.is_empty()
        && !filename.contains("..")
        && !filename.contains('/')
        && !filename.contains('\\')
        && filename != "."
}

/// The most the temporary directory may hold, in bytes.
const DIRECTORY_LIMIT: u64 = 64 * 1024 * 1024;

/// How long a temporary file may sit unused before the next upload deletes it.
const UNUSED_LIFETIME_SECONDS: u64 = 60 * 60;

/// Bounds `directory` on `disk` when the configuration allows it.
async fn sweep_disk(disk: &Disk, directory: &str, max_bytes: u64, unused: std::time::Duration) -> bool {
    let _ = trim_disk(disk, directory, max_bytes, unused).await;
    true
}

/// Bounds a local directory when the configuration allows it, for the unit tests that pin
/// `cleanup = false`.
#[cfg(test)]
async fn sweep(config: &LivewireConfig, directory: &Path, max_bytes: u64, unused: std::time::Duration) -> bool {
    if !config.temporary_file_upload.cleanup {
        return false;
    }

    let _ = trim(directory, max_bytes, unused).await;
    true
}

/// Deletes what an abandoned upload left, then the oldest files until the directory fits `max_bytes`.
///
/// On a disk this reads the listing and each file's metadata; an S3 application normally lets the
/// bucket lifecycle expire these objects instead, which `livewire:configure-s3-upload-cleanup`
/// sets up.
pub async fn trim_disk(
    disk: &Disk,
    directory: &str,
    max_bytes: u64,
    unused: std::time::Duration,
) -> Result<u64, LivewireError> {
    struct Candidate {
        path: String,
        bytes: u64,
        modified: std::time::SystemTime,
    }

    let mut files: Vec<Candidate> = Vec::new();
    let mut total = 0u64;
    let mut removed = 0u64;
    let mut entries = disk.files(directory);

    while let Some(entry) = entries.next().await {
        let path = entry.map_err(|error| LivewireError::Storage {
            message: error.to_string(),
        })?;
        let Ok(bytes) = disk.size(&path).await else {
            continue;
        };
        let modified = disk
            .last_modified(&path)
            .await
            .ok()
            .flatten()
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let abandoned = modified.elapsed().is_ok_and(|age| age > unused);

        if abandoned {
            if disk.delete(&path).await.is_ok() {
                removed += 1;
            }

            continue;
        }

        total += bytes;
        files.push(Candidate { path, bytes, modified });
    }

    if total > max_bytes {
        files.sort_by_key(|file| file.modified);

        for file in files {
            if total <= max_bytes {
                break;
            }

            if disk.delete(&file.path).await.is_ok() {
                total = total.saturating_sub(file.bytes);
                removed += 1;
            }
        }
    }

    Ok(removed)
}

/// Deletes the temporary uploads older than `age` on the configured disk.
///
/// # Errors
///
/// Fails when the configured disk is unavailable or a listing fails.
pub async fn prune_disk(config: &LivewireConfig, age: std::time::Duration) -> Result<usize, LivewireError> {
    let disk = upload_disk(config)?;
    let directory = temporary_directory(config);
    let mut entries = disk.files(&directory);
    let mut deleted = 0;

    while let Some(entry) = entries.next().await {
        let path = entry.map_err(|error| LivewireError::Storage {
            message: error.to_string(),
        })?;
        let old_enough = disk
            .last_modified(&path)
            .await
            .ok()
            .flatten()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|elapsed| elapsed >= age);

        if old_enough && disk.delete(&path).await.is_ok() {
            deleted += 1;
        }
    }

    Ok(deleted)
}

/// Deletes what an abandoned upload left, then the oldest files until the directory fits `max_bytes`.
///
/// The upload endpoint is public, so it cannot rely on a scheduled cleanup alone: a burst of
/// uploads with no visitor would otherwise fill the disk between runs. Deletion is oldest first,
/// which keeps the newest files — the ones a browser is still working with — longest.
pub async fn trim(directory: &Path, max_bytes: u64, unused: std::time::Duration) -> std::io::Result<u64> {
    let mut entries = match tokio::fs::read_dir(directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };

    struct Candidate {
        path: std::path::PathBuf,
        bytes: u64,
        modified: std::time::SystemTime,
    }

    let mut files: Vec<Candidate> = Vec::new();
    let mut total = 0u64;
    let mut removed = 0u64;

    while let Some(entry) = entries.next_entry().await? {
        let Ok(metadata) = entry.metadata().await else {
            continue;
        };

        if !metadata.is_file() {
            continue;
        }

        let modified = metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let abandoned = modified.elapsed().is_ok_and(|age| age > unused);

        if abandoned {
            if tokio::fs::remove_file(entry.path()).await.is_ok() {
                removed += 1;
            }

            continue;
        }

        total += metadata.len();
        files.push(Candidate {
            path: entry.path(),
            bytes: metadata.len(),
            modified,
        });
    }

    if total > max_bytes {
        files.sort_by_key(|file| file.modified);

        for file in files {
            if total <= max_bytes {
                break;
            }

            if tokio::fs::remove_file(&file.path).await.is_ok() {
                total = total.saturating_sub(file.bytes);
                removed += 1;
            }
        }
    }

    Ok(removed)
}

/// Deletes the temporary uploads older than `age`, and reports how many it deleted.
///
/// A scheduled task runs this: an upload the browser never finished has no owner after its signed
/// URL expires, so the directory would otherwise keep it forever. A missing directory is not an
/// error; neither is a file that vanished while it was being read.
pub async fn prune(directory: &Path, age: std::time::Duration) -> std::io::Result<usize> {
    let mut entries = match tokio::fs::read_dir(directory).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };

    let mut deleted = 0;

    while let Some(entry) = entries.next_entry().await? {
        let Ok(metadata) = entry.metadata().await else {
            continue;
        };

        if !metadata.is_file() {
            continue;
        }

        let old_enough = metadata
            .modified()
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|elapsed| elapsed >= age);

        if old_enough && tokio::fs::remove_file(entry.path()).await.is_ok() {
            deleted += 1;
        }
    }

    Ok(deleted)
}

/// The file facts the rule checker reads.
#[derive(Debug, Clone, Copy)]
struct FileFacts<'a> {
    size: u64,
    extension: Option<&'a str>,
    content_type: Option<&'a str>,
    dimensions: Option<(u32, u32)>,
}

/// The first configured rule an uploaded file fails, using the form's own message shapes.
///
/// The interpreter covers the file rules the configuration can carry and the framework supports:
/// `required`, `file`, `image`, `mimes`, `mimetypes`, `max`, `min`, and `between` (file sizes in
/// kilobytes, as Laravel reads them). A rule it does not know is ignored rather than guessed.
#[must_use]
pub fn rule_error(rules: &[String], file: &UploadedFile) -> Option<String> {
    let dimensions = rules
        .iter()
        .any(|rule| rule.to_ascii_lowercase().starts_with("dimensions:"))
        .then(|| image_dimensions(file.path()))
        .flatten();

    rule_error_for(
        rules,
        FileFacts {
            size: file.size(),
            extension: file.extension(),
            content_type: file.content_type(),
            dimensions,
        },
    )
}

fn rule_error_for(rules: &[String], file: FileFacts<'_>) -> Option<String> {
    let kilobytes = |value: &str| value.parse::<u64>().ok().map(|value| value.saturating_mul(1024));

    for rule in rules {
        let (name, argument) = rule
            .split_once(':')
            .map_or((rule.as_str(), None), |(name, argument)| (name, Some(argument)));
        let name = name.trim().to_ascii_lowercase();

        match name.as_str() {
            "file" | "required" => {}
            "image" => {
                let is_image = file
                    .content_type
                    .is_some_and(|content_type| content_type.starts_with("image/"));
                if !is_image {
                    return Some("The file must be an image.".to_owned());
                }
            }
            "mimes" => {
                let Some(argument) = argument else { continue };
                let allowed: Vec<String> = argument
                    .split(',')
                    .map(|extension| extension.trim().to_ascii_lowercase())
                    .collect();
                let extension = file.extension.unwrap_or_default().to_ascii_lowercase();
                if !allowed.iter().any(|allowed| allowed == &extension) {
                    return Some(format!("The file must be a file of type: {}.", allowed.join(", ")));
                }
            }
            "mimetypes" => {
                let Some(argument) = argument else { continue };
                let allowed: Vec<String> = argument
                    .split(',')
                    .map(|mime| mime.trim().to_ascii_lowercase())
                    .collect();
                let content_type = file.content_type.unwrap_or_default().to_ascii_lowercase();
                let matches = allowed.iter().any(|allowed| {
                    allowed == &content_type
                        || allowed
                            .strip_suffix("/*")
                            .is_some_and(|prefix| content_type.starts_with(&format!("{prefix}/")))
                });
                if !matches {
                    return Some(format!("The file must be a file of type: {}.", allowed.join(", ")));
                }
            }
            "max" => {
                let size = argument.and_then(kilobytes);
                if let Some(size) = size
                    && file.size > size
                {
                    return Some(format!("The file may not be larger than {} kilobytes.", size / 1024));
                }
            }
            "size" => {
                let size = argument.and_then(kilobytes);
                if let Some(size) = size
                    && file.size != size
                {
                    return Some(format!("The file must be exactly {} kilobytes.", size / 1024));
                }
            }
            "min" => {
                let size = argument.and_then(kilobytes);
                if let Some(size) = size
                    && file.size < size
                {
                    return Some(format!("The file must be at least {} kilobytes.", size / 1024));
                }
            }
            "dimensions" => {
                let Some(argument) = argument else { continue };
                let Some((width, height)) = file.dimensions else {
                    return Some("The file must be an image.".to_owned());
                };

                for pair in argument.split(',') {
                    let Some((key, value)) = pair.split_once('=') else {
                        continue;
                    };
                    let Ok(value) = value.trim().parse::<u32>() else {
                        continue;
                    };
                    let fails = match key.trim() {
                        "width" => width != value,
                        "height" => height != value,
                        "min_width" => width < value,
                        "max_width" => width > value,
                        "min_height" => height < value,
                        "max_height" => height > value,
                        _ => false,
                    };
                    if fails {
                        return Some("The file dimensions do not match the required dimensions.".to_owned());
                    }
                }
            }
            "between" => {
                let Some((low, high)) = argument.and_then(|argument| argument.split_once(',')) else {
                    continue;
                };
                let (Some(low), Some(high)) = (kilobytes(low.trim()), kilobytes(high.trim())) else {
                    continue;
                };
                if file.size < low || file.size > high {
                    return Some(format!(
                        "The file must be between {} and {} kilobytes.",
                        low / 1024,
                        high / 1024
                    ));
                }
            }
            _ => {}
        }
    }

    None
}

/// Reads an image's pixel dimensions from its header, for the `dimensions` rule.
fn image_dimensions(path: &Path) -> Option<(u32, u32)> {
    let bytes = std::fs::read(path).ok()?;

    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() >= 24 {
        let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return Some((width, height));
    }

    if (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) && bytes.len() >= 10 {
        let width = u32::from(u16::from_le_bytes(bytes[6..8].try_into().ok()?));
        let height = u32::from(u16::from_le_bytes(bytes[8..10].try_into().ok()?));
        return Some((width, height));
    }

    if bytes.starts_with(b"BM") && bytes.len() >= 26 {
        let width = i32::from_le_bytes(bytes[18..22].try_into().ok()?);
        let height = i32::from_le_bytes(bytes[22..26].try_into().ok()?);
        if width > 0 && height > 0 {
            return Some((width as u32, height as u32));
        }
    }

    if bytes.starts_with(b"\xff\xd8") {
        let mut index = 2;
        while index + 9 < bytes.len() {
            if bytes[index] != 0xff {
                index += 1;
                continue;
            }
            let marker = bytes[index + 1];
            index += 2;
            if marker == 0xd8 || marker == 0xd9 || (0xd0..=0xd7).contains(&marker) {
                continue;
            }
            if index + 2 > bytes.len() {
                return None;
            }
            let length = usize::from(u16::from_be_bytes([bytes[index], bytes[index + 1]]));
            if matches!(
                marker,
                0xc0 | 0xc1 | 0xc2 | 0xc3 | 0xc5 | 0xc6 | 0xc7 | 0xc9 | 0xca | 0xcb | 0xcd | 0xce | 0xcf
            ) && index + 7 <= bytes.len()
            {
                let height = u32::from(u16::from_be_bytes([bytes[index + 3], bytes[index + 4]]));
                let width = u32::from(u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]));
                return Some((width, height));
            }
            index = index.saturating_add(length);
        }
    }

    None
}

/// The largest file the configured rules allow, in bytes, when they declare `max:<kilobytes>`.
///
/// The rules are the framework's rule strings; this endpoint reads the size rule out of them,
/// because the typed form's own rules are compile-time and these are configuration.
#[must_use]
pub fn max_bytes(rules: &[String]) -> Option<u64> {
    rules.iter().find_map(|rule| {
        let kilobytes: u64 = rule.strip_prefix("max:")?.trim().parse().ok()?;

        Some(kilobytes.saturating_mul(1024))
    })
}

/// The directory the temporary uploads live in, relative to the application's private disk.
#[must_use]
pub fn temporary_directory(config: &LivewireConfig) -> String {
    config
        .temporary_file_upload
        .directory
        .clone()
        .unwrap_or_else(|| "livewire-tmp".to_owned())
}

/// Where that directory is on this host, which is how a file is deleted and how a preview is read.
#[must_use]
pub fn temporary_path(config: &LivewireConfig) -> PathBuf {
    Path::new("storage/app/private").join(temporary_directory(config))
}

/// The query a preview URL carries.
#[derive(Debug, Deserialize)]
struct PreviewQuery {
    expires: Option<u64>,
    signature: Option<String>,
}

/// The preview endpoint: serves a temporary file whose kind may be previewed.
pub async fn preview(
    registry: laravel::container::Inject<Arc<crate::registry::ComponentRegistry>>,
    laravel::routing::Params(filename): laravel::routing::Params<String>,
    request: Request,
) -> Response {
    let Ok(query) = serde_urlencoded::from_str::<PreviewQuery>(request.uri().query().unwrap_or_default()) else {
        return empty(StatusCode::UNAUTHORIZED);
    };
    let (Some(expires), Some(signature)) = (query.expires, query.signature) else {
        return empty(StatusCode::UNAUTHORIZED);
    };
    if !signature_is_valid(&filename, expires, &signature) {
        return empty(StatusCode::UNAUTHORIZED);
    }

    if !filename_is_safe(&filename) {
        return empty(StatusCode::FORBIDDEN);
    }

    let config = registry.config();
    let extension = Path::new(&filename)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    if !config
        .temporary_file_upload
        .preview_mimes
        .iter()
        .any(|mime| mime.eq_ignore_ascii_case(&extension))
    {
        return empty(StatusCode::FORBIDDEN);
    }

    let Ok(disk) = upload_disk(config) else {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let path = upload_key(config, &filename);

    if uses_s3(config) {
        return match disk
            .temporary_url(&path, std::time::Duration::from_secs(24 * 60 * 60))
            .await
        {
            Ok(url) => {
                let mut response = Response::new("").with_status(StatusCode::FOUND);
                if let Ok(value) = url.parse() {
                    response.headers_mut().insert("location", value);
                }
                response
            }
            Err(_) => empty(StatusCode::NOT_FOUND),
        };
    }

    let limit = max_bytes(&config.temporary_file_upload.rules).unwrap_or(u64::MAX);
    let Ok(bytes) = disk.get_with_limit(&path, limit).await else {
        return empty(StatusCode::NOT_FOUND);
    };

    let mut response = Response::new(bytes);
    if let Ok(value) = content_type(&extension).parse() {
        response.headers_mut().insert("content-type", value);
    }

    // A temporary file is a visitor's bytes: never let the browser guess its type, never let it
    // run anything (an SVG may carry script), and name it so a download keeps the name.
    if let Ok(value) = "nosniff".parse() {
        response.headers_mut().insert("x-content-type-options", value);
    }
    if let Ok(value) = "default-src 'none'; sandbox".parse() {
        response.headers_mut().insert("content-security-policy", value);
    }
    if let Ok(value) = format!("inline; filename=\"{}\"", header_filename(&filename)).parse() {
        response.headers_mut().insert("content-disposition", value);
    }

    response
}

/// A name safe to put in a response header: letters, digits, dot, dash, underscore.
fn header_filename(filename: &str) -> String {
    filename
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

/// The content type a previewed extension is served with.
fn content_type(extension: &str) -> &'static str {
    match extension {
        "png" => "image/png",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "wav" => "audio/wav",
        "mp3" | "mpga" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// The upload endpoint: stores the files a signed URL was made for.
pub async fn store(
    registry: laravel::container::Inject<Arc<crate::registry::ComponentRegistry>>,
    request: Request,
) -> Response {
    store_with(&request, registry.config()).await
}

/// Stores the files for `config`, which the route and the tests both use.
pub async fn store_with(request: &Request, config: &LivewireConfig) -> Response {
    let query: UploadQuery = match serde_urlencoded::from_str(request.uri().query().unwrap_or_default()) {
        Ok(query) => query,
        Err(_) => return empty(StatusCode::UNAUTHORIZED),
    };

    let (Some(expires), Some(signature)) = (query.expires, query.signature) else {
        return empty(StatusCode::UNAUTHORIZED);
    };

    // The URL names the component it was made for, and the client posts to that URL as it is.
    let Some(component) = query.component else {
        return empty(StatusCode::UNAUTHORIZED);
    };

    if !signature_is_valid(&component, expires, &signature) {
        return empty(StatusCode::UNAUTHORIZED);
    }

    let form: UploadForm = match request.validate().await {
        Ok(form) => form,
        Err(error) => {
            return LivewireError::MalformedPayload(error.to_string()).into_response(false);
        }
    };

    let directory = temporary_directory(config);
    let Ok(disk) = upload_disk(config) else {
        return LivewireError::Storage {
            message: "the configured upload disk is unavailable".to_owned(),
        }
        .into_response(false);
    };

    if let Some((index, message)) =
        form.files.iter().enumerate().find_map(|(index, file)| {
            rule_error(&config.temporary_file_upload.rules, file).map(|message| (index, message))
        })
    {
        // The browser passes this body to `_uploadErrored`, which replaces `files.N` with the field
        // name and records the message, so the same shape Laravel's validator returns is required.
        let body = Value::Object(Map::from_iter([
            ("message".to_owned(), Value::from(message.clone())),
            (
                "errors".to_owned(),
                Value::Object(Map::from_iter([(
                    format!("files.{index}"),
                    Value::Array(vec![Value::from(message)]),
                )])),
            ),
        ]));
        let mut response = Response::new(body.to_string()).with_status(StatusCode::UNPROCESSABLE_ENTITY);
        if let Ok(value) = "application/json".parse() {
            response.headers_mut().insert("content-type", value);
        }

        return response;
    }

    let mut paths = Vec::with_capacity(form.files.len());
    for file in &form.files {
        let name = temporary_name(file.client_name());
        if let Err(error) = disk.put_file_as(&directory, file, &name).await {
            return LivewireError::Storage {
                message: error.to_string(),
            }
            .into_response(false);
        }

        let Ok(signed) = sign_path(&name) else {
            return LivewireError::Database {
                message: "the application key is unavailable".to_owned(),
            }
            .into_response(false);
        };
        paths.push(Value::from(signed));
    }

    // The endpoint is public: each write also bounds the directory, deleting what an abandoned
    // upload left behind and the oldest files once the cap is reached. `cleanup = false` leaves
    // that to the application's schedule.
    if !uses_s3(config) {
        sweep_disk(
            &disk,
            &directory,
            DIRECTORY_LIMIT,
            std::time::Duration::from_secs(UNUSED_LIFETIME_SECONDS),
        )
        .await;
    }

    let body = Value::Object(Map::from_iter([("paths".to_owned(), Value::Array(paths))]));
    let mut response = Response::new(body.to_string());
    if let Ok(value) = "application/json".parse() {
        response.headers_mut().insert("content-type", value);
    }

    response
}

/// The query an upload URL carries.
#[derive(Debug, Deserialize)]
struct UploadQuery {
    component: Option<String>,
    expires: Option<u64>,
    signature: Option<String>,
}

/// An empty response with `status`, which the endpoint answers with when a guard fails.
fn empty(status: StatusCode) -> Response {
    Response::new("").with_status(status)
}

/// Whether a call is one of the upload calls, which the dispatcher handles before any action.
#[must_use]
pub fn is_upload_call(method: &str) -> bool {
    matches!(
        method,
        "_startUpload" | "_finishUpload" | "_uploadErrored" | "_removeUpload"
    )
}

#[cfg(test)]
mod tests {
    use super::{filename_is_safe, max_bytes, temporary_name};

    #[test]
    fn the_s3_payload_drops_the_host_and_carries_the_signed_headers() {
        use laravel::axum::http::{HeaderMap, HeaderValue};
        use serde_json::json;

        let mut headers = HeaderMap::new();
        headers.insert("host", HeaderValue::from_static("bucket.example"));
        headers.insert("x-amz-content-sha256", HeaderValue::from_static("abc"));
        headers.insert("x-amz-date", HeaderValue::from_static("20261207T000000Z"));

        let payload = super::s3_payload(
            "token:photo.png".to_owned(),
            "https://bucket.example/livewire-tmp/photo.png?X-Amz-Signature=x".to_owned(),
            &headers,
            "image/png",
        );

        assert_eq!(payload["path"], json!("token:photo.png"));
        assert_eq!(
            payload["url"],
            json!("https://bucket.example/livewire-tmp/photo.png?X-Amz-Signature=x")
        );
        assert!(
            payload["headers"].get("host").is_none(),
            "the browser owns the host header"
        );
        assert_eq!(payload["headers"]["x-amz-content-sha256"], json!("abc"));
        assert_eq!(payload["headers"]["x-amz-date"], json!("20261207T000000Z"));
        assert_eq!(payload["headers"]["Content-Type"], json!("image/png"));
    }

    #[test]
    fn the_s3_payload_defaults_a_missing_content_type() {
        use laravel::axum::http::HeaderMap;
        use serde_json::json;

        let payload = super::s3_payload(
            "token:file.bin".to_owned(),
            "https://bucket.example/file.bin".to_owned(),
            &HeaderMap::new(),
            "",
        );

        assert_eq!(payload["headers"]["Content-Type"], json!("application/octet-stream"));
    }

    #[test]
    fn the_file_rules_are_interpreted() {
        use super::{FileFacts, rule_error_for};

        let png = FileFacts {
            size: 2_048,
            extension: Some("png"),
            content_type: Some("image/png"),
            dimensions: Some((1, 1)),
        };
        let pdf = FileFacts {
            size: 2_048,
            extension: Some("pdf"),
            content_type: Some("application/pdf"),
            dimensions: None,
        };

        assert_eq!(rule_error_for(&["required".to_owned(), "file".to_owned()], png), None);
        assert_eq!(
            rule_error_for(&["mimes:jpg,png".to_owned()], png),
            None,
            "an allowed extension passes"
        );
        assert_eq!(
            rule_error_for(&["mimes:jpg".to_owned()], png).as_deref(),
            Some("The file must be a file of type: jpg.")
        );
        assert_eq!(rule_error_for(&["mimetypes:image/png".to_owned()], png), None);
        assert_eq!(
            rule_error_for(&["mimetypes:image/*".to_owned()], png),
            None,
            "a wildcard type matches"
        );
        assert_eq!(
            rule_error_for(&["image".to_owned()], pdf).as_deref(),
            Some("The file must be an image.")
        );
        assert_eq!(
            rule_error_for(&["max:1".to_owned()], png).as_deref(),
            Some("The file may not be larger than 1 kilobytes.")
        );
        assert_eq!(
            rule_error_for(&["size:2".to_owned()], png),
            None,
            "the exact size passes"
        );
        assert_eq!(
            rule_error_for(&["size:3".to_owned()], png).as_deref(),
            Some("The file must be exactly 3 kilobytes.")
        );
        assert_eq!(
            rule_error_for(&["min:3".to_owned()], png).as_deref(),
            Some("The file must be at least 3 kilobytes.")
        );
        assert_eq!(
            rule_error_for(&["between:3,8".to_owned()], png).as_deref(),
            Some("The file must be between 3 and 8 kilobytes.")
        );
        assert_eq!(
            rule_error_for(&["dimensions:min_width=10".to_owned()], png).as_deref(),
            Some("The file dimensions do not match the required dimensions.")
        );
        assert_eq!(
            rule_error_for(&["dimensions:max_width=1,max_height=1".to_owned()], png),
            None
        );
        assert_eq!(
            rule_error_for(&["dimensions:min_width=10".to_owned()], pdf).as_deref(),
            Some("The file must be an image.")
        );
    }

    #[test]
    fn image_dimensions_are_read_from_png_bytes() {
        use super::image_dimensions;
        use std::io::Write as _;

        let mut png = vec![
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R',
        ];
        png.extend_from_slice(&3u32.to_be_bytes());
        png.extend_from_slice(&7u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);

        let path = std::env::temp_dir().join(format!("livewire-dimensions-{}.png", std::process::id()));
        std::fs::File::create(&path)
            .expect("a temporary file")
            .write_all(&png)
            .expect("the png");
        assert_eq!(image_dimensions(&path), Some((3, 7)));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_size_rule_is_read_from_the_configured_rules() {
        let rules = ["required".to_owned(), "file".to_owned(), "max:12288".to_owned()];

        assert_eq!(max_bytes(&rules), Some(12_288 * 1024));
        assert_eq!(max_bytes(&[]), None, "no rule means no limit");
        assert_eq!(
            max_bytes(&["max:oops".to_owned()]),
            None,
            "an unreadable rule does not guess"
        );
    }

    #[tokio::test]
    async fn trim_keeps_the_newest_files_and_deletes_the_rest() {
        let directory = std::env::temp_dir().join(format!("livewire-trim-{}", laravel::str::random(8)));
        tokio::fs::create_dir_all(&directory).await.expect("a directory");

        for name in ["a", "b", "c"] {
            tokio::fs::write(directory.join(name), [0u8; 10]).await.expect("a file");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }

        // Ten bytes each, a cap of twenty-five: the oldest goes.
        assert_eq!(
            super::trim(&directory, 25, std::time::Duration::from_secs(3_600))
                .await
                .expect("a trim"),
            1
        );
        assert!(!directory.join("a").exists(), "the oldest file went");
        assert!(
            directory.join("b").exists() && directory.join("c").exists(),
            "the newest stay"
        );

        // Nothing is recent enough when the lifetime is zero.
        assert_eq!(
            super::trim(&directory, 1_024, std::time::Duration::ZERO)
                .await
                .expect("a trim"),
            2
        );
        assert!(
            tokio::fs::read_dir(&directory)
                .await
                .expect("entries")
                .next_entry()
                .await
                .expect("an entry")
                .is_none()
        );

        tokio::fs::remove_dir(&directory).await.expect("cleanup");
    }

    #[test]
    fn a_temporary_name_cannot_leave_its_directory() {
        let name = temporary_name("../../etc/passwd");

        assert!(filename_is_safe(&name), "{name}");
        assert!(!name.contains('/'), "{name}");
        assert!(!name.contains(".."), "{name}");
        assert_eq!(name.len(), 20, "a name without an extension keeps none: {name}");

        let photo = temporary_name("holiday.jpg");
        assert!(photo.ends_with(".jpg"), "{photo}");
        assert_eq!(photo.len(), 24, "twenty random characters and the extension: {photo}");
    }

    #[test]
    fn a_name_the_browser_sends_is_checked() {
        assert!(filename_is_safe("abc.txt"));
        assert!(!filename_is_safe(""));
        assert!(!filename_is_safe(".."));
        assert!(!filename_is_safe("../x"));
        assert!(!filename_is_safe("a/b"));
        assert!(!filename_is_safe("a\\b"));
    }

    #[test]
    fn a_disk_named_s3_is_detected_without_an_application() {
        let mut config = crate::config::LivewireConfig::default();
        config.temporary_file_upload.disk = Some("s3".to_owned());

        assert!(super::uses_s3(&config));
    }
}

#[cfg(test)]
mod prune_tests {
    use std::time::Duration;

    use super::prune;

    async fn count_entries(directory: &std::path::Path) -> usize {
        let mut entries = tokio::fs::read_dir(directory).await.expect("the directory");
        let mut count = 0;

        while entries.next_entry().await.expect("an entry").is_some() {
            count += 1;
        }

        count
    }

    #[tokio::test]
    async fn prune_deletes_what_is_old_enough_and_keeps_the_rest() {
        let directory = std::env::temp_dir().join(format!("livewire-prune-{}", laravel::str::random(8)));
        tokio::fs::create_dir_all(&directory)
            .await
            .expect("a directory to prune");
        tokio::fs::write(directory.join("one.txt"), b"one")
            .await
            .expect("a file");
        tokio::fs::write(directory.join("two.txt"), b"two")
            .await
            .expect("another file");

        assert_eq!(
            prune(&directory, Duration::from_secs(3_600)).await.expect("a prune"),
            0,
            "fresh files stay"
        );
        assert_eq!(count_entries(&directory).await, 2);

        assert_eq!(
            prune(&directory, Duration::ZERO).await.expect("a prune"),
            2,
            "and old enough means old enough"
        );
        assert_eq!(count_entries(&directory).await, 0);

        tokio::fs::remove_dir(&directory).await.expect("cleanup");

        assert_eq!(
            prune(&directory, Duration::ZERO)
                .await
                .expect("a missing directory is not an error"),
            0
        );
    }
}

#[cfg(test)]
mod sweep_tests {
    use super::{LivewireConfig, sweep};
    use std::path::Path;
    use std::time::Duration;

    #[tokio::test]
    async fn cleanup_false_leaves_the_directory_alone() {
        let directory = std::env::temp_dir().join(format!("livewire-sweep-off-{}", laravel::str::random(8)));
        tokio::fs::create_dir_all(&directory).await.expect("a directory");
        tokio::fs::write(directory.join("a.txt"), vec![b'x'; 700])
            .await
            .expect("a file");
        tokio::fs::write(directory.join("b.txt"), vec![b'x'; 700])
            .await
            .expect("a file");

        let mut config = LivewireConfig::default();
        config.temporary_file_upload.cleanup = false;

        assert!(!sweep(&config, Path::new(&directory), 1_024, Duration::from_secs(3_600)).await);
        let mut entries = tokio::fs::read_dir(&directory).await.expect("readable");
        let mut count = 0;
        while entries.next_entry().await.expect("an entry").is_some() {
            count += 1;
        }
        assert_eq!(count, 2, "nothing is trimmed when cleanup is off");

        let _ = tokio::fs::remove_dir_all(&directory).await;
    }

    #[tokio::test]
    async fn cleanup_true_bounds_the_directory() {
        let directory = std::env::temp_dir().join(format!("livewire-sweep-on-{}", laravel::str::random(8)));
        tokio::fs::create_dir_all(&directory).await.expect("a directory");
        tokio::fs::write(directory.join("a.txt"), vec![b'x'; 700])
            .await
            .expect("a file");
        tokio::fs::write(directory.join("b.txt"), vec![b'x'; 700])
            .await
            .expect("a file");

        let config = LivewireConfig::default();
        assert!(config.temporary_file_upload.cleanup, "cleanup defaults on");
        assert!(sweep(&config, Path::new(&directory), 1_024, Duration::from_secs(3_600)).await);

        let mut entries = tokio::fs::read_dir(&directory).await.expect("readable");
        let mut count = 0;
        while entries.next_entry().await.expect("an entry").is_some() {
            count += 1;
        }
        assert_eq!(count, 1, "the cap deleted the oldest file");

        let _ = tokio::fs::remove_dir_all(&directory).await;
    }
}
