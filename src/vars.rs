use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub const MAX_NAMESPACES: usize = 32;
pub const MAX_GLOBAL_KEYS: usize = 256;
pub const MAX_GLOBAL_KEYS_PER_NS: usize = 32;
pub const MAX_PLAYER_KEYS_PER_NS: usize = 32;
pub const MAX_PLAYER_KEYS_TOTAL: usize = 128;
pub const MAX_PLAYERS: usize = 512;
pub const MAX_VALUE_LEN: usize = 256;
pub const MAX_TOKEN_LEN: usize = 64;
pub const MAX_PLAYER_NAME_LEN: usize = 32;
pub const MAX_TEMPLATE_LEN: usize = 4096;
pub const MAX_PARSED_OUTPUT_LEN: usize = 8192;
pub const MAX_IPC_MESSAGE_LEN: usize = 8192;

pub const RESERVED_NAMESPACES: [&str; 3] = ["server", "player", "nx"];

// Canonical NX namespace to expected plugin sender name mapping.
const CANONICAL_NAMESPACES: [(&str, &str); 7] = [
    ("nxskills", "nxskills"),
    ("nxquests", "nxquests"),
    ("nxtrade", "nxtrade"),
    ("nxauth", "nxauth"),
    ("nxessentials", "nxessentials"),
    ("nxtab", "nxtab"),
    ("nxshop", "nxshop"),
];

pub fn is_valid_ident(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 32
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub fn is_valid_uuid_hex(raw: &str) -> bool {
    raw.len() == 32 && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-')
}

pub fn to_lower_cow(raw: &str) -> Cow<'_, str> {
    if raw.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(raw.to_ascii_lowercase())
    } else {
        Cow::Borrowed(raw)
    }
}

pub fn sanitize_value(raw: &str) -> Cow<'_, str> {
    if raw.len() <= MAX_VALUE_LEN
        && !raw
            .bytes()
            .any(|b| matches!(b, b'\n' | b'\r' | b'\t' | b'\x1e'))
    {
        return Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len().min(MAX_VALUE_LEN));
    for ch in raw.chars() {
        let mapped = match ch {
            '\n' | '\r' | '\t' | '\x1e' => ' ',
            other => other,
        };
        if out.len() + mapped.len_utf8() > MAX_VALUE_LEN {
            break;
        }
        out.push(mapped);
    }
    Cow::Owned(out)
}

pub fn sanitize_player_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(trimmed.len().min(MAX_PLAYER_NAME_LEN));
    for ch in trimmed.chars() {
        if ch.is_control() || ch == '\x1e' {
            continue;
        }
        if out.len() + ch.len_utf8() > MAX_PLAYER_NAME_LEN {
            break;
        }
        out.push(ch);
    }
    let final_trim = out.trim();
    if final_trim.is_empty() {
        None
    } else if final_trim.len() == out.len() {
        Some(out)
    } else {
        Some(final_trim.to_string())
    }
}

fn push_checked(out: &mut String, s: &str, max_len: usize) -> Result<(), &'static str> {
    if out.len().saturating_add(s.len()) > max_len {
        return Err("parsed output too long");
    }
    out.push_str(s);
    Ok(())
}

pub fn parse_template_bounded<'a>(
    template: &str,
    max_output_len: usize,
    mut lookup: impl FnMut(&str) -> Option<&'a str>,
) -> Result<String, &'static str> {
    if template.len() > MAX_TEMPLATE_LEN {
        return Err("template too long");
    }
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len().min(max_output_len));
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'%' {
                i += 1;
            }
            push_checked(&mut out, &template[start..i], max_output_len)?;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i + 1] == b'%' {
            push_checked(&mut out, "%", max_output_len)?;
            i += 2;
            continue;
        }
        let mut j = i + 1;
        while j < bytes.len() && j - (i + 1) <= MAX_TOKEN_LEN && is_token_char(bytes[j]) {
            j += 1;
        }
        if j > i + 1 && j - (i + 1) <= MAX_TOKEN_LEN && j < bytes.len() && bytes[j] == b'%' {
            let raw_tok = &template[i + 1..j];
            let key = to_lower_cow(raw_tok);
            if let Some(val) = lookup(&key) {
                push_checked(&mut out, val, max_output_len)?;
                i = j + 1;
                continue;
            }
            // Keep the closing '%' so %unknown%next_var% can still resolve %next_var%.
            push_checked(&mut out, "%", max_output_len)?;
            push_checked(&mut out, raw_tok, max_output_len)?;
            i = j;
            continue;
        }
        push_checked(&mut out, "%", max_output_len)?;
        i += 1;
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct ExpansionInfo {
    pub provider: String,
    pub description: String,
    pub keys: Vec<String>,
}

