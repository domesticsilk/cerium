#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    TogglePlay,
    SeekBack,
    SeekForward,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleFullscreen,
    Quit,
}

pub fn action_for_key(key: egui::Key, modifiers: &egui::Modifiers) -> Option<Action> {
    if modifiers.ctrl || modifiers.alt || modifiers.shift || modifiers.command {
        return None;
    }
    match key {
        egui::Key::Space => Some(Action::TogglePlay),
        egui::Key::ArrowLeft => Some(Action::SeekBack),
        egui::Key::ArrowRight => Some(Action::SeekForward),
        egui::Key::ArrowUp => Some(Action::VolumeUp),
        egui::Key::ArrowDown => Some(Action::VolumeDown),
        egui::Key::M => Some(Action::ToggleMute),
        egui::Key::F => Some(Action::ToggleFullscreen),
        egui::Key::Q | egui::Key::Escape => Some(Action::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_for_key_maps_main_shortcuts() {
        assert_eq!(
            action_for_key(egui::Key::Space, &egui::Modifiers::NONE),
            Some(Action::TogglePlay)
        );
        assert_eq!(
            action_for_key(egui::Key::F, &egui::Modifiers::NONE),
            Some(Action::ToggleFullscreen)
        );
    }

    #[test]
    fn action_for_key_ignores_modifiers() {
        assert_eq!(action_for_key(egui::Key::Q, &egui::Modifiers::CTRL), None);
    }
}
