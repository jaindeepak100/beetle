.PHONY: check test clippy smoke release install-hooks

export PATH := $(HOME)/.cargo/bin:/opt/homebrew/bin:$(PATH)
CARGO := $(shell PATH="$(HOME)/.cargo/bin:/opt/homebrew/bin:$$PATH" command -v cargo || echo cargo)

# Single deterministic cybernetic sensor for humans, CI, and coding agents
check: clippy test smoke
	@echo "✓ make check passed (clippy + integration/property tests + CLI smoke)"

clippy:
	$(CARGO) clippy --lib --bins -- -D warnings
	$(CARGO) clippy --tests -- -D warnings -A clippy::field-reassign-with-default

test:
	$(CARGO) test

smoke:
	$(CARGO) run --quiet -- fast ./examples/demo-site --json > /dev/null
	$(CARGO) run --quiet -- diff ./examples/demo-site ./examples/demo-site --fail-on-diff > /dev/null

release:
	$(CARGO) build --release

install-hooks:
	@printf '#!/bin/sh\nset -e\nmake check\n' > .git/hooks/pre-commit
	@chmod +x .git/hooks/pre-commit
	@echo "Installed .git/hooks/pre-commit -> make check"
