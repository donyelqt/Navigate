# ADR-0010: Plaintext index in OS data directory, SQLCipher later

Status: Accepted (2026-12-30)

## Context

A search index is a copy of document contents on disk. Full disk encryption (BitLocker, FileVault) protects it at rest, and that stance is stated honestly rather than obscured. A custom crypto scheme is a liability; SQLCipher with a passphrase is a real option but complicates search (decrypt per query), and a weak passphrase gives false confidence. The zero-network rule already removes the exfiltration path.

## Decision

P0 stores the SQLite index in the standard OS app-data directory, plaintext, protected by OS-level disk encryption and user account boundaries, documented honestly. P1 adds an optional passphrase-encrypted index via SQLCipher. No custom cryptography, ever.

## Consequences

- No crypto risk owned in v1; honest docs state what protects the index and what does not.
- SQLCipher option changes the storage layer behind one interface, decided when the feature is real.
- Threat model stays explicit: local attacker with the disk image reads the index; network attacker gets nothing because there is no network.
