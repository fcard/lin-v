use std::sync::{Arc, Mutex};
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use byteorder::{LittleEndian, WriteBytesExt};

use winit::{
  event::{Event, WindowEvent},
  event_loop::{ControlFlow, EventLoop},
  window::{Window, WindowBuilder},
};

use image::{
  RgbaImage, Rgba
};

struct State<'window> {
  original_width: u32,
  original_height: u32,
  surface: wgpu::Surface<'window>,
  device: wgpu::Device,
  queue: wgpu::Queue,
  config: wgpu::SurfaceConfiguration,
  size: winit::dpi::PhysicalSize<u32>,
  window: Arc<Window>,
  graphics_memory: Arc<Mutex<Vec<i32>>>,
  render_pipeline: wgpu::RenderPipeline,
  vertex_buffer: wgpu::Buffer,
  num_vertices: u32,
  index_buffer: wgpu::Buffer, 
  num_indices: u32,
  diffuse_bind_group: wgpu::BindGroup,
  diffuse_texture: wgpu::Texture,
  texture_size: wgpu::Extent3d,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct Vertex {
  position: [f32; 3],
  tex_coords: [f32; 2],
}
 
const VERTICES: &[Vertex] = &[
  Vertex { position: [-1.0, -1.0, 0.0], tex_coords: [0.0, 1.0], },
  Vertex { position: [1.0, -1.0, 0.0], tex_coords: [1.0, 1.0], },
  Vertex { position: [1.0, 1.0, 0.0], tex_coords: [1.0, 0.0], },
  Vertex { position: [-1.0, 1.0, 0.0], tex_coords: [0.0, 0.0], },
];

const INDICES: &[u16] = &[
  0, 1, 3,
  1, 2, 3,
];

const SHADER: &str = r#"

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) tex_coords: vec2<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) tex_coords: vec2<f32>,
}

@vertex
fn vs_main(
    model: VertexInput,
) -> VertexOutput {
    var out: VertexOutput;
    out.tex_coords = model.tex_coords;
    out.clip_position = vec4<f32>(model.position, 1.0);
    return out;
}

@group(0) @binding(0)
var t_diffuse: texture_2d<f32>;
@group(0) @binding(1)
var s_diffuse: sampler;

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
  return textureSample(t_diffuse, s_diffuse, in.tex_coords);
}
"#;

impl Vertex {
  fn desc() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
      array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
      step_mode: wgpu::VertexStepMode::Vertex,
      attributes: &[
        wgpu::VertexAttribute {
          offset: 0,
          shader_location: 0,
          format: wgpu::VertexFormat::Float32x3,
        },
        wgpu::VertexAttribute {
          offset: std::mem::size_of::<[f32; 3]>() as wgpu::BufferAddress,
          shader_location: 1,
          format: wgpu::VertexFormat::Float32x2,
        },
      ],
    }
  }
}