type NsMap = HashMap<String, HashMap<String, String>>;

#[derive(Debug, Default)]
pub struct VarRegistry {
    expansions: HashMap<String, ExpansionInfo>,
    global: NsMap,
    players: HashMap<String, NsMap>,
    name_to_uuid: HashMap<String, String>,
    online_players: HashSet<String>,
    online_names: HashMap<String, String>,
}

fn namespaces_overlap(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    (a.len() < b.len() && b.starts_with(a) && b.as_bytes().get(a.len()) == Some(&b'_'))
        || (b.len() < a.len() && a.starts_with(b) && a.as_bytes().get(b.len()) == Some(&b'_'))
}

impl VarRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    fn total_global_keys(&self) -> usize {
        self.global.values().map(HashMap::len).sum()
    }

    pub fn register_builtin(&mut self, namespace: &str, keys: &[&str], description: &str) {
        let ns = to_lower_cow(namespace.trim()).into_owned();
        let mut clean_keys: Vec<String> = keys
            .iter()
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        clean_keys.sort();
        clean_keys.dedup();
        self.expansions.insert(
            ns,
            ExpansionInfo {
                provider: "nxcore".to_string(),
                description: sanitize_value(description).into_owned(),
                keys: clean_keys,
            },
        );
    }

    pub fn register_external(
        &mut self,
        sender: &str,
        namespace: &str,
        keys: Vec<String>,
        description: &str,
    ) -> Result<usize, String> {
        let sender = sender.trim().to_ascii_lowercase();
        let ns = namespace.trim().to_ascii_lowercase();
        if sender.is_empty() {
            return Err("empty sender".to_string());
        }
        if !is_valid_ident(&ns) {
            return Err("invalid namespace".to_string());
        }
        if RESERVED_NAMESPACES.contains(&ns.as_str())
            || RESERVED_NAMESPACES.iter().any(|r| namespaces_overlap(r, &ns))
        {
            return Err(format!("namespace '{ns}' is reserved by nxcore"));
        }
        if let Some((_, expected_sender)) = CANONICAL_NAMESPACES.iter().find(|(c, _)| *c == ns)
            && sender != *expected_sender
        {
            return Err(format!(
                "namespace '{ns}' is reserved for plugin '{expected_sender}'"
            ));
        }
        for (canonical, expected_sender) in CANONICAL_NAMESPACES {
            if namespaces_overlap(canonical, &ns) && sender != expected_sender {
                return Err(format!(
                    "namespace '{ns}' overlaps canonical namespace '{canonical}'"
                ));
            }
        }
        if let Some(existing) = self.expansions.get(&ns)
            && existing.provider != sender
        {
            return Err(format!(
                "namespace '{ns}' is already owned by '{}'",
                existing.provider
            ));
        }
        if !self.expansions.contains_key(&ns) {
            if self.expansions.len() >= MAX_NAMESPACES {
                return Err("placeholder namespace limit reached".to_string());
            }
            if let Some(conflict) = self
                .expansions
                .keys()
                .find(|existing| namespaces_overlap(existing, &ns))
            {
                return Err(format!(
                    "namespace '{ns}' overlaps existing namespace '{conflict}'"
                ));
            }
        }
        let mut clean_keys = Vec::with_capacity(keys.len().min(MAX_PLAYER_KEYS_PER_NS));
        let mut dropped = 0usize;
        for raw_k in keys {
            let k = raw_k.trim().to_ascii_lowercase();
            if !is_valid_ident(&k) {
                dropped += 1;
                continue;
            }
            if clean_keys.len() >= MAX_PLAYER_KEYS_PER_NS {
                dropped += 1;
                continue;
            }
            clean_keys.push(k);
        }
        clean_keys.sort();
        clean_keys.dedup();
        self.expansions.insert(
            ns,
            ExpansionInfo {
                provider: sanitize_value(&sender).into_owned(),
                description: sanitize_value(description).into_owned(),
                keys: clean_keys,
            },
        );
        Ok(dropped)
    }

    pub fn replace_config_globals(&mut self, entries: impl IntoIterator<Item = (String, String)>) {
        self.global.remove("nx");
        let existing_total = self.total_global_keys();
        let mut nx_map = HashMap::new();
        let mut keys = Vec::new();
        for (raw_k, raw_v) in entries {
            let k = raw_k.trim().to_ascii_lowercase();
            if !is_valid_ident(&k) {
                continue;
            }
            if !nx_map.contains_key(&k) && existing_total + nx_map.len() >= MAX_GLOBAL_KEYS {
                break;
            }
            nx_map.insert(k.clone(), sanitize_value(&raw_v).into_owned());
            keys.push(k);
        }
        self.global.insert("nx".to_string(), nx_map);
        keys.sort();
        keys.dedup();
        self.expansions.insert(
            "nx".to_string(),
            ExpansionInfo {
                provider: "nxcore".to_string(),
                description: "Custom placeholders from NXCore config.toml".to_string(),
                keys,
            },
        );
    }

    pub fn clear_builtin_runtime(&mut self) {
        self.global.remove("server");
        self.online_players.clear();
        self.online_names.clear();
        self.players.retain(|uid, ns_map| {
            ns_map.remove("player");
            if ns_map.is_empty() {
                self.name_to_uuid.retain(|_, v| v != uid);
                false
            } else {
                true
            }
        });
    }

    pub fn set_builtin_globals(&mut self, entries: &[(&str, &str)]) {
        let other_total = self
            .global
            .iter()
            .filter(|(ns, _)| ns.as_str() != "server")
            .map(|(_, m)| m.len())
            .sum::<usize>();
        let server_map = self.global.entry("server".to_string()).or_default();
        for (k, v) in entries {
            let key = to_lower_cow(k.trim());
            if !server_map.contains_key(key.as_ref())
                && other_total + server_map.len() >= MAX_GLOBAL_KEYS
            {
                continue;
            }
            server_map.insert(key.into_owned(), sanitize_value(v).into_owned());
        }
    }

    pub fn set_builtin_player(
        &mut self,
        uuid_hex: &str,
        player_name: &str,
        entries: &[(&str, String)],
    ) {
        let uid = to_lower_cow(uuid_hex.trim());
        if !is_valid_uuid_hex(&uid) {
            return;
        }
        let uid_owned = uid.into_owned();
        if !self.players.contains_key(&uid_owned) && self.players.len() >= MAX_PLAYERS {
            return;
        }
        self.online_players.insert(uid_owned.clone());
        if let Some(clean_name) = sanitize_player_name(player_name) {
            let pname = clean_name.to_ascii_lowercase();
            self.online_names.insert(pname.clone(), uid_owned.clone());
            self.name_to_uuid.insert(pname, uid_owned.clone());
        }
        let ns_map = self.players.entry(uid_owned).or_default();
        let player_map = ns_map.entry("player".to_string()).or_default();
        for (k, v) in entries {
            let key = to_lower_cow(k.trim());
            player_map.insert(key.into_owned(), sanitize_value(v).into_owned());
        }
    }

    pub fn set_global(
        &mut self,
        sender: &str,
        namespace: &str,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        let sender = sender.trim().to_ascii_lowercase();
        let ns = namespace.trim().to_ascii_lowercase();
        let k = key.trim().to_ascii_lowercase();
        if !is_valid_ident(&k) {
            return Err("invalid key".to_string());
        }
        let Some(info) = self.expansions.get(&ns) else {
            return Err(format!("namespace '{ns}' is not registered"));
        };
        if info.provider != sender {
            return Err(format!("sender '{sender}' does not own namespace '{ns}'"));
        }
        let total = self.total_global_keys();
        let map = self.global.entry(ns).or_default();
        if !map.contains_key(&k) {
            if map.len() >= MAX_GLOBAL_KEYS_PER_NS {
                return Err("namespace global placeholder limit reached".to_string());
            }
            if total >= MAX_GLOBAL_KEYS {
                return Err("global placeholder limit reached".to_string());
            }
        }
        map.insert(k, sanitize_value(value).into_owned());
        Ok(())
    }

    pub fn set_player_batch(
        &mut self,
        sender: &str,
        uuid_hex: &str,
        player_name: &str,
        namespace: &str,
        pairs: Vec<(&str, &str)>,
    ) -> Result<usize, String> {
        let sender = sender.trim().to_ascii_lowercase();
        let ns = namespace.trim().to_ascii_lowercase();
        let uid = to_lower_cow(uuid_hex.trim());
        if !is_valid_uuid_hex(&uid) {
            return Err("invalid player uuid".to_string());
        }
        let Some(info) = self.expansions.get(&ns) else {
            return Err(format!("namespace '{ns}' is not registered"));
        };
        if info.provider != sender {
            return Err(format!("sender '{sender}' does not own namespace '{ns}'"));
        }
        let uid_owned = uid.into_owned();
        if !self.players.contains_key(&uid_owned) && self.players.len() >= MAX_PLAYERS {
            return Err("player registry limit reached".to_string());
        }
        if let Some(clean_name) = sanitize_player_name(player_name) {
            let pname = clean_name.to_ascii_lowercase();
            let protected = self
                .online_names
                .get(&pname)
                .is_some_and(|online_uid| online_uid != &uid_owned)
                || self
                    .name_to_uuid
                    .get(&pname)
                    .is_some_and(|existing| existing != &uid_owned && self.online_players.contains(existing));
            if !protected
                && (self.name_to_uuid.contains_key(&pname)
                    || self.name_to_uuid.len() < MAX_PLAYERS)
            {
                self.name_to_uuid.insert(pname, uid_owned.clone());
            }
        }
        let ns_map = self.players.entry(uid_owned).or_default();
        let other_total = ns_map
            .iter()
            .filter(|(existing_ns, _)| existing_ns.as_str() != ns.as_str())
            .map(|(_, m)| m.len())
            .sum::<usize>();
        let map = ns_map.entry(ns).or_default();
        let mut dropped = 0usize;
        for (raw_k, raw_v) in pairs {
            let k = to_lower_cow(raw_k.trim());
            if !is_valid_ident(&k) {
                dropped += 1;
                continue;
            }
            if !map.contains_key(k.as_ref())
                && (map.len() >= MAX_PLAYER_KEYS_PER_NS
                    || other_total + map.len() >= MAX_PLAYER_KEYS_TOTAL)
            {
                dropped += 1;
                continue;
            }
            map.insert(k.into_owned(), sanitize_value(raw_v).into_owned());
        }
        Ok(dropped)
    }

    pub fn clear_player_all(&mut self, uuid_hex: &str) {
        let uid = to_lower_cow(uuid_hex.trim()).into_owned();
        self.players.remove(&uid);
        self.online_players.remove(&uid);
        self.online_names.retain(|_, v| v != &uid);
        self.name_to_uuid.retain(|_, v| v != &uid);
    }

    pub fn clear_player_by_sender(
        &mut self,
        sender: &str,
        uuid_hex: &str,
    ) -> Result<usize, String> {
        let sender = sender.trim().to_ascii_lowercase();
        let uid = to_lower_cow(uuid_hex.trim());
        if !is_valid_uuid_hex(&uid) {
            return Err("invalid player uuid".to_string());
        }
        let owned_ns: Vec<String> = self
            .expansions
            .iter()
            .filter(|(ns, info)| {
                info.provider == sender && !RESERVED_NAMESPACES.contains(&ns.as_str())
            })
            .map(|(ns, _)| ns.clone())
            .collect();
        if owned_ns.is_empty() {
            return Err(format!("sender '{sender}' owns no namespaces"));
        }
        let mut removed = 0usize;
        let mut became_empty = false;
        if let Some(ns_map) = self.players.get_mut(uid.as_ref()) {
            for ns in owned_ns {
                if ns_map.remove(&ns).is_some() {
                    removed += 1;
                }
            }
            became_empty = ns_map.is_empty();
        }
        if became_empty && !self.online_players.contains(uid.as_ref()) {
            self.players.remove(uid.as_ref());
            self.name_to_uuid.retain(|_, v| v != uid.as_ref());
        }
        Ok(removed)
    }

    pub fn uuid_for_name(&self, name: &str) -> Option<&str> {
        let clean = sanitize_player_name(name)?;
        let low = to_lower_cow(&clean);
        self.name_to_uuid.get(low.as_ref()).map(String::as_str)
    }

    fn get_normalized(&self, uid_norm: Option<&str>, tok_norm: &str) -> Option<&str> {
        // Check reserved built-in namespaces first and never fall through to external ones.
        for reserved in RESERVED_NAMESPACES {
            if let Some(rest) = tok_norm.strip_prefix(reserved)
                && let Some(key) = rest.strip_prefix('_')
            {
                if reserved == "player" {
                    let uid = uid_norm?;
                    return self
                        .players
                        .get(uid)
                        .and_then(|ns_map| ns_map.get("player"))
                        .and_then(|m| m.get(key))
                        .map(String::as_str);
                }
                return self
                    .global
                    .get(reserved)
                    .and_then(|m| m.get(key))
                    .map(String::as_str);
            }
        }
        // Check registered external namespaces from shortest prefix to longest.
        let mut pos = 0;
        while let Some(rel) = tok_norm[pos..].find('_') {
            let split = pos + rel;
            let ns = &tok_norm[..split];
            let key = &tok_norm[split + 1..];
            if !ns.is_empty() && !key.is_empty() && self.expansions.contains_key(ns) {
                if let Some(uid) = uid_norm
                    && let Some(val) = self
                        .players
                        .get(uid)
                        .and_then(|ns_map| ns_map.get(ns))
                        .and_then(|m| m.get(key))
                {
                    return Some(val.as_str());
                }
                if let Some(val) = self.global.get(ns).and_then(|m| m.get(key)) {
                    return Some(val.as_str());
                }
                return None;
            }
            pos = split + 1;
        }
        None
    }

    pub fn get(&self, uuid_hex: Option<&str>, key: &str) -> Option<&str> {
        let uid_cow = uuid_hex.map(|u| to_lower_cow(u.trim()));
        let key_cow = to_lower_cow(key.trim());
        self.get_normalized(uid_cow.as_deref(), key_cow.as_ref())
    }

    pub fn parse(&self, uuid_hex: Option<&str>, template: &str) -> Result<String, &'static str> {
        let uid_cow = uuid_hex.map(|u| to_lower_cow(u.trim()));
        let uid_ref = uid_cow.as_deref();
        parse_template_bounded(template, MAX_PARSED_OUTPUT_LEN, |tok| {
            self.get_normalized(uid_ref, tok)
        })
    }

    pub fn list_expansions(&self) -> Vec<(String, ExpansionInfo)> {
        let mut out: Vec<(String, ExpansionInfo)> = self
            .expansions
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn get_expansion(&self, namespace: &str) -> Option<&ExpansionInfo> {
        let ns = to_lower_cow(namespace.trim());
        self.expansions.get(ns.as_ref())
    }

    pub fn namespace_names(&self) -> Vec<String> {
        let mut out: Vec<String> = self.expansions.keys().cloned().collect();
        out.sort();
        out
    }

    pub fn encode_list(&self) -> String {
        let mut lines = Vec::new();
        for (ns, info) in self.list_expansions() {
            lines.push(format!(
                "{}\t{}\t{}\t{}",
                sanitize_value(&ns),
                sanitize_value(&info.provider),
                sanitize_value(&info.keys.join(",")),
                sanitize_value(&info.description)
            ));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UID_A: &str = "0123456789abcdef0123456789abcdef";
    const UID_B: &str = "fedcba9876543210fedcba9876543210";

    #[test]
    fn namespace_isolation_and_allowlist() {
        let mut reg = VarRegistry::new();
        reg.register_builtin("server", &["tps"], "server");
        reg.register_builtin("player", &["is_op", "name"], "player");
        reg.replace_config_globals(vec![("server_name".to_string(), "Demo".to_string())]);
        reg.set_builtin_player(
            UID_A,
            "Alice",
            &[
                ("is_op", "true".to_string()),
                ("name", "Alice".to_string()),
            ],
        );

        assert!(reg.register_external("evil", "player_is", vec!["op".into()], "spoof").is_err());
        assert!(reg.register_external("evil", "nx_server", vec!["name".into()], "spoof").is_err());
        assert!(reg.register_external("evil", "nxessentials", vec!["balance".into()], "spoof").is_err());
        assert!(reg.register_external("evil", "nxessentials_claim", vec!["blocks".into()], "spoof").is_err());

        assert_eq!(reg.register_external("nxessentials", "nxessentials", vec!["claim_blocks".into()], "ess").unwrap(), 0);
        reg.set_player_batch("nxessentials", UID_A, "Alice", "nxessentials", vec![("claim_blocks", "500")]).unwrap();
        assert!(reg.register_external("other", "other_sub", vec!["x".into()], "other").is_ok());
        assert!(reg.register_external("other2", "other", vec!["sub_x".into()], "clash").is_err());

        assert_eq!(reg.get(Some(UID_A), "player_is_op"), Some("true"));
        assert_eq!(reg.get(Some(UID_A), "nxessentials_claim_blocks"), Some("500"));
        assert_eq!(reg.get(Some(UID_A), "nx_server_name"), Some("Demo"));

        // External plugin globals starting with "nx_" must survive config reload.
        reg.set_global("nxessentials", "nxessentials", "warps", "4").unwrap();
        reg.replace_config_globals(vec![("server_name".to_string(), "Demo2".to_string())]);
        assert_eq!(reg.get(None, "nxessentials_warps"), Some("4"));
        assert_eq!(reg.get(None, "nx_server_name"), Some("Demo2"));
    }

    #[test]
    fn clear_player_ownership_and_name_protection() {
        let mut reg = VarRegistry::new();
        reg.register_builtin("player", &["name"], "player");
        reg.register_external("nxskills", "nxskills", vec!["level".into()], "sk").unwrap();
        reg.register_external("nxquests", "nxquests", vec!["done".into()], "qs").unwrap();
        reg.set_builtin_player(UID_A, "Alice", &[("name", "Alice".into())]);
        reg.set_player_batch("nxskills", UID_A, "Alice", "nxskills", vec![("level", "12")]).unwrap();
        reg.set_player_batch("nxquests", UID_A, "Alice", "nxquests", vec![("done", "3")]).unwrap();

        // Spoofing online player's name with a different UUID must not overwrite lookup.
        reg.set_player_batch("nxskills", UID_B, "Alice", "nxskills", vec![("level", "99")]).unwrap();
        assert_eq!(reg.uuid_for_name("Alice"), Some(UID_A));

        assert_eq!(reg.clear_player_by_sender("nxskills", UID_A).unwrap(), 1);
        assert_eq!(reg.get(Some(UID_A), "nxskills_level"), None);
        assert_eq!(reg.get(Some(UID_A), "nxquests_done"), Some("3"));
        assert_eq!(reg.get(Some(UID_A), "player_name"), Some("Alice"));
        assert!(reg.clear_player_by_sender("unknown", UID_A).is_err());
    }

    #[test]
    fn template_scanner_and_limits() {
        let mut reg = VarRegistry::new();
        reg.register_builtin("player", &["name"], "player");
        reg.set_builtin_player(UID_A, "Alex", &[("name", "Alex".into())]);

        assert_eq!(reg.parse(Some(UID_A), "%unknown%player_name%").unwrap(), "%unknownAlex");
        assert_eq!(reg.parse(Some(UID_A), "%unknown%").unwrap(), "%unknown%");
        assert_eq!(reg.parse(Some(UID_A), "100%% %player_name%!").unwrap(), "100% Alex!");
        assert!(reg.parse(Some(UID_A), &"a".repeat(MAX_TEMPLATE_LEN + 1)).is_err());

        let spam = "%player_name%".repeat(250);
        reg.set_builtin_player(UID_A, "Alex", &[("name", "X".repeat(250))]);
        assert!(reg.parse(Some(UID_A), &spam).is_err());

        assert!(matches!(sanitize_value("clean text"), Cow::Borrowed("clean text")));
        assert_eq!(sanitize_value("a\tb\nc\x1ed").as_ref(), "a b c d");
    }

    #[test]
    fn encode_list_sanitizes_provider_and_uuid_validation() {
        let mut reg = VarRegistry::new();
        reg.register_external("bad\tprov\n", "custom", vec!["k".into()], "desc\x1e!").unwrap();
        let encoded = reg.encode_list();
        assert!(!encoded.contains('\n'));
        assert!(!encoded.contains('\x1e'));
        assert_eq!(encoded.matches('\t').count(), 3);
        assert!(is_valid_uuid_hex(UID_A));
        assert!(!is_valid_uuid_hex("not-a-uuid"));
    }
}
