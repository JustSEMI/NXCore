mod config;
mod gui;
mod richtext;
mod vars;

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Plugin, PluginMetadata, Result, Server,
    TextComponent,
    command::{
        Arg, ArgumentType, Command, CommandError, CommandNode, CommandSender, CommandSuggestion,
        CommandSuggestions, ConsumedArgs, StringType, SuggestionRequest,
    },
    commands::{CommandHandler, CommandSuggestionHandler},
    common::{GameMode, RgbColor},
    events::{PlayerJoinEvent, PlayerLeaveEvent},
    permission::{Permission, PermissionDefault, PermissionLevel},
    player::Player,
    register_plugin, scheduler, server,
    uuid::Uuid,
};
use tracing::{info, warn};

use crate::config::{CoreConfig, Lang, load_or_create_config, tr};
use crate::gui::GuiSessionRegistry;
use crate::vars::{
    MAX_IPC_MESSAGE_LEN, MAX_PLAYER_KEYS_PER_NS, MAX_TEMPLATE_LEN, VarRegistry, is_valid_uuid_hex,
};

const PLUGIN_AUTHOR: &str = "JustSEMI";
const PLUGIN_VERSION: &str = env!("CARGO_PKG_VERSION");
const PERM_ROOT: &str = "nxcore:command";
const PERM_HELP: &str = "nxcore:command.help";
const PERM_MODULES: &str = "nxcore:command.modules";
const PERM_VARS: &str = "nxcore:command.vars";
const PERM_VARS_PARSEFOR: &str = "nxcore:command.vars.parsefor";
const PERM_RELOAD: &str = "nxcore:command.reload";

async fn require_perm(sender: &CommandSender, node: &str) -> std::result::Result<(), CommandError> {
    if sender.is_console() || sender.has_permission(node.to_string()).await {
        Ok(())
    } else {
        Err(CommandError::PermissionDenied)
    }
}

const SERVER_KEYS: [&str; 14] = [
    "online",
    "max_players",
    "tps",
    "mspt",
    "version",
    "motd",
    "hardcore",
    "online_mode",
    "difficulty",
    "pvp",
    "whitelist",
    "worlds",
    "time",
    "time_utc",
];

const PLAYER_KEYS: [&str; 17] = [
    "name",
    "uuid",
    "world",
    "dimension",
    "x",
    "y",
    "z",
    "ping",
    "health",
    "food",
    "gamemode",
    "exp_level",
    "exp_progress",
    "op_level",
    "is_op",
    "platform",
    "locale",
];

const COLOR_CREAM: RgbColor = RgbColor { r: 0xF4, g: 0xF2, b: 0xF8 };
const COLOR_ACCENT: RgbColor = RgbColor { r: 0xB7, g: 0x84, b: 0xF7 };
const COLOR_DONE: RgbColor = RgbColor { r: 0x86, g: 0xE0, b: 0xA3 };
const COLOR_MUTED: RgbColor = RgbColor { r: 0x9C, g: 0x94, b: 0xA8 };
const COLOR_WARN: RgbColor = RgbColor { r: 0xF2, g: 0x7D, b: 0x8F };
const COLOR_DIVIDER: RgbColor = RgbColor { r: 0x5A, g: 0x4F, b: 0x6B };

struct LoadedNxModule {
    name: String,
    command: String,
    reload_cmd: Option<String>,
}

fn format_nx_module_name(ns: &str) -> String {
    let suffix = ns.strip_prefix("nx").unwrap_or(ns);
    let mut out = String::from("NX");
    let mut cap_next = true;
    for ch in suffix.chars() {
        if ch == '_' || ch == '-' {
            cap_next = true;
            continue;
        }
        if cap_next {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

static CONFIG: LazyLock<Mutex<Arc<CoreConfig>>> =
    LazyLock::new(|| Mutex::new(Arc::new(CoreConfig::default())));
static DATA_DIR: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| Mutex::new(None));
static VARS: LazyLock<Mutex<VarRegistry>> = LazyLock::new(|| Mutex::new(VarRegistry::new()));
static GUI_SESSIONS: LazyLock<Mutex<GuiSessionRegistry>> =
    LazyLock::new(|| Mutex::new(GuiSessionRegistry::new()));
static VARS_TASK_ID: LazyLock<Mutex<Option<u32>>> = LazyLock::new(|| Mutex::new(None));
static LAST_PARSE_REFRESH_MS: AtomicU64 = AtomicU64::new(0);
const PARSE_REFRESH_COOLDOWN_MS: u64 = 1000;

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn format_clock(unix_secs: u64, offset_hours: i32, tz_label: &str) -> String {
    let offset_secs = (offset_hours.clamp(-12, 14) as i64) * 3600;
    let shifted = (unix_secs as i64).saturating_add(offset_secs);
    let secs_in_day = shifted.rem_euclid(86_400);
    let hours = secs_in_day / 3600;
    let mins = (secs_in_day % 3600) / 60;
    let label = tz_label.trim();
    if label.is_empty() {
        format!("{hours:02}:{mins:02}")
    } else {
        format!("{hours:02}:{mins:02} {label}")
    }
}

fn uuid_hex(id: Uuid) -> String {
    format!("{:016x}{:016x}", id.high, id.low)
}

fn friendly_world_name<'a>(world_name: &'a str, dimension: &str) -> Cow<'a, str> {
    let name = world_name.trim();
    if name.eq_ignore_ascii_case("world_nether") || name.eq_ignore_ascii_case("minecraft:the_nether")
    {
        return Cow::Borrowed("Nether");
    }
    if name.eq_ignore_ascii_case("world_the_end") || name.eq_ignore_ascii_case("minecraft:the_end")
    {
        return Cow::Borrowed("The End");
    }
    if name.eq_ignore_ascii_case("world") || name.eq_ignore_ascii_case("minecraft:overworld") {
        return Cow::Borrowed("Overworld");
    }
    if name.is_empty() {
        let dim = dimension.to_ascii_lowercase();
        if dim.contains("nether") {
            return Cow::Borrowed("Nether");
        }
        if dim.contains("the_end") || dim.ends_with(":end") {
            return Cow::Borrowed("The End");
        }
        return Cow::Borrowed("Overworld");
    }
    let stripped = name.strip_prefix("minecraft:").unwrap_or(name);
    if stripped.contains('_') {
        Cow::Owned(stripped.replace('_', " "))
    } else {
        Cow::Borrowed(stripped)
    }
}

