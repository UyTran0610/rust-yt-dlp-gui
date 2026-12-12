//! Đọc/ghi clipboard hệ thống và thao tác con trỏ trong ô nhập văn bản.

use egui::{Context, Id};

pub fn get_text() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut c| c.get_text().ok())
        .filter(|s| !s.is_empty())
}

/// Vùng đang bôi đen trong ô nhập (đơn vị byte).
pub fn selection(text: &str, id: &Id, ctx: &Context) -> Option<(usize, usize)> {
    let state = egui::widgets::text_edit::TextEditState::load(ctx, *id)?;
    let range = state.cursor.char_range()?;
    let chars = range.as_sorted_char_range();
    Some((
        char_to_byte(text, chars.start.0),
        char_to_byte(text, chars.end.0),
    ))
}

pub fn selected_text(text: &str, id: &Id, ctx: &Context) -> String {
    match selection(text, id, ctx) {
        Some((s, e)) if s < e => text[s..e].to_string(),
        _ => String::new(),
    }
}

/// Dán nội dung: thay vùng đang bôi đen, nếu không có thì chèn tại con trỏ.
pub fn paste(text: &mut String, id: &Id, ctx: &Context, content: &str) {
    let (start, end) = selection(text, id, ctx).unwrap_or((text.len(), text.len()));
    text.replace_range(start..end, content);
    set_cursor(text, id, ctx, start + content.len());
}

pub fn cut(text: &mut String, id: &Id, ctx: &Context) {
    if let Some((start, end)) = selection(text, id, ctx) {
        if start < end {
            text.replace_range(start..end, "");
            set_cursor(text, id, ctx, start);
        }
    }
}

pub fn select_all(text: &str, id: &Id, ctx: &Context) {
    let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, *id) else {
        return;
    };
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::select_all_str(text)));
    state.store(ctx, *id);
}

/// Đặt con trỏ (byte) và bỏ vùng bôi đen.
fn set_cursor(text: &str, id: &Id, ctx: &Context, byte_pos: usize) {
    let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, *id) else {
        return;
    };
    let char_index = byte_to_char(text, byte_pos);
    let cursor = egui::epaint::text::cursor::CCursor::new(egui::text::CharIndex(char_index));
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
    state.store(ctx, *id);
}

fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(i, _)| i)
        .unwrap_or(text.len())
}

fn byte_to_char(text: &str, byte_pos: usize) -> usize {
    text[..byte_pos.min(text.len())].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_byte_offsets_handle_vietnamese_multibyte() {
        // T(1) i(1) ế(3 byte) n g: chỉ số ký tự 3 bắt đầu ở byte 5.
        let text = "Tiếng Việt";
        assert_eq!(char_to_byte(text, 0), 0);
        assert_eq!(char_to_byte(text, 2), 2);
        assert_eq!(char_to_byte(text, 3), 5);
        assert_eq!(char_to_byte(text, 5), 7);
        assert_eq!(byte_to_char(text, 5), 3);
        assert_eq!(byte_to_char(text, 7), 5);
        // Vượt cuối chuỗi → kẹp về cuối.
        assert_eq!(char_to_byte(text, 999), text.len());
        assert_eq!(byte_to_char(text, 999), text.chars().count());
        // Chữ 2 byte ở đầu chuỗi.
        assert_eq!(char_to_byte("àb", 1), 2);
        assert_eq!(byte_to_char("àb", 2), 1);
    }
}
