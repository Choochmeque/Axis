use specta::Type;

/// Menu action triggered
#[derive(Clone, serde::Serialize, Type)]
#[cfg_attr(feature = "app", derive(tauri_specta::Event))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(feature = "app"), allow(dead_code))] // only the app exports it (collect_events!)
pub struct MenuActionEvent {
    pub action_id: String,
}
