# Release verification

## v0.1.0 (2027-01-02)

Release: https://github.com/donyelqt/Navigate/releases/tag/v0.1.0

- Assets: `Navigate_0.1.0_x64-setup.exe` (2,806,935 bytes), `SHA256SUMS.txt`.
- Installer SHA256: `7e630578572d612a3d5c3a69e4ed2358175f0d32cf88a7369349831248829306`.
- Downloaded installer hash matched `SHA256SUMS.txt`.
- Release name and body mark the build unsigned and warn about SmartScreen.

### Clean Windows runner check

Workflow run `53301925291` on `windows-latest` (workflow_dispatch, tag `v0.1.0`) passed in 32 s:

1. Downloaded both release assets.
2. Verified `SHA256SUMS.txt` against the installer.
3. Installed silently (`/S`); `navigate-desktop.exe` and `uninstall.exe` were present.
4. Uninstalled silently (`/S`); the install directory was removed.

### Local install/uninstall behavior

Run on the Windows dev host from the released installer:

- Silent install exit 0; installed to `%LOCALAPPDATA%\Navigate` with `navigate-desktop.exe` and `uninstall.exe`.
- Installed `navigate-desktop.exe` launched and stayed running until closed.
- Silent uninstall exit 0; install directory removed.
- User data under `%APPDATA%\com.donelqt.navigate` (including `index.db`) remained after uninstall.

### Upgrade

Not tested: `v0.1.0` is the first published version, so there is no previous release to upgrade from. The next release must install over `v0.1.0`, preserve `%APPDATA%\com.donelqt.navigate`, and then uninstall cleanly.
