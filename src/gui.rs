use std::collections::HashMap;

use crate::vars::is_valid_uuid_hex;

pub const MAX_GUI_SESSIONS: usize = 1024;
pub const MAX_SCREEN_KEY_LEN: usize = 48;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiSession {
    pub plugin: String,
    pub screen: String,
    pub session_gen: u64,
    pub opened_at_ms: u64,
    pub last_click_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickDecision {
    Refresh,
    Reopen,
    Cooldown,
    Stale,
}

impl ClickDecision {
    pub fn as_reply(self) -> &'static str {
        match self {
            Self::Refresh => "ok\trefresh",
            Self::Reopen => "ok\treopen",
            Self::Cooldown => "cooldown",
            Self::Stale => "stale",
        }
    }
}

pub struct GuiSessionRegistry {
    next_gen: u64,
    sessions: HashMap<String, GuiSession>,
    bar_holds: HashMap<String, u64>,
}

fn sanitize_screen_key(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_SCREEN_KEY_LEN));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | ':' | '.') {
            out.push(ch.to_ascii_lowercase());
            if out.len() >= MAX_SCREEN_KEY_LEN {
                break;
            }
        }
    }
    if out.is_empty() {
        "generic".to_string()
    } else {
        out
    }
}

impl GuiSessionRegistry {
    pub fn new() -> Self {
        Self {
            next_gen: 1,
            sessions: HashMap::new(),
            bar_holds: HashMap::new(),
        }
    }

