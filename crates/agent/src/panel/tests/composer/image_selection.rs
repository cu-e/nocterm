use super::super::*;

#[gpui_kit::test]
fn hovering_an_image_chip_shows_a_fitted_preview_without_moving_or_decoding_it_again(
    cx: &mut TestAppContext,
) {
    use gpui_kit::{point, px};
    use nocterm_ai::images::{EncodedPreview, ImageFacts, ImageFormat, PreviewBounds};

    let codec = image_codec();
    let mut output = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(600, 300, image::Rgba([90, 60, 180, 255]))
        .write_to(&mut output, image::ImageFormat::Png)
        .unwrap();
    let bytes = output.into_inner();
    codec.inspection(
        &bytes,
        Ok(ImageFacts::new(ImageFormat::Png, 600, 300).unwrap()),
    );
    let preview = EncodedPreview::new(
        bytes.as_slice().into(),
        PreviewBounds::new(640, 640).unwrap(),
    )
    .unwrap();
    codec.preview(&bytes, Ok(preview));
    let f = fixture_with_width(
        cx,
        26.,
        workspace_resolver(),
        crate::ImageDeps::new(codec.clone(), codec.clone()),
    );
    f.connector.support_images();
    new_chat(&f, cx);
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(bytes, cx));
    queue_layout::settle(&f, cx);
    let requests = codec.requests().len();
    let chip = cx
        .update_window(f.handle, |_, window, cx| {
            assert!(window.try_find("composer-image-preview").is_none());
            let chip = window.find(("composer-image", 0usize)).bounds();
            window.hover(("composer-image", 0usize), cx);
            chip
        })
        .unwrap();
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        let tip = window.find("composer-image-preview").bounds();
        let viewport = window.viewport_size();
        assert_eq!(window.find(("composer-image", 0usize)).bounds(), chip);
        assert!(!tip.contains(&window.mouse_position()));
        assert!(tip.left() >= px(0.) && tip.right() <= viewport.width);
        assert!(tip.top() >= px(0.) && tip.bottom() <= viewport.height);
        assert!(tip.size.width > px(100.) && tip.size.width <= px(334.));
        let frame = px(14.);
        assert!(((tip.size.width - frame) - (tip.size.height - frame) * 2.).abs() <= px(2.));
        window.simulate_mouse_move(point(px(2.), px(2.)), cx);
    })
    .unwrap();
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        assert!(window.try_find("composer-image-preview").is_none());
    })
    .unwrap();
    assert_eq!(requests, codec.requests().len());
}

#[gpui_kit::test]
fn selecting_four_large_files_again_reuses_transcript_previews(cx: &mut TestAppContext) {
    use nocterm_ai::{
        images::{EncodedPreview, ImageFacts, ImageFormat, MAX_IMAGE_BYTES, PreviewBounds},
        testing::ImageRequest,
    };

    let codec = image_codec();
    let dir = tempfile::tempdir().unwrap();
    let preview =
        EncodedPreview::new(image_bytes().into(), PreviewBounds::new(2, 2).unwrap()).unwrap();
    let paths = (0..4)
        .map(|index| {
            let path = dir.path().join(format!("image-{index}.png"));
            let mut original = image_bytes();
            original.resize(MAX_IMAGE_BYTES, index);
            codec.inspection(
                &original,
                Ok(ImageFacts::new(ImageFormat::Png, 2, 2).unwrap()),
            );
            codec.preview(&original, Ok(preview.clone()));
            std::fs::write(&path, original).unwrap();
            path
        })
        .collect::<Vec<_>>();
    let f = fixture_with_width(
        cx,
        26.,
        workspace_resolver(),
        crate::ImageDeps::new(codec.clone(), codec.clone()),
    );
    f.connector.support_images();
    new_chat(&f, cx);
    for selection in 0..2 {
        queue_layout::settle(&f, cx);
        cx.update_window(f.handle, |_, window, cx| {
            window.click("agent-attach-files", cx)
        })
        .unwrap();
        cx.simulate_path_prompt_response(|_| Some(paths.clone()));
        for _ in 0..3 {
            queue_layout::settle(&f, cx);
        }
        cx.update_window(f.handle, |_, window, _| {
            for index in 0..4usize {
                assert!(window.find(("remove-image", index)).visible());
            }
        })
        .unwrap();
        if selection == 0 {
            let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
            thread.update(cx, |thread, cx| thread.send("send first batch".into(), cx));
        }
    }
    let thumbnails = codec
        .requests()
        .iter()
        .filter(|request| matches!(request, ImageRequest::Thumbnail(..)))
        .count();
    assert_eq!(
        thumbnails, 8,
        "one thumbnail decode per attachment across both batches"
    );
}

