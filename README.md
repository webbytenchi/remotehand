# RemoteHand

RemoteHand is an open-source, portable remote workstation manager designed for Windows and Linux. It combines local terminals, SSH sessions, SFTP file management, saved connections, encrypted portable credentials, and a dockable multi-pane workspace in one desktop application.

RemoteHand V1 is intentionally focused on the workflows needed for day-to-day terminal and file-based remote administration. Later protocols such as RDP, VNC, and X11 remain roadmap items.

## Global Audio Mute (v1.4.1)

Use the speaker button beside Settings to mute or unmute RemoteHand's WebView audio across the main workspace and detached panels. The preference is retained in portable `data/config/global-audio.json` across restarts. Arcade games and monitoring notification sounds respect the host control without changing individual plugin settings or unrelated Windows application audio. See [Global Audio Mute](docs/GLOBAL-AUDIO-MUTE.md) for scope and platform limitations.

## Generic Plugin API Gateway (v1.4.0)

RemoteHand v1.4.0 introduces a reusable, authenticated **GET-only** gateway for plugin-defined monitoring APIs. Enabled plugins can ship an optional `api.json` descriptor to publish their own routes under `/api/v1/<plugin-path>`, and implement the generic `api.read` IPC method. RemoteHand discovers routes dynamically, so plugins using this v1 contract need no per-plugin Core code changes. The built-in OpenAPI JSON and `/api/docs` explorer list plugin routes automatically and provide inputs for each named path variable (such as `{id}`). Valid parameter values are bounded to ASCII letters, digits, underscore, period and hyphen; raw URLs, query strings, credentials and arbitrary request bodies are not sent to plugins.

The Core API Server remains opt-in and disabled by default. Its existing bearer-token authorization, local/LAN binding controls, HTTPS support and read-only behavior remain in effect. The plugin is solely responsible for sanitizing its returned JSON; a plugin disabling or stopping removes its published routes without altering other plugins. API access through Core requires compatible plugin versions such as **System Monitor v0.5.2** and **Target Monitor v0.7.12**. See [Generic Plugin API Gateway v1](docs/SYSTEM-MONITOR-API-V1.md) and [Core API Server](docs/CORE-API-SERVER.md).

## Downloads