fn difficulty_str(diff: server::Difficulty) -> &'static str {
    match diff {
        server::Difficulty::Peaceful => "Peaceful",
        server::Difficulty::Easy => "Easy",
        server::Difficulty::Normal => "Normal",
        server::Difficulty::Hard => "Hard",
    }
}

fn gamemode_str(mode: GameMode) -> &'static str {
    match mode {
        GameMode::Survival => "Survival",
        GameMode::Creative => "Creative",
        GameMode::Adventure => "Adventure",
        GameMode::Spectator => "Spectator",
    }
}

fn perm_level_num(level: PermissionLevel) -> u8 {
    match level {
        PermissionLevel::Zero => 0,
        PermissionLevel::One => 1,
        PermissionLevel::Two => 2,
        PermissionLevel::Three => 3,
        PermissionLevel::Four => 4,
    }
}

fn sync_builtin_vars(cfg: &CoreConfig) {
    if let Ok(mut reg) = VARS.lock() {
        reg.register_builtin("server", &SERVER_KEYS, "Built-in server metrics and settings");
        reg.register_builtin("player", &PLAYER_KEYS, "Built-in online player details");
        reg.replace_config_globals(cfg.placeholders.clone());
    }
}

fn collect_player_entries(player: &Player) -> (String, String, [(&'static str, String); 17]) {
    let uid = uuid_hex(player.get_id());
    let name = player.get_name();
    let world_obj = player.get_world();
    let world_raw = world_obj.get_name();
    let dim_raw = world_obj.get_dimension();
    let world_label = friendly_world_name(&world_raw, &dim_raw).into_owned();
    let (px, py, pz) = player.get_position();
    let px_i = if px.is_finite() { px.floor() as i32 } else { 0 };
    let py_i = if py.is_finite() { py.floor() as i32 } else { 0 };
    let pz_i = if pz.is_finite() { pz.floor() as i32 } else { 0 };
    let ping = player.get_ping();
    let health = player.get_health();
    let health_s = format!(
        "{:.1}",
        if health.is_finite() {
            health.max(0.0)
        } else {
            0.0
        }
    );
    let food = player.get_food_level();
    let gm = gamemode_str(player.get_gamemode());
    let exp_level = player.get_experience_level();
    let raw_prog = player.get_experience_progress();
    let exp_pct = (if raw_prog.is_finite() {
        raw_prog.clamp(0.0, 1.0)
    } else {
        0.0
    } * 100.0)
        .round() as i32;
    let op_level = perm_level_num(player.get_permission_level());
    let is_op = op_level > 0;
    let platform = if player.as_bedrock().is_some() {
        "Bedrock"
    } else {
        "Java"
    };
    let locale = player.get_locale();

    let entries: [(&'static str, String); 17] = [
        ("name", name.clone()),
        ("uuid", uid.clone()),
        ("world", world_label),
        ("dimension", dim_raw),
        ("x", format!("{px_i}")),
        ("y", format!("{py_i}")),
        ("z", format!("{pz_i}")),
        ("ping", format!("{ping}")),
        ("health", health_s),
        ("food", format!("{food}")),
        ("gamemode", gm.to_string()),
        ("exp_level", format!("{exp_level}")),
        ("exp_progress", format!("{exp_pct}%")),
        ("op_level", format!("{op_level}")),
        ("is_op", is_op.to_string()),
        ("platform", platform.to_string()),
        ("locale", locale),
    ];
    (uid, name, entries)
}

fn refresh_server_locked(reg: &mut VarRegistry, server_ref: &Server, cfg: &CoreConfig) {
    let tps = server_ref.get_tps();
    let tps_s = format!(
        "{:.1}",
        if tps.is_finite() {
            tps.clamp(0.0, 20.0)
        } else {
            0.0
        }
    );
    let mspt = server_ref.get_mspt();
    let mspt_s = format!(
        "{:.1}",
        if mspt.is_finite() {
            mspt.max(0.0)
        } else {
            0.0
        }
    );
    let now = now_unix_secs();
    let local_time = format_clock(now, cfg.timezone_offset_hours, &cfg.timezone_label);
    let utc_time = format_clock(now, 0, "UTC");
    let online = server_ref.get_player_count().to_string();
    let max_players = server_ref.get_max_players().to_string();
    let version = server_ref.get_minecraft_version();
    let motd = server_ref.get_motd();
    let hardcore = server_ref.is_hardcore().to_string();
    let online_mode = server_ref.is_online_mode().to_string();
    let difficulty = difficulty_str(server_ref.get_difficulty());
    let pvp = server_ref.is_pvp_enabled().to_string();
    let whitelist = server_ref.has_whitelist().to_string();
    let worlds = server_ref.get_all_worlds().len().to_string();

    reg.set_builtin_globals(&[
        ("online", &online),
        ("max_players", &max_players),
        ("tps", &tps_s),
        ("mspt", &mspt_s),
        ("version", &version),
        ("motd", &motd),
        ("hardcore", &hardcore),
        ("online_mode", &online_mode),
        ("difficulty", difficulty),
        ("pvp", &pvp),
        ("whitelist", &whitelist),
        ("worlds", &worlds),
        ("time", &local_time),
        ("time_utc", &utc_time),
    ]);
}

fn refresh_server_placeholders(server_ref: &Server, cfg: &CoreConfig) {
    if let Ok(mut reg) = VARS.lock() {
        refresh_server_locked(&mut reg, server_ref, cfg);
    }
}

fn refresh_server_and_player(server_ref: &Server, cfg: &CoreConfig, player: Option<&Player>) {
    let player_data = player.map(collect_player_entries);
    if let Ok(mut reg) = VARS.lock() {
        refresh_server_locked(&mut reg, server_ref, cfg);
        if let Some((uid, name, entries)) = player_data {
            reg.set_builtin_player(&uid, &name, &entries);
        }
    }
}

fn maybe_refresh_for_parse(server_ref: &Server, cfg: &CoreConfig, player: Option<&Player>) {
    if !cfg.vars_enabled {
        return;
    }
    let now_ms = now_unix_ms();
    let prev = LAST_PARSE_REFRESH_MS.load(Ordering::Relaxed);
    if now_ms.saturating_sub(prev) < PARSE_REFRESH_COOLDOWN_MS {
        return;
    }
    if LAST_PARSE_REFRESH_MS
        .compare_exchange(prev, now_ms, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        refresh_server_and_player(server_ref, cfg, player);
    }
}

fn start_vars_task(period_ticks: u64) {
    if let Ok(mut slot) = VARS_TASK_ID.lock()
        && let Some(old_id) = slot.take()
    {
        scheduler::cancel_task(old_id);
    }
    let period = period_ticks.clamp(10, 200);
    let task_id = scheduler::schedule_repeating_task(period, period, |server_ref| async move {
        let cfg = current_config();
        if !cfg.vars_enabled {
            return;
        }
        let snapshots: Vec<_> = server_ref
            .get_all_players()
            .into_iter()
            .map(|p| collect_player_entries(&p))
            .collect();
        if let Ok(mut reg) = VARS.lock() {
            refresh_server_locked(&mut reg, &server_ref, &cfg);
            for (uid, name, entries) in snapshots {
                reg.set_builtin_player(&uid, &name, &entries);
            }
        }
    });
    if let Ok(mut slot) = VARS_TASK_ID.lock() {
        *slot = Some(task_id);
    }
}

fn build_suggestions(
    req: &SuggestionRequest,
    candidates: impl IntoIterator<Item = String>,
) -> CommandSuggestions {
    let end = (req.cursor as usize).min(req.input.len());
    let start = (req.start as usize).min(end);
    let typed = req
        .input
        .get(start..end)
        .unwrap_or(&req.remaining)
        .trim()
        .to_ascii_lowercase();
    let mut seen: HashSet<String> = HashSet::new();
    let mut values: Vec<String> = Vec::new();
    for val in candidates {
        let key = val.to_ascii_lowercase();
        if (typed.is_empty() || key.starts_with(&typed)) && seen.insert(key) {
            values.push(val);
        }
    }
    values.sort_unstable();
    CommandSuggestions {
        start: start as u32,
        length: end.saturating_sub(start) as u32,
        values: values
            .into_iter()
            .map(|value| CommandSuggestion {
                value,
                tooltip: None,
            })
            .collect(),
    }
}

fn arg_str(args: &ConsumedArgs, key: &str) -> Option<String> {
    match args.get_value(key) {
        Arg::Simple(s) | Arg::Msg(s) => Some(s),
        _ => None,
    }
}

fn current_config() -> Arc<CoreConfig> {
    CONFIG
        .lock()
        .map(|g| Arc::clone(&g))
        .unwrap_or_else(|_| Arc::new(CoreConfig::default()))
}

fn current_data_dir() -> Option<PathBuf> {
    DATA_DIR.lock().ok()?.clone()
}

fn rgb_text(text: &str, color: RgbColor) -> TextComponent {
    TextComponent::text(text).color_rgb(color).bold(false).italic(false)
}

fn styled_component(raw: &str, default_color: RgbColor) -> TextComponent {
    let base = crate::richtext::HexRgb {
        r: default_color.r,
        g: default_color.g,
        b: default_color.b,
    };
    let mut spans = crate::richtext::parse_styled_spans(raw, base).into_iter();
    let Some(first) = spans.next() else {
        return TextComponent::text("").bold(false).italic(false);
    };
    let mut root = TextComponent::text(&first.text)
        .color_rgb(RgbColor {
            r: first.color.r,
            g: first.color.g,
            b: first.color.b,
        })
        .bold(first.bold)
        .italic(first.italic);
    for span in spans {
        root = root.add_child(
            TextComponent::text(&span.text)
                .color_rgb(RgbColor {
                    r: span.color.r,
                    g: span.color.g,
                    b: span.color.b,
                })
                .bold(span.bold)
                .italic(span.italic),
        );
    }
    root
}

fn detect_loaded_modules(server_ref: &Server) -> Vec<LoadedNxModule> {
    let nodes: HashSet<String> = server_ref
        .get_all_permissions()
        .into_iter()
        .map(|p| p.node)
        .collect();
    let mut namespaces: HashSet<String> = HashSet::new();
    for node in &nodes {
        let Some((ns, rest)) = node.split_once(':') else {
            continue;
        };
        if ns == "nxcore" {
            continue;
        }
        if ns.starts_with("nx")
            && ns.len() > 2
            && ns
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            && (rest == "command" || rest.starts_with("command."))
        {
            namespaces.insert(ns.to_string());
        }
    }
    let mut sorted_ns: Vec<String> = namespaces.into_iter().collect();
    sorted_ns.sort();

    let mut modules = Vec::with_capacity(1 + sorted_ns.len());
    modules.push(LoadedNxModule {
        name: "NXCore".to_string(),
        command: "/nxcore".to_string(),
        reload_cmd: None,
    });
    for ns in sorted_ns {
        let reload_cmd = if nodes.contains(&format!("{ns}:command.reload")) {
            Some(format!("{ns} reload"))
        } else {
            None
        };
        modules.push(LoadedNxModule {
            name: format_nx_module_name(&ns),
            command: format!("/{ns}"),
            reload_cmd,
        });
    }
    modules
}

fn nx_divider() -> TextComponent {
    rgb_text("────────────────────────────", COLOR_DIVIDER)
}

fn nx_header(prefix: &str, title: &str) -> TextComponent {
    styled_component(&format!("{prefix} "), COLOR_ACCENT)
        .add_child(rgb_text("» ", COLOR_MUTED))
        .add_child(styled_component(
            &format!("<gradient:#FFFFFF:#B784F7>{title}</gradient>"),
            COLOR_CREAM,
        ))
}

fn prefixed(prefix: &str, body: &str, color: RgbColor) -> TextComponent {
    styled_component(&format!("{prefix} "), COLOR_ACCENT)
        .add_child(rgb_text("» ", COLOR_MUTED))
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
        require_perm(&sender, PERM_HELP).await?;
        let cfg = current_config();
        sender.send_message(prefixed(
            &cfg.prefix,
            &format!("NXCore v{PLUGIN_VERSION} by {PLUGIN_AUTHOR}"),
            COLOR_CREAM,
        ));
        sender.send_message(rgb_text(
            tr(
                cfg.lang,
                "Core runtime dependency and dynamic variable engine for the NX plugin suite.",
                "Plugin inti dan engine variabel dinamis untuk suite plugin NX.",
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
        require_perm(&sender, PERM_MODULES).await?;
        let cfg = current_config();
        let modules = detect_loaded_modules(&server_ref);
        sender.send_message(nx_divider());
        sender.send_message(nx_header(
            &cfg.prefix,
            tr(cfg.lang, "NX Suite Modules", "Modul NX Suite"),
        ));
        for module in modules {
            let status = tr(cfg.lang, "Loaded", "Aktif");
            let line = rgb_text(&format!("  {} ", module.name), COLOR_CREAM)
                .add_child(rgb_text(&format!("[{status}] "), COLOR_DONE))
                .add_child(rgb_text(&module.command, COLOR_MUTED));
            sender.send_message(line);
        }
        sender.send_message(nx_divider());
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
        require_perm(&sender, PERM_HELP).await?;
        let cfg = current_config();
        sender.send_message(nx_divider());
        sender.send_message(nx_header(
            &cfg.prefix,
            &format!("NXCore v{PLUGIN_VERSION}"),
        ));
        let lines: [(&str, &str); 4] = match cfg.lang {
            Lang::En => [
                ("/nxcore help", "show commands and active NX shortcuts"),
                ("/nxcore modules", "list installed NX plugins"),
                ("/nxcore version", "show NXCore version and author"),
                ("/nxcore vars list|info|parse", "inspect and test variables"),
            ],
            Lang::Id => [
                ("/nxcore help", "tampilkan perintah dan pintasan NX aktif"),
                ("/nxcore modules", "daftar plugin NX yang terpasang"),
                ("/nxcore version", "info versi dan pembuat NXCore"),
                ("/nxcore vars list|info|parse", "cek dan uji variabel"),
            ],
        };
        for (cmd_label, desc) in lines {
            sender.send_message(
                rgb_text(&format!("  {cmd_label} "), COLOR_ACCENT)
                    .add_child(rgb_text(desc, COLOR_CREAM)),
            );
        }
        if sender.is_console() || sender.has_permission(PERM_RELOAD.to_string()).await {
            sender.send_message(
                rgb_text("  /nxcore reload ", COLOR_MUTED).add_child(rgb_text(
                    tr(
                        cfg.lang,
                        "reload NXCore and active NX modules (OP)",
                        "muat ulang config NXCore dan modul NX (OP)",
                    ),
                    COLOR_MUTED,
                )),
            );
        }
        let active_cmds: Vec<String> = detect_loaded_modules(&server_ref)
            .into_iter()
            .filter(|m| m.name != "NXCore")
            .map(|m| m.command)
            .collect();
        if !active_cmds.is_empty() {
            sender.send_message(rgb_text(
                &format!(
                    "  {}: {}",
                    tr(cfg.lang, "Active", "Aktif"),
                    active_cmds.join(", ")
                ),
                COLOR_MUTED,
            ));
        }
        sender.send_message(nx_divider());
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
        if !sender.is_console() && !sender.has_permission(PERM_RELOAD.to_string()).await {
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
                let arc = Arc::new(loaded);
                if let Ok(mut slot) = CONFIG.lock() {
                    *slot = Arc::clone(&arc);
                }
                arc
            }
            Err(err) => return Err(CommandError::CommandFailed(rgb_text(&err, COLOR_WARN))),
        };
        sync_builtin_vars(&cfg);
        if cfg.vars_enabled {
            refresh_server_placeholders(&server_ref, &cfg);
            start_vars_task(cfg.vars_refresh_ticks);
        } else {
            if let Ok(mut slot) = VARS_TASK_ID.lock()
                && let Some(old_id) = slot.take()
            {
                scheduler::cancel_task(old_id);
            }
            if let Ok(mut reg) = VARS.lock() {
                reg.clear_builtin_runtime();
            }
        }

        let mut reloaded = vec!["NXCore".to_string()];
        for module in detect_loaded_modules(&server_ref) {
            if let Some(cmd) = module.reload_cmd {
                server_ref
                    .execute_command(cmd, server::CommandSender::Console)
                    .await;
                reloaded.push(module.name);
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

struct VarsListCmd;

impl CommandHandler for VarsListCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        _args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        require_perm(&sender, PERM_VARS).await?;
        let cfg = current_config();
        if !cfg.vars_enabled {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Variable engine is disabled in NXCore config.toml.",
                    "Engine variabel dimatikan di config.toml NXCore.",
                ),
                COLOR_WARN,
            )));
        }
        let exps = VARS
            .lock()
            .map(|reg| reg.list_expansions())
            .unwrap_or_default();
        sender.send_message(nx_divider());
        sender.send_message(nx_header(
            &cfg.prefix,
            &format!(
                "{} ({})",
                tr(cfg.lang, "Variable Groups", "Grup Variabel"),
                exps.len()
            ),
        ));
        for (ns, info) in exps {
            let line = rgb_text(&format!("  %{ns}_*% "), COLOR_ACCENT)
                .add_child(rgb_text(
                    &format!("• {} keys • {}", info.keys.len(), info.provider),
                    COLOR_MUTED,
                ));
            sender.send_message(line);
        }
        sender.send_message(nx_divider());
        Ok(1)
    }
}

struct VarsInfoCmd;

impl CommandHandler for VarsInfoCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        require_perm(&sender, PERM_VARS).await?;
        let cfg = current_config();
        if !cfg.vars_enabled {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Variable engine is disabled in NXCore config.toml.",
                    "Engine variabel dimatikan di config.toml NXCore.",
                ),
                COLOR_WARN,
            )));
        }
        let Some(ns) = arg_str(&args, "namespace") else {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Usage: /nx vars info <namespace>",
                    "Penggunaan: /nx vars info <namespace>",
                ),
                COLOR_WARN,
            )));
        };
        let info = VARS
            .lock()
            .ok()
            .and_then(|reg| reg.get_expansion(&ns).cloned());
        let Some(info) = info else {
            return Err(CommandError::CommandFailed(rgb_text(
                &format!(
                    "{} '{ns}'",
                    tr(cfg.lang, "Unknown variable group", "Grup variabel tidak ditemukan")
                ),
                COLOR_WARN,
            )));
        };
        let ns_low = ns.to_ascii_lowercase();
        sender.send_message(prefixed(
            &cfg.prefix,
            &format!("{ns_low} ({})", info.provider),
            COLOR_CREAM,
        ));
        if !info.description.is_empty() {
            sender.send_message(rgb_text(&format!("  {}", info.description), COLOR_MUTED));
        }
        if info.keys.is_empty() {
            sender.send_message(rgb_text(
                tr(cfg.lang, "  No keys listed yet.", "  Belum ada key terdaftar."),
                COLOR_MUTED,
            ));
        } else {
            let formatted: Vec<String> = info
                .keys
                .iter()
                .map(|k| format!("%{ns_low}_{k}%"))
                .collect();
            sender.send_message(rgb_text(&format!("  {}", formatted.join(" ")), COLOR_DONE));
        }
        Ok(1)
    }
}

