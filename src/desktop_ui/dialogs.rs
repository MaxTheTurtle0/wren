use super::*;
use crate::auth;

pub(super) fn signin(s: &State, t: Theme) -> El {
    let a = &s.app;
    let mut panel = col()
        .w_full()
        .max_w(400.)
        .gap(14.)
        .padding(24.)
        .child(label_text("Wren", 30., 600., t.fg));
    match &a.auth {
        AuthStatus::Restoring | AuthStatus::Finishing => {
            panel = panel.child(label_text("Connecting to Microsoft…", 14., 400., t.muted))
        }
        AuthStatus::WaitingForBrowser { .. } => {
            panel = panel
                .child(label_text(
                    "Complete sign-in with Microsoft in your browser. If a tab didn’t open, use the button below.",
                    14.,
                    400.,
                    t.muted,
                ))
                .child(
                    t.primary("Open default browser", Action::ReopenSignIn)
                        .key("reopen-sign-in"),
                )
                .child(t.button("Cancel", Action::CancelSignIn))
        }
        AuthStatus::DeviceCode { url, code } => {
            panel = panel
                .child(label_text(
                    "Enter this code on the Microsoft sign-in page.",
                    14.,
                    400.,
                    t.muted,
                ))
                .child(label_text(code, 24., 600., t.fg).selectable(true))
                .child(t.button("Copy code", Action::CopyText(code.clone())))
                .child(t.primary("Open Microsoft", Action::OpenUrl(url.clone())))
                .child(t.button("Cancel", Action::CancelSignIn))
        }
        _ => {
            if let AuthStatus::Failed(reason) | AuthStatus::Expired { reason, .. } = &a.auth {
                panel = panel.child(label_text(reason, 13., 400., t.muted));
            }
            if !a.settings.has_app_registration() {
                panel = panel
                    .child(label_text(
                        "Connect your Microsoft Entra app registration to use Teams in Wren.",
                        14.,
                        400.,
                        t.muted,
                    ))
                    .child(t.field(s, "client", "Application (client) ID", |f| &mut f.client))
                    .child(t.field(s, "tenant", "Tenant ID or organizations", |f| &mut f.tenant))
                    .child(t.primary(
                        "Save registration",
                        Action::SaveAppRegistration {
                            client_id: s.fields.client.text.clone(),
                            tenant: s.fields.tenant.text.clone(),
                        },
                    ));
            } else {
                panel = panel
                    .child(label_text(
                        "Sign in with your work or school account.",
                        14.,
                        400.,
                        t.muted,
                    ))
                    .child(
                        t.primary("Sign in with Microsoft", Action::SignIn)
                            .key("sign-in"),
                    )
                    .child(t.button("Use a device code", Action::SignInWithCode));
            }
            if a.adding_from().is_some() {
                panel = panel.child(t.button("Back to my account", Action::CancelAddAccount));
            } else {
                panel = panel.child(t.button("Explore the offline demo", Action::StartDemo));
            }
        }
    }
    col().w_full().h_full().center().child(panel)
}
pub(super) fn overlay(s: &State, t: Theme, overlay: &Overlay, width: f32, height: f32) -> El {
    let (title, body) = match overlay {
        Overlay::Settings => ("Settings", settings(s, t, width)),
        Overlay::Switcher => ("Search messages", search(s, t, false)),
        Overlay::NewChat => ("New chat", search(s, t, true)),
        Overlay::StatusMessage => (
            "Status message",
            col()
                .gap(12.)
                .child(t.field(s, "status", "What’s on your mind?", |f| &mut f.status))
                .child(t.primary(
                    "Save",
                    Action::SetStatusMessage(s.fields.status.text.clone()),
                )),
        ),
        Overlay::Shortcuts => {
            let shortcuts = [
                ("Search", "⌘ K"),
                (
                    "Toggle sidebar",
                    if cfg!(target_os = "macos") {
                        "⌘ B"
                    } else {
                        "Ctrl B"
                    },
                ),
                ("New chat", "⌘ N"),
                ("Settings", "⌘ ,"),
                ("Refresh", "⌘ R"),
                ("Send message", "Enter"),
                ("New line", "Shift + Enter"),
                #[cfg(target_os = "macos")]
                ("Toggle full screen", "⌃ ⌘ F"),
                ("Dismiss", "Esc"),
            ];
            let items = shortcuts.into_iter().map(|(name, key)| {
                row()
                    .justify_between()
                    .child(line(name, 14., 400., t.fg))
                    .child(line(key, 13., 500., t.muted))
            });
            ("Keyboard shortcuts", col().gap(10.).children(items))
        }
        Overlay::Consent(scope) => {
            let reason = format!(
                "Wren will request {scope} for this account. Microsoft will open in your browser."
            );
            let actions = row()
                .gap(8.)
                .child(t.primary("Continue in browser", Action::RequestScope(scope)))
                .child(t.button("Not now", Action::CloseOverlay));
            let review = t
                .control("Review all permissions")
                .child(line("Review all permissions", 13., 500., t.accent))
                .on_press(|s: &mut State| s.permissions());
            (
                "Microsoft permission",
                col()
                    .gap(16.)
                    .child(label_text(auth::scope_reason(scope), 15., 500., t.fg))
                    .child(label_text(reason, 13., 400., t.muted))
                    .child(actions)
                    .child(review),
            )
        }
        Overlay::ImagePreview(uri) => (
            "Image",
            s.ctx
                .image(uri)
                .unwrap_or_else(|| label_text("Image unavailable", 14., 400., t.muted))
                .w_full()
                .h((height - 164.).max(80.)),
        ),
        Overlay::JoinOnPhone(url) => (
            "Join on your phone",
            col()
                .center()
                .gap(14.)
                .child(qr(url))
                .child(t.button("Copy meeting link", Action::CopyText(url.clone()))),
        ),
    };
    let big = matches!(
        overlay,
        Overlay::Settings | Overlay::Switcher | Overlay::NewChat
    );
    let w = (width - 32.).min(if matches!(overlay, Overlay::ImagePreview(_)) {
        960.
    } else if big {
        610.
    } else {
        460.
    });
    let mut card = col()
        .key("dialog")
        .w(w)
        .max_h(height - 32.)
        .gap(16.)
        .padding(20.)
        .radius(15.)
        .fill(t.field)
        .border(1., t.line)
        .role("dialog")
        .label(title)
        .modal(true, |s: &mut State| s.action(Action::CloseOverlay))
        .child(
            row()
                .center_y()
                .gap(10.)
                .child(label_text(title, 18., 600., t.fg))
                .child(space())
                .child(
                    t.tool(&X, "Close", Action::CloseOverlay)
                        .key("close-dialog"),
                ),
        );
    if big {
        card = card.h((height - 40.).min(600.));
    }
    card = card.child(body);
    if let Some(menu) = pickers::status_menu(s, t) {
        card = card
            .child(
                el().anchored_backdrop("availability")
                    .size(width, height)
                    .on_press(|s: &mut State| s.status_choice = None),
            )
            .child(menu);
    }
    el().absolute(0., 0.)
        .size(width, height)
        .center()
        .fill(Color::BLACK.alpha(0.65))
        .child(card)
}
fn qr(url: &str) -> El {
    let Ok(code) = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium) else {
        return el();
    };
    let dim = (code.size() + 8) * 4;
    let mut data = Vec::with_capacity((dim * dim * 4) as usize);
    for y in 0..dim {
        for x in 0..dim {
            let v = if code.get_module(x / 4 - 4, y / 4 - 4) {
                0
            } else {
                255
            };
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    el().size(240., 240.).pixels_fit(
        &rune::Pixels::from_rgba(dim as u32, dim as u32, data),
        rune::SurfaceFit::Fit,
    )
}
fn search(s: &State, t: Theme, new: bool) -> El {
    let q = &s.fields.query.text;
    let a = &s.app;
    let mut panel = col().grow(1.).h(0.).gap(12.).child(
        row()
            .gap(8.)
            .child(
                t.field(
                    s,
                    "query",
                    if new {
                        "Name or email"
                    } else {
                        "Search chats and messages"
                    },
                    |f| &mut f.query,
                )
                .grow(1.)
                .w(0.),
            )
            .child(t.primary(
                "Search",
                if new {
                    Action::SearchPeople(q.clone())
                } else {
                    Action::SearchMessages(q.clone())
                },
            )),
    );
    let mut list = scroller("results").gap(5.);
    if new {
        for m in &a.new_chat.picked {
            let id = m.user_id.clone();
            panel = panel.child(
                t.control("Remove person")
                    .child(line(&m.display_name, 13., 500., t.fg))
                    .child(glyph(&X, 14., t.muted))
                    .on_press(move |s: &mut State| {
                        s.app.new_chat.picked.retain(|p| p.user_id != id)
                    }),
            );
        }
        let query = q.to_lowercase();
        let mut seen = std::collections::HashSet::new();
        for m in a
            .people
            .results
            .iter()
            .chain(a.directory().iter())
            .filter(|m| {
                m.user_id != a.me()
                    && seen.insert(m.user_id.clone())
                    && !a.new_chat.picked.iter().any(|p| p.user_id == m.user_id)
                    && (m.display_name.to_lowercase().contains(&query)
                        || m.email
                            .as_deref()
                            .is_some_and(|email| email.to_lowercase().contains(&query)))
            })
            .take(80)
        {
            let person = m.clone();
            list = list.child(
                t.control(&m.display_name)
                    .h(44.)
                    .px(8.)
                    .child(t.avatar(s, &m.display_name, Some(&m.user_id), 30.))
                    .child(line(&m.display_name, 14., 500., t.fg))
                    .child(space())
                    .child(glyph(&PLUS, 16., t.muted))
                    .on_press(move |s: &mut State| {
                        s.app.new_chat.picked.push(person.clone());
                        s.fields.query = TextEdit::default();
                    }),
            );
        }
        panel = panel.child(list);
        if a.new_chat.picked.len() > 1 {
            panel = panel.child(t.field(s, "topic", "Group name (optional)", |f| &mut f.topic));
        }
        if !a.new_chat.picked.is_empty() {
            panel = panel.child(t.primary(
                "Start chat",
                Action::CreateChat {
                    members: a.new_chat.picked.clone(),
                    topic: (!s.fields.topic.text.is_empty()).then(|| s.fields.topic.text.clone()),
                },
            ));
        }
        return panel;
    }
    for hit in a.switcher.hits.iter().chain(&a.switcher.remote_hits) {
        let action = Action::OpenMessage {
            conversation: hit.conversation.clone(),
            message: hit.message_id.clone(),
        };
        list = list.child(
            col()
                .padding(10.)
                .radius(8.)
                .gap(4.)
                .hover_fill(t.hover)
                .child(line(&hit.author, 13., 600., t.fg))
                .child(line(&hit.snippet, 13., 400., t.muted))
                .on_press(move |s: &mut State| s.action(action.clone())),
        );
    }
    for chat in a
        .chats
        .iter()
        .filter(|c| !c.hidden && crate::chat_filter::matches_filter(c, q, a.me()))
        .take(40)
    {
        let id = chat.id.clone();
        list = list.child(
            t.control(&chat.title(a.me()))
                .h(40.)
                .px(8.)
                .child(glyph(&MESSAGE_CIRCLE, 16., t.muted))
                .child(line(chat.title(a.me()), 14., 500., t.fg))
                .child(space())
                .on_press(move |s: &mut State| {
                    s.action(Action::CloseOverlay);
                    s.action(Action::OpenConversation(ConversationId::Chat(id.clone())));
                }),
        );
    }
    panel.child(list)
}
fn settings(s: &State, t: Theme, width: f32) -> El {
    let mut tabs = row().gap(3.);
    for (page, name) in [
        (Page::Account, "Account"),
        (Page::Permissions, "Permissions"),
        (Page::Preferences, "Preferences"),
        (Page::Calls, "Calls"),
    ] {
        tabs = tabs.child(
            t.control(name)
                .key(format!("settings-{name}"))
                .px(if width < 440. { 4. } else { 9. })
                .fill(if page == s.page { t.active } else { t.field })
                .child(line(name, 12., 500., t.fg))
                .on_press(move |s: &mut State| {
                    s.page = page;
                    s.status_choice = None;
                    s.confirm = None;
                }),
        );
    }
    let a = &s.app;
    let mut list = scroller(match s.page {
        Page::Account => "account-options",
        Page::Permissions => "permission-options",
        Page::Preferences => "preferences",
        Page::Calls => "call-options",
    })
    .gap(12.);
    match s.page {
        Page::Permissions => {
            let missing = auth::OPTIONAL_SCOPES
                .iter()
                .filter(|&&v| !auth::needs_admin(v) && !a.has_scope(v))
                .count();
            list = list.child(label_text(
                if a.demo {
                    "Offline demo · No Microsoft account is connected."
                } else {
                    "Microsoft Graph access for this account"
                },
                14.,
                500.,
                t.fg,
            ));
            if missing > 0 {
                let help = if a.has_scope(auth::CHANNEL_READ_SCOPE)
                    && a.has_scope(auth::CHANNEL_MEMBERS_SCOPE)
                {
                    "Request the remaining permissions in one sign-in. If you already asked your administrator, wait for approval before trying again."
                } else {
                    "Request the remaining permissions in one sign-in. Channel permissions need separate administrator approval."
                };
                list = list.child(label_text(help, 13., 400., t.muted)).child(
                    row().child(
                        t.primary("Request remaining permissions", Action::RequestUserScopes)
                            .key("grant-remaining"),
                    ),
                );
            }
            for &scope in auth::OPTIONAL_SCOPES {
                let granted = a.has_scope(scope);
                let name = match scope {
                    auth::CHAT_CREATE_SCOPE => "New chats",
                    auth::FILES_SCOPE => "File sharing",
                    auth::ONLINE_MEETINGS_SCOPE => "Meeting chats",
                    auth::PRESENCE_WRITE_SCOPE => "Availability and status",
                    auth::CHANNEL_MEMBERS_SCOPE => "Channel mentions",
                    _ => "Channel messages",
                };
                list = list
                    .child(
                        row()
                            .center_y()
                            .gap(10.)
                            .py(5.)
                            .child(
                                col()
                                    .w(0.)
                                    .grow(1.)
                                    .gap(4.)
                                    .child(line(name, 14., 500., t.fg))
                                    .child(line(scope, 12., 400., t.muted)),
                            )
                            .child(if granted {
                                row()
                                    .center_y()
                                    .gap(6.)
                                    .child(glyph(&CHECK, 16., t.accent))
                                    .child(line(
                                        if a.demo { "Demo" } else { "Granted" },
                                        13.,
                                        500.,
                                        t.accent,
                                    ))
                            } else {
                                t.control("Review permission")
                                    .px(8.)
                                    .fill(t.active)
                                    .child(line(
                                        if auth::needs_admin(scope) {
                                            "Admin approval"
                                        } else {
                                            "Request"
                                        },
                                        13.,
                                        500.,
                                        t.fg,
                                    ))
                                    .child(glyph(&CHEVRON_RIGHT, 14., t.muted))
                                    .on_press(move |s: &mut State| {
                                        s.app.overlay = Some(Overlay::Consent(scope))
                                    })
                            }),
                    )
                    .child(divider(t));
            }
            list = list.child(label_text("Sign-in permissions", 14., 600., t.fg));
            for &scope in auth::SIGN_IN_SCOPES.iter().filter(|v| v.contains('.')) {
                list = list.child(
                    row()
                        .justify_between()
                        .child(line(scope, 13., 400., t.muted))
                        .child(line(
                            if a.demo {
                                "Demo"
                            } else if a.has_scope(scope) {
                                "Granted"
                            } else {
                                "Missing"
                            },
                            12.,
                            500.,
                            t.fg,
                        )),
                );
            }
        }
        Page::Account => {
            for (index, account) in a.accounts.iter().enumerate() {
                list = list.child(
                    row()
                        .center_y()
                        .gap(12.)
                        .padding(8.)
                        .radius(8.)
                        .hover_fill(t.hover)
                        .child(t.avatar(s, &account.label(), None, 36.))
                        .child(
                            col()
                                .grow(1.)
                                .w(0.)
                                .gap(3.)
                                .child(line(account.label(), 14., 500., t.fg))
                                .child(line(account.username(), 13., 400., t.muted)),
                        )
                        .children((a.active == index).then(|| glyph(&CHECK, 16., t.accent)))
                        .on_press(move |s: &mut State| s.action(Action::SwitchAccount(index))),
                );
            }
            list = list
                .child(
                    row().child(
                        t.button("Add account", Action::AddAccount)
                            .border(1., t.line),
                    ),
                )
                .child(divider(t))
                .child(pickers::availability(s, t))
                .child(
                    row()
                        .center_y()
                        .gap(10.)
                        .child(line("Status message", 13., 500., t.fg).grow(1.))
                        .child(
                            t.button("Set message", Action::OpenStatusMessage)
                                .border(1., t.line),
                        ),
                )
                .child(divider(t));
            let (label, action) = if a.demo {
                ("Leave demo", Some(Action::LeaveDemo))
            } else if s.confirm.as_deref() == Some("sign-out") {
                ("Sign out and clear local cache", Some(Action::SignOut))
            } else {
                ("Sign out", None)
            };
            list = list.child(
                row().child(
                    t.control(label)
                        .px(8.)
                        .child(glyph(&LOG_OUT, 15., t.muted))
                        .child(line(label, 13., 500., t.fg))
                        .on_press(move |s: &mut State| {
                            if let Some(action) = &action {
                                s.action(action.clone())
                            } else {
                                s.confirm = Some("sign-out".into())
                            }
                        }),
                ),
            );
        }
        Page::Preferences => {
            let prefs = &a.settings;
            list = list.child(line("Appearance", 14., 600., t.fg)).child(
                row().gap(6.).children(
                    [
                        ("System", ThemeChoice::System),
                        ("Dark", ThemeChoice::Dark),
                        ("Light", ThemeChoice::Light),
                    ]
                    .into_iter()
                    .map(|(name, choice)| {
                        t.button(name, Action::SetTheme(choice.clone())).fill(
                            if choice == prefs.theme {
                                t.active
                            } else {
                                t.field
                            },
                        )
                    }),
                ),
            );
            for (name, on, action) in [
                (
                    "Desktop notifications",
                    prefs.notifications,
                    Action::SetNotifications(!prefs.notifications),
                ),
                (
                    "Keep running when closed",
                    prefs.keep_running,
                    Action::SetKeepRunning(!prefs.keep_running),
                ),
                (
                    "Keep my presence active",
                    prefs.presence_session,
                    Action::SetPresenceSession(!prefs.presence_session),
                ),
                (
                    "Automatic updates",
                    prefs.automatic_updates,
                    Action::SetAutomaticUpdates(!prefs.automatic_updates),
                ),
            ] {
                list = list.child(
                    row()
                        .center_y()
                        .justify_between()
                        .child(line(name, 13., 500., t.fg))
                        .child(
                            t.button(if on { "On" } else { "Off" }, action)
                                .fill(t.active),
                        ),
                );
            }
            list = list
                .child(divider(t))
                .child(line("Push notifications", 14., 600., t.fg))
                .child(t.field(s, "relay", "Optional relay URL", |f| &mut f.relay))
                .child(
                    row()
                        .child(
                            t.button("Save relay", Action::SetRelay(s.fields.relay.text.clone())),
                        )
                        .child(t.button("Keyboard shortcuts", Action::OpenShortcuts)),
                );
            use crate::updates::Status;
            let update = match &a.update {
                Status::Ready(_) => t.button("Install and restart", Action::InstallUpdate),
                Status::Available { reason: None, .. } => {
                    t.button("Download update", Action::DownloadUpdate)
                }
                Status::Available {
                    reason: Some(reason),
                    ..
                } => label_text(reason, 13., 400., t.muted),
                Status::Failed(reason) => label_text(*reason, 13., 400., t.muted),
                Status::Checking | Status::Downloading { .. } | Status::Installing => {
                    line("Updating…", 13., 400., t.muted)
                }
                Status::Current => line("Up to date", 13., 400., t.muted),
                Status::Idle => t.button("Check for updates", Action::CheckUpdate),
            };
            list = list.child(
                row()
                    .center_y()
                    .gap(8.)
                    .child(glyph(&DOWNLOAD, 16., t.muted))
                    .child(line(
                        concat!("Wren ", env!("CARGO_PKG_VERSION")),
                        13.,
                        500.,
                        t.fg,
                    ))
                    .child(update),
            );
        }
        Page::Calls => {
            let prefs = &a.settings.calls;
            use crate::calling::CallsOpenIn;
            let mut options = col()
                .role("radiogroup")
                .label("Open calls in")
                .padding(4.)
                .radius(11.)
                .border(1., t.line)
                .gap(2.);
            for kind in CallsOpenIn::ALL {
                let (name, detail, key) = match kind {
                    CallsOpenIn::AppWindow => (
                        "Dedicated window",
                        "Teams on the web in Edge or Chrome",
                        "calls-window",
                    ),
                    CallsOpenIn::Browser => (
                        "Default browser",
                        "Teams on the web in a browser tab",
                        "calls-browser",
                    ),
                    CallsOpenIn::TeamsApp => (
                        "Microsoft Teams",
                        "Open the installed desktop app",
                        "calls-app",
                    ),
                };
                let selected = prefs.open_in == kind;
                let radio = el()
                    .size(16., 16.)
                    .radius(8.)
                    .center()
                    .border(1.5, if selected { t.accent } else { t.muted })
                    .children(selected.then(|| el().size(8., 8.).radius(4.).fill(t.accent)));
                options = options.child(
                    row()
                        .key(key)
                        .role("radio")
                        .label(name)
                        .checked(selected)
                        .focusable(true)
                        .center_y()
                        .gap(12.)
                        .px(12.)
                        .py(10.)
                        .radius(8.)
                        .fill(if selected { t.active } else { t.field })
                        .hover_fill(if selected { t.active } else { t.hover })
                        .child(radio)
                        .child(
                            col()
                                .w(0.)
                                .grow(1.)
                                .gap(3.)
                                .child(line(name, 14., 500., t.fg))
                                .child(label_text(detail, 12., 400., t.muted)),
                        )
                        .on_press(move |s: &mut State| {
                            let mut calls = s.app.settings.calls.clone();
                            calls.open_in = kind;
                            s.action(Action::SetCallSettings(calls));
                        }),
                );
            }
            let mut dock = prefs.clone();
            dock.dock = !prefs.dock;
            let mut profiles = prefs.clone();
            profiles.profile_per_account = !profiles.profile_per_account;
            list = list
                .child(line("Open calls in", 14., 600., t.fg))
                .child(options)
                .child(
                    switch(
                        t,
                        "Dock Wren beside calls",
                        prefs.dock,
                        Action::SetCallSettings(dock),
                    )
                    .key("dock-calls"),
                )
                .child(
                    switch(
                        t,
                        "Separate browser profile per account",
                        prefs.profile_per_account,
                        Action::SetCallSettings(profiles),
                    )
                    .key("call-profiles"),
                )
                .child(divider(t))
                .child(
                    row().child(
                        t.control("Open Teams on the web")
                            .px(8.)
                            .child(line("Open Teams on the web", 13., 500., t.accent))
                            .child(glyph(&EXTERNAL_LINK, 15., t.accent))
                            .on_press(|s: &mut State| s.action(Action::PrepareTeamsWeb)),
                    ),
                );
        }
    }
    col()
        .grow(1.)
        .h(0.)
        .gap(14.)
        .child(tabs)
        .child(divider(t))
        .child(list)
}

fn switch(t: Theme, label: &'static str, on: bool, action: Action) -> El {
    let track = row()
        .size(34., 20.)
        .center_y()
        .radius(10.)
        .px(3.)
        .fill(if on { t.accent } else { t.muted.alpha(0.45) })
        .children(on.then(space))
        .child(
            el().size(14., 14.)
                .radius(7.)
                .fill(if on { t.on_accent } else { Color::WHITE }),
        );
    row()
        .role("switch")
        .label(label)
        .checked(on)
        .focusable(true)
        .center_y()
        .gap(12.)
        .px(6.)
        .py(5.)
        .radius(6.)
        .hover_fill(t.hover)
        .child(label_text(label, 13., 500., t.fg).w(0.).grow(1.))
        .child(track)
        .on_press(move |s: &mut State| s.action(action.clone()))
}
