use super::*;

impl App {
    /// Danh sách thẻ video (nằm trong cột nội dung đã căn giữa).
    pub(super) fn card_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &Palette,
        cards: &[Arc<Card>],
        jobs: &HashMap<String, JobView>,
    ) {
        let lang = self.settings.language;
        let s = lang.strings();
        // Đếm bằng bản chụp job sẵn có (không khoá mỗi thẻ mỗi khung hình).
        let waiting_urls: HashSet<&str> =
            self.waiting_ffmpeg.keys().map(|u| u.as_str()).collect();
        let ready_count = cards
            .iter()
            .filter(|c| {
                c.state == CardState::Ready
                    && c.chosen
                    && !waiting_urls.contains(c.url.as_str())
                    && status_needs_download(
                        c.job.as_ref().and_then(|id| jobs.get(id)).map(|j| j.status),
                    )
            })
            .count();
        // Nút tải ghim ở đáy cột để danh sách dài vẫn luôn thấy hành động chính.
        if cards.len() > 1 && ready_count > 0 {
            egui::Panel::bottom("download_chosen")
                .exact_size(46.0)
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 4)))
                .show(ui, |ui| {
                    let button = primary_button(
                        &batch_download_label(
                            self.mode,
                            self.settings.audio_format,
                            ready_count,
                            lang,
                        ),
                        pal,
                    );
                    // Độ rộng vô hạn trong min_size làm vỡ bố cục — dùng add_sized.
                    if ui.add_sized([ui.available_width(), 38.0], button).clicked() {
                        self.download_all();
                    }
                });
        }

        // Thanh công cụ ghim phía trên danh sách: playlist dài vẫn bấm được ngay.
        if cards.len() > 1 {
            self.list_toolbar(ui, pal, cards);
        }

        // Vùng cuộn lấn sang phải một rãnh cho thanh cuộn, thẻ giữ đúng bề
        // rộng cột nên không dính vào thanh cuộn.
        let column_width = ui.available_width();
        let mut area = ui.available_rect_before_wrap();
        area.max.x += SCROLL_GUTTER;
        let mut list_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("card_list_area")
                .max_rect(area)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        list_ui.spacing_mut().scroll.bar_inner_margin = SCROLL_GAP;
        list_ui.spacing_mut().scroll.bar_outer_margin = 0.0;

        // id_salt riêng: mặc định mọi ScrollArea dùng chung id, sibling
        // cùng cột (ô nhập link) sẽ cuộn theo nhau.
        egui::ScrollArea::vertical()
            .id_salt("card_list_scroll")
            .auto_shrink([false, false])
            .show(&mut list_ui, |ui| {
                ui.set_max_width(column_width);
                if cards.is_empty() {
                    self.empty_state(ui, pal);
                    return;
                }

                let show_checkbox = cards.len() > 1;
                let mut actions = CardActions::default();

                // Dọn chiều cao của thẻ đã biến mất qua đường khác (ví dụ
                // thẻ playlist bị thay bằng các thẻ con trong task nền).
                if self.card_heights.len() > cards.len() {
                    let alive: HashSet<u64> = cards.iter().map(|c| c.uid).collect();
                    self.card_heights.retain(|uid, _| alive.contains(uid));
                }

                for card in cards.iter() {
                    // Thẻ ngoài vùng nhìn (+mép đệm) chỉ giữ chỗ bằng chiều
                    // cao đã đo lần trước: danh sách 500 thẻ không tốn công
                    // dựng toàn bộ mỗi khung hình.
                    // `est` là tổng độ dời con trỏ của một thẻ đã vẽ (kể cả
                    // khoảng đệm giữa các widget), không phải chiều cao khung.
                    let est = self.card_heights.get(&card.uid).copied().unwrap_or(150.0);
                    let top = ui.cursor().min.y;
                    let block = Rect::from_min_size(
                        pos2(ui.cursor().min.x, top),
                        Vec2::new(ui.available_width(), est),
                    );
                    if !block.intersects(ui.clip_rect().expand(600.0)) {
                        // Trừ một khoảng đệm: allocate tự cộng thêm vào sau widget.
                        ui.allocate_exact_size(
                            Vec2::new(
                                ui.available_width(),
                                (est - ui.spacing().item_spacing.y).max(1.0),
                            ),
                            egui::Sense::hover(),
                        );
                        continue;
                    }
                    // Thẻ mới mờ dần hiện ra và trượt nhẹ lên vị trí. Khoảng trống
                    // phía trên + phía dưới luôn bằng nhau nên các thẻ khác đứng yên.
                    let t = appear_progress(ui, egui::Id::unique(("card_appear", card.uid)), 0.3);
                    let rise = ((1.0 - t) * CARD_RISE).round();
                    // Mỗi thẻ phải nằm trong một phạm vi id riêng. `ui.scope` không
                    // tự sinh id khác nhau cho mỗi lần gọi trong vòng lặp, nên nếu
                    // không đặt id riêng thì menu chất lượng, nút Tải, nút xoá của
                    // các thẻ sẽ trùng id — egui chỉ giữ vị trí của thẻ cuối cùng
                    // và bấm vào thẻ khác sẽ không ăn.
                    ui.push_id(("card", card.uid), |ui| {
                        ui.multiply_opacity(t);
                        ui.add_space(rise);
                        self.render_card(ui, card, show_checkbox, pal, jobs, &mut actions);
                    });
                    ui.add_space(CARD_RISE - rise);
                    // Phải dùng min.y: max.y của con trỏ TopDown là vô cực.
                    let measured = (ui.cursor().min.y - top).max(1.0);
                    debug_assert!(measured.is_finite());
                    self.card_heights.insert(card.uid, measured);
                }

                ui.add_space(8.0);

                // Áp dụng hành động sau khi vẽ xong (tránh khoá lồng nhau).
                if let Some((uid, format_id)) = actions.select {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.uid == uid) {
                            Arc::make_mut(card).selected = Some(format_id);
                        }
                    }
                }
                if let Some(uid) = actions.remove {
                    self.remove_card(uid);
                }
                if let Some(url) = actions.retry_fetch {
                    // Chỉ bỏ thẻ lỗi khi đợt lấy mới chắc chắn chạy được:
                    // fetch_urls từ chối lúc đang lấy thì thẻ phải còn nguyên.
                    if self.can_fetch() {
                        self.remove_cards_with_url(&url);
                        self.fetch_urls(vec![url]);
                    } else {
                        self.notice.set(s.fetching_wait_retry, false);
                    }
                }
                if let Some(uid) = actions.toggle_chosen {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.uid == uid) {
                            let card = Arc::make_mut(card);
                            card.chosen = !card.chosen;
                        }
                    }
                }
                if let Some((uid, url, title, format_id)) = actions.start {
                    self.start_download_for_card(uid, &url, &title, format_id);
                }
                if let Some(url) = actions.reset {
                    let old = self.cards.lock().ok().and_then(|mut cs| {
                        let card = cs.iter_mut().find(|c| c.url == url)?;
                        let card = Arc::make_mut(card);
                        card.saved = false;
                        card.job.take()
                    });
                    if let Some(id) = old {
                        self.manager.forget(&id);
                    }
                }
                if let Some(url) = actions.unqueue {
                    self.waiting_ffmpeg.remove(&url);
                }
                if let Some(url) = actions.dismiss_playlist {
                    if let Ok(mut cs) = self.cards.lock() {
                        if let Some(card) = cs.iter_mut().find(|c| c.url == url) {
                            Arc::make_mut(card).offer_playlist = false;
                        }
                    }
                }
                if let Some(url) = actions.expand_playlist {
                    self.expand_playlist(&url);
                }
                if let Some(job_id) = actions.cancel {
                    self.manager.cancel_background(&job_id);
                }
                if let Some(path) = actions.reveal {
                    paths::reveal_in_file_manager(&path);
                }
                if let Some((src, name)) = actions.save_as {
                    self.save_copy(src, &name);
                }
            });
    }

    /// Thanh công cụ danh sách — chỉ hiện khi có nhiều hơn một video.
    fn list_toolbar(&mut self, ui: &mut egui::Ui, pal: &Palette, cards: &[Arc<Card>]) {
        let lang = self.settings.language;
        let s = lang.strings();
        let chosen_count = cards.iter().filter(|c| c.chosen).count();
        egui::Frame::new()
            .fill(pal.card_bg)
            .stroke(Stroke::new(1.0, pal.border))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Thanh được ghim nên phải gọn: cột hẹp tối đa hai hàng.
                ui.spacing_mut().button_padding.x = 10.0;
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(lang.selected_of(chosen_count, cards.len()))
                            .bold_font()
                            .size(SIZE_SECONDARY)
                            .color(pal.fg),
                    );
                    if ui.add(pill_button(s.select_all)).clicked() {
                        self.set_all_chosen(true);
                    }
                    if ui.add(pill_button(s.deselect)).clicked() {
                        self.set_all_chosen(false);
                    }
                    self.advanced_select_menu(ui, pal);
                    if cards.iter().any(|c| c.saved)
                        && ui.add(pill_button(s.clear_done)).clicked()
                    {
                        self.remove_saved_cards(None);
                    }
                    if ui.add(pill_button(s.clear_list)).clicked() {
                        self.clear_confirm = true;
                    }
                });
            });
    }

    /// Menu "Chọn nâng cao…": các cách chọn ít dùng.
    fn advanced_select_menu(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let lang = self.settings.language;
        let s = lang.strings();
        // Mặc định menu đóng khi bấm vào bên trong — sẽ không gõ được vào ô nhập.
        // Kiểu menu mặc định cũng bỏ viền; giữ kiểu chung để ô nhập và nút rõ ràng.
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .style(egui::style::StyleModifier::default());
        egui::containers::menu::MenuButton::from_button(pill_button(s.advanced_select))
            .config(config)
            .ui(ui, |ui| {
                ui.label(
                    RichText::new(s.only_by_number_hint)
                        .size(SIZE_SECONDARY)
                        .color(pal.muted),
                );
                ui.horizontal(|ui| {
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut self.range_input)
                            .desired_width(96.0)
                            .hint_text(example_hint("2-5", pal, lang)),
                    );
                    let entered =
                        field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let clicked = ui.add(secondary_button(s.select, pal)).clicked();
                    if (clicked || entered) && self.select_range() {
                        ui.close();
                    }
                });
            });
    }

    /// Màn hình trống: hướng dẫn 3 bước + các trang hỗ trợ.
    fn empty_state(&mut self, ui: &mut egui::Ui, pal: &Palette) {
        let s = self.settings.language.strings();
        let t = appear_progress(ui, egui::Id::unique("empty_state_appear"), 0.4);
        ui.multiply_opacity(t);
        ui.add_space(28.0 + (1.0 - t) * 10.0);
        ui.vertical_centered(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), egui::Sense::hover());
            ui.painter().circle_filled(icon_rect.center(), 32.0, pal.accent_soft);
            ui.painter().text(
                icon_rect.center(),
                egui::Align2::CENTER_CENTER,
                "↓",
                egui::FontId::new(30.0, bold_family()),
                pal.accent,
            );
            ui.add_space(8.0);
            let heading = if self.history.items.is_empty() {
                s.no_videos_yet
            } else {
                s.no_videos_waiting
            };
            ui.label(RichText::new(heading).size(17.0).bold_font().color(pal.fg));
            ui.add_space(12.0);

            let steps = [
                ("1", s.step1_paste),
                ("2", s.step2_format),
                ("3", s.step3_download),
            ];
            for (num, text) in steps {
                egui::Frame::new()
                    .fill(pal.card_bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width().min(520.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(num).bold_font().color(pal.accent));
                            ui.label(RichText::new(text).size(SIZE_SECONDARY + 0.5).color(pal.fg));
                        });
                    });
            }

            ui.add_space(14.0);
            ui.label(
                RichText::new(s.supported_sites)
                    .size(SIZE_SECONDARY)
                    .color(pal.muted),
            );

            if self.fetching.load(Ordering::Relaxed) {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    spinner(ui);
                    ui.label(
                        RichText::new(s.fetching_info)
                            .size(SIZE_SECONDARY)
                            .color(pal.accent),
                    );
                });
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_card(
        &mut self,
        ui: &mut egui::Ui,
        card: &Card,
        show_checkbox: bool,
        pal: &Palette,
        jobs: &HashMap<String, JobView>,
        actions: &mut CardActions,
    ) {
        let lang = self.settings.language;
        let s = lang.strings();
        let error_card = matches!(card.state, CardState::InfoError(_));
        let border = if error_card {
            pal.error_border
        } else {
            pal.border
        };

        egui::Frame::group(ui.style())
            .fill(if error_card { pal.error_soft } else { pal.card_bg })
            .stroke(Stroke::new(1.0, border))
            .corner_radius(12.0)
            .inner_margin(12.0)
            .shadow(egui::Shadow {
                offset: [0, 2],
                blur: 10,
                spread: 0,
                color: pal.shadow,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if show_checkbox {
                        let mut chosen = card.chosen;
                        if checkbox(ui, &mut chosen, "", pal).changed() {
                            actions.toggle_chosen = Some(card.uid);
                        }
                        ui.add_space(4.0);
                    }

                    let thumb_key = card.thumbnail.clone();
                    let bytes = self
                        .thumbs
                        .lock()
                        .ok()
                        .and_then(|mut t| t.get_touch(&thumb_key));
                    match bytes {
                        Some(bytes) => {
                            let uri = thumb_uri(&thumb_key);
                            let image = egui::Image::from_bytes(uri, bytes)
                                .fit_to_exact_size(THUMB_SIZE)
                                .corner_radius(6.0);
                            // Ảnh vừa tải về mờ dần hiện ra thay cho khung chờ.
                            let t = appear_progress(
                                ui,
                                egui::Id::unique(("thumb_appear", card.uid)),
                                0.3,
                            );
                            ui.scope(|ui| {
                                ui.multiply_opacity(t);
                                ui.add(image);
                            });
                        }
                        None => {
                            if card.state == CardState::Ready {
                                self.ensure_thumbnail(&thumb_key);
                            }
                            // Khung placeholder phải đúng kích thước thumbnail.
                            // Dùng `Frame` ở đây sẽ bị co giãn theo bề ngang còn
                            // trống của `ui.horizontal`, đẩy cột chữ bên phải về
                            // ~0 px và làm chữ vỡ từng ký tự.
                            let (rect, _) =
                                ui.allocate_exact_size(THUMB_SIZE, egui::Sense::hover());
                            // Khi đang lấy thông tin, khung chờ "thở" nhẹ (skeleton).
                            let fill = if card.state == CardState::Loading && motion_enabled(ui) {
                                let time = ui.input(|i| i.time);
                                let pulse = ((time * 2.5).sin() * 0.5 + 0.5) as f32;
                                // Cap nhịp pulse ở 10fps: repaint mỗi vsync suốt đợt fetch tốn CPU vô ích.
                                ui.ctx()
                                    .request_repaint_after(std::time::Duration::from_millis(100));
                                pal.bg.lerp_to_gamma(pal.border, pulse * 0.8)
                            } else {
                                pal.bg
                            };
                            ui.painter().rect_filled(rect, 6.0, fill);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                match (&card.state, self.mode) {
                                    (CardState::Loading, _) => "…",
                                    (CardState::InfoError(_), _) => "!",
                                    (_, FormatMode::Audio) => "♪",
                                    _ => "▶",
                                },
                                egui::FontId::proportional(22.0),
                                pal.muted,
                            );
                        }
                    }

                    ui.add_space(6.0);

                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        // Đổi trạng thái (đang lấy → sẵn sàng / lỗi) thì nội dung
                        // mờ dần hiện ra thay vì nhảy đột ngột.
                        let state_key = match card.state {
                            CardState::Loading => 0u8,
                            CardState::Ready => 1,
                            CardState::InfoError(_) => 2,
                        };
                        let t = appear_progress(
                            ui,
                            egui::Id::unique(("card_state", card.uid, state_key)),
                            0.25,
                        );
                        ui.multiply_opacity(t);

                        match &card.state {
                            CardState::Loading => {
                                let removed = card_header(ui, pal, lang, |ui| {
                                    ui.label(
                                        RichText::new(s.fetching_info)
                                            .color(pal.muted)
                                            .size(SIZE_SECONDARY),
                                    );
                                });
                                if removed {
                                    actions.remove = Some(card.uid);
                                }
                            }
                            CardState::InfoError(err) => {
                                let removed = card_header(ui, pal, lang, |ui| {
                                    ui.label(
                                        RichText::new(s.fetch_video_failed)
                                            .color(pal.error)
                                            .bold_font(),
                                    );
                                });
                                if removed {
                                    actions.remove = Some(card.uid);
                                }
                                ui.label(RichText::new(err).color(pal.error).size(SIZE_SECONDARY));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&card.url)
                                            .color(pal.muted)
                                            .size(SIZE_SECONDARY),
                                    )
                                    .truncate(),
                                );
                                ui.add_space(4.0);
                                if ui.add(pill_button(s.retry)).clicked() {
                                    actions.retry_fetch = Some(card.url.clone());
                                }
                            }
                            CardState::Ready => {
                                let title = if card.title.is_empty() {
                                    s.untitled
                                } else {
                                    card.title.as_str()
                                };
                                let removed = card_header(ui, pal, lang, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(title)
                                                .color(pal.fg)
                                                .bold_font()
                                                .size(14.0),
                                        )
                                        .truncate(),
                                    );
                                });
                                if removed {
                                    actions.remove = Some(card.uid);
                                }
                                let dur = info::format_duration(card.duration);
                                let meta = if card.uploader.is_empty() && dur.is_empty() {
                                    card.url.clone()
                                } else {
                                    format!(
                                        "{}{}",
                                        card.uploader,
                                        if dur.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · {dur}")
                                        }
                                    )
                                };
                                ui.label(
                                    RichText::new(meta).color(pal.muted).size(SIZE_SECONDARY),
                                );

                                if card.offer_playlist && card.job.is_none() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(
                                                s.playlist_single_note,
                                            )
                                            .color(pal.chip_selected_fg)
                                            .size(SIZE_SECONDARY),
                                        );
                                        let idle = !self.fetching.load(Ordering::Relaxed);
                                        if ui
                                            .add_enabled(idle, pill_button(s.fetch_whole_playlist))
                                            .clicked()
                                        {
                                            actions.expand_playlist = Some(card.url.clone());
                                        }
                                        if ui.add(pill_button(s.only_this_video)).clicked() {
                                            actions.dismiss_playlist = Some(card.url.clone());
                                        }
                                    });
                                }

                                ui.add_space(6.0);
                                // Checkbox chỉ hiện khi danh sách có nhiều video.
                                self.render_job_area(ui, card, show_checkbox, pal, jobs, actions);
                            }
                        }
                    });
                });
            });
    }

    fn render_job_area(
        &mut self,
        ui: &mut egui::Ui,
        card: &Card,
        in_list: bool,
        pal: &Palette,
        jobs: &HashMap<String, JobView>,
        actions: &mut CardActions,
    ) {
        let lang = self.settings.language;
        let s = lang.strings();
        if self.waiting_ffmpeg.contains_key(&card.url) {
            // Vẫn cho đổi chất lượng khi còn đang chờ, chưa có job.
            if card.job.is_none() {
                self.quality_menu(ui, card, pal, actions);
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(s.wait_ffmpeg_autodownload)
                        .color(pal.accent)
                        .size(SIZE_SECONDARY),
                );
                if ui.add(pill_button(s.cancel)).clicked() {
                    actions.unqueue = Some(card.url.clone());
                }
            });
            return;
        }
        let Some(job_id) = card.job.clone() else {
            // Chưa tải: chỉ có một video thì nút này là hành động chính (cam);
            // trong danh sách thì màu cam dành cho nút tải các video đã chọn.
            let label = match self.mode {
                FormatMode::Video => s.download_video_mp4.to_string(),
                FormatMode::Audio => {
                    lang.download_audio_button(self.settings.audio_format.short_label(lang))
                }
            };
            let button = if in_list {
                secondary_button(&label, pal)
            } else {
                primary_button(&label, pal)
            }
            .min_size(Vec2::new(150.0, 32.0));
            // Cột hẹp thì nút tải tự xuống dòng dưới menu.
            ui.horizontal_wrapped(|ui| {
                self.quality_menu(ui, card, pal, actions);
                if ui.add(button).clicked() {
                    actions.start = Some((
                        card.uid,
                        card.url.clone(),
                        card.title.clone(),
                        card.selected.clone(),
                    ));
                }
            });
            return;
        };

        let Some(job) = jobs.get(&job_id) else {
            ui.label(
                RichText::new(s.preparing)
                    .color(pal.muted)
                    .size(SIZE_SECONDARY),
            );
            return;
        };

        // Mỗi khi chuyển giai đoạn (đang tải → xong / lỗi / huỷ) thì phần
        // trạng thái mới mờ dần hiện ra.
        let phase = match job.status {
            JobStatus::Queued | JobStatus::Downloading | JobStatus::Merging => 0u8,
            JobStatus::Done => 1,
            JobStatus::Error => 2,
            JobStatus::Cancelled => 3,
        };
        let t = appear_progress(ui, egui::Id::unique(("job_phase", &job_id, phase)), 0.25);
        ui.scope(|ui| {
            ui.multiply_opacity(t);
            match job.status {
                JobStatus::Done => {
                    egui::Frame::new()
                        .fill(pal.success_soft)
                        .stroke(Stroke::new(1.0, pal.success.gamma_multiply(0.35)))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("✓").bold_font().color(pal.success));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(job.filename.clone().unwrap_or_default())
                                            .color(pal.success)
                                            .size(SIZE_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            });
                            // File phụ (vd phụ đề) chuyển lỗi: vẫn Done vì
                            // video chính đã xong, nhưng phải báo để biết mà tải lại.
                            if let Some(err) = &job.error {
                                ui.label(
                                    RichText::new(err.clone())
                                        .color(pal.error)
                                        .size(SIZE_SECONDARY),
                                );
                            }
                            ui.horizontal(|ui| {
                                if ui.add(pill_button(s.open_folder)).clicked() {
                                    if let Some(p) = &job.path {
                                        actions.reveal = Some(p.clone());
                                    }
                                }
                                if ui.add(pill_button(s.save_as)).clicked() {
                                    if let Some(p) = &job.path {
                                        actions.save_as = Some((
                                            p.clone(),
                                            job.filename.clone().unwrap_or_default(),
                                        ));
                                    }
                                }
                                // Chỉ cho tải bản khác khi đã ghi vào "Đã tải".
                                if card.saved
                                    && ui
                                        .add(pill_button(s.redownload_other))
                                        .on_hover_text(
                                            s.choose_quality_again,
                                        )
                                        .clicked()
                                {
                                    actions.reset = Some(card.url.clone());
                                }
                            });
                        });
                }
                JobStatus::Error => {
                    ui.label(
                        RichText::new(job.error.clone().unwrap_or_default())
                            .color(pal.error)
                            .size(SIZE_SECONDARY),
                    );
                    if ui.add(pill_button(s.retry)).clicked() {
                        actions.start = Some((
                            card.uid,
                            card.url.clone(),
                            card.title.clone(),
                            card.selected.clone(),
                        ));
                    }
                }
                JobStatus::Cancelled => {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(s.cancelled).color(pal.muted).size(SIZE_SECONDARY),
                        );
                        if ui.add(pill_button(s.redownload)).clicked() {
                            actions.start = Some((
                                card.uid,
                                card.url.clone(),
                                card.title.clone(),
                                card.selected.clone(),
                            ));
                        }
                    });
                }
                _ => {
                    // Thanh tiến trình nằm trên một dòng riêng, dòng trạng thái và
                    // nút Hủy nằm dưới — tránh thanh chen chung hàng với nút.
                    //
                    // yt-dlp báo tiến trình theo từng nấc; làm mượt để thanh chạy
                    // đều thay vì giật cục mỗi lần cập nhật.
                    let pct = (job.percent / 100.0).clamp(0.0, 1.0);
                    let shown = ui.ctx().animate_value_with_time(
                        egui::Id::unique(("job_pct", &job_id)),
                        pct,
                        motion_time(ui, 0.35),
                    );
                    let mut bar = egui::ProgressBar::new(shown)
                        .fill(pal.accent)
                        .desired_height(16.0)
                        .show_percentage();
                    if job.total == 0 {
                        bar = bar.animate(motion_enabled(ui));
                    }
                    ui.add(bar);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(status_line(job)).color(pal.muted).size(SIZE_SECONDARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(pill_button(s.cancel)).clicked() {
                                actions.cancel = Some(job_id.clone());
                            }
                        });
                    });
                }
            }
        });
    }

    /// Menu chọn chất lượng, mỗi dòng có dung lượng. MP3 không có lựa chọn này.
    fn quality_menu(
        &self,
        ui: &mut egui::Ui,
        card: &Card,
        pal: &Palette,
        actions: &mut CardActions,
    ) {
        if self.mode != FormatMode::Video || card.formats.len() <= 1 {
            return;
        }
        let Some(current) = card
            .formats
            .iter()
            .find(|f| card.selected.as_deref() == Some(f.id.as_str()))
            .or_else(|| info::default_format(&card.formats))
        else {
            return;
        };
        let label = format!("{}  ·  {}", quality_name(current), size_text(current));
        // Tự dựng thay cho `ComboBox`: ComboBox cho menu nhảy sang bên cạnh nút
        // khi trên lẫn dưới đều không đủ chỗ, và không cho tắt việc đó.
        use egui::AtomExt as _;
        let arrow = egui::Atom::paint(Vec2::splat(ui.spacing().icon_width), |ui, args| {
            let r = Rect::from_center_size(args.rect.center(), Vec2::new(10.0, 6.0));
            ui.painter().add(egui::Shape::convex_polygon(
                vec![r.left_top(), r.right_top(), r.center_bottom()],
                ui.visuals().widgets.inactive.fg_stroke.color,
                Stroke::NONE,
            ));
        })
        .atom_grow(true)
        .atom_align(egui::Align2::RIGHT_CENTER);
        let button = ui.add(
            egui::Button::new((label.as_str(), arrow))
                .min_size(Vec2::new(QUALITY_MENU_WIDTH, 32.0)),
        );
        button.widget_info(|| {
            let mut info = egui::WidgetInfo::new(egui::Role::ComboBox);
            info.current_text_value = Some(label.clone());
            info
        });

        // Chọn phía rộng hơn và co menu cho vừa, để nó không phải đè lên nút.
        let screen = ui.ctx().content_rect();
        let chrome = ui.spacing().menu_margin.sum().y + QUALITY_MENU_GAP + 8.0;
        let below = screen.bottom() - button.rect.bottom() - chrome;
        let above = button.rect.top() - screen.top() - chrome;
        let (align, room) = if below >= QUALITY_MENU_HEIGHT || below >= above {
            (egui::RectAlign::BOTTOM_START, below)
        } else {
            (egui::RectAlign::TOP_START, above)
        };
        egui::Popup::menu(&button)
            .align(align)
            .align_alternatives(&[])
            .gap(QUALITY_MENU_GAP)
            .width(button.rect.width())
            // Bấm vào vạch ngăn hay thanh cuộn không được đóng menu.
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                egui::ScrollArea::vertical()
                    .max_height(room.min(QUALITY_MENU_HEIGHT))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let mut group = None;
                        for f in &card.formats {
                            // Độ phân giải chỉ ghi ở dòng đầu nhóm cho dễ quét mắt.
                            let key = (f.height, f.fps.is_some_and(|fps| fps.round() >= 50.0));
                            let first = group != Some(key);
                            if first && group.is_some() {
                                ui.separator();
                            }
                            group = Some(key);
                            if quality_row(ui, f, first, f.id == current.id, pal).clicked() {
                                actions.select = Some((card.uid, f.id.clone()));
                                ui.close();
                            }
                        }
                    });
            });
    }
}

