use super::*;
pub(super) fn sidebar(s: &State, t: Theme, width: f32, inset: f32) -> El {
    let a = &s.app;
    let mut nav = row().w_full().gap(3.);
    for (section, i, name) in [
        (Section::Chats, &MESSAGE_CIRCLE, "Chats"),
        (Section::Teams, &USERS, "Teams"),
        (Section::Calendar, &CALENDAR, "Calendar"),
        (Section::Calls, &PHONE, "Calls"),
    ] {
        let active = section == a.section;
        let ink = if active { t.fg } else { t.muted };
        nav = nav.child(
            col()
                .key(name)
                .role("button")
                .focusable(true)
                .label(name)
                .w(0.)
                .grow(1.)
                .h(58.)
                .center()
                .gap(6.)
                .radius(9.)
                .fill(if active { t.active } else { t.rail })
                .hover_fill(t.hover)
                .child(glyph(i, 18., if active { t.accent } else { ink }))
                .child(line(name, 11., 500., ink))
                .on_press(move |s: &mut State| s.action(Action::Navigate(section))),
        );
    }
    let head = col()
        .px(14.)
        .py(12.)
        .gap(14.)
        .child(
            row()
                .center_y()
                .h(34.)
                .window_drag()
                .motion(rune::Spring::NONE)
                .pl(inset)
                .gap(8.)
                .child(icon(&WREN, 28.).key("wren-logo"))
                .child(line("Wren", 15., 600., t.fg).key("wren-title"))
                .child(space())
                .child(
                    t.tool(&SEARCH, "Search messages", Action::OpenSwitcher)
                        .key("search"),
                )
                .child(
                    t.tool(&SQUARE_PEN, "New chat", Action::OpenNewChat)
                        .key("new-chat"),
                ),
        )
        .child(nav);
    let list = match a.section {
        Section::Chats => chats(s, t),
        Section::Teams => teams(s, t),
        Section::Calendar => calendar(s, t),
        Section::Calls => calls(s, t),
    };
    col()
        .key("sidebar")
        .w(width)
        .h_full()
        .fill(t.rail)
        .child(head)
        .child(list)
        .child(divider(t))
        .child(
            row()
                .center_y()
                .px(14.)
                .h(68.)
                .gap(10.)
                .on_press(|s: &mut State| s.action(Action::OpenSettings))
                .child(t.avatar(s, &a.label(), Some(a.me()), 34.))
                .child(
                    col()
                        .w(0.)
                        .grow(1.)
                        .gap(3.)
                        .child(line(a.label(), 13., 600., t.fg))
                        .child(if a.demo {
                            line("Offline demo", 12., 400., t.muted)
                        } else if let Some(presence) = &a.my_presence {
                            t.presence_line(presence).key("my-status")
                        } else {
                            line(a.username(), 12., 400., t.muted)
                        }),
                )
                .child(t.tool(&REFRESH_CW, "Refresh", Action::Refresh))
                .child(
                    t.tool(&SETTINGS, "Settings", Action::OpenSettings)
                        .key("settings"),
                ),
        )
}
fn chats(s: &State, t: Theme) -> El {
    let mut tabs = row().gap(3.).center_y();
    for (tab, name) in [
        (Tab::All, "All"),
        (Tab::Unread, "Unread"),
        (Tab::Groups, "Groups"),
    ] {
        let active = s.app.chat_tab == tab;
        tabs = tabs.child(
            t.control(name)
                .key(name)
                .h(28.)
                .px(11.)
                .fill(if active { t.active } else { t.rail })
                .child(line(name, 12., 500., if active { t.fg } else { t.muted }))
                .on_press(move |s: &mut State| {
                    s.app.chat_tab = tab;
                    s.index();
                }),
        );
    }
    let rows = col()
        .w_full()
        .key("chat-rows")
        .gap(2.)
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            s.chat_indices.len(),
            64.,
            |s: &State, n| format!("c-{}", s.app.chats[s.chat_indices[n]].id).into(),
            move |s: &State, n| chat_row(s, t, &s.app.chats[s.chat_indices[n]]),
        );
    col()
        .grow(1.)
        .h(0.)
        .child(
            col()
                .px(14.)
                .py(8.)
                .gap(10.)
                .child(t.field(s, "filter", "Filter chats", |f| &mut f.filter))
                .child(tabs),
        )
        .child(
            scroller("chat-list").px(8.).child(rows).children(
                s.chat_indices
                    .is_empty()
                    .then(|| label_text("No matching chats", 13., 400., t.muted).padding(14.)),
            ),
        )
}
fn chat_row(s: &State, t: Theme, c: &Chat) -> El {
    let a = &s.app;
    let title = c.title(a.me());
    let id = ConversationId::Chat(c.id.clone());
    let active = a.open.as_ref() == Some(&id);
    let unread = c.is_unread(a.me());
    let preview = c
        .preview
        .as_ref()
        .map(|p| p.text.replace('\n', " "))
        .unwrap_or_default();
    row()
        .w_full()
        .h(64.)
        .radius(9.)
        .px(11.)
        .center_y()
        .gap(11.)
        .role("button")
        .label(&title)
        .focusable(true)
        .fill(if active { t.active } else { t.rail })
        .hover_fill(t.hover)
        .child(t.person_avatar(s, &title, c.peer(a.me()).map(|m| m.user_id.as_str()), 38.))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(5.)
                .child(
                    row()
                        .gap(7.)
                        .center_y()
                        .child(
                            line(title, 14., if unread { 600. } else { 500. }, t.fg)
                                .w(0.)
                                .grow(1.),
                        )
                        .child(line(
                            time::short_label(c.activity(), s.current_day),
                            11.,
                            400.,
                            if unread { t.accent } else { t.muted },
                        )),
                )
                .child(
                    row()
                        .center_y()
                        .gap(7.)
                        .child(
                            line(preview, 13., 400., if unread { t.fg } else { t.muted })
                                .w(0.)
                                .grow(1.),
                        )
                        .children(unread.then(|| el().size(7., 7.).radius(4.).fill(t.accent))),
                ),
        )
        .on_press(move |s: &mut State| s.action(Action::OpenConversation(id.clone())))
}
fn teams(s: &State, t: Theme) -> El {
    let mut list = scroller("teams").px(10.).gap(4.);
    for team in &s.app.teams {
        let id = team.id.clone();
        let expanded = s.app.expanded_teams.contains(&id);
        list = list.child(
            row()
                .h(40.)
                .center_y()
                .gap(9.)
                .px(10.)
                .hover_fill(t.hover)
                .radius(7.)
                .child(glyph(&USERS, 16., t.muted))
                .child(line(&team.name, 14., 600., t.fg).grow(1.))
                .on_press(move |s: &mut State| s.action(Action::ToggleTeam(id.clone()))),
        );
        if expanded && let Some(items) = s.app.channels.get(&team.id) {
            for c in items {
                let id = ConversationId::Channel {
                    team: team.id.clone(),
                    channel: c.id.clone(),
                };
                list = list.child(
                    row()
                        .h(36.)
                        .px(22.)
                        .center_y()
                        .radius(7.)
                        .gap(8.)
                        .fill(if s.app.open.as_ref() == Some(&id) {
                            t.active
                        } else {
                            t.rail
                        })
                        .hover_fill(t.hover)
                        .child(glyph(&HASH, 15., t.muted))
                        .child(line(&c.name, 13., 400., t.fg))
                        .on_press(move |s: &mut State| {
                            s.action(Action::OpenConversation(id.clone()))
                        }),
                );
            }
        }
    }
    list
}
fn calendar(s: &State, t: Theme) -> El {
    let mut list = scroller("calendar").px(10.).gap(5.);
    let mut day = None;
    for m in &s.app.meetings {
        if day != Some(time::day_key(m.start)) {
            day = Some(time::day_key(m.start));
            list = list.child(
                line(time::day_label(m.start, s.current_day), 12., 500., t.muted).padding(10.),
            );
        }
        let id = m.id.clone();
        list = list.child(
            col()
                .radius(8.)
                .padding(11.)
                .gap(5.)
                .hover_fill(t.hover)
                .fill(if s.app.selected_meeting.as_ref() == Some(&id) {
                    t.active
                } else {
                    t.field
                })
                .child(line(&m.subject, 14., 500., t.fg))
                .child(line(
                    time::span_label(m.start, m.end, m.all_day),
                    12.,
                    400.,
                    t.muted,
                ))
                .on_press(move |s: &mut State| s.app.selected_meeting = Some(id.clone()))
                .children(
                    m.join_url
                        .as_ref()
                        .filter(|_| !m.cancelled)
                        .map(|url| t.button("Join", Action::JoinMeeting(url.clone()))),
                ),
        );
    }
    list
}
fn calls(s: &State, t: Theme) -> El {
    let mut list = scroller("calls")
        .px(12.)
        .gap(4.)
        .child(line("People", 14., 600., t.fg).padding(10.));
    for m in s
        .app
        .directory()
        .into_iter()
        .filter(|m| m.user_id != s.app.me())
    {
        let Some(email) = m.email else { continue };
        list = list.child(
            row()
                .h(48.)
                .center_y()
                .gap(9.)
                .child(t.person_avatar(s, &m.display_name, Some(&m.user_id), 30.))
                .child(line(m.display_name, 13., 500., t.fg).w(0.).grow(1.))
                .child(t.tool(
                    &PHONE,
                    "Voice call",
                    Action::StartCall {
                        users: vec![email.clone()],
                        video: false,
                    },
                ))
                .child(t.tool(
                    &VIDEO,
                    "Video call",
                    Action::StartCall {
                        users: vec![email],
                        video: true,
                    },
                )),
        );
    }
    list
}
fn show_sidebar(t: Theme) -> El {
    t.control("Show sidebar")
        .key("show-sidebar")
        .w(32.)
        .child(glyph(&PANEL_LEFT, 17., t.muted))
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.sidebar_hidden = false;
            tx.instant();
        })
}

