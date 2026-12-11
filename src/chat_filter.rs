use crate::model::{Chat, ChatKind};
/// Whether a chat matches the filter: its title or any member's name.
pub fn matches_filter(chat: &Chat, filter: &str, me: &str) -> bool {
    matches_query(chat, &filter.trim().to_lowercase(), me)
}

pub(crate) fn matches_query(chat: &Chat, filter: &str, me: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    chat.title(me).to_lowercase().contains(filter)
        || chat
            .members
            .iter()
            .any(|m| m.display_name.to_lowercase().contains(filter))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    All,
    Unread,
    Groups,
}

impl Tab {
    pub fn includes(self, chat: &Chat, me: &str) -> bool {
        !chat.hidden
            && match self {
                Self::All => true,
                Self::Unread => chat.is_unread(me),
                Self::Groups => chat.kind == ChatKind::Group,
            }
    }
}
