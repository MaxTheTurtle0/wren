//! Rune desktop shell. Lifecycle callbacks drain queued actions and backend events.
//! The view is pure and can also be driven by a headless Rune runtime.
use crate::{
    app::{App, Overlay},
    backend::AuthStatus,
    chat_filter::Tab,
    clipboard::PasteSource,
    model::*,
    settings::ThemeChoice,
    time,
};
use rune::{
    AppSpec, Color, Cx, El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row,
    text, text_input, tok::TextStyle,
};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
    time::Duration,
};
mod attachments;
mod dialogs;
mod pickers;
mod views;
pub mod images {
    use super::*;
    pub fn contains(ctx: &UiContext, uri: &str) -> bool {
        ctx.images.borrow().iter().any(|(key, _)| key == uri)
    }
    pub fn include(ctx: &UiContext, uri: String, data: impl Into<Arc<[u8]>>) {
        if let Some(cache) = &ctx.cache {
            let mut list = ctx.images.borrow_mut();
            list.retain(|(key, _)| *key != uri);
            // Bound full-size previews separately from small profile photos.
            let photo = uri.contains("photo");
            if !photo
                && list.iter().filter(|(k, _)| !k.contains("photo")).count() >= 8
                && let Some(n) = list.iter().position(|(k, _)| !k.contains("photo"))
            {
                list.remove(n);
            }
            while list.len() >= 80 {
                list.pop_front();
            }
            list.push_back((
                uri,
                cache.load_scaled(data, if photo { 48. } else { 640. }, 2.),
            ));
        }
    }
}
#[derive(Default)]
pub struct UiContext {
    pub(crate) frame: Option<crate::calling::dock::Frame>,
    pub(crate) move_to: Cell<Option<crate::calling::dock::Frame>>,
    scale: f64,
    timer: Cell<Option<Duration>>,
    copy: RefCell<Option<String>>,
    cache: Option<rune::ImageCache>,
    images: RefCell<std::collections::VecDeque<(String, rune::Image)>>,
}
impl UiContext {
    pub fn request_repaint_after(&self, d: Duration) {
        self.timer
            .set(Some(self.timer.get().map_or(d, |old| old.min(d))));
    }
    pub fn copy_text(&self, t: String) {
        self.copy.replace(Some(t));
    }
    fn image(&self, uri: &str) -> Option<El> {
        self.images
            .borrow()
            .iter()
            .find(|(k, _)| k == uri)
            .map(|(_, i)| el().pixels_fit(i.pixels(), rune::SurfaceFit::Fit))
    }
}
#[derive(Default)]
struct Fields {
    composer: TextEdit,
    filter: TextEdit,
    query: TextEdit,
    client: TextEdit,
    tenant: TextEdit,
    status: TextEdit,
    relay: TextEdit,
    topic: TextEdit,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Account,
    Permissions,
    Preferences,
    Calls,
}
const COMPACT_WIDTH: f32 = 760.;

#[derive(Clone, Copy, PartialEq)]
enum EmojiPosition {
    AboveImages,
    BelowImages,
}

pub struct State {
    pub app: App,
    ctx: UiContext,
    fields: Fields,
    thumbnails: std::collections::HashMap<String, rune::Image>,
    page: Page,
    action_message: Option<String>,
    reaction_picker: Option<pickers::ReactionPicker>,
    confirm: Option<String>,
    pub handle: Option<rune::AppHandle<State>>,
    dirty: bool,
    revision: u64,
    emoji: Option<EmojiPosition>,
    mentions: pickers::Mentions,
    status_choice: Option<usize>,
    sidebar_hidden: bool,
    compact: bool,
    compact_list: bool,
    notified: Arc<std::sync::atomic::AtomicBool>,
    chat_indices: Vec<usize>,
    current_day: i64,
}
impl State {
    pub fn new(mut app: App) -> Self {
        let ctx = UiContext::default();
        app.apply_actions(&ctx);
        let mut s = Self {
            app,
            ctx,
            fields: Fields::default(),
            thumbnails: Default::default(),
            page: Page::default(),
            action_message: None,
            reaction_picker: None,
            confirm: None,
            handle: None,
            dirty: true,
            revision: 0,
            emoji: None,
            mentions: Default::default(),
            status_choice: None,
            sidebar_hidden: false,
            compact: false,
            compact_list: false,
            notified: Default::default(),
            chat_indices: Vec::new(),
            current_day: time::now(),
        };
        s.fields.client = TextEdit::new(&s.app.form_client_id);
        s.fields.tenant = TextEdit::new(&s.app.form_tenant);
        s.fields.relay = TextEdit::new(&s.app.form_relay);
        s.restore();
        s
    }
    pub fn demo_settings(&mut self, calls: bool) {
        self.page = if calls { Page::Calls } else { Page::Account };
        self.app.overlay = Some(Overlay::Settings);
        if !calls {
            self.status_choice = Some(0);
        }
    }
    pub fn permissions(&mut self) {
        self.page = Page::Permissions;
        self.app.overlay = Some(Overlay::Settings);
    }
    pub fn placement(&mut self, p: rune::WindowPlacement) {
        self.compact = p.logical_content_size().0 < COMPACT_WIDTH;
        if p.minimized || p.full_screen || p.maximized {
            self.ctx.frame = None;
            return;
        }
        let (x, y) = p.logical_position();
        let (width, height) = p.logical_content_size();
        self.ctx.scale = p.scale;
        self.ctx.frame = Some(crate::calling::dock::Frame {
            x: x as f32,
            y: y as f32,
            width,
            height,
        });
        if !self.app.demo && self.app.docked.is_none() && width >= 440. && height >= 420. {
            self.app.settings.window = Some(crate::settings::WindowGeometry {
                width,
                height,
                x: Some(x as f32),
                y: Some(y as f32),
                maximized: false,
            });
        }
    }
    pub fn focus_changed(&mut self, focused: bool) {
        if !focused && self.ctx.frame.is_some() && self.app.docked.is_none() {
            self.app.mark_settings_dirty();
        }
        if focused {
            self.app.window_hidden = false;
            self.dirty = true;
        }
        self.app.window_event(focused, false, &self.ctx);
    }
    fn restore(&mut self) {
        self.emoji = None;
        self.mentions = Default::default();
        self.compact_list = false;
        let a = &self.app;
        self.fields.composer = TextEdit::new(
            a.open
                .as_ref()
                .and_then(|id| a.drafts.get(id))
                .map(|d| d.text.as_str())
                .unwrap_or(""),
        );
        self.fields.filter = TextEdit::new(&a.chat_filter);
        self.reaction_picker = None;
        self.action_message = None;
        self.confirm = None;
        self.index();
    }
    fn index(&mut self) {
        let a = &self.app;
        let q = a.chat_filter.trim().to_lowercase();
        self.chat_indices.clear();
        self.chat_indices.extend(
            a.chats
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    a.chat_tab.includes(c, a.me())
                        && crate::chat_filter::matches_query(c, &q, a.me())
                })
                .map(|(i, _)| i),
        );
    }
    fn save_draft(&mut self) {
        if let Some(id) = self.app.open.clone() {
            let t = &self.fields.composer.text;
            if !t.is_empty() || self.app.drafts.contains_key(&id) {
                let d = self.app.drafts.entry(id).or_default();
                if d.text != *t {
                    d.text.clone_from(t);
                }
            }
        }
    }
    fn action(&mut self, a: Action) {
        self.status_choice = None;
        self.mentions.dismiss();
        self.save_draft();
        self.app.window_event(true, true, &self.ctx);
        let before = (self.app.active, self.app.open.clone(), self.app.demo);
        let reset = matches!(
            a,
            Action::StartEdit(_)
                | Action::CancelCompose
                | Action::Edit { .. }
                | Action::Send { .. }
                | Action::SignOut
        );
        if matches!(a, Action::Navigate(_) | Action::SwitchAccount(_)) {
            self.sidebar_hidden = false;
        }
        if matches!(
            a,
            Action::OpenConversation(_) | Action::OpenMessage { .. } | Action::Navigate(_)
        ) {
            self.compact_list = false;
        }
        if matches!(a, Action::OpenSwitcher | Action::OpenNewChat) {
            self.fields.query = TextEdit::default();
            self.fields.topic = TextEdit::default();
        }
        if matches!(a, Action::OpenSettings) {
            self.page = Page::Account;
        }
        self.app.actions.push(a);
        self.app.apply_actions(&self.ctx);
        if self.app.overlay == Some(Overlay::StatusMessage) {
            self.fields.status = TextEdit::new(&self.app.form_status);
        }
        if reset || before != (self.app.active, self.app.open.clone(), self.app.demo) {
            self.restore();
        }
        self.reaction_picker = None;
        self.action_message = None;
        self.confirm = None;
        self.dirty = true;
    }
    fn paste_image(&mut self, image: PasteSource) {
        if let Some(conversation) = self.app.open.clone() {
            self.action(Action::Paste {
                conversation,
                image,
                range: (0, 0),
                text: String::new(),
            });
        }
    }
    fn sync_thumbnails(&mut self) {
        let Some(cache) = &self.ctx.cache else { return };
        let images = self
            .app
            .open
            .as_ref()
            .and_then(|id| self.app.drafts.get(id))
            .map_or(&[][..], |draft| draft.images.as_slice());
        self.thumbnails
            .retain(|uri, _| images.iter().any(|img| img.uri_ref() == uri));
        for image in images {
            if !self.thumbnails.contains_key(image.uri_ref()) {
                self.thumbnails
                    .insert(image.uri(), cache.load_scaled(image.png.clone(), 112., 2.));
            }
        }
    }
    fn send(&mut self) {
        self.save_draft();
        let Some(id) = self.app.open.clone() else {
            return;
        };
        let Some(d) = self.app.drafts.get(&id) else {
            return;
        };
        if d.pending_pastes > 0
            || d.text.trim().is_empty() && d.files.is_empty() && d.images.is_empty()
        {
            return;
        }
        let a = if let Some(m) = &d.editing {
            Action::Edit {
                conversation: id,
                message: m.clone(),
                text: d.text.clone(),
            }
        } else {
            Action::Send {
                conversation: id,
                text: d.text.clone(),
                reply_to: d.reply_to.clone(),
                mentions: d.mentions.clone(),
                files: d.files.clone(),
                images: d.images.clone(),
            }
        };
        self.action(a);
    }
}
pub fn spec(size: (f32, f32)) -> AppSpec<State> {
    AppSpec {
        min_size: Some((380., 420.)),
        setup: Some(|s, wake| {
            let flag = s.notified.clone();
            let wake: rune::Waker = Arc::new(move || {
                flag.store(true, std::sync::atomic::Ordering::Release);
                wake();
            });
            s.ctx.cache = Some(rune::ImageCache::new(wake.clone()));
            if let Some(tray) = s.app.tray.as_mut() {
                tray.attach();
            }
            s.app.waker.connect(wake);
        }),
        poll: Some(poll),
        on_key: Some(key),
        ..AppSpec::without_init("Wren", size, view)
    }
}
fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let notified = s.notified.swap(false, std::sync::atomic::Ordering::Acquire);
    let before = (s.app.active, s.app.open.clone(), s.app.demo);
    s.save_draft();
    let changed = s.fields.filter.text != s.app.chat_filter;
    if changed {
        s.app.chat_filter.clone_from(&s.fields.filter.text);
    }
    s.app.background(&s.ctx);
    let focused = s.app.window_focused;
    s.app.window_event(focused, false, &s.ctx);
    if before != (s.app.active, s.app.open.clone(), s.app.demo) {
        s.restore();
    }
    if let Some(id) = s.app.open.clone()
        && let Some(d) = s.app.drafts.get_mut(&id)
        && d.paste_cursor.take().is_some()
    {
        s.fields.composer = TextEdit::new(&d.text);
    }
    if let Some(frame) = s.ctx.move_to.take()
        && let Some(h) = &s.handle
    {
        let scale = s.ctx.scale;
        tx.resize_window_instant((frame.width, frame.height));
        h.set_position((
            (frame.x as f64 * scale).round() as i32,
            (frame.y as f64 * scale).round() as i32,
        ));
    }
    if let Some(text) = s.ctx.copy.take() {
        tx.copy(text);
    }
    if let Some(d) = s.ctx.timer.take() {
        tx.wake_after(d);
    }
    if s.app.quit_requested {
        tx.quit();
    }
    if std::mem::take(&mut s.app.wants_show)
        && let Some(h) = &s.handle
    {
        h.open();
    }
    if let Some(id) = s.app.jump_to.take() {
        tx.scroll_center_in_instant("history", id);
        s.app.scroll_to_end = 0;
    } else if let Some(target) = s.app.take_unread_target() {
        // A short unread tail clamps to the bottom. For long backlogs, leave
        // a little context above the divider and the rest of the pane for reading.
        tx.scroll_key_to(format!("messages/{target}/unread-divider"), 32.);
        s.app.scroll_to_end = 0;
    } else if s.app.scroll_to_end > 0 {
        tx.scroll_to_bottom_instant("history");
        s.app.scroll_to_end = 0;
    }
    if std::mem::take(&mut s.app.focus_composer) && s.app.overlay.is_none() {
        tx.focus("composer", false);
    }
    let dirty = std::mem::take(&mut s.dirty) || changed || notified;
    if dirty {
        s.revision = s.revision.wrapping_add(1);
        s.index();
        s.sync_thumbnails();
    }
    let reactions_changed = s.sync_reactions(dirty, tx);
    s.mentions.update(
        &s.fields.composer,
        &mut s.app,
        notified,
        tx.focus_within("composer"),
    ) || reactions_changed
        || dirty
}
/// Window shortcuts take precedence over a focused field's editing commands.
pub fn window_shortcut(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    #[cfg(target_os = "macos")]
    if full_screen_shortcut(event, tx) {
        return true;
    }
    if s.picker_key(event, tx) {
        return true;
    }
    let m = event.mods;
    if matches!(event.key, Key::Command('b' | 'B'))
        && m.cmd
        && !m.alt
        && !m.shift
        && !(cfg!(target_os = "macos") && m.ctrl)
        && s.app.shows_workspace()
        && s.app.overlay.is_none()
    {
        if !tx.key_repeat() {
            if s.compact {
                s.compact_list = !s.compact_list;
            } else {
                s.sidebar_hidden = !s.sidebar_hidden;
            }
            tx.instant();
        }
        return true;
    }
    false
}

