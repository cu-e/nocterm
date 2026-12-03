// SPDX-License-Identifier: Apache-2.0

use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, StyleRefinement,
    TestAppContext, Window, div, px, size,
};

struct StateFixture {
    left: Option<(Entity<usize>, Entity<String>)>,
    right: Option<Entity<usize>>,
    show_left: bool,
}

impl Render for StateFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.left = self.show_left.then(|| {
            window.with_id("left", |window| {
                let number = window.use_keyed_state("state", cx, |_, _| 1);
                let label = window.use_keyed_state("state", cx, |_, _| String::from("left"));
                let same_number = window.use_keyed_state("state", cx, |_, _| 99);
                assert_eq!(same_number, number);
                (number, label)
            })
        });
        self.right = Some(window.with_id("right", |window| {
            window.use_keyed_state("state", cx, |_, _| 2)
        }));
        div().child("Keyed state")
    }
}

#[gpui::test]
fn keyed_state_follows_its_type_and_full_path_until_an_element_leaves_the_frame(
    cx: &mut TestAppContext,
) {
    let window = cx.open_window(size(px(400.), px(240.)), |_, _| StateFixture {
        left: None,
        right: None,
        show_left: true,
    });
    let handles = |cx: &mut TestAppContext| {
        window
            .update(cx, |v, _, _| (v.left.clone(), v.right.clone().unwrap()))
            .unwrap()
    };
    let (left, right) = handles(cx);
    let (left_number, left_label) = left.unwrap();
    cx.update(|cx| {
        left_number.update(cx, |n, cx| {
            *n = 42;
            cx.notify();
        });
        left_label.update(cx, |s, cx| {
            s.push('!');
            cx.notify();
        });
    });
    cx.run_until_parked();

    let (left, same_right) = handles(cx);
    let (same_left_number, same_left_label) = left.unwrap();
    assert_eq!(same_left_number, left_number);
    assert_eq!(same_left_label, left_label);
    assert_eq!(same_right, right);
    cx.update(|cx| {
        assert_eq!(*same_left_number.read(cx), 42);
        assert_eq!(same_left_label.read(cx), "left!");
        assert_eq!(*same_right.read(cx), 2);
    });

    window
        .update(cx, |v, _, cx| {
            v.show_left = false;
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
    assert!(handles(cx).0.is_none());
    window
        .update(cx, |v, _, cx| {
            v.show_left = true;
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
    let (left, same_right) = handles(cx);
    let (new_number, new_label) = left.unwrap();
    assert_ne!(new_number, left_number);
    assert_ne!(new_label, left_label);
    assert_eq!(same_right, right);
    cx.update(|cx| {
        assert_eq!(*new_number.read(cx), 1);
        assert_eq!(new_label.read(cx), "left");
    });
}

#[derive(Default)]
struct CachedState {
    number: Option<Entity<usize>>,
    renders: usize,
}

impl Render for CachedState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        self.number = Some(window.use_keyed_state("counter", cx, |_, _| 0));
        div().child("Cached state")
    }
}

struct CachedRoot(Entity<CachedState>);

impl Render for CachedRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone().cached(StyleRefinement::default())
    }
}

#[gpui::test]
fn reusing_a_cached_view_keeps_its_keyed_state_alive(cx: &mut TestAppContext) {
    let window = cx.open_window(size(px(400.), px(240.)), |_, cx| {
        CachedRoot(cx.new(|_| CachedState::default()))
    });
    let child = window.update(cx, |root, _, _| root.0.clone()).unwrap();
    let read = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            let view = child.read(cx);
            (view.number.clone().unwrap(), view.renders)
        })
    };
    let (number, first_renders) = read(cx);
    for _ in 0..2 {
        window.update(cx, |_, _, cx| cx.notify()).unwrap();
        cx.run_until_parked();
        assert_eq!(read(cx), (number.clone(), first_renders));
    }

    cx.update(|cx| {
        number.update(cx, |number, cx| {
            *number = 42;
            cx.notify();
        })
    });
    cx.run_until_parked();
    let (retained, renders) = read(cx);
    assert_eq!(retained, number);
    assert!(renders > first_renders);
    cx.update(|cx| assert_eq!(*retained.read(cx), 42));
}

struct DenseStateFixture {
    initialized: usize,
    rendered: usize,
}

impl Render for DenseStateFixture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rendered += 1;
        window.with_id("panel", |window| {
            for group in 0_u32..8 {
                window.with_id(("group", group), |window| {
                    for row in 0_u32..64 {
                        window.with_id(("row", row), |window| {
                            window.use_keyed_state("control", cx, |_, _| {
                                self.initialized += 1;
                                row
                            });
                        });
                    }
                });
            }
        });
        div().child("Dense keyed state")
    }
}

#[gpui::test]
#[ignore = "manual repeated keyed-state rendering workload"]
fn measure_keyed_state_over_repeated_renders(cx: &mut TestAppContext) {
    use std::{io::Write as _, time::Instant};

    let window = cx.open_window(size(px(400.), px(240.)), |_, _| DenseStateFixture {
        initialized: 0,
        rendered: 0,
    });
    let started = Instant::now();
    for _ in 0..400 {
        window.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
    }
    let elapsed = started.elapsed();
    window
        .update(cx, |view, _, _| {
            assert_eq!(view.initialized, 512);
            assert!(view.rendered >= 400);
        })
        .unwrap();
    writeln!(
        std::io::stdout().lock(),
        "400 redraws with 512 keyed states: {:.3} ms",
        elapsed.as_secs_f64() * 1000.0
    )
    .unwrap();
}
