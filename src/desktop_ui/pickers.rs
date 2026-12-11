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

fn status_dot(t: Theme, v: Availability) -> El {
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
