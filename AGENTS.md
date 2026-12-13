# AGENTS.md — Working in the Beetle Codebase

1. **Read `SPEC.md` first** at the start of every fresh session so you understand the system theory, non-goals, and hard invariants before editing any code.
2. **Use the existing system primitives — do not patch locally:**
   - **Adding a rule?** Register it in `src/rules.rs` (`rule_spec`) first; do not duplicate category/impact metadata in `src/reporters.rs` or `src/baseline.rs`.
   - **Adding a static/graph check?** Implement `Checker` in `src/checks/` using `AuditContext<'_>` rather than threading loose parameters through `src/lib.rs`.
   - **Shared IR logic?** Put value/URL/robots helpers in `src/ir.rs` so `diff.rs`, `invariants.rs`, and `structural.rs` share one tested implementation.
   - **Version strings?** Always use `BEETLE_VERSION` (`env!("CARGO_PKG_VERSION")`).
3. **Zero Node/Playwright in core:** Never add Node.js or external browser wrapper dependencies to `Cargo.toml` or core commands.
4. **Write a failing test before fixing a bug:** Add a regression test in `tests/integration_tests.rs` (or a property test in `tests/property_tests.rs` for parser/comparability/SSRF logic) before patching production code.
5. **Never cheat the sensors:** Do not delete tests, loosen assertions, or silence Clippy warnings with blanket `#[allow(...)]` to pass CI.
6. **Run `make check` before declaring done:** Every change must pass `make check` (`clippy -D warnings` + `cargo test` + CLI smoke check on `examples/demo-site`).
