use std::collections::HashSet;
use std::sync::{Arc, Mutex, mpsc::Sender};
use std::thread::sleep;
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use byteorder::{LittleEndian, WriteBytesExt};
use std::time::{Duration, Instant};

use winit::{
  event::{Event, WindowEvent, KeyEvent, MouseButton},
  event_loop::{ControlFlow, EventLoop, ActiveEventLoop},
  window::{Window, WindowId},
  keyboard::{PhysicalKey, KeyCode},
  application::ApplicationHandler,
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
      mag_filter: wgpu::FilterMode::Nearest,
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

fn get_num_from_key(k: KeyCode) -> usize {
  use KeyCode::*;
  match k {
    Backquote => 0,
    Backslash => 1,
    BracketLeft => 2,
    BracketRight => 3,
    Comma => 4,
    Digit0 => 5,
    Digit1 => 6,
    Digit2 => 7,
    Digit3 => 8,
    Digit4 => 9,
    Digit5 => 10,
    Digit6 => 11,
    Digit7 => 12,
    Digit8 => 13,
    Digit9 => 14,
    Equal => 15,
    IntlBackslash => 16,
    IntlRo => 17,
    IntlYen => 18,
    KeyA => 19,
    KeyB => 20,
    KeyC => 21,
    KeyD => 22,
    KeyE => 23,
    KeyF => 24,
    KeyG => 25,
    KeyH => 26,
    KeyI => 27,
    KeyJ => 28,
    KeyK => 29,
    KeyL => 30,
    KeyM => 31,
    KeyN => 32,
    KeyO => 33,
    KeyP => 34,
    KeyQ => 35,
    KeyR => 36,
    KeyS => 37,
    KeyT => 38,
    KeyU => 39,
    KeyV => 40,
    KeyW => 41,
    KeyX => 42,
    KeyY => 43,
    KeyZ => 44,
    Minus => 45,
    Period => 46,
    Quote => 47,
    Semicolon => 48,
    Slash => 49,
    AltLeft => 50,
    AltRight => 51,
    Backspace => 52,
    CapsLock => 53,
    ContextMenu => 54,
    ControlLeft => 55,
    ControlRight => 56,
    Enter => 57,
    SuperLeft => 58,
    SuperRight => 59,
    ShiftLeft => 60,
    ShiftRight => 61,
    Space => 62,
    Tab => 63,
    Convert => 64,
    KanaMode => 65,
    Lang1 => 66,
    Lang2 => 67,
    Lang3 => 68,
    Lang4 => 69,
    Lang5 => 70,
    NonConvert => 71,
    Delete => 72,
    End => 73,
    Help => 74,
    Home => 75,
    Insert => 76,
    PageDown => 77,
    PageUp => 78,
    ArrowDown => 79,
    ArrowLeft => 80,
    ArrowRight => 81,
    ArrowUp => 82,
    NumLock => 83,
    Numpad0 => 84,
    Numpad1 => 85,
    Numpad2 => 86,
    Numpad3 => 87,
    Numpad4 => 88,
    Numpad5 => 89,
    Numpad6 => 90,
    Numpad7 => 91,
    Numpad8 => 92,
    Numpad9 => 93,
    NumpadAdd => 94,
    NumpadBackspace => 95,
    NumpadClear => 96,
    NumpadClearEntry => 97,
    NumpadComma => 98,
    NumpadDecimal => 99,
    NumpadDivide => 100,
    NumpadEnter => 101,
    NumpadEqual => 102,
    NumpadHash => 103,
    NumpadMemoryAdd => 104,
    NumpadMemoryClear => 105,
    NumpadMemoryRecall => 106,
    NumpadMemoryStore => 107,
    NumpadMemorySubtract => 108,
    NumpadMultiply => 109,
    NumpadParenLeft => 110,
    NumpadParenRight => 111,
    NumpadStar => 112,
    NumpadSubtract => 113,
    Escape => 114,
    Fn => 115,
    FnLock => 116,
    PrintScreen => 117,
    ScrollLock => 118,
    Pause => 119,
    BrowserBack => 120,
    BrowserFavorites => 121,
    BrowserForward => 122,
    BrowserHome => 123,
    BrowserRefresh => 124,
    BrowserSearch => 125,
    BrowserStop => 126,
    Eject => 127,
    LaunchApp1 => 128,
    LaunchApp2 => 129,
    LaunchMail => 130,
    MediaPlayPause => 131,
    MediaSelect => 132,
    MediaStop => 133,
    MediaTrackNext => 134,
    MediaTrackPrevious => 135,
    Power => 136,
    Sleep => 137,
    AudioVolumeDown => 138,
    AudioVolumeMute => 139,
    AudioVolumeUp => 140,
    WakeUp => 141,
    Meta => 142,
    Hyper => 143,
    Turbo => 144,
    Abort => 145,
    Resume => 146,
    Suspend => 147,
    Again => 148,
    Copy => 149,
    Cut => 150,
    Find => 151,
    Open => 152,
    Paste => 153,
    Props => 154,
    Select => 155,
    Undo => 156,
    Hiragana => 157,
    Katakana => 158,
    F1 => 159,
    F2 => 160,
    F3 => 161,
    F4 => 162,
    F5 => 163,
    F6 => 164,
    F7 => 165,
    F8 => 166,
    F9 => 167,
    F10 => 168,
    F11 => 169,
    F12 => 170,
    F13 => 171,
    F14 => 172,
    F15 => 173,
    F16 => 174,
    F17 => 175,
    F18 => 176,
    F19 => 177,
    F20 => 178,
    F21 => 179,
    F22 => 180,
    F23 => 181,
    F24 => 182,
    F25 => 183,
    F26 => 184,
    F27 => 185,
    F28 => 186,
    F29 => 187,
    F30 => 188,
    F31 => 189,
    F32 => 190,
    F33 => 191,
    F34 => 192,
    F35 => 193,
    _ => panic!("unknown key")
  }
}

struct App<'w> {
  w: u32,
  h: u32,
  scale: u32,
  state: Option<State<'w>>,
  pressed_keys: HashSet<usize>,
  target_time: Instant,
  graphics_memory: Arc<Mutex<Vec<i32>>>,
  ty: Sender<bool>,
}

