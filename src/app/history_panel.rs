use super::*;

impl App {
    // ------------------------------------------------------------------
    // Panel "Đã tải"
    // ------------------------------------------------------------------

    pub(super) fn history_panel(&mut self, ui: &mut egui::Ui) {
        let pal = self.palette();
        panel_header(ui, |ui| {
            ui.label(RichText::new("Đã tải").size(16.0).bold_font().color(pal.fg));
            ui.label(
                RichText::new(format!("{} file", self.history.items.len()))
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if close_button(ui, 26.0, &pal)
                    .on_hover_text("Ẩn panel (bấm \"Đã tải\" để mở lại)")
                    .clicked()
                {
                    self.set_history_hidden(true);
                }
            });
        });

        if self.history.items.is_empty() {
            ui.separator();
            ui.add(
                egui::Label::new(
                    RichText::new("File tải xong sẽ nằm ở đây.")
                        .size(SIZE_SECONDARY)
                        .color(pal.muted),
                )
                .wrap(),
            );
            return;
        }

        ui.add(
            egui::TextEdit::singleline(&mut self.history_search)
                .desired_width(f32::INFINITY)
                .hint_text(RichText::new("Tìm theo tên…").color(pal.placeholder)),
        );
        ui.horizontal(|ui| {
            if ui.add(pill_button("Mở thư mục lưu")).clicked() {
                paths::open_dir(&self.output_dir);
            }
            if ui.add(pill_button("Xoá lịch sử…"))
                .on_hover_text("Làm trống danh sách này, file trên máy vẫn giữ nguyên")
                .clicked()
            {
                self.history_confirm = true;
            }
        });
        ui.separator();