const QUALITY_MENU_WIDTH: f32 = 260.0;
const QUALITY_MENU_HEIGHT: f32 = 420.0;
const QUALITY_MENU_GAP: f32 = 4.0;

/// Một dòng menu ba cột; tự vẽ để các cột thẳng hàng giữa các dòng.
fn quality_row(
    ui: &mut egui::Ui,
    f: &info::FormatOption,
    show_resolution: bool,
    selected: bool,
    pal: &Palette,
) -> egui::Response {
    // Rộng theo popup trừ viền/thanh cuộn, để cột dung lượng không bị che.
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().min(QUALITY_MENU_WIDTH), 26.0),
        egui::Sense::click(),
    );
    let name = quality_name(f);
    let size = size_text(f);
    // Widget tự vẽ phải tự khai tên cho trình đọc màn hình.
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            selected,
            format!("{name} {size}"),
        )
    });
    if selected {
        ui.painter().rect_filled(rect, 6.0, pal.accent_soft);
    } else if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 6.0, pal.bg);
    }
    let font = egui::FontId::proportional(SIZE_SECONDARY);
    let text = |x: f32, align: egui::Align2, value: &str, color| {
        ui.painter()
            .text(pos2(x, rect.center().y), align, value, font.clone(), color);
    };
    let (resolution, codec) = name.split_once(" · ").unwrap_or((name.as_str(), ""));
    if show_resolution {
        text(rect.left() + 8.0, egui::Align2::LEFT_CENTER, resolution, pal.fg);
    }
    text(rect.left() + 92.0, egui::Align2::LEFT_CENTER, codec, pal.muted);
    text(rect.right() - 8.0, egui::Align2::RIGHT_CENTER, &size, pal.fg);
    response
}

