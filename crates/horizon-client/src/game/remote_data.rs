//! A server's mid-game data pack reload (`ClientboundUpdateTagsPacket`,
//! `ClientboundUpdateRecipesPacket`; `ClientPacketListener.handleUpdateTags` /
//! `handleUpdateRecipes`).
//!
//! A data pack belongs to the *server* that runs it: the tags its pack adds,
//! the items each station slot accepts, the stonecutter's cuts. A client reads
//! the packs it holds, which are not the server's, so after a server-side
//! `/reload` it would offer a smithing the server refuses, or resolve a dialog
//! tag the server never defined. These two packets carry the server's
//! generation of that data, and each one replaces the previous generation
//! whole — an empty packet means the pack now defines none.
//!
//! The client's own *rules* keep reading its own tag files, as the reference
//! client does. Only what the server decides follows the packets: the slot
//! property sets (`RecipePropertySet` — which items each smithing slot and the
//! stonecutter input take) and the server's dialog tags.
use super::Game;
use horizon_protocol::packets::{configuration::UpdateTags, recipes::UpdateRecipes};

impl Game<'_> {
    /// `ClientPacketListener.handleUpdateTags`: the server's tags replace the
    /// connection's for every registry the packet names, which is where the
    /// dialog tags a dialog resolves its lists against live.
    pub(super) fn remote_update_tags(&mut self, p: &UpdateTags) {
        let Some(r) = self.remote.as_mut() else {
            return;
        };
        std::sync::Arc::make_mut(&mut r.registries).add_tags(p);
    }

    /// `ClientPacketListener.handleUpdateRecipes`: the server's property sets
    /// and stonecutter choices replace the ones read from the client's packs.
    /// The smithing menu's slots ask `RecipePropertySet` which items they take,
    /// so from here on they take the server's answer.
    pub(super) fn remote_update_recipes(&mut self, p: &UpdateRecipes) {
        self.server_recipes = Some(horizon_client::stations::ServerPropertySets {
            properties: p
                .properties
                .iter()
                .map(|(key, items)| (key.clone(), items.clone()))
                .collect(),
            stonecutter: p.stonecutter.clone(),
        });
    }
}
