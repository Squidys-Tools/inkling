//! Multi-column shortest-lane masonry library grid powered directly by `inkling-layout-wasm` (`rlib`).

use crate::cards::{add_tile_el, estimate_card_height, library_card_el};
use crate::detail::web_link;
use inkling_app_state::{
    CaptureTab, CardPlace, DeleteTarget, InklingApp, KindFilter, Route, ToastNotice, kind_name,
};
use inkling_layout_wasm::{compute_lane_count, solve_masonry};
use inkling_protocol::{SpaceColor, SpaceKind};
use inkling_rune_kit::{InklingTokens, empty_state, hairline, icons, space_dot};
use rune::{El, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Menu, MenuItem, TextInput};

const GRID_GAP: f32 = 14.0;
const GRID_PADDING: f32 = 24.0;

/// Renders the active library scope (`Everything`, `Space`, or `Trash`) in a balanced masonry grid.
#[must_use]
pub fn library_grid_view(s: &InklingApp, viewport_width: f32, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = k.ext::<InklingTokens>();
    let visible = s.current_visible_cards();
    let is_trash = matches!(s.route, Route::Trash);

    if visible.is_empty() {
        return empty_library_view(s, is_trash, k);
    }

    let grid_row = build_masonry_grid(s, &visible, viewport_width, is_trash, k);

    let mut page = col()
        .key("library-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .padding(GRID_PADDING)
        .gap(16.0)
        // Ctrl with the wheel, or a pinch, sizes the cards.
        .on_magnify(|app: &mut InklingApp, event, _| {
            let ended = matches!(event.phase, rune::GesturePhase::Ended);
            app.magnify_cards(event.ticks, event.delta, ended);
            true
        });

    if let Route::Space(ref sid) = s.route
        && let Some(space) = s.library.space_by_id(sid)
    {
        page = page.child(space_header_bar(s, space, k));
    }

    if !is_trash && let Some(query) = searched(s) {
        page = page.child(search_row(query, visible.len(), k));
    }

    if matches!(s.route, Route::Everything) && !s.samples_banner_dismissed {
        let sample_count = s.sample_item_count();
        if sample_count > 0 {
            page = page.child(samples_banner(sample_count, k));
        }
    }

    if is_trash {
        // Restore all and Empty Trash act on everything in it, whatever the filter shows.
        page = page.child(trash_banner(s.library.trash_count(), k));
    }

    page = page.child(grid_row);

    if s.library.selected_ids.is_empty() {
        return page;
    }

    col()
        .key("library-grid-container")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(page)
        .child(
            el().w_full()
                .px(GRID_PADDING)
                .py(10.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
                .fill(t.surface)
                .child(selection_bar(s, is_trash, k, layer)),
        )
}

/// The words the grid is narrowed to, when the search field holds a search.
fn searched(s: &InklingApp) -> Option<&str> {
    let query = s.search.text.trim();
    (!query.is_empty() && !query.starts_with('>')).then_some(query)
}

/// How many the search found, and the way to keep it as a Trail.
fn search_row(query: &str, found: usize, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let results = if found == 1 { "result" } else { "results" };
    row()
        .key("search-row")
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(
            text(format!("{found} {results} for “{query}”"))
                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                .color(t.muted),
        )
        .child(save_as_trail_button(k))
}

fn save_as_trail_button(k: &Kit) -> El {
    Button::new("Save as Trail")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .on_press(InklingApp::save_search_as_trail)
        .build(k)
        .key("save-as-trail-btn")
}

fn empty_library_view(s: &InklingApp, is_trash: bool, k: &Kit) -> El {
    if let Some(query) = searched(s) {
        let clear = Button::new("Clear search")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Regular)
            .on_press(|app: &mut InklingApp| app.clear_search())
            .build(k)
            .key("empty-clear-search");
        let mut ways = row().items_center().gap(10.0).child(clear);
        // A search that finds nothing yet can still be followed.
        if !is_trash {
            ways = ways.child(save_as_trail_button(k));
        }
        return empty_state(
            &icons::SEARCH,
            "No matches found",
            format!("Nothing in this view matches “{query}”."),
            Some(ways),
            k,
        );
    }
    if s.library.kind_filter != KindFilter::All {
        return empty_state(
            &icons::EVERYTHING,
            format!("No {} in this view", s.library.kind_filter.label()),
            "Try switching back to All or capture a new item of this type.",
            Some(
                Button::new("Show all types")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(|app: &mut InklingApp| app.set_kind_filter(KindFilter::All))
                    .build(k)
                    .key("empty-clear-filter"),
            ),
            k,
        );
    }
    if is_trash {
        return empty_state(
            &icons::TRASH,
            "Trash is empty",
            "Archived items stay here until you restore them or empty Trash.",
            None,
            k,
        );
    }
    let empty_cta = row()
        .items_center()
        .gap(10.0)
        .child(
            Button::new("New Untitled Note")
                .variant(ButtonVariant::Submit)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::create_untitled_note_and_open)
                .build(k)
                .key("empty-untitled-note-btn"),
        )
        .child(
            Button::new("Add link or quote")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp| app.open_capture(CaptureTab::Note))
                .build(k)
                .key("empty-new-note"),
        );
    if let Route::Space(ref sid) = s.route
        && let Some(space) = s.library.space_by_id(sid)
    {
        let empty_subtitle = if space.kind == SpaceKind::Smart {
            "No items match this Trail filter yet. Adjust the filter above or capture new items."
        } else {
            "Assign items from the Inspector or capture something new."
        };
        return col()
            .key("space-empty-root")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(GRID_PADDING)
            .gap(16.0)
            .child(space_header_bar(s, space, k))
            .child(empty_state(
                &icons::EVERYTHING,
                format!("“{}” is empty", space.name),
                empty_subtitle,
                Some(empty_cta),
                k,
            ));
    }
    empty_state(
        &icons::EVERYTHING,
        "Your studio table is clear",
        "Save a note, paste a quote, or capture a web article to begin building your library.",
        Some(empty_cta),
        k,
    )
}