/// "2160p60 · VP9 HDR": bỏ đuôi file vì tải về luôn là video MP4.
fn quality_name(f: &info::FormatOption) -> String {
    let fps = match f.fps {
        Some(fps) if fps.round() >= 50.0 => format!("{}", fps.round() as u64),
        _ => String::new(),
    };
    let mut name = format!("{}p{fps}", f.height);
    if !f.codec.is_empty() {
        name.push_str(" · ");
        name.push_str(&f.codec);
    }
    if f.hdr {
        // Không codec thì HDR phải đứng sau " · " để cột thứ hai vẫn thấy được.
        name.push_str(if f.codec.is_empty() { " · HDR" } else { " HDR" });
    }
    name
}

/// "~" là số yt-dlp báo, "≤" là trần suy từ bitrate, "—" là không tính được.
fn size_text(f: &info::FormatOption) -> String {
    let Some(bytes) = f.size_bytes else {
        return "—".to_string();
    };
    let mark = if f.size_is_upper_bound { "≤" } else { "~" };
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{mark}{:.2} GB", mb / 1024.0)
    } else {
        format!("{mark}{mb:.1} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(codec: &str, hdr: bool, fps: Option<f64>) -> info::FormatOption {
        info::FormatOption {
            id: "1".into(),
            label: String::new(),
            height: 1080,
            fps,
            size_bytes: None,
            size_is_upper_bound: false,
            codec: codec.into(),
            hdr,
        }
    }

    #[test]
    fn quality_name_puts_hdr_in_codec_column_without_codec() {
        assert_eq!(quality_name(&fmt("", true, None)), "1080p · HDR");
        assert_eq!(quality_name(&fmt("VP9", true, Some(59.94))), "1080p60 · VP9 HDR");
        assert_eq!(quality_name(&fmt("AVC", false, Some(49.6))), "1080p50 · AVC");
    }
}

