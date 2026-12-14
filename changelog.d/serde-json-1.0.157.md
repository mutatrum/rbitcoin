Security

- **serde_json is 1.0.157.** 1.0.154 matches RUSTSEC-2026-0649
  (`RawValue` deserialized from a `Map` skips JSON validation) and
  RUSTSEC-2026-0650 (parsing `Value` from untrusted input can overflow
  the stack). `cargo deny` on master failed both.