#[gpui_kit::test]
fn selecting_images_reuses_the_last_decode_and_sends_every_original(cx: &mut TestAppContext) {
    use nocterm_ai::{images::PromptImage, testing::ImageRequest};

    let codec = image_codec();
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.png");
    let last = dir.path().join("last.png");
    let first_bytes = image_bytes();
    std::fs::write(&first, &first_bytes).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([90, 60, 180, 255]))
        .save(&last)
        .unwrap();
    let last_bytes = std::fs::read(&last).unwrap();
    image_fixtures::supply_small_png(&codec, &last_bytes);
    let expected = PromptImage::validate(last_bytes.clone(), codec.as_ref())
        .unwrap()
        .content();
    codec.reuse_inspected_decode();
    let f = fixture_with_width(
        cx,
        26.,
        workspace_resolver(),
        crate::ImageDeps::new(codec.clone(), codec.clone()),
    );
    f.connector.support_images();
    new_chat(&f, cx);
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click("agent-attach-files", cx)
    })
    .unwrap();
    cx.simulate_path_prompt_response(|options| {
        assert!(options.multiple);
        Some(vec![first, last])
    });
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        for index in 0..2usize {
            assert!(window.find(("remove-image", index)).visible());
        }
    })
    .unwrap();
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        thread.send("send selected images".into(), cx)
    });
    queue_layout::settle(&f, cx);
    let requests = f.commands.prompts.lock().unwrap();
    let originals = requests[0]
        .content
        .iter()
        .filter(|block| matches!(block, Content::Image(_)))
        .collect::<Vec<_>>();
    assert_eq!(originals, [&prompt_image().content(), &expected]);
    let thumbnail_requests = codec
        .requests()
        .into_iter()
        .filter_map(|request| match request {
            ImageRequest::Thumbnail(bytes, _) => Some(bytes),
            ImageRequest::Inspect(_) => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(thumbnail_requests, [Arc::<[u8]>::from(first_bytes)]);
}

#[gpui_kit::test]
fn selecting_a_batch_with_a_bad_last_image_keeps_the_existing_draft(cx: &mut TestAppContext) {
    let f = fixture(cx);
    f.connector.support_images();
    new_chat(&f, cx);
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.png");
    let last = dir.path().join("bad.png");
    std::fs::write(&first, image_bytes()).unwrap();
    std::fs::write(&last, b"not a PNG").unwrap();
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        thread
            .accept_composer_images(vec![prompt_image()], cx)
            .unwrap();
    });
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click("agent-attach-files", cx)
    })
    .unwrap();
    cx.simulate_path_prompt_response(|_| Some(vec![first, last]));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        assert!(window.find("agent-error").visible());
        assert!(window.find(("remove-image", 0usize)).visible());
        assert!(window.try_find(("remove-image", 1usize)).is_none());
    })
    .unwrap();
    thread.update(cx, |thread, cx| {
        thread.send("send existing image".into(), cx)
    });
    queue_layout::settle(&f, cx);
    let requests = f.commands.prompts.lock().unwrap();
    let originals = requests[0]
        .content
        .iter()
        .filter(|block| matches!(block, Content::Image(_)))
        .collect::<Vec<_>>();
    assert_eq!(originals, [&prompt_image().content()]);
}