Get the latest published release from the [GitHub Releases page](https://github.com/webbytenchi/remotehand/releases/latest). The v1.4.1 update adds Global Audio Mute and development dependency security fixes to the v1.4.0 Plugin API Gateway baseline. Windows x64 releases provide a standalone `.exe`, portable `.zip`, and `SHA256SUMS.txt`. Until v1.4.1 is published, use the latest publicly available release. These are portable builds, not an installer.

A prebuilt Linux release artifact is not currently published. Linux users can review the source-build prerequisites and commands in [Development](#development); Linux release packaging and validation remain to be confirmed.

## V1 Highlights

- Portable-only desktop application: extract and run, with no installer required
- Local terminal sessions through a native PTY
- Windows PowerShell and Command Prompt shortcuts
- SSH terminal sessions in dockable tabs and panes
- Saved connection profiles
- SFTP browser and file operations
- Portable encrypted credential vault
- Dockable tabs, drag/drop groups, splits, and popout windows
- Workspace layout persistence, including restored split proportions
- Main-window and popout size/position persistence
- Home dashboard with persistent Recent Activity
- Dark, light, and system themes
- Configurable color scheme, UI font, and terminal appearance
- Optional startup at user login and system-tray integration
- Persistent Global Audio Mute across main and detached WebViews
- Configurable global shortcut to show, focus, or tuck away the existing RemoteHand window
- Configurable Ctrl+F1 through Ctrl+F12 keyboard shortcuts for core actions and enabled plugin panels
- Start minimized and minimize-to-tray support
- Tray shortcuts for Home, Connections, New Terminal, and Settings
- Terminal selection auto-copy, native xterm paste handling, right-click paste, and multi-line paste confirmation
- Responsive Connections and Recent Activity cards
- Responsive plugin top bar with overflow paging and configurable Left / Center / Right alignment
- Fixed top bar and sidebar with scrolling contained inside the workspace
- Plugin top-bar tooltips and interactive menus render above the responsive contribution strip
- Consistent thin, rounded scrollbars across RemoteHand core surfaces, plugin panels, and local terminal views
- Native desktop interaction behavior: normal app chrome is non-selectable and suppresses the browser/WebView context menu while terminals and editable/selectable surfaces retain intentional interaction

## Current V1 Architecture

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 |
| Frontend | React 19 + TypeScript |
| Build tooling | Vite |
| Docking / layout | Dockview |
| Terminal renderer | xterm.js |
| Shared frontend state | Zustand |
| Native backend | Rust |
| Local terminal / SSH PTY | portable-pty |
| SSH terminal transport | System `ssh` client launched inside a PTY |
| Native SFTP | `russh` + `russh-sftp` |
| Portable credential vault | Argon2id + XChaCha20-Poly1305 |

RemoteHand deliberately reuses mature protocol implementations rather than implementing SSH or cryptography from scratch.

## Workspace

The application shell uses Dockview so sessions and tools can be arranged as tabs or split panes. V1 supports:

- Multiple terminal, SSH, SFTP, Connections, and Home panels
- Horizontal and vertical splits
- Drag-and-drop tab/pane movement
- Popout windows
- Layout undo, redo, and reset
- Automatic workspace save/restore

The Home panel shows recent local-terminal, SSH, and SFTP activity. Recent Activity is persisted and can reopen or reconnect a previous item. The welcome message is randomized when the app starts and when Home is opened; it does not continuously rotate.

## Terminal and SSH

Local terminals are backed by a native PTY and rendered with xterm.js.

On Windows, RemoteHand exposes quick actions for PowerShell and Command Prompt. Other supported local shells use the platform's normal shell path.

SSH terminal sessions currently launch the operating system's `ssh` client inside a PTY. This means host-key handling, key files, agents, SSH configuration, and interactive authentication follow the installed SSH client's behavior. RemoteHand does not currently inject portable-vault passwords into SSH terminal sessions.

Terminal interaction includes:

- Automatic clipboard copy when terminal text is selected
- Right-click paste workflow
- Multi-line paste confirmation/protection
- Bracketed multi-line paste support when the active shell enables it, preserving confirmed command blocks without interleaved visual echo
- Isolated backend PTY ownership for restored terminal panels
- Resize propagation to the native PTY
- Configurable terminal font and theme

## SFTP

V1 includes SFTP file management with a native Rust implementation based on `russh` and `russh-sftp`, plus supporting compatibility paths used by the application.

Current operations include:

- Directory listing and navigation
- File upload and download
- Multi-file / multi-entry transfers
- Create directory
- Rename and move entries
- Delete entries
- Permission changes where supported
- Transfer cancellation in the native path
- Native host-key verification through known-hosts handling

SFTP password credentials can be stored in the portable encrypted vault and referenced from saved connection profiles.

## Saved Connections

Saved profiles currently contain:

- Friendly name
- Host
- Port
- Username
- Optional credential reference

Connection profiles never contain the corresponding saved secret. Passwords stored for SFTP are kept separately in the encrypted vault.

## Portable Data

RemoteHand resolves application data relative to the executable directory. A typical V1 portable layout is:

```text
RemoteHand/
├── RemoteHand.exe            # Windows build
└── data/
    ├── activity/
    │   └── recent.json
    ├── config/
    │   └── settings.json
    ├── connections/
    │   └── connections.json
    ├── vault/
    │   └── vault.enc
    └── workspaces/
        └── default.json
```

Window state is also persisted by the native application so the main window can reopen at its previous size and position.

The portable model is a core product requirement: normal operation should not require administrator/root privileges, an installer, or a cloud account.

## RemoteHand Vault

RemoteHand includes a portable, host-owned encrypted Vault for credentials, API keys, private plugin documents, and plugin-owned encrypted binary blobs.

The primary structured Vault lives at:

```text
data/vault/vault.enc
```

Plugin-owned encrypted blob payloads are stored separately under:

```text
data/vault/blobs/
```

The Vault uses Argon2id for passphrase-based key derivation and XChaCha20-Poly1305 authenticated encryption. Plugins request Vault access through host-owned UI and never receive the Vault passphrase, master key, or session key.

Plugin Vault access is permission-gated and automatically scoped to the authenticated plugin identity. RemoteHand v1.3.1 also adds generic chunked encrypted blob storage for large private payloads, plus Vault status events so plugin panels can immediately redact decrypted content when the Vault locks.

Saved connection profiles keep only opaque credential references; secret values remain Vault-backed.

See [docs/VAULT.md](docs/VAULT.md) for the implemented Vault architecture and [SECURITY.md](SECURITY.md) for the threat model and limitations.

## Settings

RemoteHand settings include Appearance, Interface, Startup & Tray, Vault, Plugins, Keyboard Shortcuts, and About.

Startup & Tray settings include:

- Start RemoteHand with the system at user login
- Start minimized for automatic launches
- Show RemoteHand in the system tray
- Minimize to tray when closing
- Enable or disable the global RemoteHand shortcut
- Capture a custom global shortcut by clicking the shortcut field and pressing the desired key combination

The default global shortcut is **Ctrl + Shift + Space**. It shows and focuses the existing RemoteHand window from anywhere without launching a second instance. When RemoteHand is already focused, pressing the shortcut hides it to the system tray when the tray icon is enabled, or minimizes it to the taskbar when the tray icon is disabled. Restoring through the shortcut resumes the last focused in-app control when available. Changes are applied explicitly, and unapplied captured shortcuts are discarded when Settings closes.

Keyboard Shortcuts provides a separate host-owned Ctrl+F1 through Ctrl+F12 mapping bank. The Command Palette defaults to **Ctrl + F12**, replacing the former Ctrl+K binding so terminal applications such as nano retain their native Ctrl+K behavior. Core terminal actions and enabled plugin panels are discovered by RemoteHand and can be assigned without hard-coding plugin-specific behavior into core. Assigning an already-used shortcut moves that shortcut to the new action.

The tray menu provides context-aware Show/Hide control plus quick access to Home, Connections, New Terminal, Settings, and Exit.

The system-start registration is an operating-system user preference; normal application data remains portable under `data/`.

V1 settings include:

- Dark, light, or system theme
- Accent/color scheme
- UI font family and size
- Terminal theme
- Custom terminal foreground/background
- Terminal font family and size
- Top-bar contribution alignment: Left, Center, or Right (Center by default)

Settings are stored portably under `data/config/settings.json`.

## Plugins

RemoteHand supports out-of-process executable plugins that extend the app without modifying core. Plugins can contribute panels, sidebar buttons, commands, and live top-bar widgets. Plugin API v1 remains the current plugin API in RemoteHand v1.3.8.

The plugin system is built on a simple rule: core owns infrastructure, plugins own functionality. RemoteHand core provides lifecycle, permissions, storage, IPC, and generic UI surfaces. Plugins provide protocol-specific behavior - for example, VNC, RDP, or host monitoring - that core does not need to know about.

### Available Plugins

- **[RemoteHand Editor](https://github.com/webbytenchi/remotehand-plugin-editor)** — A text editor plugin that adds editing capabilities to the RemoteHand workspace. Visit its repository for the source code, documentation, and latest release.
- **[RemoteHand File Manager](https://github.com/webbytenchi/remotehand-plugin-file-manager)** — A local file manager plugin with single- and dual-pane browsing, copy/move operations, drag-and-drop, and integration with RemoteHand Editor. Visit its repository for the source code, documentation, and latest published release.
- **[RemoteHand Toolbox](https://github.com/webbytenchi/remotehand-plugin-toolbox)** — A collection of 12 built-in utilities for passwords, encoding, checksums, JSON, regular expressions, timestamps, network diagnostics, and image conversion. Visit its repository for the source code, documentation, and latest release.
- **[RemoteHand Target Monitor](https://github.com/webbytenchi/remotehand-plugin-target-monitor)** — Monitor the availability and performance of hosts, network services, and websites with connectivity checks, historical results, and configurable alerts.
- **[RemoteHand System Monitor](https://github.com/webbytenchi/remotehand-plugin-system-monitor)** — Monitor local CPU, memory, GPU, and disk activity with live metrics, historical trends, and configurable alerts.
- **[RemoteHand Notes](https://github.com/webbytenchi/remotehand-plugin-notes)** — Organize private sticky notes and checklists with Markdown, labels, pinning, search, and file/image attachments protected by RemoteHand Vault's encrypted storage.

More plugins and extensions are in the works — this is just the beginning of the RemoteHand plugin ecosystem!

Plugin API v1 is documented in docs/PLUGINS.md. It covers package layout, the manifest, IPC, plugin-scoped storage, network/clipboard host services, panel hosting, top-bar contributions, system-tray contributions, native notifications, generic panel-context routing, scoped Vault access, Vault status events, and encrypted blob storage.

RemoteHand v1.3.8 preserves the existing Plugin API v1 surface, including the 4 MiB generic `clipboard.write` limit, multi-file `file.open { multiple: true }`, and permission-gated HTTPS launching through `links.open` / `link.open`. The v1.3.x line also includes improvements to host-owned Vault startup coordination and native workspace/popout restoration.

Plugins are disabled by default after install. Only install plugins you trust - a plugin is a native executable with the host process privileges. See SECURITY.md for the plugin threat model.

## Development

Prerequisites:

- Node.js and npm
- Rust toolchain compatible with Tauri 2
- Platform prerequisites required by Tauri
- An `ssh` client available on the host for SSH terminal sessions

Install dependencies:

```bash
npm install
```

Run the desktop app in development mode:

```bash
npm run tauri dev
```

Run frontend checks:

```bash
npm run check
```

Build the frontend:

```bash
npm run build
```

RemoteHand is configured as portable-only. Tauri bundling/installers are disabled in `src-tauri/tauri.conf.json`. Startup registration is an OS-level user preference; application data remains beside the executable.

## V1 Status

**Status: V1 feature baseline complete. RemoteHand v1.3.8 includes configurable keyboard shortcuts for core actions and enabled plugin panels, alongside continued improvements to plugin interaction and workspace usability.**

The current V1 has been exercised on the Windows Tauri build for the primary workspace, terminal, connection, Home, persistence, credential-vault, and SFTP workflows. Remaining work belongs to post-V1 expansion and hardening rather than the original bootstrap phase.

## Post-V1 Direction

Planned areas include:

- Plugin ecosystem expansion: additional contribution surfaces, plugin SDK, and sample plugins
- Richer SSH-native integration and authentication UX
- SSH port forwarding management
- RDP
- VNC
- X11 integration/forwarding
- Connection groups, favorites, notes, and templates
- Session logging
- Connection health/status information
- Tailscale-aware conveniences
- More advanced transfer queue UX
- Command palette and broader keyboard workflows
- Additional automated integration and packaging validation

See [docs/ROADMAP.md](docs/ROADMAP.md) for the current sequencing.

## Core API Server (experimental)

An optional read-only API is available for testing on the `emma/core-api-server-v1` feature branch. It provides health, application status, route discovery, offline OpenAPI documentation, and persistent access history. Hosting is disabled by default and runs only while RemoteHand is running. Localhost HTTP is the default; deliberately selected LAN/Tailnet IPv4 bindings can use explicitly acknowledged unencrypted HTTP for trusted isolated networks, or HTTPS with a configured TLS certificate and key (recommended). The Settings tab includes instructions for generating free local certificates. Plugin API publication is not yet supported. The new binding/history changes require Windows build and acceptance testing. See [Core API Server](docs/CORE-API-SERVER.md) for route contracts, security restrictions, and Windows acceptance steps.

## Documentation

- [Requirements](docs/REQUIREMENTS.md)
- [Plugins](docs/PLUGINS.md)
- [Vault](docs/VAULT.md)
- [Roadmap](docs/ROADMAP.md)
- [Security](SECURITY.md)
- [Contributing](CONTRIBUTING.md)

## License

RemoteHand is licensed under the [MIT License](LICENSE).

Third-party components retain their own licenses. Security-sensitive and protocol dependencies should continue to be reviewed for license compatibility, maintenance, security history, and platform fit.
