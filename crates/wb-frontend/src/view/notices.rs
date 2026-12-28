//! The notices in the bottom-right corner of the window, over the board.

use egui::{Align2, Area, Frame, Id, Order, Vec2};

use crate::config::NOTICE_MARGIN_PX;
use crate::notices::{Notice, NoticeKind};

/// Shows `notices` oldest on top, one framed line each, errors in the error colour. They take no
/// input, so the board under them still draws.
pub fn show<'a>(context: &egui::Context, notices: impl Iterator<Item = &'a Notice>) {
    let mut notices = notices.peekable();
    if notices.peek().is_none() {
        return;
    }
    Area::new(Id::new("notices"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::splat(-NOTICE_MARGIN_PX))
        .order(Order::Foreground)
        .interactable(false)
        .show(context, |ui| {
            for notice in notices {
                Frame::popup(ui.style()).show(ui, |ui| {
                    let color = match notice.kind {
                        NoticeKind::Info => ui.visuals().text_color(),
                        NoticeKind::Error => ui.visuals().error_fg_color,
                    };
                    ui.colored_label(color, &notice.text);
                });
            }
        });
}
