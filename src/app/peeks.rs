//! Peek/HUD types (Stage 2 extraction from app.rs).

pub(super) enum Peek {
    Notification {
        app: String,
        title: String,
        body: String,
        app_id: String,
    },
    Volume {
        level: f32,
        muted: bool,
    },
    Brightness {
        level: f32,
    },
    Text {
        icon: crate::icons::Icon,
        text: String,
    },
    Battery {
        percent: Option<u8>,
        charging: bool,
        low: bool,
    },
    Water,
    /// Timer/pomodoro finished. Own variant (not Text) so a
    /// disabled Timer page can gate it (27 Dec).
    Timer {
        text: String,
    },
}

impl Peek {
    pub(super) fn is_hud(&self) -> bool {
        matches!(
            self,
            Peek::Volume { .. } | Peek::Brightness { .. } | Peek::Text { .. } | Peek::Timer { .. }
        )
    }
}