pub(super) fn content(s: &State, t: Theme, width: f32, leading_inset: Option<f32>) -> El {
    let mut pane = col().key("content").w(0.).grow(1.).h_full();
    if s.app.open.is_none()
        && let Some(inset) = leading_inset
    {
        pane = pane.child(
            row()
                .h(58.)
                .pl(inset + 12.)
                .center_y()
                .window_drag()
                .child(show_sidebar(t)),
        );
    }
    if let Some(id) = &s.app.open {
        pane = pane.child(conversation(s, t, id, width, leading_inset));
    } else if s.app.section == Section::Calendar
        && let Some(m) = s
            .app
            .meetings
            .iter()
            .find(|m| Some(&m.id) == s.app.selected_meeting.as_ref())
            .or_else(|| s.app.meetings.first())
    {
        pane = pane.child(
            col()
                .grow(1.)
                .padding(36.)
                .gap(16.)
                .child(label_text(
                    time::day_label(m.start, s.current_day),
                    13.,
                    500.,
                    t.accent,
                ))
                .child(label_text(&m.subject, 24., 600., t.fg))
                .child(label_text(
                    time::span_label(m.start, m.end, m.all_day),
                    15.,
                    400.,
                    t.fg,
                ))
                .children(
                    [&m.organizer, &m.location, &m.preview]
                        .into_iter()
                        .flatten()
                        .map(|v| label_text(v, 14., 400., t.muted)),
                )
                .child(
                    row()
                        .gap(8.)
                        .children(
                            m.join_url
                                .as_ref()
                                .filter(|_| !m.cancelled)
                                .map(|u| t.primary("Join meeting", Action::JoinMeeting(u.clone()))),
                        )
                        .children(
                            m.web_link
                                .as_ref()
                                .map(|u| t.button("Open in calendar", Action::OpenUrl(u.clone()))),
                        ),
                ),
        );
    } else {
        let (i, title) = match s.app.section {
            Section::Calls => (&PHONE, "Call someone from your list"),
            Section::Teams => (&HASH, "Select a channel"),
            Section::Calendar => (&CALENDAR, "No upcoming meetings"),
            _ => (&MESSAGE_CIRCLE, "Select a chat"),
        };
        pane = pane.child(
            col()
                .grow(1.)
                .center()
                .gap(16.)
                .child(glyph(i, 32., t.muted))
                .child(label_text(title, 18., 500., t.fg))
                .child(if s.app.section == Section::Calls {
                    t.button("Open Teams on the web", Action::PrepareTeamsWeb)
                } else {
                    t.button("Search messages", Action::OpenSwitcher)
                }),
        );
    }
    if let Some(call) = &s.app.call {
        pane = pane.child(
            row()
                .center_y()
                .px(16.)
                .h(54.)
                .gap(8.)
                .fill(t.field)
                .child(line(call.title(), 14., 600., t.fg).grow(1.))
                .children(
                    s.app
                        .can_show_call()
                        .then(|| t.button("Show call", Action::ShowCall)),
                )
                .children(
                    call.is_meeting()
                        .then(|| t.button("Meeting chat", Action::FindMeetingChat)),
                )
                .children(
                    call.join_url()
                        .map(|_| t.button("QR code", Action::JoinOnPhone)),
                )
                .child(t.button("Done", Action::CallDone)),
        );
    }
    pane
}
fn conversation(
    s: &State,
    t: Theme,
    id: &ConversationId,
    width: f32,
    leading_inset: Option<f32>,
) -> El {
    let a = &s.app;
    let title = a.title_of(id);
    let chat = id.chat_id().and_then(|v| a.chat(v));
    let peer = chat.and_then(|c| c.peer(a.me()));
    let sub = if let Some(presence) = peer.and_then(|p| a.presence.get(&p.user_id)) {
        Some(t.presence_line(presence).key("peer-status"))
    } else if let Some(chat) = chat.filter(|c| c.members.len() > 2) {
        Some(line(
            format!("{} members", chat.members.len()),
            12.,
            400.,
            t.muted,
        ))
    } else if let ConversationId::Channel { team, .. } = id {
        a.team(team).map(|v| line(&v.name, 12., 400., t.muted))
    } else {
        None
    };
    let mut head = row()
        .h(72.)
        .window_drag()
        .motion(rune::Spring::NONE)
        .pl(leading_inset.map_or(24., |inset| inset + 12.))
        .pr(if leading_inset.is_some() { 12. } else { 24. })
        .center_y()
        .gap(if width < COMPACT_WIDTH { 6. } else { 12. })
        .children(leading_inset.map(|_| {
            if width < COMPACT_WIDTH {
                t.tool(&ARROW_LEFT, "Back", Action::CloseConversation)
                    .key("back")
            } else {
                show_sidebar(t)
            }
        }))
        .child(t.avatar(s, &title, peer.map(|p| p.user_id.as_str()), 36.))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .gap(3.)
                .child(line(&title, 15., 600., t.fg))
                .children(sub),
        );
    if let Some(chat) = chat {
        let users: Vec<_> = chat
            .members
            .iter()
            .filter(|m| m.user_id != a.me())
            .filter_map(|m| m.email.clone())
            .collect();
        if let Some(url) = &chat.join_url {
            head = head.child(t.button("Join", Action::JoinMeeting(url.clone())));
        } else if !users.is_empty() {
            head = head
                .child(t.tool(
                    &PHONE,
                    "Voice call",
                    Action::StartCall {
                        users: users.clone(),
                        video: false,
                    },
                ))
                .child(t.tool(
                    &VIDEO,
                    "Video call",
                    Action::StartCall { users, video: true },
                ));
        }
    }
    head = head.child(t.tool(&SEARCH, "Search messages", Action::OpenSwitcher));
    let body = col().w_full().h(0.).grow(1.).child(head).child(divider(t));
    if id.is_channel() && !a.has_scope(crate::auth::CHANNEL_READ_SCOPE) {
        return body.child(
            col()
                .grow(1.)
                .center()
                .gap(12.)
                .child(glyph(&LOCK, 22., t.accent))
                .child(label_text(
                    "Reading posts requires administrator approval.",
                    14.,
                    400.,
                    t.fg,
                ))
                .child(t.button(
                    "Request channel access",
                    Action::RequestScope(crate::auth::CHANNEL_READ_SCOPE),
                )),
        );
    }
    let conv = a.conversation(id);
    let count = conv.map_or(0, |c| c.messages.len());
    let first_unread = a.first_unread();
    let messages = col()
        .key("messages")
        // Animate the viewport with the composer, but insert messages at full height.
        .instant_changes()
        // Keep drag selection continuous across rich-text blocks and virtual rows.
        .selection_group(true)
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            count,
            82.,
            |s: &State, n| s.message(n).id.as_str().into(),
            move |s: &State, n| {
                let m = s.message(n);
                let prev = n.checked_sub(1).map(|i| s.message(i));
                let day = prev.is_none_or(|p| time::day_key(p.created) != time::day_key(m.created));
                let unread = first_unread == Some(n);
                let grouped = !day
                    && !unread
                    && prev.is_some_and(|p| {
                        p.author_id == m.author_id
                            && m.created - p.created < 300_000
                            && !p.deleted
                            && !p.system
                            && !m.system
                    });
                let mut item = col().w_full();
                if day || unread {
                    let color = if unread { t.accent.alpha(0.42) } else { t.line };
                    let rule = || el().grow(1.).h(1.).fill(color);
                    let mut divider = row()
                        .h(if day { 46. } else { 28. })
                        .center_y()
                        .gap(12.)
                        .px(24.)
                        .child(rule());
                    if day {
                        let mut date = time::day_label(m.created, s.current_day);
                        if unread {
                            date.push_str("  ·");
                        }
                        divider = divider.child(line(date, 12., 500., t.muted));
                    }
                    if unread {
                        divider = divider.key("unread-divider").child(line(
                            "New messages",
                            12.,
                            600.,
                            t.accent,
                        ));
                    }
                    item = item.child(divider.child(rule()));
                }
                item.child(message(s, t, m, grouped, false))
            },
        )
        .virtual_rows_version((a.active, id, s.revision, first_unread));
    let history = col()
        .key("history")
        .grow(1.)
        .h(0.)
        .w_full()
        .scroll(ScrollSpec::stick_bottom())
        .scroll_anchor()
        .children(
            conv.filter(|c| c.more)
                .map(|_| t.button("Load earlier messages", Action::LoadOlder(id.clone()))),
        )
        .children((count == 0).then(|| {
            label_text(
                if conv.is_some() {
                    "No messages yet"
                } else {
                    "Loading messages…"
                },
                14.,
                400.,
                t.muted,
            )
            .padding(24.)
        }))
        .child(messages);
    body.child(history).child(composer(s, t, id, &title, width))
}
impl State {
    fn message(&self, n: usize) -> &Message {
        &self.app.conversations[self.app.open.as_ref().expect("open chat")].messages[n]
    }
}
fn message(s: &State, t: Theme, m: &Message, grouped: bool, reply: bool) -> El {
    let a = &s.app;
    let id = a.open.as_ref().unwrap();
    let mine = m.is_from(a.me());
    let mid = m.id.clone();
    if m.system {
        return label_text(m.body.to_plain(), 12., 400., t.muted).padding(12.);
    }
    let expanded = id.is_channel()
        && !reply
        && !m.deleted
        && a.conversation(id)
            .is_some_and(|c| c.expanded.contains(&mid));
    let header = (!grouped).then(|| {
        row()
            .center_y()
            .gap(9.)
            .child(line(if mine { "You" } else { &m.author }, 14., 600., t.fg))
            .child(line(time::clock(m.created), 12., 400., t.muted))
            .children(m.edited.then(|| line("edited", 11., 400., t.muted)))
    });
    let mut content = col().w_full().gap(4.);
    if let Some(sub) = &m.subject {
        content = content.child(label_text(sub, 15., 600., t.fg).selectable(true));
    }
    if m.deleted {
        content = content.child(label_text("Message deleted", 13., 400., t.muted));
    } else {
        if !m.body.is_empty() {
            content = content.child(rich(s, t, &m.body));
        }
        for (index, attachment) in m.attachments.iter().enumerate() {
            let card = match &attachment.kind {
                AttachmentKind::Forwarded(forward) => Some(forward_card(s, t, forward)),
                _ if attachment.is_uncached_forward() => {
                    Some(forward_card(s, t, &ForwardedMessage::default()))
                }
                _ => attachments::file_card(t, attachment, m.delivery),
            };
            if let Some(card) = card {
                content = content.child(card.key(format!("attachment-{index}")));
            }
        }
        let mut reactions = row().w_full().flex_wrap().gap(6.).center_y();
        for r in &m.reactions {
            let mine = r.users.iter().any(|id| id == a.me());
            reactions = reactions.child(
                t.button(
                    format!("{}  {}", reaction_emoji(&r.emoji), r.users.len()),
                    Action::React {
                        conversation: id.clone(),
                        message: mid.clone(),
                        emoji: r.emoji.clone(),
                        on: !mine,
                    },
                )
                .h(26.)
                .fill(if mine { t.accent.alpha(0.13) } else { t.field })
                .border(1., if mine { t.accent.alpha(0.5) } else { t.line }),
            );
        }
        if !m.reactions.is_empty() {
            content = content.child(reactions);
        }
        match m.delivery {
            Delivery::Failed => {
                content = content.child(t.button(
                    "Send failed · Retry",
                    Action::RetrySend {
                        conversation: id.clone(),
                        local_id: mid.clone(),
                    },
                ))
            }
            Delivery::Sending => content = content.child(line("Sending…", 12., 400., t.muted)),
            _ => {}
        }
        if id.is_channel() && !reply {
            content = content.child(row().child(t.button(
                if expanded {
                    "Hide replies".into()
                } else if m.replies.is_empty() {
                    "View replies".into()
                } else {
                    format!("{} replies", m.replies.len())
                },
                Action::ToggleThread(mid.clone()),
            )));
        }
    }
    // Keep the check beside the first line of the body, independent of
    // grouping, wrapping and reactions. Reserve its space while sending.
    if mine && !m.deleted {
        content = row().w_full().gap(8.).child(content.w(0.).grow(1.)).child(
            el().size(16., 20.)
                .center()
                .children((m.delivery == Delivery::Sent).then(|| {
                    glyph(&CHECK, 14., t.muted)
                        .key("sent-check")
                        .label("Sent")
                        .help("Sent")
                })),
        );
    }
    let mut tile = row()
        .w_full()
        .gap(12.)
        .pl(if reply { 4. } else { 24. })
        .pr(if reply { 0. } else { 24. })
        .py(if grouped { 3. } else { 10. })
        .hover_fill(t.field)
        .child(if grouped {
            el().size(36., 20.)
        } else {
            t.person_avatar(s, &m.author, m.author_id.as_deref(), 36.)
        })
        .child(col().w(0.).grow(1.).gap(4.).children(header).child(content));
    if !m.deleted {
        let focus_id = mid.clone();
        let hover_id = mid;
        tile = tile
            .focusable(true)
            .keyboard_focus_only()
            .on_hover_change(move |s: &mut State, over, _| s.show_actions(&hover_id, over))
            .on_focus_within_change(move |s: &mut State, focused, _| {
                s.show_actions(&focus_id, focused)
            });
        if s.action_message.as_ref() == Some(&m.id) {
            // Anchor on the right so Rune clamps the toolbar vertically inside
            // the scroll viewport even when a long message begins offscreen.
            tile = tile
                .child(el().key("action-anchor").size(1., 1.).pin(
                    None,
                    Some(if grouped { -32. } else { -28. }),
                    Some(12.),
                    None,
                ))
                .child(message_actions(s, t, m));
        }
    }
    // A reply owns its own hover target, outside its parent's hit area.
    if expanded {
        return col().w_full().child(tile).child(
            col().w_full().pl(72.).pr(24.).gap(4.).children(
                m.replies
                    .iter()
                    .map(|reply| message(s, t, reply, false, true).key(reply.id.clone())),
            ),
        );
    }
    tile
}

