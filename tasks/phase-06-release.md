# Phase 06 — Packaging and Release

## Tasks

- [ ] NSIS installer, unsigned, versioned with the app.
- [ ] Release workflow on tag `v*`: build, SHA256SUMS.txt, GitHub Release with artifacts.
- [ ] Manual checklist: clean-VM install, upgrade from previous version, uninstall leaves data dir intact (document behavior).
- [ ] Checksums verified on a clean machine, not on the build machine.

## Exit check

- Release workflow produces installer + checksums; clean-VM install passes; checksum verifies.
- Uninstall behavior documented and confirmed.
