//! Anchored selection menus. The composer keeps keyboard focus during completion.
use super::*;
use rune::{Align, Side};

const STATUSES: [Availability; 6] = [
    Availability::Available,
    Availability::Busy,
    Availability::DoNotDisturb,
    Availability::BeRightBack,
    Availability::Away,
    Availability::Offline,
];

#[derive(Default)]
pub(super) struct Mentions {
    token: Option<(usize, String)>,
    people: Vec<Member>,
    dismissed: bool,
    needs_access: bool,
    active: usize,
}

fn token(edit: &TextEdit) -> Option<(usize, &str)> {
    if edit.anchor != edit.focus {
        return None;
    }
    let before = edit.text.get(..edit.focus)?;
    let (at, ch) = before
        .char_indices()
        .rev()
        .take(32)
        .find(|(_, ch)| matches!(ch, '@' | '\n'))?;
    let query = &before[at + 1..];
    if ch != '@'
        || before[..at].ends_with(char::is_alphanumeric)
        || query.ends_with(char::is_whitespace)
        || query.starts_with(char::is_whitespace)
    {
        return None;
    }
    Some((at, query))
}

impl Mentions {
    pub(super) fn update(
        &mut self,
        edit: &TextEdit,
        app: &mut App,
        notified: bool,
        focused: bool,
    ) -> bool {
        let Some((at, q)) = token(edit) else {
            let visible = !self.people.is_empty() || self.needs_access;
            if self.token.is_some() {
                *self = Self::default();
            }
            return visible;
        };
        let same_token = self
            .token
            .as_ref()
            .is_some_and(|(start, old)| *start == at && old == q);
        if same_token && (self.dismissed || !notified) {
            return false;
        }
        let Some(id) = &app.open else { return false };
        if app.drafts.get(id).is_some_and(|d| d.editing.is_some()) {
            return false;
        }
        let opening = self.token.as_ref().is_none_or(|(start, _)| *start != at);
        if !same_token {
            self.token = Some((at, q.to_owned()));
            self.active = 0;
            self.dismissed = false;
        }
        self.needs_access = id.is_channel() && !app.has_scope(crate::auth::CHANNEL_MEMBERS_SCOPE);
        self.people.clear();
        if self.needs_access {
            return true;
        }
        let needle = q.to_lowercase();
        let me = app.me();
        for m in app.mention_members(id) {
            if m.user_id != me
                && !m.user_id.is_empty()
                && !m.display_name.trim().is_empty()
                && !self.people.iter().any(|other| other.user_id == m.user_id)
                && (needle.is_empty() || m.display_name.to_lowercase().contains(&needle))
            {
                self.people.push(m.clone());
                if self.people.len() == 5 {
                    break;
                }
            }
        }
        self.active = self.active.min(self.people.len().saturating_sub(1));
        if opening && focused && id.is_channel() && app.overlay.is_none() {
            app.load_channel_members();
        }
        true
    }

    pub(super) fn dismiss(&mut self) {
        // Keep the dismissed token so a repaint doesn't reopen the menu.
        self.people.clear();
        self.dismissed = true;
        self.needs_access = false;
    }
}

impl State {
    fn choose_person(&mut self, index: usize, tx: &mut Tx) {
        let Some(id) = self.app.open.clone() else {
            return;
        };
        let Some(m) = self.mentions.people.get(index) else {
            return;
        };
        if !self
            .app
            .mention_members(&id)
            .iter()
            .any(|current| current.user_id == m.user_id)
        {
            self.mentions.dismiss();
            return;
        }
        let edit = &mut self.fields.composer;
        let Some((start, _)) = token(edit) else {
            return;
        };
        // Reuse a separator already in the draft and leave the caret after it.
        let end = edit.focus + usize::from(edit.text[edit.focus..].starts_with(' '));
        edit.set_selection(start, end);
        edit.insert(&format!("@{} ", m.display_name));
        self.app
            .drafts
            .entry(id)
            .or_default()
            .mentions
            .push(MentionRef {
                user_id: m.user_id.clone(),
                name: m.display_name.clone(),
            });
        self.mentions.dismiss();
        self.save_draft();
        tx.focus("composer", false);
    }

    fn set_status(&mut self, index: usize, tx: &mut Tx) {
        self.status_choice = None;
        self.action(Action::SetAvailability(STATUSES.get(index).copied()));
        if self.app.overlay == Some(Overlay::Settings) {
            tx.focus("availability", false);
        }
    }