impl State {
    fn show_actions(&mut self, id: &str, show: bool) {
        if self.app.overlay.is_some() || self.reaction_picker.is_some() {
            return;
        }
        let current = self.action_message.as_deref() == Some(id);
        if current != show {
            self.action_message = show.then(|| id.to_owned());
            self.confirm = None;
        }
    }
}

fn message_actions(s: &State, t: Theme, m: &Message) -> El {
    let a = &s.app;
    let id = a.open.as_ref().unwrap();
    let copy_id = m.id.clone();
    let reply_id = m
        .reply_to
        .as_ref()
        .filter(|_| id.is_channel())
        .unwrap_or(&m.id);
    let mut bar = row()
        .key("message-actions")
        .role("toolbar")
        .hit()
        .label("Message actions")
        .anchored("action-anchor", rune::Side::Left, rune::Align::Start, 0.)
        .anchored_in("history")
        .anchored_margin(4.)
        .instant_changes()
        .center_y()
        .padding(3.)
        .gap(1.)
        .radius(11.)
        .fill(t.field)
        .border(1., t.line)
        .shadow(4., 12., Color::BLACK.alpha(0.20))
        .children(QUICK_REACTIONS.into_iter().map(|emoji| {
            pickers::reaction_button(t, emoji, pickers::has_reaction(s, m, emoji)).size(28., 30.)
        }))
        .child(
            t.control("More reactions")
                .key("more-reactions")
                .help("More reactions")
                .help_side(rune::Side::Top)
                .size(30., 30.)
                .child(glyph(&SMILE_PLUS, 19., t.accent))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.confirm = None;
                    s.reaction_picker = Some(pickers::ReactionPicker::new());
                    tx.focus("reaction-search", false);
                }),
        )
        .child(row().w(9.).center().child(el().w(1.).h(18.).fill(t.line)))
        .child(
            t.tool(&REPLY, "Reply", Action::StartReply(reply_id.clone()))
                .key("Reply")
                .size(30., 30.),
        )
        .child(
            t.control("Copy text")
                .key("Copy text")
                .size(30., 30.)
                .child(glyph(&COPY, 17., t.muted))
                .on_press(move |s: &mut State| {
                    // Flatten rich text only on click, never on hover or scroll.
                    if let Some(id) = &s.app.open
                        && let Some(message) = s.app.conversation(id).and_then(|c| c.find(&copy_id))
                    {
                        s.action(Action::CopyText(message.to_plain()));
                    }
                }),
        );
    if m.is_from(a.me()) && !id.is_channel() {
        let mid = m.id.clone();
        if s.confirm.as_ref() != Some(&mid) {
            bar = bar.child(
                t.tool(&PENCIL, "Edit", Action::StartEdit(mid.clone()))
                    .key("Edit")
                    .size(30., 30.),
            );
        }
        bar = bar.child(if s.confirm.as_ref() == Some(&mid) {
            t.button(
                "Delete?",
                Action::Delete {
                    conversation: id.clone(),
                    message: mid,
                },
            )
            .key("Delete?")
            .h(30.)
            .px(6.)
        } else {
            t.control("Delete")
                .key("Delete")
                .size(30., 30.)
                .child(glyph(&TRASH_2, 16., t.muted))
                .on_press(move |s: &mut State| s.confirm = Some(mid.clone()))
        });
    }
    bar
}