#[cfg(any(target_os = "macos", test))]
fn full_screen_shortcut(event: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = event.mods;
    let f = matches!(event.key, Key::Command('f' | 'F' | '\u{6}'))
        || matches!(&event.key, Key::Text(s) if s.eq_ignore_ascii_case("f") || s == "\u{6}");
    if !f || !mods.cmd || !mods.ctrl || mods.alt || mods.shift {
        return false;
    }
    if !tx.key_repeat() {
        tx.toggle_full_screen();
    }
    true
}

fn key(s: &mut State, e: &KeyEvent, tx: &mut Tx) -> bool {
    match e.key {
        Key::Command('q') => tx.quit(),
        Key::Command('/') => s.action(Action::OpenShortcuts),
        Key::Command(c @ '1'..='4') if s.app.shows_workspace() => {
            s.action(Action::Navigate(Section::ALL[c as usize - '1' as usize]))
        }
        Key::Command('a') if e.mods.shift && s.app.accounts.len() > 1 => s.action(
            Action::SwitchAccount((s.app.active + 1) % s.app.accounts.len()),
        ),
        Key::Up | Key::Down if e.mods.alt && s.app.overlay.is_none() => {
            s.action(Action::Step(if matches!(e.key, Key::Up) { -1 } else { 1 }))
        }
        Key::Up
            if tx.focus_within("composer")
                && s.fields.composer.text.is_empty()
                && s.app.overlay.is_none() =>
        {
            let Some(id) = s.app.open.as_ref().filter(|id| !id.is_channel()) else {
                return false;
            };
            let Some(m) = s.app.conversation(id).and_then(|c| {
                c.messages
                    .iter()
                    .rev()
                    .find(|m| m.is_from(s.app.me()) && !m.deleted && m.delivery == Delivery::Sent)
            }) else {
                return false;
            };
            s.action(Action::StartEdit(m.id.clone()));
        }
        Key::Command('w') => tx.close_window(),
        Key::Command('k') => {
            s.action(Action::OpenSwitcher);
            tx.focus("query", false);
        }
        Key::Command('n') => s.action(Action::OpenNewChat),
        Key::Command(',') => s.action(Action::OpenSettings),
        Key::Command('r') => s.action(Action::Refresh),
        Key::Escape => {
            if s.app.overlay.is_some() {
                s.action(Action::CloseOverlay)
            } else if s.action_message.take().is_some() {
                s.confirm = None;
            } else {
                s.action(Action::CancelCompose)
            }
        }
        _ => return false,
    }
    true
}
mod icons;
use icons::*;
#[derive(Clone, Copy)]
struct Theme {
    bg: Color,
    rail: Color,
    field: Color,
    hover: Color,
    active: Color,
    line: Color,
    fg: Color,
    muted: Color,
    accent: Color,
    mention: Color,
    mention_bg: Color,
    on_accent: Color,
}
impl Theme {
    fn new(dark: bool) -> Self {
        let c = |a, b| Color::srgb(if dark { a } else { b });
        Self {
            bg: c(0x0b0b0b, 0xffffff),
            rail: c(0x000000, 0xf6f6f6),
            field: c(0x141414, 0xffffff),
            hover: c(0x1b1b1b, 0xeeeeee),
            active: c(0x252525, 0xe3e6e9),
            line: c(0x292929, 0xdddddd),
            fg: c(0xf1f1f1, 0x171717),
            muted: c(0xa0a0a0, 0x626262),
            accent: c(0x85bcfa, 0x1558ae),
            mention: c(0xd0b8ff, 0x6034a5),
            mention_bg: c(0x302440, 0xefe8fc),
            on_accent: c(0x07121d, 0xffffff),
        }
    }
    fn highlight_mention(self, span: rune::Span) -> rune::Span {
        span.color(self.mention).bg(self.mention_bg, 1.5).bold()
    }
    fn button(self, label: impl Into<String>, action: Action) -> El {
        let name = label.into();
        self.control(&name)
            .px(11.)
            .child(label_text(name, 13., 500., self.fg))
            .on_press(move |s: &mut State| s.action(action.clone()))
    }
    fn primary(self, label: &str, action: Action) -> El {
        self.control(label)
            .px(14.)
            .fill(self.accent)
            .hover_fill(self.accent.alpha(0.87))
            .child(label_text(label, 13., 600., self.on_accent))
            .on_press(move |s: &mut State| s.action(action.clone()))
    }
    fn control(self, name: &str) -> El {
        row()
            .role("button")
            .label(name)
            .focusable(true)
            .h(32.)
            .radius(7.)
            .center()
            .gap(6.)
            .hover_fill(self.hover)
    }
    fn tool(self, i: &'static Icon, name: &str, action: Action) -> El {
        self.control(name)
            .w(32.)
            .child(glyph(i, 17., self.muted))
            .on_press(move |s: &mut State| s.action(action.clone()))
    }
    fn field(
        self,
        s: &State,
        key: &str,
        hint: &str,
        access: fn(&mut Fields) -> &mut TextEdit,
    ) -> El {
        let query = key == "query";
        let edit = match key {
            "filter" => &s.fields.filter,
            "query" => &s.fields.query,
            "client" => &s.fields.client,
            "tenant" => &s.fields.tenant,
            "status" => &s.fields.status,
            "relay" => &s.fields.relay,
            "topic" => &s.fields.topic,
            _ => unreachable!(),
        };
        row()
            .h(36.)
            .px(10.)
            .center_y()
            .gap(8.)
            .radius(8.)
            .fill(self.field)
            .border(1., self.line)
            .children(matches!(key, "filter" | "query").then(|| glyph(&SEARCH, 15., self.muted)))
            .child(
                text_input(edit, TextStyle::new(13., 400.))
                    .key(key)
                    .label(hint)
                    .w(0.)
                    .grow(1.)
                    .single_line()
                    .placeholder(hint, self.muted)
                    .color(self.fg)
                    .caret_color(self.accent)
                    .on_edit(move |s: &mut State| access(&mut s.fields))
                    .on_submit(move |s: &mut State, _| {
                        if query {
                            let query = s.fields.query.text.clone();
                            s.action(if s.app.overlay == Some(Overlay::NewChat) {
                                Action::SearchPeople(query)
                            } else {
                                Action::SearchMessages(query)
                            });
                        }
                    }),
            )
    }
    fn presence_line(self, presence: &Presence) -> El {
        row()
            .center_y()
            .gap(6.)
            .child(pickers::status_dot(self, presence.availability).key("status-dot"))
            .child(
                line(presence.describe(), 12., 400., self.muted)
                    .w(0.)
                    .grow(1.),
            )
    }

