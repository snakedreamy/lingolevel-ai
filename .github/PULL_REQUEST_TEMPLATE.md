## Summary

<!-- Briefly describe what problem this PR solves and why. -->

## Checklist

- [ ] No real API keys, tokens, or personal data appear in code, tests, comments, or commit messages.
- [ ] Curriculum graph validation (`npm run validate:data`) passes.
- [ ] `npm run lint:licenses && npm run lint && npm test && npm run build` passes.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets` (`-D warnings`), and `cargo test --locked` pass.
- [ ] `python3 tests/smoke.py --binary backend/target/release/lingolevel` passes.
