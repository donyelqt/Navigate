# ADR-0007: Tauri 2 shell, React 19 + TypeScript frontend

Status: Accepted (2026-12-30)

## Context

The owner specified a React + TypeScript frontend. The Rust-native shell for that is Tauri 2: small installers, a spawn_blocking command pattern, CSP lockdown, minimal capabilities, no HTTP server. Alternatives (Electron: non-Rust, heavy; egui: not React; Flutter: neither Rust nor React) fail the constraints.

## Decision

Tauri 2 with React 19, TypeScript, Vite. All backend work off the async executor via spawn_blocking. CSP `'self'` everywhere, minimal capability set, no fs/http/shell plugins.

## Consequences

- Rust core talks to the UI through one validated command surface; the core stays Tauri-free and fully testable in plain cargo tests.
- Same frontend stack shape as the audited reference, minus its gaps (no untested service contract).
- Tauri's mobile target exists but Android v1 is Kotlin (ADR-0008); Tauri mobile remains a fallback, not the plan.