    pub fn open(&mut self, plugin: &str, uid: &str, screen: &str, now_ms: u64) -> Result<u64, &'static str> {
        if !is_valid_uuid_hex(uid) {
            return Err("invalid player uuid");
        }
        let plugin_low = plugin.trim().to_ascii_lowercase();
        if plugin_low.is_empty() || plugin_low.len() > 32 {
            return Err("invalid plugin sender");
        }
        let uid_low = uid.to_ascii_lowercase();
        if !self.sessions.contains_key(&uid_low) && self.sessions.len() >= MAX_GUI_SESSIONS {
            return Err("gui session cap reached");
        }
        let session_gen = self.next_gen;
        self.next_gen = self.next_gen.wrapping_add(1).max(1);
        self.sessions.insert(
            uid_low,
            GuiSession {
                plugin: plugin_low,
                screen: sanitize_screen_key(screen),
                session_gen,
                opened_at_ms: now_ms,
                last_click_ms: 0,
            },
        );
        Ok(session_gen)
    }

    pub fn click(
        &mut self,
        plugin: &str,
        uid: &str,
        session_gen: u64,
        now_ms: u64,
        preserve_cursor: bool,
        click_cooldown_ms: u64,
    ) -> ClickDecision {
        if !is_valid_uuid_hex(uid) {
            return ClickDecision::Stale;
        }
        let plugin_low = plugin.trim().to_ascii_lowercase();
        let uid_low = uid.to_ascii_lowercase();
        let Some(sess) = self.sessions.get_mut(&uid_low) else {
            return ClickDecision::Stale;
        };
        if sess.plugin != plugin_low || sess.session_gen != session_gen {
            return ClickDecision::Stale;
        }
        if click_cooldown_ms > 0
            && sess.last_click_ms > 0
            && now_ms.saturating_sub(sess.last_click_ms) < click_cooldown_ms
        {
            return ClickDecision::Cooldown;
        }
        sess.last_click_ms = now_ms;
        if preserve_cursor {
            ClickDecision::Refresh
        } else {
            ClickDecision::Reopen
        }
    }

    pub fn close(
        &mut self,
        plugin: &str,
        uid: &str,
        session_gen: u64,
        force: bool,
        now_ms: u64,
        open_guard_ticks: u64,
    ) -> bool {
        if !is_valid_uuid_hex(uid) {
            return false;
        }
        let plugin_low = plugin.trim().to_ascii_lowercase();
        let uid_low = uid.to_ascii_lowercase();
        let should_remove = match self.sessions.get(&uid_low) {
            Some(sess) if sess.plugin == plugin_low && sess.session_gen == session_gen => {
                if force {
                    true
                } else {
                    let guard_ms = open_guard_ticks.saturating_mul(50);
                    now_ms.saturating_sub(sess.opened_at_ms) >= guard_ms
                }
            }
            _ => false,
        };
        if should_remove {
            self.sessions.remove(&uid_low);
            true
        } else {
            false
        }
    }

    pub fn clear_player(&mut self, uid: &str) -> bool {
        if !is_valid_uuid_hex(uid) {
            return false;
        }
        let low = uid.to_ascii_lowercase();
        let a = self.sessions.remove(&low).is_some();
        let b = self.bar_holds.remove(&low).is_some();
        a || b
    }

    pub fn hold_actionbar(&mut self, uid: &str, duration_ms: u64, now_ms: u64) -> Result<u64, &'static str> {
        if !is_valid_uuid_hex(uid) {
            return Err("invalid player uuid");
        }
        let low = uid.to_ascii_lowercase();
        if !self.bar_holds.contains_key(&low) && self.bar_holds.len() >= MAX_GUI_SESSIONS {
            self.bar_holds.retain(|_, until| *until > now_ms);
            if self.bar_holds.len() >= MAX_GUI_SESSIONS {
                return Err("actionbar hold cap reached");
            }
        }
        let dur = duration_ms.clamp(100, 15_000);
        let until = now_ms.saturating_add(dur);
        self.bar_holds.insert(low, until);
        Ok(until)
    }

    pub fn release_actionbar(&mut self, uid: &str) -> bool {
        if !is_valid_uuid_hex(uid) {
            return false;
        }
        self.bar_holds.remove(&uid.to_ascii_lowercase()).is_some()
    }

    pub fn actionbar_remaining_ms(&mut self, uid: &str, now_ms: u64) -> u64 {
        if !is_valid_uuid_hex(uid) {
            return 0;
        }
        let low = uid.to_ascii_lowercase();
        match self.bar_holds.get(&low).copied() {
            Some(until) if until > now_ms => until - now_ms,
            Some(_) => {
                self.bar_holds.remove(&low);
                0
            }
            None => 0,
        }
    }

    pub fn status(&self, uid: &str) -> Option<&GuiSession> {
        if !is_valid_uuid_hex(uid) {
            return None;
        }
        self.sessions.get(&uid.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn open_click_and_cooldown() {
        let mut reg = GuiSessionRegistry::new();
        let session_gen = reg.open("nxshop", UID, "Generic9x6", 1000).unwrap();
        assert_eq!(reg.click("nxshop", UID, session_gen, 1020, true, 80), ClickDecision::Refresh);
        assert_eq!(reg.click("nxshop", UID, session_gen, 1050, true, 80), ClickDecision::Cooldown);
        assert_eq!(reg.click("nxshop", UID, session_gen, 1110, true, 80), ClickDecision::Refresh);
        assert_eq!(reg.click("nxshop", UID, session_gen, 1200, false, 80), ClickDecision::Reopen);
    }

    #[test]
    fn ownership_and_generation_guard() {
        let mut reg = GuiSessionRegistry::new();
        let g1 = reg.open("nxshop", UID, "Generic9x6", 1000).unwrap();
        let g2 = reg.open("nxskills", UID, "Generic9x6", 1010).unwrap();
        assert_ne!(g1, g2);
        assert_eq!(reg.click("nxshop", UID, g1, 1200, true, 0), ClickDecision::Stale);
        assert_eq!(reg.click("nxskills", UID, g1, 1200, true, 0), ClickDecision::Stale);
        assert!(!reg.close("nxshop", UID, g1, true, 1200, 3));
        assert!(reg.status(UID).is_some_and(|s| s.plugin == "nxskills" && s.session_gen == g2));
    }

    #[test]
    fn open_guard_and_force_close() {
        let mut reg = GuiSessionRegistry::new();
        let session_gen = reg.open("nxshop", UID, "Generic9x6", 2000).unwrap();
        assert!(!reg.close("nxshop", UID, session_gen, false, 2080, 3));
        assert!(reg.status(UID).is_some());
        assert!(reg.close("nxshop", UID, session_gen, false, 2150, 3));
        assert!(reg.status(UID).is_none());

        let g2 = reg.open("nxquests", UID, "Generic9x6", 3000).unwrap();
        assert!(reg.close("nxquests", UID, g2, true, 3001, 3));
        assert!(reg.status(UID).is_none());

        let _ = reg.open("nxtab", UID, "Generic9x6", 4000).unwrap();
        assert!(reg.clear_player(UID));
        assert!(reg.status(UID).is_none());
    }

    #[test]
    fn actionbar_hold_check_and_shorten() {
        let mut reg = GuiSessionRegistry::new();
        assert_eq!(reg.actionbar_remaining_ms(UID, 1000), 0);
        reg.hold_actionbar(UID, 5000, 1000).unwrap();
        assert_eq!(reg.actionbar_remaining_ms(UID, 2000), 4000);
        // Shorten on cancel/complete message
        reg.hold_actionbar(UID, 2000, 2000).unwrap();
        assert_eq!(reg.actionbar_remaining_ms(UID, 2500), 1500);
        // Auto-expire
        assert_eq!(reg.actionbar_remaining_ms(UID, 4500), 0);
        // Release & clear
        reg.hold_actionbar(UID, 3000, 5000).unwrap();
        assert!(reg.release_actionbar(UID));
        assert_eq!(reg.actionbar_remaining_ms(UID, 5100), 0);
    }
}