    pub(super) fn picker_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let mods = event.mods;
        if mods.cmd || mods.ctrl || mods.alt || mods.shift {
            return false;
        }
        if self.mentions.needs_access && event.key == Key::Escape && self.app.overlay.is_none() {
            self.mentions.dismiss();
            return true;
        }
        let status = self.status_choice.is_some();
        let (active, count) = if let Some(i) = self.status_choice {
            (i, STATUSES.len() + 1)
        } else if self.app.overlay.is_none()
            && !self.mentions.people.is_empty()
            && tx.focus_within("composer")
        {
            (self.mentions.active, self.mentions.people.len())
        } else {
            return false;
        };
        match event.key {
            Key::Escape => {
                self.status_choice = None;
                self.mentions.dismiss();
                if status {
                    tx.focus("availability", false);
                }
            }
            Key::Down | Key::Up => {
                let i = (active + if event.key == Key::Down { 1 } else { count - 1 }) % count;
                if status {
                    self.status_choice = Some(i);
                    tx.scroll_into_view(format!("status-{i}"));
                } else {
                    self.mentions.active = i;
                    tx.scroll_into_view(format!("mention-{i}"));
                }
            }
            Key::Enter | Key::Tab if !status => self.choose_person(active, tx),
            Key::Enter => self.set_status(active, tx),
            Key::Tab => {
                self.status_choice = None;
                return false;
            }
            _ => return false,
        }
        true
    }
}

fn menu(t: Theme, name: &'static str, width: f32, rows: El) -> El {
    col()
        .key(name)
        .w(width)
        .min_h(0.)
        .padding(5.)
        .radius(12.)
        .role("listbox")
        .label(name)
        .fill(t.field)
        .border(1., t.line)
        .shadow(6., 20., Color::BLACK.alpha(0.25))
        .motion(rune::Spring::NONE)
        .child(
            col()
                .w_full()
                .min_h(0.)
                .shrink()
                .scroll(ScrollSpec::default())
                .child(rows),
        )
}

fn option(t: Theme, active: bool) -> El {
    row()
        .w_full()
        .px(9.)
        .center_y()
        .gap(10.)
        .radius(7.)
        .role("option")
        .fill(if active { t.active } else { t.field })
        .hover_fill(t.active)
}

pub(super) fn mentions(s: &State, t: Theme, width: f32) -> Option<El> {
    let choices = &s.mentions;
    if (choices.people.is_empty() && !choices.needs_access)
        || s.app.overlay.is_some()
        || !s.app.shows_workspace()
    {
        return None;
    }
    let mut rows = col().w_full();
    if choices.needs_access {
        rows = rows.child(
            t.control("Enable channel mentions")
                .key("enable-channel-mentions")
                .gap(8.)
                .child(glyph(&LOCK, 15., t.muted))
                .child(line("Enable channel mentions", 13., 500., t.fg))
                .on_press(|s: &mut State| {
                    s.mentions.dismiss();
                    s.app.load_channel_members();
                }),
        );
    }
    for (i, person) in choices.people.iter().enumerate() {
        let active = choices.active == i;
        let name = &person.display_name;
        let identity = col()
            .w(0.)
            .grow(1.)
            .gap(2.)
            .child(line(name, 13., 500., t.fg))
            .children(
                person
                    .email
                    .as_ref()
                    .filter(|v| !v.is_empty())
                    .map(|v| line(v, 12., 400., t.muted)),
            );
        rows = rows.child(
            option(t, active)
                .key(format!("mention-{i}"))
                .h(46.)
                .label(name)
                .a11y_selected(active)
                .child(t.avatar(s, name, Some(&person.user_id), 28.))
                .child(identity)
                .children(active.then(|| line("↵", 14., 500., t.muted)))
                .on_hover(move |s: &mut State| s.mentions.active = i)
                .on_press(move |s: &mut State, tx: &mut Tx| s.choose_person(i, tx)),
        );
    }
    Some(
        menu(t, "Mentions", (width - 40.).min(320.), rows)
            .anchored_fit("composer-box", Side::Top, Align::Start, 6.)
            .on_any_press(|s: &mut State, _, p, _| {
                if p.x < 0. || p.y < 0. || p.x > p.w || p.y > p.h {
                    s.mentions.dismiss();
                }
            }),
    )
}

pub(super) fn status_dot(t: Theme, v: Availability) -> El {
    use Availability::*;
    let color = match v {
        Available => Color::srgb(0x35b87a),
        Busy | DoNotDisturb => Color::srgb(0xeb5757),
        Away | BeRightBack => Color::srgb(0xe9a33e),
        Offline | Unknown => t.muted,
    };
    let dot = el().size(11., 11.).radius(6.).center();
    match v {
        Offline | Unknown => dot.border(1.7, color),
        DoNotDisturb => dot
            .fill(color)
            .child(el().size(7., 2.).radius(1.).fill(Color::WHITE)),
        _ => dot.fill(color),
    }
}

