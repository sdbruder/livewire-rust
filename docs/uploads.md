# File uploads

The browser uploads to a signed URL — the application's endpoint, or the bucket directly on S3 — and the component's field holds only the temporary name.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.upload")]
pub struct Upload {
    pub photo: String,
}
```

Live example[open ↗](https://live.livewirerust.com/examples/upload)

Choose a file and pick one once; the bytes go to the signed temporary URL, and the field carries only the reference.

The client is upstream's, unchanged, so its handshake is the contract: ask the component for a URL, POST the file to that URL, then name the temporary file back to the component. This port implements all three steps on the local disk.

## The component's field

A file property is a string. Nothing is uploaded while the page renders; the field is empty until the browser finishes an upload and names the file.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.upload")]
pub struct Upload {
    pub photo: String,
}
```

A multiple upload holds `Vec<String>` instead. Each entry is the bare temporary file name, after `_finishUpload` verified its signed reference. It crosses the wire as an ordinary string, so no synthesizer is involved.

## The two endpoints

Both sit under the application's endpoint prefix, the same hashed prefix as the update route.

| Method | Path | Does |
| --- | --- | --- |
| POST | `/livewire-{8 hex}/upload-file` | Stores the files a signed URL was made for |
| GET | `/livewire-{8 hex}/preview-file/{filename}` | Serves a temporary file whose extension may be previewed; on S3 it redirects to the bucket's temporary URL |

## The upload handshake

1. The input fires `change`; the client calls `_startUpload(name, fileInfos, multiple)`.
2. The server answers with a `dispatches` effect named `upload:generatedSignedUrl` and parameters `{name, url}`.
3. The client POSTs a `FormData` whose repeated field is `files[]`, with `Accept: application/json` and the CSRF header.
4. The endpoint answers `{"paths":["<token>:<name>", ...]}`; the token signs the name.
5. The client calls `_finishUpload(name, tmpFilenames, multiple, append)`, which writes the field.

A signed URL names the component it was made for, expires with the configured upload window, and carries a lower-case hex SHA-256 over the application key, the component ID, and the expiry, joined by `|`:

```
/livewire-1a2b3c4d/upload-file?component=kOa7wQ2cJv9tLbX1mR4d&expires=1796400000&signature=9f2c...c41
```

Nothing is stored by `_startUpload`. The signature covers the component and the expiry, not the file, because the file is not known when the URL is made.

## The four upload calls

| Call | Parameters | Effect |
| --- | --- | --- |
| `_startUpload` | `name` | `upload:generatedSignedUrl` `{name, url}` |
| `_finishUpload` | `name`, `tmpFilenames`, `multiple`, `append` | `upload:finished` `{name, tmpFilenames}` |
| `_uploadErrored` | `name`, `errors` | `upload:errored` `{name}`; the first message reaches `memo.errors` |
| `_removeUpload` | `name`, `tmpFilename` | `upload:removed` `{name, tmpFilename}` |

These four are the runtime's own. They never reach a component method of the same name, and an upload call never skips the render: the response carries the new field and the markup that shows it.

