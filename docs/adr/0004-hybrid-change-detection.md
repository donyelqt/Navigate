# ADR-0004: Hybrid change detection: OS events plus fingerprint sweep

Status: Accepted (2026-12-30)

## Context

OS watchers (ReadDirectoryChangesW on Windows) give instant updates but lie: buffer overflows drop events, the app sleeps, machines reboot, network drives vanish. Pure polling never lies but wastes cycles and is slow to react. The index must converge on filesystem truth without trusting either mechanism alone.

## Decision

Hybrid. A `notify`-based watcher per root provides low-latency updates (debounced 500 ms). A periodic fingerprint sweep (default 15 minutes) over path, size, and mtime reconciles everything the watcher missed. Startup replays and reconciles before serving. All three sources converge on one idempotent upsert/remove path. The sweep is the source of truth; the watcher is a latency optimization.

## Consequences

- Worst case staleness equals the sweep interval, bounded and user-visible in settings.
- Watcher failure degrades to sweep-only operation, never to a wrong index.
- The upsert path is exercised by three independent producers, so idempotence is a hard tested invariant.