#[gpui_kit::test]
fn a_file_selection_waits_for_a_decoder_and_sends_the_original(cx: &mut TestAppContext) {
    let codec = image_codec();
    let images = crate::ImageDeps::new(codec.clone(), codec.clone());
    let f = fixture_with_width(cx, 26., workspace_resolver(), images.clone());
    f.connector.support_images();
    new_chat(&f, cx);
    let mut permits = (0..4)
        .map(|_| images.admit_work().unwrap())
        .collect::<Vec<_>>();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("waiting.png");
    std::fs::write(&path, image_bytes()).unwrap();
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click("agent-attach-files", cx)
    })
    .unwrap();
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        assert!(window.try_find("agent-error").is_none());
        assert!(window.try_find(("remove-image", 0usize)).is_none());
    })
    .unwrap();
    assert!(codec.requests().is_empty());
    drop(permits.pop());
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, _| {
        assert!(window.find(("remove-image", 0usize)).visible());
    })
    .unwrap();
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        thread.send("send waiting image".into(), cx)
    });
    queue_layout::settle(&f, cx);
    assert!(
        f.commands.prompts.lock().unwrap()[0]
            .content
            .contains(&prompt_image().content())
    );
}

#[gpui_kit::test]
fn switching_chat_cancels_a_selection_waiting_for_a_decoder(cx: &mut TestAppContext) {
    let codec = image_codec();
    let images = crate::ImageDeps::new(codec.clone(), codec.clone());
    let f = fixture_with_width(cx, 26., workspace_resolver(), images.clone());
    f.connector.support_images();
    new_chat(&f, cx);
    let permits = (0..4)
        .map(|_| images.admit_work().unwrap())
        .collect::<Vec<_>>();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("waiting.png");
    std::fs::write(&path, image_bytes()).unwrap();
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click("agent-attach-files", cx)
    })
    .unwrap();
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    queue_layout::settle(&f, cx);
    new_chat(&f, cx);
    drop(permits);
    queue_layout::settle(&f, cx);
    assert!(codec.requests().is_empty());
    cx.update_window(f.handle, |_, window, _| {
        assert!(window.try_find("agent-error").is_none());
        assert!(window.try_find(("remove-image", 0usize)).is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn an_inline_picture_stays_between_the_same_words_in_the_prompt_and_history(
    cx: &mut TestAppContext,
) {
    use nocterm_ai::thread::Entry;
    let f = fixture(cx);
    f.connector.support_images();
    new_chat(&f, cx);
    set_input(&f, "猫🙂!", cx);
    cx.simulate_keystrokes(f.handle, "left");
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(image_bytes(), cx));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        assert!(window.find(("composer-image", 0usize)).visible());
        assert_eq!(f.panel.read(cx).composer_text(cx).as_ref(), "猫🙂\u{fffc}!");
        window.input("после", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    let expected = vec![
        Content::text("猫🙂"),
        prompt_image().content(),
        Content::text("после!"),
    ];
    assert!(
        f.commands.prompts.lock().unwrap()[0]
            .content
            .ends_with(&expected)
    );
    complete_active(&f, cx);
    assert!(
        matches!(&f.repository.chats()[0].entries[0], Entry::User(parts) if parts == &expected)
    );
}

#[gpui_kit::test]
fn removing_and_undoing_an_inline_chip_recovers_its_original(cx: &mut TestAppContext) {
    let f = fixture(cx);
    f.connector.support_images();
    new_chat(&f, cx);
    set_input(&f, "🐈", cx);
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(image_bytes(), cx));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click(("remove-image", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let panel = f.panel.read(cx);
        assert!(
            panel
                .current()
                .unwrap()
                .read(cx)
                .composer()
                .images()
                .is_empty()
        );
        assert_eq!(panel.composer_text(cx).as_ref(), "🐈");
    });
    cx.simulate_keystrokes(f.handle, "ctrl-z");
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        assert!(window.find(("composer-image", 0usize)).visible());
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(
        f.commands.prompts.lock().unwrap()[0]
            .content
            .ends_with(&[Content::text("🐈"), prompt_image().content()])
    );
    complete_active(&f, cx);
}

#[gpui_kit::test]
fn editing_a_queued_picture_keeps_its_position_and_restores_the_original_draft(
    cx: &mut TestAppContext,
) {
    let f = fixture(cx);
    f.connector.support_images();
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| thread.send("active".into(), cx));
    cx.run_until_parked();
    set_input(&f, "AB", cx);
    cx.simulate_keystrokes(f.handle, "left");
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(image_bytes(), cx));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| window.press("enter", cx))
        .unwrap();
    cx.run_until_parked();
    set_input(&f, "draft", cx);
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(image_bytes(), cx));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.click("queue-edit-first", cx)
    })
    .unwrap();
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        assert_eq!(f.panel.read(cx).composer_text(cx).as_ref(), "A\u{fffc}B");
        assert!(window.find(("composer-image", 0usize)).visible());
        window.press("end", cx);
        window.input("C", cx);
        window.press("enter", cx);
    })
    .unwrap();
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        assert_eq!(f.panel.read(cx).composer_text(cx).as_ref(), "draft\u{fffc}");
        assert!(window.find(("composer-image", 0usize)).visible());
    })
    .unwrap();
    complete_active(&f, cx);
    assert!(f.commands.prompts.lock().unwrap()[1].content.ends_with(&[
        Content::text("A"),
        prompt_image().content(),
        Content::text("BC")
    ]));
    complete_active(&f, cx);
}

