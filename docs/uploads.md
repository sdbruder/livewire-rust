# Temporary uploads, and streamed responses

**Status.** The upload path is implemented: the signed URL, temporary storage on any configured disk,
the four client calls, the configured size limit, the preview route, byte and age pruning, and the
demo with its browser test. An S3 disk presigns a direct PUT, redirects previews to a bucket
temporary URL, and gets a lifecycle rule from the cleanup command. The direct PUT is single-file
only, as upstream refuses `multiple` on S3; the bucket must allow the application's origin (CORS)
for the PUT and the preview GET; the upload endpoint's rule check does not run because the server
never sees the bytes. Streaming is implemented as described below. The configured file
rules are enforced before a byte is written on the local path: `required`, `file`, `image`, `mimes`,
`mimetypes`, `max`, `min`, and `between`; a rule the port does not know is still ignored rather than
guessed.

Uploads put a file on the server through a signed URL; streaming sends a component's response as it
renders. This document pins the client contract and the server pieces for both.

## What the client does (read from `js/features/supportFileUploads.js`)

A `<input type=file wire:model="photo">` listens for `change` and hands the files to an
`UploadManager`, which:

1. calls `_startUpload(name, fileInfos, multiple)` and waits;
2. listens for the component event **`upload:generatedSignedUrl`** `{name, url}` — the server must
   `dispatch` it in the response to `_startUpload` — then `POST`s a `FormData` whose repeated field
   is `files[]`, with `Accept: application/json` and `X-CSRF-TOKEN`;
3. reads `{paths: [...]}` from that POST and calls
   `_finishUpload(name, tmpFilenames, multiple, append)`;
4. listens for `upload:finished` `{name, tmpFilenames}`, `upload:errored` `{name}`, and
   `upload:removed` `{name, tmpFilename}`;
5. on a `422`, calls `_uploadErrored(name, errors, multiple)` and the errors ride
   `memo.errors`, which `$errors` already reads here.

`_removeUpload(name, tmpFilename)` deletes a temporary file and answers with `upload:removed`.

Nothing about this handshake is optional: without the dispatched event the browser never posts, and
without `_finishUpload` the property never holds the file.

## What the framework already offers

| Need | API |
| --- | --- |
| Read the multipart body | `InputValue::File(UploadedFile)` in a request's inputs, or a typed body with `Vec<UploadedFile>` |
| Store the file | `UploadedFile::{store, store_as}`, `size()`, `client_name()`, `extension()`, `content_type()` |
| Write bytes | `Disk::put(path, contents)` |
| Validate | `Rules` with the `file` rule and `max:…`, which the component's own validation already uses |

## Server pieces, in order

1. **`_startUpload`** (a magic action, like `$set`): build
   `/livewire-<hash>/upload-file?expires=<unix>&signature=<hex>` where the signature is an
   HMAC-SHA256 of `"<component id>|<expires>"` under the application key, and dispatch
   `upload:generatedSignedUrl` `{name, url}`. On an S3 disk it instead presigns
   `temporary_upload_url` for `livewire-tmp/<name>` and dispatches `upload:generatedSignedUrlForS3`
   `{name, payload}` with the signed path, the URL, and the headers; `multiple` is refused with
   upstream's message. Nothing is stored yet.
2. **`POST upload-file`**: verify the signature and the expiry first — an invalid one is `401`,
   as upstream answers it — then read `files[]`, refuse a file larger than the configured
   `max:<kilobytes>` (`422`, naming the limit in both `message` and `errors.files.N`, the shape the
   browser passes back to `_uploadErrored`), store each file in
   `temporary_file_upload.directory` on the configured `filesystems` disk under a random name, and
   answer `{paths: ["<token>:<name>", …]}`. The token is the first eight hex characters of an
   HMAC-SHA256 over the name under the application key, as upstream signs a temporary path. This is
   the local path: on an S3 disk the browser PUTs to the bucket instead, and this endpoint never
   sees the bytes.
3. **`_finishUpload(name, tmpFilenames, multiple, append)`**: verify every signed reference and
   answer `403` when one does not hold, then write the field with the bare file names. A single
   file replaces; `multiple` with `append` extends; the stored value is the names, which need no
   synthesizer because a string is JSON. Then dispatch `upload:finished` `{name, tmpFilenames}`.
4. **`_removeUpload(name, tmpFilename)`**: delete the file when it is inside the temporary
   directory, and dispatch `upload:removed`.
5. **`_uploadErrored(name, errors, multiple)`**: read the browser's `422` errors, record the first
   message for the field in `memo.errors`, and dispatch `upload:errored`. With no errors JSON, the
   message is `The <name> failed to upload.`
6. **`GET preview-file/{name}`**: a preview URL is signed with `expires` and `signature`; a missing
   or invalid signature is `401`. The file is served only when its extension is in
   `preview_mimes`, with its content type; an unsafe name or another extension is `403`. On an S3
   disk it redirects to the bucket's 24-hour temporary URL instead of proxying the bytes. The
   template helper is `{{ livewire_preview_url(photo) }}`; Rust code can call
   `livewire::uploads::preview_url(name)`.