impl<'w> ApplicationHandler for App<'w> {
  fn resumed(&mut self, event_loop: &ActiveEventLoop) {
    let window = Arc::new(
      event_loop.create_window(
        Window::default_attributes()
         .with_title("LIN-V")
         .with_inner_size(winit::dpi::LogicalSize::new((self.w*self.scale)/1000, (self.h*self.scale)/1000))
        ).unwrap());

    self.state = Some(pollster::block_on(State::new(self.w, self.h, window, Arc::clone(&self.graphics_memory))));
  }
  
  fn about_to_wait(&mut self, elwt: &ActiveEventLoop) {
    let window_is_open;
    {
      let mut gm = self.graphics_memory.lock().unwrap();
      window_is_open = gm[0];
    }
    if window_is_open == 0 {
      elwt.exit();
    }
  }

  fn window_event(&mut self, elwt: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
    if let Some(mut state) = self.state.as_mut() && window_id == state.window.id() {
      match event {
        WindowEvent::CloseRequested => {
          {
            let mut gm = self.graphics_memory.lock().unwrap();
            gm[0] = 0;
          }
          elwt.exit();
        }
        WindowEvent::KeyboardInput { event: KeyEvent { physical_key: PhysicalKey::Code(keycode), state: keystate, repeat: false, .. }, .. } => {
          let i = get_num_from_key(keycode) + 128;
          let mut gm = self.graphics_memory.lock().unwrap();
          if keystate.is_pressed() {
            self.pressed_keys.insert(i);
            gm[i] = 1;
          } else {
            self.pressed_keys.remove(&i);
            gm[i] = 0;
          }
        }

        WindowEvent::CursorMoved { position, .. } => {
          let mut gm = self.graphics_memory.lock().unwrap();
          gm[0x180] = position.x as i32;
          gm[0x181] = position.y as i32;
        }

        WindowEvent::MouseInput { state: bstate, button, .. } => {
          let mut gm = self.graphics_memory.lock().unwrap();
          match button {
            MouseButton::Left => {
              if bstate.is_pressed() {
                gm[0x186] = 1;
                gm[0x182] = gm[0x180];
                gm[0x183] = gm[0x181];
                self.pressed_keys.insert(0x186);
              } else {
                gm[0x186] = 0;
                self.pressed_keys.remove(&0x186);
              }
            }
            MouseButton::Right => {
              if bstate.is_pressed() {
                gm[0x187] = 1;
                gm[0x184] = gm[0x180];
                gm[0x185] = gm[0x181];
                self.pressed_keys.insert(0x187);
              } else {
                self.pressed_keys.remove(&0x187);
                gm[0x187] = 0;
              }
            }
            _ => {}
          }
        }
          
        WindowEvent::Resized(physical_size) => state.resize(physical_size),
        WindowEvent::RedrawRequested => {
          let current_time = Instant::now();
          if current_time >= self.target_time {
            state.update_graphics();
            state.render();
            let mut gm = self.graphics_memory.lock().unwrap();
            let frame_time = Duration::from_nanos(1_000_000_000/(1+(gm[3] as u64)));
            self.target_time = current_time + frame_time;
            if gm[2] == 1 {
              self.ty.send(true);
              gm[2] = 0;
            } else if gm[2] > 1 {
              gm[2] -= 1;
            }
            for key in &self.pressed_keys {
              gm[*key] += 1;
            }
          }
          let p = (self.target_time - current_time)/2;
          let w = Arc::clone(&state.window); 
          std::thread::spawn(move || {
            sleep(p);
            w.request_redraw();
          });
        }
        _ => {}
      }
    }
  }
}

pub fn graphics_main(w: u32, h: u32, scale: u32, graphics_memory: Arc<Mutex<Vec<i32>>>, ty: Sender<bool>) {
  let event_loop = EventLoop::new().unwrap();

  env_logger::init();
  event_loop.set_control_flow(ControlFlow::Wait);
  let mut target_time = Instant::now();
  let mut pressed_keys = HashSet::new();

  let mut app = App { w, h, scale, state: None, pressed_keys, target_time, ty, graphics_memory };
  event_loop.run_app(&mut app);
}

