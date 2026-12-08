# Troubleshooting

The status the browser receives names the failure.

| Status | Meaning |
| --- | --- |
| `404` | The snapshot names a component the registry does not hold. |
| `419` | The snapshot's checksum is invalid, or the release token changed. |
| `422` | A validation failure; the errors are in the snapshot's memo. |
| `429` | Too many corrupt snapshots; the response names the retry delay. |
| `500` | A component or application error; debug mode renders the framework's page. |

```
let error = LivewireError::InvalidSnapshot;
assert_eq!(error.status(), StatusCode::BAD_REQUEST);
assert!(error.renders_framework_error() == false);
```

## Debug mode

In debug mode, a `500` answers with the framework's detailed page; in production it answers with the bare status, so a probing client learns nothing about the failure.

## Where to look

The component's `exception` hook records the error with the request; the server log carries the same message. A missing asset is usually a missing `livewire:scripts` in the layout.
