//! The notices in the bottom-right corner of the window, over the board.

use egui::{Align2, Area, Button, Frame, Id, Label, Order, RichText, Vec2};

use crate::config::{NOTICE_MARGIN_PX, NOTICE_TEXT_WIDTH_PX};
use crate::notices::{Notice, NoticeKind, Topic};

/// Shows `notices` oldest on top, each framed with a close button, errors in the error colour;
/// text longer than [`NOTICE_TEXT_WIDTH_PX`] wraps. Returns the topic whose close button was clicked.
pub fn show<'a>(
    context: &egui::Context,
    notices: impl Iterator<Item = &'a Notice>,
) -> Option<Topic> {
    let mut notices = notices.peekable();
    notices.peek()?;
    Area::new(Id::new("notices"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::splat(-NOTICE_MARGIN_PX))
        .order(Order::Foreground)
        .show(context, |ui| {
            let mut dismissed = None;
            for notice in notices {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let color = match notice.kind {
                            NoticeKind::Info => ui.visuals().text_color(),
                            NoticeKind::Error => ui.visuals().error_fg_color,
                        };
                        ui.scope(|ui| {
                            ui.set_max_width(NOTICE_TEXT_WIDTH_PX);
                            ui.add(Label::new(RichText::new(&notice.text).color(color)).wrap());
                        });
                        if ui
                            .add(Button::new("🗙").frame(false))
                            .on_hover_text("Dismiss")
                            .clicked()
                        {
                            dismissed = Some(notice.topic);
                        }
                    });
                });
            }
            dismissed
        })
        .inner
}
