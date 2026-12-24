mod config;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Plugin, PluginMetadata, Result, Server,
    TextComponent,
    command::{Command, CommandError, CommandNode, CommandSender, ConsumedArgs},
    commands::CommandHandler,
    common::RgbColor,
    events::PlayerJoinEvent,
    permission::{Permission, PermissionDefault, PermissionLevel},
    register_plugin, server,
};
use tracing::{info, warn};

use crate::config::{CoreConfig, Lang, load_or_create_config, tr};

const PLUGIN_AUTHOR: &str = "JustSEMI";
const PLUGIN_VERSION: &str = env!("CARGO_PKG_VERSION");
const PLUGIN_BUILD: u32 = 5;
const PERM_USE: &str = "nxcore:use";
const PERM_ADMIN: &str = "nxcore:admin";

const COLOR_CREAM: RgbColor = RgbColor { r: 0xD9, g: 0xD2, b: 0xC5 };
const COLOR_ACCENT: RgbColor = RgbColor { r: 0xF2, g: 0xC9, b: 0x4C };
const COLOR_DONE: RgbColor = RgbColor { r: 0x7A, g: 0xC2, b: 0x6F };
const COLOR_MUTED: RgbColor = RgbColor { r: 0xA6, g: 0x9E, b: 0x92 };
const COLOR_WARN: RgbColor = RgbColor { r: 0xE0, g: 0x6C, b: 0x5A };

struct NxModuleSpec {
    name: &'static str,
    perm_node: &'static str,
    command: &'static str,
    reload_cmd: Option<&'static str>,
}

const KNOWN_MODULES: [NxModuleSpec; 6] = [
    NxModuleSpec {
        name: "NXCore",
        perm_node: PERM_USE,
        command: "/nxcore",
        reload_cmd: None,
    },
    NxModuleSpec {
        name: "NXSkills",
        perm_node: "nxskills:use",
        command: "/nxskills",
        reload_cmd: Some("nxskills admin reload"),
    },
    NxModuleSpec {
        name: "NXQuests",
        perm_node: "nxquests:use",
        command: "/nxquests",
        reload_cmd: Some("nxquests admin reload"),
    },
    NxModuleSpec {
        name: "NXTrade",
        perm_node: "nxtrade:use",
        command: "/nxtrade",
        reload_cmd: Some("nxtrade admin reload"),
    },
    NxModuleSpec {
        name: "NXAuth",
        perm_node: "nxauth:use",
        command: "/nxauth",
        reload_cmd: Some("nxauth admin reload"),
    },
    NxModuleSpec {
        name: "NXEssentials",
        perm_node: "nxessentials:use",
        command: "/nxessentials",
        reload_cmd: Some("nxessentials admin reload"),
    },
];

static CONFIG: LazyLock<Mutex<CoreConfig>> =
    LazyLock::new(|| Mutex::new(CoreConfig::default()));
static DATA_DIR: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));

fn current_config() -> CoreConfig {
    CONFIG.lock().map(|g| g.clone()).unwrap_or_default()
}

fn current_data_dir() -> Option<PathBuf> {
    DATA_DIR.lock().ok()?.clone()
}

fn rgb_text(text: &str, color: RgbColor) -> TextComponent {
    TextComponent::text(text).color_rgb(color).italic(false)
}

fn detect_loaded_modules(server_ref: &Server) -> Vec<(&'static NxModuleSpec, bool)> {
    let nodes: HashSet<String> = server_ref
        .get_all_permissions()
        .into_iter()
        .map(|p| p.node)
        .collect();
    KNOWN_MODULES
        .iter()
        .map(|spec| (spec, spec.perm_node == PERM_USE || nodes.contains(spec.perm_node)))
        .collect()
}

fn prefixed(prefix: &str, body: &str, color: RgbColor) -> TextComponent {
    TextComponent::text(&format!("{prefix} "))
        .color_rgb(COLOR_ACCENT)
        .bold(true)
        .italic(false)
        .add_child(rgb_text(body, color))
}

struct NxVersionCmd;

