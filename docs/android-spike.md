# Android spike exit criteria (Task 41, 2027-01-02)

Status: criteria fixed before scaffold work. Phase 08 is P2 and gated.

## Scope

Android first, Kotlin shell, Rust core through UniFFI (ADR-0008). Full-device
indexing via MANAGE_EXTERNAL_STORAGE for sideload or F-Droid distribution;
Play Store distribution is out of scope if the permission is rejected.

Target class: a mid-range Android phone from 2023 or newer (for example a
Pixel 7a or equivalent: 6-8 GB RAM, 2023-class 8-core SoC, Android 14+), with
a user-granted folder or all-files storage permission.

## Pass criteria

The spike advances to a ship decision only if all are met on the target
phone, with the device, OS build, corpus, and method recorded:

| Check | Pass bar | Method |
|---|---|---|
| Scaffold build | Kotlin app assembles and installs; UniFFI bridge loads the Rust core | Gradle assembleDebug, adb install |
| Folder scan | A 10,000-file test folder is scanned from the Rust core and the count matches | Instrumented run; logcat output |
| Scan rate | At least 500 files/s on the 10,000-file corpus | Timed scan, median of 3 runs |
| Search | p95 at 100,000 indexed rows is 300 ms or less | Same query corpus as the desktop perf gate; 100 runs |
| Battery per sweep | 2% or less of battery for one full sweep over the test folder | Battery stats / `dumpsys batterystats` before and after, screen off |
| Storage access | User grant path works and denied access returns a clear error, not a crash | Manual grant and revoke on the device |

Targets are targets until measured; no figure is promoted without a date,
device, method, and corpus. This file does not claim a measurement.

## Kill or narrow conditions

Kill the Android spike if any holds:

- The shell cannot request or retain the storage permission without Play
  Store policy risk that blocks sideload/F-Droid distribution.
- The Rust core cannot build or load through UniFFI on the target ABI.
- Scan rate is below 500 files/s or search p95 is above 300 ms on the target
  phone; report measured values and either narrow the feature to picked
  folders or kill the phase.
- Battery per sweep exceeds 2% on the target phone; record the number and
  narrow to manual refresh or kill.

## Environment check (pre-spike)

Local machine has Android SDK platforms 34-36, build-tools, NDK
27.1.12297006, Gradle 8.10 in the user cache, and AVDs Pixel_10_Pro and
tarana-test. No physical mid-range device is attached. Emulator results can
validate the scaffold and scan path but cannot satisfy the battery or
mid-range device measurements.