struct VarsParseCmd;

impl CommandHandler for VarsParseCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        server_ref: Server,
        args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        require_perm(&sender, PERM_VARS).await?;
        let cfg = current_config();
        if !cfg.vars_enabled {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Variable engine is disabled in NXCore config.toml.",
                    "Engine variabel dimatikan di config.toml NXCore.",
                ),
                COLOR_WARN,
            )));
        }
        let Some(text) = arg_str(&args, "text") else {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Usage: /nx vars parse <text>",
                    "Penggunaan: /nx vars parse <teks>",
                ),
                COLOR_WARN,
            )));
        };
        if text.len() > MAX_TEMPLATE_LEN {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Template text is too long.",
                    "Teks template terlalu panjang.",
                ),
                COLOR_WARN,
            )));
        }
        let player_opt = sender.as_player();
        maybe_refresh_for_parse(&server_ref, &cfg, player_opt.as_ref());
        let target_uid = player_opt.map(|p| uuid_hex(p.get_id()));
        let resolved = VARS
            .lock()
            .map_err(|_| CommandError::CommandFailed(rgb_text("Registry error.", COLOR_WARN)))?
            .parse(target_uid.as_deref(), &text)
            .map_err(|err| CommandError::CommandFailed(rgb_text(err, COLOR_WARN)))?;
        sender.send_message(
            styled_component(&format!("{} ", cfg.prefix), COLOR_ACCENT)
                .add_child(styled_component(&resolved, COLOR_CREAM)),
        );
        Ok(1)
    }
}