`_finishUpload` verifies the signed references it was given — a forged one is `403` — then writes the field with the bare names, and the response renders. A field name may be a dotted path, so a file field inside a `#[livewire(form)]` object works. With `multiple`, the names replace the field or append to an existing array when `append` is true (the default). A single upload replaces a scalar field, or appends to an existing array. `_removeUpload` deletes the file only when the name it was given is safe — non-empty, with no `..`, `/`, or `\` — removes matching entries from an array field or clears a scalar field, and dispatches `upload:removed`.

## Temporary storage

The file is written to the configured directory of the application's default local disk, which is `storage/app/private`:

```
storage/app/private/livewire-tmp/7kQ2xN4pR8sT1vW6yZ3b.jpg
```

The name is twenty random alphanumeric characters. An extension is appended only when the browser's file name has one of one to eight ASCII alphanumeric characters; else the stored file has none. The browser's name is never used as a path, so a `../` in a file name cannot leave the directory.

## What keeps it safe

The endpoint is public, so the crate treats every byte as a stranger's:

- the URL is signed for one component and expires; a bad signature answers `401`
  before a file is read, and the server generates the temporary name, so a browser cannot choose
  a path;
- the size rule is read before the body is stored, and the route carries the configured
  throttle;
- every successful upload also bounds the directory: files older than an hour go, then the
  oldest until it fits 64 MiB, so an abandoned upload cannot fill the disk between scheduled
  cleanups;
- a preview serves only the configured extensions, with `nosniff`, a
  `default-src 'none'; sandbox` policy, and a sanitized
  `Content-Disposition`, so an uploaded SVG cannot run script and the browser cannot
  guess a type;
- `_removeUpload` deletes the file at once and updates the field.

## Preview

`preview-file/{filename}` is a signed URL: it carries `expires` and a signature over the name, and a missing or invalid pair is `401`. A valid URL serves the stored bytes with the content type matching the extension. The extension must be one the configuration lists in `preview_mimes`; a name that is unsafe or an extension that is not listed is `403`, and a file that is not there is `404`. In a template, `{{ livewire_preview_url(photo) }}` builds the URL; in Rust, call `livewire::uploads::preview_url(name)`.

The content types are a fixed table: `png`, `gif`, `bmp`, `svg`, `jpg`/`jpeg`, `webp`, `wav`, `mp3`/`mpga`, `m4a`, `mp4`, `mov`, `avi`, `wmv`, and `pdf`. `wma` is on the allowlist but has no entry in that table, so it is served as `application/octet-stream`.

## Status codes

| Status | When |
| --- | --- |
| `401` | The URL's query does not parse, has no `component`, `expires`, or `signature`, or the signature is wrong or expired |
| `401` | The preview URL has no `expires` or `signature`, or they do not hold |
| `403` | The preview name is unsafe, or its extension is not in `preview_mimes` |
| `404` | The preview file is missing, or the multipart body has no usable `files[]` part |
| `422` | A file is larger than the configured `max` rule |

The `422` body is JSON with a message the browser can show, and the limit in kilobytes:

```
{"message":"The file may not be larger than 12288 kilobytes.","errors":{"files.0":["The file may not be larger than 12288 kilobytes."]}}
```

Uploads are not guarded by the `payload` limits, which belong to the update endpoint. The size limit here is the configuration's rule, and the check runs before any file is written.

## Configuration

Everything lives in the `temporary_file_upload` section, whose defaults mirror upstream's.

| Key | Default | Read by this port |
| --- | --- | --- |
| `disk` | the default disk | Read: any disk in the application's `filesystems` section; S3 needs the crate's `s3` feature |
| `rules` | `required`, `file`, `max:12288` | `required`, `file`, `image`, `mimes`, `mimetypes`, `max`, `min`, `between`, `size`, and `dimensions` are enforced before the file is written; sizes are kilobytes, as Laravel reads them. A rule outside this list is recorded but not interpreted |
| `directory` | `livewire-tmp` | Yes, under `storage/app/private` |
| `middleware.max_attempts` | `60` | Through `config.upload_throttle()`, which the upload route applies |
| `middleware.decay_seconds` | `60` | Same |
| `preview_mimes` | 16 extensions | Yes, for the preview endpoint |
| `max_upload_time` | `5` minutes | Yes, as the signed URL's lifetime |
| `cleanup` | `true` | Read: `false` skips the byte trim on each upload, leaving deletion to your schedule |

To read the size rule yourself, `livewire::uploads::max_bytes(&config.temporary_file_upload.rules)` returns the limit in bytes, or `None` when no readable `max:` rule exists. The other file rules are checked by the upload endpoint, whose first failing rule is the `422` message. `dimensions` reads the width and height from PNG, GIF, JPEG, and BMP headers and supports `width`, `height`, `min_width`, `max_width`, `min_height`, and `max_height`; `size` requires an exact size in kilobytes.

## Cleanup

An upload nobody finished stays in the directory after its URL expires, so it must be deleted. `livewire::uploads::prune` takes the directory and a maximum age, deletes the regular files at least that old, and returns how many it deleted. A missing directory deletes nothing and is not an error.

```
Application::configure().with_schedule(|schedule, _| {
    schedule
        .call(|| async {
            let _ = livewire::uploads::prune(
                std::path::Path::new("storage/app/private/livewire-tmp"),
                std::time::Duration::from_secs(24 * 60 * 60),
            )
            .await;
        })
        .name("livewire:prune-uploads")
        .daily();
});
```

The command upstream uses for S3 exists for parity, and answers about the disk it finds:

```
cargo run -- livewire:configure-s3-upload-cleanup
```

On a disk that is not S3-backed, it prints upstream's own error, `Configuration ['livewire.temporary_file_upload.disk'] is not set to a disk with an S3 driver.`, and exits zero. On an S3 disk it reads the bucket lifecycle, adds a one-day expiry rule for `livewire-tmp/` when one is missing, and leaves every other rule alone. Running it twice reports the existing rule instead of writing again. Build the crate with its `s3` feature; a build without it reports that S3 support is absent.

On an S3 disk the browser uploads directly. `_startUpload` answers with `upload:generatedSignedUrlForS3`: a presigned PUT URL from the framework's `Disk::temporary_upload_url`, the signed temporary path, and the headers the signature covers. The browser PUTs the file to the bucket, then calls `_finishUpload` with the signed path, so the bytes never cross the application. The bucket must allow the application's origin (CORS) for that PUT and for the preview GET. A `multiple` input is refused with upstream's message, `S3 temporary file upload driver only supports single file uploads. Remove the [multiple] HTML attribute from your input tag.` The upload endpoint's rule check does not run for a direct upload, because the server never sees the file; the component's own validation still runs against the field.

On S3, previews redirect to a 24-hour temporary bucket URL. The scheduled cleanup above can call `livewire::uploads::prune_disk(config, age)` instead of the path-based `prune`; an S3 application normally lets the lifecycle rule do that work.