fn current(s: &State) -> Availability {
    s.app
        .my_presence
        .as_ref()
        .map(|p| p.availability)
        .unwrap_or_default()
}

pub(super) fn availability(s: &State, t: Theme) -> El {
    let v = current(s);
    let open = s.status_choice.is_some();
    row()
        .center_y()
        .gap(8.)
        .child(line("Availability", 13., 500., t.fg).grow(1.))
        .child(
            row()
                .key("availability")
                .role("button")
                .label(format!("Availability, {}", v.label()))
                .focusable(true)
                .expanded(open)
                .center_y()
                .gap(9.)
                .w(176.)
                .h(34.)
                .px(10.)
                .fill(t.bg)
                .hover_fill(t.hover)
                .radius(8.)
                .border(1., if open { t.accent } else { t.line })
                .child(status_dot(t, v))
                .child(line(v.label(), 13., 500., t.fg).w(0.).grow(1.))
                .child(glyph(&CHEVRON_DOWN, 15., t.muted))
                .on_press(move |s: &mut State| {
                    s.status_choice =
                        Some(STATUSES.iter().position(|&status| status == v).unwrap_or(0));
                }),
        )
}

pub(super) fn status_menu(s: &State, t: Theme) -> Option<El> {
    let active = s.status_choice?;
    let mut rows = col().w_full();
    for (i, v) in STATUSES.into_iter().enumerate() {
        let selected = v == current(s);
        rows = rows.child(
            option(t, i == active)
                .h(32.)
                .key(format!("status-{i}"))
                .label(v.label())
                .a11y_selected(selected)
                .child(status_dot(t, v))
                .child(line(v.label(), 13., 500., t.fg).grow(1.))
                .children(selected.then(|| glyph(&CHECK, 15., t.accent)))
                .on_hover(move |s: &mut State| s.status_choice = Some(i))
                .on_press(move |s: &mut State, tx: &mut Tx| s.set_status(i, tx)),
        );
    }
    let reset = STATUSES.len();
    rows = rows.child(divider(t)).child(
        option(t, active == reset)
            .key(format!("status-{reset}"))
            .h(34.)
            .label("Reset status")
            .child(glyph(&REFRESH_CW, 13., t.muted))
            .child(line("Reset status", 13., 500., t.fg))
            .on_hover(move |s: &mut State| s.status_choice = Some(reset))
            .on_press(move |s: &mut State, tx: &mut Tx| s.set_status(reset, tx)),
    );
    Some(menu(t, "Availability options", 208., rows).anchored_fit(
        "availability",
        Side::Bottom,
        Align::End,
        5.,
    ))
}

const COLUMNS: usize = 8;
const CELL: f32 = 36.;
const POPULAR: [&str; 16] = [
    "🎉", "🔥", "👏", "🙏", "🚀", "👀", "✅", "💯", "🫶", "🙌", "💪", "🤝", "✨", "😍", "🤔", "😂",
];

pub(super) struct ReactionPicker {
    search: TextEdit,
    query: String,
    items: Vec<&'static emojis::Emoji>,
}

// Keep the default grid compatible with older system emoji fonts. An
// explicitly pasted emoji can still use a newer glyph or a skin tone.
fn catalog() -> impl Iterator<Item = &'static emojis::Emoji> {
    emojis::iter().filter(|e| e.emoji_version().major() <= 15)
}

impl ReactionPicker {
    pub(super) fn new() -> Self {
        let items = POPULAR
            .into_iter()
            .filter_map(emojis::get)
            .chain(catalog().filter(|e| !POPULAR.contains(&e.as_str())))
            .collect();
        Self {
            search: TextEdit::default(),
            query: String::new(),
            items,
        }
    }

    fn filter(&mut self) {
        self.query.clone_from(&self.search.text);
        let q = self.query.trim().trim_matches(':').to_lowercase();
        if q.is_empty() {
            self.items = Self::new().items;
        } else if let Some(emoji) = emojis::get(&q) {
            self.items = vec![emoji];
        } else {
            self.items.clear();
            self.items.extend(catalog().filter(|e| {
                e.name().to_ascii_lowercase().contains(&q)
                    || e.shortcodes().any(|code| code.contains(&q))
            }));
            // Exact matches come first so Return can pick a shortcode unambiguously.
            if let Some(i) = self.items.iter().position(|e| {
                e.name().eq_ignore_ascii_case(&q) || e.shortcodes().any(|code| code == q)
            }) {
                self.items.swap(0, i);
            }
        }
    }
}

impl State {
    fn reaction_target(&self) -> Option<&Message> {
        self.app
            .conversation(self.app.open.as_ref()?)?
            .find(self.action_message.as_deref()?)
            .filter(|m| !m.deleted && !m.system)
    }

