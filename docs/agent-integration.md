# AI Coding Agent Integration

Beetle is designed to act as a deterministic, zero-LLM verification gate for AI coding agents (Antigravity, Claude Code, Cursor, GitHub Copilot).

## Recommended Agent Loop

1. **Run the gate in JSON mode:**
   ```bash
   npx beetle gate ./public --json
   ```
2. **Inspect any specific finding with full evidence & provenance:**
   ```bash
   npx beetle explain <FINDING_ID_OR_RULE> ./public
   ```
3. **Inspect an entity's cross-route facts in the SiteGraph:**
   ```bash
   npx beetle graph ./public --entity product:widget
   ```
4. **Fix the root template/data bug and re-run `beetle gate`** — never suppress a finding without verifying the fix resolves it!