impl CommandHandler for NxVersionCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        _args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        let cfg = current_config();
        sender.send_message(prefixed(
            &cfg.prefix,
            &format!("NXCore v{PLUGIN_VERSION} (build {PLUGIN_BUILD}) by {PLUGIN_AUTHOR}"),
            COLOR_CREAM,
        ));
        sender.send_message(rgb_text(
            tr(
                cfg.lang,
                "Core dependency for NXSkills, NXQuests, NXTrade, NXAuth, and NXEssentials on Pumpkin 0.3.0.",
                "Plugin inti yang dibutuhkan NXSkills, NXQuests, NXTrade, NXAuth, dan NXEssentials di Pumpkin 0.3.0.",
            ),
            COLOR_MUTED,
        ));
        Ok(1)
    }
}

struct NxModulesCmd;

impl CommandHandler for NxModulesCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        server_ref: Server,
        _args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        let cfg = current_config();
        let modules = detect_loaded_modules(&server_ref);
        sender.send_message(prefixed(
            &cfg.prefix,
            tr(cfg.lang, "NX Suite Modules:", "Modul NX Suite:"),
            COLOR_CREAM,
        ));
        for (spec, loaded) in modules {
            let status = if loaded {
                tr(cfg.lang, "Loaded", "Aktif")
            } else {
                tr(cfg.lang, "Not installed", "Belum terpasang")
            };
            let color = if loaded { COLOR_DONE } else { COLOR_MUTED };
            let line = TextComponent::text(&format!("  {} ", spec.name))
                .color_rgb(COLOR_CREAM)
                .italic(false)
                .add_child(rgb_text(&format!("[{status}] "), color))
                .add_child(rgb_text(spec.command, COLOR_MUTED));
            sender.send_message(line);
        }
        Ok(1)
    }
}

struct NxHelpCmd;

impl CommandHandler for NxHelpCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        server_ref: Server,
        _args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        let cfg = current_config();
        sender.send_message(prefixed(
            &cfg.prefix,
            &format!("NXCore v{PLUGIN_VERSION} (build {PLUGIN_BUILD}) by {PLUGIN_AUTHOR}"),
            COLOR_CREAM,
        ));
        let lines = match cfg.lang {
            Lang::En => [
                "/nxcore help : show commands and active NX shortcuts",
                "/nxcore modules : list installed NX plugins",
                "/nxcore version : show NXCore version and author",
                "Aliases: /nx",
            ],
            Lang::Id => [
                "/nxcore help : tampilkan perintah dan pintasan NX aktif",
                "/nxcore modules : daftar plugin NX yang terpasang",
                "/nxcore version : info versi dan pembuat NXCore",
                "Alias: /nx",
            ],
        };
        for line in lines {
            sender.send_message(rgb_text(line, COLOR_CREAM));
        }
        if sender.is_console() || sender.has_permission(PERM_ADMIN.to_string()).await {
            sender.send_message(rgb_text(
                tr(
                    cfg.lang,
                    "/nxcore reload : reload NXCore and active NX modules (OP)",
                    "/nxcore reload : muat ulang config NXCore dan modul NX (OP)",
                ),
                COLOR_MUTED,
            ));
        }
        let active_cmds: Vec<&str> = detect_loaded_modules(&server_ref)
            .into_iter()
            .filter(|(s, ok)| *ok && s.name != "NXCore")
            .map(|(s, _)| s.command)
            .collect();
        if !active_cmds.is_empty() {
            sender.send_message(rgb_text(
                &format!(
                    "{}: {}",
                    tr(cfg.lang, "Active commands", "Perintah aktif"),
                    active_cmds.join(", ")
                ),
                COLOR_MUTED,
            ));
        }
        Ok(1)
    }
}

struct NxReloadCmd;

