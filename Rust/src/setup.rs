//! What Zed's editor needs set up once, before the first window: its settings, themes, fonts,
//! languages, actions and key map. All of it out of Zed's own embedded assets; nothing is read
//! from, or written to, the user's Zed.

use std::sync::Arc;

use gpui::{App, Global};
use language::LanguageRegistry;
use node_runtime::NodeRuntime;
use settings::{DEFAULT_KEYMAP_PATH, KeymapFile};
use theme::{ActiveTheme, LoadThemes};

/// Zed's built-in languages.
pub(crate) struct Languages(pub Arc<LanguageRegistry>);

impl Global for Languages {}

pub(crate) fn init(cx: &mut App) {
    // The defaults, from the assets. No user settings file is looked for.
    settings::init(cx);
    let version = env!("NZED_ZED_VERSION")
        .parse()
        .unwrap_or(semver::Version::new(0, 0, 0));
    release_channel::init(version, cx);
    theme_settings::init(LoadThemes::All(Box::new(assets::Assets)), cx);
    if let Err(error) = assets::Assets.load_fonts(cx) {
        log::error!("NucleantZed: Zed's fonts did not load: {error:#}");
    }

    // The languages bring their language servers' adapters with them. Nothing starts one: a
    // server is started by a project when a buffer is opened in it, and there is no project.
    let languages = Arc::new(LanguageRegistry::new(cx.background_executor().clone()));
    languages.set_theme(cx.theme().clone());
    let fs = fs::RealFs::new(None, cx.background_executor().clone());
    languages::init(languages.clone(), fs, NodeRuntime::unavailable(), cx);
    cx.set_global(Languages(languages));

    editor::init(cx);
    // What draws a diagnostic's message. Without it the editor shows no hover at all where
    // there is a diagnostic. The rest of what this sets up is for a workspace, and waits for
    // one for ever.
    diagnostics::init(cx);

    // Zed's default key map binds keys in every part of Zed. The bindings to actions of parts
    // that are not here (the panels, the terminal, the agent) do not load; the editor's do.
    match KeymapFile::load_asset_allow_partial_failure(DEFAULT_KEYMAP_PATH, cx) {
        Ok(bindings) => cx.bind_keys(bindings),
        Err(error) => log::error!("NucleantZed: Zed's key map did not load: {error:#}"),
    }
}
