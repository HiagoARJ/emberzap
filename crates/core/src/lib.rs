//! Contratos compartilhados do ferrozap: modelo de domínio, canal
//! interface↔backend e a interface do armazenamento local.

pub mod bridge;
pub mod call;
pub mod chat_menu;
pub mod link;
pub mod media_ops;
pub mod model;
pub mod status;
pub mod store;

pub use status::{
    CHANNEL_SEARCH_UNAVAILABLE, ChannelCommand, ChannelInfo, ChannelRole, STATUS_BROADCAST,
    STATUS_TTL_SECS, StatusCommand, StatusContactFeed, StatusContent, StatusFeed, StatusItem,
    parse_channel_link,
};

pub use call::{
    ActiveCall, CallCommand, CallDevices, CallDirection, CallLogEntry, CallOutcome, CallRecord,
    CallState, EndCause, group_call_log,
};

pub use bridge::{
    ChatActivity, Command, CommandReceiver, CommandSender, ConnectionState, Event, EventSink,
    Notification, NotifySink, Reply, ReplyReceiver,
};
pub use model::{
    Chat, ChatKind, ChatOverview, ChatPatch, Contact, GalleryQuery, GallerySort, GalleryTab, Jid,
    Media, MediaKind, Message, MessageContent, MessageKey, MessageStatus, PrivacySetting,
    PrivacySettings, PrivacyValue, Profile, Quoted, Reaction, first_url, jid_user,
};
pub use store::{ChatStore, MAX_PINNED, PIN_LIMIT_MESSAGE};

pub use link::{LinkPreview, link_domain};
pub use media_ops::MediaCommand;

pub use chat_menu::{
    ChatList, ChatListRecord, ChatMenuCommand, FetchReport, Forwarded, MessageMarks, MessageReceipt,
};
