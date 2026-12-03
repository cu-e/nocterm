// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::*;
use itertools::Either;

#[cfg(target_os = "linux")]
#[derive(Default)]
pub(super) enum RepeatedDraw {
    #[default]
    Pending,
    Streaming,
    Prepared {
        batches: Vec<PrimitiveBatch>,
        pages: SmallVec<[AtlasTextureId; 8]>,
    },
}

#[cfg(target_os = "linux")]
impl RepeatedDraw {
    const MAX_BATCHES: usize = 64;

    fn prepare(&mut self, scene: &Scene) {
        if matches!(self, Self::Pending) {
            *self = Self::collect(scene).unwrap_or(Self::Streaming);
        }
    }

    fn collect(scene: &Scene) -> Option<Self> {
        let mut batches = Vec::with_capacity(32);
        let mut pages = SmallVec::new();
        for batch in scene.batches() {
            if batches.len() == Self::MAX_BATCHES {
                return None;
            }
            if let PrimitiveBatch::MonochromeSprites { texture_id, .. }
            | PrimitiveBatch::SubpixelSprites { texture_id, .. }
            | PrimitiveBatch::PolychromeSprites { texture_id, .. } = &batch
                && !pages.contains(texture_id)
            {
                if pages.len() == pages.inline_size() {
                    return None;
                }
                pages.push(*texture_id);
            }
            batches.push(batch);
        }
        Some(Self::Prepared { batches, pages })
    }
}

impl WgpuRendererCore {
    pub(super) fn render_frame(
        &mut self,
        scene: &Scene,
        target_view: &wgpu::TextureView,
        size: Size<DevicePixels>,
        premultiplied_alpha: bool,
        clear_color: wgpu::Color,
    ) -> Result<wgpu::SubmissionIndex> {
        anyhow::ensure!(
            size.width.0 > 0 && size.height.0 > 0,
            "invalid render target size: {size:?}"
        );
        anyhow::ensure!(
            size.width.0 as u32 <= self.max_texture_size
                && size.height.0 as u32 <= self.max_texture_size,
            "render target size {size:?} exceeds maximum texture dimension {}",
            self.max_texture_size
        );

        self.atlas.before_frame();
        self.render_frame_prepared(
            scene,
            target_view,
            size,
            premultiplied_alpha,
            clear_color,
            None,
            None,
        )
    }

    pub(super) fn render_frame_prepared(
        &mut self,
        scene: &Scene,
        target_view: &wgpu::TextureView,
        size: Size<DevicePixels>,
        premultiplied_alpha: bool,
        clear_color: wgpu::Color,
        partial: Option<gpui::SceneDamageRect>,
        presentation: Option<&wgpu::Texture>,
    ) -> Result<wgpu::SubmissionIndex> {
        let path_region = (!scene.paths.is_empty()).then(|| self.prepare_path_region(scene, size));

        let gamma_params = GammaParams {
            gamma_ratios: self.rendering_params.gamma_ratios,
            grayscale_enhanced_contrast: self.rendering_params.grayscale_enhanced_contrast,
            subpixel_enhanced_contrast: self.rendering_params.subpixel_enhanced_contrast,
            is_bgr: self.is_bgr as u32,
            _pad: 0,
        };
        self.resources.uniforms.prepare(
            &self.resources.queue,
            size,
            premultiplied_alpha,
            path_region,
            gamma_params,
        );

        self.record_frame(scene, target_view, clear_color, partial, presentation)
            .inspect_err(|_| {
                // Queue writes are staged before encoding; flush them even if the frame fails.
                self.resources.queue.submit(std::iter::empty());
            })
    }