struct VarsParseForCmd;

impl CommandHandler for VarsParseForCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        server_ref: Server,
        args: ConsumedArgs,
    ) -> std::result::Result<i32, CommandError> {
        if !sender.is_console() && !sender.has_permission(PERM_VARS_PARSEFOR.to_string()).await {
            return Err(CommandError::PermissionDenied);
        }
        let cfg = current_config();
        if !cfg.vars_enabled {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Variable engine is disabled in NXCore config.toml.",
                    "Engine variabel dimatikan di config.toml NXCore.",
                ),
                COLOR_WARN,
            )));
        }
        let (Some(target_name), Some(text)) = (arg_str(&args, "player"), arg_str(&args, "text"))
        else {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Usage: /nx vars parsefor <player> <text>",
                    "Penggunaan: /nx vars parsefor <player> <teks>",
                ),
                COLOR_WARN,
            )));
        };
        if text.len() > MAX_TEMPLATE_LEN {
            return Err(CommandError::CommandFailed(rgb_text(
                tr(
                    cfg.lang,
                    "Template text is too long.",
                    "Teks template terlalu panjang.",
                ),
                COLOR_WARN,
            )));
        }
        let target_player = server_ref.get_player_by_name(&target_name);
        maybe_refresh_for_parse(&server_ref, &cfg, target_player.as_ref());
        let target_uid = if let Some(p) = target_player {
            Some(uuid_hex(p.get_id()))
        } else {
            VARS.lock()
                .ok()
                .and_then(|reg| reg.uuid_for_name(&target_name).map(str::to_string))
        };
        let Some(uid) = target_uid else {
            return Err(CommandError::CommandFailed(rgb_text(
                &format!(
                    "{}: {target_name}",
                    tr(cfg.lang, "Player not found", "Pemain tidak ditemukan")
                ),
                COLOR_WARN,
            )));
        };
        let resolved = VARS
            .lock()
            .map_err(|_| CommandError::CommandFailed(rgb_text("Registry error.", COLOR_WARN)))?
            .parse(Some(&uid), &text)
            .map_err(|err| CommandError::CommandFailed(rgb_text(err, COLOR_WARN)))?;
        sender.send_message(
            styled_component(&format!("{} ", cfg.prefix), COLOR_ACCENT)
                .add_child(styled_component(&resolved, COLOR_CREAM)),
        );
        Ok(1)
    }
}