fn build_masonry_grid(
    s: &InklingApp,
    visible: &[&inkling_protocol::LibraryCard],
    viewport_width: f32,
    is_trash: bool,
    k: &Kit,
) -> El {
    let content_width = (viewport_width - GRID_PADDING * 2.0).max(260.0);
    let lanes =
        compute_lane_count(content_width, s.library.card_size.target_width(), GRID_GAP).clamp(1, 6);
    let lane_width =
        (content_width - GRID_GAP * f32::from(lanes.saturating_sub(1))) / f32::from(lanes);

    // Compute shortest-lane placements via inkling-layout-wasm directly (no duplicate logic).
    let include_add_tile = !is_trash && s.search.text.trim().is_empty();
    let mut heights = Vec::with_capacity(visible.len() + usize::from(include_add_tile));
    if include_add_tile {
        heights.push(148.0);
    }
    for card in visible {
        heights.push(estimate_card_height(card, lane_width));
    }

    let layout = solve_masonry(&heights, content_width, lanes, GRID_GAP);
    let multi_selecting = !s.library.selected_ids.is_empty();
    let lane_count = usize::from(lanes);
    let mut columns: Vec<Vec<El>> = (0..lane_count).map(|_| Vec::new()).collect();
    *s.grid_places.borrow_mut() = layout
        .placements
        .iter()
        .skip(usize::from(include_add_tile))
        .map(|placed| CardPlace {
            lane: placed.lane,
            start: placed.y,
            end: placed.y + placed.height,
        })
        .collect();
    for placement in &layout.placements {
        let lane = usize::from(placement.lane).min(lane_count.saturating_sub(1));
        let idx = placement.index as usize;
        if include_add_tile && idx == 0 {
            columns[lane].push(add_tile_el(s, k));
        } else {
            let card_idx = idx.saturating_sub(usize::from(include_add_tile));
            if let Some(card) = visible.get(card_idx) {
                let is_selected = s.library.selected_ids.contains(&card.id);
                let is_focused = s.library.focused_card_index == Some(card_idx);
                let words = s.library.bodies.get(&card.id).map(String::as_str);
                columns[lane].push(library_card_el(
                    card,
                    &s.pictures,
                    words,
                    is_selected,
                    is_focused,
                    multi_selecting,
                    k,
                ));
            }
        }
    }

    let mut grid_row = row()
        .key("library-masonry")
        .w_full()
        .items_start()
        .gap(GRID_GAP);
    for (lane_idx, lane_cards) in columns.into_iter().enumerate() {
        let mut lane_col = col()
            .key(format!("masonry-lane-{lane_idx}"))
            .w(lane_width)
            .min_w(0.0)
            .gap(GRID_GAP);
        for card_el in lane_cards {
            lane_col = lane_col.child(card_el);
        }
        grid_row = grid_row.child(lane_col);
    }
    grid_row
}

