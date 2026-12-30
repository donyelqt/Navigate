# Architecture Decision Records

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-rust-not-blood.md) | Rust for the core, not Blood | Accepted |
| [0002](0002-reference-index.md) | Reference index over existing files, no managed copies | Accepted |
| [0003](0003-sqlite-fts5.md) | SQLite single store, FTS5 the only text index | Accepted |
| [0004](0004-hybrid-change-detection.md) | Hybrid change detection: OS events plus fingerprint sweep | Accepted |
| [0005](0005-optin-dedupe.md) | Dedupe is opt-in, hash cascade | Accepted |
| [0006](0006-unsigned-distribution.md) | Unsigned installer plus checksums, no auto-update | Accepted |
| [0007](0007-tauri-shell.md) | Tauri 2 shell, React 19 + TypeScript frontend | Accepted |
| [0008](0008-android-kotlin-uniffi.md) | Android first, Kotlin UI, Rust core via UniFFI | Accepted |
| [0009](0009-search-first-launcher.md) | v1 is a search-first launcher, not a file manager | Accepted |
| [0010](0010-privacy-plaintext-index.md) | Plaintext index in OS data dir, SQLCipher later | Accepted |
| [0011](0011-landing-design-language.md) | Landing page design language from blood-lang.org | Accepted |
| [0012](0012-cicd-actions-vercel.md) | CI/CD: GitHub Actions gates, Vercel deploys the site only | Accepted |

New decisions get a numbered file: context, decision, consequences.
