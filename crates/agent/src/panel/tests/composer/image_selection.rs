use super::super::*;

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
