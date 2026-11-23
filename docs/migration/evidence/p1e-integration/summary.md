# Reviewed module integration and final safety bridge hardening

## Exact mapping

| Incoming reviewed SHA | Integrated SHA |
| --- | --- |
| 9f89e1846f3fcb9a19c2dd4f2498bf8be43f2590 | a6f7a6efcd059a53acfd38d5032bd7c46cea314f |
| e6bbf16939bd5696d1adab42e1ced8d4239e8044 | 2aac5c6c663df969f4dce8307ede82e72feb9534 |
| faf70f3c6fc0fb18d48645774e8be1331bbb5af0 | 96f73533f3fde7b495a5ee1c7c4eccff8c77bc3f |
| 2483775c12f259a3924a0fa3e9159e47b6418797 | a33c5b9210ab642e1f52ede56d0fe70b2396d24b |

Repair before integration: ab739a99c3a2b63cecdcf4b2619cc78a465b6e18. Source repositories fetched by exact SHA, no remote configured or source workspace edits. No push/merge/release. Presentation/prefs semantics were already reviewed; not re-audited here.

Conflicts: presentation Cargo.toml combined existing common dependency and zeromq test dependency with incoming serde_json float_roundtrip. Prefs lib.rs combined documentation/exports, preserving service/events/resource AND presentation/preferences. No file-level ours/theirs. Cargo.lock had no net change (required serde_json dep already existed). Invariants compare final presentation and prefs source bytes with incoming commits and confirm all exports, 14 command signatures and protected paths.

Final follow-up safety bridge hardening: selection ack request id now distinguished from listener-arrival sequence. Service rejects out-of-order scheduled selection tasks; UI request ids may reset on WebView reload without rejecting all future selections. Timeout unregisters late-created listeners. An obsolete loadWeather stops after ack before dispatch. New compatibility_selection_ack_rejects_delayed_event_order regression test. No command argument/JSON changes.

Reproduce ./docs/migration/evidence/p1e-integration/run-validation.sh. Final core default and daemon each 75 passed (54 repair-era + 6 presentation + 14 preferences + 1 follow-up bridge test). Tauri affected test, minimal gui+daemon launcher compile, core/common and Tauri clippy, touched/new-module fmt, 3 focused TS selection tests and tsc pass. Original TS presentation goldens run in the integrated core tests; no full frontend/P0/P1a matrix repeated. TSV records commands/exit codes/absolute logs. Repair logs were rerun once after integration and therefore show the integrated 75 count where applicable; the final integration logs are authoritative for final code.

The earlier repair invariants log was initially empty because a copied expected .gitignore digest omitted one character; replaced with a successful audit of exact repair commit, no user file mutation. Whole-commit baseline diff check includes normalized evidence EOF; no source-only claim substituted for full commit evidence.

Remaining P1: real endpoint rediscovery/rebuild after daemon restart, actual WebView/macOS native smoke (not the same as isolated process lifecycle smoke), preference-to-old-WebView theme bridge and GPUI page/selection connection. VoiceOver deferred. Diagnostic GUI wait remains policy, not a hard process exit deadline or P0 production measurement; actual cleanup can extend Closing rather than exit prematurely. Independent fresh safety review still required.