fn samples_banner(sample_count: usize, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .key("samples-banner")
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .px(16.0)
        .py(10.0)
        .radius(12.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            text(format!(
                "Showing {sample_count} starter sample item(s) to explore Inkling."
            ))
            .font(inkling_rune_kit::sized(k.ty.small_medium, 12.5))
            .color(t.ink_soft),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    Button::new("Remove samples")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::remove_sample_items)
                        .build(k)
                        .key("samples-remove-btn"),
                )
                .child(
                    Button::new("Dismiss")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(|app: &mut InklingApp| {
                            app.samples_banner_dismissed = true;
                        })
                        .build(k)
                        .key("samples-dismiss-btn"),
                ),
        )
}

fn trash_banner(visible_count: usize, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .key("trash-banner")
        .w_full()
        .items_center()
        .justify_between()
        .px(16.0)
        .py(12.0)
        .radius(12.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            text(format!("{visible_count} item(s) in Trash"))
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                .color(t.ink_soft),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    Button::new("Restore all")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::restore_all_trash)
                        .build(k)
                        .key("trash-restore-all-btn"),
                )
                .child(
                    Button::new("Empty Trash")
                        .variant(ButtonVariant::Danger)
                        .control_size(ControlSize::Regular)
                        .on_press(|app: &mut InklingApp| {
                            app.ask_to_delete(DeleteTarget::Trash);
                        })
                        .build(k)
                        .key("trash-empty-btn"),
                ),
        )
}

fn space_header_bar(s: &InklingApp, space: &inkling_protocol::Space, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let kind = kind_name(space.kind);
    let sid_delete = space.id.clone();
    // Each swatch keeps a 24×24 hit target; only the active one draws a ring.
    let mut swatches = row().items_center().gap(2.0);
    for color in SpaceColor::ALL {
        let active = space.color == color;
        let ring = if active {
            t.ink_soft
        } else {
            rune::Color::TRANSPARENT
        };
        let sid_color = space.id.clone();
        swatches = swatches.child(
            row()
                .key(format!("space-bar-color-{color:?}"))
                .role("radio")
                .label(format!("Set {kind} color {}", color.as_str()))
                .checked(active)
                .focusable(true)
                .size(24.0, 24.0)
                .radius(12.0)
                .center()
                .border(1.5, ring)
                .on_press(move |app: &mut InklingApp| app.recolor_space(&sid_color, color))
                .child(space_dot(color, 10.0, k)),
        );
    }

    let identity = row()
        .items_center()
        .gap(10.0)
        .child(space_dot(space.color, 10.0, k))
        .child(
            TextInput::new(&s.space_rename)
                .label(format!("{kind} name"))
                .placeholder(format!("{kind} name…"))
                .width(Some(240.0))
                .on_edit(|app: &mut InklingApp| &mut app.space_rename)
                .build(k)
                .key("space-rename-input"),
        )
        .child(
            Button::new("Rename")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::rename_active_space)
                .build(k)
                .key("space-rename-btn"),
        );

    let controls = row()
        .items_center()
        .gap(14.0)
        .child(swatches)
        .child(el().w(1.0).h(16.0).fill(t.border))
        .child(
            Button::new(format!("Delete {kind}"))
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| app.delete_space(&sid_delete))
                .build(k)
                .key("space-delete-btn"),
        );

    let mut bar = col().key("space-header-bar").w_full().gap(12.0).child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(16.0)
            .child(identity)
            .child(controls),
    );

    if space.kind == SpaceKind::Smart {
        bar = bar.child(smart_space_query_row(s, space, k));
    }

    bar.child(hairline(k))
}

/// The Trail's search, edited where it is shown: Enter or clicking away saves it and
/// Escape puts the saved one back.
fn smart_space_query_row(s: &InklingApp, space: &inkling_protocol::Space, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut line = row()
        .key("space-smart-query-row")
        .w_full()
        .items_center()
        .gap(10.0)
        .child(
            text("Search")
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                .color(t.muted),
        )
        .child(
            TextInput::new(&s.space_smart_query)
                .label("Trail search")
                .placeholder("Add a search")
                .width(Some(320.0))
                .on_edit(|app: &mut InklingApp| &mut app.space_smart_query)
                .on_submit(|app: &mut InklingApp, tx: &mut Tx| {
                    app.update_active_smart_space_query();
                    tx.blur();
                })
                .on_blur(|app: &mut InklingApp, _: &mut Tx| app.update_active_smart_space_query())
                .on_key(|app: &mut InklingApp, ev, tx| {
                    if ev.key != rune::Key::Escape {
                        return false;
                    }
                    app.reset_trail_search();
                    tx.blur();
                    true
                })
                .build(k)
                .key("space-query-input"),
        )
        .child(
            Button::new("Save search")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::update_active_smart_space_query)
                .build(k)
                .key("space-query-save-btn"),
        );
    if space.query.text.is_none() {
        let matching = space.query.kind.as_deref().map_or_else(
            || "Matching by its name".to_owned(),
            |kind| format!("Matching every {kind}"),
        );
        line = line.child(
            text(matching)
                .key("space-query-matching")
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                .color(t.muted),
        );
    }
    line
}

