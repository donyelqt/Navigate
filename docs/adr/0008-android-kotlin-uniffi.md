# ADR-0008: Android first, Kotlin UI, Rust core via UniFFI

Status: Accepted (2026-12-30)

## Context

Mobile OS facts constrain the product. iOS has no whole-filesystem access; only its container and user-picked folders are visible, so full-device search is impossible there. Android allows broad access via MANAGE_EXTERNAL_STORAGE (restricted on Play Store, fine for direct distribution) or the Storage Access Framework. The Rust core is UI-agnostic; UniFFI can expose it to any host language.

## Decision

Android is the first mobile platform, with full-device indexing. The UI is Kotlin-native; the indexing core is the same `navigate-core` Rust library exposed via UniFFI. iOS is a later companion limited to user-picked folders, with no parity claim ever made between the two. Distribution sideloads or via F-Droid first; Play Store only if the permission model permits.

## Consequences

- One core, two UI paradigms; the core's test suite covers both platforms.
- Android-only features (storage permission flows) stay in the Kotlin layer.
- iOS expectations are set honestly from day one.
