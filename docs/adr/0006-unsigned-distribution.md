# ADR-0006: Unsigned installer with checksums, no auto-update

Status: Accepted (2026-12-30)

## Context

Windows code signing costs roughly 100 to 500 USD per year, conflicting with the zero-running-cost rule. Unsigned installers trigger SmartScreen warnings. In-app update checkers need network calls, conflicting with the zero-network-call rule (PRD goals). Shipping unsigned with published SHA256SUMS.txt, stated honestly, fits both constraints.

## Decision

v1 ships an unsigned NSIS installer plus a published SHA256SUMS.txt, documented honestly. No in-app update mechanism at all: the app performs zero network calls, enforced by the dependency graph (no HTTP client linked). Users update by downloading a new installer. Revisit signing only when users exist and demand it.

## Consequences

- Zero recurring cost, zero network surface.
- SmartScreen friction on first install; mitigated by published checksums and eventually reputation.
- Update nagging is impossible by design; the site (ADR-0012) is the only channel that can announce versions.