fn forward_card(s: &State, t: Theme, forward: &ForwardedMessage) -> El {
    // Graph sometimes includes only the original sender's id. Use a known
    // chat member's name without requesting access to the source chat.
    let id = forward.author_id.as_deref();
    let author = forward.author.as_deref().or_else(|| {
        let id = id?;
        s.app
            .chats
            .iter()
            .flat_map(|chat| &chat.members)
            .find(|m| m.user_id == id && !m.display_name.is_empty())
            .map(|m| m.display_name.as_str())
    });
    let mut header = row().w_full().center_y().gap(8.);
    if author.is_some() || id.is_some() {
        header = header.child(
            t.avatar(s, author.unwrap_or("?"), id, 24.)
                .key("forward-avatar"),
        );
    }
    let label = ForwardedMessage::label(author);
    let mut details = row()
        .w(0.)
        .grow(1.)
        .flex_wrap()
        .center_y()
        .gap(6.)
        .child(label_text(label, 13., 500., t.muted).wrap_anywhere());
    if let Some(sent) = forward.sent {
        details = details.child(line(time::date_time(sent), 12., 400., t.muted));
    }
    let body = if forward.body.is_empty() {
        label_text(
            "Open this message in Teams to see the original.",
            13.,
            400.,
            t.muted,
        )
        .wrap_anywhere()
    } else {
        rich(s, t, &forward.body)
    };
    col()
        .w_full()
        .max_w(760.)
        .gap(6.)
        .padding(12.)
        .fill(t.field)
        .border(1., t.line)
        .radius(9.)
        .child(header.child(details))
        .child(body)
}

