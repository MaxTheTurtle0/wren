<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="packaging/icons/wren-wordmark-light.svg">
    <img src="packaging/icons/wren-wordmark.svg" width="160" alt="Wren">
  </picture>
</p>
<p align="center">A fast, native client for Microsoft Teams chats, channels and meetings.<br>
Rust and Rune. No browser engine. Works with Microsoft Teams through Microsoft's official APIs.</p>

[Download the latest Wren release](https://github.com/MaxTheTurtle0/wren/releases/latest)
for Windows x64 or Linux x64. The macOS download is on hold pending
Developer ID signing and notarization.

![Wren in dark mode](docs/screenshots/chats-dark.png)

> **Status: early preview (0.3.17).** The interface, sign-in, Graph integration
> and cache are tested against mocks. The maintainer has also completed the
> live-account acceptance checks, including real push notifications. See
> [what works and what was verified](docs/features.md) for the verified scope
> and remaining platform checks.

## Why

Microsoft's Teams client is a large web application. Wren is a purpose-built
native messaging client in the spirit of
[Spotifast](https://github.com/crmne/spotifast) and
[ZapFast](https://github.com/crmne/zapfast): one small binary, a window that
draws only when something changes, bounded image caches, and every view served
from a local cache first.

On an Apple Silicon MacBook Air, Wren 0.3.2 used 72.9 MiB in a signed-in
idle sample. A separate headless scroll test with 100,000 messages took
0.445 ms per frame at p95. See the [method and limits](docs/performance.md).

## Features

| | Status |
|---|---|
| Chats: list, unread, history, send, quote replies, searchable emoji reactions, edit, delete, mark read | ✅ Implemented (Graph) |
| A check on the right when Microsoft accepts your message, plus a New messages divider in unread chats | ✅ Implemented |
| New chats, @mentions, file attachment cards and OneDrive file sharing | ✅ Implemented |
| Rich text, mentions, emoji, links, code, inline images and received forwards | ✅ Implemented (native rendering of Teams HTML) |
| Images in chats and drafts | ✅ Teams images load as they come into view. Select an image for a larger preview. |
| Teams and channels, threaded posts and replies | ✅ Implemented; reading channel posts needs admin consent |
| Local full-text search plus Microsoft Search, ⌘K switcher | ✅ Implemented |
| Calendar, meeting reminders, Join | ✅ Implemented |
| Calls and meetings | ✅ In Teams on the web, in its own Edge or Chrome window beside Wren, with the meeting chat and a call bar in Wren; free, since the call runs in Microsoft's client ([how](docs/calling.md)) |
| Presence dots beside status labels and on avatars, profile photos | ✅ Implemented |
| Light, dark and system themes, keyboard shortcuts, tray, notifications | ✅ Implemented |
| Offline demo mode | ✅ `wren --demo` |
| App updates | ✅ Daily checks and verified downloads from GitHub releases; restart when ready ([details](docs/updates.md)) |
| Real-time updates | ✅ On open, focus and refresh. 🧪 Push through a self-hostable `wren-relay` (experimental), since Microsoft forbids polling ([why](docs/realtime.md)) |
| Multiple accounts, setting your availability and status message | ✅ Implemented |
| Audio and video inside Wren's own window, incoming calls | ❌ No free official way: Microsoft's licence covers call media only in its own clients ([why](docs/calling.md)) |

The full matrix, including what was verified and how, is in
[docs/features.md](docs/features.md). API constraints and official references
are in
[docs/microsoft-api-research.md](docs/microsoft-api-research.md).

## Getting started

### Try the demo (no account needed)

```sh
git clone https://github.com/MaxTheTurtle0/wren && cd wren
cargo run --release -- --demo
```

Linux needs `libxkbcommon-dev libwayland-dev libgl1-mesa-dev` (Debian and Ubuntu
package names) to build.

### Use it with your Microsoft 365 account

Wren signs in through an app registration in your organisation's Entra ID.
It ships no shared client ID: Microsoft throttles per client ID across all
tenants, and most tenants block unverified multi-tenant apps.

1. Register the app (about five minutes, no secrets):
   [docs/azure-app-registration.md](docs/azure-app-registration.md).
2. Start Wren, enter the **Application (client) ID** and your **tenant**, and
   select **Sign in with Microsoft**. Or set `WREN_CLIENT_ID` and
   `WREN_TENANT` in the environment.
3. In most tenants an administrator must approve `Chat.ReadWrite` and
   `Calendars.Read`, which the default consent policy excludes, and
   `ChannelMessage.Read.All` for channel posts. Channel mentions separately
   require `ChannelMember.Read.All`. Open **Settings → Permissions** to check
   the current account and **Request remaining permissions** to enable new
   chats, file sharing, availability and meeting chats together. You can
   also grant each permission on first use. See [permissions](docs/permissions.md).

Personal Microsoft accounts and Teams (free) are not supported; Graph's Teams
APIs serve work and school accounts only.

### Build packages

| Platform | Command |
|---|---|
| macOS | Set `CODESIGN_IDENTITY`, then `cargo build --release && packaging/macos/bundle.sh target/release/wren Wren.app 0.3.17` |
| Linux | `cargo build --release && packaging/linux/install.sh` (installs to `~/.local`) |
| Windows | `cargo build --release` (icon and version embedded by `build.rs`) |

Use the [release packages](https://github.com/MaxTheTurtle0/wren/releases/latest)
for automatic updates. CI also builds development artifacts on every push
to `main`. See
[app updates and release steps](docs/updates.md).

macOS bundles for signed-in use need a persistent code-signing identity so
Keychain approval survives updates. CI artifacts use ad-hoc signing for
development and can ask for approval again after each replacement. See
[macOS signing and recurring Keychain prompts](docs/macos-keychain.md).

## Keyboard

Drag across lines and messages to select text, then press `⌘C` (Ctrl+C on
Windows and Linux) to copy. Wren preserves blank lines between paragraphs.

`⌘B` toggle the sidebar · `⌘K` jump anywhere or search messages · `⌘N` new chat · `⌘1–4` sections ·
`Alt ↑/↓` previous or next conversation · `⌘⇧A` next account · `Enter` send ·
`Shift Enter` new line · `@` mention · `↑` edit last message · `⌘R` refresh ·
`⌘,` settings · `⌘/` all shortcuts. (`⌘` is Ctrl on
Windows and Linux.)

On macOS, `⌃⌘F` enters or leaves full screen, including while typing a message.

Type `@` to open a list above the composer. Use ↑ and ↓ to choose a person,
then Enter or Tab to insert the mention. Escape closes the list and keeps
your draft. Violet highlights mark mentions in drafts and messages.
Suggestions come only from the current chat or channel. In a channel,
choose **Enable channel mentions** to review access to the member list.

The chat list supports All, Unread and Groups, with a text filter inside
each view.
Below 760 points, `⌘B` switches between the open conversation and the list.
The account button opens account and status settings. Choose Dark in
Preferences for a black sidebar and a charcoal conversation pane.

## Architecture

The views read state and emit actions, a single reducer applies them, and a
tokio runtime on its own thread does all network and disk work. Details are in
[docs/architecture.md](docs/architecture.md).

[Rune](https://github.com/anomalyco/rune) runs the native window, input,
accessibility, text, layout and GPU rendering. [fastframe](https://github.com/crmne/fastframe)
supplies the tray, single-instance handling, updates and logging. The earlier
egui client is isolated in a separate Cargo project under `legacy/`.

## Known Microsoft API limitations

- **Calling.** Graph's calling API is application-only and meant for bots;
  nothing lets a third-party desktop app call as the signed-in person for
  free. Azure Communication Services can, but bills every participant-minute
  to an Azure resource, since the Teams licence covers calls only in
  Microsoft's own clients. So Wren opens calls in Teams on the web beside
  itself and follows them from there ([details](docs/calling.md)).
- **Real-time.** Polling Graph for Teams changes more than once a day breaks
  the Microsoft APIs Terms of Use. Push needs a public webhook, Event Hubs or
  Event Grid. Wren refreshes when you look. For push, you run the small
  `wren-relay` (in `relay/`) on any HTTPS host: it forwards Graph's
  content-free change notifications to Wren ([details](docs/realtime.md)).
- **Consent.** Expect an administrator to approve Wren's permissions in your
  tenant.

## Privacy

There is no telemetry and no Wren server. Refresh tokens live in the OS
credential store. Your messages are cached only on your computer, and signing
out deletes them. More in [docs/privacy.md](docs/privacy.md).

## Development

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets     # unit, mock-Graph and headless UI tests
```

Read [AGENTS.md](AGENTS.md) and [CONTRIBUTING.md](CONTRIBUTING.md) first.
Report vulnerabilities privately through [SECURITY.md](SECURITY.md).

## Licence

MIT. See [LICENSE](LICENSE) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
All downloads include dependency, font and icon notices. `wren --licenses`
and `wren-relay --licenses` print the complete notices embedded in the binary.
Wren is an independent project, not affiliated with or endorsed by Microsoft.
Microsoft Teams is a trademark of the Microsoft group of companies.

<p align="center">
<img src="docs/screenshots/channel-dark.png" width="49%" alt="A channel with threaded replies">
<img src="docs/screenshots/calendar-light.png" width="49%" alt="The calendar in light mode">
</p>
