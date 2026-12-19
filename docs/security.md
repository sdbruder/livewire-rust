# Security

Snapshots are signed, requests carry CSRF, and uploads are validated before a byte is written.

```
// A snapshot's checksum covers data, memo, and the release token.
let checksum = checksum::sign(&data, &memo, &release_token);

// A request without X-Livewire is refused before the component is hydrated.
let error = LivewireError::MissingHeader;
assert_eq!(error.status(), StatusCode::FORBIDDEN);
```

## Snapshots

Every snapshot is checksum-signed. A forged one answers `419` and counts against the client's failure allowance; too many answers `429` with a retry. The release token in the checksum invalidates snapshots from a previous deployment.

## Lazy placeholders

A lazy or deferred component that has not loaded accepts only `__lazyLoad`. Any other update or call answers `419` (the debug page is `500`), so a placeholder cannot drive the component before it loads.

## Headers and CSRF

The update endpoint requires `X-Livewire`, the JSON content type, and the application's CSRF token. The framework's middleware supplies the rest; the crate adds the security headers and the CSP nonce for its inline scripts.

## Uploads

An upload is signed, size-checked, and content-type-checked before it is stored. The temporary file is previewable only through the signed preview route and is cleaned up by the configured schedule.