fn rich(s: &State, t: Theme, body_text: &crate::html::RichText) -> El {
    use crate::html::Block;
    // Keep prose readable on wide windows. A soft wrap and a hard break
    // should advance by roughly the same amount.
    let mut body = col().w_full().max_w(760.).gap(1.);
    let mut breaks = 1u8;
    for b in &body_text.blocks {
        if matches!(b, Block::Paragraph(spans) if spans.iter().all(|s| s.text.is_empty())) {
            breaks = breaks.saturating_add(1);
            continue;
        }
        let before = std::mem::replace(&mut breaks, 1);
        if before > 1 {
            body = body.child(el().h(21. * f32::from(before - 1) - 1.));
        }
        let spans = match b {
            Block::Image {
                src,
                alt,
                width,
                height,
            } => {
                let image = attachments::inline_image(s, t, src, alt.as_deref(), *width, *height);
                body = body.child(col().w_full().py(4.).child(image));
                continue;
            }
            Block::Code(code) => {
                body = body.child(
                    text(code.clone())
                        .font(TextStyle::new(13., 400.).lh(20.))
                        .color(t.fg)
                        .selectable(true)
                        .copy_breaks(before, 1)
                        .wrap_anywhere()
                        .padding(10.)
                        .fill(t.active)
                        .radius(7.),
                );
                continue;
            }
            Block::Rule => {
                body = body.child(divider(t));
                continue;
            }
            Block::Item { spans, .. }
            | Block::Heading(spans)
            | Block::Paragraph(spans)
            | Block::Quote(spans) => spans,
        };
        let mut value = match b {
            Block::Item {
                ordered: Some(n), ..
            } => format!("{n}.  "),
            Block::Item { .. } => "•  ".to_owned(),
            _ => String::new(),
        };
        let mut styles = Vec::new();
        let mut links = Vec::new();
        for span in spans {
            let start = value.len();
            value.push_str(&span.text);
            let end = value.len();
            let style = &span.style;
            let mut range = rune::Span::new(start, end);
            if style.bold {
                range = range.bold();
            }
            if style.italic {
                range = range.italic();
            }
            if style.code {
                range = range.mono().bg(t.active, 2.);
            }
            if style.underline {
                range = range.underline(t.fg);
            }
            if let Some(link) = &style.link {
                range = range.color(t.accent);
                links.push(rune::Link::new(start..end, link.clone()));
            }
            if style.mention {
                range = t.highlight_mention(range);
            }
            if style != &Default::default() {
                styles.push(range);
            }
        }
        let weight = if matches!(b, Block::Heading(_)) {
            600.
        } else {
            400.
        };
        let mut p = text(value)
            .font(TextStyle::new(14., weight).lh(20.))
            .color(t.fg)
            .spans(styles)
            .wrap_anywhere()
            .selectable(true)
            .copy_breaks(before, 1)
            .w_full();
        if !links.is_empty() {
            for link in links {
                p = p.link(link);
            }
            p = p.on_link(|s: &mut State, url, _| s.action(Action::OpenUrl(url.into())));
        }
        if matches!(b, Block::Quote(_)) {
            p = p.padding(10.).fill(t.active).radius(7.);
        }
        body = body.child(p);
    }
    body
}
fn composer(s: &State, t: Theme, id: &ConversationId, title: &str, width: f32) -> El {
    let a = &s.app;
    let draft = a.drafts.get(id);
    let with_images = draft.filter(|d| !d.images.is_empty() || d.pending_pastes > 0);
    // Keep both slots mounted. Rune clips each reveal to the space it has
    // gained so it can't paint over a sibling, the editor or the toolbar.
    let slot = |key: &'static str, content: Option<El>| {
        let area = col().key(key).clip_y();
        match content {
            Some(row) => area.pb(10.).child(row),
            None => area,
        }
    };
    let images = slot(
        "image-slot",
        with_images.map(|d| attachments::draft_images(s, t, d)),
    );
    let emoji = slot(
        "emoji-slot",
        s.emoji.map(|_| {
            row()
                .key("emoji-row")
                .gap(5.)
                .children(QUICK_REACTIONS.into_iter().map(|v| {
                    t.control(v)
                        .w(32.)
                        .child(label_text(v, 15., 400., t.fg))
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            s.fields.composer.insert(v);
                            s.emoji = None;
                            tx.focus("composer", false);
                        })
                }))
        }),
    );
    // Add the newer row above the one the user is already looking at.
    let box_ui = col()
        .key("composer-box")
        .fill(t.field)
        .border(1., t.line)
        .radius(14.)
        .padding(12.);
    let mut box_ui = if s.emoji == Some(EmojiPosition::BelowImages) {
        box_ui.child(images).child(emoji)
    } else {
        box_ui.child(emoji).child(images)
    };
    if let Some(d) = draft {
        if d.editing.is_some() || d.reply_to.is_some() {
            let name = d
                .reply_to
                .as_ref()
                .and_then(|mid| a.conversation(id)?.find(mid))
                .map(|m| format!("Replying to {}  ·  {}", m.author, m.summary(80)))
                .unwrap_or_else(|| "Editing message".into());
            box_ui = box_ui.child(
                row()
                    .key("reply-context")
                    .pb(10.)
                    .center_y()
                    .child(line(name, 13., 500., t.accent).w(0.).grow(1.))
                    .child(t.tool(&X, "Cancel", Action::CancelCompose)),
            );
        }
        for (n, f) in d.files.iter().enumerate() {
            box_ui = box_ui.child(
                row()
                    .key(format!("draft-file-{n}"))
                    .pb(10.)
                    .center_y()
                    .gap(8.)
                    .child(glyph(&FILE_TEXT, 17., t.accent))
                    .child(
                        line(
                            f.file_name().unwrap_or_default().to_string_lossy(),
                            13.,
                            500.,
                            t.fg,
                        )
                        .grow(1.),
                    )
                    .child(t.tool(&X, "Remove attachment", Action::RemoveFile(n))),
            );
        }
    }
    let has_images = with_images.is_some();
    let mut edit = text_input(&s.fields.composer, TextStyle::new(14., 400.))
        .key("composer")
        .label("Message")
        .w_full()
        .placeholder(format!("Message {title}"), t.muted)
        .color(t.fg)
        .caret_color(t.accent)
        .on_edit(|s: &mut State| &mut s.fields.composer)
        .on_input_paste(|s: &mut State, content, _| {
            let Some(image) = content.image() else {
                // Rune owns ordinary text replacement, undo and cursor movement.
                return false;
            };
            s.paste_image(PasteSource::Snapshot(image.clone()));
            true
        })
        .on_submit(|s: &mut State, _| s.send());
    if let Some(draft) = draft
        && draft.editing.is_none()
        && !draft.mentions.is_empty()
    {
        let spans = crate::html::mention_ranges(&s.fields.composer.text, &draft.mentions)
            .into_iter()
            .map(|(range, _)| t.highlight_mention(rune::Span::new(range.start, range.end)))
            .collect::<Vec<_>>();
        edit = edit.spans(spans);
    }
    let bar = row()
        .key("composer-toolbar")
        .center_y()
        .gap(3.)
        .child(t.tool(&PAPERCLIP, "Attach files", Action::AttachFiles))
        .child(
            t.control("Paste image")
                .w(32.)
                .child(glyph(&IMAGE, 17., t.muted))
                .key("paste-image")
                .on_press(|s: &mut State| s.paste_image(PasteSource::Clipboard)),
        )
        .child(
            t.control("Mention")
                .w(32.)
                .child(glyph(&AT_SIGN, 17., t.muted))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    let edit = &mut s.fields.composer;
                    let before = &edit.text[..edit.anchor.min(edit.focus)];
                    edit.insert(if before.ends_with(char::is_alphanumeric) {
                        " @"
                    } else {
                        "@"
                    });
                    s.emoji = None;
                    tx.focus("composer", false);
                }),
        )
        .child(
            t.control("Emoji")
                .key("toggle-emoji")
                .w(32.)
                .child(glyph(&SMILE, 17., t.muted))
                .on_press(move |s: &mut State| {
                    s.emoji = s.emoji.is_none().then_some(if has_images {
                        EmojiPosition::AboveImages
                    } else {
                        EmojiPosition::BelowImages
                    });
                }),
        )
        .child(space())
        .child(
            row()
                .center_y()
                .gap(16.)
                .children((width >= 430.).then(|| {
                    line("⇧ Enter for a new line", 11., 400., t.muted).key("newline-hint")
                }))
                .child(
                    t.control("Send")
                        .key("send")
                        .w(36.)
                        .fill(t.accent)
                        .hover_fill(t.accent.alpha(0.85))
                        .child(glyph(&SEND, 16., t.on_accent))
                        .on_press(|s: &mut State| s.send()),
                ),
        );
    let controls = col()
        .key("composer-controls")
        .gap(10.)
        .child(rune::auto_grow(edit, 1, 6))
        .child(bar);
    col().px(20.).py(16.).child(box_ui.child(controls))
}