impl CommandHandler for NxReloadCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        server_ref: Server,
        _args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        if !sender.is_console() && !sender.has_permission(PERM_ADMIN.to_string()).await {
            return Err(CommandError::PermissionDenied);
        }
        let prev_lang = current_config().lang;
        let Some(dir) = current_data_dir() else {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    prev_lang,
                    "NXCore data folder is not available.",
                    "Folder data NXCore belum tersedia.",
                ),
                COLOR_WARN,
            )));
        };
        let cfg = match load_or_create_config(&dir) {
            Ok(loaded) => {
                if let Ok(mut slot) = CONFIG.lock() {
                    *slot = loaded.clone();
                }
                loaded
            }
            Err(err) => return Err(CommandError::CommandFailed(rgb_text(&err, COLOR_WARN))),
        };

        let mut reloaded = vec!["NXCore"];
        for (spec, loaded) in detect_loaded_modules(&server_ref) {
            if loaded
                && let Some(cmd) = spec.reload_cmd
            {
                server_ref
                    .execute_command(cmd.to_string(), server::CommandSender::Console)
                    .await;
                reloaded.push(spec.name);
            }
        }
        sender.send_message(prefixed(
            &cfg.prefix,
            &format!(
                "{} {}",
                tr(cfg.lang, "Reloaded:", "Dimuat ulang:"),
                reloaded.join(", ")
            ),
            COLOR_DONE,
        ));
        Ok(1)
    }
}

struct JoinHandler;

impl EventHandler<PlayerJoinEvent> for JoinHandler {
    async fn handle(&self, server_ref: Server, event: EventRef<'_, PlayerJoinEvent>) {
        let Ok(ev) = event.get() else { return };
        let cfg = current_config();
        if !cfg.join_welcome {
            return;
        }
        let active: Vec<&str> = detect_loaded_modules(&server_ref)
            .into_iter()
            .filter(|(_, ok)| *ok)
            .map(|(s, _)| s.command)
            .collect();
        ev.player.send_system_message(
            prefixed(
                &cfg.prefix,
                &format!(
                    "{}: {}",
                    tr(cfg.lang, "Commands", "Perintah"),
                    active.join(", ")
                ),
                COLOR_MUTED,
            ),
            false,
        );
    }
}

struct NxCorePlugin;

impl Plugin for NxCorePlugin {
    fn new() -> Self {
        Self
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "nxcore".into(),
            version: PLUGIN_VERSION.into(),
            authors: vec![PLUGIN_AUTHOR.into()],
            description: "Shared core dependency and suite manager for NXSkills, NXQuests, NXTrade, NXAuth, and NXEssentials by JustSEMI.".into(),
            dependencies: Vec::new(),
            permissions: vec!["fs.read.data".into(), "fs.write.data".into()],
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        let data_dir = PathBuf::from(context.get_data_folder());
        if let Ok(mut slot) = DATA_DIR.lock() {
            *slot = Some(data_dir.clone());
        }
        match load_or_create_config(&data_dir) {
            Ok(cfg) => {
                if let Ok(mut slot) = CONFIG.lock() {
                    *slot = cfg;
                }
            }
            Err(err) => warn!("{err} (path: {}); using default config.", data_dir.display()),
        }

        context.register_permission(&Permission {
            node: PERM_USE.to_string(),
            description: "View NXCore status and module list".to_string(),
            default: PermissionDefault::Allow,
            children: Vec::new(),
        })?;
        context.register_permission(&Permission {
            node: PERM_ADMIN.to_string(),
            description: "Reload NXCore and connected NX modules".to_string(),
            default: PermissionDefault::Op(PermissionLevel::Two),
            children: Vec::new(),
        })?;

        let names = vec!["nxcore".to_string(), "nx".to_string()];
        let cmd = Command::new(&names, "NXCore suite hub and module manager")
            .then(CommandNode::literal("modules").execute(NxModulesCmd))
            .then(CommandNode::literal("list").execute(NxModulesCmd))
            .then(CommandNode::literal("version").execute(NxVersionCmd))
            .then(CommandNode::literal("ver").execute(NxVersionCmd))
            .then(CommandNode::literal("help").execute(NxHelpCmd))
            .then(CommandNode::literal("reload").execute(NxReloadCmd))
            .execute(NxHelpCmd);
        context.register_command(cmd, PERM_USE.to_string()).await;

        context.register_event_handler::<PlayerJoinEvent, _>(
            JoinHandler,
            EventPriority::Normal,
            false,
        );

        info!(
            "NXCore v{PLUGIN_VERSION} (build {PLUGIN_BUILD}) by {PLUGIN_AUTHOR} loaded. Run /nxcore help in-game."
        );
        Ok(())
    }
}

register_plugin!(NxCorePlugin);
