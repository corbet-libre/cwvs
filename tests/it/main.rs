//! The crate's integration tests in one binary.
//!
//! Every former `tests/<name>.rs` is a module here, so a warm edit loop links one test
//! executable instead of one per file. The test names keep their module prefix
//! (`<name>::<test>`). `state_model_p5` is native only (plain `#[test]`); the wasm32 CI leg
//! (`.ci/verify.sh:41`, `.github/workflows/ci.yml:95`) builds this binary with `waves` alone.
#[cfg(not(target_arch = "wasm32"))]
mod state_model_p5;
mod waves;
