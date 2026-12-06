//! What Zed's editor needs set up once, before the first window: its settings, themes, fonts,
//! languages, actions and key map. All of it out of Zed's own embedded assets; nothing is read
//! from, or written to, the user's Zed.

use std::sync::Arc;

use client::{Client, UserStore};
use fs::Fs;
use gpui::{App, AppContext, Entity, Global, UpdateGlobal};
use language::LanguageRegistry;
use node_runtime::NodeRuntime;
use settings::{DEFAULT_KEYMAP_PATH, KeymapFile, SettingsStore};
use theme::{ActiveTheme, LoadThemes};

/// Zed's built-in languages.
pub(crate) struct Languages(pub Arc<LanguageRegistry>);

impl Global for Languages {}

/// What every window's project is made of.
///
/// A project is what Zed's editor asks for the things around the text: without one it shows no
/// menu where the secondary button is pressed. Nothing here goes on the network: the client
/// is given GPUI's own HTTP client, which answers nothing, and it never signs in.
pub(crate) struct ProjectParts {
    pub client: Arc<Client>,
    pub user_store: Entity<UserStore>,
    pub fs: Arc<dyn Fs>,
}

impl Global for ProjectParts {}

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
    let fs: Arc<dyn Fs> = fs::RealFs::new(None, cx.background_executor().clone());
    languages::init(languages.clone(), fs.clone(), NodeRuntime::unavailable(), cx);
    cx.set_global(Languages(languages));

    // Zed's usage reports are off by default here, and would reach nobody if a host's own
    // settings turned them on: there is no HTTP client to send them with. And none of Zed's
    // agent is linked, so the editor's menu does not offer it.
    SettingsStore::update_global(cx, |store, cx| {
        let result = store.set_global_settings(
            r#"{"telemetry": {"diagnostics": false, "metrics": false}, "disable_ai": true}"#,
            cx,
        );
        if let settings::ParseStatus::Failed { error } = result.parse_status {
            log::error!("NucleantZed: Zed's usage reports were not turned off: {error}");
        }
    });
    let client = Client::production(cx);
    let user_store = cx.new(|cx| UserStore::new(client.clone(), cx));
    project::Project::init(&client, cx);
    cx.set_global(ProjectParts {
        client,
        user_store,
        fs,
    });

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