    pub(super) fn record_frame(
        &mut self,
        scene: &Scene,
        frame_view: &wgpu::TextureView,
        clear_color: wgpu::Color,
        partial: Option<gpui::SceneDamageRect>,
        presentation: Option<&wgpu::Texture>,
    ) -> Result<wgpu::SubmissionIndex> {
        let resources = &mut self.resources;
        let sample = resources.timings.as_mut().is_some_and(|timings| {
            timings.begin(&resources.device, resources.queue.get_timestamp_period())
        });
        #[cfg(target_os = "linux")]
        let scene_id = scene
            .window_scene_id()
            .filter(|_| scene.paths.is_empty() && !self.uses_webgl_instance_data);
        #[cfg(target_os = "linux")]
        let starting_capacity = self.instance_data_capacity;
        // Remove the previous submission before staging new data. A failed
        // frame can flush partial writes and must not leave reusable bindings.
        #[cfg(target_os = "linux")]
        let (reusable, mut repeated_draw) = self
            .submitted_instance_bindings
            .take()
            .filter(|previous| Some(previous.scene) == scene_id)
            .map(|previous| (Some(previous.bindings), previous.draw))
            .unwrap_or_default();
        #[cfg(not(target_os = "linux"))]
        let reusable = None;
        let mut instance_offset = 0;
        let instance_bindings = if let Some(bindings) = reusable {
            #[cfg(target_os = "linux")]
            repeated_draw.prepare(scene);
            bindings
        } else {
            self.write_instances(scene, &mut instance_offset).with_context(|| {
                format!(
                    "scene too large: {} paths, {} shadows, {} quads, {} underlines, {} monochrome sprites, {} subpixel sprites, {} polychrome sprites",
                    scene.paths.len(),
                    scene.shadows.len(),
                    scene.quads.len(),
                    scene.underlines.len(),
                    scene.monochrome_sprites.len(),
                    scene.subpixel_sprites.len(),
                    scene.polychrome_sprites.len(),
                )
            })?
        };
        let discovered_pages;
        #[cfg(target_os = "linux")]
        let prepared = match &repeated_draw {
            RepeatedDraw::Prepared { batches, pages } => {
                Some((batches.as_slice(), pages.as_slice()))
            }
            _ => None,
        };
        #[cfg(not(target_os = "linux"))]
        let prepared: Option<(&[PrimitiveBatch], &[AtlasTextureId])> = None;
        let (mut batches, pages) = match prepared {
            Some((batches, pages)) => (Either::Left(batches.iter()), pages),
            None => {
                discovered_pages = sprite_texture_ids(scene);
                (Either::Right(scene.batches()), discovered_pages.as_slice())
            }
        };
        self.prepare_texture_bind_groups(pages);

        let mut encoder =
            self.resources()
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("main_encoder"),
                });

        if sample {
            self.resources
                .timings
                .as_ref()
                .unwrap()
                .mark(&mut encoder, 0);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: frame_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if partial.is_some() {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(clear_color)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });

            #[cfg(target_os = "linux")]
            if let Some(rect) = partial {
                self.clear_damage(&mut pass, rect, clear_color);
            }
            loop {
                let streamed;
                let batch = match &mut batches {
                    Either::Left(prepared) => prepared.next(),
                    Either::Right(stream) => {
                        streamed = stream.next();
                        streamed.as_ref()
                    }
                };
                let Some(batch) = batch else { break };
                if partial.is_some_and(|rect| !rect.intersects_batch(scene, batch)) {
                    continue;
                }
                match batch {
                    PrimitiveBatch::Quads(range) => self.draw_instances(
                        instance_bindings
                            .quads
                            .as_ref()
                            .expect("primitive batch without instances"),
                        &self.resources().pipelines.quads,
                        instance_range(range.clone()),
                        &mut pass,
                    ),
                    PrimitiveBatch::Shadows(range) => self.draw_instances(
                        instance_bindings
                            .shadows
                            .as_ref()
                            .expect("primitive batch without instances"),
                        &self.resources().pipelines.shadows,
                        instance_range(range.clone()),
                        &mut pass,
                    ),
                    PrimitiveBatch::Paths(range) => {
                        let paths = &scene.paths[range.clone()];
                        if paths.is_empty() {
                            continue;
                        }

                        drop(pass);
                        let rasterized = self.draw_paths_to_intermediate(
                            &mut encoder,
                            paths,
                            &mut instance_offset,
                        )?;

                        pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("main_pass_continued"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: frame_view,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Load,
                                    store: wgpu::StoreOp::Store,
                                },
                                depth_slice: None,
                            })],
                            depth_stencil_attachment: None,
                            ..Default::default()
                        });

                        if let Some(rect) = partial {
                            pass.set_scissor_rect(
                                rect.left,
                                rect.top,
                                rect.right - rect.left,
                                rect.bottom - rect.top,
                            );
                        }
                        if rasterized {
                            self.draw_paths_from_intermediate(
                                paths,
                                &mut instance_offset,
                                &mut pass,
                            )?;
                        }
                    }
                    PrimitiveBatch::Underlines(range) => self.draw_instances(
                        instance_bindings
                            .underlines
                            .as_ref()
                            .expect("primitive batch without instances"),
                        &self.resources().pipelines.underlines,
                        instance_range(range.clone()),
                        &mut pass,
                    ),
                    PrimitiveBatch::MonochromeSprites { texture_id, range } => {
                        self.draw_sprites(
                            instance_bindings
                                .monochrome_sprites
                                .as_ref()
                                .expect("primitive batch without instances"),
                            *texture_id,
                            &self.resources().pipelines.mono_sprites,
                            instance_range(range.clone()),
                            &mut pass,
                        )?;
                    }
                    PrimitiveBatch::SubpixelSprites { texture_id, range } => {
                        let resources = self.resources();
                        self.draw_sprites(
                            instance_bindings
                                .subpixel_sprites
                                .as_ref()
                                .expect("primitive batch without instances"),
                            *texture_id,
                            resources
                                .pipelines
                                .subpixel_sprites
                                .as_ref()
                                .unwrap_or(&resources.pipelines.mono_sprites),
                            instance_range(range.clone()),
                            &mut pass,
                        )?;
                    }
                    PrimitiveBatch::PolychromeSprites { texture_id, range } => {
                        self.draw_sprites(
                            instance_bindings
                                .polychrome_sprites
                                .as_ref()
                                .expect("primitive batch without instances"),
                            *texture_id,
                            &self.resources().pipelines.poly_sprites,
                            instance_range(range.clone()),
                            &mut pass,
                        )?;
                    }
                    // Surfaces are macOS-only for video playback and are not
                    // implemented by the WGPU renderer.
                    PrimitiveBatch::Surfaces(_surfaces) => {}
                }
            }
        }

        if sample {
            self.resources
                .timings
                .as_ref()
                .unwrap()
                .mark(&mut encoder, 1);
        }
        #[cfg(target_os = "linux")]
        if let Some(destination) = presentation {
            self.encode_present_copy(&mut encoder, destination)?;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = presentation;
        if sample {
            let timings = self.resources.timings.as_ref().unwrap();
            timings.mark(&mut encoder, 2);
            timings.resolve(&mut encoder);
        }
        let submission = self.resources.queue.submit([encoder.finish()]);
        #[cfg(target_os = "linux")]
        if let Some(scene) = scene_id.filter(|_| starting_capacity == self.instance_data_capacity) {
            // On growth the first bindings can still refer to the previous
            // buffer. Leave that generation to this submission's lifetime.
            self.submitted_instance_bindings = Some(SubmittedInstanceBindings {
                scene,
                bindings: instance_bindings,
                draw: repeated_draw,
            });
        }
        if sample {
            self.resources.timings.as_mut().unwrap().submitted(
                if partial.is_some() { "partial" } else { "full" },
                presentation.is_some(),
            );
        }
        Ok(submission)
    }

    pub(super) fn create_texture_bind_group(
        &self,
        label: &str,
        texture_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let resources = self.resources();
        resources
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &resources.bind_group_layouts.texture,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&resources.atlas_sampler),
                    },
                ],
            })
    }

    fn prepare_texture_bind_groups(&mut self, texture_ids: &[AtlasTextureId]) {
        self.resources_mut()
            .atlas_texture_bind_groups
            .retain(|texture_id, _| texture_ids.contains(texture_id));

        for &texture_id in texture_ids {
            let Some(texture_info) = self.atlas.get_texture_info(texture_id) else {
                self.resources_mut()
                    .atlas_texture_bind_groups
                    .remove(&texture_id);
                continue;
            };
            let is_current = self
                .resources()
                .atlas_texture_bind_groups
                .get(&texture_id)
                .is_some_and(|cached| cached.texture_generation == texture_info.generation);
            if is_current {
                continue;
            }

            let bind_group =
                self.create_texture_bind_group("atlas_texture_bind_group", &texture_info.view);
            self.resources_mut().atlas_texture_bind_groups.insert(
                texture_id,
                CachedTextureBindGroup {
                    texture_generation: texture_info.generation,
                    bind_group,
                },
            );
        }
    }

    pub(super) fn draw_instances(
        &self,
        instances: &InstanceBinding,
        pipeline: &wgpu::RenderPipeline,
        range: Range<u32>,
        pass: &mut wgpu::RenderPass<'_>,
    ) {
        if range.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, self.resources().uniforms.main_binding(), &[]);
        pass.set_bind_group(1, &instances.bind_group, &[]);
        pass.draw(
            0..4,
            instances.first_instance + range.start..instances.first_instance + range.end,
        );
    }

    pub(super) fn draw_sprites(
        &self,
        sprite_instances: &InstanceBinding,
        texture_id: AtlasTextureId,
        pipeline: &wgpu::RenderPipeline,
        range: Range<u32>,
        pass: &mut wgpu::RenderPass<'_>,
    ) -> Result<()> {
        if range.is_empty() {
            return Ok(());
        }
        let resources = self.resources();
        // The atlas has released this texture; the batch belongs to a stale
        // paint that will be replaced once its view re-renders.
        let Some(texture) = resources.atlas_texture_bind_groups.get(&texture_id) else {
            return Ok(());
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, resources.uniforms.main_binding(), &[]);
        pass.set_bind_group(1, &sprite_instances.bind_group, &[]);
        pass.set_bind_group(2, &texture.bind_group, &[]);
        pass.draw(
            0..4,
            sprite_instances.first_instance + range.start
                ..sprite_instances.first_instance + range.end,
        );
        Ok(())
    }

    pub(super) unsafe fn instance_bytes<T>(instances: &[T]) -> &[u8] {
        unsafe {
            std::slice::from_raw_parts(
                instances.as_ptr() as *const u8,
                std::mem::size_of_val(instances),
            )
        }
    }
}

fn sprite_texture_ids(scene: &Scene) -> SmallVec<[AtlasTextureId; 8]> {
    fn collect(
        ids: &mut SmallVec<[AtlasTextureId; 8]>,
        textures: impl Iterator<Item = AtlasTextureId>,
    ) {
        let mut previous = None;
        for id in textures {
            if previous == Some(id) {
                continue;
            }
            if !ids.contains(&id) {
                ids.push(id);
            }
            previous = Some(id);
        }
    }

    // Binding preparation needs the page set. The draw pass merges paint order.
    let mut ids = SmallVec::new();
    collect(
        &mut ids,
        scene
            .monochrome_sprites
            .iter()
            .map(|sprite| sprite.tile.texture_id),
    );
    collect(
        &mut ids,
        scene
            .subpixel_sprites
            .iter()
            .map(|sprite| sprite.tile.texture_id),
    );
    collect(
        &mut ids,
        scene
            .polychrome_sprites
            .iter()
            .map(|sprite| sprite.tile.texture_id),
    );
    ids
}
