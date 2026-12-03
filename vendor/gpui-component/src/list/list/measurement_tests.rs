use super::*;
use crate::list::ListItem;
use gpui::{Element, TestAppContext};

struct Delegate {
    counts: Vec<usize>,
}

impl ListDelegate for Delegate {
    type Item = ListItem;
    fn sections_count(&self, _: &App) -> usize {
        self.counts.len()
    }
    fn items_count(&self, section: usize, _: &App) -> usize {
        self.counts[section]
    }
    fn set_selected_index(
        &mut self,
        _: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
    }
    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        (index.row < *self.counts.get(index.section)?)
            .then(|| ListItem::new(index.row).h(px(if index.row == 0 { 36. } else { 48. })))
    }
}

#[gpui::test]
fn measures_an_existing_row_when_the_requested_item_is_absent(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.draw(
        gpui::point(px(0.), px(0.)),
        size(px(300.), px(300.)),
        |window, cx| {
            let list = cx.new(|cx| ListState::new(Delegate { counts: vec![0, 2] }, window, cx));
            list.update(cx, |list, cx| {
                for (requested, expected_height) in [
                    (IndexPath::default(), 36.),
                    (IndexPath::new(1).section(1), 48.),
                    (IndexPath::new(99).section(1), 36.),
                    (IndexPath::new(0).section(99), 36.),
                ] {
                    list.set_item_to_measure_index(requested, window, cx);
                    list.prepare_items_if_needed(window, cx);
                    let position = list
                        .rows_cache
                        .position_of(&IndexPath::new(0).section(1))
                        .unwrap();
                    assert_eq!(
                        list.rows_cache.entries_sizes[position].height,
                        px(expected_height)
                    );
                    assert_eq!(list.item_to_measure_index, requested);
                }
                let requested = IndexPath::new(1).section(1);
                list.set_item_to_measure_index(requested, window, cx);
                // Filtering removes the requested row, then all rows, before restoring it.
                for (counts, expected_height) in [
                    (vec![0, 2], Some(48.)),
                    (vec![0, 1], Some(36.)),
                    (vec![0, 0], None),
                    (vec![0, 2], Some(48.)),
                ] {
                    list.delegate.counts = counts;
                    list.prepare_items_if_needed(window, cx);
                    if let Some(height) = expected_height {
                        let position = list
                            .rows_cache
                            .position_of(&IndexPath::new(0).section(1))
                            .unwrap();
                        assert_eq!(list.rows_cache.entries_sizes[position].height, px(height));
                    } else {
                        assert_eq!(list.rows_cache.items_count(), 0);
                        assert!(list.rows_cache.entries_sizes.is_empty());
                    }
                    assert_eq!(list.item_to_measure_index, requested);
                }
            });
            div()
        },
    );
}

#[gpui::test]
fn list_state_has_list_role(cx: &mut TestAppContext) {
    cx.update(crate::init);
    let window = cx.add_empty_window();
    window.draw(
        gpui::point(px(0.), px(0.)),
        size(px(300.), px(300.)),
        |window, cx| {
            let list = cx.new(|cx| ListState::new(Delegate { counts: vec![2] }, window, cx));
            list.update(cx, |list, cx| {
                let element = list.render(window, cx).into_element();
                assert_eq!(element.a11y_role(), Some(Role::List));
            });
            div()
        },
    );
}