fn selection_bar(s: &InklingApp, is_trash: bool, k: &Kit, layer: &mut Vec<El>) -> El {
    let t = k.ext::<InklingTokens>();
    let count = s.library.selected_ids.len();
    let mut actions = row().items_center().gap(8.0);
    if !is_trash {
        actions = actions.children(pile_actions(s, k, layer));
    }
    actions = actions
        .children(copy_links_button(s, k))
        .child(
            Button::new(if is_trash { "Restore" } else { "Move to Trash" })
                .variant(if is_trash {
                    ButtonVariant::Submit
                } else {
                    ButtonVariant::Danger
                })
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.archive_or_restore_selected(!is_trash);
                })
                .build(k)
                .key("selection-archive-btn"),
        )
        .child(
            Button::new("Clear")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(InklingApp::clear_selection)
                .build(k)
                .key("selection-clear-btn"),
        );
    row()
        .key("selection-bar")
        .w_full()
        .items_center()
        .justify_between()
        .px(16.0)
        .py(10.0)
        .radius(12.0)
        .fill(t.raised)
        .border(1.0, t.accent)
        .child(
            text(format!("{count} selected"))
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                .color(t.ink_strong),
        )
        .child(actions)
}

/// The picked cards, in the library's order.
fn picked(s: &InklingApp) -> Vec<String> {
    s.library
        .cards
        .iter()
        .filter(|card| s.library.selected_ids.contains(&card.id))
        .map(|card| card.id.clone())
        .collect()
}

/// Add to Pile, and inside a Pile, Remove from Pile.
fn pile_actions(s: &InklingApp, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let piles = s
        .library
        .spaces
        .iter()
        .filter(|space| space.kind == SpaceKind::Regular)
        .collect::<Vec<_>>();
    let mut actions = Vec::new();
    if !piles.is_empty() {
        let trigger = Button::new("Add to Pile")
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .on_press(|app: &mut InklingApp| app.pile_picker_open = !app.pile_picker_open)
            .build(k)
            .key("selection-pile-btn");
        let mut menu = Menu::new("selection-piles")
            .label("Add to Pile")
            .trigger(trigger)
            .open(s.pile_picker_open)
            .on_close(|app: &mut InklingApp| app.pile_picker_open = false);
        for pile in &piles {
            let pile_id = pile.id.clone();
            menu = menu.item(
                MenuItem::new(pile.name.clone())
                    .key(format!("selection-pile-{}", pile.id))
                    .on_select(move |app: &mut InklingApp| {
                        app.pile_picker_open = false;
                        let ids = picked(app);
                        app.add_to_pile(&pile_id, &ids);
                    }),
            );
        }
        actions.push(menu.build(k, layer));
    }
    if let Route::Space(open) = &s.route
        && piles.iter().any(|pile| &pile.id == open)
    {
        let pile_id = open.clone();
        actions.push(
            Button::new("Remove from Pile")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    let ids = picked(app);
                    app.remove_from_pile(&pile_id, &ids);
                })
                .build(k)
                .key("selection-unpile-btn"),
        );
    }
    actions
}

/// Copies the web address of each picked card that has one, a line apiece.
fn copy_links_button(s: &InklingApp, k: &Kit) -> Option<El> {
    let links: Vec<String> = picked(s)
        .iter()
        .filter_map(|id| s.library.card_by_id(id))
        .filter_map(web_link)
        .collect();
    if links.is_empty() {
        return None;
    }
    let label = match links.len() {
        1 => "Copy 1 link".to_owned(),
        count => format!("Copy {count} links"),
    };
    Some(
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                tx.copy(links.join("\n"));
                app.toast = Some(ToastNotice::info(match links.len() {
                    1 => "Link copied".to_owned(),
                    count => format!("{count} links copied"),
                }));
            })
            .build(k)
            .key("selection-copy-btn"),
    )
}