    pub(super) fn sync_reactions(&mut self, dirty: bool, tx: &mut Tx) -> bool {
        if self.reaction_picker.is_none() {
            return false;
        }
        if self.app.overlay.is_some() || (dirty && self.reaction_target().is_none()) {
            self.close_reactions();
            return true;
        }
        if let Some(p) = &mut self.reaction_picker
            && p.query != p.search.text
        {
            p.filter();
            tx.scroll_to("reaction-scroll", 0., 0.);
            return true;
        }
        false
    }

    fn close_reactions(&mut self) {
        self.reaction_picker = None;
        self.action_message = None;
    }

    fn react(&mut self, emoji: &str) {
        if let Some(m) = self.reaction_target() {
            self.action(Action::React {
                conversation: self.app.open.clone().unwrap(),
                message: m.id.clone(),
                emoji: emoji.to_owned(),
                on: !has_reaction(self, m, emoji),
            });
        }
    }
}

pub(super) fn has_reaction(s: &State, m: &Message, emoji: &str) -> bool {
    m.reactions
        .iter()
        .any(|r| r.emoji == emoji && r.users.iter().any(|id| id == s.app.me()))
}

pub(super) fn reaction_button(t: Theme, emoji: &'static str, mine: bool) -> El {
    let name = emojis::get(emoji).map_or(emoji, |e| e.name());
    t.control(name)
        .key(emoji)
        .help(name)
        .a11y_selected(mine)
        .fill(if mine { t.accent.alpha(0.15) } else { t.field })
        .hover_fill(t.active)
        .child(label_text(emoji, 17., 400., t.fg))
        .on_press(move |s: &mut State| s.react(emoji))
}

pub(super) fn reactions(s: &State, t: Theme) -> Option<El> {
    let p = s.reaction_picker.as_ref()?;
    let search = row()
        .w_full()
        .h(34.)
        .center_y()
        .gap(8.)
        .px(10.)
        .fill(t.bg)
        .border(1., t.line)
        .radius(8.)
        .child(glyph(&SEARCH, 15., t.muted))
        .child(
            text_input(&p.search, TextStyle::new(13., 400.))
                .key("reaction-search")
                .label("Search emoji")
                .single_line()
                .w(0.)
                .grow(1.)
                .color(t.fg)
                .caret_color(t.accent)
                .placeholder("Search emoji", t.muted)
                .on_edit_opt(|s: &mut State| s.reaction_picker.as_mut().map(|p| &mut p.search))
                .on_submit(|s: &mut State, _| {
                    if let Some(emoji) = s
                        .reaction_picker
                        .as_ref()
                        .and_then(|p| p.items.first().copied())
                    {
                        s.react(emoji.as_str());
                    }
                }),
        );
    // Look up the current message once per view, not once per visible row.
    let mine: Vec<_> = s
        .reaction_target()?
        .reactions
        .iter()
        .filter(|r| r.users.iter().any(|id| id == s.app.me()))
        .map(|r| r.emoji.clone())
        .collect();
    let grid =
        col()
            .growth(rune::GrowthSpec::default())
            .w_full()
            .instant_changes()
            .virtual_rows(
                p.items.len().div_ceil(COLUMNS),
                CELL,
                |_: &State, n| format!("reactions-{n}").into(),
                move |s: &State, n| {
                    let Some(p) = &s.reaction_picker else {
                        return row();
                    };
                    row().w_full().h(CELL).children(
                        p.items
                            .iter()
                            .skip(n * COLUMNS)
                            .take(COLUMNS)
                            .map(|&emoji| {
                                let code = emoji.as_str();
                                reaction_button(t, code, mine.iter().any(|v| v == code))
                                    .size(CELL, CELL)
                            }),
                    )
                },
            )
            .virtual_rows_version(&p.query);
    Some(
        col()
            .key("reaction-picker")
            .role("dialog")
            .label("More reactions")
            .anchored_fit("more-reactions", Side::Bottom, Align::Center, 6.)
            .modal(true, State::close_reactions)
            .directional_focus()
            .w(CELL * COLUMNS as f32 + 20.)
            .h(240.)
            .min_h(0.)
            .padding(10.)
            .gap(6.)
            .radius(13.)
            .fill(t.field)
            .border(1., t.line)
            .shadow(6., 20., Color::BLACK.alpha(0.25))
            .motion(rune::Spring::NONE)
            .child(search)
            .child(if p.items.is_empty() {
                col()
                    .grow(1.)
                    .center()
                    .child(line("No matching emoji", 13., 400., t.muted))
            } else {
                scroller("reaction-scroll").child(grid)
            }),
    )
}