impl<'window> State<'window> {
  async fn new(original_width: u32, original_height: u32, window: Arc<Window>, graphics_memory: Arc<Mutex<Vec<i32>>>) -> State<'window> {
    let size = window.inner_size();

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });

    let surface = instance.create_surface(window.clone()).unwrap();

    let adapter = instance
      .request_adapter(&wgpu::RequestAdapterOptions {
          power_preference: wgpu::PowerPreference::default(),
          compatible_surface: Some(&surface),
          force_fallback_adapter: false,
      })
      .await
      .unwrap();

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
          label: None, 
          required_features: wgpu::Features::empty(),
          required_limits: wgpu::Limits::default(),
          memory_hints: wgpu::MemoryHints::default(),
          experimental_features: wgpu::ExperimentalFeatures::disabled(),
          trace: wgpu::Trace::Off,
    }).await.unwrap();

    let surface_caps = surface.get_capabilities(&adapter);
    let surface_format = surface_caps
        .formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(surface_caps.formats[0]);

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: surface_format,
        width: size.width,
        height: size.height,
        present_mode: surface_caps.present_modes[0],
        alpha_mode: surface_caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };

    let texture_size = wgpu::Extent3d {
      width: original_width,
      height: original_height,
      depth_or_array_layers: 1,
    };

    let diffuse_texture = device.create_texture(
      &wgpu::TextureDescriptor {
        size: texture_size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        label: Some("diffuse_texture"),
        view_formats: &[],
      }
    );

    let diffuse_texture_view = diffuse_texture.create_view(&wgpu::TextureViewDescriptor::default());
    let diffuse_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
      address_mode_u: wgpu::AddressMode::ClampToEdge,
      address_mode_v: wgpu::AddressMode::ClampToEdge,
      address_mode_w: wgpu::AddressMode::ClampToEdge,
      mag_filter: wgpu::FilterMode::Linear,
      min_filter: wgpu::FilterMode::Nearest,
      mipmap_filter: wgpu::MipmapFilterMode::Nearest,
      ..Default::default()
    });

    let texture_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
          entries: &[
            wgpu::BindGroupLayoutEntry {
              binding: 0,
              visibility: wgpu::ShaderStages::FRAGMENT,
              ty: wgpu::BindingType::Texture {
                multisampled: false,
                view_dimension: wgpu::TextureViewDimension::D2,
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
              },
              count: None,
            },
            wgpu::BindGroupLayoutEntry {
              binding: 1,
              visibility: wgpu::ShaderStages::FRAGMENT,
              ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
              count: None,
            },
          ],
          label: Some("texture_bind_group_layout"),
        });

    let diffuse_bind_group = device.create_bind_group(
        &wgpu::BindGroupDescriptor {
          layout: &texture_bind_group_layout,
          entries: &[
            wgpu::BindGroupEntry {
              binding: 0,
              resource: wgpu::BindingResource::TextureView(&diffuse_texture_view),
            },
            wgpu::BindGroupEntry {
              binding: 1,
              resource: wgpu::BindingResource::Sampler(&diffuse_sampler),
            }
          ],
          label: Some("diffuse_bind_group"),
        }
      ); 

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
      label: Some("Shader"),
      source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });

    let render_pipeline_layout = device.create_pipeline_layout(
        &wgpu::PipelineLayoutDescriptor {
          label: Some("Render Pipeline Layout"),
          bind_group_layouts: &[Some(&texture_bind_group_layout)], // NEW!
          immediate_size: 0,
        }
      );

    let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
      label: Some("Render Pipeline"),
      layout: Some(&render_pipeline_layout),
      vertex: wgpu::VertexState {
          module: &shader,
          entry_point: Some("vs_main"),
          compilation_options: wgpu::PipelineCompilationOptions::default(),
          buffers: &[Vertex::desc()],
      },
      fragment: Some(wgpu::FragmentState {
          module: &shader,
          entry_point: Some("fs_main"),
          compilation_options: wgpu::PipelineCompilationOptions::default(),
          targets: &[Some(wgpu::ColorTargetState {
            format: config.format,
            blend: Some(wgpu::BlendState::REPLACE),
            write_mask: wgpu::ColorWrites::ALL,
        })],
      }),
      primitive: wgpu::PrimitiveState {
        topology: wgpu::PrimitiveTopology::TriangleList,
        strip_index_format: None,
        front_face: wgpu::FrontFace::Ccw,
        cull_mode: Some(wgpu::Face::Back),
        polygon_mode: wgpu::PolygonMode::Fill,
        unclipped_depth: false,
        conservative: false,
      },
      depth_stencil: None,
      multisample: wgpu::MultisampleState { count: 1, mask: !0, alpha_to_coverage_enabled: false },
      multiview_mask: None,
      cache: None,
    }); 

    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
      label: Some("Vertex Buffer"),
      contents: bytemuck::cast_slice(VERTICES),
      usage: wgpu::BufferUsages::VERTEX,
    });

    let index_buffer = device.create_buffer_init(
      &wgpu::util::BufferInitDescriptor {
        label: Some("Index Buffer"),
        contents: bytemuck::cast_slice(INDICES),
        usage: wgpu::BufferUsages::INDEX,
      }
    );


    surface.configure(&device, &config); // apply the configuration

    let num_indices = INDICES.len() as u32;
    let num_vertices = VERTICES.len() as u32;
    return State {
      original_width,
      original_height,
      surface,
      device,
      queue,
      config,
      size,
      window,
      graphics_memory,
      render_pipeline,
      vertex_buffer,
      num_vertices,
      index_buffer,
      num_indices,
      diffuse_bind_group,
      diffuse_texture,
      texture_size,
    };
  }

  fn update_graphics(&mut self) {
    let mut diffuse_pixels: Vec<u8> = Vec::new();
    {
      let mem = self.graphics_memory.lock().unwrap();
      for value in (*mem).iter().skip(0x1000/4) {
        diffuse_pixels.write_u32::<LittleEndian>(*value as u32);
      }
    }

    let diffuse_rgba = RgbaImage::from_raw(self.original_width, self.original_height, diffuse_pixels).unwrap();

    self.queue.write_texture(
      wgpu::TexelCopyTextureInfo {
        texture: &self.diffuse_texture,
        mip_level: 0,
        origin: wgpu::Origin3d::ZERO,
        aspect: wgpu::TextureAspect::All,
      },
      &diffuse_rgba,
      wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(4 * self.original_width),
        rows_per_image: Some(self.original_height),
      },
      self.texture_size,
    );
  }

  fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>) {
    if new_size.width > 0 && new_size.height > 0 {
       let keep_aspect_ratio = self.graphics_memory.lock().unwrap()[1];
       if keep_aspect_ratio == 1 {
         let original_aspect_ratio = (self.original_width as f32) / (self.original_height as f32);
         let new_aspect_ratio = (new_size.width as f32) / (new_size.height as f32);
         if original_aspect_ratio != new_aspect_ratio {
           let new_vertices;
           if original_aspect_ratio < new_aspect_ratio {
             let d = new_aspect_ratio/original_aspect_ratio;
             new_vertices = [
               Vertex { position: [-1.0/d, -1.0, 0.0], tex_coords: [0.0, 1.0], },
               Vertex { position: [1.0/d, -1.0, 0.0],  tex_coords: [1.0, 1.0], },
               Vertex { position: [1.0/d, 1.0, 0.0],   tex_coords: [1.0, 0.0], },
               Vertex { position: [-1.0/d, 1.0, 0.0],  tex_coords: [0.0, 0.0], },
             ];
           } else {
             let d = original_aspect_ratio/new_aspect_ratio;
             new_vertices = [
               Vertex { position: [-1.0, -1.0/d, 0.0], tex_coords: [0.0, 1.0], },
               Vertex { position: [1.0, -1.0/d, 0.0],  tex_coords: [1.0, 1.0], },
               Vertex { position: [1.0, 1.0/d, 0.0],   tex_coords: [1.0, 0.0], },
               Vertex { position: [-1.0, 1.0/d, 0.0],  tex_coords: [0.0, 0.0], },
             ];
           }
           self.vertex_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
             label: Some("Vertex Buffer"),
             contents: bytemuck::cast_slice(&new_vertices),
             usage: wgpu::BufferUsages::VERTEX,
           });
         } else {
           self.vertex_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
             label: Some("Vertex Buffer"),
             contents: bytemuck::cast_slice(VERTICES),
             usage: wgpu::BufferUsages::VERTEX,
           });
         }
       }

       self.size = new_size;
       self.config.width = new_size.width;
       self.config.height = new_size.height;
       self.surface.configure(&self.device, &self.config); // re-apply at the new size
     }
  }

  fn render(&mut self) {
    let output = match self.surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(texture)
        | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
        wgpu::CurrentSurfaceTexture::Timeout
        | wgpu::CurrentSurfaceTexture::Occluded => return,
        wgpu::CurrentSurfaceTexture::Outdated
        | wgpu::CurrentSurfaceTexture::Lost => {
            self.surface.configure(&self.device, &self.config);
            return;
        }
        wgpu::CurrentSurfaceTexture::Validation => return,
    };
    let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());

    let mut encoder = self.device.create_command_encoder(
      &wgpu::CommandEncoderDescriptor { label: Some("Render Encoder") }
    );

    {
      let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Render Pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
          view: &view,
          resolve_target: None,
          ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.1, g: 0.2, b: 0.3, a: 1.0 }),
            store: wgpu::StoreOp::Store,
          },
          depth_slice: None,
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: None,
        multiview_mask: None,
      });

      render_pass.set_pipeline(&self.render_pipeline);
      render_pass.set_bind_group(0, &self.diffuse_bind_group, &[]); // NEW!
      render_pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
      render_pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);

      render_pass.draw_indexed(0..self.num_indices, 0, 0..1);
    }

    self.queue.submit(std::iter::once(encoder.finish()));
    output.present();
  }
}

