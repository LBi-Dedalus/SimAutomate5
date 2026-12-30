# SimAutomate5

SimAutomate5 is a Tauri desktop app for exchanging ASTM and HL7-style messages over TCP. It includes both a client connector and a local server mode, a protocol-aware message builder, automatic response handling, and structured frontend/backend logging.

## Features

- Client mode connects to a remote host and port over TCP.
- Server mode starts a listener on `0.0.0.0` for one client connection.
- SSH Client mode reaches a host through an SSH tunnel (like `ssh -L`), for a VM that only exposes port 22. The host and port are the target as seen from the VM.
- SSH Server mode asks the VM's sshd to listen on its `127.0.0.1:<port>` (like `ssh -R`) and serves one client connecting there.
- SSH details: the host key must already be in `~/.ssh/known_hosts` (run `ssh <host>` once, the app never writes that file). The check is simpler than OpenSSH's: `@revoked`, `@cert-authority`, `!` negation, wildcards, tab separators and several keys of the same algorithm for one host are not supported, and host names are matched case-sensitively. Authentication uses a private key without passphrase, taken from the `IdentityFile` of the matching `Host` in `~/.ssh/config` or from `~/.ssh/id_ed25519`, `id_ecdsa`, `id_rsa`. An empty SSH user falls back to the `User` of the SSH config, then to the OS user. `Include`, `Match` and `ProxyJump` in the SSH config are not supported.
- Live connection status indicator: Disconnected, Connecting, Listening (server), Connected, amber Stopping, or Error.
- Disconnect/Close allows 5 seconds for normal shutdown, then an additional 15 seconds for forced worker termination and tracked SSH cleanup. If completion cannot be confirmed, the session stays in Stopping with sending, reconnect and repeated Stop/Close disabled; other sessions remain usable. Later cleanup completion restores the retained session, including its history and draft. A Close that already reported incomplete stopping never removes the session automatically: close it explicitly afterward. These deadlines do not preempt synchronously blocked code; application-exit shutdown remains best effort.
- Multiple simultaneous sessions (client and/or server), listed in the sidebar; each has its own conversation, counters, draft and inspector state. Sessions are runtime-only (not restored at launch).
- Labelled left navigation: Home, Session, Templates, Auto reply, Autobuild.
- Home quick connect (Client/SSH Client/Server/SSH Server, host/port, plus SSH host/port/user for the SSH modes) always opens a new session; recent endpoints (browser storage; each card's **Copy** button fills the form without connecting). **Rename** (recent cards, recent sidebar items and session rows/header) opens a small name box with Save and Cancel: the name is shared by the saved connection and every open session with the same connection details, is remembered for future sessions and restarts, and clearing it restores the address (which stays visible as supporting text). Hovering or keyboard-focusing a session row, a recent sidebar item or a recent card shows a styled details tooltip (name, type, host and port or listening port, plus SSH host/port/user for SSH modes; never passwords or other secrets); **Esc** dismisses it.
- Session view with conversation bubbles for sent, received, and system messages with timestamps, plus a docked message inspector (Parsed HL7 / Raw / Hex of the selected message; HL7 parsing is best effort per received chunk) and "Save as template". The inspector also has Resend for previously sent messages: only a complete HL7 message framed `<VT>`…`<FS>` (+ `<CR>`) or a complete sent ASTM transfer (ENQ … EOT) can be resent, and only while the message's own session can send; the other side's replies are never replayed, and the resend appears as a new sent message. ASTM exchanges are merged into one message per transfer: the bubble always lists every entry (ENQ, each frame, EOT) with its raw content (control characters, frame number, checksum) and its ACK/NAK reply; the inspector Parsed tab shows the records and fields like HL7 segments plus the full message without control characters (tabs Parsed, Raw, Hex).
- Templates: list with search and an always-docked editor (create, edit, `{{VARIABLES}}`, exact preview, load in composer, send). **Send** is a split button: the main part ("Send to <session name>") sends to the selected session, and its ▾ arrow opens a menu of all sessions (name, connection state, current one marked; sessions that cannot send are disabled) where a choice sends to that session immediately. After a successful send the destination session is selected and its Session view opens (unless sending failed, you moved elsewhere or opened another template meanwhile, or that session closed); the template and its unsaved edits stay as they were. Unsaved edits show a floating **Save** pill at the bottom of the editor; the selected template's card carries a ✕ delete button that asks for a second click ("Sure?") to confirm. Each template has an optional **Apply Autobuild** switch (with a **No ETB** sub-option): when on, the resolved message is wrapped in HL7 (MLLP) or ASTM framing, like the Autobuild view, before it is sent or loaded in the composer; the editor's single preview box shows the built result while the switch is on (tagged "After Autobuild") and the plain resolved text otherwise, and cards show an "Autobuild" badge. Auto reply rules that use a saved template apply this option too, to the filled-in reply (see Auto reply); templates are stored in `config.json` in the app config directory; built-ins are offered only when no templates have been saved yet.
  - Manual variable values are optional. The editor lists empty variables as a warning and substitutes an empty string for each one in previews, the composer and sent messages. Auto replies also accept empty saved values.
- Settings (⚙ next to the version, in the sidebar): **Export templates** saves the saved template library to a JSON file, **Import templates** merges such a file: a template with the same name is overwritten (it keeps its own id, so auto reply rules still work), the others are added. Nothing is imported if any template of the file is invalid.
- Message composer with:
  - Send for the current full message.
  - Clear to reset the input.
  - Autobuild to open the Autobuild view.
- Autobuild view (dedicated navigation entry, not a popup) with a builder (Input, Output, **No ETB**, **Build**, **Build and copy to input**) and a list of the 20 most recent successful autobuilds (kept in browser storage). Click a recent autobuild to load it into the builder; **Use in session** (copies its output to the active session's composer) and `×` (delete) appear when you hover a card, and **Clear** in the list header empties the list. The builder supports:
  - ASTM text with segment numbering, checksums, and control characters.
  - HL7 text wrapped as MLLP.
  - Optional `No ETB` mode for ASTM output.
- Automatic response support (Auto reply tab, global to all sessions, current and future):
  - An ordered list of rules; each rule has a trigger (HL7 message type with an optional field condition, ASTM frame, or ASTM ENQ), a reply (saved template, literal text, or a generated HL7 acknowledgement with its own type and code, or **No auto reply**), and a delay (0 to 60000 ms). The first enabled matching rule wins; a **No auto reply** rule sends nothing and stops the lower-priority rules for that message; if none matches nothing is sent. There is no default acknowledgement; the only built-in reply is a `<NAK>` to an ASTM frame with a wrong checksum (sent when automatic replies are enabled, never matched against rules).
  - Rules are stored in `config.json` (`auto_reply` key), with a global Enabled switch. Template replies use the saved template library and its `{{NAME}}` syntax; `{{REQ_CONTROL_ID}}` is filled from the MSH-10 of the request. A template with Autobuild on is built (MLLP/ASTM framing) before the reply is sent.
  - A status strip at the top shows whether automatic replies are ON or OFF with the master **Enabled** switch (applied immediately). Rule edits are saved from a floating **Save rules** / **Discard** pill that appears only while there are unsaved changes; row tools (reorder, delete) appear on hover.
  - Previous browser-storage settings are offered once as an unsaved draft of explicit rules (automatic replies stay off until saved and enabled).
- Local persistence for the current UI configuration in browser storage.
- Structured logging to `backend.log` and `frontend.log` with size-based rotation.
- Metadata-only traffic logging; raw protocol payload bodies are not written to the log files.
- Special character reference buttons for ASTM/HL7 control tokens.

### Encoding

- Message text is encoded and decoded as UTF-8 (`é` is sent as `C3 A9`, `€` as `E2 82 AC`), for both the composer and Autobuild.
- Control tokens such as `<STX>` or `<CR>` stay single bytes (0x00-0x1F).
- Received bytes are never re-encoded: the Hex inspector shows the exact bytes, and the request control ID (MSH-10) is echoed in auto replies byte for byte.
- A multibyte character split across two network reads is reassembled for display.
- Bytes that are not valid UTF-8 are displayed as U+FFFD (�) in the text view; use the Hex inspector for the exact bytes.

## Usage

1. Launch the app.
2. Choose a mode:
   - Client: enter host and port, then connect.
   - Server: enter a port, then start the server.
   - SSH Client / SSH Server: same as above, plus the SSH host, SSH port (22 by default) and optionally the SSH user.
3. If needed, open **Auto reply**, add rules (when receiving → reply with), save them and turn **Enabled** on.
4. Type a message in the Session composer (or load a template).
5. Use **Autobuild** (sidebar) if you want the backend to format ASTM or HL7/MLLP content; pick one of the recent autobuilds to reuse it. The composer's **Autobuild** button builds the message being typed (No ETB off) and replaces it in place, without sending.
6. Click **Send** to transmit the message. An HL7/MLLP message (starting with `<VT>`, ending with `<FS><CR>`) is sent as a single write; the line breaks between its segments are only composer formatting and are not transmitted. Other text (e.g. ASTM) is sent line by line.
7. Use **Clear** in the Session header to clear the selected conversation, or **Clear** in the composer to reset its draft.
8. Go back to Home (or the `＋` in the sidebar) to open more sessions; switch with the Sessions list. **Disconnect** keeps a session (use **Reconnect**), **Close** removes it.

## Development Setup

### Prerequisites

- Rust stable with Cargo.
- Deno for the Tauri CLI tasks used by this project.
- The platform-specific Tauri/WebView prerequisites for your OS.

### Install dependencies

From the project root:

```bash
deno install
```

### Run in development

```bash
deno task tauri dev
```

### Build the desktop app

```bash
deno task tauri build
```

### Backend compile check

```bash
cd src-tauri
cargo check
```

### Tests

```bash
node --test tests/*.test.js   # on Windows PowerShell: $f=(Get-ChildItem tests\*.test.js).FullName; node --test @f
cd src-tauri
cargo test
```

`cargo test` includes real loopback-socket tests for several simultaneous sessions and for auto reply rules (first match, templates, split/coalesced frames, delays, reconnect, ACK-wait policy). The Node tests cover the Rules view with a fake DOM and a mocked IPC.

### Manual socket test helpers

The repository also includes `test-socket-client.js` and `test-socket-server.js` for ad hoc TCP testing.

## Project Structure

- `src/` - Frontend HTML, CSS, and Vanilla JS. Shared files (`index.html`, `styles.css`, `config.js`, `nav.js`, `render.js`, ...) live at the root; each view has its own folder with its markup, JS and CSS: `home/`, `session/`, `templates/`, `autoreply/`, `autobuild/`. `settings/` is the settings dialog: to add an action, add a `.setting` row in its HTML and a handler in `settings.js`.
  - `index.html` is only the shell: each view is an empty `<section data-include="<view>/<view>.html">`, filled at startup by `include.js`, which then imports the `<script type="after-include" src="...">` tags in order.
  - Repeated items (cards, rows) are one-root HTML files cloned with `cloneTemplate("<view>/<item>.html", { slotName: "text" })`, which sets the text of the matching `data-slot` elements (`data-slot` is only for text values; the renderers reach other nodes of a template by class). A file must be preloaded with `<link rel="x-template" href="...">` in the view's HTML (see `home/home.html`).
  - Listeners are declared in the markup: `data-action="click:ar.remove keydown:ar.key"` calls `window.actions.ar.remove(event, element)` (a view registers `window.actions.ar = { ... }`). The static markup is bound before the view scripts run and every `cloneTemplate` result is bound when created. An empty handler (`click:`) only stops the event from bubbling. See `autoreply/rule-row.html`. Every view follows this (the only direct listeners left are `beforeunload`, the save-as-template document event and the dialog `close`). Per-row actions find their row with `closest("[data-id]")`-style attributes set at clone time; a named field that declares `change:config.persist` is saved when edited and restored at startup (`config.js`).
- `src-tauri/` - Rust backend and Tauri configuration.
- `SPECIFICATION.md` - Functional requirements and behavior notes.
- `test-socket-client.js` / `test-socket-server.js` - Manual socket test helpers.

## Notes for Contributors

- Keep frontend-backend communication through Tauri commands and events.
- Keep protocol-specific logic in backend Rust code unless the behavior is purely presentational.
- Update `SPECIFICATION.md` when behavior changes.