struct NamespaceSuggest;

impl CommandSuggestionHandler for NamespaceSuggest {
    async fn suggest(
        &self,
        _sender: CommandSender,
        _server: Server,
        request: SuggestionRequest,
    ) -> CommandSuggestions {
        if !current_config().vars_enabled {
            return build_suggestions(&request, std::iter::empty());
        }
        let names = VARS
            .lock()
            .map(|reg| reg.namespace_names())
            .unwrap_or_default();
        build_suggestions(&request, names)
    }
}

struct OnlinePlayerSuggest;

impl CommandSuggestionHandler for OnlinePlayerSuggest {
    async fn suggest(
        &self,
        _sender: CommandSender,
        server_ref: Server,
        request: SuggestionRequest,
    ) -> CommandSuggestions {
        let names = server_ref
            .get_all_players()
            .into_iter()
            .map(|p| p.get_name());
        build_suggestions(&request, names)
    }
}

struct JoinHandler;

impl EventHandler<PlayerJoinEvent> for JoinHandler {
    async fn handle(&self, server_ref: Server, event: EventRef<'_, PlayerJoinEvent>) {
        let Ok(ev) = event.get() else { return };
        let cfg = current_config();
        if cfg.vars_enabled {
            refresh_server_and_player(&server_ref, &cfg, Some(&ev.player));
        }
        if !cfg.join_welcome {
            return;
        }
        let active: Vec<String> = detect_loaded_modules(&server_ref)
            .into_iter()
            .map(|m| m.command)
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

struct LeaveHandler;

impl EventHandler<PlayerLeaveEvent> for LeaveHandler {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerLeaveEvent>) {
        let Ok(ev) = event.get() else { return };
        let uid = uuid_hex(ev.player.get_id());
        if let Ok(mut reg) = VARS.lock() {
            reg.clear_player_all(&uid);
        }
        if let Ok(mut gs) = GUI_SESSIONS.lock() {
            gs.clear_player(&uid);
        }
    }
}

fn build_vars_node() -> CommandNode {
    CommandNode::literal("vars")
        .then(CommandNode::literal("list").execute(VarsListCmd))
        .then(
            CommandNode::literal("info").then(
                CommandNode::argument("namespace", &ArgumentType::String(StringType::SingleWord))
                    .suggest(NamespaceSuggest)
                    .execute(VarsInfoCmd),
            ),
        )
        .then(
            CommandNode::literal("parse").then(
                CommandNode::argument("text", &ArgumentType::String(StringType::Greedy))
                    .execute(VarsParseCmd),
            ),
        )
        .then(
            CommandNode::literal("parsefor").then(
                CommandNode::argument("player", &ArgumentType::String(StringType::SingleWord))
                    .suggest(OnlinePlayerSuggest)
                    .then(
                        CommandNode::argument("text", &ArgumentType::String(StringType::Greedy))
                            .execute(VarsParseForCmd),
                    ),
            ),
        )
        .execute(VarsListCmd)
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
            description: "Shared core dependency, suite manager, and dynamic variable engine for the NX suite by JustSEMI.".into(),
            dependencies: Vec::new(),
            permissions: vec!["fs.read.data".into(), "fs.write.data".into()],
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        let data_dir = PathBuf::from(context.get_data_folder());
        if let Ok(mut slot) = DATA_DIR.lock() {
            *slot = Some(data_dir.clone());
        }
        let cfg = match load_or_create_config(&data_dir) {
            Ok(loaded) => {
                let arc = Arc::new(loaded);
                if let Ok(mut slot) = CONFIG.lock() {
                    *slot = Arc::clone(&arc);
                }
                arc
            }
            Err(err) => {
                warn!("{err} (path: {}); using default config.", data_dir.display());
                Arc::new(CoreConfig::default())
            }
        };
        sync_builtin_vars(&cfg);
        if cfg.vars_enabled {
            refresh_server_placeholders(&context.get_server(), &cfg);
            start_vars_task(cfg.vars_refresh_ticks);
        }

        for (node, description, default) in [
            (PERM_ROOT, "Access /nxcore root command", PermissionDefault::Allow),
            (PERM_HELP, "Use /nxcore help and /nxcore version", PermissionDefault::Allow),
            (PERM_MODULES, "Use /nxcore modules", PermissionDefault::Allow),
            (PERM_VARS, "Use /nxcore vars list, info, and parse", PermissionDefault::Allow),
            (PERM_VARS_PARSEFOR, "Use /nxcore vars parsefor", PermissionDefault::Op(PermissionLevel::Two)),
            (PERM_RELOAD, "Use /nxcore reload", PermissionDefault::Op(PermissionLevel::Two)),
        ] {
            context.register_permission(&Permission {
                node: node.to_string(),
                description: description.to_string(),
                default,
                children: Vec::new(),
            })?;
        }

        let names = vec!["nxcore".to_string(), "nx".to_string()];
        let cmd = Command::new(&names, "NXCore suite hub, module manager, and variable engine")
            .then(CommandNode::literal("modules").execute(NxModulesCmd))
            .then(CommandNode::literal("list").execute(NxModulesCmd))
            .then(CommandNode::literal("version").execute(NxVersionCmd))
            .then(CommandNode::literal("ver").execute(NxVersionCmd))
            .then(CommandNode::literal("help").execute(NxHelpCmd))
            .then(CommandNode::literal("reload").execute(NxReloadCmd))
            .then(build_vars_node())
            .execute(NxHelpCmd);
        context.register_command(cmd, PERM_ROOT.to_string()).await;

        context.register_event_handler::<PlayerJoinEvent, _>(
            JoinHandler,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<PlayerLeaveEvent, _>(
            LeaveHandler,
            EventPriority::Normal,
            false,
        );

        info!(
            "NXCore v{PLUGIN_VERSION} by {PLUGIN_AUTHOR} loaded with built-in variable engine. Run /nxcore help in-game."
        );
        Ok(())
    }

    async fn on_unload(&self, _context: Context) -> Result<()> {
        if let Ok(mut slot) = VARS_TASK_ID.lock()
            && let Some(task_id) = slot.take()
        {
            scheduler::cancel_task(task_id);
        }
        Ok(())
    }

    async fn handle_ipc_message(
        &self,
        sender: String,
        message: Vec<u8>,
    ) -> std::result::Result<Vec<u8>, String> {
        let cfg = current_config();
        if message.len() > MAX_IPC_MESSAGE_LEN {
            return Err("ipc message too long".to_string());
        }
        let text = std::str::from_utf8(&message).map_err(|_| "invalid utf-8".to_string())?;
        let mut parts = text.split('\t');
        let Some(op) = parts.next() else {
            return Err("empty ipc message".to_string());
        };
        if op.starts_with("nxbar:") {
            let now_ms = now_unix_ms();
            let mut gs = GUI_SESSIONS
                .lock()
                .map_err(|_| "gui registry poisoned".to_string())?;
            return match op {
                "nxbar:hold" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    let dur_ms = parts
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(2500);
                    gs.hold_actionbar(uid, dur_ms, now_ms)?;
                    Ok(b"ok".to_vec())
                }
                "nxbar:release" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    let removed = gs.release_actionbar(uid);
                    Ok(format!("ok\t{}", u8::from(removed)).into_bytes())
                }
                "nxbar:check" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    let rem = gs.actionbar_remaining_ms(uid, now_ms);
                    if rem > 0 {
                        Ok(format!("hold\t{rem}").into_bytes())
                    } else {
                        Ok(b"ok".to_vec())
                    }
                }
                _ => Err("unknown nxbar command".to_string()),
            };
        }
        if op.starts_with("nxgui:") {
            let now_ms = now_unix_ms();
            let mut gs = GUI_SESSIONS
                .lock()
                .map_err(|_| "gui registry poisoned".to_string())?;
            return match op {
                "nxgui:open" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    let screen = parts.next().unwrap_or("Generic9x6");
                    let session_gen = gs.open(&sender, uid, screen, now_ms)?;
                    let preserve = u8::from(cfg.gui_preserve_cursor);
                    Ok(format!("ok\t{session_gen}\t{preserve}\t{}", cfg.gui_open_guard_ticks).into_bytes())
                }
                "nxgui:click" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    let session_gen = parts
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .ok_or_else(|| "invalid session gen".to_string())?;
                    let decision = gs.click(
                        &sender,
                        uid,
                        session_gen,
                        now_ms,
                        cfg.gui_preserve_cursor,
                        cfg.gui_click_cooldown_ms,
                    );
                    Ok(decision.as_reply().as_bytes().to_vec())
                }
                "nxgui:close" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    let session_gen = parts
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .ok_or_else(|| "invalid session gen".to_string())?;
                    let force = parts.next().is_some_and(|s| s == "1" || s == "force");
                    let removed = gs.close(
                        &sender,
                        uid,
                        session_gen,
                        force,
                        now_ms,
                        cfg.gui_open_guard_ticks,
                    );
                    Ok(format!("ok\t{}", u8::from(removed)).into_bytes())
                }
                "nxgui:status" => {
                    let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                    if let Some(sess) = gs.status(uid) {
                        Ok(format!(
                            "ok\t{}\t{}\t{}",
                            sess.plugin, sess.screen, sess.session_gen
                        )
                        .into_bytes())
                    } else {
                        Ok(b"none".to_vec())
                    }
                }
                _ => Err("unknown nxgui command".to_string()),
            };
        }
        if !cfg.vars_enabled {
            return Err("vars disabled".to_string());
        }
        match op {
            "nxvar:register" => {
                let ns = parts.next().ok_or_else(|| "missing namespace".to_string())?;
                let keys_csv = parts.next().unwrap_or("");
                let desc = parts.next().unwrap_or("");
                let mut keys = Vec::with_capacity(MAX_PLAYER_KEYS_PER_NS);
                let mut pre_dropped = 0usize;
                for item in keys_csv.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    if keys.len() >= MAX_PLAYER_KEYS_PER_NS {
                        pre_dropped += 1;
                    } else {
                        keys.push(item.to_string());
                    }
                }
                let mut reg = VARS.lock().map_err(|_| "registry poisoned".to_string())?;
                let dropped = reg.register_external(&sender, ns, keys, desc)? + pre_dropped;
                if dropped == 0 {
                    Ok(b"ok".to_vec())
                } else {
                    Ok(format!("ok;dropped={dropped}").into_bytes())
                }
            }
            "nxvar:set_global" => {
                let mut global_parts = text.splitn(4, '\t');
                let _ = global_parts.next();
                let ns = global_parts
                    .next()
                    .ok_or_else(|| "missing namespace".to_string())?;
                let key = global_parts
                    .next()
                    .ok_or_else(|| "missing key".to_string())?;
                let val = global_parts.next().unwrap_or("");
                let mut reg = VARS.lock().map_err(|_| "registry poisoned".to_string())?;
                reg.set_global(&sender, ns, key, val)?;
                Ok(b"ok".to_vec())
            }
            "nxvar:set_player" => {
                let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                let pname = parts.next().unwrap_or("");
                let ns = parts.next().ok_or_else(|| "missing namespace".to_string())?;
                let mut pairs = Vec::with_capacity(MAX_PLAYER_KEYS_PER_NS);
                let mut pre_dropped = 0usize;
                for kv in parts {
                    if let Some((k, v)) = kv.split_once('=') {
                        if pairs.len() >= MAX_PLAYER_KEYS_PER_NS {
                            pre_dropped += 1;
                        } else {
                            pairs.push((k, v));
                        }
                    }
                }
                let mut reg = VARS.lock().map_err(|_| "registry poisoned".to_string())?;
                let dropped = reg.set_player_batch(&sender, uid, pname, ns, pairs)? + pre_dropped;
                if dropped == 0 {
                    Ok(b"ok".to_vec())
                } else {
                    Ok(format!("ok;dropped={dropped}").into_bytes())
                }
            }
            "nxvar:clear_player" => {
                let uid = parts.next().ok_or_else(|| "missing uuid".to_string())?;
                let mut reg = VARS.lock().map_err(|_| "registry poisoned".to_string())?;
                let removed = reg.clear_player_by_sender(&sender, uid)?;
                Ok(format!("ok;removed={removed}").into_bytes())
            }
            "nxvar:get" => {
                let uid = parts.next().unwrap_or("");
                let key = parts.next().ok_or_else(|| "missing key".to_string())?;
                if !uid.is_empty() && !is_valid_uuid_hex(uid) {
                    return Err("invalid player uuid".to_string());
                }
                let uid_opt = (!uid.is_empty()).then_some(uid);
                let val = VARS
                    .lock()
                    .map_err(|_| "registry poisoned".to_string())?
                    .get(uid_opt, key)
                    .unwrap_or("")
                    .to_string();
                Ok(val.into_bytes())
            }
            "nxvar:parse" => {
                let uid = parts.next().unwrap_or("");
                if !uid.is_empty() && !is_valid_uuid_hex(uid) {
                    return Err("invalid player uuid".to_string());
                }
                let prefix_len = "nxvar:parse\t".len() + uid.len() + 1;
                let template = text.get(prefix_len..).unwrap_or("");
                if template.len() > MAX_TEMPLATE_LEN {
                    return Err("template too long".to_string());
                }
                let uid_opt = (!uid.is_empty()).then_some(uid);
                let resolved = VARS
                    .lock()
                    .map_err(|_| "registry poisoned".to_string())?
                    .parse(uid_opt, template)?;
                Ok(resolved.into_bytes())
            }
            "nxvar:list" => {
                let encoded = VARS
                    .lock()
                    .map_err(|_| "registry poisoned".to_string())?
                    .encode_list();
                Ok(encoded.into_bytes())
            }
            _ => Err("unknown ipc command".to_string()),
        }
    }
}

register_plugin!(NxCorePlugin);
