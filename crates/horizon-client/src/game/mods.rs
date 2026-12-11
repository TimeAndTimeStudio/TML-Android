//! Mods in the game (`docs/mods.md`): content mods' blocks, items, data and
//! assets (`content_root`), and the Mods page's rows. Code mods are native
//! (`native_hooks.rs`); WebAssembly code mods don't run any more.
use super::Game;
use horizon_client::mod_list;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct ModsState {
    /// `--dev-mod PATH`: always on.
    pub(super) dev: Vec<PathBuf>,
    /// The WebAssembly mods found that no longer run, for the one-time notice.
    stopped: Vec<String>,
}

/// Freeze native component IDs before reading content or opening a connection.
/// With no mod registering any, nothing is installed, which every reader
/// treats as no custom components, and `registries.json` isn't read.
pub(super) fn register_components(root: &std::path::Path) -> horizon_client::Result<()> {
    let _ = root;
    // TML has no native mod system: no mod registers a component.
    Ok(())
}

/// The native mods' standalone models (`native_standalone_models`), set once
/// before the resources first load.
pub(super) fn register_standalone_models() {
    // TML has no native mods.
}

/// What [`content_root`] tells a loading screen while it works.
pub(super) enum ContentNote<'a> {
    /// A mod's assets coming from Modrinth: its name, and the bytes so far and in all.
    Fetching {
        name: &'a str,
        done: u64,
        total: u64,
    },
    /// The mods' root being built: their ids.
    Building(&'a str),
}

impl ContentNote<'_> {
    /// The loading screen's line for it.
    pub(super) fn text(&self) -> String {
        let mb = |bytes: u64| bytes as f64 / 1_000_000.0;
        match self {
            ContentNote::Fetching { name, done, total } => format!(
                "Downloading {name}'s textures and models from Modrinth: {:.1} of {:.1} MB",
                mb(*done),
                mb(*total)
            ),
            ContentNote::Building(names) => {
                format!("Preparing mods: {names} (the first time takes a minute)")
            }
        }
    }
}

/// `root` with the content mods that are on layered over it
/// (docs/modpacks.md): their blocks, items, data and assets. Read once at
/// start, before the resources load; a mod whose content is refused is left
/// out here and its row on the Mods page says why.
pub(super) fn content_root(
    root: &std::path::Path,
    enabled: &std::collections::BTreeSet<String>,
    dev: &[std::path::PathBuf],
    registries: Option<&std::collections::BTreeSet<String>>,
    on_note: &mut dyn FnMut(ContentNote),
) -> std::path::PathBuf {
    let _ = (enabled, dev, registries, on_note);
    // TML runs no mods: the resources are the game's own, unchanged.
    root.to_path_buf()
}

impl Game<'_> {
    /// The Mods page opened: native mods copied into the folder since the game started (the Files
    /// app, a computer) get their rows, as the catalog's do.
    #[cfg(target_os = "android")]
    pub(super) fn list_copied_native_mods(&mut self) {}
    #[cfg(not(target_os = "android"))]
    pub(super) fn list_copied_native_mods(&mut self) {}

    /// Installed mod `i` was turned on or off on the Mods page. TML has no native builds, so
    /// nothing changes.
    #[cfg(target_os = "android")]
    pub(super) fn mod_toggled(&mut self, _i: usize) {}
    #[cfg(not(target_os = "android"))]
    pub(super) fn mod_toggled(&mut self, _i: usize) {}

    /// A button of the Mods page's game with native mods. TML has no native builds.
    #[cfg(target_os = "android")]
    pub(super) fn native_game_button(&mut self, _act: mod_list::NativeGameAct) {}
    #[cfg(not(target_os = "android"))]
    pub(super) fn native_game_button(&mut self, _act: mod_list::NativeGameAct) {}

    /// Lists the installed mods on the Mods page. Content mods load with the resources
    /// (`content_root`); native ones are built into the game (`native_hooks.rs`). WebAssembly code
    /// mods don't run any more: their rows say so, and the player hears it once in the chat
    /// (`tell_native_now`).
    pub(super) fn start_mods(&mut self) {
        self.settings.mods.installed.clear();
        self.mods.stopped.clear();
        // TML has no mod system: nothing is listed, read or built.
    }

    /// Once, in the first world after the update: which WebAssembly mods stopped.
    pub(super) fn tell_native_now(&mut self) {
        // No mods remain to warn about.
    }
}
