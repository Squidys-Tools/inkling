use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;

pub fn proof_hotkey() -> HotKey {
    HotKey::new(
        Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
        Code::F13,
    )
}

pub fn prove_registration() -> global_hotkey::Result<()> {
    let manager = GlobalHotKeyManager::new()?;
    let hotkey = proof_hotkey();
    manager.register(hotkey)?;
    manager.unregister(hotkey)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_proof_hotkey_is_a_specific_high_modifier_chord() {
        let hotkey = proof_hotkey();
        assert_eq!(hotkey.key, Code::F13);
        assert!(hotkey.mods.contains(Modifiers::CONTROL));
        assert!(hotkey.mods.contains(Modifiers::ALT));
        assert!(hotkey.mods.contains(Modifiers::SHIFT));
        assert!(!hotkey.repeat);
    }
}