7. **Cleanup**: `livewire::uploads::prune` deletes local temporary files older than
   `temporary_file_upload.max_upload_time` (5 minutes by default); `prune_disk` does the same on any
   configured disk. `livewire:configure-s3-upload-cleanup` adds a one-day lifecycle rule for
   `livewire-tmp/` on an S3 disk and keeps the bucket's existing rules; on another disk it prints
   upstream's not-an-S3-disk error. The command needs the crate's `s3` feature.

## Decisions

- **The signature covers the component and the expiry, not the file.** The file is not known when
  the URL is made, and the endpoint re-checks the CSRF token the client sends.
- **The temporary name is generated by the server**, never taken from `client_name`, so a
  `../` in a filename cannot escape the directory. `client_name` is kept only for display.
- **No upload synthesizer.** The value is a string in the property; a
  synthesizer becomes worthwhile only when the property must hydrate into a typed handle.
- **No direct presigned S3 upload.** Upstream dispatches `upload:generatedSignedUrlForS3` and the
  browser PUTs to the bucket, refusing multiple files. This port instead posts the multipart form to
  Livewire and writes server-side, so `upload:generatedSignedUrlForS3` is unused. That is a parity
  gap, not an upstream behavior.

## Streaming, separately

A component may answer as `text/event-stream`. The client (`js/features/supportStreaming.js` and the
request layer) reads concatenated JSON frames, each `{"stream":true,"body":{…},"endStream":false}`,
and the last one is the ordinary `{components, assets}` payload. The headers are
`Content-Type: text/event-stream`, `Cache-Control: no-cache`, `X-Accel-Buffering: no`,
`X-Livewire-Stream: true`.

Server shape here: `handlers::update` decides before it writes a header. A stream renders the
component once per frame — for a component with `#[livewire(stream)]`-style chunks, or a run of
actions — and finally sends the same payload a normal request would. Nothing about the snapshot
changes between frames; the stream is a transport choice, not a new protocol.

`ComponentContext::stream(name, content)` collects frames while an action runs; `stream_element`
and `stream_ref` write element and ref targets, and `stream_replace` sets replace mode. The handler
sends the frames and the ordinary payload as a chunked body with the four headers above, including
`X-Accel-Buffering: no`. The action still collects its frames before the response begins, but the
transport no longer buffers them into one write.

**One consequence worth knowing:** the final payload's markup replaces the component, so content a
frame appended to a `wire:stream` element is gone unless the component's own render includes it. The
demo accumulates the lines in a field for that reason; upstream behaves the same way.

## Tests

| Test | Proves |
| --- | --- |
| HTTP: unsigned or expired URL | `401`, and the temporary directory is untouched |
| HTTP: a file past `max` | `422` with a message the client can show |
| HTTP: a valid file | `{paths}` are signed, their names exist on disk, and none contains `..` |
| HTTP: `_finishUpload` | a signed reference writes the bare temporary name; a forged one is `403` |
| HTTP: preview | a missing signature is `401`; a valid one serves an allowed extension and refuses another with `403` |
| HTTP: `_uploadErrored` | the `422` message reaches `memo.errors` for the field |
| browser: `setInputFiles` on the demo | the name renders, `$errors` is empty, no console error |
| browser: over-size file | the error appears and no file is stored |
| stream: raw body | the four headers, ordered frames, and a final parseable payload |

## What keeps it safe

The upload endpoint is public, so the crate treats every byte as a stranger's:

- the URL is signed for one component and expires; an invalid signature answers `401` before a file
  is read, and a name that could leave the directory answers `403`;
- the browser never names a path: the server generates the temporary name, and every reference
  `_finishUpload` accepts carries an HMAC token over that name;
- the size rule (`max:<kilobytes>`) is read before the body is stored, and the route carries the
  configured throttle (60 attempts a minute by default);
- a preview URL is signed and expires; it serves only the extensions the configuration allows, with
  `X-Content-Type-Options:
  nosniff`, `Content-Security-Policy: default-src 'none'; sandbox`, and a sanitized
  `Content-Disposition`, so an SVG cannot run a script and a browser cannot guess a type;
- every upload also bounds the directory (`trim`): files older than an hour go, then the oldest until
  the directory fits 64 MiB, so an abandoned upload cannot fill the disk between scheduled runs;
- `_removeUpload` deletes the file at once.

## Cleanup

The temporary directory holds uploads nobody finished. Prune it from the schedule:

```rust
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

`prune` deletes the local files older than the age it is given and reports how many it deleted; a
missing directory is not an error. `prune_disk` does the same through the configured disk.
`livewire:configure-s3-upload-cleanup` adds the bucket lifecycle on an S3 disk; on any other disk it
prints upstream's own not-an-S3-disk error.
