//! What is left of the narrator (`Minecraft.narrator`) after the text-to-speech
//! crate (`horizon-narrator`) was stripped: the speech calls are no-ops, and the
//! "is an edit box focused" query that the gamepad menu's key focus still reads
//! (`GameNarrator.hasNoEditboxFocused`'s opposite) and the per-frame narration
//! step stay. The screen narrator's own type (`ScreenNarrator`) is gone too, so
//! only the focused-edit-box query does real work.
use super::{Game, Screen};
use horizon_client::text::Text;

impl Game<'_> {
    /// `GameNarrator.saySystemNow(message)`. No speech engine: nothing to say.
    pub(super) fn say_system_now(&self, _message: &Text) {}
    /// `GameNarrator.saySystemQueued(message)`.
    pub(super) fn say_system_queued(&self, _message: &Text) {}
    /// `GameNarrator.saySystemChatQueued(message)`.
    pub(super) fn say_system_chat_queued(&self, _message: &Text) {}
    /// `GameNarrator.sayChatQueued(message)`, its text already made.
    pub(super) fn say_chat_queued(&self, _message: &str) {}
    /// The open screen's narration, once a turn after the frame's widgets were
    /// read: `handleDelayedNarration` and a new screen's narration.
    pub(super) fn narrate_screen(&mut self) {}
    /// `hasNoEditboxFocused`'s opposite: the open screen's focus is an
    /// `EditBox` that `canConsumeInput`. The chat, command block, anvil name,
    /// world options' port and rule boxes, a dialog's text input, a focused
    /// options search and the title screens' fields count; a sign, a book (no
    /// `EditBox`), the recipe book (its component has the focus) and the
    /// creative search (focused as a widget, not as the screen's focus) do not.
    pub(super) fn edit_box_focused(&mut self) -> bool {
        if self.dialog_open() {
            return self.dialog_typing();
        }
        match self.screen {
            Screen::Chat if self.title.is_none() => true,
            Screen::Options => self.ui.options.typing(),
            Screen::WorldOptions => self.world_options_typing(),
            Screen::CommandBlock | Screen::Social => true,
            Screen::Inventory => self.station_typing() || self.mod_browser_typing(),
            _ => self
                .title
                .as_mut()
                .is_some_and(|t| t.has_caret_field() || t.focused_field().is_some()),
        }
    }
}