pub async fn graphics_main(w: u32, h: u32, scale: u32, graphics_memory: Arc<Mutex<Vec<i32>>>) {
  let event_loop = EventLoop::new().unwrap();

  env_logger::init();
  event_loop.set_control_flow(ControlFlow::Poll);
  let window = Arc::new(
      WindowBuilder::new()
        .with_title("LIN-V")
        .with_inner_size(winit::dpi::LogicalSize::new((w*scale)/1000, (h*scale)/1000))
        .build(&event_loop)
        .unwrap());

  let mut state = pollster::block_on(State::new(w, h, window.clone(), Arc::clone(&graphics_memory)));

  event_loop.run(move |event, elwt| match event {
    Event::WindowEvent { event, window_id } if window_id == state.window.id() => {
      match event {
        WindowEvent::CloseRequested => {
          {
            let mut gm = graphics_memory.lock().unwrap();
            gm[0] = 0;
          }
          elwt.exit();
        }
        WindowEvent::Resized(physical_size) => state.resize(physical_size),
        WindowEvent::RedrawRequested => state.render(),
        _ => {}
      }
    }
    Event::AboutToWait => {
      let window_is_open;
      {
        let gm = graphics_memory.lock().unwrap();
        window_is_open = gm[0];
      }
      if window_is_open == 1 {
        state.update_graphics();
        state.window.request_redraw();
      } else {
        elwt.exit();
      }
    }
    _ => {}
  }).unwrap();
}
