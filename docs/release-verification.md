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

Tested on the clean windows-latest runner, workflow run `53304686003` with tag `v0.1.1` and previous tag `v0.1.0`:

1. Downloaded and checksum-verified both releases.
2. Installed `v0.1.0` silently and wrote `%APPDATA%\com.donelqt.navigate\upgrade-sentinel.txt`.
3. Installed `v0.1.1` over it silently; the app and uninstaller were present and the sentinel was unchanged.
4. Uninstalled silently; the install directory was removed and the sentinel remained.

## v0.1.1 (2027-01-02)

Release: https://github.com/donyelqt/Navigate/releases/tag/v0.1.1

- Assets: `Navigate_0.1.1_x64-setup.exe` (2,809,533 bytes), `SHA256SUMS.txt`.
- Release name marks the build unsigned.
- Upgrade from `v0.1.0` preserved app data; clean install and uninstall passed on the clean runner.