#[gpui_kit::test]
fn typing_before_decode_completes_keeps_the_image_at_the_paste_position(cx: &mut TestAppContext) {
    let f = fixture(cx);
    f.connector.support_images();
    new_chat(&f, cx);
    set_input(&f, "first", cx);
    let (release, wait) = oneshot::channel();
    f.panel.update(cx, |panel, cx| {
        panel.prepare_images(
            async move {
                wait.await.unwrap();
                Ok(vec![prompt_image()].into())
            },
            cx,
        );
    });
    cx.update_window(f.handle, |_, window, cx| window.input("second", cx))
        .unwrap();
    release.send(()).unwrap();
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.input("!", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(f.commands.prompts.lock().unwrap()[0].content.ends_with(&[
        Content::text("first"),
        prompt_image().content(),
        Content::text("second!")
    ]));
    complete_active(&f, cx);
}

#[gpui_kit::test]
fn inserting_before_an_existing_picture_reorders_the_originals_by_caret_position(
    cx: &mut TestAppContext,
) {
    for width in [18., 40.] {
        verify_picture_positions(width, cx);
    }
}

fn verify_picture_positions(width: f32, cx: &mut TestAppContext) {
    use nocterm_ai::images::PromptImage;

    let codec = image_codec();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("second.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    let second = std::fs::read(path).unwrap();
    image_fixtures::supply_small_png(&codec, &second);
    let expected = PromptImage::validate(second.clone(), codec.as_ref())
        .unwrap()
        .content();
    let f = fixture_with_width(
        cx,
        width,
        workspace_resolver(),
        crate::ImageDeps::new(codec.clone(), codec),
    );
    f.connector.support_images();
    new_chat(&f, cx);
    set_input(&f, "middle", cx);
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(image_bytes(), cx));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| window.press("ctrl-home", cx))
        .unwrap();
    f.panel
        .update(cx, |panel, cx| panel.add_image_bytes(second, cx));
    queue_layout::settle(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        assert_eq!(
            f.panel.read(cx).composer_text(cx).as_ref(),
            "\u{fffc}middle\u{fffc}"
        );
        let first = window.find(("composer-image", 0usize)).bounds();
        let last = window.find(("composer-image", 1usize)).bounds();
        let composer = window.find("agent-composer").bounds();
        assert!(composer.contains(&first.center()) && composer.contains(&last.center()));
        let same_row = first.top() == last.top();
        if width == 40. || same_row {
            assert!(
                same_row && first.right() < last.left(),
                "{composer:?} {first:?} {last:?}"
            );
        } else {
            assert!(first.bottom() <= last.top());
        }
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert!(f.commands.prompts.lock().unwrap()[0].content.ends_with(&[
        expected,
        Content::text("middle"),
        prompt_image().content()
    ]));
    complete_active(&f, cx);
}