        // Lọc lại chỉ khi ô tìm hoặc history thay đổi, không lowercase toàn bộ 2000 mục mỗi frame.
        let indices: Vec<usize> = match &self.history_filter_cache {
            Some((query, generation, indices))
                if *query == self.history_search && *generation == self.history_generation =>
            {
                indices.clone()
            }
            _ => {
                let indices: Vec<usize> = self
                    .history
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.matches(&self.history_search))
                    .map(|(idx, _)| idx)
                    .collect();
                self.history_filter_cache = Some((
                    self.history_search.clone(),
                    self.history_generation,
                    indices.clone(),
                ));
                indices
            }
        };
        if indices.is_empty() {
            ui.label(
                RichText::new("Không tìm thấy file nào")
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );
            return;
        }

        let now = history::now_secs();
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("history_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, HISTORY_ROW_HEIGHT, indices.len(), |ui, rows| {
                for &idx in &indices[rows] {
                    let item = &self.history.items[idx];
                    ui.push_id(("downloaded", &item.path), |ui| {
                        self.history_row(ui, item, now, &pal, &mut action);
                    });
                }
            });

        match action {
            Some(HistoryAction::Open(path)) => {
                if let Err(e) = history::open_file(&path) {
                    self.notice.set(format!("Không mở được file: {e}"), true);
                }
            }
            Some(HistoryAction::Reveal(path)) => paths::reveal_in_file_manager(&path),
            Some(HistoryAction::SaveAs(path, name)) => self.save_copy(path, &name),
            Some(HistoryAction::Redownload(url)) => {
                // Chỉ thay thẻ cũ khi đợt lấy mới chắc chắn chạy được.
                // Xoá mọi thẻ cùng URL, không chỉ thẻ đã saved: thẻ đã
                // "Tải bản khác" (saved=false) sót lại làm fetch_urls từ chối.
                if self.can_fetch() {
                    self.remove_cards_with_url(&url);
                    self.fetch_urls(vec![url]);
                } else {
                    self.notice.set(
                        "Đang lấy thông tin. Đợi đợt này xong rồi thử lại",
                        false,
                    );
                }
            }
            Some(HistoryAction::Remove(path)) => {
                let thumb = self
                    .history
                    .items
                    .iter()
                    .find(|i| i.path == path)
                    .map(|i| i.thumbnail.clone());
                self.update_history(|history| history.remove(&path));
                if let Some(thumb) = thumb {
                    self.drop_thumbnail(&thumb);
                }
            }
            None => {}
        }
    }

    /// Một mục trong panel "Đã tải", cao đúng `HISTORY_ROW_HEIGHT`.
    fn history_row(
        &self,
        ui: &mut egui::Ui,
        item: &DownloadedItem,
        now: u64,
        pal: &Palette,
        action: &mut Option<HistoryAction>,
    ) {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), HISTORY_ROW_HEIGHT),
            egui::Sense::hover(),
        );
        ui.painter().rect(
            rect,
            10.0,
            pal.bg,
            Stroke::new(1.0, pal.border),
            egui::StrokeKind::Inside,
        );
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(10.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut row;
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        let exists = self.history_file_exists(&item.path);

        ui.horizontal(|ui| {
            let bytes = self
                .thumbs
                .lock()
                .ok()
                .and_then(|mut t| t.get_touch(&item.thumbnail));
            match bytes {
                Some(bytes) => {
                    let uri = thumb_uri(&item.thumbnail);
                    ui.add(
                        egui::Image::from_bytes(uri, bytes)
                            .fit_to_exact_size(HISTORY_THUMB_SIZE)
                            .corner_radius(6.0),
                    );
                }
                None => {
                    self.ensure_thumbnail(&item.thumbnail);
                    let (thumb, _) =
                        ui.allocate_exact_size(HISTORY_THUMB_SIZE, egui::Sense::hover());
                    ui.painter().rect_filled(thumb, 6.0, pal.accent_soft);
                    ui.painter().text(
                        thumb.center(),
                        egui::Align2::CENTER_CENTER,
                        if item.audio { "♪" } else { "▶" },
                        egui::FontId::proportional(18.0),
                        pal.accent,
                    );
                }
            }
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&item.title)
                            .size(13.0)
                            .bold_font()
                            .color(pal.fg),
                    )
                    .truncate(),
                )
                .on_hover_text(item.path.display().to_string());
                let (meta, color) = if exists {
                    let mut parts = vec![item.format_label()];
                    if item.size_bytes > 0 {
                        parts.push(format_bytes_short(item.size_bytes as f64));
                    }
                    parts.push(history::age_label(now, item.finished_at));
                    parts.retain(|p| !p.is_empty());
                    (parts.join(" · "), pal.muted)
                } else {
                    ("Không còn thấy file".to_string(), pal.error)
                };
                ui.add(
                    egui::Label::new(RichText::new(meta).size(12.0).color(color)).truncate(),
                );
            });
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if exists {
                if ui.add(pill_button("Mở")).clicked() {
                    *action = Some(HistoryAction::Open(item.path.clone()));
                }
                if ui.add(pill_button("Thư mục")).clicked() {
                    *action = Some(HistoryAction::Reveal(item.path.clone()));
                }
            } else if ui.add(pill_button("Tải lại")).clicked() {
                *action = Some(HistoryAction::Redownload(item.url.clone()));
            }
            let more = pill_button("Thêm…");
            egui::containers::menu::MenuButton::from_button(more).ui(ui, |ui| {
                if exists {
                    if ui.button("Lưu thành…").clicked() {
                        *action = Some(HistoryAction::SaveAs(item.path.clone(), item.file_name()));
                        ui.close();
                    }
                    if ui.button("Tải lại").clicked() {
                        *action = Some(HistoryAction::Redownload(item.url.clone()));
                        ui.close();
                    }
                }
                if ui.button("Chép link").clicked() {
                    ui.ctx().copy_text(item.url.clone());
                    ui.close();
                }
                if ui
                    .button("Bỏ khỏi danh sách")
                    .on_hover_text("File trên máy vẫn được giữ")
                    .clicked()
                {
                    *action = Some(HistoryAction::Remove(item.path.clone()));
                    ui.close();
                }
            });
        });
    }

}
