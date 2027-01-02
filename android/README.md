# Navigate Android spike

Kotlin shell over the Rust `navigate-core` scanner through UniFFI.

## Build

Requires Android SDK (platform 35), NDK, Rust Android targets, `cargo-ndk`, and Gradle 8.10.

```powershell
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\27.1.12297006"
cargo ndk -t x86_64 -t arm64-v8a -o android/app/src/main/jniLibs build -p navigate-ffi --release
cargo build -p navigate-ffi --features cli --lib
cargo run -p navigate-ffi --features cli --bin uniffi-bindgen -- generate --library target/debug/navigate_ffi.dll --language kotlin --out-dir crates/ffi/generated/kotlin
gradle -p android assembleDebug
```

The generated Kotlin binding is checked in at
`crates/ffi/generated/kotlin/uniffi/navigate_ffi/navigate_ffi.kt`.

## Spike behavior

`MainActivity` scans `/sdcard/Download/navtest` through `scan_folder`, which calls
`navigate_core::scan::scan_root`. Full-device access uses
`MANAGE_EXTERNAL_STORAGE`; for the emulator check it was granted with:

```powershell
adb shell appops set org.navigate.app MANAGE_EXTERNAL_STORAGE allow
```

Emulator check (Android 16, x86_64, tarana-test AVD): 12 files in
`/sdcard/Download/navtest` were scanned and the UI showed
`scanned 12 files (complete=true)`.
