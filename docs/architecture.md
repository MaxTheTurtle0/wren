# Architecture

Wren follows the architecture of [Spotifast](https://github.com/crmne/spotifast)
and [ZapFast](https://github.com/crmne/zapfast). It is one native process with
a window drawn by Rune, a background runtime that does all I/O, and
one-directional data flow between them.

```
                         ┌─────────────────────────── interface thread ───────────────────────────┐
  input ──► Rune frame ──► Rune views ──(read)── App state ◄──(apply)── Action queue ◄──(push)── view
                         │                         ▲                                                │
                         │                   Event │ (drained each frame)            Command │      │
                         └─────────────────────────┼─────────────────────────────────────────┼──────┘
                                                   │                                         ▼
                         ┌──────────────────────── backend thread (tokio) ─────────────────────────┐
                         │  worker loop ──► tasks: auth (PKCE, refresh) · Graph client · SQLite    │
                         │                         cache · sync policy · media downloads          │
                         └──────────────────────────────────────────────────────────────────────────┘
```

## Rules

1. **Views draw and emit actions.** `src/desktop_ui/` reads `App` and pushes
   `model::Action`s. `App::apply` runs them from event handlers. A view may only
   change its own scratch state (the composer text, a filter), never shared
   state it is drawing from.
2. **The interface thread never waits.** Every network and disk operation
   runs on the backend's tokio runtime (`src/backend/worker.rs`). The two
   sides exchange `backend::Command` and `backend::Event` over channels. Each
   event wakes the window through `backend::Waker`. Nothing repaints
   without input or an event, so an idle Wren draws no frames.
3. **Optimistic and cached.** A sent message, a reaction or an edit appears
   at once, marked *Sending* where it matters. Graph's answer reconciles it.
   Every list opens from the SQLite cache before the network answers.
4. **No polling.** `src/sync.rs` is the only place that decides whether to
   fetch. Every fetch answers something the person did, or a Graph change
   notification (see [realtime.md](realtime.md)).
5. **Platform code stays behind `cfg`.** Shared code compiles on macOS,
   Windows and Linux. Platform pieces come from fastframe crates or sit
   in `#[cfg(target_os = …)]` blocks.

Rune manages the native window and title bar. The desktop entry point
attaches the tray and window callbacks and releases GPU resources on close.

## Accounts

Each signed-in account is an `app::Account`: its own backend runtime, session,
chats, teams, drafts and push connection. `App` holds them all and
dereferences to the active one, so views and actions read `app.chats` and
work on whichever account is shown. Events from a background account are
applied with that account swapped in as the active one and `App::hidden`
set, which keeps their notifications and unread counts while drawing nothing.
Adding an account starts a new, empty slot; a sign-in that turns out to be an
account already open is retired.

## Modules

| Module | Role |
|---|---|
| `desktop.rs` | CLI, logging, single instance, tray, Rune window, screenshot mode |
| `app.rs` | `App` state, event handling, the action reducer, optimistic sends, message merging |
| `model.rs` | Wren's own types (`Chat`, `Message`, `Team`, `Channel`, `Meeting`, `Presence`, `Action`, …) |
| `desktop_ui/` | Views: Rune workspace, sidebar navigation, chat list, teams tree, conversation (virtualized history, composer, threads), calendar, calls, welcome/sign-in, overlays (⌘K switcher, settings, shortcuts), widgets, rich text |
| `html.rs` | Teams HTML → `RichText` (a tolerant tokenizer, no browser engine) and composer markdown → HTML |
| `backend.rs`, `backend/worker.rs` | The runtime thread, `Command`/`Event`, and the worker's tasks |
| `auth/` | Entra ID: PKCE authorize URL, loopback listener, token endpoint (code, refresh, device code), `Session` with refresh-token rotation |
| `secrets.rs` | Refresh tokens in the OS credential store (`keyring-core` with each platform's native store) |
| `graph/` | Graph client (token only to the Graph origin, 401 refresh, `Retry-After`), endpoints (`api.rs`; OneDrive uploads and sharing in `files.rs`; people, new chats and your own presence in `people.rs`), JSON shapes (`types.rs`), translation (`convert.rs`) |
| `store.rs` | Per-account SQLite cache with FTS5 search |
| `sync.rs` | Fetch policy (no polling; dedupe repeated requests) |
| `calling/` | Calls in Teams on the web: finding Edge and Chrome and starting their app windows (`browser.rs`), docking geometry (`dock.rs`), the call session behind the call bar (`session.rs`); the app side is in `app/calls.rs` ([calling.md](calling.md)) |
| `realtime.rs` | Push updates: relay WebSocket, Graph subscription lifecycle, notification parsing (experimental) |
| `relay/` (crate `wren-relay`) | The self-hostable relay: validation handshake and forwarding of Graph notifications |
| `desktop_ui.rs` | Rune lifecycle, theme, input, image handles and shared widgets |
| `platform.rs` | App icon rasterization, tray item, single-instance slot |
| `notify.rs` | Desktop notifications |
| `demo.rs` | Offline sample data |

## Data on disk

| What | Where |
|---|---|
| Settings (no secrets) | config folder, `settings.json` |
| Cache: chats, messages, teams, channels, meetings, photos | data folder, `accounts/<account>/wren.db` (0600) |
| Account record (name, granted scopes; no tokens) | `accounts/<account>/account.json` |
| Signed-in accounts, in order | `settings.json`, `accounts` |
| Refresh token | OS credential store, service `app.wren.Wren` |
| Logs (no message contents, tokens or URLs with queries) | state folder, `wren.log`, `panic.log` |

Signing out deletes that account's refresh token and folder.

## Rendering and performance

Rune owns the window, layout, drawing, accessibility and text input. macOS
uses Metal. The app wakes for input, backend events and scheduled deadlines.
View state holds a compact filtered index into the chat list. Rune builds
visible rows in lists and history using `virtual_rows`. History invalidation
uses the active account, conversation and a revision counter. Below 760
points the list and the conversation occupy the same space in turn.

The view requests photos as they enter the viewport. It retains up to 80
image handles, including at most eight larger previews. The image cache
loads scaled images asynchronously. Messages cannot cause automatic
downloads from third-party servers.

The previous client builds separately from `legacy/Cargo.toml`. Its
renderer, window shell and UI tests stay out of the Rune dependency graph.
For measurements and the scroll probe, see [performance.md](performance.md).

App-wide update work uses a separate backend handle, so downloads survive account switching and sign-out. `updates.rs` configures fastframe-update and its pinned publisher key. All checks, downloads, helper handoffs and startup receipts run off the UI thread. `clipboard.rs` validates and PNG-encodes the Rune editor’s clipboard snapshot on a blocking backend task. The image-only toolbar reads the clipboard on that task. Rune decodes small thumbnails for the active draft and larger previews on demand. The image bytes stay in the draft and pending-send record until Graph accepts the message.
