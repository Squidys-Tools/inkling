# Web access: removed

The old hosted Web access or remote-access surface no longer exists in the native Rust/Rune app. Do not probe old window-state endpoints, browser pairing pages, or web library routes.

Current adjacent surfaces are:

- [Capture through the browser extension](./capture-extension.md) for browser saves over loopback.
- [AI tools](./ai-tools.md) for the local MCP endpoint and `inkling-command` CLI.
- [Capture by deep link](./capture-deep-link.md) for `inkling://` handoffs.

Any verification instructions that mention a hosted web library, web-access token UI, or Electron loopback window-state API are stale.
