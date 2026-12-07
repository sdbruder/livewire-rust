//! The snapshot envelope, pinned to the shapes upstream's PHP writes.
//!
//! `snapshot_envelope.json` is the shape read out of the pinned sources named in its `source`
//! field. `php_oracle.json` is a response captured from the same pinned commit, so the shared
//! keys are checked against the running PHP code, not only against its source text. A Rust
//! snapshot is never exchanged with PHP, so the assertions are about the envelope's structure,
//! not about a shared checksum.

use livewire::snapshot::Snapshot;

fn fixture() -> serde_json::Value {
    serde_json::from_str(include_str!("fixtures/protocol/snapshot_envelope.json")).expect("the fixture parses")
}

fn oracle() -> serde_json::Value {
    serde_json::from_str(include_str!("fixtures/protocol/php_oracle.json")).expect("the oracle parses")
}

#[test]
fn the_captured_php_oracle_matches_the_envelope() {
    let oracle = oracle();
    let mount = &oracle["mount"]["snapshot"];
    let update = &oracle["update"]["snapshot"];

    let snapshot = Snapshot::parse(&mount.to_string()).expect("the captured mount envelope parses");

    assert_eq!(
        snapshot.id().expect("an id"),
        mount["memo"]["id"].as_str().expect("an id")
    );
    assert_eq!(
        snapshot.name().expect("a name"),
        mount["memo"]["name"].as_str().expect("a name")
    );
    assert_eq!(snapshot.data["count"], serde_json::json!(1));
    assert_eq!(snapshot.data["label"], serde_json::json!("a"));

    // The keys the port writes are present in the running PHP envelope. Upstream also writes
    // `route` and `islands`, which the port does not. `js/component.js` has a `get islands()`,
    // but its only consumer (`Island.skipIslandContents`) is tree-shaken out of the pinned
    // `dist/` build, so the port's client reads neither from the memo.
    for key in [
        "id", "name", "path", "method", "origin", "release", "children", "scripts", "assets", "errors", "locale",
    ] {
        assert!(snapshot.memo_value(key).is_some(), "the oracle carries memo.{key}");
    }
    assert!(snapshot.memo_value("route").is_some(), "upstream carries the route");
    assert!(
        snapshot.memo_value("islands").is_some(),
        "upstream carries the island list"
    );

    // PHP writes an empty child list as `[]`; the port normalizes it to the object the client reads.
    assert!(snapshot.children().is_empty());
    let reencoded: serde_json::Value =
        serde_json::from_str(&snapshot.encode()).expect("the re-encoded envelope parses");
    assert_eq!(reencoded["memo"]["children"], serde_json::json!({}));

    let signed: serde_json::Value = serde_json::from_str(&snapshot.signed_bytes()).expect("signed bytes are JSON");
    assert!(signed.get("checksum").is_none(), "the checksum is not signed");
    assert!(signed["memo"].get("children").is_none(), "children are not signed");

    assert_eq!(
        update["data"]["count"],
        serde_json::json!(2),
        "the update carries the new count"
    );
    let effects = &oracle["update"]["effects"];
    assert!(effects["returns"].is_array(), "the update answers with returns");
    assert!(effects["html"].is_string(), "the update answers with markup");
}

#[test]
fn the_envelope_round_trips_with_upstreams_keys_and_order() {
    let fixture = fixture();
    let expected = &fixture["snapshot"];

    let encoded = serde_json::to_string(expected).expect("the fixture encodes");
    let snapshot = Snapshot::parse(&encoded).expect("the envelope parses");

    assert_eq!(snapshot.id().expect("an id"), "abc123def456ghi789jk");
    assert_eq!(snapshot.name().expect("a name"), "counter");

    // `children` is an object of `key: [tag, id]`, as the nesting feature writes it.
    let children = snapshot.children();
    assert_eq!(children["child-1"], serde_json::json!(["div", "xyz"]));

    // Encoding keeps the envelope order: data, then memo, then checksum.
    let reencoded = snapshot.encode();
    for (earlier, later) in [("\"data\"", "\"memo\""), ("\"memo\"", "\"checksum\"")] {
        assert!(
            reencoded.find(earlier) < reencoded.find(later),
            "{earlier} comes before {later} in {reencoded}"
        );
    }
    assert_eq!(reencoded, Snapshot::parse(&reencoded).expect("re-parses").encode());
}

#[test]
fn the_signed_bytes_are_the_envelope_without_its_checksum_or_children() {
    let fixture = fixture();
    let snapshot = Snapshot::parse(&serde_json::to_string(&fixture["snapshot"]).expect("encodes")).expect("parses");

    let signed: serde_json::Value = serde_json::from_str(&snapshot.signed_bytes()).expect("signed bytes are JSON");
    let expected = &fixture["signed"];

    let keys: Vec<&String> = signed.as_object().expect("an object").keys().collect();
    let expected_keys: Vec<&str> = expected["keys"]
        .as_array()
        .expect("keys")
        .iter()
        .map(|key| key.as_str().expect("a key"))
        .collect();
    assert_eq!(keys, expected_keys.iter().collect::<Vec<_>>());

    let memo: Vec<&String> = signed["memo"].as_object().expect("memo").keys().collect();
    let expected_memo: Vec<&str> = expected["memo_keys"]
        .as_array()
        .expect("memo keys")
        .iter()
        .map(|key| key.as_str().expect("a key"))
        .collect();
    assert_eq!(memo, expected_memo.iter().collect::<Vec<_>>());

    assert!(signed.get("checksum").is_none(), "the checksum is not signed");
    assert!(signed["memo"].get("children").is_none(), "children are not signed");
}

#[test]
fn an_empty_component_set_writes_children_as_an_object() {
    let mut snapshot =
        Snapshot::parse(&serde_json::to_string(&fixture()["snapshot"]).expect("encodes")).expect("parses");

    snapshot.set_children(serde_json::Map::new());

    let encoded: serde_json::Value = serde_json::from_str(&snapshot.encode()).expect("encodes");
    assert_eq!(encoded["memo"]["children"], serde_json::json!({}));
}