    fn person_avatar(self, s: &State, name: &str, id: Option<&str>, size: f32) -> El {
        let avatar = self.avatar(s, name, id, size);
        let Some(presence) = id.and_then(|id| s.app.presence.get(id)) else {
            return avatar;
        };
        let label = presence.describe();
        el().size(size, size).child(avatar).child(
            el().key("presence-badge")
                .absolute(size - 14., size - 14.)
                .size(15., 15.)
                .radius(8.)
                .fill(self.bg)
                .center()
                .label(&label)
                .help(label)
                .child(pickers::status_dot(self, presence.availability)),
        )
    }

    fn avatar(self, s: &State, name: &str, id: Option<&str>, size: f32) -> El {
        if let Some(crate::app::Image::Ready(uri)) = id.and_then(|id| s.app.photos.get(id))
            && let Some(img) = s.ctx.image(uri)
        {
            return img.size(size, size).radius(size / 2.);
        }
        let mut words = name.split_whitespace();
        let initials = words
            .next()
            .into_iter()
            .chain(words.next_back())
            .filter_map(|w| w.chars().next())
            .collect::<String>()
            .to_uppercase();
        let colors = [0xf1bd9c, 0xa0c8f3, 0xbfb5f5, 0xa0d4bc, 0xe4adc9, 0xcac89d];
        let tint = Color::srgb(colors[name.bytes().map(usize::from).sum::<usize>() % colors.len()]);
        let avatar = el()
            .size(size, size)
            .radius(size / 2.)
            .center()
            .fill(tint)
            .child(label_text(
                initials,
                if size >= 36. { 13. } else { 11. },
                600.,
                Color::srgb(0x242424),
            ));
        if let Some(user) = id
            && !s.app.demo
            && !matches!(
                s.app.photos.get(user),
                Some(crate::app::Image::Missing | crate::app::Image::Loading)
            )
        {
            let user = user.to_owned();
            let account = s.app.active;
            avatar.on_visible(move |s: &mut State, visible, _| {
                if visible && s.app.active == account {
                    s.app.apply(Action::LoadPhoto(user.clone()), &s.ctx);
                }
            })
        } else {
            avatar
        }
    }
}
fn label_text(value: impl Into<String>, size: f32, weight: f32, c: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(c)
}
fn line(value: impl Into<String>, size: f32, weight: f32, c: Color) -> El {
    label_text(value, size, weight, c).truncate_fade().min_w(0.)
}
fn glyph(i: &'static Icon, size: f32, c: Color) -> El {
    icon(i, size).color(c)
}
fn space() -> El {
    el().grow(1.)
}
fn divider(t: Theme) -> El {
    el().w_full().h(1.).fill(t.line)
}
fn scroller(key: &str) -> El {
    col()
        .key(key)
        .h(0.)
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec::default())
}
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let a = &s.app;
    let t = Theme::new(match a.settings.theme {
        ThemeChoice::Light => false,
        ThemeChoice::System => cx.system_dark(),
        _ => true,
    });
    let (width, height) = cx.window_size();
    let narrow = width < COMPACT_WIDTH;
    let inset = cx.titlebar_inset();
    let main = if a.shows_workspace() {
        let show_sidebar = if narrow {
            a.open.is_none() || s.compact_list
        } else {
            !s.sidebar_hidden
        };
        let split = show_sidebar && !narrow;
        let sidebar = if narrow {
            width
        } else {
            (width * 0.266).clamp(284., 358.)
        };
        let pane_width = if split { width - sidebar - 1. } else { width };
        row()
            .w_full()
            .h_full()
            .children(show_sidebar.then(|| views::sidebar(s, t, sidebar, inset)))
            .children(split.then(|| el().w(1.).h_full().fill(t.line)))
            .children(
                (!narrow || !show_sidebar)
                    .then(|| views::content(s, t, pane_width, (!show_sidebar).then_some(inset))),
            )
    } else {
        dialogs::signin(s, t)
    };
    let mut root = col().key("wren").w_full().h_full().fill(t.bg).child(main);
    root = root
        .children(pickers::mentions(s, t, width))
        .children(pickers::reactions(s, t));
    if let Some(overlay) = &a.overlay
        && (a.is_signed_in() || !matches!(overlay, Overlay::Settings))
    {
        root = root.child(dialogs::overlay(s, t, overlay, width, height));
    }
    if let Some(toast) = a.toasts.last()
        && a.overlay.is_none()
    {
        let w = (width - 32.).min(520.);
        root = root.child(
            row()
                .absolute((width - w) * 0.5, height - 88.)
                .w(w)
                .px(14.)
                .py(9.)
                .center_y()
                .gap(8.)
                .radius(10.)
                .fill(t.active)
                .border(1., t.line)
                .child(
                    label_text(&toast.text, 13., 500., t.fg)
                        .w(0.)
                        .grow(1.)
                        .max_lines(3),
                )
                .child(t.tool(&X, "Dismiss", Action::DismissToast(toast.id))),
        );
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        backend::{Backend, Command, Event, Waker},
        paths::AppDirs,
        settings::Settings,
    };
    use rune::{Env, Runtime};

    fn demo() -> Runtime<State> {
        let app = App::new(
            AppDirs::under(std::path::Path::new("unused")),
            Settings::default(),
            Waker::default(),
            true,
        );
        let mut rt = Runtime::new(
            State::new(app),
            view,
            (1200., 760.),
            Env {
                scale: 1.,
                system_dark: true,
            },
        );
        rt.poll = Some(poll);
        rt.on_key = Some(key);
        rt.frame(0.);
        rt
    }
    fn click(rt: &mut Runtime<State>, name: &str) {
        let (x, y) = rt.find(name).unwrap_or_else(|| panic!("missing {name}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
    }
    fn picker_keypress(rt: &mut Runtime<State>, key: Key) {
        let event = KeyEvent {
            key,
            mods: Default::default(),
        };
        rt.update(|s, tx| assert!(window_shortcut(s, &event, tx)));
        rt.frame(1. / 60.);
    }

    #[test]
    fn mentions_float_above_the_composer_and_keep_the_rest_of_a_draft() {
        let mut rt = demo();
        click(&mut rt, "composer");
        rt.paste("🙂 Hi @Ad see you");
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        assert!(rt.find("Mentions").is_none());
        let before = rt.presented("composer-box").unwrap().0;
        rt.update(|s, _| s.fields.composer.set_caret("🙂 Hi @Ad".len()));
        rt.settle_all();
        rt.frame(1. / 60.);
        let menu = rt.presented("Mentions").unwrap().0;
        assert!(menu[1] + menu[3] <= before[1]);
        assert_eq!(before, rt.presented("composer-box").unwrap().0);
        click(&mut rt, "mention-0");
        assert_eq!(rt.state.fields.composer.text, "🙂 Hi @Ada Lovelace see you");
        let app = &rt.state.app;
        let draft = &app.drafts[app.open.as_ref().unwrap()];
        assert_eq!(draft.mentions[0].user_id, "u-ada");
        assert!(rt.find("Mentions").is_none());
    }

    #[test]
    fn mentions_in_a_direct_chat_never_fall_back_to_other_chats() {
        let mut rt = demo();
        click(&mut rt, "composer");
        rt.paste("@");
        rt.frame(1. / 60.);
        assert!(rt.find("mention-0").is_some());
        assert!(rt.find("mention-1").is_none());
        rt.paste("Grace");
        rt.frame(1. / 60.);
        assert!(rt.find("Mentions").is_none());
    }

    #[test]
    fn mentions_are_distinct_from_links_in_both_themes() {
        for dark in [false, true] {
            let t = Theme::new(dark);
            let span = t.highlight_mention(rune::Span::new(0, 5));
            assert_ne!(span.color, Some(t.accent));
            assert_ne!(span.color, Some(t.fg));
            assert_eq!(span.bg, Some(t.mention_bg));
        }
    }

    #[test]
    fn channel_picker_requires_access_and_only_queries_the_open_channel() {
        let mut rt = demo();
        let id = ConversationId::Channel {
            team: "t-eng".into(),
            channel: "19:eng-desktop@thread.tacv2".into(),
        };
        let (backend, mut commands) = Backend::recording();
        rt.update(|s, _| {
            s.action(Action::OpenConversation(id.clone()));
            s.app.demo = false;
            s.app.backend = backend;
            s.app.granted = crate::auth::CHANNEL_READ_SCOPE.into();
        });
        rt.frame(1. / 60.);
        click(&mut rt, "composer");
        rt.paste("@");
        rt.frame(1. / 60.);
        assert!(rt.find("enable-channel-mentions").is_some());
        assert!(rt.find("mention-0").is_none());
        assert!(
            !std::iter::from_fn(|| commands.try_recv().ok()).any(|cmd| matches!(
                cmd,
                Command::SignIn { .. }
                    | Command::Fetch {
                        resource: crate::sync::Resource::ChannelMembers { .. },
                        ..
                    }
            ))
        );
        click(&mut rt, "enable-channel-mentions");
        assert_eq!(
            rt.state.app.overlay,
            Some(Overlay::Consent(crate::auth::CHANNEL_MEMBERS_SCOPE))
        );
        rt.update(|s, _| {
            s.app.overlay = None;
            s.app.granted.push_str(" ChannelMember.Read.All");
            s.fields.composer = TextEdit::default();
            s.app
                .conversations
                .get_mut(&id)
                .unwrap()
                .channel_members
                .clear();
        });
        rt.frame(1. / 60.);
        click(&mut rt, "composer");
        rt.paste("@");
        rt.frame(1. / 60.);
        rt.paste("Gr");
        rt.frame(1. / 60.);
        assert!(rt.find("mention-0").is_none());
        let fetches = std::iter::from_fn(|| commands.try_recv().ok())
            .filter_map(|cmd| match cmd {
                Command::Fetch {
                    resource: crate::sync::Resource::ChannelMembers { team, channel },
                    trigger: crate::sync::Trigger::Opened,
                } => Some(ConversationId::Channel { team, channel }),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(fetches, std::slice::from_ref(&id));
        rt.update(|s, _| {
            s.app.handle(
                Event::ChannelMembers {
                    conversation: id,
                    members: vec![Member {
                        user_id: "u-grace".into(),
                        display_name: "Grace Hopper".into(),
                        email: None,
                    }],
                },
                &s.ctx,
            );
            s.notified.store(true, std::sync::atomic::Ordering::Release);
        });
        rt.frame(1. / 60.);
        assert!(rt.find("mention-0").is_some());
        assert!(rt.find("mention-1").is_none());
        picker_keypress(&mut rt, Key::Tab);
        assert_eq!(rt.state.fields.composer.text, "@Grace Hopper ");
    }

    #[test]
    fn mention_keys_do_not_send_or_cancel_the_draft() {
        let mut rt = demo();
        let id = ConversationId::Chat("19:demo-launch@thread.v2".into());
        rt.update(|s, _| s.action(Action::OpenConversation(id.clone())));
        rt.frame(1. / 60.);
        let count = rt.state.app.conversations[&id].messages.len();
        click(&mut rt, "composer");
        rt.paste("person@example.org");
        rt.frame(1. / 60.);
        assert!(rt.find("Mentions").is_none());
        rt.paste(" @");
        rt.frame(1. / 60.);
        picker_keypress(&mut rt, Key::Escape);
        assert!(rt.find("Mentions").is_none());
        assert_eq!(rt.state.fields.composer.text, "person@example.org @");
        rt.paste("Ad");
        rt.frame(1. / 60.);
        picker_keypress(&mut rt, Key::Enter);
        assert!(rt.state.fields.composer.text.ends_with("@Ada Lovelace "));
        rt.paste("@");
        rt.frame(1. / 60.);
        picker_keypress(&mut rt, Key::Down);
        picker_keypress(&mut rt, Key::Tab);
        assert!(
            rt.state
                .fields
                .composer
                .text
                .ends_with("@Ada Lovelace @Grace Hopper ")
        );
        assert!(rt.find("Mentions").is_none());
        assert_eq!(count, rt.state.app.conversations[&id].messages.len());
    }

    #[test]
    fn presence_dots_follow_known_people_and_keep_activity_labels() {
        let mut rt = demo();
        rt.update(|s, _| {
            s.app.demo = false;
            s.app.presence.insert(
                "u-ada".into(),
                Presence {
                    availability: Availability::Busy,
                    activity: Some("InAMeeting".into()),
                    ..Default::default()
                },
            );
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        assert!(rt.find("my-status/status-dot").is_some());
        assert!(rt.find("peer-status/status-dot").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("In a meeting"))
        );
        let peer = "c-19:demo-ada@unq.gbl.spaces/presence-badge";
        assert!(rt.find(peer).is_some());
        assert!(
            rt.find("c-19:demo-launch@thread.v2/presence-badge")
                .is_none()
        );
        rt.update(|s, _| {
            s.app.presence.remove("u-ada");
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        assert!(rt.find(peer).is_none());
        assert!(rt.find("peer-status/status-dot").is_none());
    }

    #[test]
    fn availability_popup_and_call_options_use_the_existing_actions() {
        let mut rt = demo();
        click(&mut rt, "settings");
        click(&mut rt, "availability");
        assert!(rt.find("status-1").is_some());
        picker_keypress(&mut rt, Key::Escape);
        assert_eq!(rt.state.app.overlay, Some(Overlay::Settings));
        assert!(rt.find("status-1").is_none());
        click(&mut rt, "availability");
        click(&mut rt, "status-1");
        assert_eq!(
            rt.state.app.my_presence.as_ref().unwrap().availability,
            Availability::Busy
        );
        assert!(rt.find("status-1").is_none());
        click(&mut rt, "availability");
        picker_keypress(&mut rt, Key::Up);
        picker_keypress(&mut rt, Key::Enter);
        assert_eq!(
            rt.state.app.my_presence.as_ref().unwrap().availability,
            Availability::Available
        );
        click(&mut rt, "settings-Calls");
        rt.settle_all();
        rt.frame(1. / 60.);
        click(&mut rt, "calls-browser");
        assert_eq!(
            rt.state.app.settings.calls.open_in,
            crate::calling::CallsOpenIn::Browser
        );
        let before = rt.state.app.settings.calls.clone();
        click(&mut rt, "dock-calls");
        assert_ne!(before.dock, rt.state.app.settings.calls.dock);
        click(&mut rt, "call-profiles");
        let after = &rt.state.app.settings.calls;
        assert_eq!(before.open_in, after.open_in);
        assert_ne!(before.dock, after.dock);
        assert_ne!(before.profile_per_account, after.profile_per_account);
    }

    #[test]
    fn header_tracks_window_controls_and_compact_navigation() {
        let mut rt = demo();
        rt.set_titlebar_inset(80.);
        rt.set_viewport((760., 600.), 2.);
        rt.settle_all();
        rt.frame(1. / 60.);
        let logo = rt.find("wren-logo").unwrap().0;
        assert!(logo - 14. >= 92.);
        assert!(rt.find("wren-title").unwrap().0 > logo + 14.);
        assert!(rt.find("search").unwrap().0 > rt.find("wren-title").unwrap().0 + 40.);
        let hint = rt.presented("newline-hint").unwrap().0;
        let send = rt.presented("send").unwrap().0;
        assert!((send[0] - hint[0] - hint[2] - 16.).abs() < 1.);
        rt.set_titlebar_inset(0.);
        rt.frame(1. / 60.);
        assert!((logo - rt.find("wren-logo").unwrap().0 - 80.).abs() < 1.);
        rt.set_titlebar_inset(80.);
        rt.set_viewport((380., 600.), 2.);
        rt.settle_all();
        rt.frame(1. / 60.);
        assert!(rt.find("back").unwrap().0 - 16. >= 92.);
        assert!(rt.find("newline-hint").is_none());
        assert!(rt.find("send").is_some());
        click(&mut rt, "back");
        assert!(rt.find("wren-logo").unwrap().0 - 14. >= 92.);
    }

    #[test]
    fn sidebar_shortcut_keeps_the_chat_and_draft() {
        let mut rt = demo();
        rt.set_titlebar_inset(80.);
        rt.settle_all();
        rt.frame(1. / 60.);
        let open = rt.state.app.open.clone();
        let mut event = KeyEvent {
            key: Key::Command('b'),
            mods: Default::default(),
        };
        event.mods.cmd = true;
        let toggle = |rt: &mut Runtime<State>| {
            rt.update(|s, tx| assert!(window_shortcut(s, &event, tx)));
            rt.frame(1. / 60.);
        };
        click(&mut rt, "composer");
        rt.paste("draft text");
        rt.frame(1. / 60.);
        let width = rt.presented("content").unwrap().0[2];
        toggle(&mut rt);
        assert!(rt.find("sidebar").is_none());
        assert!(rt.presented("content").unwrap().0[2] > width);
        assert!(rt.find("show-sidebar").unwrap().0 >= 108.);
        toggle(&mut rt);
        assert!(rt.find("sidebar").is_some());
        assert_eq!(open, rt.state.app.open);
        assert_eq!(rt.state.fields.composer.text, "draft text");
        toggle(&mut rt);
        click(&mut rt, "show-sidebar");
        assert!(rt.find("sidebar").is_some());
        rt.state.compact = true;
        rt.set_viewport((500., 600.), 1.);
        rt.settle_all();
        rt.frame(1. / 60.);
        toggle(&mut rt);
        assert!(rt.find("sidebar").is_some());
        assert!(rt.find("content").is_none());
        toggle(&mut rt);
        assert!(rt.find("composer").is_some());
        assert_eq!(rt.state.fields.composer.text, "draft text");
        click(&mut rt, "back");
        click(&mut rt, "settings");
        rt.update(|s, tx| assert!(!window_shortcut(s, &event, tx)));
    }

    #[test]
    fn control_command_f_requires_both_modifiers() {
        let mut tx = Tx::default();
        let mut event = KeyEvent {
            key: Key::Command('f'),
            mods: Default::default(),
        };
        event.mods.cmd = true;
        assert!(!full_screen_shortcut(&event, &mut tx));
        event.mods.ctrl = true;
        assert!(full_screen_shortcut(&event, &mut tx));
        event.key = Key::Text("F".into());
        assert!(full_screen_shortcut(&event, &mut tx));
        event.mods.cmd = false;
        assert!(!full_screen_shortcut(&event, &mut tx));
    }

    #[test]
    fn native_navigation_and_permissions() {
        let mut rt = demo();
        for (tab, section) in [
            ("Teams", Section::Teams),
            ("Calendar", Section::Calendar),
            ("Calls", Section::Calls),
            ("Chats", Section::Chats),
        ] {
            click(&mut rt, tab);
            assert_eq!(rt.state.app.section, section);
        }
        click(&mut rt, "settings");
        assert_eq!(rt.state.app.overlay, Some(Overlay::Settings));
        click(&mut rt, "settings-Permissions");
        assert!(rt.state.page == Page::Permissions);
        assert!(rt.find("grant-remaining").is_none());
        click(&mut rt, "close-dialog");
        assert!(rt.state.app.overlay.is_none());
    }
    #[test]
    fn composer_expands_upward_without_replaying_existing_controls() {
        let mut rt = demo();
        click(&mut rt, "composer");
        rt.paste("Draft text");
        rt.settle_all();
        rt.frame(1. / 60.);
        let controls = [
            "composer",
            "composer-toolbar",
            "paste-image",
            "toggle-emoji",
            "newline-hint",
            "send",
        ];
        let initial = controls.map(|k| rt.presented(k).unwrap());
        let bounds = |rt: &Runtime<State>| rt.presented("composer-box").unwrap().0;
        let base = bounds(&rt);
        let check = |rt: &Runtime<State>| {
            for (key, (rect, opacity)) in controls.iter().zip(initial) {
                let (now, alpha) = rt.presented(key).unwrap();
                assert_eq!(alpha, opacity, "{key} faded");
                assert!(
                    rect.iter().zip(now).all(|(a, b)| (a - b).abs() < 0.01),
                    "{key} moved from {rect:?} to {now:?}"
                );
            }
            let box_rect = bounds(rt);
            assert!((box_rect[1] + box_rect[3] - base[1] - base[3]).abs() < 0.01);
        };
        let animate = |rt: &mut Runtime<State>, existing: Option<&str>| {
            let previous = existing.map(|key| (key, rt.presented(key).unwrap()));
            for _ in 0..12 {
                check(rt);
                if let Some((key, (rect, opacity))) = previous {
                    let (now, alpha) = rt.presented(key).unwrap();
                    assert_eq!(alpha, opacity);
                    assert!((now[1] - rect[1]).abs() < 0.01, "{key} moved");
                }
                rt.frame(1. / 60.);
            }
            rt.settle_all();
            rt.frame(1. / 60.);
            check(rt);
        };
        click(&mut rt, "toggle-emoji");
        assert!(rt.presented("emoji-row").unwrap().1 < 1.);
        assert!(bounds(&rt)[1] < base[1]);
        animate(&mut rt, None);
        let emoji_top = bounds(&rt)[1];
        click(&mut rt, "composer");
        rt.paste_content(
            rune::ClipboardContent::new("")
                .with_image(rune::ClipboardImage::from_rgba(1, 1, &[255; 4]).unwrap()),
        );
        rt.frame(1. / 60.);
        assert!(rt.presented("draft-images").unwrap().1 < 1.);
        assert!(bounds(&rt)[1] < emoji_top);
        animate(&mut rt, Some("emoji-row"));
        click(&mut rt, "toggle-emoji");
        animate(&mut rt, None);
        click(&mut rt, "toggle-emoji");
        animate(&mut rt, Some("draft-images"));
        click(&mut rt, "toggle-emoji");
        animate(&mut rt, Some("draft-images"));
        assert_eq!(rt.state.fields.composer.text, "Draft text");
    }

    #[test]
    fn composer_pastes_image_snapshot_once_and_keeps_text_editing_native() {
        let mut rt = demo();
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        let (backend, mut commands) = Backend::recording();
        rt.update(|s, _| {
            s.app.backend = backend;
            s.ctx.cache = Some(rune::ImageCache::new(Arc::new(|| {})));
        });
        let chat = rt.state.app.open.clone().unwrap();
        click(&mut rt, "composer");
        rt.paste("hello 👋");
        rt.frame(0.);
        let image = rune::ClipboardImage::from_rgba(2, 1, &[200; 8]).unwrap();
        for fallback in ["", "https://example.com/image.png"] {
            clipboard.set_content(rune::ClipboardContent::new(fallback).with_image(image.clone()));
            rt.update(|_, tx| tx.request_paste());
            rt.frame(0.);
            clipboard.set_content(rune::ClipboardContent::new("changed"));
            assert_eq!(rt.state.fields.composer.text, "hello 👋");
            assert_eq!(rt.state.app.drafts[&chat].pending_pastes, 1);
            assert!(rt.find("pending-image").is_some());
            rt.update(|s, _| s.send());
            let Command::Paste {
                conversation,
                range,
                text,
                image: snapshot,
            } = commands.try_recv().unwrap()
            else {
                panic!("expected image paste")
            };
            assert_eq!(conversation, chat);
            assert!(matches!(&snapshot, PasteSource::Snapshot(i) if i == &image));
            assert!(commands.try_recv().is_err());
            let result = crate::clipboard::read_image(snapshot);
            rt.update(|s, _| {
                s.app.handle(
                    Event::Pasted {
                        conversation,
                        range,
                        text,
                        image: result,
                    },
                    &s.ctx,
                );
                s.dirty = true;
            });
            rt.frame(0.);
            let thumbnail = rt.state.thumbnails.values().next().unwrap();
            assert_eq!(thumbnail.wait().unwrap(), [2, 1]);
            assert_eq!(rt.state.app.drafts[&chat].pending_pastes, 0);
        }
        assert_eq!(rt.state.app.drafts[&chat].images.len(), 2);
        assert_eq!(rt.state.thumbnails.len(), 1);
        // The zero-time frames above haven't revealed the thumbnail yet.
        // Click during the expansion, once its centre is visible.
        for _ in 0..8 {
            rt.frame(1. / 60.);
        }
        let [_, y, _, h] = rt.presented("preview-image-0").unwrap().0;
        let [_, top, _, height] = rt.presented("image-slot").unwrap().0;
        assert!((top..top + height).contains(&(y + h / 2.)));
        click(&mut rt, "preview-image-0");
        assert!(matches!(
            rt.state.app.overlay,
            Some(Overlay::ImagePreview(_))
        ));
        click(&mut rt, "close-dialog");
        rt.settle_all();
        rt.frame(1. / 60.);
        assert!(rt.state.app.overlay.is_none());
        click(&mut rt, "remove-image-0");
        assert!(rt.state.app.overlay.is_none());
        assert_eq!(rt.state.app.drafts[&chat].images.len(), 1);
        click(&mut rt, "remove-image-0");
        assert!(rt.state.thumbnails.is_empty());
        assert!(rt.find("draft-images").is_none());
        assert_eq!(rt.state.fields.composer.text, "hello 👋");
    }

    #[test]
    fn sending_a_draft_keeps_the_image_visible_without_opening_a_preview() {
        let mut rt = demo();
        let image = crate::clipboard::encode_rgba(1, 1, &[10, 20, 30, 255]).unwrap();
        let uri = image.uri();
        rt.update(|s, _| {
            s.ctx.cache = Some(rune::ImageCache::new(Arc::new(|| {})));
            let id = s.app.open.clone().unwrap();
            s.app.drafts.entry(id).or_default().images.push(image);
            s.dirty = true;
        });
        rt.frame(0.);
        assert!(rt.state.thumbnails.contains_key(&uri));
        assert!(!images::contains(&rt.state.ctx, &uri));
        rt.settle_all();
        rt.frame(1. / 60.);
        click(&mut rt, "send");
        assert!(images::contains(&rt.state.ctx, &uri));
        rt.frame(1. / 60.);
        assert!(rt.state.thumbnails.is_empty());
        assert!(matches!(
            rt.state.app.media.get(&uri),
            Some(crate::app::Image::Ready(_))
        ));
    }

    #[test]
    fn paste_image_button_explains_empty_clipboard() {
        let mut rt = demo();
        let (backend, mut commands) = Backend::recording();
        rt.update(|s, _| s.app.backend = backend);
        click(&mut rt, "paste-image");
        let Command::Paste {
            conversation,
            range,
            text,
            image: PasteSource::Clipboard,
        } = commands.try_recv().unwrap()
        else {
            panic!("expected clipboard request")
        };
        rt.update(|s, _| {
            s.app.handle(
                Event::Pasted {
                    conversation,
                    range,
                    text,
                    image: Ok(None),
                },
                &s.ctx,
            );
            s.dirty = true;
        });
        rt.frame(0.);
        assert!(rt.find("pending-image").is_none());
        assert!(
            rt.state
                .app
                .toasts
                .iter()
                .any(|t| t.text.contains("Copy an image"))
        );
    }

    #[test]
    fn inline_images_load_on_visibility_once_and_retry_only_on_request() {
        let mut rt = demo();
        let (backend, mut commands) = Backend::recording();
        let hosted =
            "https://graph.microsoft.com/v1.0/chats/c/messages/m/hostedContents/img/$value";
        let earlier = hosted.replace("/img/", "/older/");
        let mut media = || {
            std::iter::from_fn(|| commands.try_recv().ok())
                .filter_map(|cmd| {
                    if let Command::Media(url) = cmd {
                        Some(url)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        rt.update(|s, _| {
            s.app.demo = false;
            s.app.backend = backend;
            s.ctx.cache = Some(rune::ImageCache::new(Arc::new(|| {})));
            let id = s.app.open.clone().unwrap();
            let rows = &mut s.app.conversations.get_mut(&id).unwrap().messages;
            *rows = (0..60)
                .map(|i| Message {
                    id: format!("media-{i}"),
                    created: i,
                    author_id: Some("u-ada".into()),
                    body: match i {
                        0 => crate::html::parse(&format!(r#"<img src="{earlier}">"#)),
                        59 => crate::html::parse(&format!(
                            r#"<img src="https://outside.example/pixel">
                        <img src="{hosted}" width="160" height="90" alt="Photo">
                        <img src="{hosted}" width="160" height="90">"#
                        )),
                        _ => crate::html::RichText::plain("Some context"),
                    },
                    ..Default::default()
                })
                .collect();
            s.app.scroll_to_end = 1;
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        // Rune delivers visibility callbacks on the frame after layout.
        rt.frame(1. / 60.);
        assert_eq!(media(), [hosted]);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("External image blocked"))
        );
        rt.update(|s, _| {
            s.app.handle(
                Event::Media {
                    url: hosted.into(),
                    bytes: None,
                },
                &s.ctx,
            );
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        assert!(media().is_empty());
        let click_label = |rt: &mut Runtime<State>, label: &str| {
            let [x, y, w, h] = rt
                .elements()
                .iter()
                .find(|e| e.label.as_deref() == Some(label))
                .unwrap()
                .rect;
            rt.pointer_down(x + w / 2., y + h / 2.);
            rt.pointer_up(x + w / 2., y + h / 2.);
            rt.frame(1. / 60.);
        };
        click_label(&mut rt, "Retry image");
        assert_eq!(media(), [hosted]);
        rt.update(|s, _| {
            s.app.handle(
                Event::Media {
                    url: hosted.into(),
                    bytes: Some(include_bytes!("../packaging/linux/wren-256.png").to_vec()),
                },
                &s.ctx,
            );
            s.ctx.images.borrow().back().unwrap().1.wait().unwrap();
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        click_label(&mut rt, "Photo");
        assert!(matches!(
            rt.state.app.overlay,
            Some(Overlay::ImagePreview(_))
        ));
        click(&mut rt, "close-dialog");
        assert!(media().is_empty());
        rt.update(|_, tx| tx.scroll_to_instant("history", 0., 0.));
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        assert_eq!(media(), [earlier]);
        rt.update(|_, tx| tx.scroll_to_bottom_instant("history"));
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        assert!(media().is_empty());
    }

    #[test]
    fn forwarded_message_renders_the_original_list_without_a_cover_note() {
        let mut rt = demo();
        let (backend, mut commands) = Backend::recording();
        let raw = serde_json::from_value(serde_json::json!({
            "id": "forward",
            "from": {"user": {"displayName": "Ada"}},
            "body": {"contentType": "html", "content": "<attachment id=\"42\"></attachment>"},
            "attachments": [{
                "id": "42", "contentType": "forwardedMessageReference",
                "content": serde_json::json!({
                    "originalMessageSender": {"user": {"id": "original", "displayName": "Grace Hopper"}},
                    "originalSentDateTime": "2026-10-10T09:00:00Z",
                    "originalMessageContent": "<p>Review notes</p><ol><li>Check <b>links</b></li><li>Publish</li></ol>"
                }).to_string()
            }]
        })).unwrap();
        rt.update(|s, _| {
            s.app.demo = false;
            s.app.backend = backend;
            let id = s.app.open.clone().unwrap();
            s.app.conversations.get_mut(&id).unwrap().messages =
                vec![crate::graph::convert::message(raw, Some(&id))];
            s.dirty = true;
        });
        for w in [1200., 380.] {
            rt.set_viewport((w, 750.), 1.);
            rt.settle_all();
            rt.frame(1. / 60.);
            let elements = rt.elements();
            let sent = time::date_time(time::parse_iso("2026-10-10T09:00:00Z").unwrap());
            let [ax, ay, aw, ah] = rt
                .presented("forward/attachment-0/forward-avatar")
                .unwrap()
                .0;
            assert_eq!((aw, ah), (24., 24.));
            for value in [
                "Ada",
                "Forwarded from Grace Hopper",
                &sent,
                "Review notes",
                "1.  Check links",
                "2.  Publish",
            ] {
                let element = elements
                    .iter()
                    .find(|e| e.text.as_deref() == Some(value))
                    .unwrap_or_else(|| panic!("missing {value}"));
                let [x, _, width, _] = element.rect;
                assert!(width > 0. && x + width <= w);
            }
            assert!(elements.iter().any(|e| e.text.as_deref() == Some("GH")
                && (ax..ax + aw).contains(&e.rect[0])
                && (ay..ay + ah).contains(&e.rect[1])));
        }
        assert_eq!(
            std::iter::from_fn(|| commands.try_recv().ok())
                .filter(|c| matches!(c, Command::Photo(id) if id == "original"))
                .count(),
            1
        );
    }

    #[test]
    fn attachment_cards_stay_with_the_text_and_fit_narrow_windows() {
        let mut rt = demo();
        rt.update(|s, _| {
            let id = s.app.open.clone().unwrap();
            s.app.conversations.get_mut(&id).unwrap().messages = vec![Message {
                id: "files".into(),
                body: crate::html::RichText::plain("Release files"),
                attachments: [
                    "Release.zip",
                    "Very long filename that should truncate before the external link icon.pdf",
                    "Notes",
                ]
                .into_iter()
                .map(|name| Attachment {
                    id: name.into(),
                    kind: AttachmentKind::File,
                    name: Some(name.into()),
                    content_type: None,
                    url: (name != "Notes").then(|| "https://example.com/file".into()),
                })
                .collect(),
                ..Default::default()
            }];
            s.dirty = true;
        });
        for w in [1200., 380.] {
            rt.set_viewport((w, 750.), 1.);
            rt.settle_all();
            rt.frame(1. / 60.);
            let [x, _, width, _] = rt.presented("files/attachment-0").unwrap().0;
            let body_x = rt
                .elements()
                .iter()
                .find(|e| e.text.as_deref() == Some("Release files"))
                .unwrap()
                .rect[0];
            assert!((x - body_x).abs() < 1. && width <= 344. && x + width <= w);
            let elements = rt.elements();
            for label in ["ZIP archive", "PDF document", "File · Link unavailable"] {
                assert!(elements.iter().any(|e| e.text.as_deref() == Some(label)));
            }
            let can_open = |label| {
                elements
                    .iter()
                    .any(|e| e.label.as_deref() == Some(label) && e.role == "button")
            };
            assert!(can_open("Open Release.zip"));
            assert!(!can_open("Open Notes"));
        }
    }

    #[test]
    fn unread_divider_reveals_the_first_new_virtual_row() {
        let mut rt = demo();
        let id = ConversationId::Chat("19:demo-katherine@unq.gbl.spaces".into());
        rt.update(|s, _| {
            let chat = s
                .app
                .chats
                .iter_mut()
                .find(|c| c.id == id.chat_id().unwrap())
                .unwrap();
            chat.last_read = Some(25);
            chat.preview.as_mut().unwrap().at = 100;
            s.app.conversations.get_mut(&id).unwrap().messages = (1..=100)
                .map(|n| Message {
                    id: format!("msg-{n}"),
                    created: n,
                    author: "Katherine".into(),
                    author_id: Some("u-katherine".into()),
                    body: crate::html::RichText::plain("Incoming"),
                    ..Default::default()
                })
                .collect();
            s.action(Action::OpenConversation(id));
        });
        rt.frame(1. / 60.);
        let first = rt
            .presented("msg-26/unread-divider")
            .expect("visible on entry");
        // settle_all explicitly forces stick-bottom panes to the end. Advance
        // normal frames instead to check that the reader stays at the divider.
        for _ in 0..12 {
            rt.frame(1. / 60.);
        }
        assert_eq!(rt.presented("msg-26/unread-divider"), Some(first));
        let (_, y) = rt
            .find("msg-26/unread-divider")
            .expect("first unread row mounted");
        let [_, top, _, h] = rt.presented("history").unwrap().0;
        assert!(
            (top..top + h).contains(&y),
            "divider at {y}, viewport {top} + {h}"
        );
        assert_eq!(
            rt.elements()
                .iter()
                .filter(|e| e.key.as_deref() == Some("unread-divider"))
                .count(),
            1
        );
    }

    #[test]
    fn message_actions_float_in_one_row_and_follow_the_pointer() {
        for width in [1200., 380.] {
            let mut rt = demo();
            rt.set_viewport((width, 740.), 1.);
            rt.update(|s, _| {
                let id = s.app.open.clone().unwrap();
                s.app.conversations.get_mut(&id).unwrap().messages = ["first", "mine", "other"]
                    .into_iter()
                    .map(|name| Message {
                        id: name.into(),
                        author_id: Some(if name == "mine" { "u-me" } else { "u-ada" }.into()),
                        body: crate::html::RichText::plain(name),
                        ..Default::default()
                    })
                    .collect();
                s.dirty = true;
            });
            rt.settle_all();
            rt.frame(1. / 60.);
            let rows = |rt: &Runtime<State>| {
                ["first", "mine", "other"].map(|k| rt.presented(k).unwrap().0)
            };
            let before = rows(&rt);
            assert!(rt.find("message-actions").is_none());
            let over = |rt: &mut Runtime<State>, key| {
                let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
                rt.pointer_move(x, y);
                rt.frame(1. / 60.);
                rt.frame(1. / 60.);
            };
            over(&mut rt, "mine");
            let [x, y, w, h] = rt.presented("mine/message-actions").unwrap().0;
            assert!(x >= before[1][0] && x + w <= width);
            assert_eq!(before, rows(&rt));
            for name in QUICK_REACTIONS.into_iter().chain([
                "more-reactions",
                "Reply",
                "Copy text",
                "Edit",
                "Delete",
            ]) {
                let (_, cy) = rt.find(name).unwrap_or_else(|| panic!("missing {name}"));
                assert!((cy - y - h / 2.).abs() < 1.);
                over(&mut rt, name);
                assert_eq!(rt.state.action_message.as_deref(), Some("mine"), "{name}");
            }
            // Moving across padding and separators must not activate the previous row.
            for dx in (2..w as i32 - 2).step_by(4) {
                rt.pointer_move(x + dx as f32, y + h / 2.);
                rt.frame(1. / 60.);
                assert_eq!(rt.state.action_message.as_deref(), Some("mine"), "at {dx}");
            }
            click(&mut rt, "Delete");
            assert!(rt.find("Delete?").is_some());
            over(&mut rt, "other");
            assert!(rt.find("other/message-actions").is_some());
            assert!(rt.find("Edit").is_none() && rt.find("Delete?").is_none());
            assert!(rt.state.confirm.is_none());
            over(&mut rt, "composer");
            assert!(rt.find("message-actions").is_none());
            let clipboard = rune::clipboard::memory();
            rt.use_clipboard(&clipboard);
            over(&mut rt, "other");
            click(&mut rt, "Copy text");
            rt.frame(1. / 60.);
            assert_eq!(
                clipboard.text().as_deref().map(String::as_str),
                Some("other")
            );
            over(&mut rt, "composer");
            over(&mut rt, "other");
            over(&mut rt, "Reply");
            click(&mut rt, "Reply");
            let chat = rt.state.app.open.as_ref().unwrap();
            assert_eq!(rt.state.app.drafts[chat].reply_to.as_deref(), Some("other"));
        }
    }

    #[test]
    fn actions_stay_accessible_when_a_long_message_starts_above_the_viewport() {
        let mut rt = demo();
        rt.update(|s, _| {
            let id = s.app.open.clone().unwrap();
            s.app.conversations.get_mut(&id).unwrap().messages = vec![Message {
                id: "long".into(),
                body: crate::html::RichText::plain(&"long text\n".repeat(90)),
                ..Default::default()
            }];
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        let [x, y, w, h] = rt.presented("history").unwrap().0;
        assert!(rt.presented("long").unwrap().0[1] < y);
        rt.pointer_move(x + 80., y + h / 2.);
        for _ in 0..3 {
            rt.frame(1. / 60.);
        }
        let [left, top, width, height] = rt.presented("message-actions").unwrap().0;
        assert!(
            top >= y && top + height <= y + h && left >= x && left + width <= x + w,
            "{left} {top} {width} {height}"
        );
        click(&mut rt, "👍");
        assert!(
            !rt.state.app.conversations[rt.state.app.open.as_ref().unwrap()].messages[0]
                .reactions
                .is_empty()
        );
    }

    #[test]
    fn keyboard_actions_on_a_channel_reply_target_the_thread() {
        let mut rt = demo();
        let id = ConversationId::Channel {
            team: "t-eng".into(),
            channel: "19:eng-desktop@thread.tacv2".into(),
        };
        rt.update(|s, _| {
            s.action(Action::OpenConversation(id.clone()));
            let thread = s.app.conversations.get_mut(&id).unwrap();
            thread.messages = vec![Message {
                id: "post".into(),
                body: crate::html::RichText::plain("Post"),
                replies: vec![Message {
                    id: "child".into(),
                    reply_to: Some("post".into()),
                    author_id: Some("u-me".into()),
                    body: crate::html::RichText::plain("Answer"),
                    ..Default::default()
                }],
                ..Default::default()
            }];
            thread.expanded.insert("post".into());
        });
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        rt.update(|_, tx| tx.focus("child", true));
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        assert!(rt.find("child/message-actions").is_some());
        assert!(rt.find("Edit").is_none() && rt.find("Delete").is_none());
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Default::default(),
        });
        rt.frame(1. / 60.);
        assert!(rt.find("child/message-actions").is_some());
        click(&mut rt, "Reply");
        assert_eq!(rt.state.app.drafts[&id].reply_to.as_deref(), Some("post"));
    }

    #[test]
    fn more_reactions_search_and_toggle_stay_on_the_original_message() {
        let mut rt = demo();
        rt.set_viewport((380., 420.), 1.);
        let chat = rt.state.app.open.clone().unwrap();
        rt.update(|s, _| {
            s.app.conversations.get_mut(&chat).unwrap().messages = ["one", "two"]
                .into_iter()
                .map(|name| Message {
                    id: name.into(),
                    author_id: Some(if name == "one" { "u-me" } else { "u-ada" }.into()),
                    body: crate::html::RichText::plain(name),
                    ..Default::default()
                })
                .collect();
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        click(&mut rt, "composer");
        rt.paste("unsent");
        rt.frame(1. / 60.);
        assert_eq!(rt.state.fields.composer.text, "unsent");
        let open = |rt: &mut Runtime<State>| {
            rt.settle_all();
            rt.frame(1. / 60.);
            let (x, y) = rt.find("one").unwrap();
            rt.pointer_move(x, y);
            rt.frame(1. / 60.);
            rt.frame(1. / 60.);
            click(rt, "more-reactions");
            rt.frame(1. / 60.);
            let [x, y, w, h] = rt.presented("reaction-picker").unwrap().0;
            assert!(x >= 0. && y >= 0. && x + w <= 380. && y + h <= 420.);
            assert!(
                rt.elements()
                    .iter()
                    .filter(|e| e.role == "button" && e.path.contains("reaction-scroll"))
                    .count()
                    < 300
            );
            let (x, y) = rt.find("two").unwrap();
            rt.pointer_move(x, y);
            rt.frame(1. / 60.);
            assert_eq!(rt.state.action_message.as_deref(), Some("one"));
        };
        open(&mut rt);
        rt.paste(":rocket:");
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        assert!(rt.find("🎉").is_none());
        click(&mut rt, "🚀");
        assert!(rt.find("reaction-picker").is_none());
        let messages = &rt.state.app.conversations[&chat].messages;
        assert_eq!(messages[0].reactions[0].emoji, "🚀");
        assert!(messages[1].reactions.is_empty());
        open(&mut rt);
        rt.paste("🚀");
        rt.frame(1. / 60.);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Default::default(),
        });
        rt.frame(1. / 60.);
        assert!(
            rt.state.app.conversations[&chat].messages[0]
                .reactions
                .is_empty()
        );
        open(&mut rt);
        rt.paste("no such reaction");
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        assert!(rt.find("reaction-scroll").is_none());
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Default::default(),
        });
        rt.frame(1. / 60.);
        assert!(rt.find("reaction-picker").is_none());
        open(&mut rt);
        rt.pointer_down(1., 1.);
        rt.pointer_up(1., 1.);
        rt.frame(1. / 60.);
        assert!(rt.find("reaction-picker").is_none());
        assert_eq!(rt.state.fields.composer.text, "unsent");
        assert_eq!(rt.state.app.conversations[&chat].messages.len(), 2);
        open(&mut rt);
        rt.update(|s, _| {
            s.app.conversations.get_mut(&chat).unwrap().messages[0].deleted = true;
            s.dirty = true;
        });
        rt.frame(1. / 60.);
        assert!(rt.find("reaction-picker").is_none());
    }

    #[test]
    fn sent_checks_only_appear_on_confirmed_outgoing_messages() {
        let mut rt = demo();
        let wrapped = "A longer message that wraps onto several lines on a narrow display.";
        rt.update(|s, _| {
            let id = s.app.open.clone().unwrap();
            s.app.conversations.get_mut(&id).unwrap().messages = [
                "sent", "grouped", "received", "deleted", "sending", "failed",
            ]
            .into_iter()
            .map(|name| Message {
                id: name.into(),
                author_id: Some(if name == "received" { "u-ada" } else { "u-me" }.into()),
                deleted: name == "deleted",
                delivery: match name {
                    "sending" => Delivery::Sending,
                    "failed" => Delivery::Failed,
                    _ => Delivery::Sent,
                },
                body: crate::html::RichText::plain(if name == "sent" { wrapped } else { name }),
                reactions: if name == "sent" {
                    vec![Reaction {
                        emoji: "👍".into(),
                        users: vec!["u-ada".into()],
                    }]
                } else {
                    vec![]
                },
                ..Default::default()
            })
            .collect();
            s.dirty = true;
        });
        for width in [1200., 380.] {
            rt.set_viewport((width, 780.), 1.);
            rt.settle_all();
            rt.frame(1. / 60.);
            let checks = |rt: &Runtime<State>| {
                ["sent/sent-check", "grouped/sent-check"].map(|key| rt.find(key).unwrap())
            };
            let before = checks(&rt);
            assert!((before[0].0 - before[1].0).abs() < 1.);
            for (value, (x, y)) in [wrapped, "grouped"].into_iter().zip(before) {
                let [left, top, w, _] = rt
                    .elements()
                    .iter()
                    .find(|e| e.text.as_deref() == Some(value))
                    .unwrap()
                    .rect;
                assert!(x > left + w && x < width && (top..top + 20.).contains(&y));
            }
            let (x, y) = rt.find("grouped").unwrap();
            rt.pointer_move(x, y);
            rt.frame(1. / 60.);
            rt.frame(1. / 60.);
            assert!(rt.find("grouped/message-actions").is_some());
            assert_eq!(checks(&rt), before);
        }
        assert_eq!(
            rt.elements()
                .iter()
                .filter(|e| e.key.as_deref() == Some("sent-check"))
                .count(),
            2
        );
    }

    #[test]
    fn drag_and_copy_across_paragraphs_and_messages_in_either_direction() {
        let mut rt = demo();
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        rt.update(|s, _| {
            let id = s.app.open.clone().unwrap();
            s.app.conversations.get_mut(&id).unwrap().messages = ["First\n\nSecond", "Third"]
                .into_iter()
                .map(|body| Message {
                    id: body.into(),
                    author: "Sender".into(),
                    body: crate::html::RichText::plain(body),
                    ..Default::default()
                })
                .collect();
            s.revision += 1;
        });
        rt.frame(1. / 60.);
        let elements = rt.elements();
        let edge = |text, end| {
            let [x, y, w, h] = elements
                .iter()
                .find(|e| e.text.as_deref() == Some(text))
                .unwrap()
                .rect;
            (if end { x + w - 1. } else { x + 1. }, y + h / 2.)
        };
        let first = edge("First", false);
        let last = edge("Third", true);
        for (start, end) in [(first, last), (last, first)] {
            clipboard.set_text("");
            rt.pointer_move(start.0, start.1);
            rt.pointer_down(start.0, start.1);
            rt.pointer_move(end.0, end.1);
            rt.pointer_up(end.0, end.1);
            rt.frame(1. / 60.);
            rt.key(KeyEvent {
                key: Key::Command('c'),
                mods: rune::Mods {
                    cmd: true,
                    ..Default::default()
                },
            });
            rt.frame(1. / 60.);
            assert_eq!(
                clipboard.text().as_deref().map(String::as_str),
                Some("First\n\nSecond\nThird")
            );
        }
    }

    #[test]
    fn chat_follows_the_composer_only_when_pinned() {
        let mut rt = demo();
        rt.set_viewport((1000., 540.), 1.);
        rt.settle_all();
        rt.frame(1. / 60.);
        click(&mut rt, "c-19:demo-launch@thread.v2");
        rt.settle_all();
        rt.frame(1. / 60.);
        let chat = rt.state.app.open.clone().unwrap();
        let last = rt.state.app.conversations[&chat]
            .messages
            .last()
            .unwrap()
            .id
            .clone();
        let top = |rt: &Runtime<State>| rt.presented("composer-box").unwrap().0[1];
        let gap = |rt: &Runtime<State>| {
            let [_, y, _, h] = rt.presented(&last).unwrap().0;
            top(rt) - (y + h)
        };
        let initial_gap = gap(&rt);
        let initial_top = top(&rt);
        let follow = |rt: &mut Runtime<State>| {
            let start = top(rt);
            for _ in 0..15 {
                assert!(
                    (gap(rt) - initial_gap).abs() < 0.1,
                    "chat separated from composer"
                );
                rt.frame(1. / 60.);
            }
            rt.settle_all();
            rt.frame(1. / 60.);
            assert!((gap(rt) - initial_gap).abs() < 0.1);
            assert!(
                (top(rt) - start).abs() > 1.,
                "composer jumped to its final position"
            );
        };

        click(&mut rt, "toggle-emoji");
        follow(&mut rt);
        assert!(top(&rt) < initial_top);
        click(&mut rt, "toggle-emoji");
        follow(&mut rt);
        assert_eq!(top(&rt), initial_top);

        click(&mut rt, "composer");
        rt.paste_content(
            rune::ClipboardContent::new("")
                .with_image(rune::ClipboardImage::from_rgba(1, 1, &[255; 4]).unwrap()),
        );
        rt.frame(1. / 60.);
        follow(&mut rt);
        assert!(top(&rt) < initial_top);

        rt.update(|_, tx| tx.scroll_to_instant("history", 0., 20.));
        rt.frame(1. / 60.);
        assert_eq!(rt.scroll_pinned("history"), Some(false));
        let reading = rt.scroll_offset_f64("history");
        let anchor = rt.presented("messages").unwrap().0[1];
        for _ in 0..2 {
            click(&mut rt, "toggle-emoji");
            for _ in 0..20 {
                assert_eq!(rt.scroll_offset_f64("history"), reading);
                assert_eq!(rt.presented("messages").unwrap().0[1], anchor);
                rt.frame(1. / 60.);
            }
        }
    }

    #[test]
    fn chat_messages_land_on_the_first_frame() {
        fn assert_landed(rt: &mut Runtime<State>) {
            let id = rt.state.app.open.as_ref().unwrap();
            let last = rt.state.app.conversations[id]
                .messages
                .last()
                .unwrap()
                .id
                .clone();
            let first = rt.presented(&last).expect("latest row visible");
            let offset = rt.scroll_offset_f64("history");
            rt.settle_all();
            rt.frame(1. / 60.);
            assert_eq!(
                first,
                rt.presented(&last).unwrap(),
                "{last} moved after appearing"
            );
            assert_eq!(offset, rt.scroll_offset_f64("history"));
            assert_eq!(rt.scroll_at_bottom("history"), Some(true));
        }

        fn receive(rt: &mut Runtime<State>, key: &str) {
            rt.update(|s, _| {
                let conversation = s.app.open.clone().unwrap();
                let created = s.app.conversations[&conversation]
                    .messages
                    .last()
                    .unwrap()
                    .created
                    + 1;
                s.app.handle(
                    Event::Messages {
                        conversation,
                        messages: vec![Message {
                            id: key.into(),
                            author_id: Some("u-ada".into()),
                            author: "Ada".into(),
                            body: crate::html::RichText::plain("Incoming message"),
                            created,
                            ..Default::default()
                        }],
                        merge: crate::backend::Merge::Changes,
                        more: None,
                        cached: false,
                    },
                    &s.ctx,
                );
                s.dirty = true;
            });
            rt.frame(1. / 60.);
        }

        let mut rt = demo();
        rt.set_viewport((1000., 540.), 1.);
        rt.settle_all();
        rt.frame(1. / 60.);
        click(&mut rt, "c-19:demo-launch@thread.v2");
        assert_landed(&mut rt);
        click(&mut rt, "composer");
        rt.paste("Ready to go");
        rt.frame(1. / 60.);
        click(&mut rt, "send");
        assert_landed(&mut rt);
        receive(&mut rt, "incoming");
        assert_landed(&mut rt);

        rt.update(|_, tx| tx.scroll_to_instant("history", 0., 20.));
        rt.frame(1. / 60.);
        assert_eq!(rt.scroll_pinned("history"), Some(false));
        let reading = rt.scroll_offset_f64("history");
        receive(&mut rt, "while-reading");
        assert_eq!(rt.scroll_offset_f64("history"), reading);
    }

    #[test]
    fn composer_paste_and_send_survive_resize() {
        let mut rt = demo();
        let id = rt.state.app.open.clone().unwrap();
        let before = rt.state.app.conversations[&id].messages.len();
        rt.set_viewport((500., 600.), 1.);
        rt.frame(1. / 60.);
        assert!(rt.find("chat-list").is_none());
        click(&mut rt, "composer");
        rt.paste("Rune test 🐦");
        rt.frame(1. / 60.);
        assert_eq!(rt.state.fields.composer.text, "Rune test 🐦");
        click(&mut rt, "send");
        assert!(rt.state.fields.composer.text.is_empty());
        let msgs = &rt.state.app.conversations[&id].messages;
        assert_eq!(msgs.len(), before + 1);
        assert_eq!(msgs.last().unwrap().body.to_plain(), "Rune test 🐦");
    }
    #[test]
    fn filter_and_account_drafts_are_isolated() {
        let mut rt = demo();
        click(&mut rt, "filter");
        rt.paste("Lovelace");
        rt.frame(1. / 60.);
        // Ada is in two group chats as well as her direct conversation.
        assert_eq!(rt.state.chat_indices.len(), 3);
        click(&mut rt, "composer");
        rt.paste("private draft");
        rt.frame(1. / 60.);
        rt.update(|s, _| s.action(Action::SwitchAccount(1)));
        assert!(rt.state.fields.composer.text.is_empty());
        assert!(rt.state.fields.filter.text.is_empty());
        rt.update(|s, _| s.action(Action::SwitchAccount(0)));
        assert_eq!(rt.state.fields.composer.text, "private draft");
    }
    #[test]
    fn waiting_screen_reopens_the_same_authorization_on_a_small_window() {
        let (backend, mut commands) = Backend::recording();
        let mut app = App::with_backend(
            AppDirs::under(std::path::Path::new("unused")),
            Settings::default(),
            Waker::default(),
            backend,
            false,
        );
        let url =
            "https://login.microsoftonline.com/organizations/oauth2/v2.0/authorize?state=fixture";
        app.auth = AuthStatus::WaitingForBrowser { url: url.into() };
        let mut rt = Runtime::new(
            State::new(app),
            view,
            (380., 420.),
            Env {
                scale: 1.,
                system_dark: true,
            },
        );
        rt.poll = Some(poll);
        rt.frame(0.);
        click(&mut rt, "reopen-sign-in");
        let mut reopened = false;
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::ReopenSignIn { url: pending } => {
                    assert_eq!(pending, url);
                    assert!(!reopened);
                    reopened = true;
                }
                Command::SignIn { .. } => panic!("do not replace the pending sign-in"),
                _ => {}
            }
        }
        assert!(reopened);
    }

    #[test]
    fn request_only_missing_user_scopes_then_display_grants() {
        let (backend, mut commands) = Backend::recording();
        let mut app = App::with_backend(
            AppDirs::under(std::path::Path::new("unused")),
            Settings::default(),
            Waker::default(),
            backend,
            false,
        );
        app.auth = AuthStatus::SignedIn {
            account: "me".into(),
            name: "Example".into(),
            username: "user".into(),
        };
        app.granted = "User.Read".into();
        let mut s = State::new(app);
        s.permissions();
        s.action(Action::RequestUserScopes);
        assert!(matches!(commands.try_recv(), Ok(Command::PresenceActive)));
        let Command::SignIn {
            extra_scopes,
            device_code: false,
        } = commands.try_recv().unwrap()
        else {
            panic!("expected interactive sign-in")
        };
        assert_eq!(
            extra_scopes,
            [
                "Chat.Create",
                "Files.ReadWrite",
                "Presence.ReadWrite",
                "OnlineMeetings.Read"
            ]
        );
        s.app.handle(Event::Granted(extra_scopes.join(" ")), &s.ctx);
        s.action(Action::RequestUserScopes);
        assert!(commands.try_recv().is_err());
        assert!(!s.app.has_scope(crate::auth::CHANNEL_READ_SCOPE));
    }
}
