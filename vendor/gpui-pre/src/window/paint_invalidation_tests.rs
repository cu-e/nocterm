// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use crate::{
    AppContext as _, AtlasKey, AtlasTile, Context, DevicePixels, FocusHandle, HeadlessAtlas,
    InteractiveElement as _, IntoElement, Keystroke, PlatformAtlas, Render, Result, Size,
    TestAppContext, Window, div,
};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
struct TestAtlas {
    lost: AtomicBool,
    atlas: HeadlessAtlas,
}

impl PlatformAtlas for TestAtlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.atlas.get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.atlas.remove(key);
    }

    fn device_lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }
}

struct KeyboardView {
    focus: FocusHandle,
    binding_generation: u8,
    renders: Rc<Cell<usize>>,
    deliveries: Rc<RefCell<Vec<u8>>>,
}

impl Render for KeyboardView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let binding_generation = self.binding_generation;
        let deliveries = self.deliveries.clone();
        div().track_focus(&self.focus).on_key_down(move |_, _, cx| {
            deliveries.borrow_mut().push(binding_generation);
            cx.stop_propagation();
        })
    }
}

#[test]
fn keys_reuse_input_tree_for_paint_only_changes_during_device_loss() {
    let mut cx = TestAppContext::single();
    let renders = Rc::new(Cell::new(0));
    let deliveries = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let renders = renders.clone();
        let deliveries = deliveries.clone();
        move |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            KeyboardView {
                focus,
                binding_generation: 0,
                renders,
                deliveries,
            }
        }
    });

    cx.update_window(window.into(), |view, window, cx| {
        let view = view.downcast::<KeyboardView>().unwrap();
        let key = Keystroke::parse("a").unwrap();
        assert!(window.dispatch_keystroke(key.clone(), cx));
        let atlas = Arc::new(TestAtlas::default());
        window.sprite_atlas = atlas.clone();
        atlas.lost.store(true, Ordering::Relaxed);
        let original_renders = renders.get();

        for _ in 0..32 {
            view.update(cx, |_, cx| cx.notify_paint());
            assert!(window.dispatch_keystroke(key.clone(), cx));
        }
        assert_eq!(renders.get(), original_renders);
        assert_eq!(deliveries.borrow().as_slice(), &[0; 33]);

        view.update(cx, |view, cx| {
            view.binding_generation = 1;
            cx.notify();
            cx.notify_paint();
        });
        assert!(window.dispatch_keystroke(key.clone(), cx));
        assert_eq!(renders.get(), original_renders + 1);
        assert_eq!(deliveries.borrow().last(), Some(&1));

        view.update(cx, |_, cx| cx.notify_paint());
        atlas.lost.store(false, Ordering::Relaxed);
        assert!(window.dispatch_keystroke(key, cx));
        assert_eq!(renders.get(), original_renders + 2);
    })
    .unwrap();
}
