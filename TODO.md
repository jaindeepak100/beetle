# Beetle TODO

## Release & CI/CD (Pending `workflow` OAuth Scope)

- [ ] Grant `workflow` scope to `gh` CLI and push `.github/workflows/` + tag `v0.3.0` to trigger the 5-platform GitHub Release (`beetle-darwin-arm64`, `beetle-darwin-x64`, `beetle-linux-x64`, `beetle-linux-arm64`, `beetle-win32-x64.exe` + `checksums.sha256`):

```bash
gh auth refresh -h github.com -s workflow
cd /Users/deepakjain/.gemini/antigravity/scratch/beetle && git push origin main && git push origin v0.3.0
```

- [ ] Verify GitHub Actions (`Release Prebuilt Binaries`) publishes `v0.3.0` and test `npx beetle-qa --version`.
