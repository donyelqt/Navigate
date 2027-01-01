#![no_main]

#[allow(dead_code)]
#[path = "../../crates/core/tests/support/fuzz_oracles.rs"]
mod oracles;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = oracles::oracle_fingerprint(data);
});